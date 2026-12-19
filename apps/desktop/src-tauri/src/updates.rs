//! Signed update discovery and installation plus the public release fallback.
use crate::{
    settings::{UpdateChannel, APP_VERSION},
    state::{now_ms, AppState},
};
use reqwest::{Client, Proxy, Url};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::{oneshot, RwLock};

const FEED: &str = "https://api.github.com/repos/DPCau/islet-pet/releases?per_page=30";
const RELEASES: &str = "https://github.com/DPCau/islet-pet/releases";
const BAD_PROXY: &str =
    "请输入有效的代理地址和端口，例如 http://127.0.0.1:7897。请勿填写账号或密码。";
const BAD_FEED: &str = "未能读取发布信息，请稍后重试。";
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 3600);
const STALE: &str = "更新信息已过期，请重新检查。";
const BUSY: &str = "正在处理更新，请稍后再试。";
const CANCELLED: &str = "已取消更新，当前版本未改变。";
const ARCHIVE_LIMIT: usize = 128 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", tag = "mode", deny_unknown_fields)]
pub enum UpdateProxy {
    System {},
    Direct {},
    Manual { address: String },
}

impl Default for UpdateProxy {
    fn default() -> Self {
        Self::System {}
    }
}

fn manual_proxy(address: &str) -> Result<Proxy, &'static str> {
    let (scheme, host_port) = address.split_once("://").unwrap_or(("http", address));
    let host_port = host_port.strip_suffix('/').unwrap_or(host_port);
    if !matches!(scheme, "http" | "https" | "socks5" | "socks5h")
        || host_port.len() > 300
        || host_port.contains(['@', '/', '\\', '?', '#', '%'])
        || host_port
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(BAD_PROXY);
    }
    let (host, port) = host_port.rsplit_once(':').ok_or(BAD_PROXY)?;
    if host.is_empty() || !matches!(port.parse::<u16>(), Ok(1..)) {
        return Err(BAD_PROXY);
    }
    let url = Url::parse(&format!("{scheme}://{host_port}")).map_err(|_| BAD_PROXY)?;
    if url.host().is_none() || url.as_str().parse::<axum::http::Uri>().is_err() {
        return Err(BAD_PROXY);
    }
    Proxy::all(url).map_err(|_| BAD_PROXY)
}

impl UpdateProxy {
    pub fn validate(&self) -> Result<(), &'static str> {
        if let Self::Manual { address } = self {
            manual_proxy(address)?;
        }
        Ok(())
    }

    fn client(&self) -> Result<Client, &'static str> {
        self.configure(Client::builder().https_only(true))
    }

    fn configure(&self, builder: reqwest::ClientBuilder) -> Result<Client, &'static str> {
        let builder = builder
            .user_agent("Islet-Pet-Update-Check")
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                let url = attempt.url();
                if attempt.previous().len() <= 3
                    && url.scheme() == "https"
                    && url.port().is_none()
                    && matches!(
                        url.host_str(),
                        Some(
                            "release-assets.githubusercontent.com"
                                | "objects.githubusercontent.com"
                        )
                    )
                {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }))
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(12));
        let builder = match self {
            Self::System {} => builder,
            Self::Direct {} => builder.no_proxy(),
            Self::Manual { address } => builder.no_proxy().proxy(manual_proxy(address)?),
        };
        builder
            .build()
            .map_err(|_| "无法创建网络连接，请检查代理设置。")
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    id: String,
    version: String,
    preview: bool,
    available: bool,
    channel: UpdateChannel,
    notes: Option<String>,
    has_pkg: bool,
    installable: bool,
    reason: Option<String>,
    #[serde(skip)]
    has_manifest: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProgress<'a> {
    phase: &'static str,
    downloaded: u64,
    total: Option<u64>,
    id: &'a str,
    message: Option<&'a str>,
}

struct Candidate {
    info: UpdateInfo,
    update: Option<Update>,
    proxy: UpdateProxy,
}

#[derive(Default)]
pub struct UpdateService {
    // Only the short install phase takes exclusive access. Hooks and BLE remain live during downloads.
    pub activity: RwLock<()>,
    operation: tokio::sync::Mutex<()>,
    candidate: Mutex<Option<Candidate>>,
    cancel: Mutex<Option<oneshot::Sender<()>>>,
    generation: std::sync::atomic::AtomicU64,
}

