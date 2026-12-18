use crate::{event_name, tool_name, NormalizedEvent};
use islet_core::{
    HostId, InteractionAnswer, InteractionDecision, InteractionKind, InteractionOption,
    InteractionPermission, InteractionQuestion, InteractionRequest,
};
use serde_json::{json, Map, Value};

pub const WAIT_MS: u64 = 55_000;
const REJECTED: &str = "Islet Pet 未确认此请求。";

pub enum HookInteraction<'a> {
    Permission,
    ToolGate,
    Question(&'a Value),
}

impl<'a> HookInteraction<'a> {
    pub fn from_hook(host: HostId, input: &'a Value) -> Option<Self> {
        match (host, event_name(input)?, tool_name(input)?) {
            (
                HostId::ClaudeCode | HostId::Workbuddy | HostId::WorkbuddyCli,
                "PreToolUse",
                "AskUserQuestion",
            ) => Some(Self::Question(input.get("tool_input")?)),
            (
                _,
                _,
                "AskUserQuestion" | "ExitPlanMode" | "ask_user_question" | "question" | "ask_user",
            ) => None,
            (
                HostId::ClaudeCode | HostId::Codex | HostId::Workbuddy | HostId::WorkbuddyCli,
                "PermissionRequest",
                _,
            ) => Some(Self::Permission),
            (HostId::Gemini, "BeforeTool", _) | (HostId::Antigravity, "PreToolUse", _) => {
                Some(Self::ToolGate)
            }
            _ => None,
        }
    }

    pub fn request(&self, event: &NormalizedEvent) -> Option<InteractionRequest> {
        let mut request = InteractionRequest {
            id: format!("hook-{}-{}", std::process::id(), event.id),
            host: event.host,
            session_id: event.session_id.clone(),
            title: event.title.clone(),
            kind: InteractionKind::Permission,
            questions: Vec::new(),
            permission: None,
            expires_in_ms: Some(WAIT_MS),
        };
        match self {
            Self::Permission | Self::ToolGate => {
                request.permission = Some(InteractionPermission {
                    tool_name: event.payload["tool"].as_str()?.to_owned(),
                    reason: Some(
                        if matches!(self, Self::ToolGate) {
                            "允许本次调用进入宿主权限检查？"
                        } else {
                            "仅授权本次调用，请在宿主中核对操作内容。"
                        }
                        .into(),
                    ),
                });
            }
            Self::Question(input) => {
                request.kind = InteractionKind::Question;
                let mut questions = std::collections::HashSet::new();
                for (index, question) in input["questions"].as_array()?.iter().enumerate() {
                    if question.get("isSecret").is_some_and(|flag| flag != false) {
                        return None;
                    }
                    let text = question["question"].as_str()?;
                    if !questions.insert(text) {
                        return None;
                    }
                    let options = serde_json::from_value::<Vec<InteractionOption>>(
                        question["options"].clone(),
                    )
                    .ok()?;
                    request.questions.push(InteractionQuestion {
                        id: format!("q{index}"),
                        header: question["header"].as_str().map(str::to_owned),
                        question: text.to_owned(),
                        detail: None,
                        options,
                        multi_select: question
                            .get("multiSelect")
                            .map_or(Some(false), Value::as_bool)?,
                        allow_other: true,
                    });
                }
            }
        }
        request.normalized(String::new).ok()
    }

    pub fn reply(&self, request: &InteractionRequest, answer: &InteractionAnswer) -> Option<Value> {
        match self {
            Self::Permission if answer.answers.is_empty() => {
                Some(permission_reply(answer.decision?))
            }
            Self::ToolGate if answer.answers.is_empty() => Some(tool_reply(answer.decision?)),
            Self::Permission | Self::ToolGate => None,
            Self::Question(input) => {
                let answers = question_answers(request, answer)?;
                let mut original = input.as_object()?.clone();
                original.insert(
                    "answers".into(),
                    Value::Object(
                        request
                            .questions
                            .iter()
                            .map(|question| {
                                let values =
                                    answers[&question.id].as_array().expect("validated values");
                                let text = values
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .collect::<Vec<_>>()
                                    .join(",");
                                (question.question.clone(), Value::String(text))
                            })
                            .collect(),
                    ),
                );
                Some(json!({"hookSpecificOutput": {
                    "hookEventName": "PreToolUse", "permissionDecision": "allow",
                    "updatedInput": original
                }}))
            }
        }
    }

    pub fn reject(&self) -> Value {
        match self {
            Self::Permission => permission_reply(InteractionDecision::Reject),
            Self::ToolGate => tool_reply(InteractionDecision::Reject),
            Self::Question(_) => json!({"hookSpecificOutput": {
                "hookEventName": "PreToolUse", "permissionDecision": "deny",
                "permissionDecisionReason": REJECTED
            }}),
        }
    }
}

