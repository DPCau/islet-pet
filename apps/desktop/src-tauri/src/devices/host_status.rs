//! The board receives fixed codes only. Host paths, commands and notes stay local.
use super::companion::HOSTS;
use crate::{
    hosts::{self, HostView},
    state::AppState,
};
use islet_core::HostId;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::task::JoinHandle;

const ANSWER: u8 = 1;
const APPROVAL: u8 = 2;
const TOOL_GATE: u8 = 4;
const PROXY: u8 = 8;
const WAITING: u8 = 16;

fn describe(id: HostId, view: Option<&HostView>, proxy: bool) -> [u8; 3] {
    let mut flags = if id == HostId::Codex && proxy {
        PROXY
    } else {
        0
    };
    if id == HostId::Generic {
        return [6, ANSWER | APPROVAL, 0];
    }
    let Some(h) = view.filter(|h| h.detected) else {
        return [0, flags, 0];
    };
    let p = &h.preflight;
    let plugin = id == HostId::Dsh;
    let issue = if p.disabled == Some(true) {
        if plugin {
            2
        } else {
            1
        }
    } else if p.exists && !p.readable {
        3
    } else if !p.valid && (p.exists || p.issue.is_some()) {
        4
    } else if !plugin && !p.writable {
        5
    } else if p.issue.is_some() || h.status == "error" {
        6
    } else if !plugin && !h.probe_ok {
        7
    } else if p.version_warning.is_some() {
        8
    } else if p.approval_hint.is_some() {
        9
    } else {
        0
    };
    let mode = if matches!(issue, 1..=8) {
        5
    } else if !h.installed {
        1
    } else if !h.interactive && !plugin {
        2
    } else if plugin {
        4
    } else {
        3
    };
    if matches!(mode, 3 | 4) {
        if h.capabilities.answer {
            flags |= ANSWER;
        }
        if h.capabilities.approval {
            flags |= APPROVAL;
        }
        if h.capabilities.tool_gate {
            flags |= TOOL_GATE;
        }
    }
    if matches!(mode, 2..=4) && h.status != "connected" {
        flags |= WAITING;
    }
    [mode, flags, issue]
}

fn encode(views: &[HostView], proxy: bool) -> Vec<u8> {
    HOSTS
        .iter()
        .flat_map(|&id| describe(id, views.iter().find(|v| v.id == id.as_str()), proxy))
        .collect()
}

// One in-flight probe per connection. A new screen supersedes an older nonce.
#[derive(Default)]
pub(super) struct StatusQuery {
    pending: Option<[u8; 4]>,
    cache: Option<(Instant, Vec<u8>)>,
    job: Option<JoinHandle<Vec<u8>>>,
}

impl StatusQuery {
    pub fn request(&mut self, state: &Arc<AppState>, data: &[u8]) -> bool {
        let [a, b, c, d, refresh @ 0..=1] = *data else {
            return false;
        };
        if [a, b, c, d] == [0; 4] {
            return false;
        }
        self.pending = Some([a, b, c, d]);
        if self.job.is_none()
            && !self.cache.as_ref().is_some_and(|(time, _)| {
                time.elapsed() < Duration::from_secs(if refresh == 1 { 1 } else { 5 })
            })
        {
            let state = state.clone();
            self.job = Some(tokio::task::spawn_blocking(move || {
                encode(
                    &hosts::list(&state),
                    state.settings.get().settings.codex_app_server_interactions,
                )
            }));
        }
        true
    }

    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    pub async fn poll(&mut self) -> Option<Vec<u8>> {
        let mut reply = self.pending?.to_vec();
        if let Some(job) = &self.job {
            if !job.is_finished() {
                return None;
            }
            self.cache = self.job.take()?.await.ok().map(|v| (Instant::now(), v));
        }
        self.pending = None;
        reply.extend(&self.cache.as_ref()?.1);
        Some(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosts::HostCapabilities;
    #[test]
    fn status_is_fixed_size_and_proxy_does_not_enable_hooks() {
        let b = encode(&[], true);
        assert_eq!(b.len(), 24);
        assert_eq!(&b[3..6], &[0, PROXY, 0]);
        assert_eq!(&b[18..21], &[6, 3, 0]);
        assert_eq!(&b[21..], &[0, 0, 0]);
    }
    #[test]
    fn disabled_stale_or_reminder_only_hosts_do_not_advertise_approval() {
        let mut h = HostView {
            id: "gemini".into(),
            name: String::new(),
            surfaces: vec![],
            detected: true,
            installed: true,
            config_path: Some("private path".into()),
            status: "connected".into(),
            note: None,
            events: vec![],
            capabilities: HostCapabilities {
                answer: false,
                approval: false,
                tool_gate: true,
                notify: true,
                observe: true,
            },
            interactive: true,
            preflight: islet_hosts::Preflight {
                writable: true,
                valid: true,
                current: true,
                ..Default::default()
            },
            last_seen: Some(1),
            probe_ok: true,
        };
        let describe = |h: &HostView| super::describe(HostId::Gemini, Some(h), true);
        assert_eq!(describe(&h), [3, TOOL_GATE, 0]);
        h.interactive = false;
        assert_eq!(describe(&h), [2, 0, 0]);
        h.interactive = true;
        h.preflight.disabled = Some(true);
        assert_eq!(describe(&h), [5, 0, 1]);
        h.preflight.disabled = Some(false);
        h.preflight.version_warning = Some("old");
        assert_eq!(describe(&h), [5, 0, 8]);
    }
}