impl UpdateService {
    pub fn preferences_changed(&self) {
        self.generation
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.candidate.lock().unwrap().take();
        self.cancel.lock().unwrap().take();
    }

    fn selection<T>(
        &self,
        id: &str,
        get: impl FnOnce(&Candidate) -> Option<T>,
    ) -> Result<T, String> {
        self.candidate
            .lock()
            .unwrap()
            .as_ref()
            .filter(|c| c.info.available && c.info.id == id)
            .and_then(get)
            .ok_or_else(|| STALE.into())
    }
}

fn version(tag: &str) -> Option<Version> {
    let v = Version::parse(tag.strip_prefix('v')?).ok()?;
    v.build.is_empty().then_some(v)
}
fn asset(version: &str, name: &str) -> String {
    format!("{RELEASES}/download/v{version}/{name}")
}
fn archive_name(version: &str) -> String {
    format!("Islet-Pet_{version}_aarch64.app.tar.gz")
}
fn pkg_name(version: &str) -> String {
    format!("Islet-Pet-{version}-macOS-arm64.pkg")
}

// GitHub's /latest omits prereleases. Resolve the immutable tag first, including for previews.
fn newest(bytes: &[u8], current: &str, channel: UpdateChannel) -> Result<UpdateInfo, &'static str> {
    let releases: Vec<Release> = serde_json::from_slice(bytes).map_err(|_| BAD_FEED)?;
    let current = Version::parse(current).map_err(|_| BAD_FEED)?;
    let choice = releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| Some((version(&r.tag_name)?, r)))
        .filter(|(v, r)| channel == UpdateChannel::Preview || (!r.prerelease && v.pre.is_empty()))
        .max_by(|a, b| a.0.cmp(&b.0));
    let mut info = UpdateInfo {
        id: uuid::Uuid::new_v4().to_string(),
        version: current.to_string(),
        preview: false,
        available: false,
        channel,
        notes: None,
        has_pkg: false,
        has_manifest: false,
        installable: false,
        reason: None,
    };
    let Some((v, release)) = choice else {
        info.reason = Some("当前频道暂无发布版本。".into());
        return Ok(info);
    };
    let ver = v.to_string();
    let has = |name: &str| {
        release
            .assets
            .iter()
            .any(|a| a.name == name && a.browser_download_url == asset(&ver, name))
    };
    info.has_pkg = has(&pkg_name(&ver));
    info.has_manifest = has("latest.json") && has(&archive_name(&ver));
    info.available = v > current;
    info.preview = release.prerelease || !v.pre.is_empty();
    info.version = ver;
    if info.available {
        info.notes = release.body.map(|body| body.chars().take(2000).collect());
    }
    Ok(info)
}

fn network_error(error: reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "连接超时，请检查网络和更新代理。"
    } else {
        "无法连接 GitHub，请检查网络和更新代理。"
    }
}

async fn fetch(
    client: &Client,
    url: &str,
    limit: usize,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<Vec<u8>, &'static str> {
    let mut response = client
        .get(url)
        .timeout(if limit == ARCHIVE_LIMIT {
            Duration::from_secs(180)
        } else {
            Duration::from_secs(15)
        })
        .send()
        .await
        .map_err(network_error)?;
    match response.status().as_u16() {
        200 => (),
        403 | 429 => return Err("GitHub 拒绝了请求或暂时限流，请稍后重试。"),
        _ => return Err("无法取得发布文件，请稍后重试或查看发布记录。"),
    }
    let total = response.content_length();
    if total.is_some_and(|size| size > limit as u64) {
        return Err(BAD_FEED);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network_error)? {
        if bytes.len() + chunk.len() > limit {
            return Err(BAD_FEED);
        }
        bytes.extend_from_slice(&chunk);
        progress(bytes.len() as u64, total);
    }
    Ok(bytes)
}

async fn query(proxy: &UpdateProxy, channel: UpdateChannel) -> Result<UpdateInfo, &'static str> {
    let bytes = fetch(&proxy.client()?, FEED, 2 * 1024 * 1024, |_, _| {}).await?;
    newest(&bytes, APP_VERSION, channel)
}

