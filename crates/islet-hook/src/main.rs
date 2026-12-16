//! Hook shim invoked by host tools. It must never block or break the host:
//! every failure is logged and exits with status 0.

use islet_core::{EventKind, HostId, NormalizedEvent, Surface, PROTOCOL_VERSION};
use serde_json::{json, Map, Value};
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let host = arg_value(&args, "--host").unwrap_or_else(|| "generic".to_string());
    let host_id = parse_host(&host);
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let payload: Value = serde_json::from_str(input.trim()).unwrap_or(Value::Null);

    let Some(kind) = map_kind(&payload) else {
        return;
    };
    let event = build_event(host_id, kind, &payload);
    if let Err(error) = send(&event) {
        log_error(&format!("failed to send {host} event: {error}"));
    }
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|index| args.get(index + 1))
        .cloned()
}

fn parse_host(value: &str) -> HostId {
    match value {
        "claude_code" | "claude-code" | "claude" => HostId::ClaudeCode,
        "codex" => HostId::Codex,
        "workbuddy" | "workbuddy-desktop" => HostId::Workbuddy,
        "workbuddy_cli" | "workbuddy-cli" | "codebuddy" => HostId::WorkbuddyCli,
        "antigravity" => HostId::Antigravity,
        "dsh" => HostId::Dsh,
        _ => HostId::Generic,
    }
}

fn event_name(payload: &Value) -> Option<&str> {
    payload
        .get("hook_event_name")
        .or_else(|| payload.get("hookEventName"))
        .or_else(|| payload.get("event"))
        .and_then(Value::as_str)
}

fn map_kind(payload: &Value) -> Option<EventKind> {
    let name = event_name(payload)?;
    let kind = match name {
        "SessionStart" => EventKind::SessionStarted,
        "SessionEnd" => EventKind::SessionEnded,
        "UserPromptSubmit" => EventKind::PromptSubmitted,
        "PreToolUse" => {
            let tool = tool_name(payload).unwrap_or("工具");
            if matches!(tool, "AskUserQuestion" | "ask_user_question" | "question") {
                EventKind::QuestionRequested
            } else {
                EventKind::ActivityStarted
            }
        }
        "PermissionRequest" => EventKind::PermissionRequested,
        "PostToolUse" => EventKind::ActivityFinished,
        "PostInvocation" => {
            if payload.get("error").is_some_and(|value| !value.is_null()) {
                EventKind::TurnFailed
            } else {
                EventKind::ActivityFinished
            }
        }
        "Stop" => {
            if stop_failed(payload) {
                EventKind::TurnFailed
            } else {
                EventKind::TurnCompleted
            }
        }
        "PreCompact" => EventKind::Notice,
        "Notification" => EventKind::Notice,
        other if other.eq_ignore_ascii_case("heartbeat") => EventKind::Heartbeat,
        _ => return None,
    };
    Some(kind)
}

fn tool_name(payload: &Value) -> Option<&str> {
    payload
        .get("tool_name")
        .or_else(|| payload.get("toolName"))
        .or_else(|| payload.get("tool"))
        .and_then(Value::as_str)
}

fn stop_failed(payload: &Value) -> bool {
    if let Some(error) = payload.get("error") {
        if !error.is_null() && error.as_str().is_none_or(|text| !text.is_empty()) {
            return true;
        }
    }
    payload
        .get("terminationReason")
        .and_then(Value::as_str)
        .is_some_and(|reason| {
            !matches!(
                reason.to_ascii_lowercase().as_str(),
                "success" | "completed" | "stop" | "user_stop"
            )
        })
}

fn build_event(host: HostId, kind: EventKind, payload: &Value) -> NormalizedEvent {
    let session_id = payload
        .get("session_id")
        .or_else(|| payload.get("sessionId"))
        .or_else(|| payload.get("conversationId"))
        .or_else(|| payload.get("thread_id"))
        .and_then(Value::as_str)
        .unwrap_or("default")
        .to_string();
    let cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            payload
                .get("workspacePaths")
                .and_then(Value::as_array)
                .and_then(|paths| paths.first())
                .and_then(Value::as_str)
                .map(str::to_string)
        });
    let title = payload
        .get("session_title")
        .or_else(|| payload.get("title"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            cwd.as_deref()
                .and_then(|path| Path::new(path).file_name())
                .map(|name| name.to_string_lossy().into_owned())
        });

    let surface = match host {
        HostId::Workbuddy | HostId::Dsh => Surface::Desktop,
        _ => Surface::Cli,
    };
    let event_payload = payload_for(kind, payload);
    // Hooks are observe/notify only for now: never hold a host waiting for an
    // answer, and never claim a permission decision on the user's behalf.
    let reply = None;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    NormalizedEvent {
        v: PROTOCOL_VERSION,
        id: format!("{}-{}-{stamp}", host.as_str(), kind.as_str()),
        ts: now_ms(),
        host,
        surface,
        session_id,
        cwd,
        title,
        kind,
        payload: event_payload,
        reply,
    }
}

