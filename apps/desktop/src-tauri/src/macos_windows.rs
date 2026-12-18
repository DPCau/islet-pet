//! Native overlay and pet windows. All AppKit objects live on the main thread.
use crate::display::geometry::{at, menu_at, preferred, Display, Rect};
use crate::display::IslandExpandMode;
use crate::island_animation::FrameTransition;
use crate::island_status::{rotation::Rotation, IslandStatus, StatusGroup};
use crate::settings::{IslandMotion, Settings};
use crate::state::AppState;
use block2::RcBlock;
use islet_core::HostId;
use objc2::{
    rc::Retained, runtime::ProtocolObject, sel, AnyThread, MainThreadMarker, MainThreadOnly,
};
use objc2_app_kit::*;
use objc2_core_graphics::{CGDisplayIsBuiltin, CGDisplayMirrorsDisplay, CGMainDisplayID};
use objc2_foundation::*;
use objc2_quartz_core::{CACornerMask, CALayer, CATransaction};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

const MENU_CLEARANCE: f64 = 6.;
const DETAIL_WIDTH: f64 = 400.;
const STATUS_HEIGHT: f64 = 32.;
const HOVER_OPEN_DELAY: Duration = Duration::from_millis(350);
const HOVER_CLOSE_DELAY: Duration = Duration::from_millis(300);
const MENU_EXIT_DELAY: Duration = Duration::from_millis(200);

thread_local! {
    static WINDOWS: RefCell<Windows> = RefCell::new(Windows::default());
}

fn with_windows<R>(f: impl FnOnce(&mut Windows) -> R) -> R {
    WINDOWS.with_borrow_mut(f)
}

// These public CoreGraphics/CoreFoundation functions are absent from the bindings.
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> *const c_void;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFUUIDGetUUIDBytes(uuid: *const c_void) -> UuidBytes;
    fn CFRelease(object: *const c_void);
}
#[repr(C)]
struct UuidBytes([u8; 16]);

fn display_uuid(display: u32) -> String {
    unsafe {
        let uuid = CGDisplayCreateUUIDFromDisplayID(display);
        if uuid.is_null() {
            return format!("display-{display}");
        }
        let bytes = CFUUIDGetUUIDBytes(uuid);
        CFRelease(uuid);
        uuid::Uuid::from_bytes(bytes.0).to_string()
    }
}

fn rect(frame: NSRect) -> Rect {
    Rect {
        x: frame.origin.x,
        y: frame.origin.y,
        w: frame.size.width,
        h: frame.size.height,
    }
}

fn native(frame: Rect) -> NSRect {
    NSRect::new(
        NSPoint::new(frame.x, frame.y),
        NSSize::new(frame.w, frame.h),
    )
}

fn screens(mtm: MainThreadMarker) -> Vec<Display> {
    let mut displays: Vec<Display> = Vec::new();
    for screen in NSScreen::screens(mtm).iter() {
        let description = screen.deviceDescription();
        let Some(number) = description.objectForKey(&NSString::from_str("NSScreenNumber")) else {
            continue;
        };
        let Ok(number) = number.downcast::<NSNumber>() else {
            continue;
        };
        let id = number.unsignedIntValue();
        if CGDisplayMirrorsDisplay(id) != 0 {
            continue;
        }
        let frame = rect(screen.frame());
        if displays.iter().any(|item| item.frame == frame) {
            continue;
        }
        let work = rect(screen.visibleFrame());
        let safe = if screen.respondsToSelector(sel!(safeAreaInsets)) {
            screen.safeAreaInsets().top
        } else {
            0.
        };
        let mut camera = None;
        if safe > 0. {
            let left = rect(screen.auxiliaryTopLeftArea());
            let right = rect(screen.auxiliaryTopRightArea());
            if left.w > 0. && right.w > 0. && right.x > left.right() {
                camera = Some(Rect {
                    x: left.right(),
                    y: frame.top() - safe,
                    w: right.x - left.right(),
                    h: safe,
                });
            }
        }
        let inset = frame.top() - work.top();
        // With auto-hide or in a full-screen space, visibleFrame may include the bar.
        let bar = if inset >= 16. {
            inset.max(safe)
        } else {
            safe.max(24.)
        };
        displays.push(Display {
            id: display_uuid(id),
            name: screen.localizedName().to_string(),
            frame,
            work,
            bar,
            camera,
            scale: screen.backingScaleFactor(),
            main: id == CGMainDisplayID(),
            built_in: CGDisplayIsBuiltin(id),
        });
    }
    displays
}

fn window_handle(window: &WebviewWindow) -> Option<&NSWindow> {
    // Run on AppKit's main thread. The Tauri handle keeps this window alive.
    let address = window.ns_window().ok()?;
    unsafe { address.cast::<NSWindow>().as_ref() }
}

fn center_rect(center: f64, top: f64, width: f64, height: f64) -> Rect {
    Rect {
        x: center - width / 2.,
        y: top - height,
        w: width,
        h: height,
    }
}

#[derive(PartialEq)]
struct LabelLayout {
    left: String,
    right: String,
    columns: [Rect; 2],
    hosts: Vec<HostId>,
    pending_dot: bool,
    scale: f64,
}

#[derive(Clone, Copy)]
struct StatusContent<'a> {
    group: &'a StatusGroup,
    pending_dot: bool,
    opacity: f64,
}

fn status_columns(frame: Rect, margin: f64, w: f64, h: f64) -> [Rect; 2] {
    let left = Rect {
        x: margin,
        y: frame.h - h,
        w,
        h,
    };
    [
        left,
        Rect {
            x: frame.w - margin - w,
            ..left
        },
    ]
}

fn capsule_columns(frame: Rect) -> [Rect; 2] {
    let inset = 8.;
    let meta_width = (frame.w * 0.25).clamp(25., 52.);
    let right = Rect {
        x: frame.w - inset - meta_width,
        y: 0.,
        w: meta_width,
        h: frame.h,
    };
    [
        Rect {
            x: inset,
            w: (right.x - inset - 4.).max(0.),
            ..right
        },
        right,
    ]
}