fn validate_bundle(path: &std::path::Path) -> Result<(), &'static str> {
    let valid = path.is_absolute()
        && path.ends_with("Islet Pet.app/Contents/MacOS/islet-pet-desktop")
        && !path.starts_with("/Volumes")
        && !path
            .components()
            .any(|part| part.as_os_str() == "AppTranslocation");
    if !valid {
        return Err("请先用 PKG 安装到「应用程序」，再从那里启动并更新。");
    }
    Ok(())
}

fn validate_update(update: &Update, version: &str) -> Result<(), &'static str> {
    if update.version != version
        || update.signature.trim().is_empty()
        || update.download_url.as_str() != asset(version, &archive_name(version))
    {
        return Err("清单的版本、签名或下载地址不符合本项目的发布信息。");
    }
    Ok(())
}

async fn prepare(
    app: &AppHandle,
    proxy: &UpdateProxy,
    info: &UpdateInfo,
) -> Result<Update, &'static str> {
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err("应用内安装目前仅支持 Apple 芯片 Mac。");
    }
    if !info.has_manifest {
        return Err("此版本未提供应用内更新文件，请使用手动安装。");
    }
    let exe = std::env::current_exe().map_err(|_| "无法定位当前应用。")?;
    validate_bundle(&exe)?;
    let bytes = fetch(
        &proxy.client()?,
        &asset(&info.version, "latest.json"),
        64 * 1024,
        |_, _| {},
    )
    .await?;
    // restore_update enforces the signed version. All requests use the same bounded HTTP client.
    let updater = app
        .updater_builder()
        .executable_path(exe)
        .build()
        .map_err(|_| BAD_FEED)?;
    let update = updater
        .restore_update(serde_json::from_slice(&bytes).map_err(|_| BAD_FEED)?)
        .map_err(|_| BAD_FEED)?
        .ok_or(BAD_FEED)?;
    validate_update(&update, &info.version)?;
    Ok(update)
}

async fn perform_check(
    app: &AppHandle,
    state: &AppState,
    automatic: bool,
) -> Result<UpdateInfo, String> {
    let service = &state.updates;
    let _single = if automatic {
        service.operation.try_lock().map_err(|_| BUSY)?
    } else {
        // A manual request during the startup check should work on the first click.
        tokio::time::timeout(Duration::from_secs(32), service.operation.lock())
            .await
            .map_err(|_| BUSY)?
    };
    let generation = service.generation.load(std::sync::atomic::Ordering::SeqCst);
    let settings = state.settings.get().settings;
    if !check_enabled(automatic, settings.auto_update_check) {
        return Err(STALE.into());
    }
    let proxy = settings.update_proxy;
    let mut info = query(&proxy, settings.update_channel).await?;
    if service.generation.load(std::sync::atomic::Ordering::SeqCst) != generation {
        return Err(STALE.into());
    }
    let mut update = None;
    if info.available {
        match prepare(app, &proxy, &info).await {
            Ok(value) => {
                info.installable = true;
                update = Some(value);
            }
            Err(reason) => info.reason = Some(reason.into()),
        }
    }
    {
        let mut slot = service.candidate.lock().unwrap();
        if service.generation.load(std::sync::atomic::Ordering::SeqCst) != generation {
            return Err(STALE.into());
        }
        *slot = Some(Candidate {
            info: info.clone(),
            update,
            proxy,
        });
    }
    if let Ok(saved) = state.settings.record_update_check(now_ms()) {
        let _ = app.emit("islet://settings", saved);
    }
    if automatic {
        let _ = app.emit_to("settings", "islet://update-available", &info);
    }
    Ok(info)
}

fn check_enabled(automatic: bool, enabled: bool) -> bool {
    !automatic || enabled
}

pub(crate) async fn schedule(app: AppHandle, state: Arc<AppState>) {
    tokio::time::sleep(Duration::from_secs(5)).await;
    loop {
        // A failed request also consumes this interval. Restarting starts a new schedule.
        let _ = perform_check(&app, &state, true).await;
        tokio::time::sleep(CHECK_INTERVAL).await;
    }
}

pub(crate) fn require_settings(label: &str) -> Result<(), String> {
    if label == "settings" {
        Ok(())
    } else {
        Err("请从设置窗口执行此操作。".into())
    }
}

