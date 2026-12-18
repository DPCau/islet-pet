//! Explicit, isolated capability check. No user config, credentials or model turn.
use super::*;
use serde_json::json;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{ChildStdin, ChildStdout};

fn exchange(mut input: ChildStdin, output: ChildStdout) -> io::Result<String> {
    let init = json!({"id":1,"method":"initialize","params":{
        "clientInfo":{"name":"islet_pet_probe","version":crate::settings::APP_VERSION},
        "capabilities":{"experimentalApi":true}
    }});
    writeln!(input, "{init}")?;
    let mut version = None;
    for line in BufReader::new(output.take(1024 * 1024)).lines() {
        let message: Value = serde_json::from_str(&line?).map_err(io::Error::other)?;
        if message["id"] == 1 && version.is_none() {
            let agent = message["result"]["userAgent"]
                .as_str()
                .ok_or(io::ErrorKind::InvalidData)?;
            version = Some(
                agent
                    .split_whitespace()
                    .next()
                    .and_then(|a| a.split_once('/'))
                    .map(|(_, v)| v)
                    .filter(|v| {
                        v.len() <= 48
                            && v.bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
                    })
                    .unwrap_or("版本未知")
                    .to_owned(),
            );
            writeln!(input, "{}", json!({"method":"initialized"}))?;
            writeln!(
                input,
                "{}",
                json!({"id":2,"method":"hooks/list","params":{"cwds":[]}})
            )?;
        } else if message["id"] == 2 {
            let version = version.ok_or(io::ErrorKind::InvalidData)?;
            let entry = &message["result"]["data"][0];
            let hooks = entry["hooks"]
                .as_array()
                .ok_or(io::ErrorKind::InvalidData)?;
            let events = [
                "sessionStart",
                "userPromptSubmit",
                "preToolUse",
                "postToolUse",
                "permissionRequest",
                "stop",
                "sessionEnd",
            ];
            let loaded = events.iter().all(|event| {
                hooks.iter().any(|h| {
                    h["eventName"] == *event
                        && h["enabled"] == true
                        && h["source"] == "user"
                        && h["command"]
                            .as_str()
                            .is_some_and(|cmd| cmd.ends_with(" --host codex --islet-pet"))
                        && (*event != "permissionRequest"
                            || (h["timeoutSec"] == 65 && h["async"] != true))
                })
            });
            if loaded && entry["errors"].as_array().is_none_or(Vec::is_empty) {
                return Ok(format!(
                    "Codex CLI {version} 已识别全部 {} 个测试条目。实际授权请在 /hooks 确认。",
                    events.len()
                ));
            }
            return Ok(format!(
                "Codex CLI {version} 未完整加载测试条目，请检查版本及 Hook 策略。"
            ));
        }
    }
    Err(io::ErrorKind::UnexpectedEof.into())
}

fn isolated(shim: &str) -> Result<String, String> {
    let temp = tempfile::tempdir().map_err(|_| "无法创建临时检测目录")?;
    let home = temp.path();
    let codex = home.join(".codex");
    std::fs::create_dir(&codex).map_err(|_| "无法创建临时 Codex 配置")?;
    islet_hosts::set_mode(home, HostId::Codex, true, true, shim, &home.join("backups"))
        .map_err(|_| "无法生成临时 Hook 配置")?;
    let mut paths: Vec<_> = std::env::var_os("PATH")
        .map(|v| {
            std::env::split_paths(&v)
                .filter(|p| p.is_absolute())
                .collect()
        })
        .unwrap_or_default();
    #[cfg(target_os = "macos")]
    paths.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    let path = std::env::join_paths(paths).map_err(|_| "请检查 PATH 配置")?;
    let mut cmd = Command::new("codex");
    cmd.arg("app-server")
        .current_dir(home)
        .env_clear()
        .env("PATH", path)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CODEX_HOME", &codex)
        .env("ISLET_PET_HOME", home)
        .env("ISLET_PET_HOSTS_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        cmd.env("SystemRoot", root);
    }
    let mut child = cmd
        .spawn()
        .map_err(|_| "无法启动 Codex CLI，请确认已安装且能在 PATH 中找到 codex")?;
    let input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _ = tx.send(exchange(input, output));
    });
    let result = rx.recv_timeout(Duration::from_secs(6));
    let _ = child.kill();
    let _ = child.wait();
    if worker.is_finished() {
        let _ = worker.join();
    }
    result
        .map_err(|_| "Codex CLI 检测超时，请检查本地安装")?
        .map_err(|_| "无法读取 hooks/list，请检查 Codex CLI 版本和 app-server 支持".into())
}

#[tauri::command]
pub async fn check_codex_cli() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| isolated(&shim_command()?))
        .await
        .map_err(|_| "Codex 检测失败".to_string())?
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires an installed Codex CLI, runs with a temporary home"]
    fn installed_cli_loads_managed_hooks_in_isolation() {
        let result = super::isolated("islet-hook").unwrap();
        assert!(result.contains("已识别全部 7 个"), "{result}");
    }
}