fn load_icon(host: HostId) -> Option<Retained<NSImage>> {
    macro_rules! icon {
        ($file:literal) => {
            include_bytes!(concat!("../../src/assets/agent-icons/", $file, ".png"))
        };
    }
    let bytes: &[u8] = match host {
        HostId::ClaudeCode => icon!("claude_code"),
        HostId::Codex => icon!("codex"),
        HostId::Workbuddy => icon!("workbuddy"),
        HostId::WorkbuddyCli => icon!("workbuddy_cli"),
        HostId::Antigravity => icon!("antigravity"),
        HostId::Dsh => icon!("dsh"),
        HostId::Gemini => icon!("gemini"),
        HostId::Generic => icon!("generic"),
    };
    NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(bytes))
}

struct NotchMask {
    layer: Retained<CALayer>,
    camera: Retained<CALayer>,
    bottom: Retained<CALayer>,
    geometry: (Rect, Rect, f64),
}

struct Overlay {
    panel: Retained<NSPanel>,
    left: Retained<NSTextField>,
    right: Retained<NSTextField>,
    dot: Retained<NSView>,
    icons: Vec<(HostId, Retained<NSImageView>)>,
    restore_after: Option<Instant>,
    retracted: bool,
    transition: FrameTransition,
    width: FrameTransition,
    frame: Rect,
    style: Option<(f64, bool, bool)>,
    text: Option<LabelLayout>,
    notch_mask: Option<NotchMask>,
}

impl Overlay {
    fn new(mtm: MainThreadMarker) -> Self {
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            native(Rect {
                x: 0.,
                y: 0.,
                w: 180.,
                h: 32.,
            }),
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        unsafe {
            panel.setReleasedWhenClosed(false);
        }
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setHidesOnDeactivate(false);
        panel.setMovable(false);
        panel.setLevel(NSStatusWindowLevel + 1);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::FullScreenDisallowsTiling,
        );
        panel.setIgnoresMouseEvents(true);
        let view = NSView::new(mtm);
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setBackgroundColor(Some(&NSColor::blackColor().CGColor()));
            layer.setMasksToBounds(true);
        }
        let label = || {
            let field = NSTextField::labelWithString(&NSString::from_str(""), mtm);
            field.setFont(Some(&NSFont::systemFontOfSize(11.)));
            field.setAlignment(NSTextAlignment::Center);
            field.setTextColor(Some(&NSColor::whiteColor()));
            field.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            view.addSubview(&field);
            field
        };
        let left = label();
        let right = label();
        let dot = NSView::new(mtm);
        dot.setWantsLayer(true);
        if let Some(layer) = dot.layer() {
            layer.setBackgroundColor(Some(&NSColor::systemOrangeColor().CGColor()));
            layer.setCornerRadius(2.);
        }
        dot.setHidden(true);
        view.addSubview(&dot);
        panel.setContentView(Some(&view));
        Self {
            panel,
            left,
            right,
            dot,
            icons: Vec::new(),
            restore_after: None,
            retracted: false,
            transition: FrameTransition::default(),
            width: FrameTransition::default(),
            frame: Rect::default(),
            style: None,
            text: None,
            notch_mask: None,
        }
    }

    fn draw(&mut self, frame: Rect, radius: f64, notch: bool, interactive: bool) {
        if self.frame != frame {
            self.panel.setFrame_display(native(frame), true);
            self.frame = frame;
        }
        let style = (
            radius.min(frame.h / 2.).min(frame.w / 2.),
            notch,
            interactive,
        );
        if self.style != Some(style) {
            self.style = Some(style);
            self.panel.setIgnoresMouseEvents(!interactive);
            if let Some(layer) = self.panel.contentView().and_then(|view| view.layer()) {
                let lower = CACornerMask::LayerMinXMinYCorner | CACornerMask::LayerMaxXMinYCorner;
                layer.setMaskedCorners(if notch {
                    lower
                } else {
                    lower | CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner
                });
                layer.setCornerRadius(style.0);
            }
        }
        if !self.panel.isVisible() {
            self.panel.orderFrontRegardless();
        }
    }

    fn animate(&mut self, target: Rect, now: Instant, motion: IslandMotion) -> Rect {
        if !self.panel.isVisible() {
            self.transition.reset(target);
        }
        self.transition.update(now, target, motion)
    }

    fn clip_menu(&mut self, camera: Option<Rect>, bar_bottom: f64) {
        let Some(layer) = self.panel.contentView().and_then(|view| view.layer()) else {
            return;
        };
        let Some(camera) = camera else {
            if self.notch_mask.take().is_some() {
                unsafe { layer.setMask(None) };
            }
            return;
        };
        let frame = self.frame;
        let geometry = (frame, camera, bar_bottom);
        if self
            .notch_mask
            .as_ref()
            .is_some_and(|mask| mask.geometry == geometry)
        {
            return;
        }
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let mask = self.notch_mask.get_or_insert_with(|| {
            let mask = NotchMask {
                layer: CALayer::layer(),
                camera: CALayer::layer(),
                bottom: CALayer::layer(),
                geometry,
            };
            let fill = NSColor::blackColor().CGColor();
            mask.camera.setBackgroundColor(Some(&fill));
            mask.bottom.setBackgroundColor(Some(&fill));
            mask.layer.addSublayer(&mask.camera);
            mask.layer.addSublayer(&mask.bottom);
            // The mask itself has no superlayer and is owned by this overlay.
            unsafe { layer.setMask(Some(&mask.layer)) };
            mask
        });
        mask.geometry = geometry;
        let depth = (bar_bottom - frame.y).clamp(0., frame.h);
        mask.layer.setFrame(native(Rect {
            x: 0.,
            y: 0.,
            ..frame
        }));
        mask.camera.setFrame(native(Rect {
            x: camera.x - frame.x,
            y: 0.,
            w: camera.w,
            h: frame.h,
        }));
        mask.bottom.setFrame(native(Rect {
            x: 0.,
            y: 0.,
            w: frame.w,
            h: depth,
        }));
        CATransaction::commit();
    }

    fn hover(&mut self, in_menu: bool, in_status: bool, now: Instant) {
        if in_menu || (self.retracted && in_status) {
            self.retracted = true;
            self.restore_after = None;
        } else if self.retracted {
            let until = self.restore_after.get_or_insert(now + MENU_EXIT_DELAY);
            if now >= *until {
                self.retracted = false;
                self.restore_after = None;
            }
        }
    }

    fn hide(&self) {
        if self.panel.isVisible() {
            self.panel.orderOut(None);
        }
    }

    fn hide_labels(&mut self) {
        if self.text.take().is_some() {
            self.left.setHidden(true);
            self.right.setHidden(true);
            self.dot.setHidden(true);
            for (_, icon) in &self.icons {
                icon.setHidden(true);
            }
        }
    }

    fn labels(
        &mut self,
        content: StatusContent<'_>,
        columns: [Rect; 2],
        settings: &Settings,
        scale: f64,
    ) {
        self.left.setAlphaValue(content.opacity);
        self.right.setAlphaValue(content.opacity);
        self.dot.setAlphaValue(content.opacity);
        for (_, icon) in &self.icons {
            icon.setAlphaValue(content.opacity);
        }
        let layout = LabelLayout {
            left: if content.group.label.is_empty() {
                "待命中"
            } else {
                content.group.label
            }
            .into(),
            right: if content.group.meta.is_empty() {
                "⌄".into()
            } else {
                content.group.meta.clone()
            },
            columns,
            hosts: content
                .group
                .hosts
                .iter()
                .copied()
                .filter(|host| {
                    settings.island_show_agent_icons && settings.island_icon_hosts.contains(host)
                })
                .collect(),
            pending_dot: content.pending_dot,
            scale,
        };
        if self.text.as_ref() == Some(&layout) {
            return;
        }
        let [left, right] = columns;
        let (left_label, placements) =
            crate::island_status::layout_icons(left, layout.hosts.len(), scale);
        for (label, text, frame) in [
            (&self.left, &layout.left, left_label),
            (
                &self.right,
                &layout.right,
                Rect {
                    y: right.y + (right.h - 14.) / 2.,
                    h: 14.,
                    ..right
                },
            ),
        ] {
            label.setHidden(frame.w < 10.);
            label.setFont(Some(&NSFont::systemFontOfSize(frame.h - 3.)));
            label.setStringValue(&NSString::from_str(text));
            label.setFrame(native(frame));
        }
        // Separate the dot from the status text and reserve space only on this page.
        self.dot.setHidden(!layout.pending_dot);
        if layout.pending_dot {
            let text_width = self
                .left
                .sizeThatFits(NSSize::new(left_label.w, left_label.h))
                .width
                .min((left_label.w - 7.).max(0.));
            self.left.setFrame(native(Rect {
                w: (left_label.w - 7.).max(0.),
                ..left_label
            }));
            self.dot.setFrame(native(Rect {
                x: left_label.x + ((left_label.w - 7.) + text_width) / 2. + 2.,
                y: left_label.y + (left_label.h - 4.) / 2.,
                w: 4.,
                h: 4.,
            }));
        }
        for (_, icon) in &self.icons {
            icon.setHidden(true);
        }
        if let Some(view) = self.panel.contentView() {
            let mtm = view.mtm();
            for (host, frame) in layout.hosts.iter().zip(placements) {
                let icon = if let Some((_, icon)) = self.icons.iter().find(|(key, _)| key == host) {
                    icon
                } else {
                    let icon = NSImageView::initWithFrame(NSImageView::alloc(mtm), native(frame));
                    icon.setImage(load_icon(*host).as_deref());
                    icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
                    view.addSubview(&icon);
                    self.icons.push((*host, icon));
                    &self.icons.last().unwrap().1
                };
                icon.setFrame(native(frame));
                icon.setAlphaValue(content.opacity);
                icon.setHidden(false);
            }
        }
        self.text = Some(layout);
    }
}

