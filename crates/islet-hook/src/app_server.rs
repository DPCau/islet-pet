//! Opt-in stdio transport for clients which start their own Codex app-server.
use crate::{interaction::question_answers, local};
use islet_core::{
    HostId, InteractionAnswer, InteractionDecision, InteractionKind, InteractionPermission,
    InteractionQuestion, InteractionRequest,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

const COMMAND: &str = "item/commandExecution/requestApproval";
const FILE: &str = "item/fileChange/requestApproval";
const QUESTION: &str = "item/tool/requestUserInput";

fn request(message: &Value, serial: u64) -> Option<InteractionRequest> {
    if !message["id"].is_string() && message["id"].as_i64().is_none() {
        return None;
    }
    let params = &message["params"];
    if params["itemId"].as_str()?.trim().is_empty() || params["turnId"].as_str()?.trim().is_empty()
    {
        return None;
    }
    let mut request = InteractionRequest {
        id: format!("rpc-{}-{}-{serial}", std::process::id(), crate::now_ms()),
        host: HostId::Codex,
        session_id: params["threadId"].as_str()?.into(),
        title: Some("Codex · app-server".into()),
        kind: InteractionKind::Permission,
        permission: None,
        questions: vec![],
        expires_in_ms: Some(300_000),
    };
    match message["method"].as_str()? {
        method @ (COMMAND | FILE) => {
            if !params["availableDecisions"].is_null() {
                let choices = params["availableDecisions"].as_array()?;
                if !choices.contains(&json!("accept")) || !choices.contains(&json!("decline")) {
                    return None;
                }
            }
            let name = if method == FILE {
                "修改文件"
            } else {
                match params.get("kind").map_or(Some("command"), Value::as_str)? {
                    "command" if !params["networkApprovalContext"].is_null() => "访问网络",
                    "command" => "执行命令",
                    "writeStdin" => "写入终端",
                    _ => return None,
                }
            };
            request.permission = Some(InteractionPermission {
                tool_name: name.into(),
                reason: Some("仅授权本次调用，请在 Codex 中核对操作内容。".into()),
            });
        }
        QUESTION => {
            request.kind = InteractionKind::Question;
            for item in params["questions"].as_array()? {
                if item.get("isSecret").is_some_and(|flag| flag != false) {
                    return None;
                }
                let options = match &item["options"] {
                    Value::Null => vec![],
                    options => serde_json::from_value(options.clone()).ok()?,
                };
                request.questions.push(InteractionQuestion {
                    id: item["id"].as_str()?.into(),
                    header: item["header"].as_str().map(String::from),
                    question: item["question"].as_str()?.into(),
                    detail: None,
                    multi_select: false,
                    allow_other: options.is_empty() || item["isOther"] == true,
                    options,
                });
            }
        }
        _ => return None,
    }
    request.normalized(String::new).ok()
}

fn response(id: &Value, request: &InteractionRequest, answer: &InteractionAnswer) -> Option<Value> {
    let result = match request.kind {
        InteractionKind::Permission if answer.answers.is_empty() => {
            let decision = match answer.decision? {
                InteractionDecision::AllowOnce => "accept",
                InteractionDecision::Reject => "decline",
            };
            json!({"decision":decision})
        }
        InteractionKind::Permission => return None,
        InteractionKind::Question => {
            let mut answers = question_answers(request, answer)?;
            for values in answers.values_mut() {
                *values = json!({"answers": values});
            }
            json!({"answers": answers})
        }
    };
    Some(json!({"id":id,"result":result}))
}

#[derive(Clone)]
struct Pending {
    id: String,
    thread: String,
    turn: Value,
}

type Requests = Arc<Mutex<HashMap<Value, Pending>>>;

fn cancel_matching(pending: &Requests, matches: impl Fn(&Value, &Pending) -> bool) {
    let cancelled: Vec<_> = pending
        .lock()
        .unwrap()
        .extract_if(|key, item| matches(key, item))
        .collect();
    for (_, item) in cancelled {
        thread::spawn(move || local::cancel(&item.id));
    }
}

fn relay(
    line: String,
    message: Value,
    request: InteractionRequest,
    pending: Requests,
    input: Arc<Mutex<Option<ChildStdin>>>,
) {
    let id = &message["id"];
    let write = |reply: &Value| {
        let mut active = pending.lock().unwrap();
        if !active.get(id).is_some_and(|item| item.id == request.id) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        active.remove(id);
        writeln!(
            input
                .lock()
                .unwrap()
                .as_mut()
                .ok_or(io::ErrorKind::BrokenPipe)?,
            "{reply}"
        )
    };
    let active = || {
        pending
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|item| item.id == request.id)
    };
    let result = local::deliver(
        &request,
        "codex-app-server",
        active,
        |answer| response(id, &request, answer),
        write,
    );
    match result {
        local::Delivery::Delivered => {}
        local::Delivery::Unavailable => {
            let mut active = pending.lock().unwrap();
            if active.get(id).is_some_and(|item| item.id == request.id) {
                active.remove(id);
                let _ = writeln!(io::stdout().lock(), "{line}");
            }
        }
        local::Delivery::Failed => {
            let cancelled = if request.kind == InteractionKind::Permission {
                json!({"id":id,"result":{"decision":"cancel"}})
            } else {
                json!({"id":id,"error":{"code":-32000,"message":"Islet Pet 提问已取消"}})
            };
            let _ = write(&cancelled);
        }
    }
}

