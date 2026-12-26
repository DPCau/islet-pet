//! Geometry and timers for a compact menu-bar island, in logical points.
use crate::display::{
    geometry::{Display, Rect},
    IslandDisplaySettings,
};
use crate::island_animation::IslandFrame;
use std::time::{Duration, Instant};

const PAD: f64 = 14.;
const MIN_PAD: f64 = 4.;
const BETWEEN: f64 = 16.;
const MIN_BETWEEN: f64 = 6.;
const ICON_GAP: f64 = 3.;
const LABEL_GAP: f64 = 6.;
const MORE: f64 = 16.;
const DOT: f64 = 7.;
pub const STATUS_HEIGHT: f64 = 32.;

/// Briefly show a calibrated island, optionally replaying a menu visit on it.
/// The preview uses the normal hover timers, without moving the system pointer.
pub struct DisplayPreview {
    pub display: String,
    enter: Option<Instant>,
    leave: Option<Instant>,
    until: Instant,
}

impl DisplayPreview {
    pub fn geometry(display: &str, now: Instant) -> Self {
        Self {
            display: display.into(),
            enter: None,
            leave: None,
            until: now + Duration::from_secs(3),
        }
    }

    pub fn menu(display: &str, now: Instant, prefs: &IslandDisplaySettings) -> Self {
        let ms = |n: u16| Duration::from_millis(n.into());
        let movement = ms(prefs.menu_move_ms.unwrap_or(240));
        let enter = now + ms(400);
        let leave = enter + ms(prefs.menu_enter_delay_ms.unwrap_or(0)) + movement + ms(700);
        let until = leave + ms(prefs.menu_exit_delay_ms.unwrap_or(200)) + movement + ms(500);
        Self {
            display: display.into(),
            enter: Some(enter),
            leave: Some(leave),
            until,
        }
    }

    pub fn due(&self, now: Instant) -> bool {
        self.enter.or(self.leave).unwrap_or(self.until) <= now
    }

    pub fn advance(&mut self, now: Instant) -> bool {
        if self.enter.is_some_and(|time| time <= now) {
            self.enter = None;
        }
        if self.leave.is_some_and(|time| time <= now) {
            self.leave = None;
        }
        now < self.until
    }

