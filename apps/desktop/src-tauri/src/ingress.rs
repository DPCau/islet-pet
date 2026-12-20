//! Loopback-only HTTP ingress for generic hosts and hook shims.

use crate::state::{
    apply_ingress_event, finish_timed_out_waiter, now_ms, resolve_pending, AppState,
};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use islet_core::{
    ApplyOutcome, EventKind, HostId, Interaction, InteractionAck, InteractionAnswer,
    InteractionCreate, InteractionRequest, InteractionSource, InteractionState, InteractionUpdate,
    NormalizedEvent, PROTOCOL_VERSION,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io;
use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::oneshot::error::TryRecvError;

type ApiError = (StatusCode, Json<Value>);

pub fn new_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Prefer the configured range; an occupied range must not prevent desktop startup.
pub fn bind(preferred: u16) -> io::Result<(TcpListener, u16)> {
    let end = preferred.saturating_add(19);
    bind_first((preferred..=end).chain([0]))
}

fn bind_first(ports: impl IntoIterator<Item = u16>) -> io::Result<(TcpListener, u16)> {
    let mut last_error = None;
    for port in ports {
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => {
                listener.set_nonblocking(true)?;
                let port = listener.local_addr()?.port();
                return Ok((listener, port));
            }
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| io::Error::other("no loopback port available")))
}

fn api_error(status: StatusCode, message: impl Into<String>) -> ApiError {
    (status, Json(json!({"ok": false, "error": message.into()})))
}

fn authorized(headers: &HeaderMap, token: &str) -> bool {
    let Some(value) = headers.get("authorization") else {
        return false;
    };
    let Ok(value) = value.to_str() else {
        return false;
    };
    value.strip_prefix("Bearer ").is_some_and(|given| {
        given.len() == token.len() && subtle_eq(given.as_bytes(), token.as_bytes())
    })
}

fn subtle_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/hook-check", get(hook_check))
        .route("/v1/events", post(post_events))
        .route("/v1/reply", post(post_reply))
        .route("/v1/replies", post(post_reply))
        .route("/v1/snapshot", get(get_snapshot))
        .route("/v1/interactions", post(post_interaction))
        .route("/v1/interactions/{id}", get(get_interaction))
        .route("/v1/interactions/{id}/wait", get(wait_interaction))
        .route("/v1/interactions/{id}/answer", post(answer_interaction))
        .route("/v1/interactions/{id}/cancel", post(cancel_interaction))
        .route("/v1/interactions/{id}/ack", post(ack_interaction))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .with_state(state)
}

pub async fn serve(listener: TcpListener, state: Arc<AppState>) -> io::Result<()> {
    let listener = tokio::net::TcpListener::from_std(listener)?;
    axum::serve(listener, router(state))
        .await
        .map_err(io::Error::other)
}

async fn hook_check(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    if !authorized(&headers, &state.runtime.token) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid token",
        ));
    }
    Ok(Json(json!({"ok":true, "protocol": PROTOCOL_VERSION})))
}

async fn health() -> Json<Value> {
    Json(json!({
        "ok": true,
        "app": "islet-pet",
        "protocol": PROTOCOL_VERSION,
        "version": crate::settings::APP_VERSION,
        "pid": std::process::id(),
    }))
}

async fn get_snapshot(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    if !authorized(&headers, &state.runtime.token) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid token",
        ));
    }
    let snapshot = state.core.lock().unwrap().snapshot(now_ms());
    Ok(Json(serde_json::to_value(snapshot).unwrap_or(Value::Null)))
}

/// Validate the entire batch before applying an event or waiting for an answer.
fn parse_events(body: &[u8]) -> Result<Vec<NormalizedEvent>, ApiError> {
    let parsed: Value = serde_json::from_slice(body)
        .map_err(|error| api_error(StatusCode::BAD_REQUEST, format!("invalid JSON: {error}")))?;
    let items = match parsed {
        Value::Array(items) => items,
        value => vec![value],
    };
    if items.len() > 64 {
        return Err(api_error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "at most 64 events per request",
        ));
    }

    let mut events = Vec::with_capacity(items.len());
    for (index, item) in items.into_iter().enumerate() {
        let event: NormalizedEvent = serde_json::from_value(item).map_err(|error| {
            api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("invalid normalized event at index {index}: {error}"),
            )
        })?;
        // Version 0 is the legacy alias for the default in `sanitized`.
        if event.v != 0 && event.v != PROTOCOL_VERSION {
            return Err(api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!(
                    "unsupported protocol version {} at index {index}; expected {PROTOCOL_VERSION}",
                    event.v
                ),
            ));
        }
        events.push(event);
    }
    Ok(events)
}

