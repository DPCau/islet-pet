//! Host adapters: detect installed AI hosts and manage only our own hook entries.
//!
//! The public API is intentionally filesystem-only so it can be exercised against
//! temporary home directories. This crate never talks to a real host process and
//! never modifies entries that do not carry the `islet-pet` marker.

mod preflight;
use islet_core::HostId;
pub use preflight::{preflight, Preflight};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Marker embedded in every command string written by this crate.
pub const ISLET_MARKER: &str = "islet-pet";
const INTERACTION_FLAG: &str = " --interact";

pub fn supports_interactive_hook(id: HostId) -> bool {
    !matches!(id, HostId::Generic | HostId::Dsh)
}

const EVENT_SESSION_START: &str = "SessionStart";
const EVENT_SESSION_END: &str = "SessionEnd";
const EVENT_USER_PROMPT_SUBMIT: &str = "UserPromptSubmit";
const EVENT_PRE_TOOL_USE: &str = "PreToolUse";
const EVENT_PERMISSION_REQUEST: &str = "PermissionRequest";
const EVENT_POST_TOOL_USE: &str = "PostToolUse";
const EVENT_POST_INVOCATION: &str = "PostInvocation";
const EVENT_STOP: &str = "Stop";
const EVENT_PRE_COMPACT: &str = "PreCompact";

const CLAUDE_EVENTS: &[&str] = &[
    EVENT_SESSION_START,
    EVENT_USER_PROMPT_SUBMIT,
    EVENT_PRE_TOOL_USE,
    EVENT_PERMISSION_REQUEST,
    EVENT_POST_TOOL_USE,
    EVENT_STOP,
    EVENT_SESSION_END,
];

const CODEX_EVENTS: &[&str] = &[
    EVENT_SESSION_START,
    EVENT_USER_PROMPT_SUBMIT,
    EVENT_PRE_TOOL_USE,
    EVENT_PERMISSION_REQUEST,
    EVENT_POST_TOOL_USE,
    EVENT_STOP,
    EVENT_SESSION_END,
];

const WORKBUDDY_EVENTS: &[&str] = &[
    EVENT_SESSION_START,
    EVENT_PERMISSION_REQUEST,
    EVENT_SESSION_END,
    EVENT_PRE_TOOL_USE,
    EVENT_POST_TOOL_USE,
    EVENT_USER_PROMPT_SUBMIT,
    EVENT_STOP,
    EVENT_PRE_COMPACT,
];

const CODEBUDDY_EVENTS: &[&str] = &[
    EVENT_SESSION_START,
    EVENT_SESSION_END,
    EVENT_PRE_TOOL_USE,
    EVENT_PERMISSION_REQUEST,
    EVENT_POST_TOOL_USE,
    EVENT_USER_PROMPT_SUBMIT,
    EVENT_STOP,
    EVENT_PRE_COMPACT,
    "Notification",
];

const GEMINI_EVENTS: &[&str] = &[
    EVENT_SESSION_START,
    EVENT_SESSION_END,
    "BeforeAgent",
    "AfterAgent",
    "BeforeTool",
    "AfterTool",
    "Notification",
];

const ANTIGRAVITY_EVENTS: &[&str] = &[
    EVENT_SESSION_START,
    EVENT_POST_TOOL_USE,
    EVENT_POST_INVOCATION,
    EVENT_STOP,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostDescriptor {
    pub id: String,
    pub name: String,
    pub surfaces: Vec<String>,
    pub detected: bool,
    pub installed: bool,
    pub config_path: Option<String>,
    pub status: String,
    pub note: Option<String>,
    pub interactive: bool,
}

/// Errors returned by hook installation and removal.
#[derive(Debug)]
pub enum HostError {
    Io { path: PathBuf, source: io::Error },
    InvalidJson { path: PathBuf, message: String },
    InvalidConfig { path: PathBuf, message: String },
    NotDetected { host: String },
    Unsupported { host: String, message: String },
    UnknownHost(String),
    InvalidArgument(String),
}

impl HostError {
    fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "failed to access {}: {source}", path.display())
            }
            Self::InvalidJson { path, message } => {
                write!(f, "invalid JSON in {}: {message}", path.display())
            }
            Self::InvalidConfig { path, message } => {
                write!(f, "invalid host config in {}: {message}", path.display())
            }
            Self::NotDetected { host } => write!(f, "host {host} was not detected"),
            Self::Unsupported { host, message } => write!(f, "{host} is unsupported: {message}"),
            Self::UnknownHost(host) => write!(f, "unknown host: {host}"),
            Self::InvalidArgument(message) => write!(f, "invalid argument: {message}"),
        }
    }
}

impl std::error::Error for HostError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Accept either a [`HostId`] or the snake_case identifier used by the UI/JSON.
pub trait HostKey {
    fn into_host_id(self) -> Option<HostId>;
}

impl HostKey for HostId {
    fn into_host_id(self) -> Option<HostId> {
        Some(self)
    }
}

impl HostKey for &HostId {
    fn into_host_id(self) -> Option<HostId> {
        Some(*self)
    }
}

impl HostKey for &str {
    fn into_host_id(self) -> Option<HostId> {
        parse_host_id(self)
    }
}

impl HostKey for &&str {
    fn into_host_id(self) -> Option<HostId> {
        parse_host_id(self)
    }
}

impl HostKey for String {
    fn into_host_id(self) -> Option<HostId> {
        parse_host_id(&self)
    }
}