#[tauri::command]
pub async fn check_for_updates(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<AppState>>,
) -> Result<UpdateInfo, String> {
    require_settings(window.label())?;
    perform_check(&app, &state, false).await
}

#[tauri::command]
pub fn available_update(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<AppState>>,
) -> Result<Option<UpdateInfo>, String> {
    require_settings(window.label())?;
    Ok(state
        .updates
        .candidate
        .lock()
        .unwrap()
        .as_ref()
        .filter(|c| c.info.available)
        .map(|c| c.info.clone()))
}

#[tauri::command]
pub async fn open_pkg_download(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    require_settings(window.label())?;
    let url = state.updates.selection(&id, |c| {
        c.info
            .has_pkg
            .then(|| asset(&c.info.version, &pkg_name(&c.info.version)))
    })?;
    open_url(url).await
}
pub(crate) fn ensure_install_safe(state: &AppState) -> Result<(), &'static str> {
    use crate::devices::DeviceLinkState;
    use islet_core::{InteractionState, SessionStatus};
    let snapshot = state.capture(false).snapshot;
    if snapshot.sessions.iter().any(|s| s.pending.is_some())
        || snapshot.interactions.iter().any(|i| {
            matches!(
                i.state,
                InteractionState::Pending | InteractionState::Answered
            )
        })
        || !state.pending_replies.lock().unwrap().is_empty()
    {
        return Err("等待宿主提问、审批和回答回写完成…");
    }
    if state.devices.lock().unwrap().has_pending_work()
        || matches!(
            state.device_link.view().state,
            DeviceLinkState::Connecting | DeviceLinkState::AwaitingPairing
        )
    {
        return Err("等待设备配对和数据发送完成…");
    }
    if snapshot.sessions.iter().any(|s| {
        !s.ended
            && s.status == SessionStatus::Working
            && now_ms().saturating_sub(s.last_event_at) < 60_000
    }) || state
        .host_activity
        .lock()
        .unwrap()
        .values()
        .any(|time| now_ms().saturating_sub(*time) < 10_000)
    {
        return Err("等待当前宿主任务结束…");
    }
    Ok(())
}

async fn wait_idle<'a>(
    state: &'a AppState,
    mut notify: impl FnMut(&'static str),
) -> tokio::sync::RwLockWriteGuard<'a, ()> {
    let mut last = "";
    loop {
        let message = match ensure_install_safe(state) {
            Err(message) => message,
            Ok(()) => match state.updates.activity.try_write() {
                Ok(guard) => match ensure_install_safe(state) {
                    Ok(()) => return guard,
                    Err(message) => message,
                },
                Err(_) => "等待宿主回写、设置保存或设备传输完成…",
            },
        };
        if message != last {
            notify(message);
            last = message;
        }
        tokio::time::sleep(Duration::from_millis(450)).await;
    }
}

fn install_error(error: tauri_plugin_updater::Error) -> String {
    use tauri_plugin_updater::Error;
    match error {
        Error::PreviousAppNotRestored(path) => format!(
            "更新失败，原应用已保存在 {}。请手动恢复或使用 PKG。",
            path.display()
        ),
        Error::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            "未取得安装权限，请重试或改用 PKG。".into()
        }
        _ => "安装失败，请检查剩余空间和应用目录权限，或改用 PKG。".into(),
    }
}