struct Drag {
    dx: f64,
    dy: f64,
    down: NSPoint,
    moved: bool,
}

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandPresentation {
    revision: u64,
    motion: IslandMotion,
    attached: bool,
    header_height: f64,
    camera_left: f64,
    camera_right: f64,
}

struct Detail {
    temporary: bool,
    display: String,
    pinned: bool,
    closing: bool,
    leave_after: Option<Instant>,
}

#[derive(Default)]
struct Windows {
    displays: Vec<Display>,
    chrome: HashMap<String, Overlay>,
    status: HashMap<String, Overlay>,
    cameras: HashMap<String, Overlay>,
    status_model: IslandStatus,
    rotation: Rotation,
    rotation_interval: Duration,
    status_alpha: f64,
    sequence: u64,
    hover_target: Option<String>,
    hover_after: Option<Instant>,
    hover_blocked: bool,
    detail: Option<Detail>,
    detail_frame: FrameTransition,
    detail_anchor: Option<(f64, f64, f64)>,
    presentation: IslandPresentation,
    system_reduced: bool,
    low_power: bool,
    motion_observers: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    preview: Option<(String, Instant)>,
    last_pointer: Option<NSPoint>,
    detail_height: f64,
    pet_scale: f64,
    drag: Option<Drag>,
    screen_observer: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    click_monitor: Option<Retained<objc2::runtime::AnyObject>>,
}

impl Windows {
    fn read_motion_preferences(&mut self) {
        let workspace = NSWorkspace::sharedWorkspace();
        self.system_reduced = workspace.accessibilityDisplayShouldReduceMotion();
        let process = NSProcessInfo::processInfo();
        self.low_power = process.respondsToSelector(sel!(isLowPowerModeEnabled))
            && process.isLowPowerModeEnabled();
    }

    fn layout(&mut self, app: &AppHandle, mtm: MainThreadMarker, initial: bool) {
        self.displays = screens(mtm);
        for overlays in [&mut self.chrome, &mut self.status, &mut self.cameras] {
            overlays.retain(|id, panel| {
                let keep = self.displays.iter().any(|s| &s.id == id);
                if !keep {
                    panel.hide();
                }
                keep
            });
        }
        let state = app.state::<Arc<AppState>>();
        let settings = state.settings.get().settings;
        self.apply(app, &settings, mtm);
        if self.drag.is_none() {
            if let Some(frame) = self.place_pet(app, &settings, initial) {
                if settings.pet_x.is_some() && settings.pet_y.is_some() {
                    self.persist_pet(app, frame);
                }
            }
        }
        let _ = app.emit("islet://displays", &self.displays);
    }

