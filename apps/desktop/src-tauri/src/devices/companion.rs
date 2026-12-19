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
pub(super) const HOSTS: [HostId; 8] = [
    HostId::ClaudeCode,
    HostId::Codex,
    HostId::Workbuddy,
    HostId::WorkbuddyCli,
    HostId::Antigravity,
    HostId::Dsh,
    HostId::Generic,
    HostId::Gemini,
];

fn check<T>(result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|_| FAILURE.into())
}

fn snapshot(
    capture: &crate::state::WindowSnapshot,
    locked: bool,
    enhanced: bool,
    reduced: bool,
) -> Vec<u8> {
    let mood = if locked {
        &PetMood::Idle
    } else {
        &capture.snapshot.pet.mood
    };
    let mood = match mood {
        PetMood::Idle => 0,
        PetMood::Working => 1,
        PetMood::Waiting => 2,
        PetMood::Celebrating => 3,
        PetMood::Failed => 4,
    };
    let mut data = vec![u8::from(locked), mood, u8::from(reduced)];
    // Preserve the original seven-slot v2 layout when ALPN is absent.
    let slot = |id| {
        if !enhanced && id == HostId::Gemini {
            HostId::Generic
        } else {
            id
        }
    };
    for host in HOSTS.into_iter().take(if enhanced { 8 } else { 7 }) {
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

#[derive(Debug, PartialEq, Eq)]
enum LinkStatus {
    Active,
    Paused,
    Revoked,
}

pub(super) struct Peer<'a> {
    device_id: &'a str,
    generation: u64,
    pin: Option<[u8; 32]>,
}

impl Peer<'_> {
    fn status(&self, binding: Option<Binding>) -> LinkStatus {
        match binding {
            Some(b) if b.device_id == self.device_id && Some(b.pin) == self.pin => {
                if b.paused {
                    LinkStatus::Paused
                } else {
                    LinkStatus::Active
                }
            }
            _ => LinkStatus::Revoked,
        }
    }

    pub(super) fn active(&self, state: &AppState) -> bool {
        state.device_link.is_current(self.generation)
            && self.status(state.device_trust.binding()) == LinkStatus::Active
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn run(
    state: &std::sync::Arc<AppState>,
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
    let mut peer = Peer {
        device_id,
        generation,
        pin: None,
    };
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
    let mut status = super::host_status::StatusQuery::default();
    let mut task_session = super::tasks::Tasks::default();
    let mut render_job: Option<tokio::task::JoinHandle<Option<Pet>>> = None;
    let mut activity = Some(state.updates.activity.read().await);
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
        // Hold the shared guard across a complete request and all its BLE writes.
        if ready && pet.is_none() && render_job.is_none() && !status.pending() {
            activity.take();
        }
        tokio::select! {
            biased;
            _ = wait_cancelled(cancel) => return Ok(()),
            notification = notifications.next() => {
                if activity.is_none() { activity = Some(state.updates.activity.read().await); }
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
                            peer.pin = Some(pin);
                            task_session.enhanced = channel.enhanced();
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
                        HOST_QUERY if ready && channel.enhanced() => {
                            if !peer.active(state) { return Err(FAILURE.into()); }
                            if !super::tasks::locked() && !status.request(state, &payload) { return Err(FAILURE.into()); }
                        }
                        TASK_QUERY | TASK_ACTION if ready => {
                            if *cancel.borrow() || !state.device_link.is_current(generation) { return Ok(()); }
                            if !peer.active(state) { return Err(FAILURE.into()); }
                            if let Some(result) = task_session.receive(state, kind, &payload, &peer).await {
                                if !super::tasks::locked() && peer.active(state) {
                                    check(channel.send(result.0, &result.1))?;
                                }
                            }
                        }
                        _ => return Err(FAILURE.into()),
                    }
                }
            }
            _ = tick.tick() => {
                if activity.is_none() { activity = Some(state.updates.activity.read().await); }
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
                if !state.device_link.is_current(generation) { return Ok(()); }
                match peer.status(state.device_trust.binding()) {
                    LinkStatus::Active => {}
                    // Disconnect pauses auto-reconnect before signalling cancellation.
                    LinkStatus::Paused => return Ok(()),
                    LinkStatus::Revoked => {
                        check(channel.send(REVOKE, &[]))?;
                        flush(peripheral, write, &mut channel, value_bytes).await?;
                        return Err("已解除设备信任".into());
                    }
                }
                if last_response.elapsed() >= Duration::from_secs(18) { return Err("设备心跳超时".into()); }
                if last_heartbeat.elapsed() >= Duration::from_secs(3) {
                    check(channel.send(HEARTBEAT, &[]))?;
                    last_heartbeat = Instant::now();
                }
                let locked = super::tasks::locked();
                let data = snapshot(&state.capture(false), locked, channel.enhanced(), state.settings.get().settings.reduced_motion);
                if data != last_state {
                    check(channel.send(SNAPSHOT, &data))?;
                    last_state = data;
                }
                if locked { status = Default::default(); }
                else if let Some(reply) = status.poll().await {
                    check(channel.send(HOST_RESULT, &reply))?;
                }
                if let Some(message) = task_session.poll(state, locked).await {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::WindowSnapshots;
    use std::sync::Mutex;

    #[test]
    fn disconnect_preserves_the_pin_but_no_longer_accepts_tasks() {
        let peer = Peer {
            device_id: "board",
            generation: 7,
            pin: Some([5; 32]),
        };
        let mut binding = Binding {
            device_id: "board".into(),
            pin: [5; 32],
            paused: false,
        };
        assert_eq!(peer.status(Some(binding.clone())), LinkStatus::Active);
        binding.paused = true;
        assert_eq!(peer.status(Some(binding.clone())), LinkStatus::Paused);
        binding.paused = false;
        binding.pin = [8; 32];
        assert_eq!(peer.status(Some(binding.clone())), LinkStatus::Revoked);
        binding.pin = [5; 32];
        binding.device_id = "other".into();
        assert_eq!(peer.status(Some(binding)), LinkStatus::Revoked);
        assert_eq!(peer.status(None), LinkStatus::Revoked);
    }

    #[test]
    fn snapshot_keeps_old_slots_and_redacts_all_eight_when_locked() {
        let mut s =
            WindowSnapshots::default().capture(&Mutex::new(islet_core::CoreState::new()), false);
        for (slot, host) in HOSTS.iter().enumerate() {
            for i in 0..=slot {
                s.island_status
                    .pending_ids
                    .push((*host, slot.to_string(), i.to_string()));
            }
        }
        assert_eq!(
            &snapshot(&s, false, true, false)[3..],
            &[0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7, 0, 8]
        );
        assert_eq!(
            &snapshot(&s, false, false, false)[3..],
            &[0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 15]
        );
        assert_eq!(&snapshot(&s, true, true, true)[3..], &[0; 16]);
    }
}
