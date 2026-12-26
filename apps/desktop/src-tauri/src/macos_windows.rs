//! Native overlay and pet windows. All AppKit objects live on the main thread.
use crate::display::geometry::{at, menu_at, preferred, Display, Rect};
use crate::display::IslandExpandMode;
use crate::island_animation::{smooth, FrameTransition, IslandFrame};
use crate::island_compact::{CompactState, DisplayPreview, RowMetrics, STATUS_HEIGHT};
use crate::island_status::{rotation::Rotation, IslandStatus, StatusGroup};
use crate::settings::{IslandDismissMode, IslandMotion, Settings};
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

const DETAIL_WIDTH: f64 = 400.;
const HOVER_OPEN_DELAY: Duration = Duration::from_millis(350);
const HOVER_CLOSE_DELAY: Duration = Duration::from_millis(300);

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

// NSTextField has a two-point text inset on each side. Use a dedicated
// unmounted field so measuring the next page never changes the visible one.
const FIELD_INSET: f64 = 2.;

#[derive(Clone, Copy, PartialEq)]
struct TextBounds {
    width: f64,
    leading: f64,
    trailing: f64,
}

struct TextMeter {
    field: Retained<NSTextField>,
    cache: HashMap<String, TextBounds>,
}

impl TextMeter {
    fn new(mtm: MainThreadMarker) -> Self {
        let field = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        field.setFont(Some(&NSFont::systemFontOfSize(11.)));
        Self {
            field,
            cache: HashMap::new(),
        }
    }

    fn measure(&mut self, text: &str) -> TextBounds {
        if let Some(bounds) = self.cache.get(text) {
            return *bounds;
        }
        self.field.setStringValue(&NSString::from_str(text));
        let value = self.field.attributedStringValue();
        let advance = value.size().width;
        let ink = value.boundingRectWithSize_options_context(
            NSSize::new(1024., 48.),
            NSStringDrawingOptions::UsesDeviceMetrics,
            None,
        );
        let bounds = TextBounds {
            width: advance.ceil().max(1.),
            leading: ink.origin.x.max(0.),
            trailing: (advance - ink.origin.x - ink.size.width).max(0.),
        };
        if self.cache.len() >= 128 {
            self.cache.clear();
        }
        self.cache.insert(text.to_owned(), bounds);
        bounds
    }
}

#[derive(Clone, PartialEq)]
struct StatusRow {
    left: String,
    right: String,
    short_meta: Option<(String, TextBounds)>,
    hosts: Vec<HostId>,
    metrics: RowMetrics,
    leading: f64,
    trailing: f64,
}

impl StatusRow {
    fn new(
        group: &StatusGroup,
        pending_dot: bool,
        settings: &Settings,
        meter: &mut TextMeter,
    ) -> Self {
        let language = settings.language;
        let left = language
            .text(if group.label.is_empty() {
                "待命中"
            } else {
                group.label
            })
            .to_owned();
        let right = if let Some(count) = group.count {
            language.text("{0} 项").replace("{0}", &count.to_string())
        } else if group.meta.is_empty() {
            "⌄".into()
        } else {
            language.text(&group.meta).to_owned()
        };
        let hosts: Vec<_> = group
            .hosts
            .iter()
            .copied()
            .filter(|host| {
                settings.island_show_agent_icons && settings.island_icon_hosts.contains(host)
            })
            .collect();
        let label = meter.measure(&left);
        let meta = meter.measure(&right);
        // A very small fixed width can clip both halves. Keep the number,
        // or omit the redundant "Running" while retaining the work label.
        let short_meta = group
            .count
            .map(|n| n.to_string())
            .or_else(|| (group.meta == "运行中").then(|| "⌄".to_owned()))
            .map(|text| {
                let bounds = meter.measure(&text);
                (text, bounds)
            });
        let metrics = RowMetrics {
            label: label.width,
            meta: meta.width,
            icons: hosts.len(),
            pending_dot,
        };
        Self {
            left,
            right,
            short_meta,
            hosts,
            metrics,
            leading: label.leading,
            trailing: meta.trailing,
        }
    }

