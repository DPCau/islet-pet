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
pub const DEFAULT_INTERACTION_TIMEOUT_MS: u64 = 30 * 60 * 1000;
pub const INTERACTION_RETENTION_MS: i64 = 15_000;
pub const MAX_INTERACTION_QUESTIONS: usize = 16;
pub const MAX_INTERACTION_OPTIONS: usize = 16;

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
    Gemini,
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
            HostId::Gemini => "Gemini CLI",
            HostId::Dsh => "DeepSeek Harness",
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
            HostId::Gemini => "gemini",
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
    #[serde(rename = "turn.cancelled")]
    TurnCancelled,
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
            EventKind::TurnCancelled => "turn.cancelled",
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub title_generated: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub question_generated: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub options_generated: bool,
    pub event_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_app: Option<String>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionKind {
    Question,
    Permission,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionState {
    Pending,
    Answered,
    Confirmed,
    Cancelled,
    Expired,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractionOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractionQuestion {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default)]
    pub options: Vec<InteractionOption>,
    #[serde(default)]
    pub multi_select: bool,
    #[serde(default)]
    pub allow_other: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractionPermission {
    pub tool_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// A host-created interactive request. Question requests carry original
/// question and option labels; permission requests carry only display context.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractionRequest {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub host: HostId,
    #[serde(default)]
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub kind: InteractionKind,
    #[serde(default)]
    pub questions: Vec<InteractionQuestion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<InteractionPermission>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_in_ms: Option<u64>,
}

impl InteractionRequest {
    /// Reject lossy or ambiguous input. Labels are never trimmed or truncated:
    /// the host adapter must receive back the exact labels it supplied.
    pub fn normalized(mut self, fallback_id: impl FnOnce() -> String) -> Result<Self, String> {
        if self.id.trim().is_empty() {
            self.id = fallback_id();
        }
        if !valid_interaction_id(&self.id) {
            return Err("invalid interaction id".to_string());
        }
        if self.session_id.trim().is_empty()
            || self.session_id.chars().count() > 200
            || self.session_id.chars().any(char::is_control)
        {
            return Err("invalid sessionId".to_string());
        }
        if let Some(title) = self.title.take() {
            let title = title.trim();
            if !title.is_empty() {
                self.title = Some(truncate(title, 160));
            }
        }
        self.expires_in_ms = Some(
            self.expires_in_ms
                .unwrap_or(DEFAULT_INTERACTION_TIMEOUT_MS)
                .clamp(1_000, 60 * 60 * 1000),
        );

        match self.kind {
            InteractionKind::Question => {
                if self.permission.is_some() {
                    return Err("question interaction cannot include permission".to_string());
                }
                if self.questions.is_empty() || self.questions.len() > MAX_INTERACTION_QUESTIONS {
                    return Err(format!(
                        "questions must contain 1 to {MAX_INTERACTION_QUESTIONS} items"
                    ));
                }
                let mut ids = HashSet::new();
                for question in &mut self.questions {
                    if question.id.trim().is_empty()
                        || question.id.chars().count() > 128
                        || question.id.chars().any(char::is_control)
                        || !ids.insert(question.id.clone())
                    {
                        return Err("question ids must be unique non-empty strings".to_string());
                    }
                    if question.question.trim().is_empty()
                        || question.question.chars().count() > 2_000
                    {
                        return Err("question text is required and bounded".to_string());
                    }
                    if let Some(header) = question.header.take() {
                        let header = header.trim();
                        if !header.is_empty() {
                            if header.chars().count() > 120 {
                                return Err("question header is too long".to_string());
                            }
                            question.header = Some(header.to_string());
                        }
                    }
                    if let Some(detail) = question.detail.take() {
                        let detail = detail.trim();
                        if !detail.is_empty() {
                            if detail.chars().count() > 12_000 {
                                return Err("question detail is too long".to_string());
                            }
                            question.detail = Some(detail.to_string());
                        }
                    }
                    if question.options.len() > MAX_INTERACTION_OPTIONS {
                        return Err(format!(
                            "a question may contain at most {MAX_INTERACTION_OPTIONS} options"
                        ));
                    }
                    let mut labels = HashSet::new();
                    for option in &mut question.options {
                        if option.label.trim().is_empty()
                            || option.label.chars().count() > 160
                            || !labels.insert(option.label.clone())
                        {
                            return Err("option labels must be unique and bounded".to_string());
                        }
                        if let Some(description) = option.description.take() {
                            let description = description.trim();
                            if !description.is_empty() {
                                if description.chars().count() > 800 {
                                    return Err("option description is too long".to_string());
                                }
                                option.description = Some(description.to_string());
                            }
                        }
                    }
                }
            }
            InteractionKind::Permission => {
                if !self.questions.is_empty() {
                    return Err("permission interaction cannot include questions".to_string());
                }
                let Some(mut permission) = self.permission.take() else {
                    return Err("permission details are required".to_string());
                };
                permission.tool_name = permission.tool_name.trim().to_string();
                if permission.tool_name.is_empty()
                    || permission.tool_name.chars().count() > 160
                    || permission.tool_name.chars().any(char::is_control)
                {
                    return Err("toolName is required and bounded".to_string());
                }
                permission.reason = permission
                    .reason
                    .take()
                    .map(|reason| truncate(reason.trim(), 1_000))
                    .filter(|reason| !reason.is_empty());
                self.permission = Some(permission);
            }
        }
        Ok(self)
    }
}

fn valid_interaction_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.:".contains(&byte))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InteractionAnswerItem {
    pub id: String,
    #[serde(default)]
    pub selected: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InteractionDecision {
    AllowOnce,
    Reject,
}

/// The single answer body for both interaction kinds. The kind selects which
/// half is valid; a request never receives both.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InteractionAnswer {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<InteractionAnswerItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<InteractionDecision>,
}

