//! Frontend-facing host descriptors and installation commands.

pub mod codex_probe;
use crate::settings::host_home;
use crate::state::AppState;
use islet_core::HostId;
use islet_hosts::{HostDescriptor, HostError, HostKey, Preflight};
use serde::Serialize;
use serde_json::Value;
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostCapabilities {
    pub answer: bool,
    pub approval: bool,
    pub tool_gate: bool,
    pub notify: bool,
    pub observe: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostView {
    pub id: String,
    pub name: String,
    pub surfaces: Vec<String>,
    pub detected: bool,
    pub installed: bool,
    pub config_path: Option<String>,
    pub status: String,
    pub note: Option<String>,
    pub events: Vec<String>,
    pub capabilities: HostCapabilities,
    pub interactive: bool,
    pub preflight: Preflight,
    pub last_seen: Option<i64>,
    pub probe_ok: bool,
}

fn capabilities_for(id: &str, installed: bool) -> HostCapabilities {
    match id {
        "dsh" => HostCapabilities {
            answer: installed,
            approval: installed,
            tool_gate: false,
            notify: false,
            observe: installed,
        },
        _ => HostCapabilities {
            answer: matches!(id, "claude_code" | "workbuddy" | "workbuddy_cli"),
            approval: matches!(id, "codex" | "claude_code" | "workbuddy" | "workbuddy_cli"),
            tool_gate: matches!(id, "gemini" | "antigravity"),
            notify: true,
            observe: true,
        },
    }
}

fn note_for(raw: &HostDescriptor) -> Option<String> {
    if !raw.detected {
        return Some("未检测到该宿主的配置目录或应用。安装宿主后刷新即可。".to_string());
    }
    match raw.id.as_str() {
        "dsh" => Some(if raw.installed {
            "已检测到桥接插件。请确认它已在 DeepSeek Harness 中启用，并重载或重启；本应用不会改写 DeepSeek Harness 的配置。".to_string()
        } else {
            "未检测到桥接插件。请通过 DeepSeek Harness 的插件管理或 dsh plugin 安装 integrations/deepseek-harness；本应用只检测，不会改写 DeepSeek Harness 的配置。".to_string()
        }),
        "claude_code" => raw.note.clone().or_else(|| {
            Some(
                "Claude Desktop 远程 SSH 会话需在远端机器安装 hook；本机仅覆盖本地会话。"
                    .to_string(),
            )
        }),
        "codex" => Some("请在 /hooks 审核并信任条目。原生 Hook 支持逐次审批，结构化提问需接入 app-server。".to_string()),
        "workbuddy" => Some("请在 WorkBuddy 的 Hook 面板确认后重载。逐次交互需宿主支持 PermissionRequest 和 updatedInput。".to_string()),
        "workbuddy_cli" => {
            Some("在 /hooks 面板审核。Hook 需 v1.16+，交互需支持 PermissionRequest 和 updatedInput 的版本。".to_string())
        }
        "gemini" => Some("在 /hooks 确认已加载。逐次确认适用于 BeforeTool，宿主仍会检查权限。".into()),
        "antigravity" => {
            Some("可逐次确认工具调用。允许后仍需通过宿主权限检查。".to_string())
        }
        _ => raw.note.clone(),
    }
}

fn view(
    raw: HostDescriptor,
    preflight: Preflight,
    last_seen: Option<i64>,
    probe_ok: bool,
) -> HostView {
    let status = if !raw.detected {
        "not_detected"
    } else if preflight.issue.is_some() || raw.status == "error" {
        "error"
    } else if !raw.installed {
        if raw.id == "dsh" {
            "unsupported"
        } else {
            "not_installed"
        }
    } else if last_seen.is_some() && (raw.id == "dsh" || probe_ok && preflight.current) {
        "connected"
    } else {
        "needs_review"
    }
    .to_owned();
    let events = if raw.id == "dsh" {
        vec![
            "session/event",
            "approval/request",
            "user-questions/request",
        ]
    } else {
        preflight.events.clone()
    };
    HostView {
        capabilities: capabilities_for(&raw.id, raw.installed),
        events: events.into_iter().map(String::from).collect(),
        note: note_for(&raw),
        id: raw.id,
        name: raw.name,
        surfaces: raw.surfaces,
        detected: raw.detected,
        installed: raw.installed,
        config_path: raw.config_path,
        interactive: raw.interactive,
        preflight,
        last_seen,
        probe_ok,
        status,
    }
}

// Only start the bundled shim, never a command read from a host config.
fn probe() -> bool {
    let Ok(path) = shim_path() else { return false };
    let Ok(mut child) = Command::new(path)
        .arg("--probe")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) => {
                return status.success()
                    && child
                        .wait_with_output()
                        .is_ok_and(|out| out.stdout == b"islet-hook-v1\n")
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

#[cfg(target_os = "macos")]
fn desktop_version(id: &str) -> Option<String> {
    if std::env::var_os("ISLET_PET_HOSTS_HOME").is_some() {
        return None;
    }
    let app = match id {
        "codex" => "Codex",
        "claude_code" => "Claude",
        "workbuddy" => "WorkBuddy",
        "antigravity" => "Antigravity",
        "dsh" => "DeepSeek Harness",
        _ => return None,
    };
    let info =
        plist::Value::from_file(format!("/Applications/{app}.app/Contents/Info.plist")).ok()?;
    let version = info
        .as_dictionary()?
        .get("CFBundleShortVersionString")?
        .as_string()?;
    Some(format!("桌面版 {version}"))
}

pub fn list(state: &AppState) -> Vec<HostView> {
    let home = host_home();
    let shim = shim_command().unwrap_or_default();
    let probe_ok = !shim.is_empty() && probe();
    let activity = state.host_activity.lock().unwrap().clone();
    islet_hosts::detect_all(&home, &shim)
        .into_iter()
        .map(|raw| {
            let mut report = islet_hosts::preflight(&home, &raw, &shim);
            #[cfg(target_os = "macos")]
            if report.version.is_none() {
                report.version = desktop_version(&raw.id);
            }
            let seen = raw
                .id
                .as_str()
                .into_host_id()
                .and_then(|id| activity.get(&id).copied());
            view(raw, report, seen, probe_ok)
        })
        .collect()
}

pub fn set_enabled(
    state: &AppState,
    host_id: &str,
    enabled: bool,
    interactive: bool,
) -> Result<HostView, String> {
    let id: HostId = serde_json::from_value(Value::String(host_id.to_string()))
        .map_err(|_| format!("未知宿主：{host_id}"))?;
    if id == HostId::Generic {
        return Err("通用宿主不需要安装配置".to_string());
    }
    if id == HostId::Dsh {
        return Err(
            "DeepSeek Harness 通过单独的 Host-only 桥接插件接入。请在 DeepSeek Harness 中安装并启用插件，本应用不会改写其配置。"
                .to_string(),
        );
    }
    let home = host_home();
    let backup_root = crate::settings::data_dir().join("backups");
    let command = if enabled {
        shim_command()?
    } else {
        String::new()
    };
    if enabled && !probe() {
        return Err("Hook 连通性检查失败，请检查本地入口或重新构建应用".into());
    }
    islet_hosts::set_mode(&home, id, enabled, interactive, &command, &backup_root)
        .map_err(host_error_message)?;
    if !interactive {
        state.revoke_source(id, islet_core::InteractionSource::Hook);
    }
    state.host_activity.lock().unwrap().remove(&id);
    list(state)
        .into_iter()
        .find(|host| host.id == host_id)
        .ok_or_else(|| "安装后未能重新检测到该宿主".to_string())
}

fn host_error_message(error: HostError) -> String {
    match error {
        HostError::NotDetected { host } => {
            format!("未检测到 {host}，无法写入 hook。请先安装并启动一次宿主。")
        }
        HostError::Io { path, source } => {
            format!("无法访问配置文件 {}（{source}）", path.display())
        }
        HostError::InvalidJson { .. } => "配置 JSON 无法解析，请修复后重新检测".to_owned(),
        HostError::InvalidConfig { message, .. }
        | HostError::Unsupported { message, .. }
        | HostError::InvalidArgument(message) => message,
        HostError::UnknownHost(_) => "未知宿主".to_owned(),
    }
}

fn shim_path() -> Result<PathBuf, String> {
    if let Ok(value) = std::env::var("ISLET_PET_HOOK") {
        if !value.trim().is_empty() {
            let path = PathBuf::from(value.trim().trim_matches(['\'', '"']));
            return path
                .is_absolute()
                .then_some(path)
                .filter(|path| path.is_file())
                .ok_or_else(|| "ISLET_PET_HOOK 需要指向程序的绝对路径".to_string());
        }
    }
    // A mount inside an AppImage disappears when the app exits. Never store
    // such a path in the host's persistent configuration.
    #[cfg(target_os = "linux")]
    if std::env::var_os("APPIMAGE").is_some() {
        return Err(
            "AppImage 内的 hook 路径不持久。请使用 deb 安装包，或用 ISLET_PET_HOOK 指定持久路径。"
                .to_string(),
        );
    }
    let path = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(executable_name())))
        .filter(|candidate| candidate.is_file())
        .ok_or_else(|| {
            "未找到同目录的 islet-hook；请构建 hook，或使用包含 hook 的应用包。".to_string()
        })?;
    Ok(path)
}

