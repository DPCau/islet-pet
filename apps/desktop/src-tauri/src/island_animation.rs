//! Sample the current frame before retargeting a window transition.
use crate::{display::geometry::Rect, settings::IslandMotion};
use std::time::Instant;

#[derive(Default)]
pub struct FrameTransition {
    target: Option<Rect>,
    start: Option<(Instant, Rect)>,
    motion: IslandMotion,
}

impl FrameTransition {
    pub fn running(&self) -> bool {
        self.start.is_some()
    }

    pub fn update(&mut self, now: Instant, target: Rect, motion: IslandMotion) -> Rect {
        let current = self.sample(now);
        if self.target != Some(target) || self.motion != motion {
            self.target = Some(target);
            self.motion = motion;
            self.start = current
                .filter(|frame| *frame != target)
                .map(|frame| (now, frame));
        }
        self.sample(now).unwrap_or(target)
    }

    pub fn reset(&mut self, frame: Rect) {
        self.target = Some(frame);
        self.start = None;
    }

    fn sample(&mut self, now: Instant) -> Option<Rect> {
        let target = self.target?;
        let duration = match self.motion {
            IslandMotion::Off => 0.,
            IslandMotion::Reduced => 0.14,
            IslandMotion::Spring => 0.38,
        };
        let frame = match self.start {
            Some((since, initial)) if now.duration_since(since).as_secs_f64() < duration => {
                let t = now.duration_since(since).as_secs_f64() / duration;
                let progress = if self.motion == IslandMotion::Spring {
                    // Underdamped step response, with one visible overshoot of about 4.5%.
                    let phase = 7.3 * t;
                    1. - (-7.2 * t).exp() * (phase.cos() + (7.2 / 7.3) * phase.sin())
                } else {
                    t * t * (3. - 2. * t)
                };
                let lerp = |a, b| a + (b - a) * progress;
                let w = f64::max(1., lerp(initial.w, target.w));
                let h = f64::max(1., lerp(initial.h, target.h));
                Rect {
                    x: lerp(initial.center(), target.center()) - w / 2.,
                    y: lerp(initial.top(), target.top()) - h,
                    w,
                    h,
                }
            }
            _ => {
                self.start = None;
                target
            }
        };
        Some(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn reversal_preserves_current_frame_and_off_finishes_immediately() {
        let a = Rect {
            x: 20.,
            y: 68.,
            w: 60.,
            h: 32.,
        };
        let b = Rect {
            x: 10.,
            y: 36.,
            w: 80.,
            h: 64.,
        };
        let now = Instant::now();
        let halfway = now + Duration::from_millis(100);
        let mut frame = FrameTransition::default();
        frame.reset(a);
        frame.update(now, b, IslandMotion::Spring);
        let displayed = frame.update(halfway, b, IslandMotion::Spring);
        assert_eq!(displayed.top(), 100.);
        assert!(displayed.h > a.h);
        assert_eq!(frame.update(halfway, a, IslandMotion::Spring), displayed);
        assert_eq!(frame.update(halfway, a, IslandMotion::Off), a);
        assert!(!frame.running());
    }

    #[test]
    fn spring_overshoots_and_reduced_motion_stays_within_the_endpoints() {
        let now = Instant::now();
        let start = Rect {
            x: 0.,
            y: 80.,
            w: 100.,
            h: 20.,
        };
        let end = Rect {
            y: 40.,
            h: 60.,
            ..start
        };
        for (motion, duration) in [(IslandMotion::Spring, 380), (IslandMotion::Reduced, 140)] {
            let mut frames = FrameTransition::default();
            frames.reset(start);
            frames.update(now, end, motion);
            let mut max_height = start.h;
            for ms in 1..=duration {
                let frame = frames.update(now + Duration::from_millis(ms), end, motion);
                assert_eq!(frame.top(), 100.);
                if motion == IslandMotion::Reduced {
                    assert!(frame.h >= max_height);
                }
                max_height = max_height.max(frame.h);
            }
            if motion == IslandMotion::Spring {
                assert!((61.2..=62.).contains(&max_height));
            } else {
                assert_eq!(max_height, end.h);
            }
            assert!(!frames.running());
        }
    }
}
