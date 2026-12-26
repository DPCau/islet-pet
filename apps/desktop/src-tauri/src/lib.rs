//! Islet Pet desktop shell: island, pet, settings and local ingress.

pub mod devices;
mod display;
mod hosts;
mod ingress;
#[cfg(any(target_os = "macos", test))]
mod island_animation;
#[cfg(any(target_os = "macos", test))]
mod island_compact;
mod island_status;
mod locale;
mod macos_security;
#[cfg(target_os = "macos")]
mod macos_windows;
mod pets;
mod settings;
mod state;
mod task_source;
mod updates;

use islet_core::{
    CoreState, EventKind, HostId, InteractionAnswer, InteractionState, InteractionUpdate,
    NormalizedEvent, Surface,
};
use serde_json::{json, Value};
use settings::{RuntimeInfo, Settings, SettingsPatch, SettingsStore, SettingsView, APP_VERSION};
use state::{now_ms, resolve_pending, AppState, WindowSnapshot};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
#[cfg(desktop)]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(not(target_os = "macos"))]
use tauri::{LogicalPosition, LogicalSize};

#[cfg(not(target_os = "macos"))]
const ISLAND_COLLAPSED: (f64, f64) = (180.0, 40.0);
const PET_WINDOW: (f64, f64) = (240.0, 320.0);

fn write_runtime_file(dir: &Path, runtime: &RuntimeInfo) -> std::io::Result<()> {
    let runtime_dir = dir.join("runtime");
    fs::create_dir_all(&runtime_dir)?;
    let path = runtime_dir.join("ingress.json");
    let payload = json!({
        "port": runtime.port,
        "token": runtime.token,
        "pid": std::process::id(),
        "startedAt": now_ms(),
        "protocol": islet_core::PROTOCOL_VERSION,
    });
    settings::write_private_json(&path, &payload)
}

#[cfg(not(target_os = "macos"))]
fn monitor_rect(window: &tauri::WebviewWindow) -> Option<(f64, f64, f64, f64)> {
    let monitor = window.primary_monitor().ok().flatten()?;
    let scale = monitor.scale_factor();
    let position = monitor.position();
    let size = monitor.size();
    Some((
        position.x as f64 / scale,
        position.y as f64 / scale,
        size.width as f64 / scale,
        size.height as f64 / scale,
    ))
}

