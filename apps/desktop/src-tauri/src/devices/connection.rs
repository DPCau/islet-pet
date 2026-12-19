//! Explicit connection to one discovered peripheral.
//!
//! Advertisement metadata is never enough to attach a transport. We connect
//! only after the user's selection, require the exact protocol service and its
//! write/indicate characteristics, and subscribe to the secure indication
//! characteristic before `DeviceManager` sees a transport. The firmware makes
//! both the control characteristic and the subscription descriptor require an
//! encrypted, MITM-authenticated link. CoreBluetooth owns the system pairing
//! prompt; the user enters the six-digit code shown on the board.
//!
//! Version 2 also performs a TLS handshake and requires a pinned peer or
//! confirmation of the shared exporter code before exchanging content.

use super::DeviceTransport;
use super::SelectedTarget;
use super::{companion, secure};
use crate::state::AppState;
use btleplug::api::{
    Central as _, CharPropFlags, Characteristic, Peripheral as _, Service, ValueNotification,
    WriteType,
};
use btleplug::platform::Peripheral;
use futures::{Stream, StreamExt};
use islet_device_protocol::{DESKTOP_WRITE_UUID, DEVICE_INDICATE_UUID, SERVICE_UUID};
use serde::Serialize;
use std::collections::BTreeSet;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::sync::{mpsc, watch, Mutex as AsyncMutex};
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(15);
const SUBSCRIBE_TIMEOUT: Duration = Duration::from_secs(90);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const PRESENCE_CHECK_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum DeviceLinkState {
    #[default]
    Disconnected,
    Connecting,
    AwaitingPairing,
    Connected,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeviceLinkView {
    pub state: DeviceLinkState,
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    /// True only after the secured indication subscription succeeded and a
    /// transport was attached. This is not a cryptographic identity proof.
    pub verified: bool,
    pub error: Option<String>,
}

#[derive(Clone, Default)]
pub struct DeviceLink {
    inner: Arc<LinkInner>,
}

#[derive(Default)]
struct LinkInner {
    record: StdMutex<LinkRecord>,
    lifecycle: AsyncMutex<()>,
}

#[derive(Default)]
struct LinkRecord {
    generation: u64,
    view: DeviceLinkView,
    cancel: Option<watch::Sender<bool>>,
}

enum ConnectFailure {
    Cancelled,
    Failed(String),
}

enum SessionExit {
    Cancelled,
    Failed(String),
}

struct GattTransport {
    value_bytes: usize,
    incoming: mpsc::UnboundedReceiver<Vec<u8>>,
    outgoing: mpsc::UnboundedSender<Vec<u8>>,
}

impl DeviceTransport for GattTransport {
    fn value_bytes(&self) -> usize {
        self.value_bytes
    }

    fn write_frame(&mut self, frame: &[u8]) -> io::Result<()> {
        if frame.len() > self.value_bytes {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.outgoing.send(frame.to_vec()).map_err(|_| {
            io::Error::new(
                io::ErrorKind::BrokenPipe,
                "device link writer is no longer running",
            )
        })
    }

    fn read_frame(&mut self) -> io::Result<Option<Vec<u8>>> {
        match self.incoming.try_recv() {
            Ok(value) => Ok(Some(value)),
            Err(mpsc::error::TryRecvError::Empty) => Ok(None),
            Err(mpsc::error::TryRecvError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }
}

impl DeviceLink {
    pub fn view(&self) -> DeviceLinkView {
        self.inner.record.lock().unwrap().view.clone()
    }

    /// The caller must first capture the target from an explicit selection.
    pub(crate) async fn connect(
        &self,
        state: Arc<AppState>,
        target: SelectedTarget,
    ) -> Result<DeviceLinkView, String> {
        self.connect_inner(state, target, None).await
    }

    pub(crate) async fn reconnect(
        &self,
        state: Arc<AppState>,
        target: SelectedTarget,
        pin: [u8; 32],
    ) -> Result<DeviceLinkView, String> {
        self.connect_inner(state, target, Some(pin)).await
    }

    async fn connect_inner(
        &self,
        state: Arc<AppState>,
        target: SelectedTarget,
        pin: Option<[u8; 32]>,
    ) -> Result<DeviceLinkView, String> {
        let _activity = state
            .updates
            .activity
            .try_read()
            .map_err(|_| "正在安装更新")?;
        let _lifecycle = self.inner.lifecycle.lock().await;
        if let Some(pin) = pin {
            if !state.device_trust.binding().is_some_and(|entry| {
                !entry.paused && entry.pin == pin && entry.device_id == target.device_id
            }) {
                return Err("自动重连已暂停".into());
            }
        }
        let (generation, cancel_rx) = {
            let mut record = self.inner.record.lock().unwrap();
            if matches!(
                record.view.state,
                DeviceLinkState::Connecting
                    | DeviceLinkState::AwaitingPairing
                    | DeviceLinkState::Connected
            ) {
                return Err("请先断开当前设备连接".to_string());
            }
            record.generation = record.generation.wrapping_add(1).max(1);
            let (cancel_tx, cancel_rx) = watch::channel(false);
            record.cancel = Some(cancel_tx);
            record.view = DeviceLinkView {
                state: DeviceLinkState::Connecting,
                device_id: Some(target.device_id.clone()),
                device_name: target.name.clone(),
                verified: false,
                error: None,
            };
            (record.generation, cancel_rx)
        };
        state.devices.lock().unwrap().disconnect();
        drop(_lifecycle);

        let link = self.clone();
        let link_state = state.clone();
        tokio::spawn(async move {
            run_connection(link_state, link, target, generation, cancel_rx).await;
        });
        Ok(self.view())
    }

    pub(crate) async fn disconnect(&self, state: &AppState) -> Result<(), String> {
        let _lifecycle = self.inner.lifecycle.lock().await;
        if let Some(mut entry) = state.device_trust.binding() {
            entry.paused = true;
            state
                .device_trust
                .store(&entry)
                .map_err(|_| "无法保存断开状态".to_owned())?;
        }
        *state.device_trust.confirmation.lock().unwrap() = None;
        let cancel = {
            let mut record = self.inner.record.lock().unwrap();
            record.generation = record.generation.wrapping_add(1).max(1);
            record.view = DeviceLinkView::default();
            record.cancel.take()
        };
        if let Some(cancel) = cancel {
            let _ = cancel.send(true);
        }
        state.devices.lock().unwrap().disconnect();
        Ok(())
    }

    pub(super) fn is_current(&self, generation: u64) -> bool {
        self.inner.record.lock().unwrap().generation == generation
    }

    fn waiting_for_pairing(&self, generation: u64) {
        let mut record = self.inner.record.lock().unwrap();
        if record.generation == generation && record.view.state == DeviceLinkState::Connecting {
            record.view.state = DeviceLinkState::AwaitingPairing;
        }
    }

    async fn attach_if_current(
        &self,
        state: &AppState,
        generation: u64,
        transport: GattTransport,
    ) -> Result<(), ConnectFailure> {
        let _lifecycle = self.inner.lifecycle.lock().await;
        {
            let record = self.inner.record.lock().unwrap();
            if record.generation != generation {
                return Err(ConnectFailure::Cancelled);
            }
        }
        let attached = state.devices.lock().unwrap().attach(transport);
        if let Err(error) = attached {
            return Err(ConnectFailure::Failed(format!(
                "设备链路参数无效，未建立同步：{error}"
            )));
        }
        let stale = {
            let mut record = self.inner.record.lock().unwrap();
            if record.generation != generation {
                true
            } else {
                record.view.state = DeviceLinkState::Connected;
                record.view.verified = true;
                record.view.error = None;
                false
            }
        };
        if stale {
            state.devices.lock().unwrap().disconnect();
            return Err(ConnectFailure::Cancelled);
        }
        Ok(())
    }

    pub(super) async fn trusted(
        &self,
        state: &AppState,
        generation: u64,
        binding: secure::Binding,
    ) -> Result<bool, String> {
        let _lifecycle = self.inner.lifecycle.lock().await;
        let mut record = self.inner.record.lock().unwrap();
        if record.generation != generation {
            return Ok(false);
        }
        let mut confirmation = state.device_trust.confirmation.lock().unwrap();
        let existing = state
            .device_trust
            .binding()
            .is_some_and(|i| i.pin == binding.pin && i.device_id == binding.device_id);
        if !existing
            && !confirmation
                .as_ref()
                .is_some_and(|i| i.generation == generation && i.accepted)
        {
            return Ok(false);
        }
        state
            .device_trust
            .store(&binding)
            .map_err(|_| "无法保存设备信任".to_owned())?;
        *confirmation = None;
        record.view.state = DeviceLinkState::Connected;
        record.view.verified = true;
        Ok(true)
    }

    pub(super) fn fail(&self, generation: u64, message: String) {
        let mut record = self.inner.record.lock().unwrap();
        if record.generation != generation {
            return;
        }
        record.view.state = DeviceLinkState::Error;
        record.view.verified = false;
        record.view.error = Some(message);
        record.cancel = None;
    }

    /// Called by the sync ticker when the protocol layer rejects the transport.
    /// A stale session is ignored; only an attached link can transition to Error.
    pub fn transport_failed(&self) {
        let cancel = {
            let mut record = self.inner.record.lock().unwrap();
            if record.view.state != DeviceLinkState::Connected {
                return;
            }
            record.generation = record.generation.wrapping_add(1).max(1);
            record.view.state = DeviceLinkState::Error;
            record.view.verified = false;
            record.view.error = Some("设备同步协议出错，连接已断开".to_string());
            record.cancel.take()
        };
        if let Some(cancel) = cancel {
            let _ = cancel.send(true);
        }
    }
}

async fn run_connection(
    state: Arc<AppState>,
    link: DeviceLink,
    target: SelectedTarget,
    generation: u64,
    mut cancel: watch::Receiver<bool>,
) {
    let (peripheral, write, mut notifications, mtu, value_bytes, v2) =
        match establish(&link, &target, generation, &mut cancel).await {
            Ok(established) => established,
            Err(ConnectFailure::Cancelled) => return,
            Err(ConnectFailure::Failed(message)) => {
                link.fail(generation, message);
                return;
            }
        };

    eprintln!(
        "[islet-pet] BLE link secured, ATT MTU {mtu}, value bytes {value_bytes}, device {}",
        target.device_id
    );
    if v2 {
        let result = companion::run(
            &state,
            &peripheral,
            &write,
            &mut notifications,
            &mut cancel,
            &target.device_id,
            generation,
            value_bytes,
        )
        .await;
        let _ = peripheral.disconnect().await;
        let mut confirmation = state.device_trust.confirmation.lock().unwrap();
        if confirmation
            .as_ref()
            .is_some_and(|item| item.generation == generation)
        {
            *confirmation = None;
        }
        drop(confirmation);
        if let Err(error) = result {
            link.fail(generation, error);
        }
        return;
    }
    if state
        .device_trust
        .binding()
        .is_some_and(|binding| binding.device_id == target.device_id)
    {
        let _ = peripheral.disconnect().await;
        link.fail(generation, "已信任设备缺少安全通道".into());
        return;
    }
    let (incoming_tx, incoming_rx) = mpsc::unbounded_channel();
    let (outgoing_tx, mut outgoing_rx) = mpsc::unbounded_channel();
    let transport = GattTransport {
        value_bytes,
        incoming: incoming_rx,
        outgoing: outgoing_tx,
    };
    if let Err(failure) = link.attach_if_current(&state, generation, transport).await {
        let _ = peripheral.disconnect().await;
        if let ConnectFailure::Failed(message) = failure {
            link.fail(generation, message);
        }
        return;
    }

    let exit = run_session(
        &peripheral,
        &write,
        &mut notifications,
        &mut outgoing_rx,
        &mut cancel,
        incoming_tx,
        value_bytes,
    )
    .await;
    let _ = peripheral.disconnect().await;
    if let SessionExit::Failed(message) = exit {
        link.fail(generation, message);
    }
}

async fn establish(
    link: &DeviceLink,
    target: &SelectedTarget,
    generation: u64,
    cancel: &mut watch::Receiver<bool>,
) -> Result<
    (
        Peripheral,
        Characteristic,
        Pin<Box<dyn Stream<Item = ValueNotification> + Send>>,
        u16,
        usize,
        bool,
    ),
    ConnectFailure,
> {
    let peripheral = guarded(
        target.adapter.peripheral(&target.id),
        Duration::from_secs(5),
        cancel,
        "获取蓝牙设备超时，请重新扫描",
        "无法访问所选蓝牙设备，请重新扫描",
    )
    .await?;
    match setup_connected(link, &peripheral, generation, cancel).await {
        Ok((write, notifications, mtu, value_bytes, v2)) => {
            Ok((peripheral, write, notifications, mtu, value_bytes, v2))
        }
        Err(failure) => {
            let _ = peripheral.disconnect().await;
            Err(failure)
        }
    }
}

async fn setup_connected(
    link: &DeviceLink,
    peripheral: &Peripheral,
    generation: u64,
    cancel: &mut watch::Receiver<bool>,
) -> Result<
    (
        Characteristic,
        Pin<Box<dyn Stream<Item = ValueNotification> + Send>>,
        u16,
        usize,
        bool,
    ),
    ConnectFailure,
> {
    guarded(
        peripheral.connect_with_timeout(CONNECT_TIMEOUT),
        CONNECT_TIMEOUT + Duration::from_secs(1),
        cancel,
        "连接设备超时，请确认设备已上电并处于可连接状态",
        "连接设备失败，请确认设备已上电且未被其他电脑占用",
    )
    .await?;
    guarded(
        peripheral.discover_services_with_timeout(DISCOVERY_TIMEOUT),
        DISCOVERY_TIMEOUT + Duration::from_secs(1),
        cancel,
        "发现设备服务超时",
        "发现设备服务失败，设备可能已断开",
    )
    .await?;

    let service_uuid = Uuid::parse_str(SERVICE_UUID).expect("valid service UUID");
    let write_uuid = Uuid::parse_str(DESKTOP_WRITE_UUID).expect("valid write UUID");
    let indicate_uuid = Uuid::parse_str(DEVICE_INDICATE_UUID).expect("valid indicate UUID");
    let services = peripheral.services();
    let (write, indicate) =
        validate_protocol_service(&services, service_uuid, write_uuid, indicate_uuid)?;

    let capability = Uuid::parse_str(secure::CAPABILITY_UUID).unwrap();
    let v2 = services
        .iter()
        .filter(|service| service.uuid == service_uuid)
        .flat_map(|service| &service.characteristics)
        .any(|ch| ch.uuid == capability);

    let mut notifications = guarded(
        peripheral.notifications(),
        Duration::from_secs(5),
        cancel,
        "订阅设备状态通道超时",
        "无法创建设备状态通知通道",
    )
    .await?;
    link.waiting_for_pairing(generation);
    guarded(
        peripheral.subscribe(&indicate),
        SUBSCRIBE_TIMEOUT,
        cancel,
        "等待系统配对超时，请重新连接；配对码以板端显示为准",
        "系统配对或启用状态指示失败，请重试并在系统提示时输入板端 6 位配对码",
    )
    .await?;

    // CoreBluetooth can retain the old characteristic list across an app-only
    // firmware update. An old receiver ignores this probe and stays on v1.
    let v2 = if v2 {
        true
    } else {
        let setup = async {
            peripheral
                .write(&write, &[secure::CAPABILITY_PROBE], WriteType::WithResponse)
                .await
                .ok()?;
            while let Some(n) = notifications.next().await {
                if n.uuid == indicate.uuid && n.value == [secure::CAPABILITY_PROBE, 2] {
                    return Some(());
                }
            }
            None
        };
        tokio::select! {
            _ = wait_cancelled(cancel) => return Err(ConnectFailure::Cancelled),
            result = tokio::time::timeout(Duration::from_secs(2), setup) => matches!(result, Ok(Some(()))),
        }
    };
    let mtu = peripheral.mtu();
    let value_bytes = value_bytes_for_mtu(mtu);
    Ok((write, notifications, mtu, value_bytes, v2))
}

fn validation_failed(message: &str) -> ConnectFailure {
    ConnectFailure::Failed(message.to_string())
}

fn validate_protocol_service(
    services: &BTreeSet<Service>,
    service_uuid: Uuid,
    write_uuid: Uuid,
    indicate_uuid: Uuid,
) -> Result<(Characteristic, Characteristic), ConnectFailure> {
    let mut matching_services = services
        .iter()
        .filter(|service| service.uuid == service_uuid);
    let service = matching_services
        .next()
        .ok_or_else(|| validation_failed("设备未提供 Islet Pet 协议服务"))?;
    if matching_services.next().is_some() {
        return Err(validation_failed("设备协议服务重复，已拒绝连接"));
    }
    let mut writes = service
        .characteristics
        .iter()
        .filter(|characteristic| characteristic.uuid == write_uuid);
    let write = match (writes.next(), writes.next()) {
        (Some(characteristic), None)
            if characteristic.properties.contains(CharPropFlags::WRITE) =>
        {
            characteristic.clone()
        }
        (Some(_), None) => return Err(validation_failed("设备控制特征不支持可靠写入，已拒绝连接")),
        _ => return Err(validation_failed("设备控制特征缺失或重复，已拒绝连接")),
    };
    let mut indications = service
        .characteristics
        .iter()
        .filter(|characteristic| characteristic.uuid == indicate_uuid);
    let indicate = match (indications.next(), indications.next()) {
        (Some(characteristic), None)
            if characteristic.properties.contains(CharPropFlags::INDICATE) =>
        {
            characteristic.clone()
        }
        (Some(_), None) => return Err(validation_failed("设备状态特征不支持确认指示，已拒绝连接")),
        _ => return Err(validation_failed("设备状态特征缺失或重复，已拒绝连接")),
    };
    Ok((write, indicate))
}

fn value_bytes_for_mtu(mtu: u16) -> usize {
    usize::from(mtu.saturating_sub(3)).clamp(20, 512)
}

async fn run_session(
    peripheral: &Peripheral,
    write: &Characteristic,
    notifications: &mut Pin<Box<dyn Stream<Item = ValueNotification> + Send>>,
    outgoing: &mut mpsc::UnboundedReceiver<Vec<u8>>,
    cancel: &mut watch::Receiver<bool>,
    incoming: mpsc::UnboundedSender<Vec<u8>>,
    value_bytes: usize,
) -> SessionExit {
    let indicate_uuid = Uuid::parse_str(DEVICE_INDICATE_UUID).expect("valid indicate UUID");
    let mut presence = tokio::time::interval(PRESENCE_CHECK_INTERVAL);
    presence.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            _ = wait_cancelled(cancel) => return SessionExit::Cancelled,
            _ = presence.tick() => {
                match peripheral.is_connected().await {
                    Ok(true) => {}
                    Ok(false) => return SessionExit::Failed("设备连接已断开".to_string()),
                    Err(_) => return SessionExit::Failed("无法确认设备连接状态，连接已断开".to_string()),
                }
            }
            frame = outgoing.recv() => {
                let Some(frame) = frame else {
                    return SessionExit::Failed("桌面设备链路已关闭".to_string());
                };
                if frame.is_empty() || frame.len() > value_bytes {
                    return SessionExit::Failed("写入设备的分片长度不合法".to_string());
                }
                let write_result = tokio::select! {
                    biased;
                    _ = wait_cancelled(cancel) => return SessionExit::Cancelled,
                    result = tokio::time::timeout(
                        WRITE_TIMEOUT,
                        peripheral.write(write, &frame, WriteType::WithResponse),
                    ) => result,
                };
                match write_result {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => {
                        eprintln!("[islet-pet] BLE write failed: {error}");
                        return SessionExit::Failed("写入设备失败，连接已断开".to_string());
                    }
                    Err(_) => return SessionExit::Failed("写入设备超时，连接已断开".to_string()),
                }
            }
            notification = notifications.next() => {
                let Some(notification) = notification else {
                    return SessionExit::Failed("设备状态通知通道已结束".to_string());
                };
                if notification.uuid != indicate_uuid {
                    continue;
                }
                if notification.value.is_empty() || notification.value.len() > value_bytes {
                    return SessionExit::Failed("设备状态通知长度超出协商范围".to_string());
                }
                if incoming.send(notification.value).is_err() {
                    return SessionExit::Failed("桌面设备状态通道已关闭".to_string());
                }
            }
        }
    }
}

pub(super) async fn wait_cancelled(cancel: &mut watch::Receiver<bool>) {
    if *cancel.borrow() {
        return;
    }
    let _ = cancel.changed().await;
}

async fn guarded<T, F>(
    future: F,
    timeout: Duration,
    cancel: &mut watch::Receiver<bool>,
    timeout_message: &str,
    failure_message: &str,
) -> Result<T, ConnectFailure>
where
    F: Future<Output = Result<T, btleplug::Error>>,
{
    tokio::select! {
        biased;
        _ = wait_cancelled(cancel) => Err(ConnectFailure::Cancelled),
        result = tokio::time::timeout(timeout, future) => match result {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(error)) => {
                eprintln!("[islet-pet] BLE operation failed: {error}");
                Err(ConnectFailure::Failed(failure_message.to_string()))
            }
            Err(_) => Err(ConnectFailure::Failed(timeout_message.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn characteristic(uuid: Uuid, properties: CharPropFlags) -> Characteristic {
        Characteristic {
            uuid,
            service_uuid: Uuid::parse_str(SERVICE_UUID).unwrap(),
            properties,
            descriptors: BTreeSet::new(),
        }
    }

    fn service(
        uuid: Uuid,
        primary: bool,
        characteristics: impl IntoIterator<Item = Characteristic>,
    ) -> Service {
        Service {
            uuid,
            primary,
            characteristics: characteristics.into_iter().collect(),
        }
    }

    fn ids() -> (Uuid, Uuid, Uuid) {
        (
            Uuid::parse_str(SERVICE_UUID).unwrap(),
            Uuid::parse_str(DESKTOP_WRITE_UUID).unwrap(),
            Uuid::parse_str(DEVICE_INDICATE_UUID).unwrap(),
        )
    }

    #[test]
    fn mtu_limits_follow_ble_fragmentation_bounds() {
        assert_eq!(value_bytes_for_mtu(0), 20);
        assert_eq!(value_bytes_for_mtu(23), 20);
        assert_eq!(value_bytes_for_mtu(24), 21);
        assert_eq!(value_bytes_for_mtu(247), 244);
        assert_eq!(value_bytes_for_mtu(515), 512);
        assert_eq!(value_bytes_for_mtu(u16::MAX), 512);
    }

    #[test]
    fn accepts_exact_protocol_service_and_relevant_characteristics() {
        let (service_uuid, write_uuid, indicate_uuid) = ids();
        let write = characteristic(write_uuid, CharPropFlags::WRITE);
        let indicate = characteristic(indicate_uuid, CharPropFlags::INDICATE);
        let unrelated = characteristic(Uuid::new_v4(), CharPropFlags::READ);
        let services = BTreeSet::from([service(
            service_uuid,
            true,
            [write.clone(), indicate.clone(), unrelated],
        )]);
        let (found_write, found_indicate) =
            validate_protocol_service(&services, service_uuid, write_uuid, indicate_uuid)
                .unwrap_or_else(|_| panic!("valid service should be accepted"));
        assert_eq!(found_write, write);
        assert_eq!(found_indicate, indicate);
    }

    #[test]
    fn rejects_missing_or_ambiguous_service() {
        let (service_uuid, write_uuid, indicate_uuid) = ids();
        let write = characteristic(write_uuid, CharPropFlags::WRITE);
        let indicate = characteristic(indicate_uuid, CharPropFlags::INDICATE);

        let missing = BTreeSet::new();
        assert!(matches!(
            validate_protocol_service(&missing, service_uuid, write_uuid, indicate_uuid),
            Err(ConnectFailure::Failed(message)) if message.contains("未提供")
        ));

        let duplicate = BTreeSet::from([
            service(service_uuid, true, [write.clone(), indicate.clone()]),
            service(service_uuid, false, [write, indicate]),
        ]);
        assert!(matches!(
            validate_protocol_service(&duplicate, service_uuid, write_uuid, indicate_uuid),
            Err(ConnectFailure::Failed(message)) if message.contains("重复")
        ));
    }

    #[test]
    fn rejects_characteristic_without_required_properties() {
        let (service_uuid, write_uuid, indicate_uuid) = ids();
        let indicate = characteristic(indicate_uuid, CharPropFlags::INDICATE);
        let write_without_response =
            characteristic(write_uuid, CharPropFlags::WRITE_WITHOUT_RESPONSE);
        let services = BTreeSet::from([service(
            service_uuid,
            true,
            [write_without_response, indicate],
        )]);
        assert!(matches!(
            validate_protocol_service(&services, service_uuid, write_uuid, indicate_uuid),
            Err(ConnectFailure::Failed(message)) if message.contains("可靠写入")
        ));

        let write = characteristic(write_uuid, CharPropFlags::WRITE);
        let notify_only = characteristic(indicate_uuid, CharPropFlags::NOTIFY);
        let services = BTreeSet::from([service(service_uuid, true, [write, notify_only])]);
        assert!(matches!(
            validate_protocol_service(&services, service_uuid, write_uuid, indicate_uuid),
            Err(ConnectFailure::Failed(message)) if message.contains("确认指示")
        ));
    }

    #[test]
    fn rejects_duplicate_write_or_indicate_characteristics() {
        let (service_uuid, write_uuid, indicate_uuid) = ids();
        let indicate = characteristic(indicate_uuid, CharPropFlags::INDICATE);
        let services = BTreeSet::from([service(
            service_uuid,
            true,
            [
                characteristic(write_uuid, CharPropFlags::WRITE),
                characteristic(
                    write_uuid,
                    CharPropFlags::WRITE | CharPropFlags::WRITE_WITHOUT_RESPONSE,
                ),
                indicate.clone(),
            ],
        )]);
        assert!(matches!(
            validate_protocol_service(&services, service_uuid, write_uuid, indicate_uuid),
            Err(ConnectFailure::Failed(message)) if message.contains("缺失或重复")
        ));

        let write = characteristic(write_uuid, CharPropFlags::WRITE);
        let services = BTreeSet::from([service(
            service_uuid,
            true,
            [
                write,
                indicate,
                characteristic(indicate_uuid, CharPropFlags::INDICATE | CharPropFlags::READ),
            ],
        )]);
        assert!(matches!(
            validate_protocol_service(&services, service_uuid, write_uuid, indicate_uuid),
            Err(ConnectFailure::Failed(message)) if message.contains("缺失或重复")
        ));
    }

    #[test]
    fn gatt_transport_enforces_mtu_and_reports_closed_channels() {
        let (incoming_tx, incoming_rx) = mpsc::unbounded_channel();
        let (outgoing_tx, mut outgoing_rx) = mpsc::unbounded_channel();
        let mut transport = GattTransport {
            value_bytes: 20,
            incoming: incoming_rx,
            outgoing: outgoing_tx,
        };
        assert_eq!(transport.value_bytes(), 20);
        assert_eq!(transport.read_frame().unwrap(), None);

        incoming_tx.send(vec![1, 2, 3]).unwrap();
        assert_eq!(transport.read_frame().unwrap(), Some(vec![1, 2, 3]));

        assert_eq!(
            transport.write_frame(&[0; 21]).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        transport.write_frame(&[4; 20]).unwrap();
        assert_eq!(outgoing_rx.try_recv().unwrap(), vec![4; 20]);

        drop(outgoing_rx);
        assert_eq!(
            transport.write_frame(&[4]).unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
        drop(incoming_tx);
        assert_eq!(
            transport.read_frame().unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
    }

    #[test]
    fn protocol_failure_only_affects_an_attached_link_and_cancels_it() {
        let link = DeviceLink::default();
        link.transport_failed();
        assert_eq!(link.view().state, DeviceLinkState::Disconnected);

        let (cancel_tx, cancel_rx) = watch::channel(false);
        {
            let mut record = link.inner.record.lock().unwrap();
            record.generation = 7;
            record.cancel = Some(cancel_tx);
            record.view = DeviceLinkView {
                state: DeviceLinkState::Connected,
                device_id: Some("device".into()),
                device_name: Some("Islet Pet".into()),
                verified: true,
                error: None,
            };
        }
        link.transport_failed();
        let view = link.view();
        assert_eq!(view.state, DeviceLinkState::Error);
        assert!(!view.verified);
        assert!(view.error.unwrap().contains("协议"));
        assert!(*cancel_rx.borrow());
        assert_eq!(link.inner.record.lock().unwrap().generation, 8);
    }

    #[test]
    fn stale_connection_task_cannot_overwrite_newer_state() {
        let link = DeviceLink::default();
        {
            let mut record = link.inner.record.lock().unwrap();
            record.generation = 4;
            record.view.state = DeviceLinkState::Connecting;
        }
        link.fail(3, "旧任务错误".into());
        assert_eq!(link.view().state, DeviceLinkState::Connecting);
        assert!(link.view().error.is_none());

        link.fail(4, "新任务错误".into());
        let view = link.view();
        assert_eq!(view.state, DeviceLinkState::Error);
        assert!(!view.verified);
        assert_eq!(view.error.as_deref(), Some("新任务错误"));
    }

    #[test]
    fn link_view_serializes_for_the_settings_page() {
        let value = serde_json::to_value(DeviceLinkView::default()).unwrap();
        assert_eq!(value["state"], "disconnected");
        for field in ["deviceId", "deviceName", "verified", "error"] {
            assert!(value.get(field).is_some(), "missing field {field}");
        }
    }
}
