//! Display preferences and geometry in desktop points (AppKit y increases upwards).
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IslandExpandMode {
    #[default]
    Hover,
    Click,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct IslandDisplaySettings {
    pub visible: Option<bool>,
    pub expand_mode: Option<IslandExpandMode>,
    #[serde(rename = "autoExpand", skip_serializing)]
    pub(crate) _legacy_auto_expand: Option<bool>,
    pub width: Option<f64>,
    pub adaptive_width: Option<bool>,
    pub min_width: Option<f64>,
    pub max_width: Option<f64>,
    pub shrink_delay_ms: Option<u16>,
    pub menu_enter_delay_ms: Option<u16>,
    pub menu_exit_delay_ms: Option<u16>,
    pub menu_move_ms: Option<u16>,
    pub menu_gap: Option<f64>,
    pub height: Option<f64>,
    pub offset: Option<f64>,
    pub radius: Option<f64>,
    pub wing: Option<f64>,
    pub down: Option<f64>,
}

impl IslandDisplaySettings {
    pub fn patch(&mut self, patch: Self) {
        self.visible = patch.visible.or(self.visible);
        self.expand_mode = patch.expand_mode.or(self.expand_mode);
        self.width = patch.width.or(self.width);
        self.adaptive_width = patch.adaptive_width.or(self.adaptive_width);
        self.min_width = patch.min_width.or(self.min_width);
        self.max_width = patch.max_width.or(self.max_width);
        self.shrink_delay_ms = patch.shrink_delay_ms.or(self.shrink_delay_ms);
        self.menu_enter_delay_ms = patch.menu_enter_delay_ms.or(self.menu_enter_delay_ms);
        self.menu_exit_delay_ms = patch.menu_exit_delay_ms.or(self.menu_exit_delay_ms);
        self.menu_move_ms = patch.menu_move_ms.or(self.menu_move_ms);
        self.menu_gap = patch.menu_gap.or(self.menu_gap);
        self.height = patch.height.or(self.height);
        self.offset = patch.offset.or(self.offset);
        self.radius = patch.radius.or(self.radius);
        self.wing = patch.wing.or(self.wing);
        self.down = patch.down.or(self.down);
    }

    #[cfg(target_os = "macos")]
    pub fn changes_geometry(&self) -> bool {
        self.adaptive_width.is_some()
            || [
                self.width,
                self.min_width,
                self.max_width,
                self.menu_gap,
                self.height,
                self.offset,
                self.radius,
                self.wing,
                self.down,
            ]
            .iter()
            .any(Option::is_some)
    }

    pub fn sanitize(&mut self) {
        for (value, min, max) in [
            (&mut self.width, 80., 480.),
            (&mut self.min_width, 80., 480.),
            (&mut self.max_width, 80., 480.),
            (&mut self.menu_gap, 0., 32.),
            (&mut self.height, 16., 80.),
            (&mut self.offset, -160., 160.),
            (&mut self.radius, 0., 32.),
            (&mut self.wing, 0., 144.),
            (&mut self.down, 0., 48.),
        ] {
            *value = value.filter(|n| n.is_finite()).map(|n| n.clamp(min, max));
        }
        if self.min_width.unwrap_or(144.) > self.max_width.unwrap_or(280.) {
            if let Some(min) = self.min_width {
                self.max_width = Some(min);
            } else {
                self.min_width = self.max_width;
            }
        }
        self.shrink_delay_ms = self.shrink_delay_ms.map(|v| v.min(3000));
        self.menu_enter_delay_ms = self.menu_enter_delay_ms.map(|v| v.min(1000));
        self.menu_exit_delay_ms = self.menu_exit_delay_ms.map(|v| v.min(2000));
        self.menu_move_ms = self.menu_move_ms.map(|v| v.min(1000));
    }

    /// An explicit width from an older version remains fixed until opted in.
    #[cfg(any(target_os = "macos", test))]
    pub fn width_limits(&self) -> Option<(f64, f64)> {
        let min = self.min_width.unwrap_or(144.);
        self.adaptive_width
            .unwrap_or(self.width.is_none())
            .then(|| (min, self.max_width.unwrap_or(280.).max(min)))
    }
}

#[cfg(any(target_os = "macos", test))]
pub mod geometry {
    use super::IslandDisplaySettings;
    use serde::Serialize;

    #[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
    pub struct Rect {
        pub x: f64,
        pub y: f64,
        pub w: f64,
        pub h: f64,
    }

    impl Rect {
        pub fn right(self) -> f64 {
            self.x + self.w
        }
        pub fn top(self) -> f64 {
            self.y + self.h
        }
        pub fn center(self) -> f64 {
            self.x + self.w / 2.
        }
        pub fn contains(self, x: f64, y: f64) -> bool {
            self.x <= x && x < self.right() && self.y <= y && y < self.top()
        }
        /// Test the actual island silhouette, not the final WebView rectangle.
        pub fn contains_rounded(self, x: f64, y: f64, radius: f64, notch: bool) -> bool {
            if !self.contains(x, y) {
                return false;
            }
            let radius = radius.clamp(0., (self.w / 2.).min(self.h / 2.));
            let dx = x - x.clamp(self.x + radius, self.right() - radius);
            let dy = if notch {
                (y - (self.y + radius)).min(0.)
            } else {
                y - y.clamp(self.y + radius, self.top() - radius)
            };
            dx * dx + dy * dy <= radius * radius
        }
        pub fn distance(self, x: f64, y: f64) -> f64 {
            let dx = x - x.clamp(self.x, self.right());
            let dy = y - y.clamp(self.y, self.top());
            dx.hypot(dy)
        }
        pub fn contain(self, mut rect: Self) -> Self {
            rect.w = rect.w.min(self.w);
            rect.h = rect.h.min(self.h);
            rect.x = rect.x.clamp(self.x, self.right() - rect.w);
            rect.y = rect.y.clamp(self.y, self.top() - rect.h);
            rect
        }
    }

    #[cfg(test)]
    #[test]
    fn rounded_hit_test_uses_visible_bounds_and_notch_corners() {
        let frame = Rect {
            x: -1400.,
            y: 800.,
            w: 400.,
            h: 200.,
        };
        assert!(frame.contains_rounded(-1200., 801., 24., false));
        assert!(!frame.contains_rounded(-1399., 801., 24., false));
        assert!(!frame.contains_rounded(-1399., 999., 24., false));
        assert!(frame.contains_rounded(-1399., 999., 24., true));
        assert!(!frame.contains_rounded(-1200., 799., 24., true));
        assert!(!frame.contains_rounded(1200., 900., 24., true));
    }

    #[derive(Debug, Clone, PartialEq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Display {
        pub id: String,
        pub name: String,
        pub frame: Rect,
        pub work: Rect,
        pub bar: f64,
        pub camera: Option<Rect>,
        pub scale: f64,
        pub main: bool,
        pub built_in: bool,
    }

    pub fn preferred(screens: &[Display]) -> Option<&Display> {
        screens
            .iter()
            .find(|screen| screen.built_in && screen.camera.is_some())
            .or_else(|| screens.iter().find(|screen| screen.main))
            .or_else(|| screens.first())
    }

    pub fn at(screens: &[Display], x: f64, y: f64) -> Option<&Display> {
        screens
            .iter()
            .find(|screen| screen.frame.contains(x, y))
            .or_else(|| {
                screens
                    .iter()
                    .min_by(|a, b| a.frame.distance(x, y).total_cmp(&b.frame.distance(x, y)))
            })
    }

    pub fn menu_at(screens: &[Display], x: f64, y: f64) -> Option<&Display> {
        const TOLERANCE: f64 = 8.;
        // Prefer the display containing the pointer, including the lower edge of a
        // display above this one. Only extend hit areas into empty desktop space.
        if let Some(screen) = screens.iter().find(|screen| screen.frame.contains(x, y)) {
            return (y >= screen.frame.top() - screen.bar - TOLERANCE).then_some(screen);
        }
        screens
            .iter()
            .filter(|screen| {
                let frame = screen.frame;
                x >= frame.x - TOLERANCE
                    && x <= frame.right() + TOLERANCE
                    && y >= frame.top() - screen.bar - TOLERANCE
                    && y <= frame.top() + TOLERANCE
            })
            .min_by(|a, b| a.frame.distance(x, y).total_cmp(&b.frame.distance(x, y)))
    }

    impl Display {
        pub fn island(&self, settings: &IslandDisplaySettings) -> Rect {
            self.island_with_width(settings, None)
        }

        pub fn island_with_width(
            &self,
            settings: &IslandDisplaySettings,
            adaptive: Option<f64>,
        ) -> Rect {
            let center = self.camera.map_or(self.frame.center(), Rect::center)
                + settings.offset.unwrap_or(0.);
            let w = adaptive
                .filter(|_| self.camera.is_none())
                .or(settings.width)
                .unwrap_or(self.camera.map_or(180., |camera| camera.w));
            let h = settings.height.unwrap_or(
                self.camera
                    .map_or((self.bar - 4.).max(16.), |camera| camera.h),
            );
            let y = self.frame.top()
                - h
                - if self.camera.is_some() {
                    0.
                } else {
                    ((self.bar - h) / 2.).max(0.)
                };
            let mut rect = self.frame.contain(Rect {
                x: center - w / 2.,
                y,
                w,
                h,
            });
            if let Some(camera) = self.camera {
                // Calibration can enlarge or shift the body, while keeping it centered
                // as requested and wide/deep enough to cover the real camera housing.
                let center = rect.center().clamp(
                    (self.frame.x + camera.right()) / 2.,
                    (self.frame.right() + camera.x) / 2.,
                );
                let half = (rect.w / 2.)
                    .max(center - camera.x)
                    .max(camera.right() - center)
                    .min(center - self.frame.x)
                    .min(self.frame.right() - center);
                rect.x = center - half;
                rect.w = 2. * half;
                rect.y = rect.y.min(camera.y);
                rect.h = self.frame.top() - rect.y;
            }
            rect
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn screen(id: &str, x: f64, y: f64, scale: f64) -> Display {
            Display {
                id: id.into(),
                name: id.into(),
                frame: Rect {
                    x,
                    y,
                    w: 1200.,
                    h: 900.,
                },
                work: Rect {
                    x,
                    y: y + 40.,
                    w: 1200.,
                    h: 828.,
                },
                bar: 32.,
                camera: None,
                scale,
                main: x == 0.,
                built_in: x == 0.,
            }
        }

        #[test]
        fn menu_hit_includes_top_edge_and_eight_points_of_tolerance() {
            let screens = [screen("external", -1200., 320., 1.)];
            let frame = screens[0].frame;
            for distance in 0..=8 {
                assert_eq!(
                    menu_at(&screens, frame.center(), frame.top() + f64::from(distance)),
                    screens.first()
                );
            }
            for x in [frame.x - 8., frame.x, frame.right(), frame.right() + 8.] {
                assert_eq!(menu_at(&screens, x, frame.top()), screens.first());
            }
            assert_eq!(
                menu_at(&screens, frame.center(), frame.top() - 40.),
                screens.first()
            );
            assert!(menu_at(&screens, frame.center(), frame.top() - 40.1).is_none());
            assert!(menu_at(&screens, frame.center(), frame.top() + 8.1).is_none());
            assert!(menu_at(&screens, frame.right() + 8.1, frame.top()).is_none());
        }

        #[test]
        fn stacked_displays_only_trigger_on_the_screen_under_the_pointer() {
            let screens = [
                screen("lower", 0., -900., 2.),
                screen("upper", -500., 0., 1.),
            ];
            assert_eq!(menu_at(&screens, 500., -1.), screens.first());
            assert!(menu_at(&screens, 500., 0.).is_none());
            assert!(menu_at(&screens, 500., 7.).is_none());
            assert_eq!(menu_at(&screens, 702., 7.), screens.first());
            assert_eq!(menu_at(&screens, 900., 7.), screens.first());
            assert_eq!(menu_at(&screens, 500., 900.), screens.get(1));
        }

        #[test]
        fn pet_release_uses_pointer_screen_work_area_in_points() {
            let screens = [
                screen("internal", 0., 0., 2.),
                screen("external", -1200., -320., 1.),
            ];
            let target = at(&screens, -10., 400.).unwrap();
            let pet = target.work.contain(Rect {
                x: -100.,
                y: 530.,
                w: 384.,
                h: 512.,
            });
            assert_eq!(
                pet,
                Rect {
                    x: -384.,
                    y: 36.,
                    w: 384.,
                    h: 512.
                }
            );
            let target = at(&screens[..1], pet.center(), pet.y).unwrap();
            assert_eq!(target.work.contain(pet).x, 0.);
        }

        #[test]
        fn non_notched_island_centers_in_its_own_menu_bar() {
            let display = screen("external", -1200., 320., 1.);
            let body = display.island(&IslandDisplaySettings::default());
            assert_eq!(body.center(), -600.);
            assert_eq!(body.h, 28.);
            assert_eq!(body.top(), 1218.);
            assert_eq!(at(&[display], 50., 285.).unwrap().id, "external");
        }

        #[test]
        fn calibrated_island_contains_the_camera_while_center_moves() {
            let mut display = screen("internal", 0., 0., 2.);
            let camera = Rect {
                x: 508.,
                y: 868.,
                w: 184.,
                h: 32.,
            };
            display.camera = Some(camera);
            let rect = display.island(&IslandDisplaySettings {
                width: Some(80.),
                height: Some(16.),
                offset: Some(40.),
                ..Default::default()
            });
            assert_eq!(rect.center(), 640.);
            assert_eq!(rect.top(), display.frame.top());
            assert_eq!(rect.contain(camera), camera);
            assert_eq!(
                preferred(&[screen("external", -1200., 0., 1.), display])
                    .unwrap()
                    .id,
                "internal"
            );
        }
    }
}