impl HostKey for &String {
    fn into_host_id(self) -> Option<HostId> {
        parse_host_id(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfigKind {
    CommonHooks,
    Antigravity,
    DshReadOnly,
}

#[derive(Debug, Clone, Copy)]
struct HostSpec {
    id: HostId,
    name: &'static str,
    surfaces: &'static [&'static str],
    config_relative: Option<&'static str>,
    kind: ConfigKind,
    events: &'static [&'static str],
}

const HOST_SPECS: &[HostSpec] = &[
    HostSpec {
        id: HostId::ClaudeCode,
        name: "Claude Code",
        surfaces: &["cli", "desktop"],
        config_relative: Some(".claude/settings.json"),
        kind: ConfigKind::CommonHooks,
        events: CLAUDE_EVENTS,
    },
    HostSpec {
        id: HostId::Codex,
        name: "Codex",
        surfaces: &["cli", "desktop"],
        config_relative: Some(".codex/hooks.json"),
        kind: ConfigKind::CommonHooks,
        events: CODEX_EVENTS,
    },
    HostSpec {
        id: HostId::Workbuddy,
        name: "WorkBuddy",
        surfaces: &["desktop"],
        config_relative: Some(".workbuddy/settings.json"),
        kind: ConfigKind::CommonHooks,
        events: WORKBUDDY_EVENTS,
    },
    HostSpec {
        id: HostId::WorkbuddyCli,
        name: "WorkBuddy Code CLI",
        surfaces: &["cli"],
        config_relative: Some(".codebuddy/settings.json"),
        kind: ConfigKind::CommonHooks,
        events: CODEBUDDY_EVENTS,
    },
    HostSpec {
        id: HostId::Antigravity,
        name: "Antigravity",
        surfaces: &["cli", "desktop", "ide"],
        config_relative: Some(".gemini/config/hooks.json"),
        kind: ConfigKind::Antigravity,
        events: ANTIGRAVITY_EVENTS,
    },
    HostSpec {
        id: HostId::Gemini,
        name: "Gemini CLI",
        surfaces: &["cli"],
        config_relative: Some(".gemini/settings.json"),
        kind: ConfigKind::CommonHooks,
        events: GEMINI_EVENTS,
    },
    HostSpec {
        id: HostId::Dsh,
        name: "DeepSeek Harness",
        surfaces: &["desktop"],
        config_relative: None,
        kind: ConfigKind::DshReadOnly,
        events: &[],
    },
];

/// Detect all required hosts using only the supplied home directory.
///
/// `shim_command` is accepted as part of the stable adapter API. Installed state
/// is determined by the stable `islet-pet` marker, so changing the shim path does
/// not make an existing installation disappear.
pub fn detect_all(home: &Path, _shim_command: &str) -> Vec<HostDescriptor> {
    HOST_SPECS
        .iter()
        .map(|spec| descriptor_for(home, spec))
        .collect()
}

/// Enable or disable one host adapter.
///
/// Enabling an undetected host is an error and creates no files. DeepSeek Harness is
/// intentionally detection-only and rejects all writes. For JSON-backed hosts,
/// only entries carrying [`ISLET_MARKER`] are added, replaced, or removed.
pub fn set_enabled<H: HostKey>(
    home: &Path,
    id: H,
    enabled: bool,
    shim_command: &str,
    backup_root: &Path,
) -> Result<HostDescriptor, HostError> {
    set_mode(home, id, enabled, false, shim_command, backup_root)
}

pub fn set_mode<H: HostKey>(
    home: &Path,
    id: H,
    enabled: bool,
    interactive: bool,
    shim_command: &str,
    backup_root: &Path,
) -> Result<HostDescriptor, HostError> {
    let host_id = id
        .into_host_id()
        .ok_or_else(|| HostError::UnknownHost("unknown".to_string()))?;
    let spec =
        spec_for(host_id).ok_or_else(|| HostError::UnknownHost(host_id.as_str().to_string()))?;

    if interactive && (!enabled || !supports_interactive_hook(host_id)) {
        return Err(HostError::Unsupported {
            host: host_id.as_str().to_string(),
            message: "该宿主未提供可用的交互 Hook".to_string(),
        });
    }
    if spec.kind == ConfigKind::DshReadOnly {
        return Err(HostError::Unsupported {
            host: spec.id.as_str().to_string(),
            message: "DeepSeek Harness is detection-only; no configuration was written".to_string(),
        });
    }

    let detected = host_detected(home, spec.id);
    if enabled {
        if !detected {
            return Err(HostError::NotDetected {
                host: spec.id.as_str().to_string(),
            });
        }
        if shim_command.trim().is_empty() {
            return Err(HostError::InvalidArgument(
                "shim_command must not be empty".to_string(),
            ));
        }
    }

    let config_path = spec
        .config_relative
        .map(|relative| home.join(relative))
        .ok_or_else(|| HostError::Unsupported {
            host: spec.id.as_str().to_string(),
            message: "host has no writable JSON configuration".to_string(),
        })?;

    if config_path.is_symlink() {
        return Err(HostError::InvalidArgument(
            "配置文件是符号链接，请手动管理".into(),
        ));
    }
    let existing = read_json_if_exists(&config_path)?;
    if !enabled && existing.is_none() {
        return Ok(descriptor_for(home, spec));
    }

    if enabled
        && interactive
        && preflight::hooks_disabled(home, host_id, existing.as_ref().unwrap_or(&Value::Null))
            != Some(false)
    {
        return Err(HostError::InvalidArgument(
            "请先在宿主中确认 Hook 已启用并重新检测".into(),
        ));
    }
    let original = existing.clone();
    let mut candidate = existing.unwrap_or_else(|| Value::Object(Map::new()));
    let command = hook_command(shim_command, spec.id, false);
    let interactive_command = interactive.then(|| hook_command(shim_command, spec.id, true));

    match spec.kind {
        ConfigKind::CommonHooks => merge_common_config(
            &mut candidate,
            spec,
            enabled,
            &command,
            interactive_command.as_deref(),
        )?,
        ConfigKind::Antigravity => merge_antigravity_config(
            &mut candidate,
            enabled,
            &command,
            interactive_command.as_deref(),
        )?,
        ConfigKind::DshReadOnly => unreachable!(),
    }

    let changed = original.as_ref() != Some(&candidate);
    if !changed {
        return Ok(descriptor_for(home, spec));
    }

    let original_bytes = match fs::read(&config_path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(HostError::io(&config_path, error)),
    };
    let permissions = match fs::metadata(&config_path) {
        Ok(metadata) => Some(metadata.permissions()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(HostError::io(&config_path, error)),
    };

    if let Some(bytes) = original_bytes.as_deref() {
        backup_config(
            backup_root,
            spec.id.as_str(),
            &config_path,
            bytes,
            permissions.as_ref(),
        )?;
    }

    let mut serialized =
        serde_json::to_vec_pretty(&candidate).map_err(|error| HostError::InvalidConfig {
            path: config_path.clone(),
            message: error.to_string(),
        })?;
    serialized.push(b'\n');
    atomic_write(&config_path, &serialized, permissions.as_ref())?;

    Ok(descriptor_for(home, spec))
}

fn parse_host_id(value: &str) -> Option<HostId> {
    match value {
        "claude_code" | "claude-code" | "claudeCode" => Some(HostId::ClaudeCode),
        "codex" => Some(HostId::Codex),
        "workbuddy" => Some(HostId::Workbuddy),
        "workbuddy_cli" | "workbuddy-cli" | "workbuddyCodeCli" => Some(HostId::WorkbuddyCli),
        "antigravity" => Some(HostId::Antigravity),
        "gemini" => Some(HostId::Gemini),
        "dsh" => Some(HostId::Dsh),
        "generic" => Some(HostId::Generic),
        _ => None,
    }
}

fn spec_for(id: HostId) -> Option<&'static HostSpec> {
    HOST_SPECS.iter().find(|spec| spec.id == id)
}

fn descriptor_for(home: &Path, spec: &HostSpec) -> HostDescriptor {
    let detected = host_detected(home, spec.id);
    let config_path = host_config_path(home, spec.id);

    if !detected {
        return HostDescriptor {
            id: spec.id.as_str().to_string(),
            name: spec.name.to_string(),
            surfaces: spec.surfaces.iter().map(|s| (*s).to_string()).collect(),
            detected: false,
            installed: false,
            config_path: config_path.map(path_to_string),
            status: "not_installed".to_string(),
            note: None,
            interactive: false,
        };
    }

    let (installed, status, note) = match spec.kind {
        ConfigKind::DshReadOnly => {
            let installed = config_path.as_deref().is_some_and(dsh_bridge_installed);
            (
                installed,
                if installed {
                    "connected"
                } else {
                    "not_connected"
                }
                .to_string(),
                Some(if installed {
                    "已检测到桥接插件。请在 DeepSeek Harness 中确认插件已启用，并重载或重启；本应用不会写入其配置".to_string()
                } else {
                    "本应用只读检测，不写入配置。请通过 DeepSeek Harness 的插件管理或 dsh plugin 安装桥接插件".to_string()
                }),
            )
        }
        ConfigKind::CommonHooks | ConfigKind::Antigravity => {
            let Some(path) = config_path.as_ref() else {
                return HostDescriptor {
                    id: spec.id.as_str().to_string(),
                    name: spec.name.to_string(),
                    surfaces: spec.surfaces.iter().map(|s| (*s).to_string()).collect(),
                    detected: true,
                    installed: false,
                    config_path: None,
                    status: "not_connected".to_string(),
                    note: None,
                    interactive: false,
                };
            };

            match read_json_if_exists(path) {
                Ok(Some(document)) => match config_contains_our_hooks(spec.kind, &document) {
                    Ok(installed) => {
                        let mut note = installed_note(spec.id, installed);
                        if !installed && spec.id == HostId::Antigravity {
                            note = Some("可选工具调用前逐次确认".to_string());
                        }
                        (
                            installed,
                            if installed {
                                "connected"
                            } else {
                                "not_connected"
                            }
                            .to_string(),
                            note,
                        )
                    }
                    Err(message) => (false, "error".to_string(), Some(message)),
                },
                Ok(None) => {
                    let note = if spec.id == HostId::Antigravity {
                        Some("可选工具调用前逐次确认".to_string())
                    } else {
                        None
                    };
                    (false, "not_connected".to_string(), note)
                }
                Err(error) => (false, "error".to_string(), Some(error.to_string())),
            }
        }
    };

    HostDescriptor {
        id: spec.id.as_str().to_string(),
        name: spec.name.to_string(),
        surfaces: spec.surfaces.iter().map(|s| (*s).to_string()).collect(),
        detected: true,
        installed,
        config_path: config_path.clone().map(path_to_string),
        status,
        note,
        interactive: installed
            && config_path
                .as_deref()
                .and_then(|path| read_json_if_exists(path).ok().flatten())
                .is_some_and(|doc| has_interactive_entries(spec.id, &doc)),
    }
}

fn installed_note(host: HostId, installed: bool) -> Option<String> {
    if installed && matches!(host, HostId::Workbuddy | HostId::WorkbuddyCli) {
        Some("已写入，请在 WorkBuddy hooks 面板确认".to_string())
    } else {
        None
    }
}

fn host_detected(home: &Path, host: HostId) -> bool {
    match host {
        HostId::ClaudeCode => home.join(".claude").exists() || home.join(".claude.json").exists(),
        HostId::Codex => home.join(".codex").exists(),
        HostId::Workbuddy => home.join(".workbuddy").exists(),
        HostId::WorkbuddyCli => home.join(".codebuddy").exists(),
        HostId::Antigravity => [
            ".gemini/antigravity",
            ".gemini/antigravity-cli",
            ".gemini/antigravity-ide",
            ".gemini/config",
        ]
        .iter()
        .any(|relative| home.join(relative).exists()),
        HostId::Gemini => [
            ".gemini/settings.json",
            ".gemini/google_accounts.json",
            ".gemini/oauth_creds.json",
            ".gemini/installation_id",
            ".gemini/projects.json",
        ]
        .iter()
        .any(|relative| home.join(relative).is_file()),
        HostId::Dsh => home.join(".dsh").exists(),
        HostId::Generic => false,
    }
}

fn host_config_path(home: &Path, host: HostId) -> Option<PathBuf> {
    if host == HostId::Dsh {
        return dsh_preferred_profile_manifest(home);
    }
    spec_for(host)
        .and_then(|spec| spec.config_relative)
        .map(|relative| home.join(relative))
}

fn dsh_preferred_profile_manifest(home: &Path) -> Option<PathBuf> {
    let profiles = home.join(".dsh/profiles");
    let entries = fs::read_dir(&profiles).ok()?;
    let mut names: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();

    names.sort_by_key(|name| name != "desktop");
    let mut paths = names
        .into_iter()
        .map(|name| profiles.join(name).join("package.json"));
    let first = paths.next()?;
    if dsh_bridge_installed(&first) {
        return Some(first);
    }
    Some(
        paths
            .find(|path| dsh_bridge_installed(path))
            .unwrap_or(first),
    )
}

fn dsh_bridge_installed(manifest: &Path) -> bool {
    let Ok(Some(config)) = read_json_if_exists(manifest) else {
        return false;
    };
    const BRIDGE: &str = "dsh-islet-pet-bridge";
    config
        .pointer("/dsh/profile/bundles")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items
                .iter()
                .any(|item| item == BRIDGE || item["name"] == BRIDGE)
        })
        || config["dependencies"].get(BRIDGE).is_some()
}