#[tauri::command]
pub fn cancel_update(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    require_settings(window.label())?;
    state.updates.selection(&id, |_| Some(()))?;
    if let Some(tx) = state.updates.cancel.lock().unwrap().take() {
        let _ = tx.send(());
    }
    Ok(())
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    require_settings(window.label())?;
    let service = &state.updates;
    let _single = service.operation.try_lock().map_err(|_| BUSY)?;
    let (update, proxy) = service.selection(&id, |c| Some((c.update.clone()?, c.proxy.clone())))?;
    validate_bundle(&std::env::current_exe().map_err(|_| STALE)?)?;
    let progress = |phase, downloaded, total, message| {
        let _ = app.emit_to(
            "settings",
            "islet://update-progress",
            UpdateProgress {
                id: &id,
                phase,
                downloaded,
                total,
                message,
            },
        );
    };
    let (tx, rx) = oneshot::channel();
    *service.cancel.lock().unwrap() = Some(tx);
    let job = async {
        drop(wait_idle(&state, |msg| progress("waiting", 0, None, Some(msg))).await);
        progress("downloading", 0, None, None);
        let bytes = fetch(
            &proxy.client()?,
            update.download_url.as_str(),
            ARCHIVE_LIMIT,
            |n, total| progress("downloading", n, total, None),
        )
        .await?;
        progress("verifying", 0, None, None);
        update
            .verify(&bytes)
            .map_err(|_| "签名或版本验证失败，未安装更新。")?;
        let guard = wait_idle(&state, |msg| progress("waiting", 0, None, Some(msg))).await;
        Ok::<_, &'static str>((guard, bytes))
    };
    let result = tokio::select! {
        biased;
        _ = rx => Err(CANCELLED),
        done = job => done,
    };
    if service.cancel.lock().unwrap().take().is_none() {
        return Err(CANCELLED.into());
    }
    let (guard, bytes) = result?;
    service.selection(&id, |_| Some(()))?;
    progress("installing", 0, None, None);
    tokio::task::spawn_blocking(move || update.install(bytes))
        .await
        .map_err(|_| "安装任务中断，请检查应用目录。")?
        .map_err(install_error)?;
    progress("finished", 0, None, None);
    // request_restart is asynchronous. Don't accept fresh interactions during shutdown.
    std::mem::forget(guard);
    app.request_restart();
    Ok(())
}

#[tauri::command]
pub async fn open_releases(
    window: tauri::WebviewWindow,
    tag: Option<String>,
) -> Result<(), &'static str> {
    if window.label() != "settings" {
        return Err("请从设置中打开发布页。");
    }
    let url = match tag {
        Some(tag) if version(&tag).is_some() => format!("{RELEASES}/tag/{tag}"),
        Some(_) => return Err(BAD_FEED),
        None => RELEASES.to_owned(),
    };
    open_url(url)
        .await
        .map_err(|_| "无法打开浏览器，请访问 GitHub 的 Islet Pet 发布页。")
}

async fn open_url(url: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "macos")]
        let result = std::process::Command::new("/usr/bin/open")
            .arg(url)
            .status();
        #[cfg(target_os = "windows")]
        let result = std::process::Command::new("explorer").arg(url).status();
        #[cfg(all(unix, not(target_os = "macos")))]
        let result = std::process::Command::new("xdg-open").arg(url).status();
        result.is_ok_and(|status| status.success())
    })
    .await
    .map_err(|error| error.to_string())?
    .then_some(())
    .ok_or_else(|| "无法打开浏览器，请检查系统默认浏览器。".to_string())
}

#[cfg(all(test, target_os = "macos", target_arch = "aarch64"))]
mod release_tests;

#[cfg(test)]
mod tests {
    #[test]
    fn startup_and_daily_checks_can_be_disabled_without_blocking_manual_checks() {
        assert_eq!(CHECK_INTERVAL.as_secs(), 86400);
        for enabled in [true, false] {
            assert_eq!(check_enabled(true, enabled), enabled);
            assert!(check_enabled(false, enabled));
        }
    }
    #[test]
    fn rejects_wrong_installer_and_confines_updates_to_installed_bundles() {
        let data = br#"[{"tag_name":"v2.0.0-beta.1","prerelease":false,"draft":false},{"tag_name":"v1.0.0","draft":false,"prerelease":false,"assets":[{"name":"Islet-Pet-1.0.0-macOS-arm64.pkg","browser_download_url":"https://example.com/replaced.pkg"}]}]"#;
        let info = newest(data, "0.2.1", UpdateChannel::Stable).unwrap();
        assert_eq!(info.version, "1.0.0");
        assert!(info.available && !info.has_pkg && !info.has_manifest);
        assert!(
            newest(data, "0.2.1", UpdateChannel::Preview)
                .unwrap()
                .preview
        );
        let bundle = "Islet Pet.app/Contents/MacOS/islet-pet-desktop";
        assert!(validate_bundle(&std::path::Path::new("/Applications").join(bundle)).is_ok());
        for path in [
            "/Volumes/Islet Pet/",
            "/private/AppTranslocation/S/",
            "/private/target/debug/",
        ] {
            assert!(
                validate_bundle(&std::path::Path::new(path).join(if path.contains("debug") {
                    "islet-pet-desktop"
                } else {
                    bundle
                }))
                .is_err()
            );
        }
        let service = UpdateService::default();
        let id = info.id.clone();
        *service.candidate.lock().unwrap() = Some(Candidate {
            info,
            proxy: Default::default(),
            update: None,
        });
        assert!(service.selection("old", |_| Some(())).is_err());
        assert!(service.selection(&id, |_| Some(())).is_ok());
        service.preferences_changed();
        assert!(service.selection(&id, |_| Some(())).is_err());
    }
    use super::*;

