//! Compact island content derived from the same snapshot as the detail view.
use crate::settings::ISLAND_ICON_HOSTS;
use islet_core::{AppSnapshot, HostId, InteractionState, PetMood, SessionStatus};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusGroup {
    pub label: &'static str,
    pub meta: String,
    pub count: Option<usize>,
    pub hosts: Vec<HostId>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandStatus {
    pub work: Option<StatusGroup>,
    pub pending: Option<StatusGroup>,
    pub pending_ids: Vec<(HostId, String, String)>,
    pub fallback: StatusGroup,
    pub active: bool,
}

impl From<&AppSnapshot> for IslandStatus {
    fn from(snapshot: &AppSnapshot) -> Self {
        let working: Vec<_> = snapshot
            .sessions
            .iter()
            .filter(|session| !session.ended && session.status == SessionStatus::Working)
            .collect();
        let work = (!working.is_empty()).then(|| StatusGroup {
            label: "工作中",
            count: (working.len() > 1).then_some(working.len()),
            meta: match working.as_slice() {
                [session] => session.progress.map_or_else(
                    || "运行中".into(),
                    |progress| format!("{:.0}%", progress * 100.),
                ),
                sessions => format!("{} 项", sessions.len()),
            },
            hosts: ISLAND_ICON_HOSTS
                .into_iter()
                .filter(|host| working.iter().any(|session| session.host == *host))
                .collect(),
        });
        let mut requests = HashSet::new();
        for interaction in &snapshot.interactions {
            if interaction.state == InteractionState::Pending {
                requests.insert((interaction.host, &interaction.session_id, &interaction.id));
            }
        }
        for session in &snapshot.sessions {
            if let Some(prompt) = session.pending.as_ref().filter(|_| !session.ended) {
                requests.insert((session.host, &session.id, &prompt.event_id));
            }
        }
        let pending = (!requests.is_empty()).then(|| StatusGroup {
            label: "待处理",
            count: Some(requests.len()),
            meta: format!("{} 项", requests.len()),
            hosts: ISLAND_ICON_HOSTS
                .into_iter()
                .filter(|host| requests.iter().any(|request| request.0 == *host))
                .collect(),
        });
        let mut pending_ids: Vec<_> = requests
            .into_iter()
            .map(|(host, session, id)| (host, session.clone(), id.clone()))
            .collect();
        pending_ids.sort_by(request_order);
        let fallback = StatusGroup {
            count: None,
            label: match snapshot.pet.mood {
                PetMood::Idle => "待命中",
                PetMood::Working => "工作中",
                PetMood::Waiting => "等回应",
                PetMood::Celebrating => "已完成",
                PetMood::Failed => "出错了",
            },
            meta: if snapshot.unread > 0 {
                snapshot.unread.min(99).to_string()
            } else {
                "⌄".into()
            },
            hosts: Vec::new(),
        };
        let active = work.is_some()
            || pending.is_some()
            || snapshot.unread > 0
            || snapshot.pet.mood != PetMood::Idle;
        Self {
            work,
            pending,
            pending_ids,
            fallback,
            active,
        }
    }
}

impl IslandStatus {
    #[cfg(any(target_os = "macos", test))]
    pub fn has_new_request(&self, previous: &Self) -> bool {
        self.pending_ids.iter().any(|id| {
            previous
                .pending_ids
                .binary_search_by(|item| request_order(item, id))
                .is_err()
        })
    }
}

fn request_order(a: &(HostId, String, String), b: &(HostId, String, String)) -> std::cmp::Ordering {
    (a.0.as_str(), &a.1, &a.2).cmp(&(b.0.as_str(), &b.1, &b.2))
}

#[cfg(any(target_os = "macos", test))]
pub mod rotation {
    use super::{IslandStatus, StatusGroup};
    use crate::settings::IslandMotion;
    use std::time::{Duration, Instant};

    #[derive(Default)]
    pub struct Rotation {
        showing_work: bool,
        since: Option<Instant>,
        displayed: Option<(StatusGroup, bool)>,
        fade_tick: Option<Instant>,
        visibility: f64,
    }

    impl Rotation {
        pub fn prioritize_pending(&mut self, now: Instant) {
            self.showing_work = false;
            self.since = Some(now);
        }

        pub fn update(&mut self, status: &IslandStatus, now: Instant, interval: Duration) {
            if status.work.is_none() || status.pending.is_none() {
                self.since = None;
                self.showing_work = false;
                return;
            }
            let since = self.since.get_or_insert(now);
            if now.duration_since(*since) >= interval {
                self.showing_work = !self.showing_work;
                *since = now;
            }
        }

        pub fn visible<'a>(&self, status: &'a IslandStatus) -> (&'a StatusGroup, bool) {
            if let Some(work) = &status.work {
                if self.showing_work || status.pending.is_none() {
                    return (work, status.pending.is_some());
                }
            }
            (status.pending.as_ref().unwrap_or(&status.fallback), false)
        }

        pub fn needs_frame(&self, now: Instant, interval: Duration) -> bool {
            self.fade_tick.is_some()
                || self
                    .since
                    .is_some_and(|since| now.duration_since(since) >= interval)
        }

        // Change pages at zero opacity. Progress updates on the same page stay live
        // and a new request can reverse a fade without restarting the timer.
        pub fn sample(
            &mut self,
            status: &IslandStatus,
            now: Instant,
            motion: IslandMotion,
        ) -> (&StatusGroup, bool, f64) {
            let (next, dot) = self.visible(status);
            let duration: f64 = match motion {
                IslandMotion::Spring => 0.10,
                IslandMotion::Reduced => 0.06,
                IslandMotion::Off => 0.,
            };
            let initial = self.displayed.is_none();
            let (current, current_dot) = self.displayed.get_or_insert_with(|| (next.clone(), dot));
            let step = self.fade_tick.map_or(0., |last| {
                now.saturating_duration_since(last).as_secs_f64() / duration.max(0.001)
            });
            if initial || motion == IslandMotion::Off {
                self.visibility = 1.;
            } else if current.label != next.label {
                self.visibility = (self.visibility - step).max(0.);
            } else {
                self.visibility = (self.visibility + step).min(1.);
            }
            if (motion == IslandMotion::Off || current.label == next.label || self.visibility == 0.)
                && (*current != *next || *current_dot != dot)
            {
                current.clone_from(next);
                *current_dot = dot;
            }
            self.fade_tick = (current.label != next.label || self.visibility < 1.).then_some(now);
            (
                current,
                *current_dot,
                crate::island_animation::smooth(self.visibility),
            )
        }
    }
}