fn path_to_string(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

fn read_json_if_exists(path: &Path) -> Result<Option<Value>, HostError> {
    match fs::read(path) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|error| HostError::InvalidJson {
                    path: path.to_path_buf(),
                    message: error.to_string(),
                })
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(HostError::io(path, error)),
    }
}

fn config_contains_our_hooks(kind: ConfigKind, document: &Value) -> Result<bool, String> {
    let root = document
        .as_object()
        .ok_or_else(|| "根节点必须是 JSON 对象".to_string())?;

    match kind {
        ConfigKind::CommonHooks => {
            let Some(hooks) = root.get("hooks") else {
                return Ok(false);
            };
            let hooks = hooks
                .as_object()
                .ok_or_else(|| "hooks 必须是 JSON 对象".to_string())?;
            Ok(contains_marked_command(&Value::Object(hooks.clone())))
        }
        ConfigKind::Antigravity => Ok(root
            .get(ISLET_MARKER)
            .is_some_and(is_owned_antigravity_group)),
        ConfigKind::DshReadOnly => Ok(false),
    }
}

fn contains_marked_command(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            if let Some(command) = map.get("command") {
                if command_is_marked(command) {
                    return true;
                }
            }
            map.values().any(contains_marked_command)
        }
        Value::Array(items) => items.iter().any(contains_marked_command),
        _ => false,
    }
}

