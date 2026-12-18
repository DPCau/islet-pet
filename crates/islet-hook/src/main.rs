//! Forward observations and explicitly enabled host interactions.

mod app_server;
mod interaction;
mod local;

use islet_core::{EventKind, HostId, NormalizedEvent, Surface, PROTOCOL_VERSION};
use serde_json::{json, Map, Value};
use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--codex-app-server") {
        if app_server::run(&args[1..]).is_err() {
            eprintln!("无法运行 Codex app-server，请检查 codex 路径及版本。");
            std::process::exit(1);
        }
        return;
    }
    if args.first().map(String::as_str) == Some("--probe") {
        if !local::probe() {
            std::process::exit(1);
        }
        println!("islet-hook-v1");
        return;
    }
    let host = arg_value(&args, "--host").unwrap_or_else(|| "generic".to_string());
    let host_id = parse_host(&host);
    let mut input = String::new();
    if std::io::stdin()
        .take(2 * 1024 * 1024 + 1)
        .read_to_string(&mut input)
        .is_err()
        || input.len() > 2 * 1024 * 1024
    {
        return;
    }
    let payload: Value = serde_json::from_str(input.trim()).unwrap_or(Value::Null);

    let Some(kind) = map_kind(&payload) else {
        return;
    };
    let event = build_event(host_id, kind, &payload);
    if args.iter().any(|arg| arg == "--interact") && session_id(&payload).is_some() {
        if let Some(hook) = interaction::HookInteraction::from_hook(host_id, &payload) {
            if let Some(request) = hook.request(&event) {
                match local::deliver(
                    &request,
                    "hook",
                    || true,
                    |answer| hook.reply(&request, answer),
                    print_reply,
                ) {
                    local::Delivery::Delivered => return,
                    local::Delivery::Failed => {
                        let _ = print_reply(&hook.reject());
                        return;
                    }
                    local::Delivery::Unavailable => {}
                }
            }
        }
    }
    if let Err(error) = send(&event) {
        log_error(&format!("failed to send {host} event: {error}"));
    }
}

fn print_reply(reply: &Value) -> std::io::Result<()> {
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "{reply}")?;
    stdout.flush()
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
        "gemini" => HostId::Gemini,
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
        "UserPromptSubmit" | "BeforeAgent" => EventKind::PromptSubmitted,
        "PreToolUse" | "BeforeTool" => {
            let tool = tool_name(payload).unwrap_or("工具");
            if matches!(tool, "AskUserQuestion" | "ask_user_question" | "question") {
                EventKind::QuestionRequested
            } else {
                EventKind::ActivityStarted
            }
        }
        "PermissionRequest" => EventKind::PermissionRequested,
        "PostToolUse" | "AfterTool" => EventKind::ActivityFinished,
        "PostInvocation" => {
            if payload.get("error").is_some_and(|value| !value.is_null()) {
                EventKind::TurnFailed
            } else {
                EventKind::ActivityFinished
            }
        }
        "Stop" | "AfterAgent" => {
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
        .or_else(|| payload.pointer("/toolCall/name"))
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

fn session_id(payload: &Value) -> Option<&str> {
    payload
        .get("session_id")
        .or_else(|| payload.get("sessionId"))
        .or_else(|| payload.get("conversationId"))
        .or_else(|| payload.get("thread_id"))
        .or_else(|| payload.get("threadId"))
        .and_then(Value::as_str)
        .filter(|id| !id.trim().is_empty())
}

fn build_event(host: HostId, kind: EventKind, payload: &Value) -> NormalizedEvent {
    let session_id = session_id(payload).unwrap_or("default").to_owned();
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
    let mut event_payload = payload_for(kind, payload);
    if matches!(
        kind,
        EventKind::QuestionRequested | EventKind::PermissionRequested
    ) {
        if let Some(app) = std::env::var("__CFBundleIdentifier")
            .ok()
            .filter(|app| app.len() <= 128)
        {
            if let Some(fields) = event_payload.as_object_mut() {
                fields.insert("sourceApp".into(), Value::String(app));
            }
        }
    }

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
        reply: None,
    }
}

fn payload_for(kind: EventKind, payload: &Value) -> Value {
    match kind {
        EventKind::PromptSubmitted => json!({"message":"收到新的提示"}),
        EventKind::QuestionRequested => json!({"question":"宿主有问题需要你回答"}),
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
        EventKind::TurnCompleted => json!({"message":"这一轮完成了"}),
        EventKind::TurnFailed => json!({"message":"任务失败"}),
        EventKind::TurnCancelled => json!({"message":"任务已中止"}),
        EventKind::Notice => json!({"message":"收到宿主通知"}),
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
    let (port, token) = runtime()?;
    let body = serde_json::to_vec(event).map_err(|error| error.to_string())?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(800))
        .map_err(|error| error.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_millis(1500)))
        .map_err(|error| format!("configure write timeout: {error}"))?;
    let request = format!(
        "POST /v1/events?source=hook HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .map_err(|error| error.to_string())?;
    let status = read_status(&mut stream)?;
    if !(200..300).contains(&status) {
        return Err(format!("local ingress returned HTTP {status}"));
    }
    Ok(())
}

