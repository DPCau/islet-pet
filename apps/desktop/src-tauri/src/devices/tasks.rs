use super::{
    companion::Peer,
    render,
    secure::{TASK_ACTION, TASK_OUTCOME, TASK_RESULT},
};
use crate::{
    state::{now_ms, resolve_board_prompt, AppState},
    task_source,
};
use islet_core::{
    EventKind, HostId, Interaction, InteractionAnswer, InteractionAnswerItem, InteractionDecision,
    InteractionKind, InteractionSource, InteractionState, InteractionUpdate, PendingPrompt,
};
use serde_json::{json, Value};
use tauri::{Emitter, Manager};

#[cfg(target_os = "macos")]
pub fn locked() -> bool {
    use objc2_core_graphics::CGSessionCopyCurrentDictionary;
    use objc2_foundation::{NSDictionary, NSNumber, NSString};
    let Some(session) = CGSessionCopyCurrentDictionary() else {
        return true;
    };
    // CGSession's values are Core Foundation property-list types.
    let dict =
        unsafe { &*(std::ptr::from_ref(&*session).cast::<NSDictionary<NSString, NSNumber>>()) };
    let read = |key| {
        dict.objectForKey(&NSString::from_str(key))
            .is_some_and(|n| n.boolValue())
    };
    read("CGSSessionScreenIsLocked") || !read("kCGSSessionOnConsoleKey")
}
#[cfg(not(target_os = "macos"))]
pub fn locked() -> bool {
    true
}

#[derive(Clone)]
enum Entry {
    Structured(Interaction),
    Legacy(PendingPrompt, bool),
}

impl Entry {
    fn id(&self) -> &str {
        match self {
            Self::Structured(i) => &i.id,
            Self::Legacy(p, _) => &p.event_id,
        }
    }
    fn time(&self) -> i64 {
        match self {
            Self::Structured(i) => i.created_at,
            Self::Legacy(p, _) => p.created_at,
        }
    }
    fn host(&self) -> HostId {
        match self {
            Self::Structured(i) => i.host,
            Self::Legacy(p, _) => p.host,
        }
    }
    fn session(&self) -> &str {
        match self {
            Self::Structured(i) => &i.session_id,
            Self::Legacy(p, _) => &p.session_id,
        }
    }
    fn mode(&self) -> u8 {
        match self {
            Self::Structured(i) if i.kind == InteractionKind::Permission => 2,
            Self::Structured(_) => 1,
            Self::Legacy(_, false) => 0,
            Self::Legacy(p, true) if p.kind == EventKind::PermissionRequested => 2,
            Self::Legacy(_, true) => 1,
        }
    }
    fn question(
        &self,
        index: usize,
    ) -> Option<(String, Vec<(String, Option<String>)>, bool, bool)> {
        match self {
            Self::Structured(i) if self.mode() == 2 && index == 0 => {
                let p = i.permission.as_ref()?;
                Some((
                    format!(
                        "{}\n{}",
                        p.tool_name,
                        p.reason.as_deref().unwrap_or("是否允许本次工具调用？")
                    ),
                    vec![("允许一次".into(), None), ("拒绝".into(), None)],
                    false,
                    false,
                ))
            }
            Self::Structured(i) => {
                let q = i.questions.get(index)?;
                let text = [&q.header, &Some(q.question.clone()), &q.detail]
                    .into_iter()
                    .flatten()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n");
                Some((
                    text,
                    q.options
                        .iter()
                        .map(|opt| (opt.label.clone(), opt.description.clone()))
                        .collect(),
                    q.multi_select,
                    q.allow_other,
                ))
            }
            Self::Legacy(p, _) if index == 0 => {
                let options = if self.mode() == 2 {
                    vec![("允许一次".into(), None), ("拒绝".into(), None)]
                } else if p.kind == EventKind::PermissionRequested {
                    Vec::new()
                } else {
                    p.options
                        .iter()
                        .map(|opt| (opt.label.clone(), opt.description.clone()))
                        .collect()
                };
                Some((
                    p.question.clone(),
                    options,
                    p.multi_select && self.mode() == 1,
                    p.allow_other && self.mode() == 1,
                ))
            }
            _ => None,
        }
    }
    fn question_count(&self) -> usize {
        match self {
            Self::Structured(i) if self.mode() == 1 => i.questions.len(),
            _ => 1,
        }
    }
    fn title(&self) -> &str {
        match self {
            Self::Structured(i) => i
                .title
                .as_deref()
                .or_else(|| i.permission.as_ref().map(|p| p.tool_name.as_str()))
                .or_else(|| i.questions.first().map(|q| q.question.as_str()))
                .unwrap_or("待处理"),
            Self::Legacy(p, _) => {
                if p.title.is_empty() {
                    &p.question
                } else {
                    &p.title
                }
            }
        }
    }
    fn deadline(&self) -> i64 {
        match self {
            Self::Structured(i) => i.expires_at,
            Self::Legacy(p, _) => p.created_at.saturating_add(p.timeout_ms as i64),
        }
    }
    fn remaining(&self, now: i64) -> u32 {
        self.deadline()
            .saturating_sub(now)
            .clamp(0, u32::MAX as i64) as u32
    }
    fn available(&self) -> bool {
        self.remaining(now_ms()) != 0
    }
    fn source(&self) -> Option<InteractionSource> {
        match self {
            Self::Structured(i) => i.source,
            _ => None,
        }
    }
    fn origin(&self) -> String {
        let name = self.host().label();
        match self.source() {
            Some(InteractionSource::CodexAppServer) => format!("{name} · app-server"),
            Some(InteractionSource::Hook) => format!("{name} · Hook"),
            None => name.to_owned(),
        }
    }
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Structured(a), Self::Structured(b)) => same_request(a, b),
            (Self::Legacy(a, reply_a), Self::Legacy(b, reply_b)) => a == b && reply_a == reply_b,
            _ => false,
        }
    }
}