fn command_is_marked(value: &Value) -> bool {
    value.as_str().and_then(marked_host).is_some()
}

fn marked_host(command: &str) -> Option<&str> {
    // Only match the arguments we append. Paths or comments can include the brand.
    let (shim, host) = command
        .trim_end()
        .strip_suffix(ISLET_MARKER)?
        .strip_suffix(" --")?
        .rsplit_once(" --host ")?;
    (!shim.trim().is_empty() && HOST_SPECS.iter().any(|spec| spec.id.as_str() == host))
        .then_some(host)
}

fn interactive_events(host: HostId) -> &'static [&'static str] {
    match host {
        HostId::ClaudeCode | HostId::Workbuddy | HostId::WorkbuddyCli => {
            &[EVENT_PERMISSION_REQUEST, EVENT_PRE_TOOL_USE]
        }
        HostId::Codex => &[EVENT_PERMISSION_REQUEST],
        HostId::Gemini => &["BeforeTool"],
        HostId::Antigravity => &[EVENT_PRE_TOOL_USE],
        _ => &[],
    }
}

pub fn interactive_configured(home: &Path, host: HostId) -> bool {
    if !supports_interactive_hook(host) {
        return false;
    }
    let Some(document) =
        host_config_path(home, host).and_then(|path| read_json_if_exists(&path).ok().flatten())
    else {
        return false;
    };
    !preflight::hooks_disabled(home, host, &document).unwrap_or(true)
        && has_interactive_entries(host, &document)
}

fn has_interactive_entries(host: HostId, document: &Value) -> bool {
    if !supports_interactive_hook(host) {
        return false;
    }
    let hooks = if host == HostId::Antigravity {
        if !is_owned_antigravity_group(&document[ISLET_MARKER]) {
            return false;
        }
        &document[ISLET_MARKER]
    } else {
        &document["hooks"]
    };
    interactive_events(host).iter().all(|event| {
        hooks[*event].as_array().is_some_and(|groups| {
            groups
                .iter()
                .filter_map(|group| group["hooks"].as_array())
                .flatten()
                .any(|entry| {
                    let Some(command) = entry["command"].as_str() else {
                        return false;
                    };
                    entry["type"] == "command"
                        && marked_host(command) == Some(host.as_str())
                        && command
                            .rsplit_once(" --host ")
                            .is_some_and(|(prefix, _)| prefix.ends_with(INTERACTION_FLAG))
                })
        })
    })
}

fn is_marked_command_object(value: &Value) -> bool {
    value
        .as_object()
        .and_then(|map| map.get("command"))
        .is_some_and(command_is_marked)
}

fn is_empty_hook_group(value: &Value) -> bool {
    value
        .as_object()
        .and_then(|map| map.get("hooks"))
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty)
}

fn hook_command(shim_command: &str, host: HostId, interactive: bool) -> String {
    let flag = if interactive { INTERACTION_FLAG } else { "" };
    format!(
        "{}{flag} --host {} --{}",
        shim_command.trim(),
        host.as_str(),
        ISLET_MARKER
    )
}