    fn apply(&mut self, app: &AppHandle, settings: &Settings, mtm: MainThreadMarker) {
        if let Some(detail) = &mut self.detail {
            if !self
                .displays
                .iter()
                .any(|s| s.id == detail.display && (detail.temporary || visible(s, settings)))
            {
                if let Some(fallback) = preferred_visible(&self.displays, settings)
                    .filter(|_| detail.pinned && !detail.closing)
                {
                    detail.display.clone_from(&fallback.id);
                    self.detail_anchor = None;
                } else {
                    self.finish_close(app);
                }
            }
        }
        self.paint(app, settings, mtm);
    }

    fn paint(&mut self, app: &AppHandle, settings: &Settings, mtm: MainThreadMarker) {
        let pointer = NSEvent::mouseLocation();
        let now = Instant::now();
        if self
            .preview
            .as_ref()
            .is_some_and(|(_, until)| now >= *until)
        {
            self.preview = None;
        }
        let motion = settings.effective_island_motion(self.system_reduced, self.low_power);
        self.place_detail(app, settings, motion, now);
        let interval = Duration::from_secs(settings.island_rotation_seconds.into());
        self.rotation_interval = interval;
        self.rotation.update(&self.status_model, now, interval);
        let (group, pending_dot) = self.rotation.visible(&self.status_model);
        self.status_alpha = self.rotation.opacity(now, interval, motion);
        let content = StatusContent {
            group,
            pending_dot,
            opacity: self.status_alpha,
        };
        let menu = menu_at(&self.displays, pointer.x, pointer.y);
        for display in &self.displays {
            let id = &display.id;
            let open = self.detail.as_ref().filter(|detail| &detail.display == id);
            let preview = self
                .preview
                .as_ref()
                .is_some_and(|(target, _)| target == id);
            let active = preview || self.status_model.active;
            if (!visible(display, settings) && !open.is_some_and(|detail| detail.temporary))
                || (settings.island_idle_hidden && !active && open.is_none())
            {
                if let Some(panel) = self.chrome.get_mut(id) {
                    panel.retracted = false;
                    panel.restore_after = None;
                    panel.hide();
                }
                if let Some(panel) = self.status.get(id) {
                    panel.hide();
                }
                if let Some(panel) = self.cameras.get(id) {
                    panel.hide();
                }
                continue;
            }
            let defaults = Default::default();
            let prefs = settings.island_displays.get(id).unwrap_or(&defaults);
            let body = display.island(prefs);
            let notch = display.camera.is_some();
            let chrome = self
                .chrome
                .entry(id.clone())
                .or_insert_with(|| Overlay::new(mtm));
            let status_top = status_top(display, body);
            let below = status_frame(display, body);
            let in_status = pointer.x >= below.x
                && pointer.x < below.right()
                && pointer.y >= below.y
                && pointer.y <= display.frame.top()
                && !self
                    .displays
                    .iter()
                    .any(|other| other.id != *id && other.frame.contains(pointer.x, pointer.y));
            chrome.hover(menu.is_some_and(|screen| screen.id == *id), in_status, now);
            let radius = prefs
                .radius
                .unwrap_or(if notch { 12. } else { body.h / 2. });
            if let Some(camera) = display.camera {
                // Only the physical camera rectangle can intercept clicks in the bar.
                let panel = self
                    .cameras
                    .entry(id.clone())
                    .or_insert_with(|| Overlay::new(mtm));
                panel.panel.setLevel(NSStatusWindowLevel + 2);
                panel.draw(camera, 0., true, open.is_none());
                if open.is_some() {
                    chrome.hide();
                    if let Some(panel) = self.status.get(id) {
                        panel.hide();
                    }
                    continue;
                }
            }
            if !notch {
                if open.is_some() {
                    chrome.hide();
                } else {
                    let target = if chrome.retracted { below } else { body };
                    let frame = chrome.animate(target, now, motion);
                    // Enable the capsule only where its entire frame is below the menu bar.
                    let interactive =
                        chrome.retracted && frame.top() <= display.frame.top() - display.bar;
                    chrome.draw(frame, radius, false, interactive);
                    chrome.labels(content, capsule_columns(frame), settings, display.scale);
                }
                continue;
            }
            let wing = if active && !chrome.retracted {
                prefs
                    .wing
                    .unwrap_or(56.)
                    .min(body.x - display.frame.x)
                    .min(display.frame.right() - body.right())
            } else {
                0.
            };
            let show_status = chrome.retracted || (active && wing < 40.);
            let down = if show_status {
                body.y - below.y
            } else if active {
                prefs.down.unwrap_or(4.)
            } else {
                0.
            };
            let frame = chrome.animate(
                center_rect(body.center(), body.top(), body.w, body.h + down),
                now,
                motion,
            );
            let width = center_rect(body.center(), body.top(), body.w + 2. * wing, body.h);
            if !chrome.panel.isVisible() {
                chrome.width.reset(width);
            }
            let width_motion = if chrome.retracted && motion == IslandMotion::Spring {
                IslandMotion::Reduced
            } else {
                motion
            };
            let width = chrome.width.update(now, width, width_motion).w;
            let frame = center_rect(
                body.center(),
                body.top(),
                width.max(body.w),
                frame.h.max(body.h),
            );
            let frame = display.frame.contain(frame);
            // AppKit hit testing uses a separate panel wholly below the menu bar.
            // The chrome owns the continuous black shape and always passes clicks through.
            chrome.draw(frame, radius, true, false);
            // Calibration can make the black body wider than the physical camera.
            // Keep that extra width below the menu when yielding to system items.
            let camera = display
                .camera
                .filter(|camera| chrome.retracted && (body.x != camera.x || body.w != camera.w));
            chrome.clip_menu(camera, display.frame.top() - display.bar);
            let drawn_wing = (frame.w - body.w) / 2.;
            if wing >= 40. && drawn_wing >= 40. {
                chrome.labels(
                    content,
                    status_columns(frame, 3., drawn_wing - 6., body.h),
                    settings,
                    display.scale,
                );
            } else {
                chrome.hide_labels();
            }
            let visible_status_height = (status_top - frame.y).min(STATUS_HEIGHT);
            if show_status && visible_status_height >= 16. {
                let panel = self
                    .status
                    .entry(id.clone())
                    .or_insert_with(|| Overlay::new(mtm));
                let region =
                    center_rect(below.center(), status_top, below.w, visible_status_height);
                panel.draw(region, radius, true, true);
                panel.labels(content, capsule_columns(region), settings, display.scale);
            } else if let Some(panel) = self.status.get(id) {
                panel.hide();
            }
        }
    }