    #[test]
    fn checks_published_previews_in_numeric_order_and_ignores_unrelated_tags() {
        let data = br#"[
            {"tag_name":"v1.0.0","prerelease":false,"draft":true},
            {"tag_name":"v0.10.0","prerelease":true,"draft":false},
            {"tag_name":"v0.9.0","prerelease":false,"draft":false}
        ]"#;
        let update = newest(data, "0.9.1", UpdateChannel::Preview).unwrap();
        assert!(update.available && update.preview);
        assert_eq!(update.version, "0.10.0");
        assert!(
            !newest(data, "0.10.0", UpdateChannel::Preview)
                .unwrap()
                .available
        );
        assert_eq!(
            newest(data, "0.9.1", UpdateChannel::Stable)
                .unwrap()
                .version,
            "0.9.0"
        );
        assert!(
            !newest(b"[]", "0.2.0", UpdateChannel::Preview)
                .unwrap()
                .available
        );
        assert!(newest(b"<html>", "0.2.0", UpdateChannel::Preview).is_err());
        assert!(version("v1.2.3/../../other").is_none());
    }

    #[test]
    fn proxy_modes_have_explicit_distinct_wire_formats() {
        for proxy in [
            UpdateProxy::System {},
            UpdateProxy::Direct {},
            UpdateProxy::Manual {
                address: "localhost:8080".into(),
            },
        ] {
            let json = serde_json::to_string(&proxy).unwrap();
            assert_eq!(serde_json::from_str::<UpdateProxy>(&json).unwrap(), proxy);
        }
        for invalid in [
            r#"{"mode":"manual"}"#,
            r#"{"mode":"direct","address":"proxy:8080"}"#,
            r#"{"mode":"other"}"#,
        ] {
            assert!(serde_json::from_str::<UpdateProxy>(invalid).is_err());
        }
    }

    #[test]
    fn proxy_validation_rejects_secrets_and_non_proxy_input() {
        for addr in [
            "localhost:7897",
            "http://127.0.0.1:80",
            "https://example.org:443/",
            "socks5://[::1]:1080",
            "socks5h://localhost:1080",
        ] {
            assert!(manual_proxy(addr).is_ok(), "{addr}");
        }
        for addr in [
            "",
            "127.0.0.1",
            "http://localhost",
            "a:0",
            "a:65536",
            "file://host:42",
            "http://user:pass@proxy:88",
            "host:80/path",
            "host:80?token=1",
            "host:80\n",
            ":8080",
        ] {
            assert!(manual_proxy(addr).is_err(), "{addr}");
        }
    }

    #[tokio::test]
    async fn manual_proxy_receives_only_a_tunnel_to_the_public_api() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let mock = async move {
            let (mut connection, _) = listener.accept().await.unwrap();
            let mut line = String::new();
            BufReader::new(&mut connection)
                .read_line(&mut line)
                .await
                .unwrap();
            assert_eq!(line.trim(), "CONNECT api.github.com:443 HTTP/1.1");
            connection
                .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
        };
        let proxy = UpdateProxy::Manual { address };
        let (response, _) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(query(&proxy, UpdateChannel::Stable), mock)
        })
        .await
        .expect("local proxy was not contacted");
        assert!(response.is_err());
    }

    #[tokio::test]
    #[ignore = "explicit network check against public GitHub Releases"]
    async fn public_feed() {
        let proxy = std::env::var("ISLET_TEST_PROXY")
            .map(|s| serde_json::from_str(&s).unwrap())
            .unwrap_or_default();
        println!("{:?}", query(&proxy, UpdateChannel::Preview).await.unwrap());
    }
}