#[cfg(not(target_os = "macos"))]
fn position_island(
    window: &tauri::WebviewWindow,
    width: f64,
    height: f64,
    offset: f64,
) -> tauri::Result<()> {
    if let Some((x0, y0, w, _)) = monitor_rect(window) {
        let left = x0 + (w - width) / 2.0;
        let top = y0 + offset;
        window.set_position(LogicalPosition::new(left, top))?;
    }
    window.set_size(LogicalSize::new(width, height))?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn position_pet(window: &tauri::WebviewWindow, settings: &Settings) -> tauri::Result<()> {
    if let (Some(x), Some(y)) = (settings.pet_x, settings.pet_y) {
        return window.set_position(LogicalPosition::new(x, y));
    }
    if let Some((x0, y0, w, h)) = monitor_rect(window) {
        let left = x0 + w - PET_WINDOW.0 - 28.0;
        let top = y0 + h - PET_WINDOW.1 - 64.0;
        return window.set_position(LogicalPosition::new(left, top));
    }
    Ok(())
}

fn apply_visibility(app: &AppHandle, settings: &Settings) {
    #[cfg(not(target_os = "macos"))]
    if let Some(window) = app.get_webview_window("island") {
        if settings.island_enabled {
            let _ = window.show();
        } else {
            let _ = window.hide();
        }
    }
    #[cfg(target_os = "macos")]
    macos_windows::pet_visibility(app, settings.pet_enabled);
    #[cfg(not(target_os = "macos"))]
    if let Some(window) = app.get_webview_window("pet") {
        if settings.pet_enabled {
            let _ = window.show();
        } else {
            let _ = window.hide();
        }
    }
}

fn demo_event(session_id: &str, kind: EventKind, payload: Value) -> NormalizedEvent {
    NormalizedEvent {
        v: islet_core::PROTOCOL_VERSION,
        id: format!("demo-{}", uuid::Uuid::new_v4()),
        ts: 0,
        host: HostId::Codex,
        surface: Surface::Cli,
        session_id: session_id.to_string(),
        cwd: Some("/Users/you/Code/aurora".to_string()),
        title: Some("重构登录流程".to_string()),
        kind,
        payload,
        reply: None,
    }
}

fn demo_has_session(core: &CoreState, session_id: &str, now: i64) -> bool {
    core.snapshot(now)
        .sessions
        .iter()
        .any(|session| session.host == HostId::Codex && session.id == session_id)
}

fn demo_ensure(core: &mut CoreState, session_id: &str, now: i64, working: bool) {
    if !demo_has_session(core, session_id, now) {
        core.apply(
            demo_event(
                session_id,
                EventKind::SessionStarted,
                json!({"message": "会话已开始"}),
            )
            .sanitized(now, || "demo".into()),
            now,
        );
    }
    if working {
        core.apply(
            demo_event(
                session_id,
                EventKind::PromptSubmitted,
                json!({"message": "帮我重构登录流程，并补上测试"}),
            )
            .sanitized(now, || "demo".into()),
            now,
        );
        core.apply(
            demo_event(
                session_id,
                EventKind::ActivityStarted,
                json!({"label": "正在阅读 src/auth/session.ts"}),
            )
            .sanitized(now, || "demo".into()),
            now,
        );
    }
}

fn run_demo(state: &AppState, kind: &str) -> Result<(), String> {
    let mut core = state.core.lock().unwrap();
    let now = now_ms();
    let session_id = &state.demo_session_id;
    match kind {
        "reset" => {
            core.remove_observed_session(HostId::Codex, session_id);
        }
        "prompt" | "session" => {
            demo_ensure(&mut core, session_id, now, true);
        }
        "progress" => {
            demo_ensure(&mut core, session_id, now, true);
            core.apply(
                demo_event(
                    session_id,
                    EventKind::ProgressUpdated,
                    json!({"progress": 0.64, "label": "正在修改 auth/session.ts 与中间件"}),
                )
                .sanitized(now, || "demo".into()),
                now,
            );
        }
        "question" => {
            demo_ensure(&mut core, session_id, now, true);
            core.apply(
                demo_event(
                    session_id,
                    EventKind::QuestionRequested,
                    json!({
                        "question": "登录态要用哪种方案？",
                        "options": [
                            {"label": "JWT", "description": "无状态，适合多端"},
                            {"label": "Session Cookie", "description": "服务端可控，容易撤销"}
                        ],
                        "allowOther": true,
                        "multiSelect": false
                    }),
                )
                .sanitized(now, || "demo".into()),
                now,
            );
        }
        "permission" => {
            demo_ensure(&mut core, session_id, now, true);
            core.apply(
                demo_event(
                    session_id,
                    EventKind::PermissionRequested,
                    json!({
                        "tool": "Bash",
                        "question": "允许运行 `pnpm test -- --run` 吗？",
                        "options": [
                            {"label": "允许", "value": "allow"},
                            {"label": "拒绝", "value": "deny"}
                        ]
                    }),
                )
                .sanitized(now, || "demo".into()),
                now,
            );
        }
        "complete" => {
            demo_ensure(&mut core, session_id, now, false);
            core.apply(
                demo_event(
                    session_id,
                    EventKind::TurnCompleted,
                    json!({"message": "登录流程重构完成，12 项测试通过"}),
                )
                .sanitized(now, || "demo".into()),
                now,
            );
        }
        "fail" => {
            demo_ensure(&mut core, session_id, now, false);
            core.apply(
                demo_event(
                    session_id,
                    EventKind::TurnFailed,
                    json!({"message": "类型检查失败：session.ts:42"}),
                )
                .sanitized(now, || "demo".into()),
                now,
            );
        }
        other => return Err(format!("未知演示类型：{other}")),
    }
    *state.demo_prompt.lock().unwrap() = if matches!(kind, "question" | "permission") {
        core.snapshot(now)
            .sessions
            .into_iter()
            .find(|session| session.host == HostId::Codex && session.id == *session_id)
            .and_then(|session| session.pending.map(|prompt| prompt.event_id))
    } else {
        None
    };
    drop(core);
    state.publish();
    Ok(())
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_runtime_info(state: State<'_, Arc<AppState>>) -> RuntimeInfo {
    state.runtime.clone()
}

#[tauri::command]
fn get_snapshot(state: State<'_, Arc<AppState>>) -> WindowSnapshot {
    state.capture(false)
}

#[tauri::command]
fn get_device_discovery(state: State<'_, Arc<AppState>>) -> devices::DeviceDiscoveryView {
    state.device_discovery.view()
}

#[tauri::command]
async fn start_device_discovery(
    state: State<'_, Arc<AppState>>,
) -> Result<devices::DeviceDiscoveryView, String> {
    let discovery = state.device_discovery.clone();
    discovery.start().await
}

#[tauri::command]
async fn stop_device_discovery(
    state: State<'_, Arc<AppState>>,
) -> Result<devices::DeviceDiscoveryView, String> {
    let discovery = state.device_discovery.clone();
    Ok(discovery.stop().await)
}

#[tauri::command]
async fn clear_device_discovery(
    state: State<'_, Arc<AppState>>,
) -> Result<devices::DeviceDiscoveryView, String> {
    let discovery = state.device_discovery.clone();
    Ok(discovery.clear().await)
}

#[tauri::command]
fn select_discovered_device(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<devices::DeviceDiscoveryView, String> {
    state.device_discovery.select(&id)
}

#[tauri::command]
fn get_device_link(state: State<'_, Arc<AppState>>) -> devices::DeviceLinkView {
    state.device_link.view()
}

#[tauri::command]
fn device_firmware_status(state: State<'_, Arc<AppState>>) -> devices::firmware::FirmwareStatus {
    state.device_firmware.status()
}

#[tauri::command]
fn device_firmware_action(
    state: State<'_, Arc<AppState>>,
    action: devices::firmware::FirmwareAction,
) -> Result<devices::firmware::FirmwareStatus, String> {
    state.device_firmware.act(action)
}

#[tauri::command]
fn companion_trust(state: State<'_, Arc<AppState>>) -> Value {
    let binding = state.device_trust.binding();
    let confirmation = state.device_trust.confirmation.lock().unwrap();
    json!({"saved": binding.is_some(), "confirmation": confirmation.as_ref().map(|c| &c.code)})
}

#[tauri::command]
fn confirm_companion(state: State<'_, Arc<AppState>>, code: String) -> Result<(), String> {
    let mut confirmation = state.device_trust.confirmation.lock().unwrap();
    let item = confirmation
        .as_mut()
        .filter(|item| item.code == code)
        .ok_or_else(|| "设备确认已失效，请重新连接".to_owned())?;
    item.accepted = true;
    Ok(())
}

#[tauri::command]
fn forget_companion(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let mut confirmation = state.device_trust.confirmation.lock().unwrap();
    *confirmation = None;
    state
        .device_trust
        .forget()
        .map_err(|_| "无法撤销设备信任".into())
}

#[tauri::command]
async fn connect_selected_device(
    state: State<'_, Arc<AppState>>,
) -> Result<devices::DeviceLinkView, String> {
    let target = state.device_discovery.selected_target()?;
    let _ = state.device_discovery.stop().await;
    let link = state.device_link.clone();
    link.connect(state.inner().clone(), target).await
}

#[tauri::command]
async fn disconnect_device(
    state: State<'_, Arc<AppState>>,
) -> Result<devices::DeviceLinkView, String> {
    let link = state.device_link.clone();
    link.disconnect(state.inner()).await?;
    Ok(link.view())
}

#[tauri::command]
fn mark_read(state: State<'_, Arc<AppState>>) {
    state.core.lock().unwrap().mark_read();
    state.publish();
}

#[tauri::command]
fn answer_prompt(
    state: State<'_, Arc<AppState>>,
    event_id: String,
    answer: Value,
) -> Result<bool, String> {
    Ok(resolve_pending(&state, &event_id, answer))
}

#[tauri::command]
fn answer_interaction(
    state: State<'_, Arc<AppState>>,
    interaction_id: String,
    response: InteractionAnswer,
) -> Result<(), String> {
    let (update, changed) = {
        let mut core = state.core.lock().unwrap();
        let before = core.revision();
        let update = core.answer_interaction(&interaction_id, response, now_ms());
        (update, core.revision() != before)
    };
    if changed {
        state.publish();
    }
    match update {
        InteractionUpdate::Updated | InteractionUpdate::Unchanged => Ok(()),
        InteractionUpdate::NotFound => Err("这个请求已不存在".to_string()),
        InteractionUpdate::Invalid(_) => Err("回答格式无效，请检查后重试".to_string()),
        InteractionUpdate::Conflict(state) => Err(match state {
            InteractionState::Answered | InteractionState::Confirmed => {
                "这个问题已经回答过了".to_string()
            }
            InteractionState::Cancelled => "宿主已取消这个请求".to_string(),
            InteractionState::Expired => "这个请求已超时".to_string(),
            InteractionState::Failed => "宿主未接收这个回答".to_string(),
            InteractionState::Pending => "当前状态不能提交回答".to_string(),
        }),
    }
}

#[tauri::command]
fn get_settings(state: State<'_, Arc<AppState>>) -> SettingsView {
    state.settings.get()
}

fn apply_appearance(app: &AppHandle, appearance: settings::Appearance) {
    use settings::Appearance;
    let theme = match appearance {
        Appearance::Auto => None,
        Appearance::Light => Some(tauri::Theme::Light),
        Appearance::Dark => Some(tauri::Theme::Dark),
    };
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.set_theme(theme);
    }
}

fn apply_menu_bar(app: &AppHandle, visible: bool) {
    #[cfg(desktop)]
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_visible(visible);
    }
}

// Tao's set_dock_visibility drops hide requests made within a second of show.
// Use the native activation policy instead; read the current preference when
// applying it so a delayed retry can never undo a newer toggle.
#[cfg(target_os = "macos")]
fn apply_dock_policy(app: &AppHandle, retries: u8) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    let mtm = MainThreadMarker::new().expect("Dock policy on main thread");
    let native = NSApplication::sharedApplication(mtm);
    let desired = if app
        .state::<Arc<AppState>>()
        .settings
        .get()
        .settings
        .dock_visible
    {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    if native.activationPolicy() != desired {
        // A policy change can deactivate the app or move its key window
        // behind other applications. Preserve the window the user is using,
        // but never activate a background app on startup or a delayed retry.
        let key = native.isActive().then(|| native.keyWindow()).flatten();
        native.setActivationPolicy(desired);
        if let Some(window) = key.filter(|window| window.isVisible()) {
            #[allow(deprecated)]
            native.activateIgnoringOtherApps(true);
            window.makeKeyAndOrderFront(None);
        }
    }
    if native.activationPolicy() != desired {
        if retries == 0 {
            eprintln!("[islet-pet] could not apply Dock activation policy");
            return;
        }
        let owner = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            let app = owner.clone();
            let _ = owner.run_on_main_thread(move || apply_dock_policy(&app, retries - 1));
        });
    }
}

