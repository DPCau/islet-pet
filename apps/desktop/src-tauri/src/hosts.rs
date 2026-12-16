//! Frontend-facing host descriptors and installation commands.

use crate::settings::host_home;
use islet_core::HostId;
use islet_hosts::{HostDescriptor, HostError};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostCapabilities {
    pub answer: bool,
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
}

fn events_for(id: &str) -> Vec<String> {
    let events: &[&str] = match id {
        "claude_code" | "codex" => &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PermissionRequest",
            "PostToolUse",
            "Stop",
            "SessionEnd",
        ],
        "workbuddy" => &[
            "SessionStart",
            "SessionEnd",
            "PreToolUse",
            "PostToolUse",
            "UserPromptSubmit",
            "Stop",
            "PreCompact",
        ],
        "workbuddy_cli" => &[
            "SessionStart",
            "SessionEnd",
            "PreToolUse",
            "PostToolUse",
            "UserPromptSubmit",
            "Stop",
            "Notification",
        ],
        "antigravity" => &["SessionStart", "PostToolUse", "PostInvocation", "Stop"],
        "dsh" => &[
            "session/event",
            "approval/request",
            "user-questions/request",
        ],
        _ => &[],
    };
    events.iter().map(|event| (*event).to_string()).collect()
}

fn capabilities_for(id: &str, installed: bool) -> HostCapabilities {
    match id {
        "dsh" => HostCapabilities {
            answer: installed,
            notify: false,
            observe: installed,
        },
        _ => HostCapabilities {
            answer: false,
            notify: true,
            observe: true,
        },
    }
}

fn normalize_status(raw: &HostDescriptor) -> String {
    if !raw.detected {
        return "not_detected".to_string();
    }
    if raw.id == "dsh" {
        return if raw.installed {
            "needs_review".to_string()
        } else {
            "unsupported".to_string()
        };
    }
    if raw.installed && matches!(raw.id.as_str(), "workbuddy" | "workbuddy_cli") {
        return "needs_review".to_string();
    }
    match raw.status.as_str() {
        "connected" => "connected".to_string(),
        "not_connected" | "not_installed" => "not_installed".to_string(),
        "error" => "error".to_string(),
        other => other.to_string(),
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
        "codex" => Some("只写 hooks.json，不修改 config.toml 的 notify。".to_string()),
        "workbuddy" => Some("写入后可能需要在 WorkBuddy hooks 面板确认，重载后生效。".to_string()),
        "workbuddy_cli" => {
            Some("外部修改需在 CLI/hooks 面板审核；Beta 功能，需 v1.16+。".to_string())
        }
        "antigravity" => {
            Some("仅观测，不接管权限审批；CLI 不读取 antigravity-cli/settings.json。".to_string())
        }
        _ => raw.note.clone(),
    }
}

fn view(raw: HostDescriptor) -> HostView {
    let status = normalize_status(&raw);
    HostView {
        capabilities: capabilities_for(&raw.id, raw.installed),
        events: events_for(&raw.id),
        note: note_for(&raw),
        id: raw.id,
        name: raw.name,
        surfaces: raw.surfaces,
        detected: raw.detected,
        installed: raw.installed,
        config_path: raw.config_path,
        status,
    }
}

pub fn list() -> Vec<HostView> {
    islet_hosts::detect_all(&host_home(), "")
        .into_iter()
        .map(view)
        .collect()
}

pub fn set_enabled(host_id: &str, enabled: bool) -> Result<HostView, String> {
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
    islet_hosts::set_enabled(&home, id, enabled, &command, &backup_root)
        .map_err(host_error_message)?;
    list()
        .into_iter()
        .find(|host| host.id == host_id)
        .ok_or_else(|| "安装后未能重新检测到该宿主".to_string())
}

fn host_error_message(error: HostError) -> String {
    match error {
        HostError::NotDetected { host } => {
            format!("未检测到 {host}，无法写入 hook。请先安装并启动一次宿主。")
        }
        other => other.to_string(),
    }
}

pub fn shim_command() -> Result<String, String> {
    if let Ok(value) = std::env::var("ISLET_PET_HOOK") {
        if !value.trim().is_empty() {
            return Ok(value);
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
            events_for("dsh"),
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
        let present = view(dsh(true));
        assert_eq!(present.status, "needs_review");
        assert_eq!(present.name, "DeepSeek Harness");
        assert!(present.capabilities.answer && present.capabilities.observe);
        let note = present.note.unwrap_or_default();
        assert!(note.contains("启用"));
        assert!(note.contains("不会改写"));
        assert!(note.contains("DeepSeek Harness"));

        let absent = view(dsh(false));
        assert_eq!(absent.status, "unsupported");
        assert!(!absent.capabilities.answer && !absent.capabilities.observe);
        assert!(absent.note.unwrap_or_default().contains("dsh plugin"));
    }
}