impl InteractionAnswer {
    /// Validate against one request without changing labels or silently
    /// inventing a skip. Empty selection is the host's explicit skip shape.
    fn normalized_for(&self, interaction: &Interaction) -> Result<Self, String> {
        match interaction.kind {
            InteractionKind::Question => {
                if self.decision.is_some() {
                    return Err("question interaction expects answers, not a decision".to_string());
                }
                if self.answers.len() != interaction.questions.len() {
                    return Err("each question must be answered exactly once".to_string());
                }
                let mut by_id: HashMap<&str, &InteractionAnswerItem> = HashMap::new();
                for answer in &self.answers {
                    if by_id.insert(answer.id.as_str(), answer).is_some() {
                        return Err("each question must be answered exactly once".to_string());
                    }
                }
                let mut normalized = Vec::with_capacity(interaction.questions.len());
                for question in &interaction.questions {
                    let Some(answer) = by_id.get(question.id.as_str()) else {
                        return Err(
                            "every answer must name one of the supplied questions".to_string()
                        );
                    };
                    let mut selected = Vec::with_capacity(answer.selected.len());
                    for label in &answer.selected {
                        if !question.options.iter().any(|option| &option.label == label) {
                            return Err(
                                "selected labels must exactly match supplied options".to_string()
                            );
                        }
                        if selected.contains(label) {
                            return Err("selected labels must not repeat".to_string());
                        }
                        selected.push(label.clone());
                    }
                    if !question.multi_select && selected.len() > 1 {
                        return Err("single-select question received multiple labels".to_string());
                    }
                    let custom = answer
                        .custom
                        .as_ref()
                        .map(|custom| custom.trim().to_string())
                        .filter(|custom| !custom.is_empty());
                    if custom.is_some() && !question.allow_other {
                        return Err("this question does not accept a custom answer".to_string());
                    }
                    if let Some(custom) = &custom {
                        if custom.chars().count() > 4_000 {
                            return Err("custom answer is too long".to_string());
                        }
                    }
                    if !question.multi_select && custom.is_some() && !selected.is_empty() {
                        return Err(
                            "single-select custom answer cannot be combined with a label"
                                .to_string(),
                        );
                    }
                    if interaction.source.is_some() && selected.is_empty() && custom.is_none() {
                        return Err("this adapter requires an explicit answer".into());
                    }
                    normalized.push(InteractionAnswerItem {
                        id: question.id.clone(),
                        selected,
                        custom,
                    });
                }
                Ok(InteractionAnswer {
                    answers: normalized,
                    decision: None,
                })
            }
            InteractionKind::Permission => {
                if !self.answers.is_empty() || self.decision.is_none() {
                    return Err(
                        "permission interaction expects one allow-once or reject decision"
                            .to_string(),
                    );
                }
                Ok(self.clone())
            }
        }
    }
}

/// Adapter ownership is assigned by ingress, never by the host-supplied body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InteractionSource {
    Hook,
    CodexAppServer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Interaction {
    #[serde(skip)]
    pub source: Option<InteractionSource>,
    pub id: String,
    pub host: HostId,
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub kind: InteractionKind,
    #[serde(default)]
    pub questions: Vec<InteractionQuestion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<InteractionPermission>,
    pub state: InteractionState,
    pub created_at: i64,
    pub expires_at: i64,
    /// Delivered to the host adapter through the waiter, never through the
    /// window snapshot. Free text must not leak into activity history.
    #[serde(skip)]
    pub answer: Option<InteractionAnswer>,
    #[serde(skip)]
    pub closed_at: Option<i64>,
}

impl Interaction {
    fn same_request(&self, other: &InteractionRequest) -> bool {
        other.id == self.id
            && other.host == self.host
            && other.session_id == self.session_id
            && other.title == self.title
            && other.kind == self.kind
            && other.questions == self.questions
            && other.permission == self.permission
    }