fn apply_language(app: &AppHandle, language: locale::Language) {
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.set_title(&format!("Islet Pet · {}", language.text("设置")));
    }
    if let Some(window) = app.get_webview_window("pet") {
        let _ = window.set_title(&format!("Islet Pet · {}", language.text("桌宠窗口")));
    }
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    patch: SettingsPatch,
) -> Result<SettingsView, String> {
    let _active = state
        .updates
        .activity
        .try_read()
        .map_err(|_| "正在安装更新，请稍后再试。")?;
    let update_preferences = patch.update_proxy.is_some()
        || patch.update_channel.is_some()
        || patch.auto_update_check.is_some();
    let revoke_rpc = patch.codex_app_server_interactions == Some(false);
    let changes_appearance = patch.appearance.is_some();
    let changes_language = patch.language.is_some();
    #[cfg(target_os = "macos")]
    let changes_dock = patch.dock_visible.is_some();
    let changes_menu_bar = patch.menu_bar_icon.is_some();
    let changes_visibility = patch.island_enabled.is_some() || patch.pet_enabled.is_some();
    #[cfg(not(target_os = "macos"))]
    let changes_offset = patch.island_top_offset.is_some();
    let saved = state
        .settings
        .patch(patch)
        .map_err(|error| error.to_string())?;
    if update_preferences {
        state.updates.preferences_changed();
    }
    if changes_language {
        apply_language(&app, saved.settings.language);
    }
    if changes_appearance {
        apply_appearance(&app, saved.settings.appearance);
    }
    #[cfg(target_os = "macos")]
    if changes_dock {
        apply_dock_policy(&app, 3);
    }
    if changes_menu_bar {
        apply_menu_bar(&app, saved.settings.menu_bar_icon);
    }
    if revoke_rpc {
        state.revoke_source(
            islet_core::HostId::Codex,
            islet_core::InteractionSource::CodexAppServer,
        );
    }
    if changes_visibility {
        apply_visibility(&app, &saved.settings);
    }
    #[cfg(target_os = "macos")]
    macos_windows::settings_changed(&app, &saved.settings);
    #[cfg(not(target_os = "macos"))]
    if changes_offset {
        if let Some(window) = app.get_webview_window("island") {
            let _ = position_island(
                &window,
                ISLAND_COLLAPSED.0,
                ISLAND_COLLAPSED.1,
                saved.settings.island_top_offset,
            );
        }
    }
    let saved = state.settings.get();
    let _ = app.emit("islet://settings", &saved);
    Ok(saved)
}