    pub fn in_menu(&self) -> bool {
        self.enter.is_none() && self.leave.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowMetrics {
    pub label: f64,
    pub meta: f64,
    pub icons: usize,
    pub pending_dot: bool,
}

#[derive(Debug)]
pub struct RowLayout {
    pub label: Rect,
    pub meta: Rect,
    pub icons: Vec<Rect>,
    pub more: Option<Rect>,
    pub dot: Option<Rect>,
}

fn group_width(count: usize, size: f64, more: bool) -> f64 {
    let icons = count as f64 * size + count.saturating_sub(1) as f64 * ICON_GAP;
    icons
        + if more {
            MORE + if count > 0 { ICON_GAP } else { 0. }
        } else {
            0.
        }
}

impl RowMetrics {
    fn dot_space(self) -> f64 {
        if self.pending_dot {
            DOT
        } else {
            0.
        }
    }

    pub fn preferred_width(self, height: f64) -> f64 {
        let icons = group_width(self.icons, (height - 4.).clamp(12., 16.), false);
        let gap = if self.icons > 0 { LABEL_GAP } else { 0. };
        let width = PAD * 2. + icons + gap + self.label + self.dot_space() + BETWEEN + self.meta;
        // Even widths keep each edge on a pixel on both 1x and 2x screens.
        (width / 2.).ceil() * 2.
    }

    pub fn fits_text(self, width: f64) -> bool {
        width >= self.label + self.meta + self.dot_space() + MIN_PAD * 2. + MIN_BETWEEN
    }

    /// Always one line, including the tall status strip underneath a camera.
    /// Preserve the two text values before spending space on platform marks.
    pub fn layout(self, width: f64, height: f64, scale: f64) -> RowLayout {
        let align = |n: f64| (n * scale).round() / scale;
        let text = self.label + self.meta + self.dot_space();
        let pad = ((width - text - MIN_BETWEEN) / 2.).clamp(MIN_PAD, PAD);
        let span = width - 2. * pad;
        // Spend the flexible middle gap before dropping a platform.
        let min_group =
            group_width(self.icons, 12., false) + if self.icons > 0 { LABEL_GAP } else { 0. };
        let between = (span - text - min_group).clamp(MIN_BETWEEN, BETWEEN);
        let available = span - text - between - LABEL_GAP;
        let mut size = (height - 4.).clamp(12., 16.).floor();
        let mut count = self.icons;
        while size > 12. && group_width(count, size, false) > available {
            size -= 1.;
        }
        while count > 0 && group_width(count, size, count < self.icons) > available {
            count -= 1;
        }
        let more = count < self.icons && available >= MORE;
        let group = group_width(count, size, more);
        let start = pad + group + if group > 0. { LABEL_GAP } else { 0. };
        let room = (width - pad - start - between - self.dot_space()).max(0.);
        // Keep percentages and counts intact when the main label must truncate.
        let meta_width = self.meta.min(room - self.label.min(room * 0.4));
        let label_width = self.label.min(room - meta_width);
        let mid_y = height / 2.;
        let field = |x, w| Rect {
            x,
            y: align(mid_y - 7.),
            w,
            h: 14.,
        };
        let icons = (0..count)
            .map(|i| Rect {
                x: align(pad + (size + ICON_GAP) * i as f64),
                y: align(mid_y - size / 2.),
                w: size,
                h: size,
            })
            .collect();
        RowLayout {
            icons,
            more: more.then(|| field(pad + group - MORE, MORE)),
            label: field(start, label_width),
            meta: field(width - pad - meta_width, meta_width),
            dot: self.pending_dot.then(|| Rect {
                x: align(start + label_width + 3.),
                y: align(mid_y - 2.),
                w: 4.,
                h: 4.,
            }),
        }
    }
}

/// Measure a delay from initial entry, even if settings change or progress
/// events keep arriving. Only wake the run loop when a deadline is reached.
#[derive(Default)]
struct Delay {
    since: Option<Instant>,
    deadline: Option<Instant>,
}

impl Delay {
    fn elapsed(&mut self, now: Instant, waiting: bool, ms: u16) -> bool {
        if waiting {
            let start = *self.since.get_or_insert(now);
            let deadline = start + Duration::from_millis(ms.into());
            if now < deadline {
                self.deadline = Some(deadline);
                return false;
            }
        }
        *self = Self::default();
        waiting
    }

    fn due(&self, now: Instant) -> bool {
        self.deadline.is_some_and(|t| t <= now)
    }
}

#[derive(Default)]
pub struct CompactState {
    pub retracted: bool,
    pub lowered: Rect,
    menu: Delay,
    shrink: Delay,
    width: Option<f64>,
    limits: Option<(f64, f64)>,
}

impl CompactState {
    pub fn position(
        &mut self,
        now: Instant,
        display: &Display,
        prefs: &IslandDisplaySettings,
        required: f64,
    ) -> Rect {
        let body = if display.camera.is_some() {
            self.shrink = Delay::default();
            self.width = None;
            display.island(prefs)
        } else {
            display.island_with_width(prefs, self.width(now, required, prefs))
        };
        let bar_bottom = display.frame.top() - display.bar;
        let (top, h) = if display.camera.is_some() {
            (body.y.min(bar_bottom), STATUS_HEIGHT)
        } else {
            (bar_bottom - prefs.menu_gap.unwrap_or(6.), body.h)
        };
        self.lowered = display.frame.contain(Rect {
            y: top - h,
            h,
            ..body
        });
        body
    }

    pub fn target(
        &self,
        display: &Display,
        body: Rect,
        prefs: &IslandDisplaySettings,
        active: bool,
    ) -> IslandFrame {
        let radius = prefs.radius.unwrap_or(if display.camera.is_some() {
            12.
        } else {
            body.h / 2.
        });
        let Some(camera) = display.camera else {
            return IslandFrame::compact(if self.retracted { self.lowered } else { body }, radius);
        };
        let wing = if active && !self.retracted {
            prefs
                .wing
                .unwrap_or(56.)
                .min(body.x - display.frame.x)
                .min(display.frame.right() - body.right())
        } else {
            0.
        };
        let show_status = self.retracted || (active && wing < 40.);
        let down = if show_status {
            body.y - self.lowered.y
        } else if active {
            prefs.down.unwrap_or(4.)
        } else {
            0.
        };
        let mut frame = IslandFrame::compact(
            Rect {
                x: body.x - wing,
                y: body.y - down,
                w: body.w + 2. * wing,
                h: body.h + down,
            },
            radius,
        );
        if wing >= 40. {
            frame.wings = 1.;
        }
        if show_status {
            frame.status = 1.;
        }
        if self.retracted && (body.x != camera.x || body.w != camera.w) {
            frame.menu_clip = 1.;
        }
        frame
    }

    pub fn due(&self, now: Instant) -> bool {
        self.menu.due(now) || self.shrink.due(now)
    }

    pub fn hover(
        &mut self,
        now: Instant,
        in_menu: bool,
        in_status: bool,
        prefs: &IslandDisplaySettings,
    ) -> bool {
        let retract = in_menu || (self.retracted && in_status);
        let delay = if retract {
            prefs.menu_enter_delay_ms.unwrap_or(0)
        } else {
            prefs.menu_exit_delay_ms.unwrap_or(200)
        };
        let changed = self.menu.elapsed(now, self.retracted != retract, delay);
        if changed {
            self.retracted = retract;
        }
        changed
    }

    pub fn width(
        &mut self,
        now: Instant,
        required: f64,
        prefs: &IslandDisplaySettings,
    ) -> Option<f64> {
        let limits = prefs.width_limits();
        if limits != self.limits {
            self.limits = limits;
            self.width = None;
            self.shrink = Delay::default();
        }
        let (min, max) = limits?;
        let wanted = required.clamp(min, max);
        let current = self.width.get_or_insert(wanted);
        let shrink =
            self.shrink
                .elapsed(now, wanted < *current, prefs.shrink_delay_ms.unwrap_or(400));
        if wanted > *current || shrink {
            *current = wanted;
        }
        Some(*current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(notch: bool) -> Display {
        let frame = Rect {
            x: -1920.,
            y: -80.,
            w: 1920.,
            h: 1080.,
        };
        Display {
            id: "screen".into(),
            name: "screen".into(),
            frame,
            work: frame,
            bar: if notch { 32. } else { 30. },
            camera: notch.then_some(Rect {
                x: frame.center() - 89.5,
                y: 968.,
                w: 179.,
                h: 32.,
            }),
            scale: 2.,
            main: false,
            built_in: notch,
        }
    }

    fn timeline() -> impl Fn(u64) -> Instant {
        let start = Instant::now();
        move |ms| start + Duration::from_millis(ms)
    }

    #[test]
    fn capsule_and_lower_camera_row_have_the_same_end_insets_and_baseline() {
        let metrics = RowMetrics {
            label: 33.,
            meta: 33.,
            icons: 1,
            pending_dot: false,
        };
        for (w, h) in [(144., 26.), (182., 26.), (179., 32.)] {
            let layout = metrics.layout(w, h, 2.);
            let icon = layout.icons[0];
            assert_eq!(icon.x, 14.);
            assert_eq!(w - layout.meta.right(), icon.x);
            assert_eq!(icon.right() + 6., layout.label.x);
            assert_eq!(layout.label.y, layout.meta.y);
            assert_eq!(icon.y + icon.h / 2., layout.label.y + layout.label.h / 2.);
            assert_eq!(layout.meta.w, 33.);
        }
        assert_eq!(
            RowMetrics {
                icons: 6,
                meta: 22.,
                ..metrics
            }
            .preferred_width(26.),
            216.
        );
    }

    #[test]
    fn constrained_rows_keep_the_progress_and_fold_extra_icons() {
        let mut row = RowMetrics {
            label: 33.,
            meta: 33.,
            icons: 1,
            pending_dot: false,
        };
        assert!(row.fits_text(80.));
        let narrow = row.layout(80., 26., 2.);
        assert!(narrow.icons.is_empty());
        assert_eq!((narrow.label.w, narrow.meta.w), (33., 33.));
        row.icons = 8;
        row.meta = 22.;
        let folded = row.layout(179., 32., 2.);
        assert_eq!(folded.icons.len(), 4);
        assert!(folded.more.is_some());
        row.label = 44.;
        row.meta = 30.;
        row.pending_dot = true;
        assert!(!row.fits_text(80.));
        assert_eq!(row.layout(80., 26., 2.).meta.w, 30.);
    }

    #[test]
    fn localized_rows_fit_at_preferred_width_and_never_overlap_when_constrained() {
        for scale in [1., 2.] {
            for height in [16., 22., 26., 27., 32., 80.] {
                for (label, meta) in [(33., 33.), (33., 22.), (44., 43.), (45., 60.), (66., 7.)] {
                    for icons in 0..=8 {
                        for pending_dot in [false, true] {
                            let metrics = RowMetrics {
                                label,
                                meta,
                                icons,
                                pending_dot,
                            };
                            let ideal = metrics.preferred_width(height);
                            let natural = metrics.layout(ideal, height, scale);
                            assert_eq!(natural.icons.len(), icons);
                            assert_eq!((natural.label.w, natural.meta.w), (label, meta));
                            assert!(natural.more.is_none());
                            for width in [80., 94., 120., 144., 179., 182., 211., 280., 480.] {
                                let row = metrics.layout(width, height, scale);
                                let mut previous = 0.;
                                for r in row
                                    .icons
                                    .iter()
                                    .copied()
                                    .chain(row.more)
                                    .chain([row.label])
                                    .chain(row.dot)
                                    .chain([row.meta])
                                {
                                    assert!(
                                        r.x >= previous && r.right() <= width && r.w > 0.,
                                        "{row:?}"
                                    );
                                    assert!(r.y >= 0. && r.top() <= height);
                                    previous = r.right();
                                }
                                let first =
                                    row.icons.first().copied().or(row.more).unwrap_or(row.label);
                                assert!((first.x - (width - row.meta.right())).abs() <= 0.5);
                                assert_eq!(row.dot.is_some(), pending_dot);
                                if row.more.is_some() {
                                    assert!(row.icons.len() < icons);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn shrink_uses_the_latest_width_without_restarting_or_losing_the_deadline() {
        let t = timeline();
        let mut state = CompactState::default();
        let mut prefs = IslandDisplaySettings::default();
        assert_eq!(state.width(t(0), 110., &prefs), Some(144.));
        assert_eq!(state.width(t(1), 350., &prefs), Some(280.));
        assert_eq!(state.width(t(10), 210., &prefs), Some(280.));
        assert_eq!(state.width(t(395), 170., &prefs), Some(280.));
        assert!(!state.due(t(409)) && state.due(t(410)));
        assert_eq!(state.width(t(410), 172., &prefs), Some(172.));
        assert!(!state.due(t(410)));
        state.width(t(500), 144., &prefs);
        state.width(t(899), 172., &prefs);
        assert!(!state.due(t(900)));
        state.width(t(901), 100., &prefs);
        prefs.shrink_delay_ms = Some(50);
        assert_eq!(state.width(t(951), 100., &prefs), Some(144.));
        prefs.shrink_delay_ms = Some(0);
        state.width(t(952), 260., &prefs);
        assert_eq!(state.width(t(953), 120., &prefs), Some(144.));
    }

    #[test]
    fn adaptive_and_fixed_width_respect_each_screen_and_its_calibrated_center() {
        let now = Instant::now();
        let external = screen(false);
        let internal = screen(true);
        let mut a = CompactState::default();
        let mut b = CompactState::default();
        let mut prefs = IslandDisplaySettings {
            offset: Some(-72.),
            width: Some(182.),
            min_width: Some(154.),
            max_width: Some(240.),
            menu_gap: Some(18.),
            ..Default::default()
        };
        assert_eq!(a.position(now, &external, &prefs, 350.).w, 182.);
        prefs.adaptive_width = Some(true);
        for (required, w) in [(100., 154.), (210., 210.), (350., 240.)] {
            let body = a.position(now, &external, &prefs, required);
            assert_eq!(body.center(), external.frame.center() - 72.);
            assert_eq!(body.w, w);
            assert_eq!(a.lowered.center(), body.center());
            assert_eq!(a.lowered.top(), 952.);
            assert_eq!(a.lowered.w, w);
            let camera = b.position(now, &internal, &IslandDisplaySettings::default(), required);
            assert_eq!(Some(camera), internal.camera);
            assert_eq!(b.lowered.top(), camera.y);
            assert_eq!(b.lowered.h, STATUS_HEIGHT);
        }
        a.position(now, &external, &prefs, 130.);
        prefs.adaptive_width = Some(false);
        assert_eq!(a.position(now, &external, &prefs, 200.).w, 182.);
        assert!(!a.due(now + Duration::from_secs(2)));
        assert!(a.hover(now, true, false, &prefs));
        assert!(!b.retracted);
    }

    #[test]
    fn menu_entry_exit_and_shrinking_have_independent_cancellable_deadlines() {
        let t = timeline();
        let mut state = CompactState::default();
        let mut prefs = IslandDisplaySettings {
            menu_enter_delay_ms: Some(150),
            menu_exit_delay_ms: Some(600),
            ..Default::default()
        };
        assert!(!state.hover(t(0), true, false, &prefs));
        assert!(!state.hover(t(149), false, true, &prefs));
        assert!(!state.due(t(150)));
        state.hover(t(200), true, false, &prefs);
        state.width(t(201), 220., &prefs);
        state.width(t(202), 144., &prefs);
        assert!(!state.due(t(349)) && state.due(t(350)));
        assert!(state.hover(t(350), true, false, &prefs) && state.retracted);
        assert!(!state.hover(t(351), false, true, &prefs));
        state.hover(t(400), false, false, &prefs);
        assert!(state.due(t(602)));
        assert_eq!(state.width(t(602), 144., &prefs), Some(144.));
        assert!(!state.due(t(999)));
        state.hover(t(999), false, true, &prefs);
        assert!(!state.due(t(1000)) && state.retracted);
        state.hover(t(1010), false, false, &prefs);
        assert!(state.due(t(1610)) && state.hover(t(1610), false, false, &prefs));
        assert!(!state.retracted);
        prefs.menu_enter_delay_ms = Some(0);
        prefs.menu_exit_delay_ms = Some(0);
        assert!(state.hover(t(1611), true, false, &prefs));
        assert!(state.hover(t(1612), false, false, &prefs));
        assert!(!state.due(t(2000)));
    }

    #[test]
    fn preview_wakes_for_both_edges_including_when_the_pointer_does_not_move() {
        let t = timeline();
        let prefs = IslandDisplaySettings {
            menu_enter_delay_ms: Some(1000),
            menu_exit_delay_ms: Some(2000),
            menu_move_ms: Some(1000),
            ..Default::default()
        };
        let mut preview = DisplayPreview::menu("flat", t(0), &prefs);
        assert_eq!(preview.display, "flat");
        assert!(!preview.due(t(399)) && preview.due(t(400)));
        assert!(preview.advance(t(400)) && preview.in_menu());
        assert!(!preview.due(t(3099)) && preview.due(t(3100)));
        assert!(preview.advance(t(3100)) && !preview.in_menu());
        assert!(!preview.due(t(6599)) && preview.due(t(6600)));
        assert!(!preview.advance(t(6600)));
        let size = DisplayPreview::geometry("built-in", t(0));
        assert!(!size.in_menu() && size.due(t(3000)));
    }
}
