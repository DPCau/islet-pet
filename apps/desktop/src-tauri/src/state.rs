//! Shared runtime state for commands and the local HTTP ingress.

use crate::settings::{RuntimeInfo, SettingsStore};
use islet_core::{ApplyOutcome, CoreState, NormalizedEvent};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::sync::oneshot;

pub type PendingReplies = Mutex<HashMap<String, oneshot::Sender<Value>>>;

pub struct AppState {
    pub core: Mutex<CoreState>,
    pub settings: SettingsStore,
    pub runtime: RuntimeInfo,
    pub app: tauri::AppHandle,
    /// Blocking HTTP hook requests waiting for a UI answer, keyed by event id.
    pub pending_replies: PendingReplies,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub fn publish(app: &tauri::AppHandle, core: &Mutex<CoreState>) {
    let snapshot = core.lock().unwrap().snapshot(now_ms());
    let _ = tauri::Emitter::emit(app, "islet://snapshot", snapshot);
}

/// Apply the event and register its waiter before an answer can observe the new prompt.
pub fn apply_ingress_event(
    core: &Mutex<CoreState>,
    replies: &PendingReplies,
    event: NormalizedEvent,
    wants_reply: bool,
) -> (ApplyOutcome, Option<oneshot::Receiver<Value>>) {
    let mut core = core.lock().unwrap();
    let mut replies = replies.lock().unwrap();
    let id = event.id.clone();
    if replies.contains_key(&id) {
        return (ApplyOutcome::Duplicate, None);
    }
    let outcome = core.apply(event, now_ms());
    let receiver = if outcome == ApplyOutcome::Applied && wants_reply {
        let (sender, receiver) = oneshot::channel();
        replies.insert(id, sender);
        Some(receiver)
    } else {
        None
    };
    (outcome, receiver)
}

pub fn resolve_pending(state: &AppState, event_id: &str, answer: Value) -> bool {
    let mut core = state.core.lock().unwrap();
    if !core.answer(event_id, answer.clone(), now_ms()) {
        return false;
    }
    if let Some(sender) = state.pending_replies.lock().unwrap().remove(event_id) {
        let _ = sender.send(answer);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn duplicate_event_keeps_the_original_reply_waiter() {
        let core = Mutex::new(CoreState::new());
        let replies = PendingReplies::default();
        let event: NormalizedEvent = serde_json::from_value(json!({
            "id": "original", "sessionId": "session", "host": "generic",
            "kind": "question.requested", "payload": {"question": "继续吗？"}
        }))
        .unwrap();
        let (outcome, receiver) = apply_ingress_event(&core, &replies, event.clone(), true);
        assert_eq!(outcome, ApplyOutcome::Applied);
        for blocking in [true, false] {
            let (outcome, duplicate) =
                apply_ingress_event(&core, &replies, event.clone(), blocking);
            assert_eq!(outcome, ApplyOutcome::Duplicate);
            assert!(duplicate.is_none());
        }
        let answer = json!({"value": "yes"});
        let sender = replies.lock().unwrap().remove("original").unwrap();
        sender.send(answer.clone()).unwrap();
        assert_eq!(receiver.unwrap().try_recv().unwrap(), answer);
    }
}