#[tauri::command]
fn take_board_handoff(
    window: tauri::WebviewWindow,
    state: State<'_, Arc<AppState>>,
) -> Option<Value> {
    if window.label() != "island" || devices::tasks::locked() {
        return None;
    }
    state.board_handoff.lock().unwrap().take()
}

#[tauri::command]
fn get_island_presentation() -> serde_json::Value {
    #[cfg(target_os = "macos")]
    {
        json!(macos_windows::presentation())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Value::Null
    }
}

#[tauri::command]
fn get_island_displays() -> serde_json::Value {
    #[cfg(target_os = "macos")]
    {
        json!(macos_windows::displays())
    }
    #[cfg(not(target_os = "macos"))]
    {
        json!([])
    }
}

#[tauri::command]
fn save_island_display(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    display: display::IslandDisplaySettings,
    reset_geometry: bool,
) -> Result<SettingsView, String> {
    #[cfg(target_os = "macos")]
    if !macos_windows::displays()
        .iter()
        .any(|screen| screen.id == id)
    {
        return Err("显示器已断开".into());
    }
    #[cfg(target_os = "macos")]
    let preview = reset_geometry || display.changes_geometry();
    let _activity = state
        .updates
        .activity
        .try_read()
        .map_err(|_| "正在安装更新。")?;
    let saved = state
        .settings
        .save_display(id.clone(), display, reset_geometry)
        .map_err(|error| error.to_string())?;
    #[cfg(target_os = "macos")]
    if preview {
        macos_windows::preview(&id);
    }
    #[cfg(target_os = "macos")]
    macos_windows::settings_changed(&app, &saved.settings);
    let _ = app.emit("islet://settings", &saved);
    Ok(saved)
}