fn payload_for(kind: EventKind, payload: &Value) -> Value {
    match kind {
        EventKind::PromptSubmitted => {
            let message = payload
                .get("prompt")
                .or_else(|| payload.get("user_prompt"))
                .or_else(|| payload.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("收到新的提示");
            json!({ "message": truncate(message, 280) })
        }
        EventKind::QuestionRequested => question_payload(payload),
        EventKind::PermissionRequested => {
            let tool = tool_name(payload).unwrap_or("工具");
            json!({
                "tool": tool,
                "question": format!("允许 {tool} 继续执行吗？"),
                "options": [
                    {"label": "允许", "value": "allow"},
                    {"label": "拒绝", "value": "deny"}
                ]
            })
        }
        EventKind::ActivityStarted => {
            let tool = tool_name(payload);
            let label = tool
                .map(|tool| format!("正在使用 {tool}"))
                .unwrap_or_else(|| "正在处理".to_string());
            json!({ "label": label, "tool": tool })
        }
        EventKind::ActivityFinished => {
            let tool = tool_name(payload);
            let label = tool
                .map(|tool| format!("完成 {tool}"))
                .unwrap_or_else(|| "工具执行完成".to_string());
            json!({ "label": label, "tool": tool })
        }
        EventKind::TurnCompleted => {
            let message = payload
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("这一轮完成了");
            json!({ "message": truncate(message, 280) })
        }
        EventKind::TurnFailed => {
            let message = payload
                .get("error")
                .and_then(Value::as_str)
                .or_else(|| payload.get("message").and_then(Value::as_str))
                .unwrap_or("任务失败");
            json!({ "message": truncate(message, 280) })
        }
        EventKind::Notice => {
            let message = payload
                .get("message")
                .and_then(Value::as_str)
                .or_else(|| payload.get("notification").and_then(Value::as_str))
                .unwrap_or("收到宿主通知");
            json!({ "message": truncate(message, 280) })
        }
        EventKind::SessionStarted => json!({ "message": "会话已开始" }),
        EventKind::SessionEnded => json!({ "message": "会话已结束" }),
        EventKind::ProgressUpdated => {
            let mut object = Map::new();
            if let Some(progress) = payload.get("progress").and_then(Value::as_f64) {
                object.insert("progress".to_string(), json!(progress));
            }
            object.insert("message".to_string(), json!("正在推进"));
            Value::Object(object)
        }
        EventKind::Heartbeat => Value::Object(Map::new()),
    }
}

fn question_payload(payload: &Value) -> Value {
    let input = payload
        .get("tool_input")
        .or_else(|| payload.get("toolInput"));
    let question = input
        .and_then(|value| value.get("questions"))
        .and_then(Value::as_array)
        .and_then(|questions| questions.first())
        .cloned();
    let (text, options, multi_select) = if let Some(question) = question {
        let text = question
            .get("question")
            .and_then(Value::as_str)
            .unwrap_or("需要你的回答")
            .to_string();
        let options = question
            .get("options")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let label = item.get("label").and_then(Value::as_str)?;
                        Some(json!({
                            "label": label,
                            "description": item.get("description").and_then(Value::as_str)
                        }))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let multi = question
            .get("multiSelect")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        (text, options, multi)
    } else {
        (
            input
                .and_then(|value| value.get("question"))
                .and_then(Value::as_str)
                .unwrap_or("需要你的回答")
                .to_string(),
            Vec::new(),
            false,
        )
    };
    json!({
        "question": truncate(&text, 400),
        "options": options,
        "multiSelect": multi_select,
        "allowOther": true
    })
}

fn truncate(text: &str, max: usize) -> String {
    let mut chars = text.chars();
    let shortened: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{shortened}…")
    } else {
        shortened
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn data_dir() -> PathBuf {
    if let Ok(value) = std::env::var("ISLET_PET_HOME") {
        if !value.trim().is_empty() {
            return PathBuf::from(value);
        }
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".islet-pet")
}

fn send(event: &NormalizedEvent) -> Result<(), String> {
    let runtime_path = data_dir().join("runtime").join("ingress.json");
    let bytes = std::fs::read(&runtime_path)
        .map_err(|error| format!("runtime file {}: {error}", runtime_path.display()))?;
    let runtime: Value =
        serde_json::from_slice(&bytes).map_err(|error| format!("runtime json: {error}"))?;
    let port = runtime
        .get("port")
        .and_then(Value::as_u64)
        .ok_or_else(|| "runtime file has no port".to_string())? as u16;
    let token = runtime
        .get("token")
        .and_then(Value::as_str)
        .ok_or_else(|| "runtime file has no token".to_string())?;
    let body = serde_json::to_vec(event).map_err(|error| error.to_string())?;
    let address: SocketAddr = format!("127.0.0.1:{port}")
        .parse()
        .map_err(|error| format!("bad address: {error}"))?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(800))
        .map_err(|error| error.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_millis(1500)))
        .ok();
    stream
        .set_write_timeout(Some(Duration::from_millis(1500)))
        .ok();
    let request = format!(
        "POST /v1/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .map_err(|error| error.to_string())?;
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);
    Ok(())
}

fn log_error(message: &str) {
    let dir = data_dir().join("logs");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("hook.log"))
    {
        let _ = writeln!(file, "[{}] {message}", now_ms());
    }
}
