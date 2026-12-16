//! Islet Pet desktop shell: island, pet, settings and local ingress.

mod hosts;
mod ingress;
mod pets;
mod settings;
mod state;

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
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State};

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

fn top_floor() -> f64 {
    if cfg!(target_os = "macos") {
        28.0
    } else {
        0.0
    }
}

fn position_island(
    window: &tauri::WebviewWindow,
    width: f64,
    height: f64,
    offset: f64,
) -> tauri::Result<()> {
    if let Some((x0, y0, w, _)) = monitor_rect(window) {
        let left = x0 + (w - width) / 2.0;
        let top = y0 + offset.max(top_floor());
        window.set_position(LogicalPosition::new(left, top))?;
    }
    window.set_size(LogicalSize::new(width, height))?;
    Ok(())
}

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
    if let Some(window) = app.get_webview_window("island") {
        if settings.island_enabled {
            let _ = window.show();
        } else {
            let _ = window.hide();
        }
    }
    if let Some(window) = app.get_webview_window("pet") {
        if settings.pet_enabled {
            let _ = window.show();
        } else {
            let _ = window.hide();
        }
    }
}

fn demo_event(kind: EventKind, payload: Value) -> NormalizedEvent {
    NormalizedEvent {
        v: islet_core::PROTOCOL_VERSION,
        id: format!("demo-{}", uuid::Uuid::new_v4()),
        ts: 0,
        host: HostId::Codex,
        surface: Surface::Cli,
        session_id: "demo-aurora".to_string(),
        cwd: Some("/Users/you/Code/aurora".to_string()),
        title: Some("重构登录流程".to_string()),
        kind,
        payload,
        reply: None,
    }
}

fn demo_has_session(core: &mut CoreState, now: i64) -> bool {
    core.snapshot(now)
        .sessions
        .iter()
        .any(|session| session.id == "demo-aurora")
}

