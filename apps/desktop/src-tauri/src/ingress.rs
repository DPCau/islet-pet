//! Loopback-only HTTP ingress for generic hosts and hook shims.

use crate::state::{apply_ingress_event, now_ms, publish, resolve_pending, AppState};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use islet_core::{ApplyOutcome, EventKind, NormalizedEvent, PROTOCOL_VERSION};
use serde_json::{json, Value};
use std::io;
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

type ApiError = (StatusCode, Json<Value>);

pub fn new_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Bind the configured port, trying a small range if it is already taken.
pub fn bind(preferred: u16) -> io::Result<(TcpListener, u16)> {
    let mut last_error = None;
    for offset in 0..20u16 {
        let port = preferred.saturating_add(offset);
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => {
                listener.set_nonblocking(true)?;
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
        .route("/v1/events", post(post_events))
        .route("/v1/reply", post(post_reply))
        .route("/v1/replies", post(post_reply))
        .route("/v1/snapshot", get(get_snapshot))
        .layer(DefaultBodyLimit::max(512 * 1024))
        .with_state(state)
}

pub async fn serve(listener: TcpListener, state: Arc<AppState>) -> io::Result<()> {
    let listener = tokio::net::TcpListener::from_std(listener)?;
    axum::serve(listener, router(state))
        .await
        .map_err(io::Error::other)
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

async fn post_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    if !authorized(&headers, &state.runtime.token) {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid token",
        ));
    }
    let parsed: Value = serde_json::from_slice(&body)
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

    let mut results = Vec::with_capacity(items.len());
    for item in items {
        let event: NormalizedEvent = serde_json::from_value(item).map_err(|error| {
            api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("invalid normalized event: {error}"),
            )
        })?;
        let event = event.sanitized(now_ms(), || format!("http-{}", uuid::Uuid::new_v4()));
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

        let timeout = event.reply.as_ref().map(|reply| reply.timeout_ms);
        let (outcome, receiver) =
            apply_ingress_event(&state.core, &state.pending_replies, event, wants_reply);

        if outcome == ApplyOutcome::Duplicate {
            results.push(json!({"eventId": event_id, "status": "duplicate"}));
            continue;
        }
        publish(&state.app, &state.core);

        if let Some(receiver) = receiver {
            let timeout = timeout
                .unwrap_or(islet_core::DEFAULT_REPLY_TIMEOUT_MS)
                .clamp(1_000, 600_000);
            let answer = tokio::time::timeout(Duration::from_millis(timeout), receiver).await;
            match answer {
                Ok(Ok(answer)) => {
                    results.push(json!({
                        "eventId": event_id,
                        "status": "answered",
                        "answer": answer,
                    }));
                }
                _ => {
                    state.pending_replies.lock().unwrap().remove(&event_id);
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
    publish(&state.app, &state.core);
    Ok((
        StatusCode::OK,
        Json(json!({"ok": true, "eventId": event_id, "status": "answered"})),
    ))
}
