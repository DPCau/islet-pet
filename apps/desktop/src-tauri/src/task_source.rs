use crate::state::{now_ms, AppState};
use islet_core::{HostId, PendingPrompt};
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub fn open_prompt_source(state: State<'_, Arc<AppState>>, event_id: String) -> Result<(), String> {
    let source = state
        .core
        .lock()
        .unwrap()
        .snapshot(now_ms())
        .sessions
        .into_iter()
        .filter(|session| !session.ended)
        .filter_map(|session| session.pending)
        .find(|prompt| prompt.event_id == event_id)
        .ok_or_else(|| "这条提醒已结束".to_owned())?;
    open(&source)
}

pub fn open(prompt: &PendingPrompt) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let origin = prompt.source_app.as_deref().filter(|id| {
            matches!(
                *id,
                "com.apple.Terminal"
                    | "com.googlecode.iterm2"
                    | "dev.warp.Warp-Stable"
                    | "com.mitchellh.ghostty"
                    | "com.microsoft.VSCode"
                    | "com.todesktop.230313mzl4w4u92"
                    | "com.google.antigravity"
                    | "com.tencent.workbuddy.mac"
                    | "com.deepseek.dsh"
                    | "com.openai.codex"
                    | "com.anthropic.claudefordesktop"
            )
        });
        let platform = match prompt.host {
            HostId::ClaudeCode => Some("com.anthropic.claudefordesktop"),
            HostId::Codex => Some("com.openai.codex"),
            HostId::Workbuddy | HostId::WorkbuddyCli => Some("com.tencent.workbuddy.mac"),
            HostId::Antigravity => Some("com.google.antigravity"),
            HostId::Dsh => Some("com.deepseek.dsh"),
            HostId::Gemini | HostId::Generic => None,
        };
        for id in origin
            .into_iter()
            .chain(platform.filter(|id| Some(*id) != origin))
        {
            if std::process::Command::new("/usr/bin/open")
                .args(["-b", id])
                .output()
                .is_ok_and(|output| output.status.success())
            {
                return Ok(());
            }
        }
    }
    let _ = prompt;
    Err("请回到发起这条提醒的终端或应用".into())
}
