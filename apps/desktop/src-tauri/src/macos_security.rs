//! First-open help. Never infer the effective Gatekeeper policy from a command exit code.
use crate::updates::require_settings;
use serde::Serialize;
#[cfg(target_os = "macos")]
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GatekeeperStatus {
    supported: bool,
    enabled: Option<bool>,
    message: &'static str,
}

#[cfg(any(target_os = "macos", test))]
fn read_status_output(output: &[u8]) -> GatekeeperStatus {
    let (enabled, message) = match String::from_utf8_lossy(output).trim() {
        "assessments enabled" => (Some(true), "Gatekeeper 已启用"),
        "assessments disabled" => (Some(false), "Gatekeeper 已关闭，整台 Mac 允许任何来源"),
        _ => (None, "无法确认当前策略，请查看系统设置"),
    };
    GatekeeperStatus {
        supported: true,
        enabled,
        message,
    }
}

fn status() -> GatekeeperStatus {
    #[cfg(target_os = "macos")]
    {
        let output = Command::new("/usr/sbin/spctl").arg("--status").output();
        match output {
            Ok(out) if out.status.success() => read_status_output(&out.stdout),
            _ => read_status_output(b""),
        }
    }
    #[cfg(not(target_os = "macos"))]
    GatekeeperStatus {
        supported: false,
        enabled: None,
        message: "此选项仅支持 macOS",
    }
}

#[tauri::command]
pub async fn get_gatekeeper_status(
    window: tauri::WebviewWindow,
) -> Result<GatekeeperStatus, String> {
    require_settings(window.label())?;
    tokio::task::spawn_blocking(status)
        .await
        .map_err(|_| "无法读取系统安全状态。".into())
}

#[tauri::command]
pub async fn open_security_settings(window: tauri::WebviewWindow) -> Result<(), String> {
    require_settings(window.label())?;
    #[cfg(target_os = "macos")]
    if Command::new("/usr/bin/open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy")
        .status()
        .is_ok_and(|s| s.success())
    {
        return Ok(());
    }
    Err("请手动打开「系统设置 → 隐私与安全性」。".into())
}

#[cfg(any(target_os = "macos", test))]
fn change_policy(
    allow: bool,
    read: impl Fn() -> GatekeeperStatus,
    authorize: impl FnOnce(bool) -> Result<(), String>,
) -> Result<GatekeeperStatus, String> {
    if read().enabled != Some(allow) {
        return Err("当前策略未知或已改变，请刷新状态。".into());
    }
    authorize(allow)?;
    let after = read();
    match after.enabled {
        Some(enabled) if enabled != allow => Ok(after),
        Some(true) => Err(
            "Gatekeeper 仍然启用。请在「隐私与安全性」中确认是否允许「任何来源」，然后刷新状态。"
                .into(),
        ),
        _ => Err("无法确认策略已生效，请在「隐私与安全性」中检查并恢复保护。".into()),
    }
}

#[cfg(target_os = "macos")]
fn authorize(allow: bool, language: crate::locale::Language) -> Result<(), String> {
    // Only the fixed command and a trusted catalog string reach AppleScript.
    let (command, prompt) = if allow {
        (
            "/usr/sbin/spctl --global-disable",
            "允许在系统设置中选择任何来源，会影响整台 Mac 的应用安全。",
        )
    } else {
        (
            "/usr/sbin/spctl --global-enable",
            "在这台 Mac 上重新启用 Gatekeeper。",
        )
    };
    let prompt = serde_json::to_string(language.text(prompt)).expect("string serialization");
    let script =
        format!("do shell script \"{command}\" with prompt {prompt} with administrator privileges");
    let out = Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .map_err(|_| "无法请求系统授权。")?;
    if out.status.success() {
        Ok(())
    } else if String::from_utf8_lossy(&out.stderr).contains("-128") {
        Err("已取消管理员认证。".into())
    } else {
        Err("授权未完成，或系统不支持此操作。请查看「隐私与安全性」。".into())
    }
}

#[tauri::command]
pub async fn set_gatekeeper_allow_all(
    window: tauri::WebviewWindow,
    allow: bool,
    confirmed: bool,
    state: tauri::State<'_, std::sync::Arc<crate::state::AppState>>,
) -> Result<GatekeeperStatus, String> {
    require_settings(window.label())?;
    if !confirmed {
        return Err("请先确认对整台 Mac 的影响。".into());
    }
    let _activity = state
        .updates
        .activity
        .try_read()
        .map_err(|_| "正在安装更新。")?;
    #[cfg(target_os = "macos")]
    {
        let language = state.settings.get().settings.language;
        return tokio::task::spawn_blocking(move || {
            change_policy(allow, status, |allow| authorize(allow, language))
        })
        .await
        .map_err(|_| "系统授权中断。")?;
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = allow;
        Err(status().message.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_or_changed_policy_never_prompts() {
        for text in ["unknown enabled", "assessments disabled", ""] {
            assert!(
                change_policy(true, || read_status_output(text.as_bytes()), |_| panic!()).is_err()
            );
        }
        assert!(require_settings("pet").is_err());
    }
    #[test]
    fn cancellation_failure_and_unchanged_policy_are_not_success() {
        let enabled = || read_status_output(b"assessments enabled\n");
        for error in ["取消", "拒绝"] {
            assert_eq!(
                change_policy(true, enabled, |_| Err(error.into())).unwrap_err(),
                error
            );
        }
        assert!(change_policy(true, enabled, |_| Ok(())).is_err());
    }
    #[test]
    fn both_directions_require_readback() {
        let active = std::cell::Cell::new(true);
        let read = || {
            read_status_output(if active.get() {
                b"assessments enabled"
            } else {
                b"assessments disabled"
            })
        };
        for allow in [true, false] {
            let after = change_policy(allow, read, |requested| {
                active.set(!requested);
                Ok(())
            })
            .unwrap();
            assert_eq!(after.enabled, Some(!allow));
        }
    }
}