fn tool_reply(decision: InteractionDecision) -> Value {
    match decision {
        InteractionDecision::AllowOnce => json!({"decision":"allow"}),
        InteractionDecision::Reject => json!({"decision":"deny", "reason":REJECTED}),
    }
}

fn permission_reply(decision: InteractionDecision) -> Value {
    let decision = match decision {
        InteractionDecision::AllowOnce => json!({"behavior": "allow"}),
        InteractionDecision::Reject => json!({"behavior": "deny", "message": REJECTED}),
    };
    json!({"hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision }})
}

pub fn question_answers(
    request: &InteractionRequest,
    answer: &InteractionAnswer,
) -> Option<Map<String, Value>> {
    if answer.decision.is_some() || request.questions.len() != answer.answers.len() {
        return None;
    }
    let mut result = Map::new();
    for question in &request.questions {
        let item = answer.answers.iter().find(|item| item.id == question.id)?;
        let mut values = Vec::new();
        for selected in &item.selected {
            if values.contains(&selected.as_str())
                || !question
                    .options
                    .iter()
                    .any(|option| option.label == *selected)
            {
                return None;
            }
            values.push(selected.as_str());
        }
        if let Some(custom) = &item.custom {
            if !question.allow_other || custom.trim().is_empty() || custom.chars().count() > 4_000 {
                return None;
            }
            values.push(custom);
        }
        if values.is_empty() || (!question.multi_select && values.len() != 1) {
            return None;
        }
        result.insert(question.id.clone(), json!(values));
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{build_event, map_kind, session_id};

    #[test]
    fn questions_require_exact_nonempty_answers_and_never_leak_into_events() {
        let mut payload = json!({"hook_event_name":"PreToolUse","session_id":"default","tool_name":"AskUserQuestion",
            "tool_input":{"questions":[{"question":"private-question", "multiSelect":true,"options":[{"label":"A"},{"label":"B"}]}]}});
        let host = HostId::ClaudeCode;
        assert_eq!(session_id(&payload), Some("default"));
        let event = build_event(host, map_kind(&payload).unwrap(), &payload);
        assert!(!event.payload.to_string().contains("private-question"));
        let hook = HookInteraction::from_hook(host, &payload).unwrap();
        let request = hook.request(&event).unwrap();
        for item in [
            json!({"id":"q0"}),
            json!({"id":"q0","selected":["A","A"]}),
            json!({"id":"q0","selected":["B "]}),
            json!({"id":"q1","custom":"A"}),
        ] {
            let answer = serde_json::from_value(json!({"answers":[item]})).unwrap();
            assert!(hook.reply(&request, &answer).is_none());
        }
        let answer =
            serde_json::from_value(json!({"answers":[{"id":"q0","selected":["B","A"]}]})).unwrap();
        let reply = hook.reply(&request, &answer).unwrap();
        assert_eq!(
            reply["hookSpecificOutput"]["updatedInput"]["answers"]["private-question"],
            "B,A"
        );
        assert_eq!(
            hook.reject()["hookSpecificOutput"]["permissionDecision"],
            "deny"
        );
        payload["tool_input"]["questions"][0]["isSecret"] = json!(true);
        assert!(HookInteraction::from_hook(host, &payload)
            .unwrap()
            .request(&event)
            .is_none());
    }

    #[test]
    fn tool_gates_only_continue_normal_host_checks() {
        for (host, payload) in [
            (
                HostId::Antigravity,
                json!({"conversationId":"s","hookEventName":"PreToolUse","toolCall":{"name":"run_command","args":{"CommandLine":"secret"}}}),
            ),
            (
                HostId::Gemini,
                json!({"session_id":"s","hook_event_name":"BeforeTool","tool_name":"read_file","tool_input":{"path":"secret"}}),
            ),
        ] {
            let hook = HookInteraction::from_hook(host, &payload).unwrap();
            let event = build_event(host, map_kind(&payload).unwrap(), &payload);
            assert_eq!(event.session_id, "s");
            let request = hook.request(&event).unwrap();
            assert!(!serde_json::to_string(&request).unwrap().contains("secret"));
            let allow = InteractionAnswer {
                decision: Some(InteractionDecision::AllowOnce),
                ..Default::default()
            };
            assert_eq!(
                hook.reply(&request, &allow),
                Some(json!({"decision":"allow"}))
            );
            assert_eq!(hook.reject()["decision"], "deny");
            assert!(hook
                .reply(&request, &InteractionAnswer::default())
                .is_none());
        }
    }
}