async fn post_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<SourceQuery>,
    body: Bytes,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    if !authorized(&headers, &state.runtime.token) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid token",
        ));
    }
    let _active = state
        .updates
        .activity
        .try_read()
        .map_err(|_| api_error(StatusCode::SERVICE_UNAVAILABLE, "restarting for update"))?;
    let events = parse_events(&body)?;
    let mut results = Vec::with_capacity(events.len());
    for event in events {
        let event = event.sanitized(now_ms(), || format!("http-{}", uuid::Uuid::new_v4()));
        if query.source == Some(InteractionSource::Hook) || event.host == HostId::Dsh {
            state
                .host_activity
                .lock()
                .unwrap()
                .insert(event.host, now_ms());
        }
        let event_id = event.id.clone();
        let wants_reply = event
            .reply
            .as_ref()
            .map(|reply| reply.blocking)
            .unwrap_or(false)
            && matches!(
                event.kind,
                EventKind::QuestionRequested | EventKind::PermissionRequested
            );

        let timeout = Duration::from_millis(event.reply_timeout_ms());
        let (outcome, receiver) =
            apply_ingress_event(&state.core, &state.pending_replies, event, wants_reply);

        if outcome == ApplyOutcome::Duplicate {
            results.push(json!({"eventId": event_id, "status": "duplicate"}));
            continue;
        }
        state.publish();

        if let Some(mut receiver) = receiver {
            let answer = match tokio::time::timeout(timeout, &mut receiver).await {
                Ok(Ok(answer)) => Ok(answer),
                Ok(Err(_)) => Err(TryRecvError::Closed),
                Err(_) => finish_timed_out_waiter(&state, &event_id, &mut receiver),
            };
            match answer {
                Ok(answer) => {
                    results.push(json!({
                        "eventId": event_id,
                        "status": "answered",
                        "answer": answer,
                    }));
                }
                Err(TryRecvError::Closed) => {
                    results.push(json!({"eventId": event_id, "status": "cancelled"}));
                }
                Err(TryRecvError::Empty) => {
                    results.push(json!({"eventId": event_id, "status": "timeout"}));
                }
            }
        } else {
            results.push(json!({"eventId": event_id, "status": "accepted"}));
        }
    }

    Ok((
        StatusCode::ACCEPTED,
        Json(json!({"ok": true, "results": results})),
    ))
}

async fn post_reply(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    if !authorized(&headers, &state.runtime.token) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid token",
        ));
    }
    let event_id = body
        .get("eventId")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, "eventId is required"))?;
    let answer = body.get("answer").cloned().unwrap_or(Value::Null);
    if !resolve_pending(&state, &event_id, answer) {
        return Err(api_error(
            StatusCode::NOT_FOUND,
            "no pending prompt with this event id",
        ));
    }
    Ok((
        StatusCode::OK,
        Json(json!({"ok": true, "eventId": event_id, "status": "answered"})),
    ))
}

fn interaction_state_error(state: InteractionState, message: impl Into<String>) -> ApiError {
    let status = match state {
        InteractionState::Cancelled | InteractionState::Expired => StatusCode::GONE,
        _ => StatusCode::CONFLICT,
    };
    (
        status,
        Json(json!({
            "ok": false,
            "error": message.into(),
            "status": state,
        })),
    )
}

fn interaction_value(interaction: &Interaction) -> Value {
    serde_json::to_value(interaction).unwrap_or(Value::Null)
}