    fn place_detail(
        &mut self,
        app: &AppHandle,
        settings: &Settings,
        motion: IslandMotion,
        now: Instant,
    ) {
        let mut presentation = IslandPresentation {
            motion,
            ..Default::default()
        };
        if let Some(detail) = &self.detail {
            if let Some(display) = self
                .displays
                .iter()
                .find(|screen| screen.id == detail.display)
            {
                let prefs = settings
                    .island_displays
                    .get(&display.id)
                    .cloned()
                    .unwrap_or_default();
                let body = display.island(&prefs);
                let camera = display.camera;
                let top = display.frame.top();
                let width = camera.map_or(DETAIL_WIDTH.max(body.w), |camera| {
                    let camera_offset = (camera.center() - body.center()).abs();
                    DETAIL_WIDTH.max(camera.w + 2. * (camera_offset + 72.))
                });
                let height = self.detail_height.clamp(140., 900.);
                let header = camera.map_or(0., |camera| display.bar.max(camera.h));
                let area = Rect {
                    h: top - display.work.y,
                    ..display.work
                };
                let target = area.contain(center_rect(
                    body.center(),
                    top,
                    width,
                    if detail.closing { 1. } else { height + header },
                ));
                presentation.attached = display.camera.is_some();
                if let Some(camera) = camera {
                    presentation.header_height = header;
                    presentation.camera_left = (camera.x - target.x).clamp(0., target.w);
                    presentation.camera_right = (camera.right() - target.x).clamp(0., target.w);
                }
                if let Some(handle) = app.get_webview_window("island") {
                    if let Some(window) = window_handle(&handle) {
                        // Position and width take effect immediately. Animate height around
                        // the anchor so the camera exclusion and body layout stay aligned.
                        let current = rect(window.frame());
                        let anchor = (target.x, target.w, top);
                        if self.detail_anchor != Some(anchor) {
                            let h = if self.detail_anchor.is_some() && window.isVisible() {
                                current.h
                            } else {
                                1.
                            };
                            self.detail_frame.reset(Rect {
                                y: top - h,
                                h,
                                ..target
                            });
                            self.detail_anchor = Some(anchor);
                        }
                        let frame = self.detail_frame.update(now, target, motion);
                        let frame = area.contain(frame);
                        if current != frame {
                            window.setFrame_display(native(frame), true);
                        }
                        window.setLevel(NSStatusWindowLevel + 1);
                    }
                }
            }
        }
        if self.detail.as_ref().is_some_and(|detail| detail.closing) && !self.detail_frame.running()
        {
            self.finish_close(app);
            presentation = IslandPresentation {
                motion,
                ..Default::default()
            };
        }
        presentation.revision = self.presentation.revision;
        if presentation != self.presentation {
            presentation.revision += 1;
            self.presentation = presentation;
            let _ = app.emit_to("island", "islet://island-presentation", presentation);
        }
    }

    fn open(&mut self, app: &AppHandle, id: String, pinned: bool, mtm: MainThreadMarker) {
        self.open_detail(app, id, pinned, false, mtm);
    }

    fn open_detail(
        &mut self,
        app: &AppHandle,
        id: String,
        pinned: bool,
        temporary: bool,
        mtm: MainThreadMarker,
    ) {
        let state = app.state::<Arc<AppState>>();
        let settings = state.settings.get().settings;
        self.detail = Some(Detail {
            temporary,
            display: id,
            pinned,
            closing: false,
            leave_after: None,
        });
        self.paint(app, &settings, mtm);
        if let Some(handle) = app.get_webview_window("island") {
            if let Some(window) = window_handle(&handle) {
                window.orderFrontRegardless();
            }
            if pinned {
                let _ = handle.set_focus();
            }
        }

        self.mark_detail_read(&state);
    }

    fn mark_detail_read(&self, state: &Arc<AppState>) {
        let changed = {
            let mut core = state.core.lock().unwrap();
            let previous = core.revision();
            core.mark_read();
            core.revision() != previous
        };
        if changed {
            let state = state.clone();
            tauri::async_runtime::spawn(async move {
                state.publish();
            });
        }
    }

    fn pin_detail(&mut self, app: &AppHandle) {
        if let Some(detail) = &mut self.detail {
            detail.pinned = true;
            detail.leave_after = None;
        }
        if let Some(handle) = app.get_webview_window("island") {
            let _ = handle.set_focus();
        }
        self.mark_detail_read(&app.state::<Arc<AppState>>());
    }

    fn hover_display(&self, settings: &Settings, pointer: NSPoint) -> Option<&Display> {
        let display = self
            .displays
            .iter()
            .find(|display| display.frame.contains(pointer.x, pointer.y))
            .or_else(|| menu_at(&self.displays, pointer.x, pointer.y))?;
        let hit = |overlay: Option<&Overlay>, above: f64| {
            overlay.is_some_and(|overlay| {
                let frame = overlay.frame;
                overlay.panel.isVisible()
                    && !overlay.panel.ignoresMouseEvents()
                    && frame.x <= pointer.x
                    && pointer.x < frame.right()
                    && frame.y <= pointer.y
                    && pointer.y <= frame.top() + above
            })
        };
        // While the status is sliding down, the destination may reach the
        // pointer after it has stopped moving. Start the dwell on entry into
        // that area without waiting for the native click target to catch up.
        let lowered = self.chrome.get(&display.id).is_some_and(|chrome| {
            if !chrome.panel.isVisible() || !chrome.retracted {
                return false;
            }
            let defaults = Default::default();
            let prefs = settings
                .island_displays
                .get(&display.id)
                .unwrap_or(&defaults);
            status_frame(display, display.island(prefs)).contains(pointer.x, pointer.y)
        });
        (hit(self.cameras.get(&display.id), 8.)
            || hit(self.status.get(&display.id), 0.)
            || hit(self.chrome.get(&display.id), 0.)
            || lowered)
            .then_some(display)
    }

