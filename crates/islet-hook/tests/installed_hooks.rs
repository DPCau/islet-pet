//! Exercise the actual command written by each installer, without launching a host.
#![cfg(unix)]

use islet_core::{EventKind, HostId, NormalizedEvent};
use islet_hosts::{detect_all, set_enabled};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn receive(listener: &TcpListener) -> (NormalizedEvent, TcpStream) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(err) if err.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(err) => panic!("shim did not connect to loopback fixture: {err}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert_eq!(line.trim_end(), "POST /v1/events HTTP/1.1");
    let mut length = None;
    let mut authorized = false;
    loop {
        line.clear();
        assert_ne!(
            reader.read_line(&mut line).unwrap(),
            0,
            "incomplete headers"
        );
        if line == "\r\n" {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length: ") {
            length = Some(value.trim().parse::<usize>().unwrap());
        }
        authorized |= line == "Authorization: Bearer fixture-token\r\n";
    }
    assert!(authorized);
    let length = length.unwrap();
    assert!(length < 4096);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    (serde_json::from_slice(&body).unwrap(), reader.into_inner())
}

fn fixture_ingress(data: &std::path::Path) -> TcpListener {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    fs::create_dir_all(data.join("runtime")).unwrap();
    fs::write(
        data.join("runtime/ingress.json"),
        json!({
            "port": listener.local_addr().unwrap().port(), "token": "fixture-token"
        })
        .to_string(),
    )
    .unwrap();
    listener
}

fn exercise(host: HostId, config: &str) {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("hosts");
    let data = temp.path().join("data");
    let config = home.join(config);
    let backups = data.join("backups");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    // This hook belongs to someone else even though its path contains the brand.
    let original = if host == HostId::Antigravity {
        json!({"custom": {"SessionStart": [{"type": "command", "command": "/tmp/islet-pet-tools/keep"}]}})
    } else {
        json!({"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "/tmp/islet-pet-tools/keep"}]}]}})
    };
    fs::write(&config, serde_json::to_vec(&original).unwrap()).unwrap();
    let before = detect_all(&home, "")
        .into_iter()
        .find(|entry| entry.id == host.as_str())
        .unwrap();
    assert!(before.detected);
    assert!(!before.installed);
    let shim = temp.path().join("a 'quoted $path");
    fs::copy(env!("CARGO_BIN_EXE_islet-hook"), &shim).unwrap();
    let command = format!("'{}'", shim.to_str().unwrap().replace('\'', "'\\''"));

    let status = set_enabled(&home, host, true, &command, &backups).unwrap();
    assert!(status.installed);
    let installed: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    let command = if host == HostId::Antigravity {
        &installed["islet-pet"]["SessionStart"][0]["command"]
    } else {
        &installed["hooks"]["SessionStart"][1]["hooks"][0]["command"]
    };

    let listener = fixture_ingress(&data);
    let mut proc = Command::new("/bin/sh")
        .args(["-c", command.as_str().unwrap()])
        .env("ISLET_PET_HOME", &data)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    proc.stdin
        .take()
        .unwrap()
        .write_all(br#"{"hook_event_name":"SessionStart","session_id":"synthetic"}"#)
        .unwrap();
    let (event, mut stream) = receive(&listener);
    stream
        .write_all(b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n")
        .unwrap();
    drop(stream);
    assert!(proc.wait().unwrap().success());
    assert!(!data.join("logs/hook.log").exists());
    assert_eq!(event.host, host);
    assert_eq!(event.kind, EventKind::SessionStarted);
    assert_eq!(event.session_id, "synthetic");
    assert!(event.reply.is_none());

    let status = set_enabled(&home, host, false, "", &backups).unwrap();
    assert!(!status.installed);
    let restored: Value = serde_json::from_slice(&fs::read(config).unwrap()).unwrap();
    assert_eq!(restored, original);
}

#[test]
fn rejected_forwarding_is_logged_without_exposing_the_response_to_the_host() {
    let data = tempfile::tempdir().unwrap();
    let listener = fixture_ingress(data.path());
    let mut proc = Command::new(env!("CARGO_BIN_EXE_islet-hook"))
        .args(["--host", "codex"])
        .env("ISLET_PET_HOME", data.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    proc.stdin
        .take()
        .unwrap()
        .write_all(br#"{"hook_event_name":"SessionStart","session_id":"synthetic"}"#)
        .unwrap();
    let (_, mut stream) = receive(&listener);
    stream
        .write_all(b"HTTP/1.1 422 fixture-token\r\nContent-Length: 14\r\n\r\nprivate details")
        .unwrap();
    drop(stream);
    let output = proc.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
    let log =
        fs::read_to_string(data.path().join("logs/hook.log")).expect("shim must log HTTP 422");
    assert!(log.contains("HTTP 422"));
    assert!(!log.contains("fixture-token"));
    assert!(!log.contains("private details"));
}

#[test]
fn claude_code_install_forward_uninstall() {
    exercise(HostId::ClaudeCode, ".claude/settings.json");
}

#[test]
fn codex_install_forward_uninstall() {
    exercise(HostId::Codex, ".codex/hooks.json");
}

#[test]
fn workbuddy_install_forward_uninstall() {
    exercise(HostId::Workbuddy, ".workbuddy/settings.json");
}

#[test]
fn codebuddy_install_forward_uninstall() {
    exercise(HostId::WorkbuddyCli, ".codebuddy/settings.json");
}

#[test]
fn antigravity_install_forward_uninstall() {
    exercise(HostId::Antigravity, ".gemini/config/hooks.json");
}