fn same_request(a: &Interaction, b: &Interaction) -> bool {
    a.id == b.id
        && a.host == b.host
        && a.session_id == b.session_id
        && a.source == b.source
        && a.created_at == b.created_at
        && a.expires_at == b.expires_at
        && a.kind == b.kind
        && a.title == b.title
        && a.questions == b.questions
        && a.permission == b.permission
}

#[derive(Default)]
pub(super) struct Tasks {
    pub(super) enhanced: bool,
    listing: bool,
    entries: Vec<(u32, Entry)>,
    next: u32,
    review: Option<(u32, u32, Vec<u16>)>,
    completed: Vec<(u32, String, i64)>,
    cached_submit: Option<(u32, u32, u8)>,
    viewed: Option<u32>,
}

fn current(state: &AppState) -> Vec<Entry> {
    let snap = state.capture(false);
    let mut entries: Vec<_> = snap
        .snapshot
        .interactions
        .into_iter()
        .filter(|i| i.state == InteractionState::Pending)
        .map(Entry::Structured)
        .collect();
    for p in snap
        .snapshot
        .sessions
        .into_iter()
        .filter(|s| !s.ended)
        .filter_map(|s| s.pending)
    {
        if entries
            .iter()
            .any(|i| i.host() == p.host && i.session() == p.session_id && i.id() == p.event_id)
        {
            continue;
        }
        let can_reply = snap.replyable_prompts.contains(&p.event_id)
            && (p.kind == EventKind::PermissionRequested || p.options.len() <= 16);
        entries.push(Entry::Legacy(p, can_reply));
    }
    entries.retain(Entry::available);

    entries
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn outcome(code: u8) -> (u8, Vec<u8>) {
    (TASK_OUTCOME, vec![code])
}

impl Tasks {
    pub async fn poll(&mut self, state: &AppState, locked: bool) -> Option<(u8, Vec<u8>)> {
        if locked {
            self.listing = false;
            self.entries.clear();
            self.review = None;
            self.completed.clear();
            self.cached_submit = None;
            self.viewed = None;
            return None;
        }
        if self.enhanced && self.listing {
            let now = current(state);
            if now.len() != self.entries.len()
                || self
                    .entries
                    .iter()
                    .any(|(_, e)| !now.iter().any(|n| n.same(e)))
            {
                self.listing = false;
                return Some(outcome(12));
            }
        }
        if let Some(token) = self.viewed.filter(|&t| self.entry(state, t).is_none()) {
            self.viewed = None;
            self.review = None;
            let mut end = outcome(8);
            if self.enhanced {
                if let Some((_, old)) = self.entries.iter().find(|(id, _)| *id == token) {
                    let core = state.core.lock().unwrap();
                    let status = match old {
                        Entry::Structured(request) => core
                            .interaction(old.id())
                            .filter(|i| same_request(i, request))
                            .map(|i| i.state),
                        Entry::Legacy(..) => None,
                    };
                    end.1[0] = match status {
                        Some(InteractionState::Cancelled) => 9,
                        Some(InteractionState::Expired) => 10,
                        Some(InteractionState::Confirmed | InteractionState::Answered) => 11,
                        _ if !old.available() => 10,
                        _ => 8,
                    };
                }
                end.1.extend(token.to_le_bytes());
            }
            return Some(end);
        }
        let core = state.core.lock().unwrap();
        let (index, status) =
            self.completed
                .iter()
                .enumerate()
                .find_map(|(index, (_, id, created))| {
                    let status = core
                        .interaction(id)
                        .filter(|i| i.created_at == *created)
                        .map(|i| i.state);
                    (status != Some(InteractionState::Answered)).then_some((index, status))
                })?;
        let (token, _, _) = self.completed.swap_remove(index);
        let mut result = outcome(match status {
            Some(InteractionState::Confirmed) => 5,
            Some(InteractionState::Cancelled) if self.enhanced => 9,
            Some(InteractionState::Expired) if self.enhanced => 10,
            _ => 6,
        });
        if let Some((t, _, code)) = &mut self.cached_submit {
            if *t == token {
                *code = result.1[0];
            }
        }
        result.1.extend(token.to_le_bytes());
        Some(result)
    }

    pub async fn receive(
        &mut self,
        state: &AppState,
        kind: u8,
        data: &[u8],
        peer: &Peer<'_>,
    ) -> Option<(u8, Vec<u8>)> {
        let nonce = data.get(..4)?;
        if nonce == [0; 4] {
            return None;
        }
        let data = &data[4..];
        let response = if locked() {
            None
        } else if kind == TASK_ACTION {
            self.action(state, data, peer).await
        } else {
            self.query(state, data).await
        };
        let (kind, payload) = response.unwrap_or_else(|| outcome(6));
        let mut result = nonce.to_vec();
        result.extend(payload);
        Some((kind, result))
    }

    async fn image(state: &AppState, job: Value) -> Option<Vec<u8>> {
        let app = state.app.as_ref()?;
        let mut timeout = tokio::time::interval(std::time::Duration::from_millis(50));
        let deadline = tokio::time::sleep(std::time::Duration::from_secs(6));
        tokio::pin!(deadline);
        let render = render::draw(app, job);
        tokio::pin!(render);
        loop {
            tokio::select! {
                _ = &mut deadline => return None,
                _ = timeout.tick() => if locked() { return None; },
                image = &mut render => return image.filter(|image| image.len() <= super::secure::MAX_PAYLOAD - 64),
            }
        }
    }

    async fn query(&mut self, state: &AppState, data: &[u8]) -> Option<(u8, Vec<u8>)> {
        let (&op, rest) = data.split_first()?;
        // UI requests specify the physical screen width using its orientation flag.
        let (&orientation, rest) = rest.split_first()?;
        if orientation > 1 {
            return None;
        }
        let width = if orientation == 1 { 728 } else { 424 };
        if op == 0 {
            let filter = match (self.enhanced, rest) {
                (false, [_]) | (true, [_, 255]) => None,
                (true, [_, slot]) => Some(*super::companion::HOSTS.get(*slot as usize)?),
                _ => return None,
            };
            self.review = None;
            self.listing = true;
            self.viewed = None;
            let page = *rest.first()? as usize;
            let now = current(state);
            self.entries
                .retain(|(_, entry)| now.iter().any(|candidate| candidate.same(entry)));
            for entry in now {
                if self.entries.iter().any(|(_, old)| old.same(&entry)) {
                    continue;
                }
                self.next = self.next.checked_add(1)?;
                self.entries.push((self.next, entry));
            }
            self.entries.sort_by(|(_, a), (_, b)| {
                (a.deadline(), a.time(), a.id()).cmp(&(b.deadline(), b.time(), b.id()))
            });
            const ROWS: usize = 5;
            let mut iter = self
                .entries
                .iter()
                .filter(|(_, e)| filter.is_none_or(|h| h == e.host()))
                .skip(page * ROWS);
            let rows: Vec<_> = iter.by_ref().take(ROWS).collect();
            let mut payload = vec![0, rows.len() as u8, u8::from(iter.next().is_some())];
            let text = rows
                .iter()
                .map(|(_, entry)| {
                    let tag = match entry.mode() {
                        0 => "仅提醒",
                        2 if matches!(entry.host(), HostId::Gemini | HostId::Antigravity)
                            && entry.source() == Some(InteractionSource::Hook) =>
                        {
                            "调用前确认"
                        }
                        2 => "待授权",
                        _ => "可作答",
                    };
                    let title = entry
                        .title()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    format!("{} · {}\n{}", tag, entry.origin(), title)
                })
                .collect::<Vec<_>>()
                .join("\n");
            let image = Self::image(
                state,
                json!({"type":"rows", "text":text, "width":width, "countdown":self.enhanced}),
            )
            .await?;
            let at = now_ms();
            for (id, entry) in rows {
                payload.extend(id.to_le_bytes());
                if self.enhanced {
                    payload.extend(entry.remaining(at).to_le_bytes());
                }
            }
            if locked() || payload.len() + image.len() > super::secure::MAX_PAYLOAD {
                return None;
            }
            payload.extend(image);
            return Some((TASK_RESULT, payload));
        }
        if op != 1 || rest.len() != 6 {
            return None;
        }
        self.listing = false;
        self.review = None;
        let token = u32_at(rest, 0)?;
        let question = *rest.get(4)?;
        let page = *rest.get(5)?;
        let entry = self.entry(state, token)?;
        self.viewed = Some(token);
        let (text, opts, multi, custom) = entry.question(question as usize)?;
        let options = opts
            .iter()
            .enumerate()
            .map(|(index, (label, desc))| {
                format!(
                    "{}. {}{}",
                    index + 1,
                    label,
                    desc.as_ref().map(|d| format!(" · {d}")).unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let text = format!("{}\n{}\n{}", entry.origin(), text, options);
        let mut header = vec![1];
        header.extend(token.to_le_bytes());
        header.extend([
            entry.mode(),
            entry.question_count() as u8,
            question,
            if entry.mode() == 0 {
                0
            } else {
                opts.len() as u8
            },
            multi as u8,
            custom as u8,
        ]);
        let image = Self::image(
            state,
            json!({"type":"text", "text":text, "page":page, "width":width}),
        )
        .await?;
        let fresh = self.entry(state, token)?;
        if self.enhanced {
            header.extend(fresh.remaining(now_ms()).to_le_bytes());
        }
        header.extend(image);
        Some((TASK_RESULT, header))
    }

    fn entry(&self, state: &AppState, token: u32) -> Option<Entry> {
        let entry = &self.entries.iter().find(|(id, _)| *id == token)?.1;
        current(state)
            .into_iter()
            .find(|candidate| candidate.same(entry))
    }

    async fn action(
        &mut self,
        state: &AppState,
        data: &[u8],
        peer: &Peer<'_>,
    ) -> Option<(u8, Vec<u8>)> {
        let (&action, data) = data.split_first()?;
        let token = u32_at(data, 0)?;
        if action == 3 && data.len() == 8 {
            if let Some((old_token, old_code, result)) = self.cached_submit {
                if old_token == token && old_code == u32_at(data, 4)? {
                    return Some(outcome(result));
                }
            }
        }
        let entry = self.entry(state, token)?;
        match action {
            0 if entry.mode() == 0 && data.len() == 4 => {
                let Entry::Legacy(prompt, _) = entry else {
                    return None;
                };
                let launched = tokio::task::spawn_blocking(move || task_source::open(&prompt))
                    .await
                    .ok()?
                    .is_ok();
                Some(outcome(if launched { 1 } else { 7 }))
            }
            1 if entry.mode() == 1 => {
                let question = *data.get(4)? as usize;
                let choices = checked_choices(&entry, data.get(5..)?, false)?;
                if !entry.question(question)?.3 {
                    return None;
                }
                open_editor(state, &entry, question, &choices)
                    .await
                    .then(|| outcome(2))
            }
            2 if entry.mode() != 0 && self.viewed == Some(token) => {
                let orientation = *data.get(4)?;
                let page = *data.get(5)?;
                let choices = checked_choices(&entry, data.get(6..)?, true)?;
                let code = match &self.review {
                    Some((id, code, prior)) if *id == token && *prior == choices => *code,
                    _ => rand::random::<u32>().max(1),
                };
                if orientation > 1 {
                    return None;
                }
                let mut summary = vec![entry.origin()];
                for (index, mask) in choices.iter().enumerate() {
                    let (question, options, _, _) = entry.question(index)?;
                    if entry.mode() == 2 {
                        summary.push(question);
                    }
                    let labels: Vec<_> = options
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| mask & (1 << i) != 0)
                        .map(|(_, (label, _))| label.as_str())
                        .collect();
                    summary.push(format!("{}. {}", index + 1, labels.join("、")));
                }
                let width = if orientation == 1 { 728 } else { 424 };
                let image = Self::image(
                    state,
                    json!({"type":"text", "text":summary.join("\n"), "page":page, "width":width}),
                )
                .await?;
                let fresh = self.entry(state, token)?;
                self.review = Some((token, code, choices));
                let mut message = vec![2];
                message.extend(token.to_le_bytes());
                message.extend(code.to_le_bytes());
                if self.enhanced {
                    message.extend(fresh.remaining(now_ms()).to_le_bytes());
                }
                message.extend(image);
                Some((TASK_RESULT, message))
            }
            3 if data.len() == 8 => {
                let (review_token, code, _) = self.review.as_ref()?;
                if crate::ingress::check_source(state, entry.host(), entry.source()).is_err() {
                    self.review = None;
                    self.viewed = None;
                    return Some(outcome(if self.enhanced { 9 } else { 6 }));
                }
                if token != *review_token
                    || u32_at(data, 4)? != *code
                    || locked()
                    || !peer.active(state)
                {
                    return None;
                }
                let (_, code, choices) = self.review.take()?;
                let result = match entry {
                    Entry::Structured(i) => {
                        if !commit_structured(
                            &mut state.core.lock().unwrap(),
                            &i,
                            &choices,
                            now_ms(),
                        ) {
                            return None;
                        }
                        if self.completed.len() == 16 {
                            self.completed.remove(0);
                        }
                        self.completed.push((token, i.id, i.created_at));
                        state.publish();
                        3
                    }
                    Entry::Legacy(ref prompt, true) => {
                        let answer = if prompt.kind == EventKind::PermissionRequested {
                            json!({"decision": if choices[0] == 1 { "allow" } else { "deny" }})
                        } else if prompt.multi_select {
                            json!({"answer": prompt.options.iter().enumerate().filter(|(i, _)| choices[0] & (1 << i) != 0)
                                .map(|(_, opt)| &opt.label).collect::<Vec<_>>()})
                        } else {
                            let option = prompt.options.get(choices[0].trailing_zeros() as usize)?;
                            json!({"answer": option.value.as_deref().unwrap_or(&option.label)})
                        };
                        if resolve_board_prompt(state, prompt, answer) {
                            4
                        } else {
                            6
                        }
                    }
                    _ => return None,
                };
                self.viewed = None;
                self.cached_submit = Some((token, code, result));
                Some(outcome(result))
            }
            _ => None,
        }
    }
}

// Re-read under the core lock, including the exact owner of a reused request ID.
fn commit_structured(
    core: &mut islet_core::CoreState,
    i: &Interaction,
    choices: &[u16],
    now: i64,
) -> bool {
    if !core
        .interaction(&i.id)
        .is_some_and(|req| req.state == InteractionState::Pending && same_request(req, i))
    {
        return false;
    }
    let answer = if i.kind == InteractionKind::Permission {
        let decision = match choices {
            [1] => InteractionDecision::AllowOnce,
            [2] => InteractionDecision::Reject,
            _ => return false,
        };
        InteractionAnswer {
            decision: Some(decision),
            ..Default::default()
        }
    } else {
        if i.questions.len() != choices.len() {
            return false;
        }
        InteractionAnswer {
            answers: i
                .questions
                .iter()
                .zip(choices)
                .map(|(q, mask)| InteractionAnswerItem {
                    id: q.id.clone(),
                    selected: q
                        .options
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| *mask & (1 << index) != 0)
                        .map(|(_, opt)| opt.label.clone())
                        .collect(),
                    custom: None,
                })
                .collect(),
            decision: None,
        }
    };
    core.answer_interaction(&i.id, answer, now) == InteractionUpdate::Updated
}

fn checked_choices(entry: &Entry, bytes: &[u8], complete: bool) -> Option<Vec<u16>> {
    if bytes.len() != entry.question_count() * 2 {
        return None;
    }
    bytes
        .chunks_exact(2)
        .enumerate()
        .map(|(index, bytes)| {
            let mask = u16::from_le_bytes([bytes[0], bytes[1]]);
            let (_, opts, multi, _) = entry.question(index)?;
            let rate = mask.count_ones() as usize;
            if (opts.len() < 16 && mask >= (1u16 << opts.len()))
                || (!multi && rate > 1)
                || (complete && rate == 0)
            {
                return None;
            }
            Some(mask)
        })
        .collect()
}

async fn open_editor(state: &AppState, entry: &Entry, question: usize, choices: &[u16]) -> bool {
    let Some(app) = state.app.clone() else {
        return false;
    };
    let current = question;
    let mut selections = Vec::<Value>::new();
    for (index, mask) in choices.iter().enumerate() {
        let Some((_, options, _, _)) = entry.question(index) else {
            return false;
        };
        let id = match entry {
            Entry::Structured(i) => i.questions[index].id.as_str(),
            Entry::Legacy(p, _) => &p.event_id,
        };
        selections.push(json!({ "id": id, "selected": options.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, (label, _))| label).collect::<Vec<_>>() }));
    }
    let payload = json!({"id":entry.id(), "host":entry.host(), "sessionId":entry.session(), "createdAt":entry.time(), "structured":matches!(entry, Entry::Structured(_)), "questionId":selections[current]["id"], "selections":selections});
    let (tx, rx) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    let entry = entry.clone();
    if app
        .run_on_main_thread(move || {
            #[cfg(target_os = "macos")]
            let result = if !locked()
                && current_entries_contain(&handle, &entry)
                && crate::macos_windows::show_for_board(&handle).is_ok()
            {
                let state = handle.state::<std::sync::Arc<AppState>>();
                *state.board_handoff.lock().unwrap() = Some(payload);
                let _ = handle.emit_to("island", "islet://board-handoff", ());
                true
            } else {
                false
            };
            #[cfg(not(target_os = "macos"))]
            let result = false;
            let _ = tx.send(result);
        })
        .is_err()
    {
        return false;
    }
    rx.await.unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn current_entries_contain(app: &tauri::AppHandle, entry: &Entry) -> bool {
    let state = app.state::<std::sync::Arc<AppState>>();
    current(&state)
        .iter()
        .any(|candidate| entry.same(candidate))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(replyable: bool, multi: bool) -> Entry {
        Entry::Legacy(
            PendingPrompt {
                title_generated: false,
                question_generated: false,
                options_generated: false,
                event_id: "request".into(),
                source_app: None,
                kind: EventKind::QuestionRequested,
                title: "选择".into(),
                question: "请选择".into(),
                options: ["苹果", "梨"]
                    .into_iter()
                    .map(|label| islet_core::PromptOption {
                        label: label.into(),
                        description: None,
                        value: None,
                    })
                    .collect(),
                multi_select: multi,
                allow_other: true,
                created_at: 1,
                timeout_ms: 1000,
                host: HostId::Codex,
                session_id: "session".into(),
            },
            replyable,
        )
    }

    #[test]
    fn structured_replies_keep_origin_and_require_a_live_one_time_decision() {
        for host in super::super::companion::HOSTS {
            for (mask, expected) in [
                (1, InteractionDecision::AllowOnce),
                (2, InteractionDecision::Reject),
            ] {
                let mut core = islet_core::CoreState::new();
                let request: islet_core::InteractionRequest = serde_json::from_value(json!({
                    "id": "a", "host": host, "sessionId": "session", "kind": "permission",
                    "expiresInMs": 1500, "permission": {"toolName": "test"}
                }))
                .unwrap();
                let source = match host {
                    HostId::Dsh | HostId::Generic => None,
                    _ => Some(InteractionSource::Hook),
                };
                let (_, item) = core.create_from(request, source, 100);
                let item = item.unwrap();
                let mut other = item.clone();
                other.source = Some(InteractionSource::CodexAppServer);
                assert!(!commit_structured(&mut core, &other, &[mask], 500));
                other.source = item.source;
                other.permission.as_mut().unwrap().tool_name = "changed".into();
                assert!(!Entry::Structured(item.clone()).same(&Entry::Structured(other.clone())));
                assert!(!commit_structured(&mut core, &other, &[mask], 500));
                assert!(!commit_structured(&mut core, &item, &[3], 500));
                assert!(commit_structured(&mut core, &item, &[mask], 500));
                assert!(!commit_structured(&mut core, &item, &[mask], 501));
                assert_eq!(
                    core.interaction("a")
                        .unwrap()
                        .answer
                        .as_ref()
                        .unwrap()
                        .decision,
                    Some(expected)
                );
                if let Some(source) = source {
                    assert!(core.revoke_source(host, source, 600));
                    assert!(core.interaction("a").unwrap().answer.is_none());
                }
            }
        }
    }

    #[test]
    fn maximum_question_set_keeps_labels_and_expires_without_a_late_answer() {
        let mut core = islet_core::CoreState::new();
        let questions: Vec<_> = (0..16)
            .map(|i| {
                json!({
                    "id": format!("q{i}"), "question": "请选择", "multiSelect": true,
                    "options": (0..16).map(|n| json!({"label": format!("选项 {n}")})).collect::<Vec<_>>()
                })
            })
            .collect();
        let mut request: islet_core::InteractionRequest = serde_json::from_value(json!({
            "id": "batch", "host": "codex", "sessionId": "s", "kind": "question",
            "questions": questions, "expiresInMs": 1000
        }))
        .unwrap();
        for id in ["batch", "late"] {
            request.id = id.into();
            let (_, item) = core.create_from(
                request.clone(),
                Some(InteractionSource::CodexAppServer),
                100,
            );
            let item = item.unwrap();
            let entry = Entry::Structured(item.clone());
            let choices = checked_choices(&entry, &[1, 128].repeat(16), true).unwrap();
            assert_eq!(entry.remaining(1075), 25);
            assert_eq!(entry.remaining(1101), 0);
            if id == "late" {
                assert!(!commit_structured(&mut core, &item, &choices, 1100));
                assert!(core.interaction(id).unwrap().answer.is_none());
            } else {
                assert!(commit_structured(&mut core, &item, &choices, 1075));
                let answers = &core
                    .interaction(id)
                    .unwrap()
                    .answer
                    .as_ref()
                    .unwrap()
                    .answers;
                assert_eq!(answers.len(), 16);
                assert_eq!(answers[15].id, "q15");
                assert_eq!(answers[15].selected, ["选项 0", "选项 15"]);
            }
        }
    }

    #[test]
    fn board_choices_follow_question_limits_and_reject_missing_confirmation() {
        assert_eq!(
            checked_choices(&prompt(true, true), &[3, 0], true),
            Some(vec![3])
        );
        assert!(checked_choices(&prompt(true, false), &[3, 0], true).is_none());
        assert!(checked_choices(&prompt(true, true), &[4, 0], true).is_none());
        assert!(checked_choices(&prompt(true, false), &[0, 0], true).is_none());
        assert_eq!(
            checked_choices(&prompt(true, false), &[0, 0], false),
            Some(vec![0])
        );
    }

    #[test]
    fn reminders_cannot_reply_and_reused_ids_keep_separate_identities() {
        let original = prompt(false, true);
        assert_eq!(original.mode(), 0);
        assert!(!original.question(0).unwrap().3);
        assert!(!original.same(&prompt(true, true)));
        let mut next = original.clone();
        if let Entry::Legacy(p, _) = &mut next {
            p.created_at += 1;
        }
        assert!(!original.same(&next));
    }
}