#[tauri::command]
fn set_island_size(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    width: f64,
    height: f64,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = (state, width);
        macos_windows::size(&app, height);
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let width = width.clamp(160.0, 480.0);
        let height = height.clamp(36.0, 900.0);
        let window = app
            .get_webview_window("island")
            .ok_or_else(|| "island window is not available".to_string())?;
        let offset = state.settings.get().settings.island_top_offset;
        position_island(&window, width, height, offset).map_err(|error| error.to_string())
    }
}

#[tauri::command]
fn open_settings(app: AppHandle) -> Result<(), String> {
    show_settings(&app)
}

fn show_settings(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("settings")
        .ok_or_else(|| "settings window is not available".to_string())?;
    let _ = window.unminimize();
    if !window.is_visible().unwrap_or(false) {
        let _ = window.center();
    }
    window.show().map_err(|error| error.to_string())?;
    let _ = window.set_focus();
    Ok(())
}

#[tauri::command]
fn preview_island_menu(app: AppHandle, id: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos_windows::preview_menu(&app, &id);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, id);
        Ok(())
    }
}

#[tauri::command]
fn show_island(app: AppHandle, display_id: Option<String>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos_windows::show(&app, display_id.as_deref())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = display_id;
        if let Some(window) = app.get_webview_window("island") {
            window.show().map_err(|error| error.to_string())?;
        }
        Ok(())
    }
}