fn wait_value(interaction: &Interaction) -> Value {
    let mut body = json!({
        "ok": true,
        "id": interaction.id,
        "status": interaction.state,
    });
    if interaction.state == InteractionState::Answered {
        if let Some(answer) = &interaction.answer {
            body["answer"] = serde_json::to_value(answer).unwrap_or(Value::Null);
        }
    }
    body
}

fn parse_interaction_body<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, ApiError> {
    serde_json::from_slice(body).map_err(|error| {
        api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("invalid body: {error}"),
        )
    })
}

#[derive(Debug, Default, Deserialize)]
struct SourceQuery {
    source: Option<InteractionSource>,
}

pub(crate) fn check_source(
    state: &AppState,
    host: HostId,
    source: Option<InteractionSource>,
) -> Result<(), ApiError> {
    let enabled = match source {
        None => true,
        Some(InteractionSource::Hook) => {
            islet_hosts::interactive_configured(&crate::settings::host_home(), host)
        }
        Some(InteractionSource::CodexAppServer) => {
            host == HostId::Codex && state.settings.get().settings.codex_app_server_interactions
        }
    };
    enabled
        .then_some(())
        .ok_or_else(|| api_error(StatusCode::FORBIDDEN, "interaction source disabled"))
}

/// A host adapter submits a fully structured request. The app confirms receipt
/// here; only after a successful response may the adapter own the answer.
async fn post_interaction(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<SourceQuery>,
    body: Bytes,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    if !authorized(&headers, &state.runtime.token) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid token",
        ));
    }
    let _active = state
        .updates
        .activity
        .try_read()
        .map_err(|_| api_error(StatusCode::SERVICE_UNAVAILABLE, "restarting for update"))?;
    let parsed: InteractionRequest = parse_interaction_body(&body)?;
    let request = parsed
        .normalized(|| format!("islet-{}", uuid::Uuid::new_v4()))
        .map_err(|error| api_error(StatusCode::UNPROCESSABLE_ENTITY, error))?;
    let host = request.host;
    check_source(&state, host, query.source)?;
    let (outcome, interaction, changed) = {
        let mut core = state.core.lock().unwrap();
        let before = core.revision();
        let (outcome, interaction) = core.create_from(request, query.source, now_ms());
        (outcome, interaction, core.revision() != before)
    };
    if changed {
        if query.source.is_some() || host == HostId::Dsh {
            state.host_activity.lock().unwrap().insert(host, now_ms());
        }
        state.publish();
    }
    match outcome {
        InteractionCreate::Conflict => Err(api_error(
            StatusCode::CONFLICT,
            "interaction id already exists with different content",
        )),
        InteractionCreate::Created | InteractionCreate::Existing => {
            let Some(interaction) = interaction else {
                return Err(api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "interaction was not stored",
                ));
            };
            let status = if outcome == InteractionCreate::Created {
                StatusCode::ACCEPTED
            } else {
                StatusCode::OK
            };
            Ok((
                status,
                Json(json!({"ok": true, "interaction": interaction_value(&interaction)})),
            ))
        }
    }
}

async fn get_interaction(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    if !authorized(&headers, &state.runtime.token) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid token",
        ));
    }
    let (changed, interaction) = {
        let mut core = state.core.lock().unwrap();
        let before = core.revision();
        core.prune(now_ms());
        (core.revision() != before, core.interaction(&id).cloned())
    };
    if changed {
        state.publish();
    }
    let Some(interaction) = interaction else {
        return Err(api_error(StatusCode::NOT_FOUND, "unknown interaction id"));
    };
    Ok(Json(
        json!({"ok": true, "interaction": interaction_value(&interaction)}),
    ))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WaitQuery {
    #[serde(default)]
    wait_ms: Option<u64>,
    source: Option<InteractionSource>,
}