    fn update_detail_hover(
        &mut self,
        app: &AppHandle,
        settings: &Settings,
        pointer: NSPoint,
        now: Instant,
        moved: bool,
        mtm: MainThreadMarker,
    ) {
        if let Some(detail) = &mut self.detail {
            self.hover_after = None;
            if detail.pinned || detail.closing {
                return;
            }
            let on_other_screen = self.displays.iter().any(|display| {
                display.id != detail.display && display.frame.contains(pointer.x, pointer.y)
            });
            let inside = !on_other_screen
                && app
                    .get_webview_window("island")
                    .and_then(|handle| window_handle(&handle).map(|window| rect(window.frame())))
                    .is_some_and(|frame| {
                        frame.x <= pointer.x
                            && pointer.x < frame.right()
                            && frame.y <= pointer.y
                            && pointer.y <= frame.top() + 8.
                    });
            let hover_enabled = settings
                .island_displays
                .get(&detail.display)
                .and_then(|prefs| prefs.expand_mode)
                .unwrap_or_default()
                == IslandExpandMode::Hover;
            if inside && hover_enabled {
                detail.leave_after = None;
            } else if now >= *detail.leave_after.get_or_insert(now + HOVER_CLOSE_DELAY)
                || !hover_enabled
            {
                detail.closing = true;
                detail.leave_after = None;
                self.paint(app, settings, mtm);
            }
            return;
        }

        let target = self
            .hover_display(settings, pointer)
            .map(|display| display.id.clone());
        if self.hover_target != target {
            self.hover_target = target;
            self.hover_after = None;
            self.hover_blocked = false;
        }
        let Some(id) = self.hover_target.as_ref() else {
            return;
        };
        let mode = settings
            .island_displays
            .get(id)
            .and_then(|prefs| prefs.expand_mode)
            .unwrap_or_default();
        if mode == IslandExpandMode::Click {
            self.hover_after = None;
        } else if moved && !self.hover_blocked && self.hover_after.is_none() {
            self.hover_after = Some(now + HOVER_OPEN_DELAY);
        } else if self.hover_after.is_some_and(|until| now >= until) {
            self.hover_after = None;
            self.open(app, id.clone(), false, mtm);
        }
    }

    fn finish_close(&mut self, app: &AppHandle) {
        self.detail = None;
        self.detail_frame = FrameTransition::default();
        self.detail_anchor = None;
        if let Some(handle) = app.get_webview_window("island") {
            if let Some(window) = window_handle(&handle) {
                window.orderOut(None);
            }
        }
    }

    fn observe(
        &mut self,
        app: &AppHandle,
        sequence: u64,
        status: IslandStatus,
        mtm: MainThreadMarker,
    ) {
        if sequence <= self.sequence {
            return;
        }
        self.sequence = sequence;
        if self.status_model == status {
            return;
        }
        if status.has_new_request(&self.status_model) {
            self.rotation.prioritize_pending(Instant::now());
        }
        self.status_model = status;
        let settings = app.state::<Arc<AppState>>().settings.get().settings;
        self.paint(app, &settings, mtm);
    }

    fn place_pet(&mut self, app: &AppHandle, settings: &Settings, initial: bool) -> Option<Rect> {
        let handle = app.get_webview_window("pet")?;
        let window = window_handle(&handle)?;
        let primary = self
            .displays
            .iter()
            .find(|s| s.main)
            .or_else(|| self.displays.first())?;
        let mut frame = rect(window.frame());
        let screen = at(&self.displays, frame.center(), frame.y + frame.h / 2.);
        let width = crate::PET_WINDOW.0 * settings.pet_scale;
        let height = crate::PET_WINDOW.1 * settings.pet_scale;
        if initial {
            frame.x = settings.pet_x.unwrap_or(primary.work.right() - width - 28.);
            frame.y = settings
                .pet_y
                .map_or(primary.work.y + 32., |y| primary.frame.top() - y - height);
        } else {
            frame.x = frame.center() - width / 2.;
        }
        frame.w = width;
        frame.h = height;
        let target = if initial {
            at(&self.displays, frame.center(), frame.y + frame.h / 2.)
        } else {
            screen
        }
        .unwrap_or(primary);
        let frame = target.work.contain(frame);
        if frame != rect(window.frame()) {
            window.setFrame_display(native(frame), true);
        }
        self.pet_scale = settings.pet_scale;
        Some(frame)
    }

    fn persist_pet(&self, app: &AppHandle, frame: Rect) {
        let Some(primary) = self
            .displays
            .iter()
            .find(|s| s.main)
            .or_else(|| self.displays.first())
        else {
            return;
        };
        let state = app.state::<Arc<AppState>>();
        let top = primary.frame.top() - frame.top();
        let settings = state.settings.get().settings;
        if settings.pet_x == Some(frame.x) && settings.pet_y == Some(top) {
            return;
        }
        match state.settings.save_pet_position(frame.x, top) {
            Ok(saved) => {
                let _ = app.emit("islet://settings", saved);
            }
            Err(error) => eprintln!("[islet-pet] failed to save pet position: {error}"),
        }
    }

    fn start_drag(&mut self, app: &AppHandle) {
        if NSEvent::pressedMouseButtons() & 1 == 0 {
            return;
        }
        if let Some(frame) = app
            .get_webview_window("pet")
            .and_then(|w| window_handle(&w).map(|n| rect(n.frame())))
        {
            let down = NSEvent::mouseLocation();
            self.drag = Some(Drag {
                dx: frame.x - down.x,
                dy: frame.y - down.y,
                down,
                moved: false,
            });
        }
    }

