//! Opt-in BLE discovery and explicit unverified selection.
//!
//! Advertisement admission is separate from `DeviceManager`: a candidate is
//! never attached just because of its name or service UUID.
//! Advertising the protocol service UUID is only a discovery filter;
//! peer names, opaque peripheral IDs, and a physical BLE link are not trust
//! evidence. This implementation never establishes a BLE connection, never
//! discovers GATT services, and exposes no path to device answers or host
//! forwarding. Every selected device remains explicitly unverified.
//!
//! btleplug uses CoreBluetooth on macOS. CoreBluetooth only starts OS pairing
//! or encryption when a later GATT operation reaches a peripheral-defined
//! security requirement; the peripheral owns those GATT requirements and must
//! reject unauthorized clients. btleplug does not authenticate the peer or
//! verify application identity. This module never performs GATT access, so a
//! previous OS link or bonding state never turns a discovery selection into a
//! trusted device.

use btleplug::api::{
    Central, CentralEvent, CentralState, Manager as _, Peripheral as _, ScanFilter,
};
use btleplug::platform::{Adapter, Manager, PeripheralId};
use futures::{Stream, StreamExt};
use islet_device_protocol::SERVICE_UUID;
use serde::Serialize;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{watch, Mutex as AsyncMutex};
use uuid::Uuid;

const MAX_DISCOVERED_DEVICES: usize = 64;
const MAX_NAME_CHARS: usize = 64;
// CoreBluetooth does not report an empty ServicesAdvertisement when a later
// advertisement omits the service UUID, so candidates must expire unless a
// fresh protocol-service advertisement confirms them.
const CANDIDATE_TTL: Duration = Duration::from_secs(10);
const CANDIDATE_SWEEP_INTERVAL: Duration = Duration::from_secs(1);
const SCAN_START_TIMEOUT: Duration = Duration::from_secs(20);
const ERROR_SELECTION_NEEDS_SCAN: &str = "请先开始设备发现";
const ERROR_SELECTION_MISSING: &str = "该设备已不在当前发现列表中";
const ERROR_DISCOVERY_INTERRUPTED: &str = "蓝牙设备发现已中断，请重新开始";
const ERROR_SCAN_START_TIMEOUT: &str =
    "蓝牙扫描启动超时。请处理系统蓝牙权限提示，或在系统设置中检查权限后重试。";

