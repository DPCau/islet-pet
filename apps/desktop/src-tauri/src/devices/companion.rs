use super::{connection::wait_cancelled, render, secure::*};
use crate::state::AppState;
use btleplug::{
    api::{Characteristic, Peripheral as _, ValueNotification, WriteType},
    platform::Peripheral,
};
use futures::{Stream, StreamExt};
use islet_core::{HostId, PetMood, SessionStatus};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    pin::Pin,
    time::{Duration, Instant},
};
use tokio::sync::watch;
use uuid::Uuid;

const FAILURE: &str = "伴侣设备安全连接已中断";
const PET_LIMIT: usize = 8 * 1024 * 1024 - 2 * 4096;
const HOSTS: [HostId; 7] = [
    HostId::ClaudeCode,
    HostId::Codex,
    HostId::Workbuddy,
    HostId::WorkbuddyCli,
    HostId::Antigravity,
    HostId::Dsh,
    HostId::Generic,
];

fn check<T>(result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|_| FAILURE.into())
}

fn snapshot(state: &AppState, locked: bool) -> Vec<u8> {
    let capture = state.capture(false);
    let mood = if locked {
        PetMood::Idle
    } else {
        capture.snapshot.pet.mood
    };
    let mood = match mood {
        PetMood::Idle => 0,
        PetMood::Working => 1,
        PetMood::Waiting => 2,
        PetMood::Celebrating => 3,
        PetMood::Failed => 4,
    };
    let mut data = vec![
        u8::from(locked),
        mood,
        u8::from(state.settings.get().settings.reduced_motion),
    ];
    // Protocol v1 has seven slots. Group Gemini CLI with the generic indicator.
    let slot = |id| {
        if id == HostId::Gemini {
            HostId::Generic
        } else {
            id
        }
    };
    for host in HOSTS {
        let work = capture
            .snapshot
            .sessions
            .iter()
            .filter(|s| slot(s.host) == host && !s.ended && s.status == SessionStatus::Working)
            .count();
        let pending = capture
            .island_status
            .pending_ids
            .iter()
            .filter(|id| slot(id.0) == host)
            .count();
        data.extend([
            if locked { 0 } else { work.min(255) as u8 },
            if locked { 0 } else { pending.min(255) as u8 },
        ]);
    }
    data
}

struct Pet {
    data: Vec<u8>,
    digest: [u8; 32],
    offset: Option<usize>,
    waiting: bool,
}

impl Pet {
    fn new(data: Vec<u8>) -> Option<Self> {
        if data.len() < 20 || data.len() > PET_LIMIT {
            return None;
        }
        let digest = Sha256::digest(&data).into();
        Some(Self {
            data,
            digest,
            offset: None,
            waiting: false,
        })
    }
    fn begin(&self, channel: &mut SecureChannel) -> Result<(), String> {
        let mut payload = self.digest.to_vec();
        payload.extend((self.data.len() as u32).to_le_bytes());
        check(channel.send(PET_BEGIN, &payload))
    }
    fn next(&mut self, channel: &mut SecureChannel) -> Result<(), String> {
        if self.waiting {
            return Ok(());
        }
        let Some(off) = self.offset else {
            return Ok(());
        };
        let end = (off + 2048).min(self.data.len());
        if off == self.data.len() {
            check(channel.send(PET_END, &self.digest))?;
        } else if off < end {
            let mut payload = self.digest.to_vec();
            payload.extend((off as u32).to_le_bytes());
            payload.extend(crc32fast::hash(&self.data[off..end]).to_le_bytes());
            payload.extend(&self.data[off..end]);
            check(channel.send(PET_CHUNK, &payload))?;
        } else {
            return Err(FAILURE.into());
        }
        self.waiting = true;
        Ok(())
    }
    fn reply(&mut self, payload: &[u8]) -> Result<(), String> {
        if payload.len() != 36 || payload[..32] != self.digest {
            return Ok(());
        }
        let off = u32::from_le_bytes(payload[32..].try_into().unwrap()) as usize;
        if off > self.data.len() {
            return Err(FAILURE.into());
        }
        self.offset = Some(off);
        self.waiting = false;
        Ok(())
    }
}