    fn move_drag(&mut self, app: &AppHandle, mouse: NSPoint, released: bool) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        if !drag.moved && (mouse.x - drag.down.x).hypot(mouse.y - drag.down.y) >= 3. {
            drag.moved = true;
        }
        if !drag.moved {
            if released {
                self.drag = None;
            }
            return;
        }
        let Some(handle) = app.get_webview_window("pet") else {
            self.drag = None;
            return;
        };
        let Some(window) = window_handle(&handle) else {
            self.drag = None;
            return;
        };
        let mut frame = rect(window.frame());
        frame.x = mouse.x + drag.dx;
        frame.y = mouse.y + drag.dy;
        if released {
            self.drag = None;
            let state = app.state::<Arc<AppState>>();
            let scale = state.settings.get().settings.pet_scale;
            let width = crate::PET_WINDOW.0 * scale;
            frame.x = frame.center() - width / 2.;
            frame.w = width;
            frame.h = crate::PET_WINDOW.1 * scale;
            if let Some(screen) = at(&self.displays, mouse.x, mouse.y) {
                frame = screen.work.contain(frame);
            }
            self.pet_scale = scale;
            self.persist_pet(app, frame);
        }
        if frame != rect(window.frame()) {
            if released {
                window.setFrame_display(native(frame), true);
            } else {
                window.setFrameOrigin(NSPoint::new(frame.x, frame.y));
            }
        }
    }
}

fn visible(display: &Display, settings: &Settings) -> bool {
    settings.island_enabled
        && settings
            .island_displays
            .get(&display.id)
            .and_then(|p| p.visible)
            .unwrap_or(true)
}

fn preferred_visible<'a>(displays: &'a [Display], settings: &Settings) -> Option<&'a Display> {
    preferred(displays)
        .filter(|s| visible(s, settings))
        .or_else(|| displays.iter().find(|s| s.main && visible(s, settings)))
        .or_else(|| displays.iter().find(|s| visible(s, settings)))
}

fn status_top(display: &Display, body: Rect) -> f64 {
    let top = body.y.min(display.frame.top() - display.bar);
    if display.camera.is_some() {
        top
    } else {
        top - MENU_CLEARANCE
    }
}

fn status_frame(display: &Display, body: Rect) -> Rect {
    center_rect(
        body.center(),
        status_top(display, body),
        body.w,
        if display.camera.is_some() {
            STATUS_HEIGHT
        } else {
            body.h
        },
    )
}

pub fn setup(app: &AppHandle) {
    let mtm = MainThreadMarker::new().expect("AppKit setup on main thread");
    if let Some(handle) = app.get_webview_window("pet") {
        if let Some(window) = window_handle(&handle) {
            window.setMovable(false);
            window.setMovableByWindowBackground(false);
            let mut behavior = window.collectionBehavior();
            behavior.remove(
                NSWindowCollectionBehavior::FullScreenPrimary
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::FullScreenAllowsTiling,
            );
            behavior.insert(
                NSWindowCollectionBehavior::FullScreenNone
                    | NSWindowCollectionBehavior::FullScreenDisallowsTiling,
            );
            window.setCollectionBehavior(behavior);
        }
    }
    if let Some(handle) = app.get_webview_window("island") {
        if let Some(window) = window_handle(&handle) {
            window.setAnimationBehavior(NSWindowAnimationBehavior::None);
            window.setMovable(false);
        }
    }
    with_windows(|windows| {
        windows.read_motion_preferences();
        windows.layout(app, mtm, true);
    });

    let owner = app.clone();
    let motion_changed = RcBlock::new(move |_: NonNull<NSNotification>| {
        let app = owner.clone();
        let _ = owner.run_on_main_thread(move || {
            let mtm = MainThreadMarker::new().unwrap();
            with_windows(|windows| {
                windows.read_motion_preferences();
                let settings = app.state::<Arc<AppState>>().settings.get().settings;
                windows.paint(&app, &settings, mtm);
            });
        });
    });
    let queue = NSOperationQueue::mainQueue();
    let workspace = NSWorkspace::sharedWorkspace();
    let mut motion_observers = vec![unsafe {
        workspace
            .notificationCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                None,
                Some(&queue),
                &motion_changed,
            )
    }];
    if NSProcessInfo::processInfo().respondsToSelector(sel!(isLowPowerModeEnabled)) {
        motion_observers.push(unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSProcessInfoPowerStateDidChangeNotification),
                None,
                Some(&queue),
                &motion_changed,
            )
        });
    }
    with_windows(|windows| windows.motion_observers = motion_observers);

    let owner = app.clone();
    let block = RcBlock::new(move |_: NonNull<NSNotification>| {
        let app = owner.clone();
        let _ = owner.run_on_main_thread(move || {
            let mtm = MainThreadMarker::new().unwrap();
            with_windows(|windows| windows.layout(&app, mtm, false));
        });
    });
    let observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationDidChangeScreenParametersNotification),
            None,
            None,
            &block,
        )
    };

    let owner = app.clone();
    let click = RcBlock::new(move |event: NonNull<NSEvent>| {
        let mtm = MainThreadMarker::new().unwrap();
        let mouse_event = unsafe { event.as_ref() };
        let number = mouse_event.windowNumber();
        if mouse_event.r#type() == NSEventType::LeftMouseDown {
            let is_detail = owner.get_webview_window("island").is_some_and(|handle| {
                window_handle(&handle).is_some_and(|window| window.windowNumber() == number)
            });
            if is_detail {
                with_windows(|windows| {
                    if windows
                        .detail
                        .as_ref()
                        .is_some_and(|detail| !detail.pinned && !detail.closing)
                    {
                        windows.pin_detail(&owner);
                    }
                });
            }
            return event.as_ptr();
        }
        let target = WINDOWS.with_borrow(|windows| {
            windows
                .status
                .iter()
                .chain(&windows.chrome)
                .chain(&windows.cameras)
                .find(|(_, overlay)| {
                    overlay.panel.windowNumber() == number
                        && overlay.panel.isVisible()
                        && !overlay.panel.ignoresMouseEvents()
                })
                .map(|(id, _)| id.clone())
        });
        if let Some(id) = target {
            with_windows(|windows| windows.open(&owner, id, true, mtm));
            std::ptr::null_mut()
        } else {
            event.as_ptr()
        }
    });
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::LeftMouseDown | NSEventMask::LeftMouseUp,
            &click,
        )
    };
    with_windows(|windows| {
        windows.screen_observer = Some(observer);
        windows.click_monitor = monitor;
    });

    let owner = app.clone();
    let tick = RcBlock::new(move |_: NonNull<NSTimer>| {
        let mtm = MainThreadMarker::new().unwrap();
        with_windows(|windows| {
            let pointer = NSEvent::mouseLocation();
            let now = Instant::now();
            let moved = windows
                .last_pointer
                .is_some_and(|previous| previous != pointer);
            let pointer_changed = windows.last_pointer != Some(pointer);
            windows.last_pointer = Some(pointer);
            let hover_due = windows.hover_after.is_some_and(|until| now >= until)
                || windows
                    .detail
                    .as_ref()
                    .and_then(|detail| detail.leave_after)
                    .is_some_and(|until| now >= until);
            let motion = windows.presentation.motion;
            let interval = windows.rotation_interval;
            let rotation_due = windows.rotation.needs_frame(now, interval, motion)
                || windows.rotation.opacity(now, interval, motion) != windows.status_alpha;
            if pointer_changed
                || hover_due
                || rotation_due
                || windows
                    .preview
                    .as_ref()
                    .is_some_and(|(_, until)| now >= *until)
                || windows.detail_frame.running()
                || windows.chrome.values().any(|panel| {
                    (panel.panel.isVisible()
                        && (panel.transition.running() || panel.width.running()))
                        || panel.restore_after.is_some_and(|until| now >= until)
                })
            {
                let settings = owner.state::<Arc<AppState>>().settings.get().settings;
                windows.paint(&owner, &settings, mtm);
                windows.update_detail_hover(&owner, &settings, pointer, now, moved, mtm);
            }
            if windows.drag.is_some() {
                windows.move_drag(&owner, pointer, NSEvent::pressedMouseButtons() & 1 == 0);
            }
        });
    });
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(1. / 60., true, &tick);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    }
}