pub fn shim_command() -> Result<String, String> {
    let path = shim_path()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if !path
            .metadata()
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
        {
            return Err("islet-hook 缺少执行权限".into());
        }
    }
    let display = path
        .to_str()
        .ok_or_else(|| "hook 路径不是有效的 UTF-8。".to_string())?;
    #[cfg(unix)]
    return Ok(format!("'{}'", display.replace('\'', "'\\''")));
    #[cfg(windows)]
    {
        if display.contains('%') || display.contains('!') {
            return Err("hook 路径含有 % 或 !，请移动到不含这些字符的目录。".to_string());
        }
        Ok(format!("\"{display}\""))
    }
}

fn executable_name() -> &'static str {
    if cfg!(windows) {
        "islet-hook.exe"
    } else {
        "islet-hook"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dsh(installed: bool) -> HostDescriptor {
        HostDescriptor {
            id: "dsh".to_string(),
            name: "DeepSeek Harness".to_string(),
            surfaces: vec!["desktop".to_string()],
            detected: true,
            installed,
            interactive: false,
            config_path: None,
            status: if installed {
                "connected"
            } else {
                "not_connected"
            }
            .to_string(),
            note: Some("来自检测层的说明".to_string()),
        }
    }

    #[test]
    fn dsh_uses_its_full_name_and_only_advertises_installed_capabilities() {
        assert_eq!(HostId::Dsh.label(), "DeepSeek Harness");
        assert_eq!(
            view(dsh(true), Preflight::default(), None, true).events,
            vec![
                "session/event",
                "approval/request",
                "user-questions/request"
            ]
        );
        let absent = capabilities_for("dsh", false);
        assert!(!absent.answer && !absent.notify && !absent.observe);
        let installed = capabilities_for("dsh", true);
        assert!(installed.answer && !installed.notify && installed.observe);
    }

    #[test]
    fn dsh_requires_host_review_after_the_plugin_manifest_appears() {
        let present = view(dsh(true), Preflight::default(), None, true);
        assert_eq!(present.status, "needs_review");
        assert_eq!(present.name, "DeepSeek Harness");
        assert!(present.capabilities.answer && present.capabilities.observe);
        let note = present.note.unwrap_or_default();
        assert!(note.contains("启用"));
        assert!(note.contains("不会改写"));
        assert!(note.contains("DeepSeek Harness"));

        let absent = view(dsh(false), Preflight::default(), None, true);
        assert_eq!(absent.status, "unsupported");
        assert!(!absent.capabilities.answer && !absent.capabilities.observe);
        assert!(absent.note.unwrap_or_default().contains("dsh plugin"));
    }
}