pub fn run(args: &[String]) -> io::Result<()> {
    let mut child = Command::new("codex")
        .arg("app-server")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let input = Arc::new(Mutex::new(child.stdin.take()));
    let output = BufReader::new(child.stdout.take().unwrap());
    let pending = Requests::default();
    let client_input = Arc::clone(&input);
    let client_pending = Arc::clone(&pending);
    let child = Arc::new(Mutex::new(child));
    let process = child.clone();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            let mut stream = client_input.lock().unwrap();
            let Some(stdin) = stream.as_mut() else { break };
            if writeln!(stdin, "{line}").is_err() {
                break;
            }
        }
        client_input.lock().unwrap().take();
        cancel_matching(&client_pending, |_, _| true);
        // Allow a normal EOF shutdown before terminating our own child.
        for _ in 0..40 {
            if !matches!(process.lock().unwrap().try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = process.lock().unwrap().kill();
    });
    let mut workers = Vec::<thread::JoinHandle<()>>::new();
    let result = (|| -> io::Result<()> {
        for (index, line) in output.lines().enumerate() {
            let line = line?;
            if let Ok(message) = serde_json::from_str::<Value>(&line) {
                let params = &message["params"];
                match message["method"].as_str() {
                    Some("serverRequest/resolved") => cancel_matching(&pending, |id, item| {
                        params["requestId"] == *id && params["threadId"] == item.thread
                    }),
                    Some("turn/completed") => cancel_matching(&pending, |_, item| {
                        params["threadId"] == item.thread && params["turn"]["id"] == item.turn
                    }),
                    _ => {}
                }
                if let Some(request) = request(&message, index as u64) {
                    let mut active = pending.lock().unwrap();
                    if active.contains_key(&message["id"]) {
                        continue;
                    }
                    if active.len() < 32 {
                        active.insert(
                            message["id"].clone(),
                            Pending {
                                id: request.id.clone(),
                                thread: request.session_id.clone(),
                                turn: params["turnId"].clone(),
                            },
                        );
                        let requests = pending.clone();
                        let input = input.clone();
                        workers.retain(|worker| !worker.is_finished());
                        workers.push(thread::spawn(move || {
                            relay(line, message, request, requests, input)
                        }));
                        continue;
                    }
                }
            }
            writeln!(io::stdout().lock(), "{line}")?;
        }
        Ok(())
    })();
    cancel_matching(&pending, |_, _| true);
    input.lock().unwrap().take();
    if result.is_err() {
        let _ = child.lock().unwrap().kill();
    }
    for worker in workers {
        let _ = worker.join();
    }
    let status = loop {
        if let Some(status) = child.lock().unwrap().try_wait()? {
            break status;
        }
        thread::sleep(std::time::Duration::from_millis(30));
    };
    result?;
    if status.success() || status.code().is_none() {
        Ok(())
    } else {
        Err(io::Error::other("Codex app-server 已退出"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rpc(method: &str) -> Value {
        json!({"id":0,"method":method,"params":{"threadId":"a","turnId":"b","itemId":"c"}})
    }

    #[test]
    fn never_intercept_extended_or_unsupported_grants() {
        for name in ["item/permissions/requestApproval", "other"] {
            assert!(request(&rpc(name), 1).is_none());
        }
        let mut msg = rpc(COMMAND);
        for kind in [json!("humanCommand"), json!(false), json!("unknown")] {
            msg["params"]["kind"] = kind;
            assert!(request(&msg, 1).is_none());
        }
        msg["params"]["kind"] = json!("writeStdin");
        msg["params"]["availableDecisions"] = json!(["acceptForSession", "decline"]);
        assert!(request(&msg, 1).is_none());
        msg["params"]["availableDecisions"] = json!(["accept", "decline"]);
        let req = request(&msg, 1).unwrap();
        let reject = InteractionAnswer {
            decision: Some(InteractionDecision::Reject),
            ..Default::default()
        };
        assert_eq!(
            response(&msg["id"], &req, &reject),
            Some(json!({"id":0,"result":{"decision":"decline"}}))
        );
    }

    #[test]
    fn leave_secret_questions_in_codex_and_validate_original_ids() {
        let mut msg = rpc(QUESTION);
        msg["params"]["questions"] =
            json!([{"question":"test","id":"id1","options":[{"label":"yes"}],"isSecret":true}]);
        assert!(request(&msg, 1).is_none());
        msg["params"]["questions"][0]["isSecret"] = json!(false);
        let req = request(&msg, 1).unwrap();
        let invalid =
            serde_json::from_value(json!({"answers":[{"id":"id1","custom":"bad"}]})).unwrap();
        assert!(response(&msg["id"], &req, &invalid).is_none());
        let valid =
            serde_json::from_value(json!({"answers":[{"id":"id1","selected":["yes"]}]})).unwrap();
        assert_eq!(
            response(&msg["id"], &req, &valid).unwrap()["result"],
            json!({"answers":{"id1":{"answers":["yes"]}}})
        );
    }
}