pub fn settings_changed(app: &AppHandle, settings: &Settings) {
    let mtm = MainThreadMarker::new().unwrap();
    with_windows(|windows| {
        let now = Instant::now();
        windows.apply(app, settings, mtm);
        if windows.last_pointer.is_some() {
            windows.update_detail_hover(app, settings, NSEvent::mouseLocation(), now, false, mtm);
        }
        if windows.drag.is_none() && settings.pet_scale != windows.pet_scale {
            if let Some(frame) = windows.place_pet(app, settings, false) {
                windows.persist_pet(app, frame);
            }
        }
    });
}

pub fn observe(app: &AppHandle, sequence: u64, status: &IslandStatus) {
    let status = status.clone();
    let owner = app.clone();
    let _ = app.run_on_main_thread(move || {
        let mtm = MainThreadMarker::new().unwrap();
        with_windows(|windows| windows.observe(&owner, sequence, status, mtm));
    });
}

pub fn presentation() -> IslandPresentation {
    WINDOWS.with_borrow(|windows| windows.presentation)
}

pub fn displays() -> Vec<Display> {
    WINDOWS.with_borrow(|windows| windows.displays.clone())
}

pub fn show(app: &AppHandle, display: Option<&str>) -> Result<(), String> {
    let mtm = MainThreadMarker::new().unwrap();
    let settings = app.state::<Arc<AppState>>().settings.get().settings;
    with_windows(|windows| {
        let target = match display {
            Some(id) => windows
                .displays
                .iter()
                .find(|s| s.id == id && visible(s, &settings)),
            None => preferred_visible(&windows.displays, &settings),
        }
        .ok_or_else(|| "没有启用灵动岛的显示器".to_string())?;
        windows.open(app, target.id.clone(), true, mtm);
        Ok(())
    })
}

pub fn show_for_board(app: &AppHandle) -> Result<(), String> {
    let mtm = MainThreadMarker::new().unwrap();
    let settings = app.state::<Arc<AppState>>().settings.get().settings;
    with_windows(|windows| {
        let enabled = preferred_visible(&windows.displays, &settings);
        let target = enabled
            .or_else(|| preferred(&windows.displays))
            .ok_or("没有可用显示器")?;
        windows.open_detail(app, target.id.clone(), true, enabled.is_none(), mtm);
        Ok(())
    })
}

pub fn hide(app: &AppHandle) {
    let mtm = MainThreadMarker::new().unwrap();
    let settings = app.state::<Arc<AppState>>().settings.get().settings;
    with_windows(|windows| {
        if let Some(detail) = &mut windows.detail {
            detail.closing = true;
            detail.leave_after = None;
            windows.hover_target = Some(detail.display.clone());
            windows.hover_blocked = true;
        }
        windows.hover_after = None;
        windows.paint(app, &settings, mtm);
    });
}

pub fn preview(display: &str) {
    with_windows(|windows| {
        windows.preview = Some((display.into(), Instant::now() + Duration::from_secs(3)));
    });
}

pub fn size(app: &AppHandle, height: f64) {
    let settings = app.state::<Arc<AppState>>().settings.get().settings;
    with_windows(|windows| {
        windows.detail_height = height;
        let motion = settings.effective_island_motion(windows.system_reduced, windows.low_power);
        windows.place_detail(app, &settings, motion, Instant::now());
    });
}

pub fn pet_visibility(app: &AppHandle, visible: bool) {
    if let Some(handle) = app.get_webview_window("pet") {
        if let Some(window) = window_handle(&handle) {
            if visible {
                window.orderFrontRegardless();
            } else {
                with_windows(|windows| windows.drag = None);
                window.orderOut(None);
            }
        }
    }
}

pub fn start_pet_drag(app: &AppHandle) {
    with_windows(|windows| windows.start_drag(app));
}