/// Long poll until the request leaves `pending`, the bounded wait elapses, or
/// the caller disconnects. A timeout is not an answer: it returns `pending`.
async fn wait_interaction(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<WaitQuery>,
) -> Result<Json<Value>, ApiError> {
    if !authorized(&headers, &state.runtime.token) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid token",
        ));
    }
    let wait_ms = query.wait_ms.unwrap_or(0).min(25_000);
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    loop {
        let (changed, interaction) = {
            let mut core = state.core.lock().unwrap();
            let before = core.revision();
            core.prune(now_ms());
            (core.revision() != before, core.interaction(&id).cloned())
        };
        if changed {
            state.publish();
        }
        let Some(interaction) = interaction else {
            return Err(api_error(StatusCode::NOT_FOUND, "unknown interaction id"));
        };
        if interaction.source != query.source {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                "interaction source mismatch",
            ));
        }
        let now = Instant::now();
        if interaction.state != InteractionState::Pending || now >= deadline {
            check_source(&state, interaction.host, interaction.source)?;
            return Ok(Json(wait_value(&interaction)));
        }
        let remaining = deadline
            .saturating_duration_since(now)
            .min(Duration::from_millis(25));
        tokio::time::sleep(remaining).await;
    }
}

fn mutation_response(
    update: InteractionUpdate,
    interaction: Option<Interaction>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    match update {
        InteractionUpdate::Updated | InteractionUpdate::Unchanged => {
            let Some(interaction) = interaction else {
                return Err(api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "interaction was not stored",
                ));
            };
            Ok((
                StatusCode::OK,
                Json(json!({"ok": true, "status": interaction.state})),
            ))
        }
        InteractionUpdate::NotFound => {
            Err(api_error(StatusCode::NOT_FOUND, "unknown interaction id"))
        }
        InteractionUpdate::Invalid(error) => {
            Err(api_error(StatusCode::UNPROCESSABLE_ENTITY, error))
        }
        InteractionUpdate::Conflict(state) => Err(interaction_state_error(
            state,
            "interaction is not in a state that allows this operation",
        )),
    }
}

async fn answer_interaction(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Bytes,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    if !authorized(&headers, &state.runtime.token) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid token",
        ));
    }
    let answer: InteractionAnswer = parse_interaction_body(&body)?;
    let (update, interaction, changed) = {
        let mut core = state.core.lock().unwrap();
        let before = core.revision();
        let update = core.answer_interaction(&id, answer, now_ms());
        (
            update,
            core.interaction(&id).cloned(),
            core.revision() != before,
        )
    };
    if changed {
        state.publish();
    }
    mutation_response(update, interaction)
}

async fn cancel_interaction(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    if !authorized(&headers, &state.runtime.token) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid token",
        ));
    }
    let (update, interaction, changed) = {
        let mut core = state.core.lock().unwrap();
        let before = core.revision();
        let update = core.cancel_interaction(&id, now_ms());
        (
            update,
            core.interaction(&id).cloned(),
            core.revision() != before,
        )
    };
    if changed {
        state.publish();
    }
    mutation_response(update, interaction)
}