    fn is_expirable(&self) -> bool {
        matches!(
            self.state,
            InteractionState::Pending | InteractionState::Answered
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum InteractionCreate {
    Created,
    Existing,
    Conflict,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InteractionUpdate {
    Updated,
    Unchanged,
    NotFound,
    Invalid(String),
    Conflict(InteractionState),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractionAck {
    pub delivered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub activity_generated: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub message_generated: bool,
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
        self.activity_generated = true;
        self.message_generated = true;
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bubble_generated: bool,
    pub mood: PetMood,
    pub animation: String,
    pub bubble: Option<String>,
    pub host: Option<HostId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityItem {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text_generated: bool,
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
    #[serde(default)]
    pub interactions: Vec<Interaction>,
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
    interactions: HashMap<String, Interaction>,
    recent: VecDeque<ActivityItem>,
    seen: HashSet<String>,
    seen_order: VecDeque<String>,
    revision: u64,
    celebration: Option<Celebration>,
    unread: HashMap<String, u32>,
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
            interactions: HashMap::new(),
            recent: VecDeque::new(),
            seen: HashSet::new(),
            seen_order: VecDeque::new(),
            revision: 0,
            celebration: None,
            unread: HashMap::new(),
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
                    activity_generated: false,
                    progress: None,
                    message: None,
                    message_generated: false,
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
                session.activity_generated = false;
                session.activity = None;
                session.progress = None;
                session.pending = None;
                session.message_generated = false;
                session.message = summary.clone();
            }
            EventKind::SessionEnded => {
                session.ended = true;
                session.status = SessionStatus::Ended;
                session.pending = None;
                session.activity_generated = false;
                session.activity = None;
                session.message_generated = false;
                session.message = summary.clone();
            }
            EventKind::PromptSubmitted => {
                session.ended = false;
                session.status = SessionStatus::Working;
                session.pending = None;
                session.activity_generated = false;
                session.activity = None;
                session.progress = Some(0.0);
                session.message_generated = false;
                session.message = summary.clone();
            }
            EventKind::ActivityStarted => {
                if !session.ended {
                    session.status = SessionStatus::Working;
                    session.pending = None;
                }
                session.activity_generated = false;
                session.activity = summary.clone();
                session.message_generated = false;
                session.message = summary.clone();
            }
            EventKind::ActivityFinished => {
                if matches!(session.status, SessionStatus::Working) {
                    session.activity_generated = false;
                    session.activity = None;
                }
                if summary.is_some() {
                    session.message_generated = false;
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
                    session.activity_generated = false;
                    session.activity = Some(label);
                }
            }
            EventKind::QuestionRequested => {
                if let Some(p) = pending {
                    session.pending = Some(p);
                    session.status = SessionStatus::WaitingInput;
                    session.message_generated = true;
                    session.message = Some("等待你的回答".to_string());
                    let count = self.unread.entry(key.clone()).or_default();
                    *count = count.saturating_add(1);
                }
            }
            EventKind::PermissionRequested => {
                if let Some(p) = pending {
                    session.pending = Some(p);
                    session.status = SessionStatus::WaitingPermission;
                    session.message_generated = true;
                    session.message = Some("等待你的授权".to_string());
                    let count = self.unread.entry(key.clone()).or_default();
                    *count = count.saturating_add(1);
                }
            }
            EventKind::TurnCompleted => {
                session.pending = None;
                session.activity_generated = false;
                session.activity = None;
                session.progress = Some(1.0);
                session.status = SessionStatus::Idle;
                session.message_generated = false;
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
                    let count = self.unread.entry(key.clone()).or_default();
                    *count = count.saturating_add(1);
                }
            }
            EventKind::TurnCancelled => {
                session.pending = None;
                session.activity_generated = false;
                session.activity = None;
                session.progress = None;
                session.status = SessionStatus::Idle;
                session.message_generated = summary.is_none();
                session.message = summary.clone().or(Some("任务已中止".to_string()));
            }
            EventKind::TurnFailed => {
                session.pending = None;
                session.activity_generated = false;
                session.activity = None;
                session.status = SessionStatus::Failed;
                session.message_generated = summary.is_none();
                session.message = summary.clone().or(Some("任务失败".to_string()));
                let count = self.unread.entry(key).or_default();
                *count = count.saturating_add(1);
            }
            EventKind::Notice => {
                session.message_generated = false;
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
                text_generated: summary.is_none(),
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
            session.activity_generated = true;
            session.message_generated = false;
            session.activity = Some(if kind == EventKind::PermissionRequested {
                if answer.get("decision").and_then(Value::as_str) == Some("allow") {
                    "已提交本次授权".to_string()
                } else {
                    "已提交权限决定".to_string()
                }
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

    pub fn interaction(&self, id: &str) -> Option<&Interaction> {
        self.interactions.get(id)
    }

    /// Store a host-created request. A retry with the same id and payload is
    /// idempotent; reusing an id for a different request is rejected.
    pub fn create_interaction(
        &mut self,
        request: InteractionRequest,
        now_ms: i64,
    ) -> (InteractionCreate, Option<Interaction>) {
        self.create_from(request, None, now_ms)
    }

    pub fn create_from(
        &mut self,
        request: InteractionRequest,
        source: Option<InteractionSource>,
        now_ms: i64,
    ) -> (InteractionCreate, Option<Interaction>) {
        if let Some(existing) = self.interactions.get(&request.id) {
            let outcome = if existing.source == source && existing.same_request(&request) {
                InteractionCreate::Existing
            } else {
                InteractionCreate::Conflict
            };
            return (outcome, Some(existing.clone()));
        }
        let expires_in_ms = request
            .expires_in_ms
            .unwrap_or(DEFAULT_INTERACTION_TIMEOUT_MS)
            .clamp(1_000, 60 * 60 * 1000);
        let key = format!("{}::{}", request.host.as_str(), request.session_id);
        if let Some(session) = self.sessions.get_mut(&key) {
            if request.title.is_some() {
                session.title = request.title.clone();
            }
            session.last_event_at = now_ms;
        } else {
            self.sessions.insert(
                key.clone(),
                Session {
                    id: request.session_id.clone(),
                    host: request.host,
                    surface: Surface::Desktop,
                    title: request.title.clone(),
                    cwd: None,
                    status: SessionStatus::Idle,
                    activity: None,
                    activity_generated: false,
                    progress: None,
                    message: None,
                    message_generated: false,
                    pending: None,
                    started_at: now_ms,
                    last_event_at: now_ms,
                    ended: false,
                },
            );
        }
        let interaction = Interaction {
            source,
            id: request.id.clone(),
            host: request.host,
            session_id: request.session_id.clone(),
            title: request.title.clone(),
            kind: request.kind,
            questions: request.questions.clone(),
            permission: request.permission.clone(),
            state: InteractionState::Pending,
            created_at: now_ms,
            expires_at: now_ms.saturating_add(expires_in_ms as i64),
            answer: None,
            closed_at: None,
        };
        self.interactions
            .insert(request.id.clone(), interaction.clone());
        let count = self.unread.entry(key).or_default();
        *count = count.saturating_add(1);
        self.revision += 1;
        (InteractionCreate::Created, Some(interaction))
    }

    /// Accept one structured user answer. The answer is only visible to the
    /// waiter, not to snapshots or activity history.
    pub fn answer_interaction(
        &mut self,
        id: &str,
        answer: InteractionAnswer,
        now_ms: i64,
    ) -> InteractionUpdate {
        let Some(interaction) = self.interactions.get(id).cloned() else {
            return InteractionUpdate::NotFound;
        };
        if interaction.is_expirable() && now_ms >= interaction.expires_at {
            if let Some(current) = self.interactions.get_mut(id) {
                current.state = InteractionState::Expired;
                current.answer = None;
                current.closed_at = Some(now_ms);
            }
            self.revision += 1;
            return InteractionUpdate::Conflict(InteractionState::Expired);
        }
        let normalized = match answer.normalized_for(&interaction) {
            Ok(answer) => answer,
            Err(error) => return InteractionUpdate::Invalid(error),
        };
        match interaction.state {
            InteractionState::Pending => {
                if let Some(current) = self.interactions.get_mut(id) {
                    current.answer = Some(normalized);
                    current.state = InteractionState::Answered;
                }
                self.revision += 1;
                InteractionUpdate::Updated
            }
            InteractionState::Answered | InteractionState::Confirmed => {
                let Some(current) = self.interactions.get_mut(id) else {
                    return InteractionUpdate::NotFound;
                };
                if current.answer.as_ref() == Some(&normalized) {
                    InteractionUpdate::Unchanged
                } else {
                    InteractionUpdate::Conflict(interaction.state)
                }
            }
            state => InteractionUpdate::Conflict(state),
        }
    }

    /// Revoking one adapter must leave concurrent sessions on other transports alone.
    pub fn revoke_source(&mut self, host: HostId, source: InteractionSource, now_ms: i64) -> bool {
        let ids: Vec<_> = self
            .interactions
            .values()
            .filter(|item| item.host == host && item.source == Some(source) && item.is_expirable())
            .map(|item| item.id.clone())
            .collect();
        for id in &ids {
            self.cancel_interaction(id, now_ms);
        }
        !ids.is_empty()
    }

    /// Stop waiting and discard any not-yet-delivered answer.
    pub fn cancel_interaction(&mut self, id: &str, now_ms: i64) -> InteractionUpdate {
        let Some(current) = self.interactions.get_mut(id) else {
            return InteractionUpdate::NotFound;
        };
        match current.state {
            InteractionState::Pending | InteractionState::Answered => {
                current.state = InteractionState::Cancelled;
                current.answer = None;
                current.closed_at = Some(now_ms);
                self.revision += 1;
                InteractionUpdate::Updated
            }
            InteractionState::Cancelled | InteractionState::Expired => InteractionUpdate::Unchanged,
            state => InteractionUpdate::Conflict(state),
        }
    }

    /// Record whether the host adapter actually delivered the answer. This is
    /// only a delivery acknowledgement; it does not claim the tool executed.
    pub fn acknowledge_interaction(
        &mut self,
        id: &str,
        ack: InteractionAck,
        now_ms: i64,
    ) -> InteractionUpdate {
        let Some(current) = self.interactions.get_mut(id) else {
            return InteractionUpdate::NotFound;
        };
        match current.state {
            InteractionState::Answered => {
                current.state = if ack.delivered {
                    InteractionState::Confirmed
                } else {
                    InteractionState::Failed
                };
                current.closed_at = Some(now_ms);
                if !ack.delivered {
                    current.answer = None;
                }
                self.revision += 1;
                InteractionUpdate::Updated
            }
            InteractionState::Confirmed if ack.delivered => InteractionUpdate::Unchanged,
            InteractionState::Failed if !ack.delivered => InteractionUpdate::Unchanged,
            state => InteractionUpdate::Conflict(state),
        }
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
        let mut closed_changed = false;
        for interaction in self.interactions.values_mut() {
            if interaction.is_expirable() && now_ms >= interaction.expires_at {
                interaction.state = InteractionState::Expired;
                interaction.answer = None;
                interaction.closed_at = Some(now_ms);
                closed_changed = true;
            }
        }
        let before = self.interactions.len();
        self.interactions.retain(|_, interaction| {
            !interaction.closed_at.is_some_and(|closed_at| {
                now_ms.saturating_sub(closed_at) > INTERACTION_RETENTION_MS
            })
        });
        if closed_changed || self.interactions.len() != before {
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
        let mut waiting: HashMap<String, InteractionKind> = HashMap::new();
        for interaction in self
            .interactions
            .values()
            .filter(|interaction| interaction.state == InteractionState::Pending)
        {
            let key = format!("{}::{}", interaction.host.as_str(), interaction.session_id);
            waiting
                .entry(key)
                .and_modify(|kind| {
                    if interaction.kind == InteractionKind::Permission {
                        *kind = InteractionKind::Permission;
                    }
                })
                .or_insert(interaction.kind);
        }
        for session in &mut sessions {
            let key = format!("{}::{}", session.host.as_str(), session.id);
            if let Some(kind) = waiting.get(&key) {
                session.status = match kind {
                    InteractionKind::Question => SessionStatus::WaitingInput,
                    InteractionKind::Permission => SessionStatus::WaitingPermission,
                };
            }
        }
        sessions.sort_by(compare_sessions);
        let active = sessions.first();
        let active_session_id = active.map(|s| s.id.clone());

        let pet = self.pet_view(active, now_ms);
        let mut interactions: Vec<Interaction> = self.interactions.values().cloned().collect();
        interactions.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        AppSnapshot {
            revision: self.revision,
            sessions,
            interactions,
            active_session_id,
            recent: self.recent.iter().cloned().collect(),
            pet,
            unread: self.unread.values().copied().fold(0, u32::saturating_add),
            generated_at: now_ms,
        }
    }

    pub fn mark_read(&mut self) {
        if !self.unread.is_empty() {
            self.unread.clear();
            self.revision += 1;
        }
    }

    /// Remove a local, synthetic session without resetting other sessions,
    /// their unread counts, the event deduplication history or host interactions.
    /// The caller owns the session identifier; never remove a session with a
    /// host-created interaction attached to it.
    pub fn remove_observed_session(&mut self, host: HostId, session_id: &str) -> bool {
        if self
            .interactions
            .values()
            .any(|interaction| interaction.host == host && interaction.session_id == session_id)
        {
            return false;
        }
        let key = format!("{}::{}", host.as_str(), session_id);
        let mut changed = self.sessions.remove(&key).is_some();
        changed |= self.unread.remove(&key).is_some();
        let previous = self.recent.len();
        self.recent
            .retain(|item| item.host != host || item.session_id != session_id);
        changed |= previous != self.recent.len();
        if self.celebration.as_ref().is_some_and(|celebration| {
            celebration.host == host && celebration.session_id == session_id
        }) {
            self.celebration = None;
            changed = true;
        }
        if changed {
            self.revision += 1;
        }
        changed
    }

    fn pet_view(&self, active: Option<&Session>, now_ms: i64) -> PetView {
        if let Some(session) = active {
            if let Some(pending) = &session.pending {
                return PetView {
                    mood: PetMood::Waiting,
                    animation: PetMood::Waiting.animation().to_string(),
                    bubble: Some(pending.title.clone()),
                    bubble_generated: pending.title_generated,
                    host: Some(session.host),
                };
            }
            if session.status == SessionStatus::WaitingPermission {
                return PetView {
                    mood: PetMood::Waiting,
                    animation: PetMood::Waiting.animation().to_string(),
                    bubble: Some("请求你的授权".to_string()),
                    bubble_generated: true,
                    host: Some(session.host),
                };
            }
            if session.status == SessionStatus::WaitingInput {
                return PetView {
                    mood: PetMood::Waiting,
                    animation: PetMood::Waiting.animation().to_string(),
                    bubble: Some("需要你的回答".to_string()),
                    bubble_generated: true,
                    host: Some(session.host),
                };
            }
            if session.status == SessionStatus::Failed {
                return PetView {
                    mood: PetMood::Failed,
                    animation: PetMood::Failed.animation().to_string(),
                    bubble: session.message.clone(),
                    bubble_generated: session.message_generated,
                    host: Some(session.host),
                };
            }
            if session.status == SessionStatus::Working {
                return PetView {
                    mood: PetMood::Working,
                    animation: PetMood::Working.animation().to_string(),
                    bubble: session.activity.clone().or_else(|| session.message.clone()),
                    bubble_generated: if session.activity.is_some() {
                        session.activity_generated
                    } else {
                        session.message_generated
                    },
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
                    bubble_generated: celebration.message.is_none(),
                    host: Some(celebration.host),
                };
            }
            return PetView {
                mood: PetMood::Idle,
                animation: PetMood::Idle.animation().to_string(),
                bubble: None,
                bubble_generated: false,
                host: Some(session.host),
            };
        }
        PetView {
            mood: PetMood::Idle,
            animation: PetMood::Idle.animation().to_string(),
            bubble: None,
            bubble_generated: false,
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
        let supplied_question = s(p, "question")
            .or_else(|| s(p, "message"))
            .or_else(|| s(p, "tool"))
            .or_else(|| s(p, "action"))
            .or_else(|| event.title.clone());
        let question_generated = supplied_question.is_none();
        let question = supplied_question.unwrap_or_else(|| {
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
        let options_generated = options.is_empty() && !is_question;
        if options_generated {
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
            source_app: s(p, "sourceApp").filter(|app| app.len() <= 128),
            kind: event.kind,
            title,
            title_generated: event.title.is_none(),
            question,
            question_generated,
            options,
            options_generated,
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
        EventKind::TurnCancelled => "任务已中止",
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

    #[test]
    fn generated_text_provenance_does_not_mark_identical_host_text() {
        let mut core = CoreState::new();
        core.apply(ev("a", EventKind::TurnFailed, json!({})), 10);
        let snap = core.snapshot(10);
        assert!(snap.sessions[0].message_generated);
        assert!(snap.pet.bubble_generated);
        assert!(snap.recent[0].text_generated);
        core.apply(
            ev("b", EventKind::TurnFailed, json!({"message":"任务失败"})),
            11,
        );
        let snap = core.snapshot(11);
        assert!(!snap.sessions[0].message_generated);
        assert!(!snap.pet.bubble_generated);
        assert!(!snap.recent[1].text_generated);
        assert_eq!(snap.pet.bubble.as_deref(), Some("任务失败"));
    }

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
    fn cancelled_turn_returns_to_idle_without_celebrating() {
        let mut core = CoreState::new();
        core.apply(ev("c1", EventKind::PromptSubmitted, json!({})), 1_000);
        core.apply(
            ev("c2", EventKind::ActivityStarted, json!({"label": "处理中"})),
            1_100,
        );
        core.apply(
            ev(
                "c3",
                EventKind::TurnCancelled,
                json!({"message": "已由用户中止"}),
            ),
            1_200,
        );
        let snap = core.snapshot(1_300);
        let session = &snap.sessions[0];
        assert_eq!(session.status, SessionStatus::Idle);
        assert_eq!(session.activity, None);
        assert_eq!(session.message.as_deref(), Some("已由用户中止"));
        assert_eq!(snap.pet.mood, PetMood::Idle);
        assert_eq!(
            serde_json::to_value(EventKind::TurnCancelled).unwrap(),
            json!("turn.cancelled")
        );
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

    fn question_request(id: &str) -> InteractionRequest {
        InteractionRequest {
            id: id.to_string(),
            host: HostId::Dsh,
            session_id: "s1".to_string(),
            title: Some("测试会话".to_string()),
            kind: InteractionKind::Question,
            questions: vec![
                InteractionQuestion {
                    id: "q1".to_string(),
                    header: Some("包管理器".to_string()),
                    question: "用哪个包管理器？".to_string(),
                    detail: None,
                    options: vec![
                        InteractionOption {
                            label: "pnpm".to_string(),
                            description: None,
                        },
                        InteractionOption {
                            label: "npm".to_string(),
                            description: None,
                        },
                    ],
                    multi_select: false,
                    allow_other: true,
                },
                InteractionQuestion {
                    id: "q2".to_string(),
                    header: None,
                    question: "还需要哪些步骤？".to_string(),
                    detail: Some("可以多选".to_string()),
                    options: vec![
                        InteractionOption {
                            label: "测试".to_string(),
                            description: Some("运行测试".to_string()),
                        },
                        InteractionOption {
                            label: "文档".to_string(),
                            description: None,
                        },
                    ],
                    multi_select: true,
                    allow_other: true,
                },
            ],
            permission: None,
            expires_in_ms: None,
        }
        .normalized(|| "fallback".to_string())
        .unwrap()
    }

    fn permission_request(id: &str) -> InteractionRequest {
        InteractionRequest {
            id: id.to_string(),
            host: HostId::Dsh,
            session_id: "s1".to_string(),
            title: None,
            kind: InteractionKind::Permission,
            questions: Vec::new(),
            permission: Some(InteractionPermission {
                tool_name: "bash".to_string(),
                reason: Some("运行测试".to_string()),
            }),
            expires_in_ms: None,
        }
        .normalized(|| "fallback".to_string())
        .unwrap()
    }

    fn valid_answer() -> InteractionAnswer {
        InteractionAnswer {
            answers: vec![
                InteractionAnswerItem {
                    id: "q1".to_string(),
                    selected: vec!["npm".to_string()],
                    custom: None,
                },
                InteractionAnswerItem {
                    id: "q2".to_string(),
                    selected: vec!["测试".to_string()],
                    custom: Some("  补充  ".to_string()),
                },
            ],
            decision: None,
        }
    }

    #[test]
    fn revocation_discards_undelivered_answers_only_for_the_originating_adapter() {
        let mut core = CoreState::new();
        for (id, source) in [
            ("rpc", Some(InteractionSource::CodexAppServer)),
            ("http", None),
            ("hook", Some(InteractionSource::Hook)),
        ] {
            let mut request = permission_request(id);
            request.host = HostId::Codex;
            core.create_from(request.clone(), source, 1000);
            if source.is_some() {
                assert_eq!(
                    core.create_interaction(request, 1100).0,
                    InteractionCreate::Conflict
                );
            }
        }
        let allow = InteractionAnswer {
            decision: Some(InteractionDecision::AllowOnce),
            ..Default::default()
        };
        assert_eq!(
            core.answer_interaction("hook", allow.clone(), 1200),
            InteractionUpdate::Updated
        );
        assert!(core.revoke_source(HostId::Codex, InteractionSource::Hook, 1300));
        assert!(core.interaction("hook").unwrap().answer.is_none());
        assert_eq!(
            core.answer_interaction("hook", allow, 1400),
            InteractionUpdate::Conflict(InteractionState::Cancelled)
        );
        for id in ["rpc", "http"] {
            assert_eq!(
                core.interaction(id).unwrap().state,
                InteractionState::Pending
            );
        }
        assert!(serde_json::from_value::<InteractionAnswer>(
            json!({"decision":"allow-once", "always":true})
        )
        .is_err());
    }

    #[test]
    fn interactions_queue_without_touching_legacy_prompts() {
        let mut core = CoreState::new();
        let mut start = ev("start", EventKind::SessionStarted, json!({}));
        start.host = HostId::Dsh;
        core.apply(start, 1_000);
        let mut legacy = ev(
            "question",
            EventKind::QuestionRequested,
            json!({"question": "旧问题", "options": ["是", "否"]}),
        );
        legacy.host = HostId::Dsh;
        core.apply(legacy, 1_100);
        let (outcome, _) = core.create_interaction(question_request("new-q"), 2_000);
        assert_eq!(outcome, InteractionCreate::Created);
        let (outcome, _) = core.create_interaction(permission_request("new-p"), 2_100);
        assert_eq!(outcome, InteractionCreate::Created);
        let snap = core.snapshot(2_200);
        assert_eq!(snap.sessions.len(), 1);
        assert_eq!(snap.sessions[0].status, SessionStatus::WaitingPermission);
        assert_eq!(
            snap.sessions[0].pending.as_ref().unwrap().question,
            "旧问题"
        );
        assert_eq!(snap.pet.mood, PetMood::Waiting);
        assert_eq!(snap.interactions.len(), 2);
        assert_eq!(snap.interactions[0].id, "new-q");
        assert_eq!(snap.interactions[1].id, "new-p");
        assert!(snap
            .interactions
            .iter()
            .all(|interaction| interaction.state == InteractionState::Pending));
        assert_eq!(snap.unread, 3);

        // Host lifecycle traffic clears only legacy prompts. New interactions
        // stay available until answered, cancelled, or expired.
        let mut done = ev("done", EventKind::TurnCompleted, json!({}));
        done.host = HostId::Dsh;
        core.apply(done, 2_300);
        let snap = core.snapshot(2_400);
        assert!(snap.sessions[0].pending.is_none());
        assert_eq!(snap.sessions[0].status, SessionStatus::WaitingPermission);
        assert_eq!(snap.interactions.len(), 2);
        assert_eq!(snap.unread, 4);
        let mut legacy_again = ev(
            "question2",
            EventKind::QuestionRequested,
            json!({"question": "另一个旧问题"}),
        );
        legacy_again.host = HostId::Dsh;
        core.apply(legacy_again, 2_450);
        assert!(core.answer("question2", json!("是"), 2_500));
        let snap = core.snapshot(2_600);
        assert_eq!(snap.interactions.len(), 2);
        assert!(snap.sessions[0].pending.is_none());
        assert_eq!(snap.sessions[0].status, SessionStatus::WaitingPermission);
    }

    #[test]
    fn question_answers_preserve_labels_and_validate_exactly() {
        let mut core = CoreState::new();
        let request = question_request("q");
        core.create_interaction(request, 1_000);
        let assert_invalid = |core: &mut CoreState, answer: InteractionAnswer, now: i64| {
            assert!(matches!(
                core.answer_interaction("q", answer, now),
                InteractionUpdate::Invalid(_)
            ));
            assert_eq!(
                core.interaction("q").unwrap().state,
                InteractionState::Pending
            );
        };
        assert_invalid(
            &mut core,
            InteractionAnswer {
                answers: vec![valid_answer().answers[0].clone()],
                decision: None,
            },
            1_100,
        );
        let wrong_label = InteractionAnswer {
            answers: vec![
                InteractionAnswerItem {
                    id: "q1".to_string(),
                    selected: vec!["yarn".to_string()],
                    custom: None,
                },
                valid_answer().answers[1].clone(),
            ],
            decision: None,
        };
        assert_invalid(&mut core, wrong_label, 1_100);
        let mut two_labels = valid_answer();
        two_labels.answers[0].selected = vec!["pnpm".to_string(), "npm".to_string()];
        assert_invalid(&mut core, two_labels, 1_100);
        let mut mixed_single = valid_answer();
        mixed_single.answers[0].custom = Some("yarn".to_string());
        assert_invalid(&mut core, mixed_single, 1_100);
        let mut unknown_id = valid_answer();
        unknown_id.answers[0].id = "other".to_string();
        assert_invalid(&mut core, unknown_id, 1_100);
        assert_eq!(
            core.snapshot(1_100).interactions[0].state,
            InteractionState::Pending
        );

        assert_eq!(
            core.answer_interaction("q", valid_answer(), 1_200),
            InteractionUpdate::Updated
        );
        assert_eq!(
            core.answer_interaction("q", valid_answer(), 1_300),
            InteractionUpdate::Unchanged
        );
        let mut changed = valid_answer();
        changed.answers[0].selected = vec!["pnpm".to_string()];
        assert_eq!(
            core.answer_interaction("q", changed, 1_400),
            InteractionUpdate::Conflict(InteractionState::Answered)
        );
        let interaction = core.interaction("q").unwrap();
        assert_eq!(interaction.state, InteractionState::Answered);
        let delivered = interaction.answer.as_ref().unwrap();
        assert_eq!(delivered.answers[0].selected, vec!["npm"]);
        assert_eq!(delivered.answers[1].selected, vec!["测试"]);
        assert_eq!(delivered.answers[1].custom.as_deref(), Some("补充"));
        let exposed = serde_json::to_string(&core.snapshot(1_500)).unwrap();
        assert!(exposed.contains(r#""state":"answered""#));
        assert!(!exposed.contains("补充"));
        assert!(!exposed.contains(r#""answer""#));
    }

    #[test]
    fn permission_answers_are_fail_closed_and_acknowledged_separately() {
        let mut core = CoreState::new();
        core.create_interaction(permission_request("p1"), 1_000);
        let snap = core.snapshot(1_000);
        assert_eq!(snap.sessions[0].status, SessionStatus::WaitingPermission);
        assert_eq!(snap.pet.mood, PetMood::Waiting);
        assert_eq!(
            core.acknowledge_interaction("p1", InteractionAck { delivered: true }, 1_050),
            InteractionUpdate::Conflict(InteractionState::Pending)
        );
        assert_eq!(
            core.answer_interaction(
                "p1",
                InteractionAnswer {
                    answers: Vec::new(),
                    decision: Some(InteractionDecision::Reject),
                },
                1_100,
            ),
            InteractionUpdate::Updated
        );
        assert_eq!(
            core.acknowledge_interaction("p1", InteractionAck { delivered: true }, 1_200),
            InteractionUpdate::Updated
        );
        let confirmed = core.interaction("p1").unwrap();
        assert_eq!(confirmed.state, InteractionState::Confirmed);
        assert!(confirmed.answer.is_some());
        assert_eq!(
            core.cancel_interaction("p1", 1_300),
            InteractionUpdate::Conflict(InteractionState::Confirmed)
        );
        let same = InteractionAnswer {
            answers: Vec::new(),
            decision: Some(InteractionDecision::Reject),
        };
        assert_eq!(
            core.answer_interaction("p1", same, 1_300),
            InteractionUpdate::Unchanged
        );

        core.create_interaction(permission_request("p2"), 2_000);
        let allow = InteractionAnswer {
            answers: Vec::new(),
            decision: Some(InteractionDecision::AllowOnce),
        };
        assert_eq!(
            core.answer_interaction("p2", allow.clone(), 2_100),
            InteractionUpdate::Updated
        );
        assert_eq!(
            core.cancel_interaction("p2", 2_200),
            InteractionUpdate::Updated
        );
        let cancelled = core.interaction("p2").unwrap();
        assert_eq!(cancelled.state, InteractionState::Cancelled);
        assert!(cancelled.answer.is_none());
        assert_eq!(
            core.acknowledge_interaction("p2", InteractionAck { delivered: true }, 2_300),
            InteractionUpdate::Conflict(InteractionState::Cancelled)
        );
        assert_eq!(
            core.answer_interaction(
                "p2",
                InteractionAnswer {
                    answers: Vec::new(),
                    decision: Some(InteractionDecision::Reject),
                },
                2_400
            ),
            InteractionUpdate::Conflict(InteractionState::Cancelled)
        );

        core.create_interaction(permission_request("p3"), 3_000);
        assert_eq!(
            core.answer_interaction("p3", allow, 3_100),
            InteractionUpdate::Updated
        );
        assert_eq!(
            core.acknowledge_interaction("p3", InteractionAck { delivered: false }, 3_200),
            InteractionUpdate::Updated
        );
        assert_eq!(
            core.interaction("p3").unwrap().state,
            InteractionState::Failed
        );
        assert!(core.interaction("p3").unwrap().answer.is_none());
        assert_eq!(
            serde_json::from_value::<InteractionAnswer>(json!({"decision": "allow"}))
                .unwrap_err()
                .to_string()
                .is_empty(),
            false
        );
        assert_eq!(
            serde_json::to_value(InteractionDecision::AllowOnce).unwrap(),
            json!("allow-once")
        );
    }

    #[test]
    fn interaction_ids_are_idempotent_and_expiry_keeps_display_history_briefly() {
        let mut core = CoreState::new();
        let mut request = question_request("same");
        request.expires_in_ms = Some(1_000);
        assert_eq!(
            core.create_interaction(request.clone(), 1_000).0,
            InteractionCreate::Created
        );
        assert_eq!(
            core.create_interaction(request.clone(), 1_500).0,
            InteractionCreate::Existing
        );
        assert_eq!(core.interaction("same").unwrap().expires_at, 2_000);
        assert_eq!(core.snapshot(1_500).unread, 1);
        let mut changed = request;
        changed.questions[0].question = "不同的问题".to_string();
        assert_eq!(
            core.create_interaction(changed, 1_600).0,
            InteractionCreate::Conflict
        );
        assert!(!core.prune(1_999));
        assert!(core.prune(2_000));
        assert_eq!(
            core.interaction("same").unwrap().state,
            InteractionState::Expired
        );
        assert_eq!(
            core.answer_interaction("same", valid_answer(), 2_100),
            InteractionUpdate::Conflict(InteractionState::Expired)
        );
        assert!(!core.prune(2_000 + INTERACTION_RETENTION_MS));
        assert!(core.interaction("same").is_some());
        assert!(core.prune(2_000 + INTERACTION_RETENTION_MS + 1));
        assert!(core.interaction("same").is_none());
    }
}