fn demo_ensure(core: &mut CoreState, now: i64, working: bool) {
    if !demo_has_session(core, now) {
        core.apply(
            demo_event(EventKind::SessionStarted, json!({"message": "会话已开始"}))
                .sanitized(now, || "demo".into()),
            now,
        );
    }
    if working {
        core.apply(
            demo_event(
                EventKind::PromptSubmitted,
                json!({"message": "帮我重构登录流程，并补上测试"}),
            )
            .sanitized(now, || "demo".into()),
            now,
        );
        core.apply(
            demo_event(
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
    match kind {
        "reset" => {
            *core = CoreState::new();
            state.pending_replies.lock().unwrap().clear();
        }
        "prompt" | "session" => {
            demo_ensure(&mut core, now, true);
        }
        "progress" => {
            demo_ensure(&mut core, now, true);
            core.apply(
                demo_event(
                    EventKind::ProgressUpdated,
                    json!({"progress": 0.64, "label": "正在修改 auth/session.ts 与中间件"}),
                )
                .sanitized(now, || "demo".into()),
                now,
            );
        }
        "question" => {
            demo_ensure(&mut core, now, true);
            core.apply(
                demo_event(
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
            demo_ensure(&mut core, now, true);
            core.apply(
                demo_event(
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
            demo_ensure(&mut core, now, false);
            core.apply(
                demo_event(
                    EventKind::TurnCompleted,
                    json!({"message": "登录流程重构完成，12 项测试通过"}),
                )
                .sanitized(now, || "demo".into()),
                now,
            );
        }
        "fail" => {
            demo_ensure(&mut core, now, false);
            core.apply(
                demo_event(
                    EventKind::TurnFailed,
                    json!({"message": "类型检查失败：session.ts:42"}),
                )
                .sanitized(now, || "demo".into()),
                now,
            );
        }
        other => return Err(format!("未知演示类型：{other}")),
    }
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
    state.window_snapshots.capture(&state.core, false)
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
            InteractionState::Cancelled => "DeepSeek Harness 已取消这个请求".to_string(),
            InteractionState::Expired => "这个请求已超时".to_string(),
            InteractionState::Failed => "DeepSeek Harness 未接收这个回答".to_string(),
            InteractionState::Pending => "当前状态不能提交回答".to_string(),
        }),
    }
}

#[tauri::command]
fn get_settings(state: State<'_, Arc<AppState>>) -> SettingsView {
    state.settings.get()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    patch: SettingsPatch,
) -> Result<SettingsView, String> {
    let changes_visibility = patch.island_enabled.is_some() || patch.pet_enabled.is_some();
    let changes_offset = patch.island_top_offset.is_some();
    let saved = state
        .settings
        .patch(patch)
        .map_err(|error| error.to_string())?;
    if changes_visibility {
        apply_visibility(&app, &saved.settings);
    }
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
    let width = width.clamp(160.0, 480.0);
    let height = height.clamp(36.0, 900.0);
    let window = app
        .get_webview_window("island")
        .ok_or_else(|| "island window is not available".to_string())?;
    let offset = state.settings.get().settings.island_top_offset;
    position_island(&window, width, height, offset).map_err(|error| error.to_string())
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
fn show_island(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("island") {
        window.show().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn hide_island(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("island") {
        window.hide().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn show_pet(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("pet") {
        window.show().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn hide_pet(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("pet") {
        window.hide().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn start_pet_drag(window: tauri::WebviewWindow) -> Result<(), String> {
    window.start_dragging().map_err(|error| error.to_string())
}

#[tauri::command]
fn save_pet_position(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    x: f64,
    y: f64,
) -> Result<(), String> {
    let saved = state
        .settings
        .save_pet_position(x, y)
        .map_err(|error| error.to_string())?;
    let _ = app.emit("islet://settings", &saved);
    Ok(())
}

#[tauri::command]
fn list_pets(state: State<'_, Arc<AppState>>) -> Vec<pets::PetPack> {
    let _ = &state;
    pets::list_pets(&settings::host_home())
}

#[tauri::command]
async fn get_pet_image(pet_id: String) -> Result<pets::PetImage, String> {
    tauri::async_runtime::spawn_blocking(move || pets::image_for(&settings::host_home(), &pet_id))
        .await
        .map_err(|_| "读取宠物图集失败".to_string())?
        .ok_or_else(|| "找不到这个宠物包，或贴图无法读取".to_string())
}

#[tauri::command]
fn open_pets_dir() -> Result<(), String> {
    let dir = pets::codex_pets_dir(&settings::host_home());
    let target = if dir.is_dir() {
        dir
    } else if dir.parent().is_some_and(|parent| parent.is_dir()) {
        dir.parent().unwrap().to_path_buf()
    } else {
        settings::host_home()
    };
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(&target).status();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer").arg(&target).status();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(&target).status();
    result.map(|_| ()).map_err(|error| error.to_string())
}

#[tauri::command]
fn list_hosts() -> Vec<hosts::HostView> {
    hosts::list()
}

#[tauri::command]
fn set_host_enabled(host_id: String, enabled: bool) -> Result<hosts::HostView, String> {
    hosts::set_enabled(&host_id, enabled)
}

#[tauri::command]
fn get_hook_command() -> Result<String, String> {
    hosts::shim_command()
}

#[tauri::command]
fn emit_demo(state: State<'_, Arc<AppState>>, kind: String) -> Result<(), String> {
    run_demo(&state, &kind)
}

fn spawn_ticker(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        let mut last_signature = (0u64, String::new(), Option::<String>::None);
        loop {
            tokio::time::sleep(Duration::from_millis(600)).await;
            let capture = state.window_snapshots.capture(&state.core, true);
            let snapshot = &capture.snapshot;
            let signature = (
                snapshot.revision,
                format!("{:?}", snapshot.pet.mood),
                snapshot.pet.bubble.clone(),
            );
            if signature != last_signature {
                last_signature = signature;
                let _ = app.emit("islet://snapshot", capture);
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .on_window_event(|window, event| {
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
                window_snapshots: state::WindowSnapshots::default(),
                settings: store,
                runtime,
                app: Some(app.handle().clone()),
                pending_replies: state::PendingReplies::default(),
            });
            app.manage(state.clone());

            if let Some(window) = app.get_webview_window("island") {
                let _ = window.set_visible_on_all_workspaces(true);
                let _ = window.set_always_on_top(true);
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
                let _ = position_pet(&window, &initial_settings);
            }
            apply_visibility(app.handle(), &initial_settings);

            let app_handle = app.handle().clone();
            let ingress_state = state.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = ingress::serve(listener, ingress_state).await {
                    eprintln!("[islet-pet] ingress stopped: {error}");
                }
            });
            spawn_ticker(app_handle, state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_runtime_info,
            get_snapshot,
            mark_read,
            answer_prompt,
            answer_interaction,
            get_settings,
            save_settings,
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
            set_host_enabled,
            get_hook_command,
            emit_demo,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Islet Pet")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = _event
            {
                let _ = show_settings(_app);
            }
        });
}