async fn ack_interaction(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Bytes,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    if !authorized(&headers, &state.runtime.token) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid token",
        ));
    }
    let ack: InteractionAck = parse_interaction_body(&body)?;
    let (update, interaction, changed) = {
        let mut core = state.core.lock().unwrap();
        let before = core.revision();
        let update = core.acknowledge_interaction(&id, ack, now_ms());
        (
            update,
            core.interaction(&id).cloned(),
            core.revision() != before,
        )
    };
    if changed {
        state.publish();
    }
    mutation_response(update, interaction)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{RuntimeInfo, SettingsStore};
    use crate::state::{PendingReplies, WindowSnapshots};
    use islet_core::{CoreState, InteractionAnswerItem};
    use std::sync::Mutex;

    const TEST_TOKEN: &str = "test-token";

    fn test_state() -> Arc<AppState> {
        let dir = tempfile::tempdir().unwrap();
        Arc::new(AppState {
            core: Mutex::new(CoreState::new()),
            updates: Default::default(),
            window_snapshots: WindowSnapshots::default(),
            devices: Mutex::default(),
            device_discovery: crate::devices::DeviceDiscovery::default(),
            device_link: crate::devices::DeviceLink::default(),
            device_trust: Default::default(),
            device_firmware: crate::devices::firmware::FirmwareSimulation::load(dir.path()),
            settings: SettingsStore::load(dir.path()),
            runtime: RuntimeInfo {
                port: 0,
                token: TEST_TOKEN.to_string(),
                data_dir: dir.path().to_string_lossy().into_owned(),
                version: "test".to_string(),
                ingress_url: "http://127.0.0.1:0".to_string(),
            },
            app: None,
            pending_replies: PendingReplies::default(),
            host_activity: Mutex::default(),
            demo_prompt: Mutex::default(),
            demo_session_id: format!("demo-{}", uuid::Uuid::new_v4()),
            board_handoff: Mutex::default(),
        })
    }

    #[test]
    fn desktop_publication_feeds_the_optional_companion_transport() {
        use crate::devices::{DeviceTransport, FakeTransport};
        use islet_device_protocol::{
            Message, Mood, Packet, Reassembler, Snapshot, MIN_VALUE_BYTES,
        };

        let state = test_state();
        let (transport, mut peer) = FakeTransport::pair(MIN_VALUE_BYTES);
        state.devices.lock().unwrap().attach(transport).unwrap();
        state.publish();
        state
            .devices
            .lock()
            .unwrap()
            .poll(std::time::Instant::now())
            .unwrap();

        let mut receiver = Reassembler::default();
        let packet = loop {
            let frame = peer.read_frame().unwrap().expect("snapshot frame");
            if let Some(bytes) = receiver.push(&frame).unwrap() {
                break Packet::decode(&bytes).unwrap();
            }
        };
        assert_eq!(
            packet.message,
            Message::StateSnapshot(Snapshot {
                mood: Mood::Idle,
                active_sessions: 0,
                unread: 0,
            })
        );
    }

    fn auth() -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            format!("Bearer {TEST_TOKEN}").parse().unwrap(),
        );
        headers
    }

    fn question_body(id: &str) -> Value {
        json!({
            "id": id,
            "host": "dsh",
            "sessionId": "s1",
            "kind": "question",
            "questions": [{
                "id": "q1",
                "question": "继续吗？",
                "options": [{"label": "继续"}, {"label": "停止"}],
                "allowOther": true
            }]
        })
    }

    async fn create(state: &Arc<AppState>, id: &str) -> (StatusCode, Value) {
        let (status, Json(body)) = post_interaction(
            State(state.clone()),
            auth(),
            Query(SourceQuery::default()),
            Bytes::from(serde_json::to_vec(&question_body(id)).unwrap()),
        )
        .await
        .unwrap();
        (status, body)
    }

    #[tokio::test]
    async fn resetting_preview_preserves_host_requests_unread_and_deduplication() {
        let state = test_state();
        let legacy: NormalizedEvent = serde_json::from_value(json!({
            "id": "real-question", "host": "codex", "sessionId": "demo-aurora",
            "kind": "question.requested", "payload": {"question": "真实任务继续吗？"}
        }))
        .unwrap();
        let (_, receiver) =
            apply_ingress_event(&state.core, &state.pending_replies, legacy.clone(), true);
        let mut receiver = receiver.unwrap();
        assert_eq!(
            create(&state, "real-structured").await.0,
            StatusCode::ACCEPTED
        );
        let before = state.capture(false).snapshot;
        assert_eq!(before.unread, 2);

        crate::run_demo(&state, "question").unwrap();
        let demo = state.capture(false);
        assert_eq!(demo.snapshot.sessions.len(), before.sessions.len() + 1);
        assert_eq!(demo.snapshot.unread, before.unread + 1);
        let demo_id = demo.demo_session_id.unwrap();
        let demo_pending = demo
            .snapshot
            .sessions
            .iter()
            .find(|s| s.id == demo_id)
            .unwrap()
            .pending
            .as_ref()
            .unwrap();
        assert!(demo.replyable_prompts.contains(&demo_pending.event_id));

        crate::run_demo(&state, "reset").unwrap();
        let after = state.capture(false);
        assert_eq!(after.snapshot.revision, demo.snapshot.revision + 1);
        assert_eq!(after.snapshot.unread, before.unread);
        assert_eq!(
            serde_json::to_value(&after.snapshot.sessions).unwrap(),
            serde_json::to_value(&before.sessions).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&after.snapshot.interactions).unwrap(),
            serde_json::to_value(&before.interactions).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&after.snapshot.recent).unwrap(),
            serde_json::to_value(&before.recent).unwrap()
        );
        assert_eq!(after.replyable_prompts, vec!["real-question"]);
        assert_eq!(
            receiver.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        );
        assert_eq!(
            apply_ingress_event(&state.core, &state.pending_replies, legacy, true).0,
            islet_core::ApplyOutcome::Duplicate
        );
        let answer = json!({"answer": "继续"});
        assert!(resolve_pending(&state, "real-question", answer.clone()));
        assert_eq!(receiver.try_recv().unwrap(), answer);

        crate::run_demo(&state, "complete").unwrap();
        crate::run_demo(&state, "reset").unwrap();
        assert_eq!(state.capture(false).snapshot.unread, before.unread);
        assert!(state
            .core
            .lock()
            .unwrap()
            .interaction("real-structured")
            .is_some());
    }

    #[tokio::test]
    async fn interaction_http_lifecycle_is_authenticated_and_exact() {
        let state = test_state();
        let unauthorized = post_interaction(
            State(state.clone()),
            HeaderMap::new(),
            Query(SourceQuery::default()),
            Bytes::from(serde_json::to_vec(&question_body("no-auth")).unwrap()),
        )
        .await
        .unwrap_err();
        assert_eq!(unauthorized.0, StatusCode::UNAUTHORIZED);

        let (status, created) = create(&state, "one").await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(created["interaction"]["state"], "pending");
        // Separate the quiet period after an event from pending/undelivered work.
        state.host_activity.lock().unwrap().clear();
        assert!(crate::updates::ensure_install_safe(&state).is_err());
        // Retrying the same request is idempotent, even with a later timestamp.
        let (status, duplicate) = create(&state, "one").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(duplicate["interaction"]["state"], "pending");
        let mut changed = question_body("one");
        changed["questions"][0]["question"] = json!("另一个问题？");
        let conflict = post_interaction(
            State(state.clone()),
            auth(),
            Query(SourceQuery::default()),
            Bytes::from(serde_json::to_vec(&changed).unwrap()),
        )
        .await
        .unwrap_err();
        assert_eq!(conflict.0, StatusCode::CONFLICT);

        let bad_answer = InteractionAnswer {
            answers: vec![InteractionAnswerItem {
                id: "q1".to_string(),
                selected: vec!["不存在的选项".to_string()],
                custom: None,
            }],
            decision: None,
        };
        let bad = answer_interaction(
            State(state.clone()),
            auth(),
            Path("one".to_string()),
            Bytes::from(serde_json::to_vec(&bad_answer).unwrap()),
        )
        .await
        .unwrap_err();
        assert_eq!(bad.0, StatusCode::UNPROCESSABLE_ENTITY);

        let answer = InteractionAnswer {
            answers: vec![InteractionAnswerItem {
                id: "q1".to_string(),
                selected: Vec::new(),
                custom: Some("自定义内容XYZ".to_string()),
            }],
            decision: None,
        };
        let (status, Json(body)) = answer_interaction(
            State(state.clone()),
            auth(),
            Path("one".to_string()),
            Bytes::from(serde_json::to_vec(&answer).unwrap()),
        )
        .await
        .unwrap();
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], "answered");
        assert!(crate::updates::ensure_install_safe(&state).is_err());
        let Json(snapshot) = get_snapshot(State(state.clone()), auth()).await.unwrap();
        assert!(snapshot["interactions"][0].get("answer").is_none());
        assert!(!snapshot.to_string().contains("自定义内容XYZ"));

        let (status, Json(body)) = ack_interaction(
            State(state.clone()),
            auth(),
            Path("one".to_string()),
            Bytes::from_static(br#"{"delivered":true}"#),
        )
        .await
        .unwrap();
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], "confirmed");
        assert!(crate::updates::ensure_install_safe(&state).is_ok());
        let cancelled = cancel_interaction(State(state.clone()), auth(), Path("one".to_string()))
            .await
            .unwrap_err();
        assert_eq!(cancelled.0, StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn interaction_wait_wakes_on_an_answer_without_treating_timeout_as_skip() {
        let state = test_state();
        create(&state, "wait").await;
        let Json(empty) = wait_interaction(
            State(state.clone()),
            auth(),
            Path("wait".to_string()),
            Query(WaitQuery {
                source: None,
                wait_ms: Some(0),
            }),
        )
        .await
        .unwrap();
        assert_eq!(empty["status"], "pending");
        assert!(empty.get("answer").is_none());

        let answering_state = state.clone();
        let answer_task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(60)).await;
            let answer = InteractionAnswer {
                answers: vec![InteractionAnswerItem {
                    id: "q1".to_string(),
                    selected: vec!["停止".to_string()],
                    custom: None,
                }],
                decision: None,
            };
            let _ = answer_interaction(
                State(answering_state),
                auth(),
                Path("wait".to_string()),
                Bytes::from(serde_json::to_vec(&answer).unwrap()),
            )
            .await
            .unwrap();
        });
        let Json(answered) = wait_interaction(
            State(state.clone()),
            auth(),
            Path("wait".to_string()),
            Query(WaitQuery {
                source: None,
                wait_ms: Some(1_000),
            }),
        )
        .await
        .unwrap();
        answer_task.await.unwrap();
        assert_eq!(answered["status"], "answered");
        assert_eq!(
            answered["answer"]["answers"][0]["selected"],
            json!(["停止"])
        );

        create(&state, "cancel").await;
        let (_, Json(body)) =
            cancel_interaction(State(state.clone()), auth(), Path("cancel".to_string()))
                .await
                .unwrap();
        assert_eq!(body["status"], "cancelled");
        let late = answer_interaction(
            State(state.clone()),
            auth(),
            Path("cancel".to_string()),
            Bytes::from(
                serde_json::to_vec(&InteractionAnswer {
                    answers: vec![InteractionAnswerItem {
                        id: "q1".to_string(),
                        selected: vec!["继续".to_string()],
                        custom: None,
                    }],
                    decision: None,
                })
                .unwrap(),
            ),
        )
        .await
        .unwrap_err();
        assert_eq!(late.0, StatusCode::GONE);
        let Json(found) = get_interaction(State(state.clone()), auth(), Path("wait".to_string()))
            .await
            .unwrap();
        assert_eq!(found["interaction"]["state"], "answered");
    }

    #[test]
    fn parses_single_and_batched_events_without_changing_order() {
        let body =
            br#"[{"kind":"session.started","id":"a"},{"v":0,"kind":"session.ended","id":"b"}]"#;
        let events = parse_events(body).unwrap();
        assert_eq!(
            events
                .iter()
                .map(|event| event.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(events[0].v, PROTOCOL_VERSION);
        assert_eq!(
            events[1].clone().sanitized(1, String::new).v,
            PROTOCOL_VERSION
        );
        assert_eq!(parse_events(br#"{"kind":"notice"}"#).unwrap().len(), 1);
    }

    #[test]
    fn rejects_bad_json_unsupported_versions_and_oversized_batches() {
        assert_eq!(parse_events(b"[").unwrap_err().0, StatusCode::BAD_REQUEST);
        let (status, Json(body)) =
            parse_events(br#"[{"kind":"notice"},{"v":255,"kind":"notice"}]"#).unwrap_err();
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(body["error"].as_str().unwrap().contains("index 1"));
        let entries = vec![json!({"kind": "notice"}); 65];
        let limit = serde_json::to_vec(&entries[..64]).unwrap();
        assert_eq!(parse_events(&limit).unwrap().len(), 64);
        let too_many = serde_json::to_vec(&entries).unwrap();
        assert_eq!(
            parse_events(&too_many).unwrap_err().0,
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }

    #[test]
    fn busy_preferred_ports_fall_back_to_a_reported_loopback_port() {
        let first = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let second = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let first_port = first.local_addr().unwrap().port();
        let second_port = second.local_addr().unwrap().port();
        let (listener, port) = bind_first([first_port, second_port, 0]).unwrap();
        assert_ne!(port, 0);
        assert_ne!(port, first_port);
        assert_ne!(port, second_port);
        assert_eq!(
            listener.local_addr().unwrap(),
            ([127, 0, 0, 1], port).into()
        );
    }
}
