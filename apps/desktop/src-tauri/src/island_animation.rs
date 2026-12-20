//! Keep one silhouette from the compact state through the detail view.
use crate::{display::geometry::Rect, settings::IslandMotion};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IslandFrame {
    pub bounds: Rect,
    pub radius: f64,
    pub detail: f64,
    pub opacity: f64,
    pub wings: f64,
    pub status: f64,
    pub menu_clip: f64,
}

impl IslandFrame {
    pub fn compact(bounds: Rect, radius: f64) -> Self {
        Self {
            bounds,
            radius,
            detail: 0.,
            opacity: 1.,
            wings: 0.,
            status: 0.,
            menu_clip: 0.,
        }
    }

    pub fn expanded(bounds: Rect) -> Self {
        Self {
            detail: 1.,
            ..Self::compact(bounds, 24.)
        }
    }

    pub fn detail_alpha(self) -> f64 {
        smooth((self.detail - 0.38) / 0.58)
    }

    pub fn label_alpha(self) -> f64 {
        1. - smooth(self.detail / 0.38)
    }

    fn interpolate(self, target: Self, progress: f64) -> Self {
        let from = self.bounds;
        let to = target.bounds;
        let t = progress.clamp(0., 1.);
        let lerp = |a: f64, b: f64| a + (b - a) * t;
        // Spring only outwards. A shrinking edge must never run past the camera
        // or the final compact shape, even when the other axis is growing.
        let size = |a: f64, b: f64| {
            if b > a {
                a + (b - a) * progress
            } else {
                lerp(a, b)
            }
        };
        // Give the text its full width before it fades in. On the way back,
        // hold that space until it has faded and then bring the sides in.
        let w = if self.detail == target.detail {
            size(from.w, to.w)
        } else {
            let horizontal = if target.detail > self.detail {
                1. - (1. - t).powi(3)
            } else {
                t.powi(3)
            };
            from.w + (to.w - from.w) * horizontal
        };
        let h = size(from.h, to.h);
        Self {
            bounds: Rect {
                x: lerp(from.center(), to.center()) - w / 2.,
                y: lerp(from.top(), to.top()) - h,
                w,
                h,
            },
            radius: lerp(self.radius, target.radius),
            detail: lerp(self.detail, target.detail),
            opacity: lerp(self.opacity, target.opacity),
            wings: lerp(self.wings, target.wings),
            status: lerp(self.status, target.status),
            menu_clip: lerp(self.menu_clip, target.menu_clip),
        }
    }
}

pub fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[derive(Default)]
pub struct FrameTransition {
    target: Option<IslandFrame>,
    start: Option<(Instant, IslandFrame)>,
    motion: IslandMotion,
}

impl FrameTransition {
    pub fn running(&self) -> bool {
        self.start.is_some()
    }