/// Choose the row count that gives the largest legible marks in the available area.
#[cfg(any(target_os = "macos", test))]
pub fn layout_icons(
    area: crate::display::geometry::Rect,
    count: usize,
    scale: f64,
) -> (
    crate::display::geometry::Rect,
    Vec<crate::display::geometry::Rect>,
) {
    use crate::display::geometry::Rect;
    const GAP: f64 = 2.;
    let label_height = if area.h < 22. && area.w < 72. {
        12.
    } else {
        14.
    };
    let centered_label = Rect {
        y: area.y + (area.h - label_height) / 2.,
        h: label_height,
        ..area
    };
    if count == 0 {
        return (centered_label, Vec::new());
    }

    let align = |value: f64| (value * scale).round() / scale;
    let floor = |value: f64| (value * scale).floor() / scale;
    // Short, wide menu bars can put the label beside the marks in one row.
    let inline_label_width = 52.;
    let inline_gap = 3.;
    let inline_width = inline_label_width + inline_gap;
    let inline_size = (area.w - inline_width - GAP * (count - 1) as f64) / count as f64;
    let inline = area.h < 27. && inline_size >= 5.;
    let (columns, size) = if inline {
        (count, (area.h - 4.).min(inline_size))
    } else {
        let fit = |rows: usize| {
            let columns = count.div_ceil(rows);
            let width = (area.w - GAP * (columns - 1) as f64) / columns as f64;
            let height = (area.h - label_height - GAP * rows as f64) / rows as f64;
            (columns, width.min(height))
        };
        let one = fit(1);
        let two = fit(2);
        if count >= 4 && floor(two.1) > floor(one.1) {
            two
        } else {
            one
        }
    };
    let size = floor(size.min(16.));
    if size < 1. {
        return (centered_label, Vec::new());
    }

    let rows = count.div_ceil(columns);
    let row_width = |n: usize| n as f64 * (size + GAP) - GAP;
    let width = row_width(columns);
    let label = if inline {
        Rect {
            x: align(area.center() + (width + inline_width) / 2. - inline_label_width),
            w: inline_label_width,
            ..centered_label
        }
    } else {
        Rect {
            y: align(centered_label.y - (size + GAP) * rows as f64 / 2.),
            ..centered_label
        }
    };
    let center = if inline {
        label.x - inline_gap - width / 2.
    } else {
        area.center()
    };
    let mut icons = Vec::with_capacity(count);
    // Balance the rows so seven icons can wrap as four and three.
    let mut remaining = count;
    for row in 0..rows {
        let n = remaining.div_ceil(rows - row);
        let y = if inline {
            area.y + (area.h - size) / 2.
        } else {
            label.top() + GAP + (rows - row - 1) as f64 * (size + GAP)
        };
        for column in 0..n {
            icons.push(Rect {
                x: align(center - row_width(n) / 2. + column as f64 * (size + GAP)),
                y: align(y),
                w: size,
                h: size,
            });
        }
        remaining -= n;
    }
    (label, icons)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::geometry::Rect;
    use islet_core::{CoreState, InteractionRequest, NormalizedEvent};
    use serde_json::json;
    use std::time::{Duration, Instant};

    #[test]
    fn status_keeps_group_membership_and_counts_unique_requests() {
        let now = 1_800_000_000_000;
        let mut core = CoreState::default();
        for (id, host, session, kind, payload) in [
            ("w1", "codex", "first", "prompt.submitted", json!({})),
            ("w2", "codex", "second", "prompt.submitted", json!({})),
            ("w3", "claude_code", "third", "prompt.submitted", json!({})),
            (
                "request",
                "codex",
                "waiting",
                "question.requested",
                json!({"question": "继续吗？"}),
            ),
        ] {
            let event: NormalizedEvent = serde_json::from_value(json!({
                "id": id, "host": host, "sessionId": session, "kind": kind, "payload": payload,
            }))
            .unwrap();
            core.apply(event, now);
        }
        let snapshot = core.snapshot(now);
        let legacy = IslandStatus::from(&snapshot);
        for (id, host, session) in [
            ("request", "codex", "waiting"),
            ("grant", "dsh", "permission"),
        ] {
            let request: InteractionRequest = serde_json::from_value(json!({
                "id": id, "host": host, "sessionId": session, "kind": "permission",
                "permission": {"toolName": "demo"},
            }))
            .unwrap();
            core.create_interaction(request, now);
        }
        let mut snapshot = core.snapshot(now);
        let both = IslandStatus::from(&snapshot);
        let work = both.work.as_ref().unwrap();
        assert_eq!(work.meta, "3 项");
        assert_eq!(work.hosts, [HostId::ClaudeCode, HostId::Codex]);
        let pending = both.pending.as_ref().unwrap();
        assert_eq!(pending.meta, "2 项");
        assert_eq!(pending.hosts, [HostId::Codex, HostId::Dsh]);
        assert!(both.has_new_request(&legacy));
        assert!(!legacy.has_new_request(&both));
        snapshot.sessions.reverse();
        snapshot.interactions.reverse();
        assert_eq!(IslandStatus::from(&snapshot), both);
        core.cancel_interaction("grant", now + 1);
        core.cancel_interaction("request", now + 1);
        assert_eq!(
            IslandStatus::from(&core.snapshot(now + 1)).pending,
            legacy.pending
        );
        let resolved: NormalizedEvent = serde_json::from_value(json!({
            "id": "end", "host": "codex", "sessionId": "waiting", "kind": "session.ended",
        }))
        .unwrap();
        core.apply(resolved, now + 2);
        assert!(IslandStatus::from(&core.snapshot(now + 2))
            .pending
            .is_none());
    }

    #[test]
    fn status_changes_fade_once_and_progress_does_not_restart_the_fade() {
        use crate::settings::IslandMotion;
        let now = Instant::now();
        let mut rotation = rotation::Rotation::default();
        let mut status = IslandStatus::default();
        status.fallback.label = "待命中";
        let at = |ms| now + Duration::from_millis(ms);
        let motion = IslandMotion::Spring;
        assert_eq!(rotation.sample(&status, now, motion).2, 1.);
        status.work = Some(StatusGroup {
            label: "工作中",
            ..Default::default()
        });
        rotation.sample(&status, now, motion);
        let (old, _, alpha) = rotation.sample(&status, at(50), motion);
        assert_eq!((old.label, alpha), ("待命中", 0.5));
        let (new, _, alpha) = rotation.sample(&status, at(100), motion);
        assert_eq!((new.label, alpha), ("工作中", 0.));
        status.work.as_mut().unwrap().meta = "73%".into();
        let (new, _, alpha) = rotation.sample(&status, at(150), motion);
        assert_eq!((new.meta.as_str(), alpha), ("73%", 0.5));
        assert_eq!(rotation.sample(&status, at(200), motion).2, 1.);
        assert!(!rotation.needs_frame(at(200), Duration::from_secs(5)));
        status.work = None;
        let (idle, _, alpha) = rotation.sample(&status, at(201), IslandMotion::Off);
        assert_eq!((idle.label, alpha), ("待命中", 1.));
    }

    #[test]
    fn rotation_keeps_its_deadline_across_progress_and_prioritizes_new_requests() {
        let mut status = IslandStatus {
            work: Some(StatusGroup {
                label: "工作中",
                ..Default::default()
            }),
            pending: Some(StatusGroup {
                label: "待处理",
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut rotation = rotation::Rotation::default();
        let now = Instant::now();
        let interval = Duration::from_secs(5);
        rotation.update(&status, now, interval);
        assert_eq!(
            rotation.visible(&status),
            (status.pending.as_ref().unwrap(), false)
        );
        for tick in 1..=5 {
            status.work.as_mut().unwrap().meta = format!("{tick}%");
            rotation.update(&status, now + Duration::from_secs(tick), interval);
        }
        assert_eq!(
            rotation.visible(&status),
            (status.work.as_ref().unwrap(), true)
        );
        rotation.prioritize_pending(now + interval);
        assert_eq!(
            rotation.visible(&status),
            (status.pending.as_ref().unwrap(), false)
        );
        status.pending = None;
        rotation.update(&status, now + interval, interval);
        assert_eq!(
            rotation.visible(&status),
            (status.work.as_ref().unwrap(), false)
        );
    }

    #[test]
    fn icons_fit_wings_and_capsules_at_both_scales() {
        for (width, height) in [
            (50., 32.),
            (50., 36.),
            (115., 20.),
            (115., 24.),
            (115., 32.),
        ] {
            let area = Rect {
                x: 3.,
                y: 0.,
                w: width,
                h: height,
            };
            for scale in [1., 2.] {
                for count in 1..=7 {
                    let (label, icons) = layout_icons(area, count, scale);
                    assert_eq!(icons.len(), count);
                    assert!(label.x >= area.x && label.right() <= area.right());
                    assert!(label.y >= area.y && label.top() <= area.top());
                    assert!(icons.iter().all(|icon| {
                        icon.x >= area.x
                            && icon.right() <= area.right()
                            && icon.y >= area.y
                            && icon.top() <= area.top()
                            && (icon.x * scale).fract() == 0.
                            && (icon.y * scale).fract() == 0.
                            && (icon.y >= label.top() || icon.right() <= label.x)
                    }));
                }
            }
        }
    }

    #[test]
    fn icon_layout_uses_available_width_before_wrapping() {
        let wing = Rect {
            x: 0.,
            y: 0.,
            w: 50.,
            h: 36.,
        };
        let (_, four) = layout_icons(wing, 4, 2.);
        assert_eq!(four[0].w, 11.);
        assert!(four.iter().all(|icon| icon.y == four[0].y));
        let (_, seven) = layout_icons(wing, 7, 2.);
        assert_eq!(seven[0].w, 9.);
        assert_eq!(seven.iter().filter(|icon| icon.y == seven[0].y).count(), 4);
        let dropdown = Rect {
            w: 114.,
            h: 32.,
            ..wing
        };
        let (_, seven) = layout_icons(dropdown, 7, 2.);
        assert!(seven[0].w >= 14.);
        assert!(seven.iter().all(|icon| icon.y == seven[0].y));
    }
}