    fn width_metrics(&self, meter: &mut TextMeter) -> RowMetrics {
        let mut metrics = self.metrics;
        if self.right.ends_with('%') {
            metrics.meta = metrics.meta.max(meter.measure("100%").width);
        }
        metrics
    }
}

#[derive(Clone, Copy, PartialEq)]
enum LabelArea {
    Row(f64, f64),
    Wings([Rect; 2]),
}

#[derive(PartialEq)]
struct LabelLayout {
    row: StatusRow,
    area: LabelArea,
    scale: f64,
}

#[derive(Clone, Copy)]
struct StatusContent<'a> {
    row: &'a StatusRow,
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
    geometry: (Rect, Rect, f64, f64),
}

struct Overlay {
    panel: Retained<NSPanel>,
    left: Retained<NSTextField>,
    right: Retained<NSTextField>,
    dot: Retained<NSView>,
    icons: Vec<(HostId, Retained<NSImageView>)>,
    more: Retained<NSTextField>,
    compact: CompactState,
    transition: FrameTransition,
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
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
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
        let more = label();
        more.setHidden(true);
        more.setFont(Some(&NSFont::systemFontOfSize(10.)));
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
            more,
            compact: CompactState::default(),
            transition: FrameTransition::default(),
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

    // A hit target must not paint a second silhouette over the rounded backing.
    // AppKit passes through fully transparent pixels even on an interactive panel.
    fn hit_target(mtm: MainThreadMarker) -> Self {
        let overlay = Self::new(mtm);
        if let Some(layer) = overlay.panel.contentView().and_then(|view| view.layer()) {
            layer.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0., 0.01).CGColor()));
        }
        overlay.panel.setLevel(NSStatusWindowLevel + 2);
        overlay
    }

    fn clip_menu(&mut self, camera: Option<Rect>, bar_bottom: f64, shape: IslandFrame) {
        let Some(layer) = self.panel.contentView().and_then(|view| view.layer()) else {
            return;
        };
        // Clear the entire header before the WebView fades in. Round the
        // shoulders of a calibrated status row where it meets the menu bar.
        let amount = smooth(shape.menu_clip) * shape.label_alpha();
        let Some(camera) = camera.filter(|_| amount > 0.) else {
            if self.notch_mask.take().is_some() {
                unsafe { layer.setMask(None) };
            }
            return;
        };
        let frame = self.frame;
        let camera = Rect {
            x: frame.x + (camera.x - frame.x) * amount,
            w: frame.w + (camera.w - frame.w) * amount,
            ..camera
        };
        let geometry = (frame, camera, bar_bottom, shape.radius);
        if self
            .notch_mask
            .as_ref()
            .is_some_and(|mask| mask.geometry == geometry)
        {
            return;
        }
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
        mask.camera.setMaskedCorners(
            CACornerMask::LayerMinXMinYCorner | CACornerMask::LayerMaxXMinYCorner,
        );
        mask.camera.setCornerRadius(shape.radius);
        mask.bottom.setMaskedCorners(
            CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner,
        );
        mask.bottom.setCornerRadius(shape.radius.min(depth / 2.));
        mask.bottom.setFrame(native(Rect {
            x: 0.,
            y: 0.,
            w: frame.w,
            h: depth,
        }));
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
            self.more.setHidden(true);
            self.dot.setHidden(true);
            for (_, icon) in &self.icons {
                icon.setHidden(true);
            }
        }
    }

    fn capsule(&mut self, content: StatusContent<'_>, frame: Rect, scale: f64) {
        let area = LabelArea::Row(frame.w, frame.h);
        // Keep the old marks while the shell grows. Otherwise a single update
        // flashes several different overflow counts before all the icons fit.
        if let Some(progress) = self.transition.widening_progress(frame.w) {
            if let Some(previous) = self.text.as_ref().filter(|p| {
                matches!(p.area, LabelArea::Row(..)) && p.row.hosts.len() < content.row.hosts.len()
            }) {
                let previous = previous.row.clone();
                if progress < 0.72 {
                    self.labels(
                        StatusContent {
                            row: &previous,
                            opacity: content.opacity * smooth((0.72 - progress) / 0.46),
                        },
                        area,
                        scale,
                    );
                    return;
                }
            }
        }
        self.labels(content, area, scale);
    }

    fn labels(&mut self, content: StatusContent<'_>, area: LabelArea, scale: f64) {
        for field in [&self.left, &self.right, &self.more] {
            field.setAlphaValue(content.opacity);
        }
        self.dot.setAlphaValue(content.opacity);
        for (_, icon) in &self.icons {
            icon.setAlphaValue(content.opacity);
        }
        let row = content.row;
        if self.text.as_ref().is_some_and(|layout| {
            layout.row == *row && layout.area == area && layout.scale == scale
        }) {
            return;
        }

        let field = |label: &NSTextField, text: &str, frame: Rect, align: NSTextAlignment| {
            label.setHidden(frame.w < 5.);
            label.setFont(Some(&NSFont::systemFontOfSize(frame.h - 3.)));
            label.setAlignment(align);
            label.setStringValue(&NSString::from_str(text));
            label.setFrame(native(frame));
        };
        self.more.setHidden(true);
        self.dot.setHidden(!row.metrics.pending_dot);
        let placements = match area {
            LabelArea::Row(width, height) => {
                let mut metrics = row.metrics;
                let (meta, trailing) = if let Some((text, bounds)) = row
                    .short_meta
                    .as_ref()
                    .filter(|_| !metrics.fits_text(width))
                {
                    metrics.meta = bounds.width;
                    (text, bounds.trailing)
                } else {
                    (&row.right, row.trailing)
                };
                let layout = metrics.layout(width, height, scale);
                let padded = |r: Rect| Rect {
                    x: r.x - FIELD_INSET,
                    w: r.w + FIELD_INSET * 2.,
                    ..r
                };
                // Shift only by whole blank pixels outside the glyphs. The
                // visible ink then lines up with the opposite icon or text.
                let pixels = |n: f64| (n * scale).floor() / scale;
                let mut left = padded(layout.label);
                if layout.icons.is_empty() && layout.more.is_none() {
                    left.x -= pixels(row.leading);
                }
                let mut right = padded(layout.meta);
                if layout.meta.w == metrics.meta {
                    right.x += pixels(trailing);
                }
                field(&self.left, &row.left, left, NSTextAlignment::Left);
                field(&self.right, meta, right, NSTextAlignment::Right);
                if let Some(dot) = layout.dot {
                    self.dot.setFrame(native(dot));
                }
                if let Some(more) = layout.more {
                    let count = row.hosts.len() - layout.icons.len();
                    // Centered NSTextFields have an extra inset on both sides.
                    self.more.setFrame(native(padded(padded(more))));
                    self.more
                        .setStringValue(&NSString::from_str(&format!("+{count}")));
                    self.more.setHidden(false);
                }
                layout.icons
            }
            LabelArea::Wings([left, right]) => {
                let (left_label, placements) =
                    crate::island_status::layout_icons(left, row.hosts.len(), scale);
                field(&self.left, &row.left, left_label, NSTextAlignment::Center);
                field(
                    &self.right,
                    &row.right,
                    Rect {
                        y: right.y + (right.h - 14.) / 2.,
                        h: 14.,
                        ..right
                    },
                    NSTextAlignment::Center,
                );
                if row.metrics.pending_dot {
                    let available = (left_label.w - 7.).max(0.);
                    let text_width = self
                        .left
                        .sizeThatFits(NSSize::new(left_label.w, left_label.h))
                        .width
                        .min(available);
                    self.left.setFrame(native(Rect {
                        w: available,
                        ..left_label
                    }));
                    self.dot.setFrame(native(Rect {
                        x: left_label.x + (available + text_width) / 2. + 2.,
                        y: left_label.y + (left_label.h - 4.) / 2.,
                        w: 4.,
                        h: 4.,
                    }));
                }
                placements
            }
        };
        for (_, icon) in &self.icons {
            icon.setHidden(true);
        }
        if let Some(view) = self.panel.contentView() {
            let mtm = view.mtm();
            for (host, frame) in row.hosts.iter().zip(placements) {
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
        self.text = Some(LabelLayout {
            row: row.clone(),
            area,
            scale,
        });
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
    open: bool,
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
    opened_at: f64,
}

impl Detail {
    fn dismisses_on_click(&self, mode: IslandDismissMode, timestamp: f64, inside: bool) -> bool {
        mode == IslandDismissMode::OutsideClick
            && self.pinned
            && !self.closing
            && timestamp >= self.opened_at
            && !inside
    }
}

#[cfg(test)]
#[test]
fn only_current_fixed_outside_clicks_dismiss_detail() {
    let mut detail = Detail {
        temporary: false,
        display: "screen-1".into(),
        pinned: false,
        closing: false,
        leave_after: None,
        opened_at: 10.,
    };
    assert!(!detail.dismisses_on_click(IslandDismissMode::OutsideClick, 11., false));
    detail.pinned = true;
    assert!(!detail.dismisses_on_click(IslandDismissMode::Button, 11., false));
    assert!(!detail.dismisses_on_click(IslandDismissMode::OutsideClick, 11., true));
    assert!(!detail.dismisses_on_click(IslandDismissMode::OutsideClick, 9., false));
    assert!(detail.dismisses_on_click(IslandDismissMode::OutsideClick, 11., false));
    detail.closing = true;
    assert!(!detail.dismisses_on_click(IslandDismissMode::OutsideClick, 11., false));
}

#[derive(Default)]
struct Windows {
    displays: Vec<Display>,
    chrome: HashMap<String, Overlay>,
    status: HashMap<String, Overlay>,
    cameras: HashMap<String, Overlay>,
    status_model: IslandStatus,
    rotation: Rotation,
    meter: Option<TextMeter>,
    rotation_interval: Duration,
    sequence: u64,
    hover_target: Option<String>,
    hover_after: Option<Instant>,
    hover_blocked: bool,
    detail: Option<Detail>,
    detail_mask: Option<Retained<CALayer>>,
    presentation: IslandPresentation,
    system_reduced: bool,
    low_power: bool,
    motion_observers: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    preview: Option<DisplayPreview>,
    last_pointer: Option<NSPoint>,
    detail_height: f64,
    pet_scale: f64,
    drag: Option<Drag>,
    screen_observer: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    click_monitor: Option<Retained<objc2::runtime::AnyObject>>,
    global_click_monitor: Option<Retained<objc2::runtime::AnyObject>>,
    compact_press: Option<isize>,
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
        if self.preview.as_mut().is_some_and(|p| !p.advance(now)) {
            self.preview = None;
        }
        let motion = settings.effective_island_motion(self.system_reduced, self.low_power);
        let mut presentation = IslandPresentation {
            motion,
            open: self.detail.as_ref().is_some_and(|detail| !detail.closing),
            ..Default::default()
        };
        let mut closed = false;
        let interval = Duration::from_secs(settings.island_rotation_seconds.into());
        self.rotation_interval = interval;
        self.rotation.update(&self.status_model, now, interval);
        let (group, pending_dot, opacity) = self.rotation.sample(&self.status_model, now, motion);
        let meter = self.meter.get_or_insert_with(|| TextMeter::new(mtm));
        let row = StatusRow::new(group, pending_dot, settings, meter);
        let content = StatusContent { row: &row, opacity };
        // Reserve both rotation pages, even while the old one is fading out.
        let status = &self.status_model;
        let metrics = |g: &StatusGroup, dot: bool, meter: &mut TextMeter| {
            if g == group && dot == pending_dot {
                row.width_metrics(meter)
            } else {
                StatusRow::new(g, dot, settings, meter).width_metrics(meter)
            }
        };
        let work = status
            .work
            .as_ref()
            .map(|g| metrics(g, status.pending.is_some(), meter));
        let pending = status.pending.as_ref().map(|g| metrics(g, false, meter));
        let fallback =
            (work.is_none() && pending.is_none()).then(|| metrics(&status.fallback, false, meter));
        let pages = [work, pending, fallback];
        let menu = menu_at(&self.displays, pointer.x, pointer.y);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for display in &self.displays {
            let id = &display.id;
            let open = self.detail.as_ref().filter(|detail| &detail.display == id);
            let preview = self.preview.as_ref().filter(|p| p.display == *id);
            let active = preview.is_some() || self.status_model.active;
            let hidden = !visible(display, settings) || (settings.island_idle_hidden && !active);
            if hidden && open.is_none() && !self.chrome.get(id).is_some_and(|c| c.panel.isVisible())
            {
                continue;
            }
            let defaults = Default::default();
            let prefs = settings.island_displays.get(id).unwrap_or(&defaults);

            let notch = display.camera.is_some();
            let chrome = self
                .chrome
                .entry(id.clone())
                .or_insert_with(|| Overlay::new(mtm));
            let height = prefs.height.unwrap_or((display.bar - 4.).max(16.));
            let required = pages
                .iter()
                .flatten()
                .map(|row| row.preferred_width(height))
                .fold(0., f64::max);
            let body = chrome.compact.position(now, display, prefs, required);
            let below = chrome.compact.lowered;
            let status_top = below.top();
            let in_status = pointer.x >= below.x
                && pointer.x < below.right()
                && pointer.y >= below.y
                && pointer.y <= display.frame.top()
                && !self
                    .displays
                    .iter()
                    .any(|other| other.id != *id && other.frame.contains(pointer.x, pointer.y));
            let moved = chrome.compact.hover(
                now,
                menu.is_some_and(|screen| screen.id == *id)
                    || preview.is_some_and(DisplayPreview::in_menu),
                in_status,
                prefs,
            );
            let mut compact = chrome.compact.target(display, body, prefs, active);
            let show_status = compact.status > 0.;
            let mut invisible = IslandFrame::compact(body, compact.radius);
            invisible.opacity = 0.;
            if hidden {
                compact = invisible;
            }
            let expanded =
                open.map(|_| detail_layout(display, body, self.detail_height, &mut presentation));
            let closing = open.is_some_and(|detail| detail.closing);
            let target = expanded
                .filter(|_| !closing)
                .map(IslandFrame::expanded)
                .unwrap_or(compact);
            if !chrome.panel.isVisible() {
                chrome
                    .transition
                    .reset(if hidden || settings.island_idle_hidden {
                        invisible
                    } else {
                        compact
                    });
            }
            let mut shape = if moved && open.is_none() && !hidden {
                chrome.transition.update_menu(
                    now,
                    target,
                    motion,
                    Some(prefs.menu_move_ms.unwrap_or(240)),
                )
            } else {
                chrome.transition.update(now, target, motion)
            };
            shape.bounds = display.frame.contain(shape.bounds);
            let frame = shape.bounds;
            let settled = !chrome.transition.running();
            let collapsed = open.is_none() || (closing && settled);
            closed |= closing && settled;
            if hidden && collapsed && settled {
                chrome.hide();
                chrome.compact = CompactState::default();
                if let Some(panel) = self.status.get(id) {
                    panel.hide();
                }
                if let Some(panel) = self.cameras.get(id) {
                    panel.hide();
                }
                continue;
            }

            // A single panel owns all black pixels, including both lower camera corners.
            // Neither the hit targets nor the WebView ever replace it during a transition.
            let interactive = collapsed
                && !hidden
                && !notch
                && chrome.compact.retracted
                && frame.top() <= display.frame.top() - display.bar;
            chrome.panel.setAlphaValue(shape.opacity);
            chrome.draw(frame, shape.radius, notch, interactive);
            chrome.clip_menu(display.camera, display.frame.top() - display.bar, shape);
            if let Some(camera) = display.camera {
                let panel = self
                    .cameras
                    .entry(id.clone())
                    .or_insert_with(|| Overlay::hit_target(mtm));
                panel.draw(camera, shape.radius, true, collapsed && !hidden);
            }
            if let Some(layout) = expanded {
                if let Some(handle) = app.get_webview_window("island") {
                    if let Some(window) = window_handle(&handle) {
                        place_detail(window, &mut self.detail_mask, layout, shape, closing, notch);
                    }
                }
            }
            let content = StatusContent {
                opacity: content.opacity * shape.label_alpha(),
                ..content
            };
            if !notch {
                chrome.capsule(content, frame, display.scale);
                if let Some(panel) = self.status.get(id) {
                    panel.hide();
                }
                if let Some(panel) = self.cameras.get(id) {
                    panel.hide();
                }
                continue;
            }
            let drawn_wing = (frame.w - body.w) / 2.;
            if shape.wings > 0. && drawn_wing > 30. {
                chrome.labels(
                    StatusContent {
                        opacity: content.opacity
                            * smooth(shape.wings)
                            * smooth((drawn_wing - 30.) / 10.),
                        ..content
                    },
                    LabelArea::Wings(status_columns(frame, 3., drawn_wing - 6., body.h)),
                    display.scale,
                );
            } else {
                chrome.hide_labels();
            }
            let visible_height = (status_top - frame.y).min(STATUS_HEIGHT);
            if shape.status > 0. && visible_height > 14. {
                let panel = self
                    .status
                    .entry(id.clone())
                    .or_insert_with(|| Overlay::hit_target(mtm));
                let region = center_rect(
                    below.center(),
                    status_top,
                    below.w.min(frame.w),
                    visible_height,
                );
                panel.draw(
                    region,
                    shape.radius,
                    true,
                    collapsed && show_status && !hidden,
                );
                panel.labels(
                    StatusContent {
                        opacity: content.opacity
                            * shape.opacity
                            * smooth(shape.status)
                            * smooth((visible_height - 14.) / 12.),
                        ..content
                    },
                    LabelArea::Row(region.w, region.h),
                    display.scale,
                );
            } else if let Some(panel) = self.status.get(id) {
                panel.hide();
            }
        }
        if closed {
            self.finish_close(app);
            presentation = IslandPresentation {
                motion,
                ..Default::default()
            };
        }
        CATransaction::commit();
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
        self.hover_blocked = false;
        self.detail = Some(Detail {
            temporary,
            display: id,
            pinned,
            closing: false,
            leave_after: None,
            opened_at: NSProcessInfo::processInfo().systemUptime(),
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
            detail.opened_at = NSProcessInfo::processInfo().systemUptime();
        }
        if let Some(handle) = app.get_webview_window("island") {
            let _ = handle.set_focus();
        }
        self.mark_detail_read(&app.state::<Arc<AppState>>());
    }

    fn detail_contains(&self, pointer: NSPoint) -> bool {
        self.detail.as_ref().is_some_and(|detail| {
            self.chrome.get(&detail.display).is_some_and(|chrome| {
                chrome.panel.isVisible()
                    && chrome.style.is_some_and(|(radius, notch, _)| {
                        chrome
                            .frame
                            .contains_rounded(pointer.x, pointer.y, radius, notch)
                    })
            })
        })
    }

    fn dismiss_on_outside_click(
        &mut self,
        app: &AppHandle,
        pointer: NSPoint,
        timestamp: f64,
        mtm: MainThreadMarker,
    ) -> bool {
        let settings = app.state::<Arc<AppState>>().settings.get().settings;
        if self.detail.as_ref().is_some_and(|detail| {
            detail.dismisses_on_click(
                settings.island_dismiss_mode,
                timestamp,
                self.detail_contains(pointer),
            )
        }) {
            self.close_detail(app, &settings, mtm);
            return true;
        }
        false
    }

    fn close_detail(&mut self, app: &AppHandle, settings: &Settings, mtm: MainThreadMarker) {
        if let Some(detail) = &mut self.detail {
            detail.closing = true;
            detail.leave_after = None;
            self.hover_target = Some(detail.display.clone());
            self.hover_blocked = true;
        }
        self.hover_after = None;
        self.paint(app, settings, mtm);
    }

    fn hover_display(&self, pointer: NSPoint) -> Option<&Display> {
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
            chrome.panel.isVisible()
                && chrome.compact.retracted
                && chrome.compact.lowered.contains(pointer.x, pointer.y)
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
            if detail.pinned || (detail.closing && self.hover_blocked) {
                return;
            }
            let on_other_screen = self.displays.iter().any(|display| {
                display.id != detail.display && display.frame.contains(pointer.x, pointer.y)
            });
            let inside = !on_other_screen
                && self.chrome.get(&detail.display).is_some_and(|chrome| {
                    let frame = chrome.frame;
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
            if detail.closing {
                if inside && hover_enabled && moved {
                    detail.closing = false;
                    self.paint(app, settings, mtm);
                }
            } else if inside && hover_enabled {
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
            .hover_display(pointer)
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

fn detail_layout(
    display: &Display,
    body: Rect,
    height: f64,
    presentation: &mut IslandPresentation,
) -> Rect {
    let top = display.frame.top();
    let width = display.camera.map_or(DETAIL_WIDTH.max(body.w), |camera| {
        DETAIL_WIDTH.max(camera.w + 2. * ((camera.center() - body.center()).abs() + 72.))
    });
    let header = display
        .camera
        .map_or(0., |camera| display.bar.max(camera.h));
    let area = Rect {
        h: top - display.work.y,
        ..display.work
    };
    let layout = area.contain(center_rect(
        body.center(),
        top,
        width,
        height.clamp(140., 900.) + header,
    ));
    if let Some(camera) = display.camera {
        presentation.attached = true;
        presentation.header_height = header;
        presentation.camera_left = (camera.x - layout.x).clamp(0., layout.w);
        presentation.camera_right = (camera.right() - layout.x).clamp(0., layout.w);
    }
    layout
}

// Keep WebKit at its final layout size. Only the native clipping layer follows
// the outline, so changing width cannot rewrap text and retrigger ResizeObserver.
fn place_detail(
    window: &NSWindow,
    mask: &mut Option<Retained<CALayer>>,
    layout: Rect,
    shape: IslandFrame,
    closing: bool,
    notch: bool,
) {
    if rect(window.frame()) != layout {
        window.setFrame_display(native(layout), true);
    }
    window.setLevel(NSStatusWindowLevel + 3);
    window.setIgnoresMouseEvents(closing || shape.detail < 0.95);
    window.setAlphaValue(shape.detail_alpha() * shape.opacity);
    let Some(view) = window.contentView() else {
        return;
    };
    if !view.wantsLayer() {
        view.setWantsLayer(true);
    }
    let Some(layer) = view.layer() else { return };
    let clip = mask.get_or_insert_with(|| {
        let clip = CALayer::layer();
        clip.setBackgroundColor(Some(&NSColor::blackColor().CGColor()));
        // This mask is retained here, belongs only to this window and has no superlayer.
        unsafe { layer.setMask(Some(&clip)) };
        clip
    });
    let bounds = shape.bounds;
    let flipped = view.isFlipped();
    clip.setFrame(native(Rect {
        x: bounds.x - layout.x,
        y: if flipped {
            layout.top() - bounds.top()
        } else {
            bounds.y - layout.y
        },
        ..bounds
    }));
    let lower = CACornerMask::LayerMinXMinYCorner | CACornerMask::LayerMaxXMinYCorner;
    let upper = CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner;
    clip.setMaskedCorners(if !notch {
        lower | upper
    } else if flipped {
        upper
    } else {
        lower
    });
    clip.setCornerRadius(shape.radius);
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
        let kind = mouse_event.r#type();
        let pointer = mouse_event.window(mtm).map_or_else(
            || mouse_event.locationInWindow(),
            |window| window.convertPointToScreen(mouse_event.locationInWindow()),
        );
        if kind != NSEventType::LeftMouseUp {
            let is_detail = owner.get_webview_window("island").is_some_and(|handle| {
                window_handle(&handle).is_some_and(|window| window.windowNumber() == number)
            });
            with_windows(|windows| {
                windows.compact_press = None;
                if windows.dismiss_on_outside_click(&owner, pointer, mouse_event.timestamp(), mtm) {
                    return;
                }
                if kind == NSEventType::LeftMouseDown {
                    if is_detail
                        && windows.detail_contains(pointer)
                        && windows
                            .detail
                            .as_ref()
                            .is_some_and(|detail| !detail.pinned && !detail.closing)
                    {
                        windows.pin_detail(&owner);
                    }
                    // Only a press that began with no fixed detail may open a
                    // compact overlay. In particular, do not reopen it on the
                    // mouse-up of a click that just dismissed another screen.
                    if !windows.detail.as_ref().is_some_and(|detail| detail.pinned) {
                        windows.compact_press = Some(number);
                    }
                }
            });
            return event.as_ptr();
        }
        let pressed_here = with_windows(|windows| windows.compact_press.take() == Some(number));
        if !pressed_here {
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
            NSEventMask::LeftMouseDown
                | NSEventMask::LeftMouseUp
                | NSEventMask::RightMouseDown
                | NSEventMask::OtherMouseDown,
            &click,
        )
    };
    // AppKit's local monitor sees only this process. Its global mouse-only
    // counterpart delivers clicks in other applications without consuming them
    // or requesting keyboard/Accessibility privileges. Both run on the main thread.
    let owner = app.clone();
    let global_click = RcBlock::new(move |event: NonNull<NSEvent>| {
        let mtm = MainThreadMarker::new().unwrap();
        let event = unsafe { event.as_ref() };
        // A global event has no local NSWindow; its location is in screen coordinates.
        let pointer = event.locationInWindow();
        with_windows(|windows| {
            windows.compact_press = None;
            windows.dismiss_on_outside_click(&owner, pointer, event.timestamp(), mtm);
        });
    });
    let global_monitor = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(
        NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown,
        &global_click,
    );
    with_windows(|windows| {
        windows.screen_observer = Some(observer);
        windows.click_monitor = monitor;
        windows.global_click_monitor = global_monitor;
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
            let rotation_due = windows.rotation.needs_frame(now, windows.rotation_interval);
            if pointer_changed
                || hover_due
                || rotation_due
                || windows.preview.as_ref().is_some_and(|p| p.due(now))
                || windows.chrome.values().any(|panel| {
                    (panel.panel.isVisible() && panel.transition.running())
                        || panel.compact.due(now)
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
    with_windows(|windows| windows.close_detail(app, &settings, mtm));
}

pub fn preview(display: &str) {
    with_windows(|windows| {
        windows.preview = Some(DisplayPreview::geometry(display, Instant::now()));
    });
}

pub fn preview_menu(app: &AppHandle, id: &str) -> Result<(), String> {
    let settings = app.state::<Arc<AppState>>().settings.get().settings;
    with_windows(|windows| {
        if !windows
            .displays
            .iter()
            .any(|d| d.id == id && visible(d, &settings))
        {
            return Err("没有启用灵动岛的显示器".into());
        }
        if windows
            .detail
            .as_ref()
            .is_some_and(|d| d.display == id && !d.closing)
        {
            return Err("请先收起此屏的灵动岛详情。".into());
        }
        let defaults = Default::default();
        let prefs = settings.island_displays.get(id).unwrap_or(&defaults);
        windows.preview = Some(DisplayPreview::menu(id, Instant::now(), prefs));
        windows.paint(app, &settings, MainThreadMarker::new().unwrap());
        Ok(())
    })
}

pub fn size(app: &AppHandle, height: f64) {
    let settings = app.state::<Arc<AppState>>().settings.get().settings;
    with_windows(|windows| {
        windows.detail_height = height;
        if windows.detail.is_some() {
            windows.paint(app, &settings, MainThreadMarker::new().unwrap());
        }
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