fn common_hook_group(command: &str) -> Value {
    let mut command_object = Map::new();
    command_object.insert("type".to_string(), Value::String("command".to_string()));
    command_object.insert("command".to_string(), Value::String(command.to_string()));

    let mut group = Map::new();
    group.insert(
        "hooks".to_string(),
        Value::Array(vec![Value::Object(command_object)]),
    );
    Value::Object(group)
}

fn antigravity_document(command: &str) -> Value {
    let direct = || {
        let mut hook = Map::new();
        hook.insert("type".to_string(), Value::String("command".to_string()));
        hook.insert("command".to_string(), Value::String(command.to_string()));
        Value::Object(hook)
    };

    let mut post_tool = Map::new();
    post_tool.insert("matcher".to_string(), Value::String("*".to_string()));
    post_tool.insert("hooks".to_string(), Value::Array(vec![direct()]));

    let mut document = Map::new();
    document.insert(
        EVENT_SESSION_START.to_string(),
        Value::Array(vec![direct()]),
    );
    document.insert(
        EVENT_POST_TOOL_USE.to_string(),
        Value::Array(vec![Value::Object(post_tool)]),
    );
    document.insert(
        EVENT_POST_INVOCATION.to_string(),
        Value::Array(vec![direct()]),
    );
    document.insert(EVENT_STOP.to_string(), Value::Array(vec![direct()]));
    Value::Object(document)
}

fn antigravity_group(command: &str, interactive: Option<&str>) -> Value {
    let mut group = antigravity_document(command);
    if let Some(interactive) = interactive {
        group[EVENT_PRE_TOOL_USE] = serde_json::json!([{"matcher":".*", "hooks":[{
            "type":"command", "command":interactive, "timeout":65
        }]}]);
    }
    group
}

fn is_owned_antigravity_group(value: &Value) -> bool {
    value[EVENT_SESSION_START][0]["command"]
        .as_str()
        .is_some_and(|command| {
            marked_host(command) == Some(HostId::Antigravity.as_str())
                && (*value == antigravity_document(command)
                    || command.rsplit_once(" --host ").is_some_and(|(shim, _)| {
                        *value
                            == antigravity_group(
                                command,
                                Some(&hook_command(shim, HostId::Antigravity, true)),
                            )
                    }))
        })
}