    pub fn update(
        &mut self,
        now: Instant,
        target: IslandFrame,
        motion: IslandMotion,
    ) -> IslandFrame {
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

    pub fn reset(&mut self, frame: IslandFrame) {
        self.target = Some(frame);
        self.start = None;
    }

    fn sample(&mut self, now: Instant) -> Option<IslandFrame> {
        let target = self.target?;
        let Some((since, initial)) = self.start else {
            return Some(target);
        };
        let growing = target.detail >= initial.detail
            && (target.bounds.h > initial.bounds.h || target.bounds.w > initial.bounds.w);
        let duration = match self.motion {
            IslandMotion::Off => 0.,
            IslandMotion::Reduced => 0.14,
            IslandMotion::Spring if growing => 0.38,
            IslandMotion::Spring => 0.28,
        };
        let elapsed = now.saturating_duration_since(since).as_secs_f64();
        if elapsed >= duration {
            self.start = None;
            return Some(target);
        }
        let t = elapsed / duration;
        let progress = if self.motion == IslandMotion::Spring && growing {
            let phase = 7.3 * t;
            let response = 1. - (-7.2 * t).exp() * (phase.cos() + (7.2 / 7.3) * phase.sin());
            // Stop after the first rebound. A second, subpixel dip would briefly
            // re-create the status panel after its opacity had already reached zero.
            if phase > std::f64::consts::PI {
                response.max(1.)
            } else {
                response
            }
        } else {
            smooth(t)
        };
        Some(initial.interpolate(target, progress))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn notch_close_never_undershoots_the_current_silhouette() {
        let instant = Instant::now();
        let rect = |w, h| Rect {
            x: 735. - w / 2.,
            y: 956. - h,
            w,
            h,
        };
        let detail = IslandFrame::expanded(rect(400., 625.));
        for (width, height) in [(179., 32.), (291., 36.), (179., 65.), (520., 69.)] {
            let compact = IslandFrame::compact(rect(width, height), 12.);
            for motion in [
                IslandMotion::Spring,
                IslandMotion::Reduced,
                IslandMotion::Off,
            ] {
                let mut transition = FrameTransition::default();
                transition.reset(detail);
                let mut previous = detail;
                for tick in 0..=60 {
                    let now = instant + Duration::from_secs_f64(tick as f64 / 120.);
                    let frame = transition.update(now, compact, motion);
                    assert_eq!(frame.bounds.top(), 956.);
                    assert_eq!(frame.bounds.center(), 735.);
                    assert!((height..=previous.bounds.h).contains(&frame.bounds.h));
                    assert!((width.min(400.)..=width.max(400.)).contains(&frame.bounds.w));
                    assert!((compact.radius..=previous.radius).contains(&frame.radius));
                    assert_eq!(frame.opacity, 1.);
                    assert!(frame.detail_alpha() <= previous.detail_alpha());
                    assert!(frame.label_alpha() >= previous.label_alpha());
                    assert_eq!(frame.detail_alpha() * frame.label_alpha(), 0.);
                    previous = frame;
                }
                assert_eq!(previous, compact);
                assert!(!transition.running());
            }
        }
    }

    #[test]
    fn changing_status_or_reopening_mid_close_continues_from_the_visible_outline() {
        let now = Instant::now();
        let mut animation = FrameTransition::default();
        let detail = IslandFrame::expanded(Rect {
            x: -200.,
            y: 500.,
            w: 400.,
            h: 400.,
        });
        let mut compact = IslandFrame::compact(
            Rect {
                x: -90.,
                y: 878.,
                w: 180.,
                h: 20.,
            },
            10.,
        );
        let motion = IslandMotion::Spring;
        animation.reset(detail);
        animation.update(now, compact, motion);
        for (i, next) in [838., 878.].into_iter().enumerate() {
            let time = now + Duration::from_millis(70 * (i as u64 + 1));
            let visible = animation.update(time, compact, motion);
            compact.bounds.y = next;
            assert_eq!(animation.update(time, compact, motion), visible);
        }
        let time = now + Duration::from_millis(180);
        let visible = animation.update(time, compact, motion);
        assert_eq!(animation.update(time, detail, motion), visible);
        assert_eq!(
            animation.update(time + Duration::from_secs(1), detail, motion),
            detail
        );
    }

    #[test]
    fn status_panel_stays_gone_once_the_detail_has_faded_in() {
        let mut row = IslandFrame::compact(
            Rect {
                x: 10.,
                y: 835.,
                w: 180.,
                h: 65.,
            },
            12.,
        );
        row.status = 1.;
        row.menu_clip = 1.;
        let detail = IslandFrame::expanded(Rect {
            x: -100.,
            y: 500.,
            w: 400.,
            h: 400.,
        });
        let mut animation = FrameTransition::default();
        animation.reset(row);
        let now = Instant::now();
        let mut previous = row;
        for ms in 0..=380 {
            let frame = animation.update(
                now + Duration::from_millis(ms),
                detail,
                IslandMotion::Spring,
            );
            assert!(frame.detail >= previous.detail);
            assert!(frame.status <= previous.status && frame.menu_clip <= previous.menu_clip);
            if frame.detail_alpha() >= 0.5 {
                assert!(frame.bounds.w > 380.);
            }
            previous = frame;
        }
        assert_eq!(previous, detail);
    }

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
        let a = IslandFrame::compact(a, 12.);
        let b = IslandFrame::expanded(b);
        frame.reset(a);
        frame.update(now, b, IslandMotion::Spring);
        let displayed = frame.update(halfway, b, IslandMotion::Spring);
        assert_eq!(displayed.bounds.top(), 100.);
        assert!(displayed.bounds.h > a.bounds.h);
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
            let start = IslandFrame::compact(start, 10.);
            let end = IslandFrame::expanded(end);
            frames.reset(start);
            frames.update(now, end, motion);
            let mut max_height = start.bounds.h;
            for ms in 1..=duration {
                let frame = frames
                    .update(now + Duration::from_millis(ms), end, motion)
                    .bounds;
                assert_eq!(frame.top(), 100.);
                if motion == IslandMotion::Reduced {
                    assert!(frame.h >= max_height);
                }
                max_height = max_height.max(frame.h);
            }
            if motion == IslandMotion::Spring {
                assert!((61.2..=62.).contains(&max_height));
            } else {
                assert_eq!(max_height, end.bounds.h);
            }
            assert!(!frames.running());
        }
    }
}