async fn render_pet(app: tauri::AppHandle, pet_id: String) -> Option<Pet> {
    let custom = pet_id != crate::pets::BUILTIN_ID && pet_id != crate::pets::ROUND_ID;
    let name = tokio::task::spawn_blocking({
        let pet_id = pet_id.clone();
        move || {
            crate::pets::list_pets()
                .into_iter()
                .find(|p| p.id == pet_id)
                .map(|p| p.name)
        }
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_else(|| pet_id.clone());
    let mut job = json!({"type":"pet", "petId":pet_id, "name":name, "custom":custom});
    let full = render::draw(&app, job.clone()).await.and_then(Pet::new);
    if full.is_some() {
        return full;
    }
    job["staticOnly"] = true.into();
    render::draw(&app, job).await.and_then(Pet::new)
}

type Notifications = Pin<Box<dyn Stream<Item = ValueNotification> + Send>>;

#[allow(clippy::too_many_arguments)]
pub(super) async fn run(
    state: &AppState,
    peripheral: &Peripheral,
    write: &Characteristic,
    notifications: &mut Notifications,
    cancel: &mut watch::Receiver<bool>,
    device_id: &str,
    generation: u64,
    value_bytes: usize,
) -> Result<(), String> {
    let indication = Uuid::parse_str(islet_device_protocol::DEVICE_INDICATE_UUID).unwrap();
    let binding = state
        .device_trust
        .binding()
        .filter(|entry| entry.device_id == device_id);
    let mut channel = state
        .device_trust
        .connect(binding.as_ref().map(|entry| entry.pin))?;
    let started = Instant::now();
    let mut ready = false;
    let mut approved = false;
    let mut had_candidate = false;
    let mut last_state = Vec::new();
    let mut last_heartbeat = Instant::now();
    let mut last_response = last_heartbeat;
    let mut pet_id = String::new();
    let mut revision = None;
    let mut checked = Instant::now();
    let mut retry_at = None;
    let mut pet: Option<Pet> = None;
    let mut task_session = super::tasks::Tasks::default();
    let mut render_job: Option<tokio::task::JoinHandle<Option<Pet>>> = None;
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    loop {
        for bytes in check(channel.outgoing())?.chunks(value_bytes - 1) {
            let mut frame = Vec::with_capacity(bytes.len() + 1);
            frame.push(TLS_FRAME);
            frame.extend_from_slice(bytes);
            tokio::select! {
                _ = wait_cancelled(cancel) => return Ok(()),
                result = tokio::time::timeout(Duration::from_secs(5), peripheral.write(write, &frame, WriteType::WithResponse)) => {
                    if !matches!(result, Ok(Ok(()))) { return Err(FAILURE.into()); }
                }
            }
        }
        tokio::select! {
            biased;
            _ = wait_cancelled(cancel) => return Ok(()),
            notification = notifications.next() => {
                let n = notification.ok_or_else(|| FAILURE.to_owned())?;
                if n.uuid != indication { continue; }
                if n.value.first() != Some(&TLS_FRAME) || n.value.len() > value_bytes { return Err(FAILURE.into()); }
                let received = channel.receive(&n.value[1..]).map_err(|error| {
                    if matches!(error.get_ref().and_then(|e| e.downcast_ref::<rustls::Error>()), Some(rustls::Error::General(reason)) if reason == IDENTITY_CHANGED) {
                        if let Some(mut entry) = state.device_trust.binding().filter(|entry| entry.device_id == device_id) {
                            entry.paused = true;
                            let _ = state.device_trust.store(&entry);
                        }
                        "设备身份已变化，请在两端解除信任后重新连接".to_owned()
                    } else { FAILURE.to_owned() }
                })?;
                for (kind, payload) in received {
                    match kind {
                        READY if approved && !ready && payload.is_empty() => {
                            let (pin, _) = channel.peer().ok_or_else(|| FAILURE.to_owned())?;
                            if !state.device_link.trusted(state, generation, Binding { device_id: device_id.into(), pin, paused: false }).await? { return Ok(()); }
                            last_heartbeat = Instant::now();
                            last_response = last_heartbeat;
                            ready = true;
                            eprintln!("[islet-pet] Companion trust established");
                        }
                        REVOKE if ready && payload.is_empty() => {
                            state.device_trust.forget().map_err(|_| "无法撤销设备信任".to_owned())?;
                            return Err("板子已解除信任".into());
                        }
                        PAUSE if ready && payload.is_empty() => {
                            if let Some(mut entry) = state.device_trust.binding() {
                                entry.paused = true;
                                state.device_trust.store(&entry).map_err(|_| "无法保存断开状态".to_owned())?;
                            }
                            return Err("已从板端断开".into());
                        }
                        PET_OFFSET if ready => { if let Some(pet) = &mut pet { pet.reply(&payload)?; } }
                        HEARTBEAT if ready && payload.is_empty() => last_response = Instant::now(),
                        PET_RESULT if ready => {
                            if pet.as_ref().is_some_and(|pet| payload.get(..32) == Some(&pet.digest)) {
                                if payload.get(32..36) == Some(&1u32.to_le_bytes()) {
                                    retry_at = Some(Instant::now() + Duration::from_secs(10));
                                    check(channel.send(PET_ERROR, &[]))?;
                                }
                                pet = None;
                            }
                        }
                        TASK_QUERY | TASK_ACTION if ready => {
                            if *cancel.borrow() || !state.device_link.is_current(generation) { return Ok(()); }
                            if let Some(result) = task_session.receive(state, kind, &payload, generation).await {
                                check(channel.send(result.0, &result.1))?;
                            }
                        }
                        _ => return Err(FAILURE.into()),
                    }
                }
            }
            _ = tick.tick() => {
                if !peripheral.is_connected().await.unwrap_or(false) { return Err(FAILURE.into()); }
                if !ready {
                    if started.elapsed() > Duration::from_secs(185) { return Err("等待设备确认超时".into()); }
                    if let Some((_, code)) = channel.peer() {
                        let mut confirmation = state.device_trust.confirmation.lock().unwrap();
                        if binding.is_none() && !had_candidate {
                            *confirmation = Some(DeviceConfirmation { generation, code, accepted: false });
                            had_candidate = true;
                        }
                        if !approved && (binding.is_some() || confirmation.as_ref().is_some_and(|entry| entry.generation == generation && entry.accepted)) {
                            check(channel.send(TRUST, &[]))?;
                            approved = true;
                        }
                    }
                    continue;
                }
                if state.device_trust.binding().is_none() {
                    check(channel.send(REVOKE, &[]))?;
                    flush(peripheral, write, &mut channel, value_bytes).await?;
                    return Err("已解除设备信任".into());
                }
                if last_response.elapsed() >= Duration::from_secs(18) { return Err("设备心跳超时".into()); }
                if last_heartbeat.elapsed() >= Duration::from_secs(3) {
                    check(channel.send(HEARTBEAT, &[]))?;
                    last_heartbeat = Instant::now();
                }
                let locked = super::tasks::locked();
                let data = snapshot(state, locked);
                if data != last_state {
                    check(channel.send(SNAPSHOT, &data))?;
                    last_state = data;
                }
                if let Some(message) = task_session.poll(state).await {
                    let mut payload = vec![0; 4];
                    payload.extend(message.1);
                    check(channel.send(message.0, &payload))?;
                }
                let selected = state.settings.get().settings.pet_id;
                if selected != pet_id || checked.elapsed() >= Duration::from_secs(3) || retry_at.is_some_and(|t| Instant::now() >= t) {
                    checked = Instant::now();
                    let next_revision = if selected == crate::pets::BUILTIN_ID || selected == crate::pets::ROUND_ID { None } else {
                        let id = selected.clone();
                        tokio::task::spawn_blocking(move || crate::pets::pack_revision(&id)).await.ok().flatten()
                    };
                    if (selected != pet_id || next_revision != revision || retry_at.is_some_and(|t| Instant::now() >= t)) && state.app.is_some() {
                        if let Some(job) = render_job.take() { job.abort(); }
                        pet = None;
                        pet_id = selected.clone();
                        revision = next_revision;
                        retry_at = None;
                        render_job = Some(tokio::spawn(render_pet(state.app.as_ref().unwrap().clone(), selected)));
                    }
                }
                if render_job.as_ref().is_some_and(|job| job.is_finished()) {
                    pet = render_job.take().unwrap().await.ok().flatten();
                    if let Some(pet) = &pet { pet.begin(&mut channel)?; }
                    else {
                        retry_at = Some(Instant::now() + Duration::from_secs(10));
                        check(channel.send(PET_ERROR, &[]))?;
                    }
                }
            }
        }
        if let Some(pet) = &mut pet {
            pet.next(&mut channel)?;
        }
    }
}

async fn flush(
    peripheral: &Peripheral,
    write: &Characteristic,
    channel: &mut SecureChannel,
    value_bytes: usize,
) -> Result<(), String> {
    for bytes in check(channel.outgoing())?.chunks(value_bytes - 1) {
        let mut frame = vec![TLS_FRAME];
        frame.extend(bytes);
        if !matches!(
            tokio::time::timeout(
                Duration::from_secs(2),
                peripheral.write(write, &frame, WriteType::WithResponse)
            )
            .await,
            Ok(Ok(()))
        ) {
            return Err(FAILURE.into());
        }
    }
    Ok(())
}