type ScanEvents = Pin<Box<dyn Stream<Item = CentralEvent> + Send>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDiscoveryView {
    pub scanning: bool,
    pub devices: Vec<DiscoveredDeviceView>,
    pub selected_device: Option<SelectedDeviceView>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredDeviceView {
    /// Opaque platform identifier. It is display/routing data, not trust evidence.
    pub id: String,
    pub name: Option<String>,
    pub rssi: Option<i16>,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedDeviceView {
    /// Opaque platform identifier. Selecting it does not authenticate the peer.
    pub id: String,
    pub name: Option<String>,
    pub verified: bool,
}

/// A candidate chosen explicitly by the user. It is still only an advertised
/// destination; callers must establish and gate the GATT link before attaching
/// it to `DeviceManager`.
#[derive(Clone)]
pub(crate) struct SelectedTarget {
    pub(crate) adapter: Adapter,
    pub(crate) id: PeripheralId,
    pub(crate) device_id: String,
    pub(crate) name: Option<String>,
}

#[derive(Debug, Clone)]
struct CandidateRecord {
    id: String,
    name: Option<String>,
    rssi: Option<i16>,
    admission: u64,
    last_advertised_at: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdvertisementOutcome {
    Added(u64),
    Present,
    Removed,
    Ignored,
}

#[derive(Debug, Default)]
struct DiscoveryModel {
    generation: u64,
    scanning: bool,
    devices: Vec<CandidateRecord>,
    selected_id: Option<String>,
    error: Option<String>,
    next_admission: u64,
}

impl DiscoveryModel {
    fn next_generation(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1).max(1);
        self.generation
    }

    fn next_admission(&mut self) -> u64 {
        self.next_admission = self.next_admission.wrapping_add(1).max(1);
        self.next_admission
    }

    fn is_active(&self, generation: u64) -> bool {
        self.scanning && self.generation == generation
    }

    fn prepare_scan(&mut self) -> u64 {
        let generation = self.next_generation();
        self.scanning = false;
        self.devices.clear();
        self.selected_id = None;
        self.error = None;
        generation
    }

    fn finish_scan(&mut self, generation: u64) -> bool {
        if generation != self.generation {
            return false;
        }
        self.scanning = true;
        self.error = None;
        true
    }

    fn stop(&mut self) {
        self.next_generation();
        self.scanning = false;
        self.devices.clear();
        self.selected_id = None;
        self.error = None;
    }

    fn fail(&mut self, generation: u64, message: &str) -> bool {
        if generation != self.generation {
            return false;
        }
        self.next_generation();
        self.scanning = false;
        self.devices.clear();
        self.selected_id = None;
        self.error = Some(message.to_string());
        true
    }

    fn on_services_advertisement(
        &mut self,
        generation: u64,
        id: &str,
        services: &[Uuid],
        protocol_uuid: Uuid,
        now: Instant,
    ) -> AdvertisementOutcome {
        if !self.is_active(generation) {
            return AdvertisementOutcome::Ignored;
        }
        self.prune_expired(now);
        if !services.contains(&protocol_uuid) {
            return if self.remove_candidate(id) {
                AdvertisementOutcome::Removed
            } else {
                AdvertisementOutcome::Ignored
            };
        }
        if let Some(candidate) = self.devices.iter_mut().find(|candidate| candidate.id == id) {
            candidate.last_advertised_at = now;
            return AdvertisementOutcome::Present;
        }
        if self.devices.len() >= MAX_DISCOVERED_DEVICES {
            return AdvertisementOutcome::Ignored;
        }
        let admission = self.next_admission();
        self.devices.push(CandidateRecord {
            id: id.to_string(),
            name: None,
            rssi: None,
            admission,
            last_advertised_at: now,
        });
        AdvertisementOutcome::Added(admission)
    }

    /// Metadata and signal updates may only modify an already admitted candidate.
    fn observe_existing_device(
        &mut self,
        generation: u64,
        id: &str,
        name: Option<&str>,
        rssi: Option<i16>,
        now: Instant,
    ) -> bool {
        if !self.is_active(generation) {
            return false;
        }
        self.prune_expired(now);
        let Some(candidate) = self.devices.iter_mut().find(|candidate| candidate.id == id) else {
            return false;
        };
        if let Some(name) = sanitize_name(name) {
            candidate.name = Some(name);
        }
        if let Some(rssi) = rssi {
            candidate.rssi = Some(rssi);
        }
        true
    }

    fn candidate_admission(&mut self, generation: u64, id: &str, now: Instant) -> Option<u64> {
        if !self.is_active(generation) {
            return None;
        }
        self.prune_expired(now);
        self.devices
            .iter()
            .find(|candidate| candidate.id == id)
            .map(|candidate| candidate.admission)
    }

    fn has_admission(&mut self, generation: u64, id: &str, admission: u64, now: Instant) -> bool {
        if !self.is_active(generation) {
            return false;
        }
        self.prune_expired(now);
        self.devices
            .iter()
            .any(|candidate| candidate.id == id && candidate.admission == admission)
    }

    fn apply_metadata(
        &mut self,
        generation: u64,
        admission: u64,
        id: &str,
        name: Option<&str>,
        rssi: Option<i16>,
        now: Instant,
    ) -> bool {
        if !self.is_active(generation) {
            return false;
        }
        self.prune_expired(now);
        let Some(candidate) = self
            .devices
            .iter_mut()
            .find(|candidate| candidate.id == id && candidate.admission == admission)
        else {
            return false;
        };
        if let Some(name) = sanitize_name(name) {
            candidate.name = Some(name);
        }
        if let Some(rssi) = rssi {
            candidate.rssi = Some(rssi);
        }
        true
    }

    fn remove_on_disconnect(&mut self, generation: u64, id: &str) -> bool {
        self.is_active(generation) && self.remove_candidate(id)
    }

    fn prune_expired(&mut self, now: Instant) -> bool {
        let before = self.devices.len();
        self.devices.retain(|candidate| {
            now.saturating_duration_since(candidate.last_advertised_at) < CANDIDATE_TTL
        });
        let removed = self.devices.len() != before;
        if removed
            && self
                .selected_id
                .as_deref()
                .is_some_and(|selected_id| !self.devices.iter().any(|c| c.id == selected_id))
        {
            self.selected_id = None;
        }
        removed
    }

    fn remove_candidate(&mut self, id: &str) -> bool {
        let before = self.devices.len();
        self.devices.retain(|candidate| candidate.id != id);
        let removed = self.devices.len() != before;
        if removed && self.selected_id.as_deref() == Some(id) {
            self.selected_id = None;
        }
        removed
    }

    fn select(&mut self, id: &str, now: Instant) -> Result<(), String> {
        if !self.scanning {
            self.error = Some(ERROR_SELECTION_NEEDS_SCAN.to_string());
            return Err(ERROR_SELECTION_NEEDS_SCAN.to_string());
        }
        self.prune_expired(now);
        if !self.devices.iter().any(|candidate| candidate.id == id) {
            self.error = Some(ERROR_SELECTION_MISSING.to_string());
            return Err(ERROR_SELECTION_MISSING.to_string());
        }
        self.selected_id = Some(id.to_string());
        self.error = None;
        Ok(())
    }

    fn view(&self) -> DeviceDiscoveryView {
        let selected_device = self.selected_id.as_deref().and_then(|selected_id| {
            self.devices
                .iter()
                .find(|candidate| candidate.id == selected_id)
                .map(|candidate| SelectedDeviceView {
                    id: candidate.id.clone(),
                    name: candidate.name.clone(),
                    verified: false,
                })
        });
        DeviceDiscoveryView {
            scanning: self.scanning,
            devices: self
                .devices
                .iter()
                .map(|candidate| DiscoveredDeviceView {
                    id: candidate.id.clone(),
                    name: candidate.name.clone(),
                    rssi: candidate.rssi,
                    verified: false,
                })
                .collect(),
            selected_device,
            error: self.error.clone(),
        }
    }
}

#[derive(Default)]
struct DiscoveryRuntime {
    model: DiscoveryModel,
    automatic: bool,
    adapter: Option<Adapter>,
    cancel: Option<watch::Sender<bool>>,
    peripheral_ids: HashMap<String, PeripheralId>,
}

struct DiscoveryInner {
    state: Mutex<DiscoveryRuntime>,
    lifecycle: AsyncMutex<()>,
}

/// Explicitly started BLE discovery controller. Constructing it performs no
/// Bluetooth work; only `start` initializes the platform adapter.
#[derive(Clone)]
pub struct DeviceDiscovery {
    inner: Arc<DiscoveryInner>,
}

impl Default for DeviceDiscovery {
    fn default() -> Self {
        Self {
            inner: Arc::new(DiscoveryInner {
                state: Mutex::new(DiscoveryRuntime::default()),
                lifecycle: AsyncMutex::new(()),
            }),
        }
    }
}

impl DeviceDiscovery {
    /// Returns the current in-memory view without touching Bluetooth.
    pub fn view(&self) -> DeviceDiscoveryView {
        self.inner.view()
    }

    /// Selects a device that is currently admitted by an advertisement in the
    /// active scan. This does not initialize Bluetooth or authenticate the peer.
    pub fn select(&self, id: &str) -> Result<DeviceDiscoveryView, String> {
        let mut runtime = self.inner.state.lock().unwrap();
        runtime.model.select(id, Instant::now())?;
        runtime.automatic = false;
        Ok(runtime.model.view())
    }

    /// Captures the platform handle for the current explicit selection. This
    /// does not connect or mark the device as trusted.
    pub(crate) fn selected_target(&self) -> Result<SelectedTarget, String> {
        let mut runtime = self.inner.state.lock().unwrap();
        runtime.model.prune_expired(Instant::now());
        if !runtime.model.scanning {
            return Err("请先开始设备发现".to_string());
        }
        let selected = runtime
            .model
            .view()
            .selected_device
            .ok_or_else(|| "请先选择要连接的设备".to_string())?;
        let adapter = runtime
            .adapter
            .clone()
            .ok_or_else(|| "蓝牙尚未就绪，请重新开始设备发现".to_string())?;
        let id = runtime
            .peripheral_ids
            .get(&selected.id)
            .cloned()
            .ok_or_else(|| "设备标识已失效，请重新扫描".to_string())?;
        Ok(SelectedTarget {
            adapter,
            id,
            device_id: selected.id,
            name: selected.name,
        })
    }

    pub(crate) async fn take_automatic_target(&self, id: &str) -> Option<SelectedTarget> {
        let _lifecycle = self.inner.lifecycle.lock().await;
        let (target, adapter, cancel) = {
            let mut runtime = self.inner.state.lock().unwrap();
            if !runtime.automatic || !runtime.model.scanning {
                return None;
            }
            runtime.model.prune_expired(Instant::now());
            let candidate = runtime.model.devices.iter().find(|item| item.id == id)?;
            let target = SelectedTarget {
                adapter: runtime.adapter.clone()?,
                id: runtime.peripheral_ids.get(id)?.clone(),
                device_id: id.into(),
                name: candidate.name.clone(),
            };
            let (adapter, cancel) = runtime.stop();
            (target, adapter, cancel)
        };
        stop_scan(adapter, cancel).await;
        Some(target)
    }

    /// Start a manual scan or take ownership of a running automatic scan.
    pub async fn start(&self) -> Result<DeviceDiscoveryView, String> {
        self.start_with(initialize_scan(), SCAN_START_TIMEOUT, false)
            .await
    }

    pub(crate) async fn start_automatic(&self) -> Result<DeviceDiscoveryView, String> {
        self.start_with(initialize_scan(), SCAN_START_TIMEOUT, true)
            .await
    }

    pub(crate) async fn stop_automatic(&self) {
        let _lifecycle = self.inner.lifecycle.lock().await;
        let (adapter, cancel) = {
            let mut runtime = self.inner.state.lock().unwrap();
            if !runtime.automatic {
                return;
            }
            runtime.stop()
        };
        stop_scan(adapter, cancel).await;
    }

    async fn start_with(
        &self,
        initialize: impl Future<Output = Result<(Adapter, ScanEvents), String>>,
        deadline: Duration,
        automatic: bool,
    ) -> Result<DeviceDiscoveryView, String> {
        let _lifecycle = self.inner.lifecycle.lock().await;
        let generation = {
            let mut runtime = self.inner.state.lock().unwrap();
            if runtime.model.scanning {
                runtime.automatic &= automatic;
                return Ok(runtime.model.view());
            }
            runtime.peripheral_ids.clear();
            runtime.model.prepare_scan()
        };

        let initialized = tokio::time::timeout(deadline, initialize)
            .await
            .unwrap_or_else(|_| Err(ERROR_SCAN_START_TIMEOUT.to_string()));
        let (adapter, events) = match initialized {
            Ok(value) => value,
            Err(message) => {
                let mut runtime = self.inner.state.lock().unwrap();
                runtime.model.fail(generation, &message);
                return Err(message);
            }
        };

        let (cancel_tx, cancel_rx) = watch::channel(false);
        let finished = {
            let mut runtime = self.inner.state.lock().unwrap();
            if runtime.model.finish_scan(generation) {
                runtime.automatic = automatic;
                runtime.adapter = Some(adapter.clone());
                runtime.cancel = Some(cancel_tx);
                true
            } else {
                false
            }
        };
        if !finished {
            let _ = adapter.stop_scan().await;
            return Err("设备发现状态已变化，请重试".to_string());
        }

        let inner = Arc::clone(&self.inner);
        tokio::spawn(async move {
            inner
                .consume_events(generation, adapter, events, cancel_rx)
                .await;
        });
        Ok(self.inner.view())
    }

    /// Stops scanning, fences stale events, and clears candidates and selection.
    pub async fn stop(&self) -> DeviceDiscoveryView {
        let _lifecycle = self.inner.lifecycle.lock().await;
        self.inner.stop_locked().await
    }

    /// Clears discovery state and leaves scanning stopped.
    pub async fn clear(&self) -> DeviceDiscoveryView {
        self.stop().await
    }
}

impl DiscoveryRuntime {
    fn stop(&mut self) -> (Option<Adapter>, Option<watch::Sender<bool>>) {
        self.model.stop();
        self.automatic = false;
        self.peripheral_ids.clear();
        (self.adapter.take(), self.cancel.take())
    }
}

async fn stop_scan(adapter: Option<Adapter>, cancel: Option<watch::Sender<bool>>) {
    if let Some(cancel) = cancel {
        let _ = cancel.send(true);
    }
    if let Some(adapter) = adapter {
        let _ = adapter.stop_scan().await;
    }
}

impl DiscoveryInner {
    fn view(&self) -> DeviceDiscoveryView {
        let mut runtime = self.state.lock().unwrap();
        if runtime.model.scanning {
            runtime.model.prune_expired(Instant::now());
        }
        runtime.model.view()
    }

    async fn stop_locked(&self) -> DeviceDiscoveryView {
        let (adapter, cancel) = self.state.lock().unwrap().stop();
        stop_scan(adapter, cancel).await;
        self.view()
    }

    fn is_active(&self, generation: u64) -> bool {
        self.state.lock().unwrap().model.is_active(generation)
    }

    fn spawn_property_refresh(
        self: &Arc<Self>,
        generation: u64,
        admission: u64,
        id: PeripheralId,
        adapter: Adapter,
    ) {
        let inner = Arc::clone(self);
        tokio::spawn(async move {
            inner
                .refresh_properties(generation, admission, id, adapter)
                .await;
        });
    }

    async fn refresh_properties(
        &self,
        generation: u64,
        admission: u64,
        id: PeripheralId,
        adapter: Adapter,
    ) {
        let id_text = id.to_string();
        if !self.state.lock().unwrap().model.has_admission(
            generation,
            &id_text,
            admission,
            Instant::now(),
        ) {
            return;
        }
        let Ok(peripheral) = adapter.peripheral(&id).await else {
            return;
        };
        let Ok(Some(properties)) = peripheral.properties().await else {
            return;
        };
        // Read only advertised metadata. `properties.services` is deliberately
        // ignored because admission comes solely from ServicesAdvertisement.
        let name = sanitize_name(properties.local_name.as_deref())
            .or_else(|| sanitize_name(properties.advertisement_name.as_deref()));
        self.state.lock().unwrap().model.apply_metadata(
            generation,
            admission,
            &id_text,
            name.as_deref(),
            properties.rssi,
            Instant::now(),
        );
    }

    async fn consume_events(
        self: Arc<Self>,
        generation: u64,
        adapter: Adapter,
        mut events: ScanEvents,
        cancel: watch::Receiver<bool>,
    ) {
        let cancelled = wait_cancelled(cancel);
        tokio::pin!(cancelled);
        let mut sweep = tokio::time::interval(CANDIDATE_SWEEP_INTERVAL);
        loop {
            tokio::select! {
                biased;
                _ = &mut cancelled => return,
                _ = sweep.tick() => {
                    self.state.lock().unwrap().model.prune_expired(Instant::now());
                }
                event = events.next() => {
                    let Some(event) = event else {
                        self.fail_closed(generation, ERROR_DISCOVERY_INTERRUPTED).await;
                        return;
                    };
                    if !self.handle_event(generation, &adapter, event).await {
                        return;
                    }
                }
            }
        }
    }

    async fn handle_event(
        self: &Arc<Self>,
        generation: u64,
        adapter: &Adapter,
        event: CentralEvent,
    ) -> bool {
        if !self.is_active(generation) {
            return false;
        }
        match event {
            CentralEvent::ServicesAdvertisement { id, services } => {
                let id_text = id.to_string();
                let outcome = {
                    let mut runtime = self.state.lock().unwrap();
                    runtime.peripheral_ids.insert(id_text.clone(), id.clone());
                    runtime.model.on_services_advertisement(
                        generation,
                        &id_text,
                        &services,
                        protocol_service_uuid(),
                        Instant::now(),
                    )
                };
                if let AdvertisementOutcome::Added(admission) = outcome {
                    self.spawn_property_refresh(generation, admission, id, adapter.clone());
                }
                true
            }
            CentralEvent::DeviceDiscovered(id) | CentralEvent::DeviceUpdated(id) => {
                let id_text = id.to_string();
                let now = Instant::now();
                let exists = {
                    let mut runtime = self.state.lock().unwrap();
                    runtime.peripheral_ids.insert(id_text.clone(), id.clone());
                    runtime
                        .model
                        .observe_existing_device(generation, &id_text, None, None, now)
                };
                if exists {
                    if let Some(admission) = self
                        .state
                        .lock()
                        .unwrap()
                        .model
                        .candidate_admission(generation, &id_text, now)
                    {
                        self.spawn_property_refresh(generation, admission, id, adapter.clone());
                    }
                }
                true
            }
            CentralEvent::RssiUpdate { id, rssi } => {
                let id_text = id.to_string();
                let mut runtime = self.state.lock().unwrap();
                runtime.peripheral_ids.insert(id_text.clone(), id);
                runtime.model.observe_existing_device(
                    generation,
                    &id_text,
                    None,
                    Some(rssi),
                    Instant::now(),
                );
                true
            }
            CentralEvent::DeviceDisconnected(id) => {
                let id_text = id.to_string();
                let mut runtime = self.state.lock().unwrap();
                runtime.peripheral_ids.remove(&id_text);
                runtime.model.remove_on_disconnect(generation, &id_text);
                true
            }
            CentralEvent::StateUpdate(state) => {
                if let Some(message) = adapter_state_failure(state) {
                    self.fail_closed(generation, message).await;
                    return false;
                }
                true
            }
            // A physical link is not trust evidence and this controller never
            // creates one. Other advertisement/GATT events cannot admit devices.
            CentralEvent::DeviceConnected(_)
            | CentralEvent::DeviceServicesModified(_)
            | CentralEvent::ManufacturerDataAdvertisement { .. }
            | CentralEvent::ServiceDataAdvertisement { .. } => true,
        }
    }

    async fn fail_closed(&self, generation: u64, message: &str) {
        let _lifecycle = self.lifecycle.lock().await;
        let (adapter, cancel) = {
            let mut runtime = self.state.lock().unwrap();
            if !runtime.model.fail(generation, message) {
                return;
            }
            runtime.automatic = false;
            runtime.peripheral_ids.clear();
            (runtime.adapter.take(), runtime.cancel.take())
        };
        if let Some(cancel) = cancel {
            let _ = cancel.send(true);
        }
        if let Some(adapter) = adapter {
            let _ = adapter.stop_scan().await;
        }
    }
}

async fn initialize_scan() -> Result<(Adapter, ScanEvents), String> {
    let manager = Manager::new().await.map_err(|error| {
        eprintln!("[islet-pet] BLE manager initialization failed: {error}");
        "无法初始化蓝牙".to_string()
    })?;
    let adapters = manager.adapters().await.map_err(|error| {
        eprintln!("[islet-pet] BLE adapter lookup failed: {error}");
        match error {
            btleplug::Error::PermissionDenied => {
                "蓝牙访问未获授权，请在系统设置中允许 Islet Pet 使用蓝牙".to_string()
            }
            _ => "未找到可用的蓝牙适配器".to_string(),
        }
    })?;
    let adapter = adapters
        .into_iter()
        .next()
        .ok_or_else(|| "未找到可用的蓝牙适配器".to_string())?;

    let state = adapter.adapter_state().await.map_err(|error| {
        eprintln!("[islet-pet] BLE adapter state query failed: {error}");
        "无法读取蓝牙状态".to_string()
    })?;
    match state {
        CentralState::PoweredOn => {}
        CentralState::PoweredOff => return Err("蓝牙已关闭，请先开启蓝牙".to_string()),
        CentralState::Unknown => return Err("蓝牙尚未就绪或未获授权".to_string()),
    }

    let events = adapter.events().await.map_err(|error| {
        eprintln!("[islet-pet] BLE event subscription failed: {error}");
        "无法接收蓝牙发现事件".to_string()
    })?;
    if let Err(error) = adapter
        .start_scan(ScanFilter {
            services: vec![protocol_service_uuid()],
        })
        .await
    {
        eprintln!("[islet-pet] BLE scan start failed: {error}");
        let _ = adapter.stop_scan().await;
        return Err("无法开始蓝牙发现".to_string());
    }
    Ok((adapter, events))
}

fn adapter_state_failure(state: CentralState) -> Option<&'static str> {
    match state {
        CentralState::PoweredOn => None,
        CentralState::PoweredOff => Some("蓝牙已关闭，已停止发现设备"),
        CentralState::Unknown => Some("蓝牙状态不可用，已停止发现设备"),
    }
}

fn protocol_service_uuid() -> Uuid {
    Uuid::parse_str(SERVICE_UUID).expect("islet device protocol service UUID must be valid")
}

fn sanitize_name(name: Option<&str>) -> Option<String> {
    let raw = name?;
    let cleaned: String = raw
        .chars()
        .filter(|character| !character.is_control())
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bounded: String = trimmed.chars().take(MAX_NAME_CHARS).collect();
    Some(bounded.trim_end().to_string())
}

async fn wait_cancelled(mut cancel: watch::Receiver<bool>) {
    if *cancel.borrow() {
        return;
    }
    while cancel.changed().await.is_ok() {
        if *cancel.borrow() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const UNRELATED_SERVICE: &str = "00001111-2222-3333-4444-555555555555";
    const MATCHING_NAME: &str = "Islet Pet";

    fn protocol() -> Uuid {
        protocol_service_uuid()
    }

    fn unrelated() -> Uuid {
        Uuid::parse_str(UNRELATED_SERVICE).unwrap()
    }

    fn scanning_model() -> (DiscoveryModel, u64) {
        let mut model = DiscoveryModel::default();
        let generation = model.prepare_scan();
        assert!(model.finish_scan(generation));
        (model, generation)
    }

    fn advertise(
        model: &mut DiscoveryModel,
        generation: u64,
        id: &str,
        services: &[Uuid],
        now: Instant,
    ) -> AdvertisementOutcome {
        model.on_services_advertisement(generation, id, services, protocol(), now)
    }

    fn admit(model: &mut DiscoveryModel, generation: u64, id: &str, now: Instant) -> u64 {
        match advertise(model, generation, id, &[protocol()], now) {
            AdvertisementOutcome::Added(admission) => admission,
            other => panic!("expected a new admission, got {other:?}"),
        }
    }

    fn contains_chinese(message: &str) -> bool {
        message
            .chars()
            .any(|character| ('\u{4e00}'..='\u{9fff}').contains(&character))
    }

    #[test]
    fn default_is_idle_and_selection_never_initializes_bluetooth() {
        let discovery = DeviceDiscovery::default();
        let view = discovery.view();
        assert!(!view.scanning);
        assert!(view.devices.is_empty());
        assert!(view.selected_device.is_none());
        assert!(view.error.is_none());
        assert!(discovery.inner.state.lock().unwrap().adapter.is_none());

        let error = discovery.select("opaque-id").unwrap_err();
        assert_eq!(error, ERROR_SELECTION_NEEDS_SCAN);
        assert!(discovery.inner.state.lock().unwrap().adapter.is_none());
    }

    #[test]
    fn only_an_advertisement_with_the_protocol_service_uuid_admits() {
        let (mut model, generation) = scanning_model();
        let now = Instant::now();

        assert_eq!(
            advertise(&mut model, generation, "a", &[], now),
            AdvertisementOutcome::Ignored
        );
        assert!(!model.observe_existing_device(
            generation,
            "a",
            Some(MATCHING_NAME),
            Some(-42),
            now,
        ));
        assert_eq!(
            advertise(&mut model, generation, "a", &[unrelated()], now),
            AdvertisementOutcome::Ignored
        );
        assert!(model.view().devices.is_empty());

        let admission = admit(&mut model, generation, "a", now);
        assert!(model.observe_existing_device(
            generation,
            "a",
            Some(MATCHING_NAME),
            Some(-42),
            now,
        ));
        assert!(!model.apply_metadata(generation, admission + 1, "a", Some("spoof"), None, now));

        let view = model.view();
        assert_eq!(view.devices.len(), 1);
        assert_eq!(view.devices[0].name.as_deref(), Some(MATCHING_NAME));
        assert_eq!(view.devices[0].rssi, Some(-42));
        assert!(!view.devices[0].verified);
    }

    #[test]
    fn discovery_events_other_than_services_advertisement_cannot_admit_or_revive() {
        let (mut model, generation) = scanning_model();
        let now = Instant::now();
        assert!(!model.observe_existing_device(
            generation,
            "seen",
            Some(MATCHING_NAME),
            Some(-30),
            now,
        ));
        assert!(model.view().devices.is_empty());
        assert_eq!(model.candidate_admission(generation, "seen", now), None);

        let admission = admit(&mut model, generation, "seen", now);
        assert_eq!(
            advertise(&mut model, generation, "seen", &[protocol()], now),
            AdvertisementOutcome::Present
        );
        assert_eq!(
            advertise(&mut model, generation, "seen", &[unrelated()], now),
            AdvertisementOutcome::Removed
        );
        assert!(!model.observe_existing_device(
            generation,
            "seen",
            Some(MATCHING_NAME),
            Some(-20),
            now,
        ));
        assert!(!model.apply_metadata(
            generation,
            admission,
            "seen",
            Some(MATCHING_NAME),
            Some(-20),
            now,
        ));
        assert!(model.view().devices.is_empty());
    }

    #[test]
    fn candidates_are_deduplicated_capped_and_remain_unverified() {
        let (mut model, generation) = scanning_model();
        let now = Instant::now();
        let first = admit(&mut model, generation, "device-0", now);
        assert_eq!(
            advertise(&mut model, generation, "device-0", &[protocol()], now),
            AdvertisementOutcome::Present
        );
        assert_eq!(model.view().devices.len(), 1);

        for index in 1..MAX_DISCOVERED_DEVICES {
            let _ = admit(&mut model, generation, &format!("device-{index}"), now);
        }
        assert_eq!(model.view().devices.len(), MAX_DISCOVERED_DEVICES);
        assert_eq!(
            advertise(
                &mut model,
                generation,
                "device-overflow",
                &[protocol()],
                now
            ),
            AdvertisementOutcome::Ignored
        );
        assert_eq!(model.view().devices.len(), MAX_DISCOVERED_DEVICES);

        assert!(model.view().devices.iter().all(|device| !device.verified));
        assert!(model.select("device-0", now).is_ok());
        let view = model.view();
        assert_eq!(view.selected_device.as_ref().unwrap().id, "device-0");
        assert!(!view.selected_device.as_ref().unwrap().verified);
        let _ = first;
    }

    #[test]
    fn replacement_advertisement_and_disconnect_clear_selection_and_require_new_admission() {
        let (mut model, generation) = scanning_model();
        let now = Instant::now();
        let first = admit(&mut model, generation, "peripheral-a", now);
        assert!(model.select("peripheral-a", now).is_ok());

        assert_eq!(
            advertise(&mut model, generation, "peripheral-a", &[unrelated()], now),
            AdvertisementOutcome::Removed
        );
        assert!(model.view().selected_device.is_none());
        assert!(model.select("peripheral-a", now).is_err());

        let second = admit(&mut model, generation, "peripheral-a", now);
        assert_ne!(first, second);
        assert!(model.view().selected_device.is_none());
        assert!(model.select("peripheral-a", now).is_ok());

        assert!(model.remove_on_disconnect(generation, "peripheral-a"));
        assert!(model.view().devices.is_empty());
        assert!(model.view().selected_device.is_none());
        assert!(model.scanning);
        assert!(!model.observe_existing_device(
            generation,
            "peripheral-a",
            Some(MATCHING_NAME),
            Some(-50),
            now,
        ));
        assert!(!model.apply_metadata(
            generation,
            second,
            "peripheral-a",
            Some("stale"),
            None,
            now,
        ));

        let third = admit(&mut model, generation, "peripheral-a", now);
        assert_ne!(second, third);
        assert!(model.view().selected_device.is_none());
        assert!(!model.apply_metadata(
            generation,
            second,
            "peripheral-a",
            Some("stale"),
            None,
            now,
        ));
        assert!(model.apply_metadata(generation, third, "peripheral-a", Some("fresh"), None, now,));
        assert_eq!(model.view().devices[0].name.as_deref(), Some("fresh"));
    }

    #[test]
    fn expired_candidates_are_pruned_and_clear_selection() {
        let (mut model, generation) = scanning_model();
        let base = Instant::now();
        let _ = admit(&mut model, generation, "peripheral-a", base);
        assert!(model.select("peripheral-a", base).is_ok());

        let just_before_expiry = base + CANDIDATE_TTL - Duration::from_millis(1);
        assert!(!model.prune_expired(just_before_expiry));
        assert_eq!(model.view().devices.len(), 1);

        assert!(model.prune_expired(base + CANDIDATE_TTL));
        assert!(model.view().devices.is_empty());
        assert!(model.view().selected_device.is_none());
        assert_eq!(
            model
                .select("peripheral-a", base + CANDIDATE_TTL)
                .unwrap_err(),
            ERROR_SELECTION_MISSING
        );
    }

    #[test]
    fn name_rssi_and_metadata_updates_do_not_extend_candidate_ttl() {
        let (mut model, generation) = scanning_model();
        let base = Instant::now();
        let admission = admit(&mut model, generation, "peripheral-a", base);
        let near_expiry = base + CANDIDATE_TTL - Duration::from_millis(1);

        assert!(model.observe_existing_device(
            generation,
            "peripheral-a",
            Some(MATCHING_NAME),
            Some(-40),
            near_expiry,
        ));
        assert_eq!(
            model.candidate_admission(generation, "peripheral-a", near_expiry),
            Some(admission)
        );
        assert!(model.has_admission(generation, "peripheral-a", admission, near_expiry));
        assert!(model.apply_metadata(
            generation,
            admission,
            "peripheral-a",
            Some("Updated"),
            Some(-41),
            near_expiry,
        ));

        assert!(model.prune_expired(base + CANDIDATE_TTL));
        assert!(model.view().devices.is_empty());
        assert!(model.view().selected_device.is_none());
    }

    #[test]
    fn fresh_protocol_advertisement_extends_candidate_ttl() {
        let (mut model, generation) = scanning_model();
        let base = Instant::now();
        let admission = admit(&mut model, generation, "peripheral-a", base);
        let renewed = base + Duration::from_secs(8);

        assert_eq!(
            advertise(
                &mut model,
                generation,
                "peripheral-a",
                &[protocol()],
                renewed
            ),
            AdvertisementOutcome::Present
        );
        assert_eq!(
            model.candidate_admission(
                generation,
                "peripheral-a",
                base + CANDIDATE_TTL + Duration::from_secs(1),
            ),
            Some(admission)
        );
        assert_eq!(model.view().devices.len(), 1);

        assert!(model.prune_expired(renewed + CANDIDATE_TTL));
        assert!(model.view().devices.is_empty());
    }

    #[test]
    fn expiry_requires_new_admission_and_rejects_stale_metadata() {
        let (mut model, generation) = scanning_model();
        let base = Instant::now();
        let first = admit(&mut model, generation, "peripheral-a", base);
        assert!(model.select("peripheral-a", base).is_ok());
        let expired_at = base + CANDIDATE_TTL;

        assert!(model.prune_expired(expired_at));
        assert!(model.view().devices.is_empty());
        assert!(model.view().selected_device.is_none());

        let second = admit(&mut model, generation, "peripheral-a", expired_at);
        assert_ne!(first, second);
        assert!(!model.apply_metadata(
            generation,
            first,
            "peripheral-a",
            Some("stale"),
            Some(-70),
            expired_at,
        ));
        assert!(model.apply_metadata(
            generation,
            second,
            "peripheral-a",
            Some("fresh"),
            Some(-55),
            expired_at,
        ));

        let view = model.view();
        assert_eq!(view.devices.len(), 1);
        assert_eq!(view.devices[0].name.as_deref(), Some("fresh"));
        assert_eq!(view.devices[0].rssi, Some(-55));
        assert!(!view.devices[0].verified);
    }

    #[test]
    fn candidate_expiry_releases_discovery_capacity() {
        let (mut model, generation) = scanning_model();
        let base = Instant::now();
        for index in 0..MAX_DISCOVERED_DEVICES {
            let _ = admit(&mut model, generation, &format!("device-{index}"), base);
        }
        assert_eq!(
            advertise(&mut model, generation, "overflow", &[protocol()], base),
            AdvertisementOutcome::Ignored
        );
        let expired_at = base + CANDIDATE_TTL;
        assert!(model.prune_expired(expired_at));
        assert!(model.view().devices.is_empty());

        assert!(matches!(
            advertise(
                &mut model,
                generation,
                "overflow",
                &[protocol()],
                expired_at
            ),
            AdvertisementOutcome::Added(_)
        ));
        assert_eq!(model.view().devices.len(), 1);
        assert_eq!(model.view().devices[0].id, "overflow");
    }

    #[test]
    fn view_prunes_expired_candidates_without_initializing_bluetooth() {
        let discovery = DeviceDiscovery::default();
        let now = Instant::now();
        {
            let mut runtime = discovery.inner.state.lock().unwrap();
            let generation = runtime.model.prepare_scan();
            assert!(runtime.model.finish_scan(generation));
            let outcome = runtime.model.on_services_advertisement(
                generation,
                "peripheral-a",
                &[protocol()],
                protocol(),
                now,
            );
            assert!(matches!(outcome, AdvertisementOutcome::Added(_)));
            assert!(runtime.model.select("peripheral-a", now).is_ok());
            runtime.model.devices[0].last_advertised_at = now
                .checked_sub(CANDIDATE_TTL + Duration::from_secs(1))
                .expect("test clock must have enough monotonic history");
        }

        let view = discovery.view();
        assert!(view.scanning);
        assert!(view.devices.is_empty());
        assert!(view.selected_device.is_none());
        assert!(discovery.inner.state.lock().unwrap().adapter.is_none());
    }

    #[test]
    fn stop_clear_and_new_scan_fence_stale_events_and_property_results() {
        let (mut model, generation) = scanning_model();
        let now = Instant::now();
        let admission = admit(&mut model, generation, "peripheral-a", now);
        assert!(model.select("peripheral-a", now).is_ok());

        model.stop();
        assert!(!model.scanning);
        assert!(model.view().devices.is_empty());
        assert!(model.view().selected_device.is_none());
        assert_eq!(
            advertise(&mut model, generation, "peripheral-a", &[protocol()], now),
            AdvertisementOutcome::Ignored
        );
        assert!(!model.apply_metadata(
            generation,
            admission,
            "peripheral-a",
            Some("late"),
            None,
            now,
        ));
        assert!(model.view().devices.is_empty());

        let newer_generation = model.prepare_scan();
        assert_ne!(newer_generation, generation);
        assert!(model.finish_scan(newer_generation));
        assert_eq!(
            advertise(&mut model, generation, "peripheral-a", &[protocol()], now),
            AdvertisementOutcome::Ignored
        );
        assert!(!model.apply_metadata(
            newer_generation,
            admission,
            "peripheral-a",
            Some("late"),
            None,
            now,
        ));
        assert!(model.view().devices.is_empty());
    }

    #[test]
    fn adapter_failures_and_stream_end_clear_state_with_chinese_errors() {
        assert_eq!(adapter_state_failure(CentralState::PoweredOn), None);
        let powered_off = adapter_state_failure(CentralState::PoweredOff).unwrap();
        let unknown = adapter_state_failure(CentralState::Unknown).unwrap();
        assert!(contains_chinese(powered_off));
        assert!(contains_chinese(unknown));
        assert!(contains_chinese(ERROR_DISCOVERY_INTERRUPTED));

        let (mut model, generation) = scanning_model();
        let now = Instant::now();
        let _ = admit(&mut model, generation, "peripheral-a", now);
        assert!(model.select("peripheral-a", now).is_ok());
        assert!(model.fail(generation, ERROR_DISCOVERY_INTERRUPTED));

        let view = model.view();
        assert!(!view.scanning);
        assert!(view.devices.is_empty());
        assert!(view.selected_device.is_none());
        assert_eq!(view.error.as_deref(), Some(ERROR_DISCOVERY_INTERRUPTED));
        assert!(!model.fail(generation, "late failure"));
        assert_eq!(
            advertise(&mut model, generation, "peripheral-a", &[protocol()], now),
            AdvertisementOutcome::Ignored
        );
    }

    #[test]
    fn names_are_sanitized_and_bounded_without_becoming_trust() {
        let (mut model, generation) = scanning_model();
        let now = Instant::now();
        let admission = admit(&mut model, generation, "peripheral-a", now);
        assert!(model.apply_metadata(
            generation,
            admission,
            "peripheral-a",
            Some("  Islet\u{0000} Pet\n  "),
            None,
            now,
        ));
        assert_eq!(model.view().devices[0].name.as_deref(), Some("Islet Pet"));

        let long_name = "名".repeat(MAX_NAME_CHARS + 20);
        assert!(model.apply_metadata(
            generation,
            admission,
            "peripheral-a",
            Some(&long_name),
            None,
            now,
        ));
        let stored = model.view().devices[0].name.clone().unwrap();
        assert_eq!(stored.chars().count(), MAX_NAME_CHARS);
        assert!(!model.view().devices[0].verified);
    }

    #[test]
    fn view_serializes_as_camel_case_and_always_reports_unverified() {
        let (mut model, generation) = scanning_model();
        let now = Instant::now();
        let admission = admit(&mut model, generation, "peripheral-a", now);
        assert!(model.apply_metadata(
            generation,
            admission,
            "peripheral-a",
            Some(MATCHING_NAME),
            None,
            now,
        ));
        assert!(model.select("peripheral-a", now).is_ok());

        let value = serde_json::to_value(model.view()).unwrap();
        assert_eq!(
            value,
            json!({
                "scanning": true,
                "devices": [{
                    "id": "peripheral-a",
                    "name": MATCHING_NAME,
                    "rssi": null,
                    "verified": false
                }],
                "selectedDevice": {
                    "id": "peripheral-a",
                    "name": MATCHING_NAME,
                    "verified": false
                },
                "error": null
            })
        );
    }

    #[test]
    fn selection_requires_a_current_candidate_without_touching_bluetooth() {
        let discovery = DeviceDiscovery::default();
        let now = Instant::now();
        {
            let mut runtime = discovery.inner.state.lock().unwrap();
            let generation = runtime.model.prepare_scan();
            assert!(runtime.model.finish_scan(generation));
            let admission = runtime.model.on_services_advertisement(
                generation,
                "peripheral-a",
                &[protocol()],
                protocol(),
                now,
            );
            assert!(matches!(admission, AdvertisementOutcome::Added(_)));
            assert!(runtime.adapter.is_none());
        }

        assert_eq!(
            discovery.select("missing").unwrap_err(),
            ERROR_SELECTION_MISSING
        );
        let view = discovery.select("peripheral-a").unwrap();
        assert_eq!(view.selected_device.as_ref().unwrap().id, "peripheral-a");
        assert!(!view.selected_device.as_ref().unwrap().verified);
        assert!(discovery.inner.state.lock().unwrap().adapter.is_none());
    }

    #[tokio::test]
    async fn scan_start_timeout_leaves_discovery_available_for_retry() {
        let discovery = DeviceDiscovery::default();
        let result = discovery
            .start_with(std::future::pending(), Duration::ZERO, false)
            .await;
        assert_eq!(result.unwrap_err(), ERROR_SCAN_START_TIMEOUT);
        let view = discovery.view();
        assert!(!view.scanning);
        assert_eq!(view.error.as_deref(), Some(ERROR_SCAN_START_TIMEOUT));

        let retry = discovery
            .start_with(
                async { Err("adapter unavailable".to_string()) },
                Duration::from_secs(1),
                false,
            )
            .await;
        assert_eq!(retry.unwrap_err(), "adapter unavailable");
        assert_eq!(
            discovery.view().error.as_deref(),
            Some("adapter unavailable")
        );
        assert!(discovery.stop().await.error.is_none());
    }

    #[tokio::test]
    async fn manual_scan_survives_automatic_scan_cleanup() {
        let discovery = DeviceDiscovery::default();
        {
            let mut runtime = discovery.inner.state.lock().unwrap();
            let generation = runtime.model.prepare_scan();
            assert!(runtime.model.finish_scan(generation));
            runtime.automatic = true;
        }
        discovery
            .start_with(std::future::pending(), Duration::ZERO, false)
            .await
            .unwrap();
        discovery.stop_automatic().await;
        assert!(discovery.view().scanning);
    }

    #[tokio::test]
    async fn stop_and_clear_are_safe_without_bluetooth() {
        let discovery = DeviceDiscovery::default();
        let stopped = discovery.stop().await;
        assert!(!stopped.scanning);
        assert!(stopped.devices.is_empty());
        assert!(stopped.error.is_none());
        let cleared = discovery.clear().await;
        assert!(!cleared.scanning);
        assert!(cleared.devices.is_empty());
        assert!(discovery.inner.state.lock().unwrap().adapter.is_none());
    }

    #[test]
    fn production_source_has_no_link_attach_or_answer_forwarding_path() {
        let production = include_str!("discovery.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        let code = production
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");

        for method in [
            "connect",
            "disconnect",
            "is_connected",
            "discover_services",
            "read",
            "write",
            "subscribe",
            "unsubscribe",
            "notifications",
            "read_rssi",
            "clear_peripherals",
            "attach",
        ] {
            let needle = format!(".{method}(");
            assert!(
                !code.contains(&needle),
                "production discovery source must not call {needle}"
            );
        }
        for symbol in [
            "DeviceManager",
            "DeviceTransport",
            "pending_replies",
            "ingress",
        ] {
            assert!(
                !code.contains(symbol),
                "production discovery source must not reference {symbol}"
            );
        }
    }
}