#[tauri::command]
fn hide_island(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    macos_windows::hide(&app);
    #[cfg(not(target_os = "macos"))]
    if let Some(window) = app.get_webview_window("island") {
        window.hide().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn show_pet(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    macos_windows::pet_visibility(&app, true);
    #[cfg(not(target_os = "macos"))]
    if let Some(window) = app.get_webview_window("pet") {
        window.show().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn hide_pet(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    macos_windows::pet_visibility(&app, false);
    #[cfg(not(target_os = "macos"))]
    if let Some(window) = app.get_webview_window("pet") {
        window.hide().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn start_pet_drag(window: tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "pet" {
        return Err("只能拖动桌宠窗口".into());
    }
    #[cfg(target_os = "macos")]
    {
        macos_windows::start_pet_drag(window.app_handle());
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        window.start_dragging().map_err(|error| error.to_string())
    }
}

#[tauri::command]
fn save_pet_position(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    x: f64,
    y: f64,
) -> Result<(), String> {
    let _activity = state
        .updates
        .activity
        .try_read()
        .map_err(|_| "正在安装更新。")?;
    let saved = state
        .settings
        .save_pet_position(x, y)
        .map_err(|error| error.to_string())?;
    let _ = app.emit("islet://settings", &saved);
    Ok(())
}

#[tauri::command]
async fn list_pets() -> Result<Vec<pets::PetPack>, String> {
    tauri::async_runtime::spawn_blocking(pets::list_pets)
        .await
        .map_err(|_| "读取宠物列表失败".to_string())
}

#[tauri::command]
async fn get_pet_image(pet_id: String) -> Result<pets::PetImage, String> {
    tauri::async_runtime::spawn_blocking(move || pets::image_for(&pet_id))
        .await
        .map_err(|_| "读取宠物图集失败".to_string())?
        .ok_or_else(|| "找不到这个宠物包，或贴图无法读取".to_string())
}

#[tauri::command]
fn open_pets_dir() -> Result<(), String> {
    let target = pets::pets_dir();
    fs::create_dir_all(&target).map_err(|error| format!("无法创建宠物目录：{error}"))?;
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(&target).status();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer").arg(&target).status();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(&target).status();
    result.map(|_| ()).map_err(|error| error.to_string())
}

#[tauri::command]
async fn list_hosts(state: State<'_, Arc<AppState>>) -> Result<Vec<hosts::HostView>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || hosts::list(&state))
        .await
        .map_err(|_| "宿主检测失败".to_string())
}

#[tauri::command]
async fn set_host_enabled(
    state: State<'_, Arc<AppState>>,
    host_id: String,
    enabled: bool,
    interactive: Option<bool>,
) -> Result<hosts::HostView, String> {
    let _activity = state
        .updates
        .activity
        .try_read()
        .map_err(|_| "正在安装更新。")?;
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        hosts::set_enabled(&state, &host_id, enabled, interactive.unwrap_or(false))
    })
    .await
    .map_err(|_| "宿主配置写入失败".to_string())?
}

#[tauri::command]
fn get_hook_command() -> Result<String, String> {
    hosts::shim_command()
}

#[tauri::command]
fn emit_demo(state: State<'_, Arc<AppState>>, kind: String) -> Result<(), String> {
    let _activity = state
        .updates
        .activity
        .try_read()
        .map_err(|_| "正在安装更新。")?;
    run_demo(&state, &kind)
}

fn spawn_companion_reconnect(state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(4)).await;
            let binding = state.device_trust.binding().filter(|entry| !entry.paused);
            let inactive = matches!(
                state.device_link.view().state,
                devices::DeviceLinkState::Disconnected | devices::DeviceLinkState::Error
            );
            let Some(binding) = binding.filter(|_| inactive) else {
                state.device_discovery.stop_automatic().await;
                continue;
            };
            if !state.device_discovery.view().scanning {
                let _ = state.device_discovery.start_automatic().await;
            }
            if let Some(target) = state
                .device_discovery
                .take_automatic_target(&binding.device_id)
                .await
            {
                let _ = state
                    .device_link
                    .reconnect(state.clone(), target, binding.pin)
                    .await;
            }
        }
    });
}

