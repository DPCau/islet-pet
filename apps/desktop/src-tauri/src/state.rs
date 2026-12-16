//! Shared runtime state for commands and the local HTTP ingress.

use crate::settings::{RuntimeInfo, SettingsStore};
use islet_core::{AppSnapshot, ApplyOutcome, CoreState, NormalizedEvent};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tokio::sync::oneshot;

pub type PendingReplies = Mutex<HashMap<String, oneshot::Sender<Value>>>;

pub struct AppState {
    pub core: Mutex<CoreState>,
    pub window_snapshots: WindowSnapshots,
    pub settings: SettingsStore,
    pub runtime: RuntimeInfo,
    pub app: Option<tauri::AppHandle>,
    /// Blocking HTTP hook requests waiting for a UI answer, keyed by event id.
    pub pending_replies: PendingReplies,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSnapshot {
    pub capture_sequence: u64,
    #[serde(flatten)]
    pub snapshot: AppSnapshot,
}

#[derive(Default)]
pub struct WindowSnapshots(AtomicU64);

impl WindowSnapshots {
    pub fn capture(&self, core: &Mutex<CoreState>, prune: bool) -> WindowSnapshot {
        let mut core = core.lock().unwrap();
        let now = now_ms();
        if prune {
            core.prune(now);
        }
        // Assign the sequence under the core lock, not when dispatching the result.
        // Core revisions can reset and timer-derived pet views can share a revision.
        WindowSnapshot {
            capture_sequence: self.0.fetch_add(1, Ordering::Relaxed) + 1,
            snapshot: core.snapshot(now),
        }
    }
}

impl AppState {
    pub fn publish(&self) {
        let snapshot = self.window_snapshots.capture(&self.core, false);
        if let Some(app) = &self.app {
            let _ = tauri::Emitter::emit(app, "islet://snapshot", snapshot);
        }
    }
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
    let (outcome, removed_prompt) = core.apply_tracking_prompt(event, now_ms());
    if let Some(removed_prompt) = removed_prompt {
        // Closing the old sender wakes only its waiter, without sending an answer.
        replies.remove(&removed_prompt);
    }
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
    let previous_revision = core.revision();
    let answered = core.answer(event_id, answer.clone(), now_ms());
    if answered {
        if let Some(sender) = state.pending_replies.lock().unwrap().remove(event_id) {
            let _ = sender.send(answer);
        }
    }
    let changed = core.revision() != previous_revision;
    drop(core);
    if changed {
        state.publish();
    }
    answered
}

/// Serialize expiry with answer/cancellation delivery. A completed receiver
/// no longer owns the map entry, even if that id has since been reused.
pub fn finish_timed_out_waiter(
    state: &AppState,
    event_id: &str,
    receiver: &mut oneshot::Receiver<Value>,
) -> Result<Value, oneshot::error::TryRecvError> {
    let mut core = state.core.lock().unwrap();
    let result = receiver.try_recv();
    if result != Err(oneshot::error::TryRecvError::Empty) {
        return result;
    }
    let changed = if state
        .pending_replies
        .lock()
        .unwrap()
        .remove(event_id)
        .is_some()
    {
        core.expire_prompt(event_id)
    } else {
        false
    };
    drop(core);
    if changed {
        state.publish();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use islet_core::{EventKind, HostId};
    use serde_json::json;
    use tokio::sync::oneshot::error::TryRecvError;

    fn question(id: &str) -> NormalizedEvent {
        serde_json::from_value(json!({
            "id": id, "sessionId": "session", "host": "generic",
            "kind": "question.requested", "payload": {"question": "继续吗？"}
        }))
        .unwrap()
    }

    #[test]
    fn window_snapshot_sequence_survives_core_reset_and_stays_out_of_http_snapshot() {
        let core = Mutex::new(CoreState::new());
        let captures = WindowSnapshots::default();
        core.lock()
            .unwrap()
            .apply(question("before-reset"), now_ms());
        let before = captures.capture(&core, false);
        *core.lock().unwrap() = CoreState::new();
        let reset = captures.capture(&core, false);
        let tick = captures.capture(&core, true);

        assert!(reset.snapshot.revision < before.snapshot.revision);
        assert!(reset.snapshot.sessions.is_empty());
        assert_eq!(tick.snapshot.revision, reset.snapshot.revision);
        assert!(before.capture_sequence < reset.capture_sequence);
        assert!(reset.capture_sequence < tick.capture_sequence);
        let desktop = serde_json::to_value(&tick).unwrap();
        assert_eq!(desktop["captureSequence"], tick.capture_sequence);
        assert_eq!(desktop["revision"], tick.snapshot.revision);
        assert!(serde_json::to_value(&tick.snapshot)
            .unwrap()
            .get("captureSequence")
            .is_none());
    }

    #[test]
    fn duplicate_event_keeps_the_original_reply_waiter() {
        let core = Mutex::new(CoreState::new());
        let replies = PendingReplies::default();
        let event = question("original");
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

    #[test]
    fn clearing_a_prompt_cancels_only_the_waiter_for_that_host_and_session() {
        let core = Mutex::new(CoreState::new());
        let replies = PendingReplies::default();
        let original = question("original");
        let mut other = question("other");
        other.host = HostId::Codex;
        let (_, original) = apply_ingress_event(&core, &replies, original, true);
        let (_, other) = apply_ingress_event(&core, &replies, other, true);
        let (mut original, mut other) = (original.unwrap(), other.unwrap());

        let mut ended = question("ended");
        ended.kind = EventKind::SessionEnded;
        apply_ingress_event(&core, &replies, ended, false);
        assert_eq!(original.try_recv(), Err(TryRecvError::Closed));
        assert_eq!(other.try_recv(), Err(TryRecvError::Empty));
        let replies = replies.lock().unwrap();
        assert!(!replies.contains_key("original"));
        assert!(replies.contains_key("other"));
    }
}
