//! Pure domain model for islet-pet.
//!
//! No Tauri, no filesystem, no clock: callers pass `now_ms`. This keeps the
//! session state machine deterministic and easy to unit test.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};

pub const PROTOCOL_VERSION: u8 = 1;
pub const DEFAULT_REPLY_TIMEOUT_MS: u64 = 120_000;
pub const CELEBRATION_MS: i64 = 2_600;
pub const RECENT_LIMIT: usize = 40;
pub const SEEN_LIMIT: usize = 512;
pub const SESSION_STALE_MS: i64 = 6 * 60 * 60 * 1000;

fn default_v() -> u8 {
    PROTOCOL_VERSION
}

fn default_timeout() -> u64 {
    DEFAULT_REPLY_TIMEOUT_MS
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HostId {
    ClaudeCode,
    Codex,
    Workbuddy,
    WorkbuddyCli,
    Antigravity,
    Dsh,
    #[default]
    Generic,
}

impl HostId {
    pub fn label(self) -> &'static str {
        match self {
            HostId::ClaudeCode => "Claude Code",
            HostId::Codex => "Codex",
            HostId::Workbuddy => "WorkBuddy",
            HostId::WorkbuddyCli => "WorkBuddy Code CLI",
            HostId::Antigravity => "Antigravity",
            HostId::Dsh => "DSH",
            HostId::Generic => "通用",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            HostId::ClaudeCode => "claude_code",
            HostId::Codex => "codex",
            HostId::Workbuddy => "workbuddy",
            HostId::WorkbuddyCli => "workbuddy_cli",
            HostId::Antigravity => "antigravity",
            HostId::Dsh => "dsh",
            HostId::Generic => "generic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    #[default]
    Cli,
    Desktop,
    Ide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventKind {
    #[serde(rename = "session.started")]
    SessionStarted,
    #[serde(rename = "session.ended")]
    SessionEnded,
    #[serde(rename = "prompt.submitted")]
    PromptSubmitted,
    #[serde(rename = "activity.started")]
    ActivityStarted,
    #[serde(rename = "activity.finished")]
    ActivityFinished,
    #[serde(rename = "permission.requested")]
    PermissionRequested,
    #[serde(rename = "question.requested")]
    QuestionRequested,
    #[serde(rename = "progress.updated")]
    ProgressUpdated,
    #[serde(rename = "turn.completed")]
    TurnCompleted,
    #[serde(rename = "turn.failed")]
    TurnFailed,
    #[serde(rename = "notice")]
    Notice,
    #[serde(rename = "heartbeat")]
    Heartbeat,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::SessionStarted => "session.started",
            EventKind::SessionEnded => "session.ended",
            EventKind::PromptSubmitted => "prompt.submitted",
            EventKind::ActivityStarted => "activity.started",
            EventKind::ActivityFinished => "activity.finished",
            EventKind::PermissionRequested => "permission.requested",
            EventKind::QuestionRequested => "question.requested",
            EventKind::ProgressUpdated => "progress.updated",
            EventKind::TurnCompleted => "turn.completed",
            EventKind::TurnFailed => "turn.failed",
            EventKind::Notice => "notice",
            EventKind::Heartbeat => "heartbeat",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplySpec {
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
    #[serde(default = "default_true")]
    pub blocking: bool,
}

fn default_true() -> bool {
    true
}

impl Default for ReplySpec {
    fn default() -> Self {
        Self {
            timeout_ms: DEFAULT_REPLY_TIMEOUT_MS,
            blocking: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedEvent {
    #[serde(default = "default_v")]
    pub v: u8,
    #[serde(default)]
    pub id: String,
    /// Milliseconds since the Unix epoch. Values below 1e12 are treated as seconds.
    #[serde(default)]
    pub ts: i64,
    #[serde(default = "default_host")]
    pub host: HostId,
    #[serde(default)]
    pub surface: Surface,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    pub kind: EventKind,
    #[serde(default)]
    pub payload: Value,
    #[serde(default)]
    pub reply: Option<ReplySpec>,
}

fn default_host() -> HostId {
    HostId::Generic
}

impl NormalizedEvent {
    /// Use the same timeout for the visible prompt and an optional HTTP waiter.
    pub fn reply_timeout_ms(&self) -> u64 {
        self.reply
            .as_ref()
            .map_or(DEFAULT_REPLY_TIMEOUT_MS, |reply| reply.timeout_ms)
            .clamp(1_000, 600_000)
    }

    /// Fill defaults and clamp untrusted input before it enters the state machine.
    pub fn sanitized(mut self, now_ms: i64, fallback_id: impl FnOnce() -> String) -> Self {
        if self.v == 0 {
            self.v = PROTOCOL_VERSION;
        }
        if self.id.trim().is_empty() {
            self.id = fallback_id();
        }
        if self.session_id.trim().is_empty() {
            self.session_id = format!("{}-default", self.host.as_str());
        }
        if self.ts <= 0 {
            self.ts = now_ms;
        } else if self.ts < 1_000_000_000_000 {
            self.ts *= 1000;
        }
        if let Some(title) = &mut self.title {
            *title = truncate(title.trim(), 160);
        }
        if let Some(cwd) = &mut self.cwd {
            *cwd = truncate(cwd.trim(), 400);
        }
        self
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

fn s(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| truncate(v, 500))
}

fn f(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(Value::as_f64)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Idle,
    Working,
    WaitingInput,
    WaitingPermission,
    Failed,
    Ended,
}

impl SessionStatus {
    pub fn is_waiting(self) -> bool {
        matches!(
            self,
            SessionStatus::WaitingInput | SessionStatus::WaitingPermission
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PromptOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PendingPrompt {
    pub event_id: String,
    pub kind: EventKind,
    pub title: String,
    pub question: String,
    #[serde(default)]
    pub options: Vec<PromptOption>,
    #[serde(default)]
    pub multi_select: bool,
    #[serde(default)]
    pub allow_other: bool,
    pub created_at: i64,
    pub timeout_ms: u64,
    #[serde(default)]
    pub host: HostId,
    #[serde(default)]
    pub session_id: String,
}

impl PendingPrompt {
    fn is_due(&self, now_ms: i64) -> bool {
        now_ms.saturating_sub(self.created_at) >= self.timeout_ms as i64
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub host: HostId,
    pub surface: Surface,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    pub status: SessionStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingPrompt>,
    pub started_at: i64,
    pub last_event_at: i64,
    #[serde(default)]
    pub ended: bool,
}

impl Session {
    fn expire_prompt(&mut self) {
        self.pending = None;
        self.status = SessionStatus::Working;
        self.activity = Some("请求已超时".to_string());
        self.message = Some("等待超时".to_string());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PetMood {
    Idle,
    Working,
    Waiting,
    Celebrating,
    Failed,
}

impl PetMood {
    /// Codex pet animation row name.
    pub fn animation(&self) -> &'static str {
        match self {
            PetMood::Idle => "idle",
            PetMood::Working => "running",
            PetMood::Waiting => "waiting",
            PetMood::Celebrating => "jumping",
            PetMood::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PetView {
    pub mood: PetMood,
    pub animation: String,
    pub bubble: Option<String>,
    pub host: Option<HostId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityItem {
    pub id: String,
    pub ts: i64,
    pub host: HostId,
    pub session_id: String,
    pub kind: EventKind,
    pub text: String,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub revision: u64,
    pub sessions: Vec<Session>,
    pub active_session_id: Option<String>,
    pub recent: Vec<ActivityItem>,
    pub pet: PetView,
    #[serde(default)]
    pub unread: u32,
    pub generated_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ApplyOutcome {
    Applied,
    Duplicate,
}

#[derive(Debug, Clone)]
struct Celebration {
    host: HostId,
    session_id: String,
    until: i64,
    message: Option<String>,
}

impl Celebration {
    fn belongs_to(&self, session: &Session) -> bool {
        self.host == session.host && self.session_id == session.id
    }
}

#[derive(Debug, Clone)]
pub struct CoreState {
    sessions: HashMap<String, Session>,
    recent: VecDeque<ActivityItem>,
    seen: HashSet<String>,
    seen_order: VecDeque<String>,
    revision: u64,
    celebration: Option<Celebration>,
    unread: u32,
}

impl Default for CoreState {
    fn default() -> Self {
        Self::new()
    }
}

impl CoreState {
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
            recent: VecDeque::new(),
            seen: HashSet::new(),
            seen_order: VecDeque::new(),
            revision: 0,
            celebration: None,
            unread: 0,
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_duplicate(&self, id: &str) -> bool {
        self.seen.contains(id)
    }

    /// Apply one event. Returns `Duplicate` when the id was already seen.
    pub fn apply(&mut self, event: NormalizedEvent, now_ms: i64) -> ApplyOutcome {
        self.apply_tracking_prompt(event, now_ms).0
    }

    /// Apply one event and return the id of any prompt it replaces or clears.
    pub fn apply_tracking_prompt(
        &mut self,
        event: NormalizedEvent,
        now_ms: i64,
    ) -> (ApplyOutcome, Option<String>) {
        if self.seen.contains(&event.id) {
            return (ApplyOutcome::Duplicate, None);
        }
        self.remember(&event.id);

        let key = session_key(&event);
        let is_new = !self.sessions.contains_key(&key);
        if is_new {
            self.sessions.insert(
                key.clone(),
                Session {
                    id: event.session_id.clone(),
                    host: event.host,
                    surface: event.surface,
                    title: event.title.clone(),
                    cwd: event.cwd.clone(),
                    status: SessionStatus::Idle,
                    activity: None,
                    progress: None,
                    message: None,
                    pending: None,
                    started_at: now_ms,
                    last_event_at: now_ms,
                    ended: false,
                },
            );
        }

        let previous_status = if is_new {
            None
        } else {
            self.sessions.get(&key).map(|s| s.status)
        };
        let summary = self.summarize(&event);
        let pending = self.build_pending(&event, now_ms);
        let session = self.sessions.get_mut(&key).expect("session inserted above");
        let previous_prompt = session.pending.as_ref().map(|p| p.event_id.clone());

        if let Some(title) = event.title.clone() {
            session.title = Some(title);
        }
        if let Some(cwd) = event.cwd.clone() {
            session.cwd = Some(cwd);
        }
        session.last_event_at = now_ms;
        if event.surface != Surface::Cli || session.surface == Surface::Cli {
            session.surface = event.surface;
        }

        match event.kind {
            EventKind::SessionStarted => {
                session.ended = false;
                session.status = SessionStatus::Idle;
                session.activity = None;
                session.progress = None;
                session.pending = None;
                session.message = summary.clone();
            }
            EventKind::SessionEnded => {
                session.ended = true;
                session.status = SessionStatus::Ended;
                session.pending = None;
                session.activity = None;
                session.message = summary.clone();
            }
            EventKind::PromptSubmitted => {
                session.ended = false;
                session.status = SessionStatus::Working;
                session.pending = None;
                session.activity = None;
                session.progress = Some(0.0);
                session.message = summary.clone();
            }
            EventKind::ActivityStarted => {
                if !session.ended {
                    session.status = SessionStatus::Working;
                    session.pending = None;
                }
                session.activity = summary.clone();
                session.message = summary.clone();
            }
            EventKind::ActivityFinished => {
                if matches!(session.status, SessionStatus::Working) {
                    session.activity = None;
                }
                session.message = summary.clone().or_else(|| session.message.clone());
            }
            EventKind::ProgressUpdated => {
                if let Some(p) = f(&event.payload, "progress") {
                    let p = if p > 1.0 { p / 100.0 } else { p };
                    session.progress = Some(p.clamp(0.0, 1.0) as f32);
                }
                if !session.ended && !session.status.is_waiting() {
                    session.status = SessionStatus::Working;
                }
                if let Some(label) = summary.clone() {
                    session.activity = Some(label);
                }
            }
            EventKind::QuestionRequested => {
                if let Some(p) = pending {
                    session.pending = Some(p);
                    session.status = SessionStatus::WaitingInput;
                    session.message = Some("等待你的回答".to_string());
                    self.unread = self.unread.saturating_add(1);
                }
            }
            EventKind::PermissionRequested => {
                if let Some(p) = pending {
                    session.pending = Some(p);
                    session.status = SessionStatus::WaitingPermission;
                    session.message = Some("等待你的授权".to_string());
                    self.unread = self.unread.saturating_add(1);
                }
            }
            EventKind::TurnCompleted => {
                session.pending = None;
                session.activity = None;
                session.progress = Some(1.0);
                session.status = SessionStatus::Idle;
                session.message = summary.clone();
                if !session.ended {
                    self.celebration = Some(Celebration {
                        host: session.host,
                        session_id: session.id.clone(),
                        until: now_ms.saturating_add(CELEBRATION_MS),
                        message: summary.clone(),
                    });
                }
                if previous_status != Some(SessionStatus::Idle) {
                    self.unread = self.unread.saturating_add(1);
                }
            }
            EventKind::TurnFailed => {
                session.pending = None;
                session.activity = None;
                session.status = SessionStatus::Failed;
                session.message = summary.clone().or(Some("任务失败".to_string()));
                self.unread = self.unread.saturating_add(1);
            }
            EventKind::Notice => {
                session.message = summary.clone();
            }
            EventKind::Heartbeat => {}
        }

        if (session.ended
            || session.status != SessionStatus::Idle
            || event.kind == EventKind::SessionStarted)
            && self
                .celebration
                .as_ref()
                .is_some_and(|celebration| celebration.belongs_to(session))
        {
            self.celebration = None;
        }

        let current_prompt = session.pending.as_ref().map(|p| p.event_id.as_str());
        let removed_prompt = previous_prompt.filter(|id| Some(id.as_str()) != current_prompt);
        if event.kind != EventKind::Heartbeat {
            let text = summary
                .clone()
                .unwrap_or_else(|| default_activity_text(&event.kind));
            self.recent.push_back(ActivityItem {
                id: event.id.clone(),
                ts: event.ts,
                host: event.host,
                session_id: event.session_id.clone(),
                kind: event.kind,
                text,
                title: event.title.clone(),
            });
            while self.recent.len() > RECENT_LIMIT {
                self.recent.pop_front();
            }
        }

        self.revision += 1;
        (ApplyOutcome::Applied, removed_prompt)
    }

    /// Resolve a pending prompt. Returns true when something was answered.
    pub fn answer(&mut self, event_id: &str, answer: Value, now_ms: i64) -> bool {
        let mut answered = false;
        let mut expired = false;
        for session in self.sessions.values_mut() {
            let Some(prompt) = session.pending.as_ref().filter(|p| p.event_id == event_id) else {
                continue;
            };
            if prompt.is_due(now_ms) {
                session.expire_prompt();
                expired = true;
                continue;
            }
            let kind = prompt.kind;
            session.pending = None;
            session.status = SessionStatus::Working;
            session.activity = Some(if kind == EventKind::PermissionRequested {
                "已授权，继续执行".to_string()
            } else {
                "已回答，继续执行".to_string()
            });
            session.message = Some(truncate(&answer.to_string(), 200));
            session.last_event_at = now_ms;
            answered = true;
        }
        if answered || expired {
            self.revision += 1;
        }
        answered
    }

    /// The HTTP waiter's monotonic deadline elapsed; clear only its own prompt.
    pub fn expire_prompt(&mut self, event_id: &str) -> bool {
        let mut changed = false;
        for session in self.sessions.values_mut() {
            if session
                .pending
                .as_ref()
                .is_some_and(|p| p.event_id == event_id)
            {
                session.expire_prompt();
                changed = true;
            }
        }
        if changed {
            self.revision += 1;
        }
        changed
    }

    /// Expire timed-out prompts and drop stale ended sessions.
    pub fn prune(&mut self, now_ms: i64) -> bool {
        let mut changed = false;
        for session in self.sessions.values_mut() {
            let expired = session.pending.as_ref().is_some_and(|p| p.is_due(now_ms));
            if expired {
                session.expire_prompt();
                changed = true;
            }
        }
        let before = self.sessions.len();
        self.sessions
            .retain(|_, s| !(s.ended && now_ms.saturating_sub(s.last_event_at) > SESSION_STALE_MS));
        if self.sessions.len() != before {
            changed = true;
        }
        if changed {
            self.revision += 1;
        }
        changed
    }

    pub fn active_session(&self) -> Option<&Session> {
        self.sessions.values().min_by(|a, b| compare_sessions(a, b))
    }

    pub fn snapshot(&self, now_ms: i64) -> AppSnapshot {
        let mut sessions: Vec<Session> = self.sessions.values().cloned().collect();
        sessions.sort_by(compare_sessions);
        let active = sessions.first();
        let active_session_id = active.map(|s| s.id.clone());

        let pet = self.pet_view(active, now_ms);
        AppSnapshot {
            revision: self.revision,
            sessions,
            active_session_id,
            recent: self.recent.iter().cloned().collect(),
            pet,
            unread: self.unread,
            generated_at: now_ms,
        }
    }

    pub fn mark_read(&mut self) {
        if self.unread != 0 {
            self.unread = 0;
            self.revision += 1;
        }
    }

    fn pet_view(&self, active: Option<&Session>, now_ms: i64) -> PetView {
        if let Some(session) = active {
            if let Some(pending) = &session.pending {
                return PetView {
                    mood: PetMood::Waiting,
                    animation: PetMood::Waiting.animation().to_string(),
                    bubble: Some(pending.title.clone()),
                    host: Some(session.host),
                };
            }
            if session.status == SessionStatus::Failed {
                return PetView {
                    mood: PetMood::Failed,
                    animation: PetMood::Failed.animation().to_string(),
                    bubble: session.message.clone(),
                    host: Some(session.host),
                };
            }
            if session.status == SessionStatus::Working {
                return PetView {
                    mood: PetMood::Working,
                    animation: PetMood::Working.animation().to_string(),
                    bubble: session.activity.clone().or_else(|| session.message.clone()),
                    host: Some(session.host),
                };
            }
            if let Some(celebration) = self.celebration.as_ref().filter(|celebration| {
                !session.ended
                    && session.status == SessionStatus::Idle
                    && celebration.until > now_ms
                    && celebration.belongs_to(session)
            }) {
                return PetView {
                    mood: PetMood::Celebrating,
                    animation: PetMood::Celebrating.animation().to_string(),
                    bubble: celebration.message.clone().or(Some("完成啦！".to_string())),
                    host: Some(celebration.host),
                };
            }
            return PetView {
                mood: PetMood::Idle,
                animation: PetMood::Idle.animation().to_string(),
                bubble: None,
                host: Some(session.host),
            };
        }
        PetView {
            mood: PetMood::Idle,
            animation: PetMood::Idle.animation().to_string(),
            bubble: None,
            host: None,
        }
    }

    fn summarize(&self, event: &NormalizedEvent) -> Option<String> {
        let p = &event.payload;
        let candidate = match event.kind {
            EventKind::QuestionRequested => s(p, "question").or_else(|| s(p, "message")),
            EventKind::PermissionRequested => s(p, "question")
                .or_else(|| s(p, "message"))
                .or_else(|| s(p, "tool"))
                .or_else(|| s(p, "action")),
            EventKind::ActivityStarted | EventKind::ActivityFinished => s(p, "label")
                .or_else(|| s(p, "tool"))
                .or_else(|| s(p, "message")),
            EventKind::ProgressUpdated => s(p, "label").or_else(|| s(p, "message")),
            _ => s(p, "message")
                .or_else(|| s(p, "summary"))
                .or_else(|| s(p, "label")),
        };
        candidate.or_else(|| event.title.clone())
    }

    fn build_pending(&self, event: &NormalizedEvent, now_ms: i64) -> Option<PendingPrompt> {
        match event.kind {
            EventKind::QuestionRequested | EventKind::PermissionRequested => {}
            _ => return None,
        }
        let p = &event.payload;
        let is_question = event.kind == EventKind::QuestionRequested;
        let question = s(p, "question")
            .or_else(|| s(p, "message"))
            .or_else(|| s(p, "tool"))
            .or_else(|| s(p, "action"))
            .or_else(|| event.title.clone())
            .unwrap_or_else(|| {
                if is_question {
                    "需要你的回答".to_string()
                } else {
                    "请求你的授权".to_string()
                }
            });
        let title = event.title.clone().unwrap_or_else(|| {
            if is_question {
                "需要你的回答".to_string()
            } else {
                "请求权限".to_string()
            }
        });

        let mut options: Vec<PromptOption> = Vec::new();
        if let Some(arr) = p.get("options").and_then(Value::as_array) {
            for item in arr.iter().take(12) {
                match item {
                    Value::String(label) => options.push(PromptOption {
                        label: truncate(label, 120),
                        description: None,
                        value: None,
                    }),
                    Value::Object(_) => {
                        let label = s(item, "label")
                            .or_else(|| s(item, "text"))
                            .or_else(|| s(item, "value"));
                        if let Some(label) = label {
                            options.push(PromptOption {
                                label,
                                description: s(item, "description"),
                                value: s(item, "value"),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        if options.is_empty() && !is_question {
            options = vec![
                PromptOption {
                    label: "允许".to_string(),
                    description: None,
                    value: Some("allow".to_string()),
                },
                PromptOption {
                    label: "拒绝".to_string(),
                    description: None,
                    value: Some("deny".to_string()),
                },
            ];
        }

        Some(PendingPrompt {
            event_id: event.id.clone(),
            kind: event.kind,
            title,
            question,
            options,
            multi_select: p
                .get("multiSelect")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            allow_other: p
                .get("allowOther")
                .and_then(Value::as_bool)
                .unwrap_or(is_question),
            created_at: now_ms,
            timeout_ms: event.reply_timeout_ms(),
            host: event.host,
            session_id: event.session_id.clone(),
        })
    }

    fn remember(&mut self, id: &str) {
        if self.seen.insert(id.to_string()) {
            self.seen_order.push_back(id.to_string());
            while self.seen_order.len() > SEEN_LIMIT {
                if let Some(old) = self.seen_order.pop_front() {
                    self.seen.remove(&old);
                }
            }
        }
    }
}

fn session_key(event: &NormalizedEvent) -> String {
    format!("{}::{}", event.host.as_str(), event.session_id)
}

fn compare_sessions(a: &Session, b: &Session) -> std::cmp::Ordering {
    active_rank(b)
        .cmp(&active_rank(a))
        .then_with(|| b.last_event_at.cmp(&a.last_event_at))
        .then_with(|| a.host.as_str().cmp(b.host.as_str()))
        .then_with(|| a.id.cmp(&b.id))
}

fn active_rank(session: &Session) -> u8 {
    if session.ended {
        return 0;
    }
    match session.status {
        SessionStatus::WaitingPermission => 6,
        SessionStatus::WaitingInput => 5,
        SessionStatus::Failed => 4,
        SessionStatus::Working => 3,
        SessionStatus::Idle => 2,
        SessionStatus::Ended => 0,
    }
}

fn default_activity_text(kind: &EventKind) -> String {
    match kind {
        EventKind::SessionStarted => "会话开始",
        EventKind::SessionEnded => "会话结束",
        EventKind::PromptSubmitted => "收到新任务",
        EventKind::ActivityStarted => "开始处理",
        EventKind::ActivityFinished => "完成一步",
        EventKind::PermissionRequested => "请求权限",
        EventKind::QuestionRequested => "需要你的回答",
        EventKind::ProgressUpdated => "进行中",
        EventKind::TurnCompleted => "任务完成",
        EventKind::TurnFailed => "任务失败",
        EventKind::Notice => "提示",
        EventKind::Heartbeat => "心跳",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(id: &str, kind: EventKind, payload: Value) -> NormalizedEvent {
        NormalizedEvent {
            v: 1,
            id: id.to_string(),
            ts: 1_700_000_000_000,
            host: HostId::Codex,
            surface: Surface::Cli,
            session_id: "s1".to_string(),
            cwd: Some("/tmp/project".to_string()),
            title: None,
            kind,
            payload,
            reply: None,
        }
    }

    #[test]
    fn lifecycle_working_then_idle() {
        let mut core = CoreState::new();
        core.apply(ev("1", EventKind::SessionStarted, json!({})), 1_000);
        core.apply(
            ev(
                "2",
                EventKind::PromptSubmitted,
                json!({"message": "修复登录"}),
            ),
            1_100,
        );
        core.apply(
            ev(
                "3",
                EventKind::ActivityStarted,
                json!({"tool": "shell", "label": "运行测试"}),
            ),
            1_200,
        );
        let snap = core.snapshot(1_300);
        assert_eq!(snap.sessions.len(), 1);
        let s = &snap.sessions[0];
        assert_eq!(s.status, SessionStatus::Working);
        assert_eq!(s.activity.as_deref(), Some("运行测试"));
        assert_eq!(snap.pet.mood, PetMood::Working);

        core.apply(
            ev("4", EventKind::TurnCompleted, json!({"message": "已修复"})),
            1_400,
        );
        let snap = core.snapshot(1_500);
        assert_eq!(snap.sessions[0].status, SessionStatus::Idle);
        assert_eq!(snap.pet.mood, PetMood::Celebrating);
        let later = core.snapshot(1_400 + CELEBRATION_MS + 1);
        assert_eq!(later.pet.mood, PetMood::Idle);
    }

    #[test]
    fn duplicate_ids_are_ignored() {
        let mut core = CoreState::new();
        assert_eq!(
            core.apply(ev("a", EventKind::SessionStarted, json!({})), 1_000),
            ApplyOutcome::Applied
        );
        assert_eq!(
            core.apply(ev("a", EventKind::SessionStarted, json!({})), 1_100),
            ApplyOutcome::Duplicate
        );
        assert_eq!(core.revision(), 1);
    }

    #[test]
    fn question_waits_and_answer_resumes() {
        let mut core = CoreState::new();
        core.apply(ev("q0", EventKind::SessionStarted, json!({})), 1_000);
        core.apply(
            ev(
                "q1",
                EventKind::QuestionRequested,
                json!({
                    "question": "用哪个包管理器？",
                    "options": [{"label": "pnpm", "description": "推荐"}, "npm"]
                }),
            ),
            1_100,
        );
        let snap = core.snapshot(1_200);
        let s = &snap.sessions[0];
        assert_eq!(s.status, SessionStatus::WaitingInput);
        let pending = s.pending.as_ref().expect("pending");
        assert_eq!(pending.question, "用哪个包管理器？");
        assert_eq!(pending.options.len(), 2);
        assert_eq!(pending.options[0].label, "pnpm");
        assert_eq!(snap.pet.mood, PetMood::Waiting);
        assert_eq!(snap.unread, 1);

        assert!(core.answer("q1", json!({"answer": "pnpm"}), 1_300));
        let snap = core.snapshot(1_400);
        assert_eq!(snap.sessions[0].status, SessionStatus::Working);
        assert!(snap.sessions[0].pending.is_none());
        assert!(!core.answer("q1", json!({"answer": "npm"}), 1_500));
    }

    #[test]
    fn permission_defaults_to_allow_deny() {
        let mut core = CoreState::new();
        core.apply(
            ev(
                "p1",
                EventKind::PermissionRequested,
                json!({"tool": "bash"}),
            ),
            1_000,
        );
        let snap = core.snapshot(1_000);
        let pending = snap.sessions[0].pending.as_ref().unwrap();
        assert_eq!(snap.sessions[0].status, SessionStatus::WaitingPermission);
        assert_eq!(pending.question, "bash");
        assert_eq!(pending.options.len(), 2);
        assert_eq!(pending.options[0].value.as_deref(), Some("allow"));
    }

    #[test]
    fn pending_times_out() {
        let mut core = CoreState::new();
        let mut e = ev(
            "p2",
            EventKind::QuestionRequested,
            json!({"question": "继续？"}),
        );
        e.reply = Some(ReplySpec {
            timeout_ms: 1_000,
            blocking: true,
        });
        core.apply(e, 1_000);
        assert!(!core.prune(1_999));
        assert!(core.prune(2_000));
        let snap = core.snapshot(2_000);
        assert_eq!(snap.sessions[0].status, SessionStatus::Working);
        assert!(snap.sessions[0].pending.is_none());
    }

    #[test]
    fn effective_timeout_is_clamped_for_visible_prompts() {
        let mut e = ev("clamped", EventKind::QuestionRequested, json!({}));
        assert_eq!(e.reply_timeout_ms(), DEFAULT_REPLY_TIMEOUT_MS);
        for (requested, expected) in [(0, 1_000), (50_000, 50_000), (u64::MAX, 600_000)] {
            let mut core = CoreState::new();
            e.reply = Some(ReplySpec {
                timeout_ms: requested,
                blocking: true,
            });
            assert_eq!(e.reply_timeout_ms(), expected);
            core.apply(e.clone(), 1_000);
            let snapshot = core.snapshot(1_000);
            assert_eq!(
                snapshot.sessions[0].pending.as_ref().unwrap().timeout_ms,
                expected
            );
            let deadline = 1_000 + expected as i64;
            assert!(!core.prune(deadline - 1));
            assert!(core.prune(deadline));
        }
    }

    #[test]
    fn late_answer_is_rejected_without_waiting_for_prune() {
        let mut core = CoreState::new();
        let mut e = ev("expired", EventKind::PermissionRequested, json!({}));
        e.reply = Some(ReplySpec {
            timeout_ms: 1_000,
            blocking: true,
        });
        core.apply(e, 4_000);
        assert!(!core.answer("expired", json!({"value": "allow"}), 5_000));
        let snapshot = core.snapshot(5_000);
        assert_eq!(snapshot.revision, 2);
        assert!(snapshot.sessions[0].pending.is_none());
        assert_eq!(snapshot.sessions[0].message.as_deref(), Some("等待超时"));
    }

    #[test]
    fn expiring_a_waiter_never_clears_its_replacement() {
        let mut core = CoreState::new();
        core.apply(ev("first", EventKind::QuestionRequested, json!({})), 1_000);
        core.apply(ev("second", EventKind::QuestionRequested, json!({})), 1_100);
        assert!(!core.expire_prompt("first"));
        assert_eq!(core.revision(), 2);
        assert_eq!(
            core.snapshot(1_100).sessions[0]
                .pending
                .as_ref()
                .unwrap()
                .event_id,
            "second"
        );
        assert!(core.expire_prompt("second"));
        assert_eq!(core.revision(), 3);
        assert!(!core.expire_prompt("second"));
    }

    #[test]
    fn failed_and_ended_states() {
        let mut core = CoreState::new();
        core.apply(ev("f1", EventKind::SessionStarted, json!({})), 1_000);
        core.apply(
            ev("f2", EventKind::TurnFailed, json!({"message": "命令失败"})),
            1_100,
        );
        let snap = core.snapshot(1_200);
        assert_eq!(snap.sessions[0].status, SessionStatus::Failed);
        assert_eq!(snap.pet.mood, PetMood::Failed);
        core.apply(ev("f3", EventKind::SessionEnded, json!({})), 1_300);
        let snap = core.snapshot(1_400);
        assert_eq!(snap.sessions[0].status, SessionStatus::Ended);
        assert_eq!(snap.sessions[0].id, "s1");
    }

    #[test]
    fn waiting_sessions_win_active_slot() {
        let mut core = CoreState::new();
        core.apply(ev("a1", EventKind::PromptSubmitted, json!({})), 1_000);
        let mut q = ev(
            "a2",
            EventKind::QuestionRequested,
            json!({"question": "选一个"}),
        );
        q.session_id = "s2".to_string();
        core.apply(q, 1_100);
        let snap = core.snapshot(1_200);
        assert_eq!(snap.active_session_id.as_deref(), Some("s2"));
        assert_eq!(snap.sessions.len(), 2);
    }

    #[test]
    fn completion_does_not_interrupt_another_hosts_work() {
        let mut core = CoreState::new();
        let mut working = ev("w1", EventKind::ActivityStarted, json!({"label": "索引中"}));
        working.host = HostId::ClaudeCode;
        core.apply(working, 1_000);
        // Both hosts use "s1". An id match alone must not assign Codex's completion to Claude.
        core.apply(
            ev("w2", EventKind::TurnCompleted, json!({"message": "已完成"})),
            1_100,
        );
        let snap = core.snapshot(1_100);
        assert_eq!(snap.sessions[0].host, HostId::ClaudeCode);
        assert_eq!(snap.pet.mood, PetMood::Working);
        assert_eq!(snap.pet.host, Some(HostId::ClaudeCode));
        assert_eq!(snap.pet.bubble.as_deref(), Some("索引中"));
    }

    #[test]
    fn celebration_keeps_the_completion_text_and_stops_on_session_end() {
        let mut core = CoreState::new();
        core.apply(
            ev(
                "c1",
                EventKind::TurnCompleted,
                json!({"message": "测试通过"}),
            ),
            1_000,
        );
        core.apply(
            ev("c2", EventKind::Notice, json!({"message": "非完成提示"})),
            1_100,
        );
        let snap = core.snapshot(1_100);
        assert_eq!(snap.pet.mood, PetMood::Celebrating);
        assert_eq!(snap.pet.host, Some(HostId::Codex));
        assert_eq!(snap.pet.bubble.as_deref(), Some("测试通过"));

        core.apply(ev("c3", EventKind::SessionEnded, json!({})), 1_200);
        assert_eq!(core.snapshot(1_200).pet.mood, PetMood::Idle);
        // A quick restart with the same id must not replay the previous session's completion.
        core.apply(ev("c4", EventKind::SessionStarted, json!({})), 1_300);
        assert_eq!(core.snapshot(1_300).pet.mood, PetMood::Idle);
    }

    #[test]
    fn same_millisecond_sessions_have_one_order_independent_of_arrival_order() {
        for reverse in [false, true] {
            let mut core = CoreState::new();
            let codex = ev(
                "t1",
                EventKind::ActivityStarted,
                json!({"label": "运行测试"}),
            );
            let mut claude = ev("t2", EventKind::ActivityStarted, json!({"label": "索引中"}));
            claude.host = HostId::ClaudeCode;
            let events = if reverse {
                [claude, codex]
            } else {
                [codex, claude]
            };
            for event in events {
                core.apply(event, 1_000);
            }
            let snap = core.snapshot(1_000);
            assert_eq!(snap.sessions[0].host, HostId::ClaudeCode);
            assert_eq!(core.active_session().unwrap().host, snap.sessions[0].host);
            assert_eq!(snap.pet.host, Some(snap.sessions[0].host));
        }
    }

    #[test]
    fn serde_roundtrip_and_defaults() {
        let raw = json!({
            "kind": "progress.updated",
            "sessionId": "s9",
            "host": "claude_code",
            "payload": {"progress": 42, "label": "写测试"}
        });
        let parsed: NormalizedEvent = serde_json::from_value(raw).unwrap();
        assert_eq!(parsed.v, 1);
        assert_eq!(parsed.host, HostId::ClaudeCode);
        assert_eq!(parsed.surface, Surface::Cli);
        let fixed = parsed.sanitized(1_000, || "gen".to_string());
        assert_eq!(fixed.id, "gen");
        assert_eq!(fixed.ts, 1_000);
        let mut core = CoreState::new();
        core.apply(fixed, 1_000);
        let snap = core.snapshot(1_100);
        assert_eq!(snap.sessions[0].progress, Some(0.42));
        assert_eq!(snap.sessions[0].status, SessionStatus::Working);
    }

    #[test]
    fn mark_read_clears_unread() {
        let mut core = CoreState::new();
        core.apply(ev("t1", EventKind::TurnCompleted, json!({})), 1_000);
        assert_eq!(core.snapshot(1_000).unread, 1);
        core.mark_read();
        assert_eq!(core.snapshot(1_000).unread, 0);
    }
}