fn spawn_ticker(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        let mut last_signature = (0u64, String::new(), Option::<String>::None);
        loop {
            tokio::time::sleep(Duration::from_millis(600)).await;
            let capture = state.capture(true);
            state.sync_device(&capture);
            let snapshot = &capture.snapshot;
            let signature = (
                snapshot.revision,
                format!("{:?}", snapshot.pet.mood),
                snapshot.pet.bubble.clone(),
            );
            if signature != last_signature {
                last_signature = signature;
                #[cfg(target_os = "macos")]
                macos_windows::observe(&app, capture.capture_sequence, &capture.island_status);
                let _ = app.emit("islet://snapshot", capture);
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window, event| {
            #[cfg(target_os = "macos")]
            if let ("island", tauri::WindowEvent::CloseRequested { api, .. }) =
                (window.label(), event)
            {
                api.prevent_close();
                macos_windows::hide(window.app_handle());
            }
            if window.label() == "settings" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    if window.hide().is_ok() {
                        api.prevent_close();
                    }
                }
            }
        })
        .setup(|app| {
            let data_dir = settings::data_dir();
            fs::create_dir_all(&data_dir)?;
            let store = SettingsStore::load(&data_dir);
            let initial_settings = store.get().settings;
            apply_appearance(app.handle(), initial_settings.appearance);
            apply_language(app.handle(), initial_settings.language);
            let (listener, port) = ingress::bind(initial_settings.ingress_port)?;
            let token = ingress::new_token();
            let runtime = RuntimeInfo {
                port,
                token,
                data_dir: data_dir.to_string_lossy().into_owned(),
                version: APP_VERSION.to_string(),
                ingress_url: format!("http://127.0.0.1:{port}"),
            };
            if let Err(error) = write_runtime_file(&data_dir, &runtime) {
                eprintln!("[islet-pet] failed to write runtime info: {error}");
            }

            let state = Arc::new(AppState {
                core: Mutex::new(CoreState::new()),
                updates: Default::default(),
                window_snapshots: state::WindowSnapshots::default(),
                devices: Mutex::new(devices::DeviceManager::default()),
                device_discovery: devices::DeviceDiscovery::default(),
                device_link: devices::DeviceLink::default(),
                device_trust: Default::default(),
                device_firmware: devices::firmware::FirmwareSimulation::load(&data_dir),
                settings: store,
                runtime,
                app: Some(app.handle().clone()),
                pending_replies: state::PendingReplies::default(),
                host_activity: Mutex::default(),
                demo_prompt: Mutex::default(),
                demo_session_id: format!("demo-{}", uuid::Uuid::new_v4()),
                board_handoff: Mutex::default(),
            });
            app.manage(state.clone());
            devices::render::install(app.handle());

            if let Some(window) = app.get_webview_window("island") {
                let _ = window.set_visible_on_all_workspaces(true);
                let _ = window.set_always_on_top(true);
                #[cfg(not(target_os = "macos"))]
                let _ = position_island(
                    &window,
                    ISLAND_COLLAPSED.0,
                    ISLAND_COLLAPSED.1,
                    initial_settings.island_top_offset,
                );
            }
            if let Some(window) = app.get_webview_window("pet") {
                let _ = window.set_visible_on_all_workspaces(true);
                let _ = window.set_always_on_top(true);
                #[cfg(not(target_os = "macos"))]
                let _ = position_pet(&window, &initial_settings);
            }
            #[cfg(target_os = "macos")]
            macos_windows::setup(app.handle());
            apply_menu_bar(app.handle(), initial_settings.menu_bar_icon);
            #[cfg(target_os = "macos")]
            apply_dock_policy(app.handle(), 3);
            apply_visibility(app.handle(), &initial_settings);

            let app_handle = app.handle().clone();
            let ingress_state = state.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = ingress::serve(listener, ingress_state).await {
                    eprintln!("[islet-pet] ingress stopped: {error}");
                }
            });
            spawn_companion_reconnect(state.clone());
            spawn_ticker(app_handle.clone(), state.clone());
            tauri::async_runtime::spawn(updates::schedule(app_handle, state));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_runtime_info,
            get_snapshot,
            get_device_discovery,
            start_device_discovery,
            stop_device_discovery,
            clear_device_discovery,
            select_discovered_device,
            get_device_link,
            device_firmware_status,
            device_firmware_action,
            connect_selected_device,
            companion_trust,
            confirm_companion,
            forget_companion,
            disconnect_device,
            mark_read,
            answer_prompt,
            task_source::open_prompt_source,
            devices::render::board_render_result,
            answer_interaction,
            get_settings,
            updates::check_for_updates,
            updates::install_update,
            updates::cancel_update,
            updates::available_update,
            macos_security::open_security_settings,
            updates::open_pkg_download,
            updates::open_releases,
            macos_security::get_gatekeeper_status,
            macos_security::set_gatekeeper_allow_all,
            save_settings,
            get_island_displays,
            get_island_presentation,
            take_board_handoff,
            save_island_display,
            preview_island_menu,
            set_island_size,
            open_settings,
            show_island,
            hide_island,
            show_pet,
            hide_pet,
            start_pet_drag,
            save_pet_position,
            list_pets,
            get_pet_image,
            open_pets_dir,
            list_hosts,
            hosts::codex_probe::check_codex_cli,
            set_host_enabled,
            get_hook_command,
            emit_demo,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Islet Pet")
        .run(|_app, _event| {
            #[cfg(desktop)]
            if let tauri::RunEvent::TrayIconEvent(TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }) = &_event
            {
                let _ = show_settings(_app);
            }
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                let _ = show_settings(_app);
            }
        });
}
