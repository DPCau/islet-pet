use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use std::{collections::HashMap, sync::Mutex, time::Duration};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::oneshot;

#[derive(Default)]
pub struct Renderer {
    pending: Mutex<HashMap<String, oneshot::Sender<Option<Vec<u8>>>>>,
}

struct Pending<'a> {
    renderer: &'a Renderer,
    id: String,
}

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        self.renderer.pending.lock().unwrap().remove(&self.id);
    }
}

#[tauri::command]
pub fn board_render_result(
    window: tauri::WebviewWindow,
    state: State<'_, Renderer>,
    id: String,
    data: Option<String>,
) {
    if window.label() != "board-renderer" {
        return;
    }
    if let Some(sender) = state.pending.lock().unwrap().remove(&id) {
        let data = data
            .filter(|encoded| encoded.len() <= 12 * 1024 * 1024)
            .and_then(|encoded| STANDARD.decode(encoded).ok());
        let _ = sender.send(data);
    }
}

pub fn install(app: &AppHandle) {
    app.manage(Renderer::default());
}

pub async fn draw(app: &AppHandle, job: Value) -> Option<Vec<u8>> {
    let state = app.state::<Renderer>();
    if app.get_webview_window("board-renderer").is_none() {
        let (tx, rx) = oneshot::channel();
        let handle = app.clone();
        app.run_on_main_thread(move || {
            let result = handle.get_webview_window("board-renderer").is_some()
                || WebviewWindowBuilder::new(
                    &handle,
                    "board-renderer",
                    WebviewUrl::App("index.html?view=board-renderer".into()),
                )
                .visible(false)
                .incognito(true)
                .skip_taskbar(true)
                .build()
                .is_ok();
            let _ = tx.send(result);
        })
        .ok()?;
        if !rx.await.ok()? {
            return None;
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    let (tx, mut rx) = oneshot::channel();
    state.pending.lock().unwrap().insert(id.clone(), tx);
    let _pending = Pending {
        renderer: &state,
        id: id.clone(),
    };
    let job = serde_json::json!({ "id": id, "job": job });
    // A newly created webview may still be loading its event listener. The
    // renderer deduplicates each job ID while it is running.
    for _ in 0..60 {
        let _ = app.emit_to("board-renderer", "islet://board-render", &job);
        if let Ok(result) = tokio::time::timeout(Duration::from_millis(500), &mut rx).await {
            return result.ok().flatten();
        }
    }
    None
}