fn runtime() -> Result<(u16, String), String> {
    let runtime_path = data_dir().join("runtime").join("ingress.json");
    let bytes = std::fs::read(&runtime_path)
        .map_err(|error| format!("runtime file {}: {error}", runtime_path.display()))?;
    let runtime: Value =
        serde_json::from_slice(&bytes).map_err(|error| format!("runtime json: {error}"))?;
    let port = runtime
        .get("port")
        .and_then(Value::as_u64)
        .and_then(|value| u16::try_from(value).ok())
        .filter(|port| *port != 0)
        .ok_or_else(|| "runtime file has an invalid port".to_string())?;
    let token = runtime
        .get("token")
        .and_then(Value::as_str)
        .ok_or_else(|| "runtime file has no token".to_string())?;
    if token.is_empty()
        || !token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    {
        return Err("runtime file has an invalid token".into());
    }
    Ok((port, token.to_owned()))
}

/// Observation only needs the response status line.
fn read_status(stream: &mut TcpStream) -> Result<u16, String> {
    let deadline = Instant::now() + Duration::from_millis(1500);
    let mut buf = [0; 512];
    let mut used = 0;
    while used < buf.len() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("local ingress response timed out".to_string());
        }
        stream
            .set_read_timeout(Some(remaining))
            .map_err(|error| format!("configure response timeout: {error}"))?;
        match stream.read(&mut buf[used..]) {
            Ok(0) => return Err("incomplete HTTP status line".to_string()),
            Ok(count) => used += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                return Err("local ingress response timed out".to_string());
            }
            Err(error) => return Err(format!("read local ingress status: {error}")),
        }
        if let Some(end) = buf[..used].windows(2).position(|bytes| bytes == b"\r\n") {
            return parse_status(&buf[..end]).ok_or_else(|| "invalid HTTP status line".to_string());
        }
    }
    Err("HTTP status line exceeds 512 bytes".to_string())
}

fn parse_status(line: &[u8]) -> Option<u16> {
    let code = line
        .strip_prefix(b"HTTP/1.1 ")
        .or_else(|| line.strip_prefix(b"HTTP/1.0 "))?;
    let digits = code.get(..3)?;
    if !digits.iter().all(u8::is_ascii_digit) || code.get(3).is_some_and(|b| *b != b' ') {
        return None;
    }
    let status = digits.iter().fold(0, |n, b| n * 10 + u16::from(b - b'0'));
    (100..600).contains(&status).then_some(status)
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

#[cfg(test)]
mod tests {
    use super::{parse_status, read_status};
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};

    fn response_socket() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        (client, server)
    }

    #[test]
    fn accepts_only_a_three_digit_http_status() {
        assert_eq!(parse_status(b"HTTP/1.1 202 Accepted"), Some(202));
        assert_eq!(parse_status(b"HTTP/1.0 401 Unauthorized"), Some(401));
        for line in [
            b"not HTTP".as_slice(),
            b"HTTP/1.1 20",
            b"HTTP/1.1 20X Invalid",
            b"HTTP/1.1 2020 Invalid",
            b"HTTP/1.1 600 Invalid",
        ] {
            assert_eq!(parse_status(line), None);
        }
    }

    #[test]
    fn returns_on_status_line_even_if_connection_stays_open() {
        let (mut client, mut server) = response_socket();
        server.write_all(b"HTTP/1.1 202 Accepted\r\n").unwrap();
        assert_eq!(read_status(&mut client).unwrap(), 202);
    }

    #[test]
    fn rejects_unterminated_and_oversized_status_lines() {
        let (mut client, mut server) = response_socket();
        server.write_all(b"HTTP/1.1 202 Accepted\r").unwrap();
        server.shutdown(std::net::Shutdown::Write).unwrap();
        assert_eq!(
            read_status(&mut client).unwrap_err(),
            "incomplete HTTP status line"
        );

        let (mut client, mut server) = response_socket();
        server.write_all(b"HTTP/1.1 202 ").unwrap();
        server.write_all(&[b'x'; 512]).unwrap();
        assert_eq!(
            read_status(&mut client).unwrap_err(),
            "HTTP status line exceeds 512 bytes"
        );
    }

    #[test]
    fn a_silent_listener_does_not_block_the_shim_indefinitely() {
        let (mut client, _server) = response_socket();
        assert_eq!(
            read_status(&mut client).unwrap_err(),
            "local ingress response timed out"
        );
    }
}