fn merge_common_config(
    document: &mut Value,
    spec: &HostSpec,
    enabled: bool,
    command: &str,
    interactive_command: Option<&str>,
) -> Result<(), HostError> {
    let root = document
        .as_object_mut()
        .ok_or_else(|| HostError::InvalidConfig {
            path: PathBuf::new(),
            message: "根节点必须是 JSON 对象".to_string(),
        })?;

    if enabled {
        let hooks_value = root
            .entry("hooks".to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        let hooks = hooks_value
            .as_object_mut()
            .ok_or_else(|| HostError::InvalidConfig {
                path: PathBuf::new(),
                message: "hooks 必须是 JSON 对象".to_string(),
            })?;

        for event in spec.events {
            if let Some(existing) = hooks.get(*event) {
                if !existing.is_array() {
                    return Err(HostError::InvalidConfig {
                        path: PathBuf::new(),
                        message: format!("hooks.{event} 必须是数组"),
                    });
                }
            }
        }

        // Preserve positions: some hosts index trust by group and handler number.
        let positions: Vec<_> = spec
            .events
            .iter()
            .map(|event| {
                hooks
                    .get(*event)?
                    .as_array()?
                    .iter()
                    .position(contains_marked_command)
            })
            .collect();
        prune_hook_map(hooks);
        for (event, position) in spec.events.iter().zip(positions) {
            let items = hooks
                .entry((*event).to_string())
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
                .expect("event value was validated as an array");
            let interactive_event = interactive_events(spec.id).contains(event);
            let group = if let Some(command) = interactive_command.filter(|_| interactive_event) {
                let mut group = common_hook_group(command);
                group["hooks"][0]["timeout"] = Value::from(if spec.id == HostId::Gemini {
                    65_000
                } else {
                    65
                });
                group
            } else {
                common_hook_group(command)
            };
            items.insert(position.unwrap_or(items.len()).min(items.len()), group);
        }
    } else if let Some(hooks_value) = root.get_mut("hooks") {
        let hooks = hooks_value
            .as_object_mut()
            .ok_or_else(|| HostError::InvalidConfig {
                path: PathBuf::new(),
                message: "hooks 必须是 JSON 对象".to_string(),
            })?;
        prune_hook_map(hooks);
    }

    Ok(())
}

fn merge_antigravity_config(
    document: &mut Value,
    enabled: bool,
    command: &str,
    interactive_command: Option<&str>,
) -> Result<(), HostError> {
    let root = document
        .as_object_mut()
        .ok_or_else(|| HostError::InvalidConfig {
            path: PathBuf::new(),
            message: "根节点必须是 JSON 对象".to_string(),
        })?;

    if root
        .get(ISLET_MARKER)
        .is_some_and(|group| !is_owned_antigravity_group(group))
    {
        return Err(HostError::Unsupported {
            host: HostId::Antigravity.as_str().to_string(),
            message: "已有同名的 islet-pet hook 组，或该组已被手动修改；未改写配置。".to_string(),
        });
    }
    if enabled {
        root.insert(
            ISLET_MARKER.to_string(),
            antigravity_group(command, interactive_command),
        );
    } else {
        root.remove(ISLET_MARKER);
    }
    Ok(())
}

fn prune_hook_map(hooks: &mut Map<String, Value>) -> bool {
    let keys: Vec<String> = hooks.keys().cloned().collect();
    let mut changed = false;
    let mut remove_keys = Vec::new();

    for key in keys {
        let Some(value) = hooks.get_mut(&key) else {
            continue;
        };
        let was_nonempty_array = value.as_array().is_some_and(|items| !items.is_empty());
        let removed = prune_marked_value(value);
        if removed {
            changed = true;
            if was_nonempty_array && value.as_array().is_some_and(Vec::is_empty) {
                remove_keys.push(key);
            }
        }
    }

    for key in remove_keys {
        hooks.remove(&key);
    }
    changed
}

fn prune_marked_value(value: &mut Value) -> bool {
    match value {
        Value::Array(items) => {
            let old_items = std::mem::take(items);
            let mut kept = Vec::with_capacity(old_items.len());
            let mut changed = false;

            for mut item in old_items {
                if is_marked_command_object(&item) {
                    changed = true;
                    continue;
                }

                let child_changed = prune_marked_value(&mut item);
                if child_changed {
                    changed = true;
                    if is_empty_hook_group(&item) {
                        continue;
                    }
                }
                kept.push(item);
            }

            *items = kept;
            changed
        }
        Value::Object(map) => {
            let mut changed = false;
            for child in map.values_mut() {
                changed |= prune_marked_value(child);
            }
            changed
        }
        _ => false,
    }
}

fn backup_config(
    backup_root: &Path,
    host_id: &str,
    config_path: &Path,
    original_bytes: &[u8],
    permissions: Option<&fs::Permissions>,
) -> Result<PathBuf, HostError> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let host_root = backup_root.join(host_id);

    let mut backup_dir = host_root.join(stamp.to_string());
    let mut suffix = 1u64;
    while backup_dir.exists() {
        backup_dir = host_root.join(format!("{stamp}-{suffix}"));
        suffix += 1;
    }

    fs::create_dir_all(&backup_dir).map_err(|error| HostError::io(&backup_dir, error))?;
    let file_name = config_path
        .file_name()
        .ok_or_else(|| HostError::InvalidArgument("config path has no file name".to_string()))?;
    let backup_path = backup_dir.join(file_name);

    fs::write(&backup_path, original_bytes).map_err(|error| HostError::io(&backup_path, error))?;
    if let Some(permissions) = permissions {
        fs::set_permissions(&backup_path, permissions.clone())
            .map_err(|error| HostError::io(&backup_path, error))?;
    }
    Ok(backup_path)
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn atomic_write(
    path: &Path,
    bytes: &[u8],
    permissions: Option<&fs::Permissions>,
) -> Result<(), HostError> {
    let parent = path.parent().ok_or_else(|| {
        HostError::InvalidArgument(format!("path {} has no parent", path.display()))
    })?;
    fs::create_dir_all(parent).map_err(|error| HostError::io(parent, error))?;

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| HostError::InvalidArgument("invalid config file name".to_string()))?;
    let pid = std::process::id();

    let mut last_error = None;
    for _ in 0..100 {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent.join(format!(".{file_name}.islet-pet.{pid}.{counter}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(mut file) => {
                let result = (|| -> Result<(), HostError> {
                    file.write_all(bytes)
                        .map_err(|error| HostError::io(&temp_path, error))?;
                    file.sync_all()
                        .map_err(|error| HostError::io(&temp_path, error))?;
                    drop(file);

                    if let Some(permissions) = permissions {
                        fs::set_permissions(&temp_path, permissions.clone())
                            .map_err(|error| HostError::io(&temp_path, error))?;
                    }
                    fs::rename(&temp_path, path).map_err(|error| HostError::io(path, error))?;
                    Ok(())
                })();

                if result.is_err() {
                    let _ = fs::remove_file(&temp_path);
                }
                return result;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                last_error = Some(error);
            }
            Err(error) => return Err(HostError::io(&temp_path, error)),
        }
    }

    Err(HostError::io(
        path,
        last_error
            .unwrap_or_else(|| io::Error::new(io::ErrorKind::AlreadyExists, "temp collision")),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn write_json(path: &Path, value: &Value) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, serde_json::to_vec_pretty(value).unwrap()).unwrap();
    }

    fn read_json(path: &Path) -> Value {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    fn find_backups(root: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        if !root.exists() {
            return found;
        }
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    found.push(path);
                }
            }
        }
        found.sort();
        found
    }

    #[test]
    fn empty_home_reports_all_hosts_absent_without_writing() {
        let temp = tempfile::tempdir().unwrap();
        let descriptors = detect_all(temp.path(), "/tmp/islet-hook");

        let ids: Vec<_> = descriptors.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "claude_code",
                "codex",
                "workbuddy",
                "workbuddy_cli",
                "antigravity",
                "gemini",
                "dsh"
            ]
        );
        assert!(descriptors
            .iter()
            .all(|d| !d.detected && !d.installed && d.status == "not_installed"));
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }

    #[test]
    fn detects_all_supported_hosts_from_fake_home() {
        let temp = tempfile::tempdir().unwrap();
        for relative in [
            ".claude",
            ".codex",
            ".workbuddy",
            ".codebuddy",
            ".gemini/antigravity",
            ".dsh/profiles/desktop",
        ] {
            fs::create_dir_all(temp.path().join(relative)).unwrap();
        }

        write_json(
            &temp.path().join(".gemini/settings.json"),
            &serde_json::json!({}),
        );
        let descriptors = detect_all(temp.path(), "islet-hook");
        assert!(descriptors.iter().all(|d| d.detected));
        let antigravity = descriptors.iter().find(|d| d.id == "antigravity").unwrap();
        assert_eq!(antigravity.surfaces, vec!["cli", "desktop", "ide"]);
        let dsh = descriptors.iter().find(|d| d.id == "dsh").unwrap();
        assert!(dsh
            .config_path
            .as_deref()
            .unwrap()
            .ends_with("desktop/package.json"));
    }

    #[test]
    fn undetected_host_errors_and_creates_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let backup_root = temp.path().join("backups");

        let error =
            set_enabled(temp.path(), "codex", true, "/opt/islet-hook", &backup_root).unwrap_err();
        assert!(matches!(error, HostError::NotDetected { .. }));
        assert!(!temp.path().join(".codex").exists());
        assert!(!backup_root.exists());
    }

    #[test]
    fn merges_codex_hooks_backs_up_and_is_idempotent() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".codex")).unwrap();
        let config = temp.path().join(".codex/hooks.json");
        write_json(
            &config,
            &serde_json::json!({
                "theme": "dark",
                "hooks": {
                    "Stop": [{
                        "hooks": [{
                            "type": "command",
                            "command": "/usr/local/bin/other-hook"
                        }]
                    }]
                }
            }),
        );
        let original_bytes = fs::read(&config).unwrap();
        let backup_root = temp.path().join("backups");

        let descriptor =
            set_enabled(temp.path(), "codex", true, "/opt/islet-hook", &backup_root).unwrap();
        assert!(descriptor.detected);
        assert!(descriptor.installed);
        assert_eq!(descriptor.status, "connected");

        let value = read_json(&config);
        assert_eq!(value["theme"], "dark");
        assert_eq!(
            value["hooks"]["Stop"][0]["hooks"][0]["command"],
            "/usr/local/bin/other-hook"
        );
        for event in CODEX_EVENTS {
            let items = value["hooks"][*event].as_array().unwrap();
            assert!(items.iter().any(|item| {
                item.to_string()
                    .contains("/opt/islet-hook --host codex --islet-pet")
            }));
        }

        let backups = find_backups(&backup_root.join("codex"));
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(&backups[0]).unwrap(), original_bytes);

        // A second enable is a no-op and must not create another backup.
        set_enabled(
            temp.path(),
            HostId::Codex,
            true,
            "/opt/islet-hook",
            &backup_root,
        )
        .unwrap();
        assert_eq!(find_backups(&backup_root.join("codex")).len(), 1);
    }

    #[test]
    fn disabling_removes_only_marked_entries_and_keeps_other_hooks() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".claude")).unwrap();
        let config = temp.path().join(".claude/settings.json");
        write_json(
            &config,
            &serde_json::json!({
                "env": {"KEEP": "1"},
                "hooks": {
                    "Stop": [
                        {
                            "hooks": [
                                {"type": "command", "command": "other-hook"},
                                {"type": "command", "command": "/x/islet-hook --host claude_code --islet-pet"}
                            ]
                        },
                        {
                            "hooks": [
                                {"type": "command", "command": "/x/islet-hook --host claude_code --islet-pet"}
                            ]
                        }
                    ],
                    "Notification": [
                        {"hooks": [{"type": "command", "command": "keep-me"}]}
                    ]
                }
            }),
        );

        let backup_root = temp.path().join("backups");
        let descriptor = set_enabled(
            temp.path(),
            "claude_code",
            false,
            "/opt/islet-hook",
            &backup_root,
        )
        .unwrap();
        assert!(!descriptor.installed);

        let value = read_json(&config);
        assert_eq!(value["env"]["KEEP"], "1");
        let stop = value["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 1);
        assert_eq!(stop[0]["hooks"].as_array().unwrap().len(), 1);
        assert_eq!(stop[0]["hooks"][0]["command"], "other-hook");
        assert_eq!(
            value["hooks"]["Notification"][0]["hooks"][0]["command"],
            "keep-me"
        );
        assert_eq!(find_backups(&backup_root.join("claude_code")).len(), 1);
    }

    #[test]
    fn enables_missing_config_for_detected_workbuddy_cli() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".codebuddy")).unwrap();
        let backup_root = temp.path().join("backups");

        let descriptor = set_enabled(
            temp.path(),
            "workbuddy_cli",
            true,
            "islet-hook",
            &backup_root,
        )
        .unwrap();
        assert!(descriptor.installed);
        assert_eq!(descriptor.status, "connected");
        assert!(descriptor.note.as_deref().unwrap().contains("确认"));
        let config = temp.path().join(".codebuddy/settings.json");
        let value = read_json(&config);
        for event in CODEBUDDY_EVENTS {
            assert!(value["hooks"][*event].is_array());
        }
        // There was no original file to back up.
        assert!(!backup_root.exists());

        set_enabled(
            temp.path(),
            "workbuddy_cli",
            false,
            "islet-hook",
            &backup_root,
        )
        .unwrap();
        let value = read_json(&config);
        assert_eq!(value["hooks"], serde_json::json!({}));
    }

    #[test]
    fn antigravity_uses_its_own_top_level_schema_and_is_reversible() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join(".gemini/config/hooks.json");
        write_json(
            &config,
            &serde_json::json!({
                "my-hooks": {
                    "SessionStart": [
                        {"type": "command", "command": "keep-me"}
                    ]
                }
            }),
        );
        let backup_root = temp.path().join("backups");

        let descriptor = set_enabled(
            temp.path(),
            "antigravity",
            true,
            "/opt/islet-hook",
            &backup_root,
        )
        .unwrap();
        assert!(descriptor.installed);

        let value = read_json(&config);
        assert_eq!(value["my-hooks"]["SessionStart"][0]["command"], "keep-me");
        assert_eq!(
            value["islet-pet"]["SessionStart"][0]["command"],
            "/opt/islet-hook --host antigravity --islet-pet"
        );
        assert_eq!(
            value["islet-pet"]["PostToolUse"][0]["hooks"][0]["command"],
            "/opt/islet-hook --host antigravity --islet-pet"
        );
        assert!(value["islet-pet"].get("PreToolUse").is_none());

        set_enabled(
            temp.path(),
            "antigravity",
            false,
            "/opt/islet-hook",
            &backup_root,
        )
        .unwrap();
        let value = read_json(&config);
        assert!(value.get("islet-pet").is_none());
        assert!(value.get("my-hooks").is_some());
    }

    #[test]
    fn antigravity_does_not_touch_existing_group_it_does_not_own() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join(".gemini/config/hooks.json");
        let backup_root = temp.path().join("backups");
        let mut edited = antigravity_document("/opt/islet-hook --host antigravity --islet-pet");
        edited["SessionStart"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "type": "command", "command": "/opt/another-hook"
            }));
        for group in [serde_json::json!({"SessionStart": []}), edited] {
            write_json(&config, &serde_json::json!({"islet-pet": group}));
            let original = fs::read(&config).unwrap();
            for enabled in [true, false] {
                let result = set_enabled(
                    temp.path(),
                    "antigravity",
                    enabled,
                    "/opt/islet-hook",
                    &backup_root,
                );
                assert!(matches!(result, Err(HostError::Unsupported { .. })));
                assert_eq!(fs::read(&config).unwrap(), original);
                assert!(!backup_root.exists());
            }
        }
    }

    #[test]
    fn invalid_json_errors_without_touching_file_or_creating_backup() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join(".workbuddy/settings.json");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        let broken = b"{ not valid json\n";
        fs::write(&config, broken).unwrap();
        let backup_root = temp.path().join("backups");

        let error =
            set_enabled(temp.path(), "workbuddy", true, "islet-hook", &backup_root).unwrap_err();
        assert!(matches!(error, HostError::InvalidJson { .. }));
        assert_eq!(fs::read(&config).unwrap(), broken);
        assert!(!backup_root.exists());

        let descriptors = detect_all(temp.path(), "islet-hook");
        let workbuddy = descriptors
            .iter()
            .find(|descriptor| descriptor.id == "workbuddy")
            .unwrap();
        assert!(workbuddy.detected);
        assert!(!workbuddy.installed);
        assert_eq!(workbuddy.status, "error");
        assert_eq!(fs::read(&config).unwrap(), broken);
    }

    #[test]
    fn invalid_hooks_shape_errors_without_mutation() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join(".codex/hooks.json");
        let original = serde_json::json!({"hooks": []});
        write_json(&config, &original);
        let before = fs::read(&config).unwrap();

        let error = set_enabled(
            temp.path(),
            "codex",
            true,
            "islet-hook",
            &temp.path().join("backups"),
        )
        .unwrap_err();
        assert!(matches!(error, HostError::InvalidConfig { .. }));
        assert_eq!(fs::read(&config).unwrap(), before);
    }

    #[test]
    fn dsh_is_detected_but_never_written() {
        let temp = tempfile::tempdir().unwrap();
        let manifest = temp.path().join(".dsh/profiles/desktop/package.json");
        let original = serde_json::json!({
            "name": "profile",
            "dsh": {"profile": {"bundles": ["some-plugin"]}}
        });
        write_json(&manifest, &original);
        let before = fs::read(&manifest).unwrap();

        let descriptors = detect_all(temp.path(), "islet-hook");
        let dsh = descriptors.iter().find(|d| d.id == "dsh").unwrap();
        assert!(dsh.detected);
        assert!(!dsh.installed);
        assert_eq!(dsh.status, "not_connected");
        assert!(dsh.note.as_deref().unwrap().contains("不写入配置"));

        let backup_root = temp.path().join("backups");
        assert!(set_enabled(temp.path(), "dsh", true, "islet-hook", &backup_root).is_err());
        assert!(set_enabled(temp.path(), "dsh", false, "islet-hook", &backup_root).is_err());
        assert_eq!(fs::read(&manifest).unwrap(), before);
        assert!(!backup_root.exists());
    }

    #[test]
    fn dsh_detects_existing_bridge_manifest_without_writing() {
        let temp = tempfile::tempdir().unwrap();
        let manifest = temp.path().join(".dsh/profiles/desktop/package.json");
        write_json(
            &manifest,
            &serde_json::json!({
                "dsh": {"profile": {"bundles": ["dsh-islet-pet-bridge"]}}
            }),
        );
        let descriptor = detect_all(temp.path(), "islet-hook")
            .into_iter()
            .find(|d| d.id == "dsh")
            .unwrap();
        assert!(descriptor.detected);
        assert!(descriptor.installed);
        assert_eq!(descriptor.status, "connected");
        assert!(descriptor.note.as_deref().unwrap().contains("重启"));
    }

    #[cfg(unix)]
    #[test]
    fn preserves_existing_file_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join(".claude/settings.json");
        write_json(&config, &serde_json::json!({"hooks": {}}));
        fs::set_permissions(&config, fs::Permissions::from_mode(0o640)).unwrap();

        let backup_root = temp.path().join("backups");
        set_enabled(temp.path(), "claude_code", true, "islet-hook", &backup_root).unwrap();

        let mode = fs::metadata(&config).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
        let backups = find_backups(&backup_root.join("claude_code"));
        let backup_mode = fs::metadata(&backups[0]).unwrap().permissions().mode() & 0o777;
        assert_eq!(backup_mode, 0o640);
    }

    #[test]
    fn atomic_write_leaves_no_temp_files() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join(".codex/hooks.json");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(&config, b"{\"hooks\":{}}").unwrap();
        set_enabled(
            temp.path(),
            "codex",
            true,
            "islet-hook",
            &temp.path().join("backups"),
        )
        .unwrap();

        let names: Vec<_> = fs::read_dir(config.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["hooks.json"]);

        // Keep this test independent of filesystem timestamp resolution.
        std::thread::sleep(Duration::from_millis(1));
    }

    #[test]
    fn unknown_host_is_an_error() {
        let temp = tempfile::tempdir().unwrap();
        let error = set_enabled(
            temp.path(),
            "not-a-host",
            true,
            "islet-hook",
            &temp.path().join("backups"),
        )
        .unwrap_err();
        assert!(matches!(error, HostError::UnknownHost(_)));
    }
}
