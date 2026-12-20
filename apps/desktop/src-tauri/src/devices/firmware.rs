//! Local walkthrough of a companion update. This service has no device transport.

use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

const BOARD: &str = "waveshare-p4-4.3";
const LAYOUT: &str = "landscape";
const BASELINE: u32 = version_code(0, 2, 1);
const TARGET: u32 = version_code(0, 3, 0);
const PREPARE: Duration = Duration::from_secs(1);
const TRANSFER: Duration = Duration::from_secs(12);
const VERIFY: Duration = Duration::from_secs(2);
const ACTIVATE: Duration = Duration::from_secs(1);

const fn version_code(major: u32, minor: u32, patch: u32) -> u32 {
    major * 1_000_000 + minor * 1_000 + patch
}

fn version_label(code: u32) -> String {
    format!(
        "{}.{}.{}",
        code / 1_000_000,
        code / 1_000 % 1_000,
        code % 1_000
    )
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum FirmwareAction {
    Start,
    Pause,
    Resume,
    Activate,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    Idle,
    Preparing,
    Transferring,
    Paused,
    Verifying,
    Ready,
    Activating,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FirmwareStatus {
    board: &'static str,
    layout: &'static str,
    current_version: String,
    target_version: String,
    phase: Phase,
    progress: u8,
    reason: Option<&'static str>,
    actions: &'static [FirmwareAction],
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Confirmed {
    board: String,
    layout: String,
    version_code: u32,
}

struct Simulation {
    current: u32,
    phase: Phase,
    entered: Instant,
    transferred: Duration,
    storage_error: bool,
}

pub(crate) struct FirmwareSimulation {
    path: PathBuf,
    state: Mutex<Simulation>,
}

impl FirmwareSimulation {
    pub(crate) fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("companion-firmware-simulation.json");
        let (current, storage_error) = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Confirmed>(&bytes) {
                Ok(record)
                    if record.board == BOARD
                        && record.layout == LAYOUT
                        && record.version_code >= BASELINE =>
                {
                    (record.version_code, false)
                }
                _ => (BASELINE, true),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => (BASELINE, false),
            Err(_) => (BASELINE, true),
        };
        let phase = if storage_error {
            Phase::Failed
        } else if current == TARGET {
            Phase::Completed
        } else {
            Phase::Idle
        };
        Self {
            path,
            state: Mutex::new(Simulation {
                current,
                phase,
                entered: Instant::now(),
                transferred: Duration::ZERO,
                storage_error,
            }),
        }
    }

    pub(crate) fn status(&self) -> FirmwareStatus {
        let mut state = self.state.lock().unwrap();
        let now = Instant::now();
        self.advance(&mut state, now);
        state.view(now)
    }

    pub(crate) fn act(&self, action: FirmwareAction) -> Result<FirmwareStatus, String> {
        let mut state = self.state.lock().unwrap();
        self.apply(&mut state, action, Instant::now())
    }

    fn apply(
        &self,
        state: &mut Simulation,
        action: FirmwareAction,
        now: Instant,
    ) -> Result<FirmwareStatus, String> {
        self.advance(state, now);
        if !state.actions().contains(&action) {
            return Err("当前模拟阶段无法执行该操作，请刷新状态".into());
        }
        state.phase = match action {
            FirmwareAction::Start => {
                state.transferred = Duration::ZERO;
                Phase::Preparing
            }
            FirmwareAction::Pause => {
                state.transferred = state.elapsed_transfer(now);
                Phase::Paused
            }
            FirmwareAction::Resume => Phase::Transferring,
            FirmwareAction::Activate => Phase::Activating,
            FirmwareAction::Cancel => Phase::Cancelled,
        };
        state.entered = now;
        Ok(state.view(now))
    }

    fn advance(&self, state: &mut Simulation, now: Instant) {
        loop {
            let (phase, duration) = match state.phase {
                Phase::Preparing => (Phase::Transferring, PREPARE),
                Phase::Transferring => (Phase::Verifying, TRANSFER - state.transferred),
                Phase::Verifying => (Phase::Ready, VERIFY),
                Phase::Activating => (Phase::Completed, ACTIVATE),
                _ => break,
            };
            let deadline = state.entered + duration;
            if now < deadline {
                break;
            }
            state.entered = deadline;
            state.phase = phase;
            if phase == Phase::Completed {
                let confirmed = Confirmed {
                    board: BOARD.into(),
                    layout: LAYOUT.into(),
                    version_code: TARGET,
                };
                if state.current < TARGET
                    && crate::settings::write_private_json(&self.path, &confirmed).is_ok()
                {
                    state.current = TARGET;
                } else {
                    state.phase = Phase::Failed;
                }
            }
        }
    }
}

impl Simulation {
    fn elapsed_transfer(&self, now: Instant) -> Duration {
        self.transferred + now.saturating_duration_since(self.entered)
    }

    fn actions(&self) -> &'static [FirmwareAction] {
        use FirmwareAction::*;
        if self.storage_error || self.current >= TARGET {
            return &[];
        }
        match self.phase {
            Phase::Idle | Phase::Cancelled | Phase::Failed => &[Start],
            Phase::Preparing | Phase::Verifying => &[Cancel],
            Phase::Transferring => &[Pause, Cancel],
            Phase::Paused => &[Resume, Cancel],
            Phase::Ready => &[Activate, Cancel],
            Phase::Activating | Phase::Completed => &[],
        }
    }

    fn view(&self, now: Instant) -> FirmwareStatus {
        let progress = |elapsed: Duration| (elapsed.as_millis() * 100 / TRANSFER.as_millis()) as u8;
        let reason = match self.phase {
            Phase::Failed if self.storage_error => Some("无法读取已确认的模拟版本"),
            Phase::Failed => Some("保存模拟版本失败，可以重新开始"),
            Phase::Idle if self.current > TARGET => Some("目标版本较旧，已阻止降级"),
            Phase::Paused => Some("已保留模拟传输进度"),
            Phase::Ready => Some("模拟校验通过，等待确认激活"),
            _ => None,
        };
        FirmwareStatus {
            board: BOARD,
            layout: LAYOUT,
            current_version: if self.storage_error {
                "未知".into()
            } else {
                version_label(self.current)
            },
            target_version: version_label(TARGET),
            phase: self.phase,
            progress: match self.phase {
                Phase::Transferring => progress(self.elapsed_transfer(now)),
                Phase::Paused => progress(self.transferred),
                Phase::Verifying | Phase::Ready | Phase::Activating | Phase::Completed => 100,
                _ => 0,
            },
            reason,
            actions: self.actions(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_and_resumes_then_persists_only_after_activation() {
        let dir = tempfile::tempdir().unwrap();
        let service = FirmwareSimulation::load(dir.path());
        let mut state = service.state.lock().unwrap();
        let start = state.entered;
        let at = |seconds| start + Duration::from_secs(seconds);
        let act = |state: &mut Simulation, action, seconds| {
            service.apply(state, action, at(seconds)).unwrap()
        };

        assert_eq!(
            act(&mut state, FirmwareAction::Start, 0).phase,
            Phase::Preparing
        );
        assert!(service
            .apply(&mut state, FirmwareAction::Activate, at(2))
            .is_err());
        let paused = act(&mut state, FirmwareAction::Pause, 5);
        assert_eq!((paused.phase, paused.progress), (Phase::Paused, 33));
        assert_eq!(state.view(at(20)).progress, 33);
        assert_eq!(act(&mut state, FirmwareAction::Resume, 20).progress, 33);
        service.advance(&mut state, at(28));
        assert_eq!(state.phase, Phase::Verifying);
        service.advance(&mut state, at(30));
        assert_eq!(state.phase, Phase::Ready);
        assert!(!service.path.exists());
        assert_eq!(
            act(&mut state, FirmwareAction::Activate, 30).phase,
            Phase::Activating
        );
        assert!(!service.path.exists());
        service.advance(&mut state, at(31));
        assert_eq!(state.phase, Phase::Completed);
        let reopened = FirmwareSimulation::load(dir.path()).status();
        assert_eq!(reopened.current_version, "0.3.0");
        assert_eq!(reopened.phase, Phase::Completed);
        assert!(reopened.actions.is_empty());
    }

    #[test]
    fn cancels_and_does_not_overwrite_newer_or_unreadable_records() {
        let dir = tempfile::tempdir().unwrap();
        let service = FirmwareSimulation::load(dir.path());
        assert_eq!(
            service.act(FirmwareAction::Start).unwrap().phase,
            Phase::Preparing
        );
        assert_eq!(
            service.act(FirmwareAction::Cancel).unwrap().phase,
            Phase::Cancelled
        );
        assert!(!service.path.exists());
        let newer = Confirmed {
            board: BOARD.into(),
            layout: LAYOUT.into(),
            version_code: TARGET + 1,
        };
        crate::settings::write_private_json(&service.path, &newer).unwrap();
        let newer_service = FirmwareSimulation::load(dir.path());
        assert_eq!(newer_service.status().current_version, "0.3.1");
        assert!(newer_service.act(FirmwareAction::Start).is_err());
        fs::write(&service.path, b"invalid").unwrap();
        let invalid = FirmwareSimulation::load(dir.path());
        assert_eq!(invalid.status().phase, Phase::Failed);
        assert!(invalid.act(FirmwareAction::Start).is_err());
        assert_eq!(fs::read(&service.path).unwrap(), b"invalid");
    }

    #[test]
    fn failed_save_keeps_previous_version_and_allows_retry() {
        let dir = tempfile::tempdir().unwrap();
        let service = FirmwareSimulation::load(dir.path());
        fs::create_dir(&service.path).unwrap();
        let mut state = service.state.lock().unwrap();
        let started = state.entered;
        service
            .apply(&mut state, FirmwareAction::Start, started)
            .unwrap();
        let ready = started + PREPARE + TRANSFER + VERIFY;
        service
            .apply(&mut state, FirmwareAction::Activate, ready)
            .unwrap();
        service.advance(&mut state, ready + ACTIVATE);
        assert_eq!(state.phase, Phase::Failed);
        assert_eq!(state.current, BASELINE);
        assert_eq!(state.actions(), &[FirmwareAction::Start]);
    }
}
