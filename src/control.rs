//! The measures and the parts that controls share, as AppKit draws them on
//! macOS 26: 24 points tall, a borderless translucent fill and corners of
//! about 6 points.

use crate::around;
use crate::theme::{Palette, theme};
use gpui_kit::base::GlobalState;
use gpui_kit::component::{window_corner_radii, window_paddings};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, BoxShadow, ContentMask, Corners, Decorations, DispatchPhase, Div, Edges,
    ElementId, FocusHandle, Font, FontFeatureTag, FontFeatures, FontWeight, Global, Hsla,
    InteractiveElement as _, IntoElement, Keystroke, LineCap, LineJoin, Modifiers, MouseButton,
    MouseDownEvent, ParentElement as _, PathBuilder, PathStyle, Pixels, Point, SharedString,
    StrokeOptions, Styled, TextRun, WeakFocusHandle, Window, WindowControlArea, black, canvas, div,
    hsla, point, px, transparent_black, white,
};
use std::cell::Cell;
use std::rc::Rc;

pub const HEIGHT: f32 = 24.;
pub const LARGE: f32 = 28.;
/// Of a small button, for the rows of a table.
pub const SMALL: f32 = 20.;
pub const RADIUS: f32 = 6.;
/// The side of a check box or radio button.
pub const TOGGLE: f32 = 16.;
/// How far the ring of the keyboard goes out of a control, and into it.
const RING: f32 = 3.;
const RING_OVER: f32 = 0.5;
/// The capsule round the items of a toolbar.
pub const GLASS: f32 = 36.;
/// The two parts of a knob's shadow: how far down, its blur and its strength.
const NEAR: (f32, f32, f32) = (1.05, 3.6, 0.075);
const FAR: (f32, f32, f32) = (2.2, 24., 0.11);

pub fn drop_shadow(color: Hsla, down: f32, blur: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color,
        offset: point(px(0.), px(down)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }]
}

/// A line round the parent, `out` points outside of it. A shadow would show
/// through a translucent control.
fn outline(radius: f32, out: f32, width: f32, color: Hsla) -> Div {
    div()
        .absolute()
        .top(px(-out))
        .bottom(px(-out))
        .left(px(-out))
        .right(px(-out))
        .rounded(px(radius + out))
        .border(px(width))
        .border_color(color)
}

/// The ring round the parent, whose corners have the `radius`, while it has
/// the keyboard.
pub fn focus_ring(radius: f32, p: &Palette) -> Div {
    outline(radius, RING, RING + RING_OVER, p.focus_ring)
}

/// The line round a field whose text cannot be taken.
pub(crate) fn wrong_edge(radius: f32, p: &Palette) -> Div {
    outline(radius, 1., 1., p.err)
}

/// Which controls Tab stops at. It always stops at text fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabStops {
    /// At each control.
    #[default]
    All,
    /// As the user has it in the settings of macOS, under "Keyboard
    /// navigation". On other systems, at each control.
    System,
    /// At text fields only, as on macOS without that setting.
    Fields,
}

impl Global for TabStops {}

impl TabStops {
    fn all(cx: &App) -> bool {
        match cx.try_global::<Self>().copied().unwrap_or_default() {
            Self::All => true,
            Self::System => crate::platform::tabs_to_all(),
            Self::Fields => false,
        }
    }
}

/// Chooses which controls Tab stops at, in every window.
pub fn set_tab_stops(stops: TabStops, cx: &mut App) {
    cx.set_global(stops);
    cx.refresh_windows();
}

/// Whether Tab stops at each control now, for the controls that an app draws
/// itself. With [`TabStops::System`] the user can change that at any time.
pub fn tabs_to_all(cx: &App) -> bool {
    TabStops::all(cx)
}

/// The focus of the control `id`, and whether to show its ring: only when the
/// keyboard moved it there, not after a press.
pub fn focus(
    id: impl Into<ElementId>,
    enabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> (FocusHandle, bool) {
    let handle = window.use_keyed_state((id.into(), "focus"), cx, |_, cx| cx.focus_handle());
    let handle = handle.read(cx).clone().tab_index(0);
    let handle = handle.tab_stop(enabled && TabStops::all(cx));
    let shown = enabled
        && handle.is_focused(window)
        && window.last_input_was_keyboard()
        && around::is_active(window);
    (handle, shown)
}

/// What got the keyboard back from what was open over it.
struct Back(WeakFocusHandle);

impl Global for Back {}

/// Gives the keyboard back to what had it before a menu or a panel. A text
/// field keeps its selection then.
pub(crate) fn give_back(to: &FocusHandle, window: &mut Window, cx: &mut App) {
    cx.set_global(Back(to.downgrade()));
    window.focus(to, cx);
}

/// Whether `focus` got the keyboard from [`give_back`]. Tells it once.
pub(crate) fn is_back(focus: &FocusHandle, cx: &mut App) -> bool {
    let is_it = cx.try_global::<Back>().is_some_and(|it| it.0 == *focus);
    if is_it {
        cx.remove_global::<Back>();
    }
    is_it
}

/// The capsule round an item or a group of items in a toolbar. In a window that
/// is not active it lies flat, as that of the system.
pub fn glass<E: Styled>(element: E, p: &Palette, window: &Window) -> E {
    glass_plate(element, GLASS / 2., p, window)
        .h(px(GLASS))
        .p(px(1.))
        .flex_none()
        .flex()
        .items_center()
}

/// The ground of glass alone, with corners of that `radius`.
pub(crate) fn glass_plate<E: Styled>(element: E, radius: f32, p: &Palette, window: &Window) -> E {
    let (fill, rim, shadow) = match around::is_active(window) {
        true => (p.glass, p.glass_rim, glass_shadow(p)),
        false => (p.overlay(0.051, 0.094), transparent_black(), Vec::new()),
    };
    // A border would lie over a number at the corner of a button.
    let mut shadow = shadow;
    shadow.push(BoxShadow {
        color: rim,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(1.),
        inset: true,
    });
    element.rounded(px(radius)).bg(fill).shadow(shadow)
}

/// The shadow of a capsule in a window that is active.
pub(crate) fn glass_shadow(p: &Palette) -> Vec<BoxShadow> {
    drop_shadow(p.glass_shadow, 6.75, 15.85)
}

/// What an icon or a word in a capsule is drawn in.
pub(crate) fn glass_ink(disabled: bool, p: &Palette, window: &Window) -> Hsla {
    match (disabled, around::is_active(window)) {
        (true, true) => p.text_disabled,
        (true, false) => p.overlay(0.108, 0.17),
        (false, true) => p.control_text,
        (false, false) => p.overlay(0.26, 0.278),
    }
}

/// Where the contents of the window are, for an app that lays something out by
/// the size of the window. On Linux the toolkit can draw the edge and the shadow
/// of a window, and those count in `Window::viewport_size`.
pub fn window_area(window: &Window) -> Bounds<Pixels> {
    let round = window_paddings(window);
    let room = window.viewport_size();
    Bounds::from_corners(
        point(round.left, round.top),
        point(room.width - round.right, room.height - round.bottom),
    )
}

/// Lays `it`, which is `deferred`, over the window from `top` on, with the line
/// that the toolkit draws round the window on Linux, and in the corners of that.
pub(crate) fn over_frame(it: Div, top: Pixels, window: &Window, cx: &App) -> Div {
    let round = window_corner_radii(window, cx);
    // There is no such line at an edge that touches another window or the screen.
    let line = |is_free: bool| px(if is_free { -1. } else { 0. });
    let line = match window.window_decorations() {
        Decorations::Client { tiling } => Edges {
            top: line(!tiling.top),
            right: line(!tiling.right),
            bottom: line(!tiling.bottom),
            left: line(!tiling.left),
        },
        Decorations::Server => Edges::default(),
    };
    it.top(top + line.top)
        .right(line.right)
        .bottom(line.bottom)
        .left(line.left)
        .rounded_tl(round.top_left)
        .rounded_tr(round.top_right)
        .rounded_bl(round.bottom_left)
        .rounded_br(round.bottom_right)
}

/// Lets a press on what is at the top of a window move that, and the rest that
/// a title bar does. The system does so only with its own one.
pub(crate) fn window_drag(row: Div, window: &mut Window, cx: &mut App) -> Div {
    if cfg!(target_os = "windows") {
        // It is one for the system, but for what is over it.
        let row = row.window_control_area(WindowControlArea::Drag);
        let row = row.on_mouse_down(MouseButton::Left, |_, _, cx| {
            GlobalState::suppress_text_selection(cx);
        });
        #[cfg(target_os = "windows")]
        let row = row.on_mouse_up(MouseButton::Right, |_, window, cx| {
            cx.stop_propagation();
            crate::platform::window_menu::open(window, cx);
        });
        return row;
    }
    // The window may be drawn again between the press and the first move, and
    // between two presses.
    let state = window.use_keyed_state("window-drag", cx, |_, _| Rc::<Presses>::default());
    let presses = state.read(cx).clone();
    let (moved, others) = (presses.clone(), presses.clone());
    // Sees each press in the window, before the row does.
    let others = canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event(move |event: &MouseDownEvent, phase, _, _| {
                if phase == DispatchPhase::Capture && event.click_count == 1 {
                    others.is_first.set(false);
                }
            });
        },
    );
    row.on_mouse_down(MouseButton::Left, move |event, window, cx| {
        GlobalState::suppress_text_selection(cx);
        // The first press may have been on something that is gone, or that this
        // came over, as a button that opens a sheet.
        if event.click_count == 2 && presses.is_first.take() {
            enlarge(window);
        } else {
            presses.is_held.set(true);
            presses.is_first.set(event.click_count == 1);
        }
    })
    .child(others.absolute().size_0())
    .when(cfg!(target_os = "linux"), |it| {
        it.on_mouse_down(MouseButton::Right, |event, window, _| {
            window.show_window_menu(event.position);
        })
    })
    .on_mouse_move(move |event, window, _| {
        if moved.is_held.take() && event.dragging() {
            window.start_window_move();
        }
    })
}

/// The presses on what moves a window.
#[derive(Default)]
struct Presses {
    /// Whether a move of the pointer may begin to move the window.
    is_held: Cell<bool>,
    /// Whether the last single press in the window was there.
    is_first: Cell<bool>,
}

/// What a double click on a title bar does.
fn enlarge(window: &Window) {
    #[cfg(test)]
    tests::ENLARGED.set(tests::ENLARGED.get() + 1);
    if cfg!(target_os = "macos") {
        // As the user chose it in the settings of the system.
        window.titlebar_double_click();
    } else if window.is_resizable() && !cfg!(test) {
        window.zoom_window();
    }
}

/// How far down the shadow of what floats lies, its blur and its strength.
#[derive(Clone, Copy)]
pub(crate) enum Float {
    Menu,
    Panel,
    Alert,
    Sheet,
}

/// The line round what floats, and the one outside of that.
pub(crate) fn float_edges(p: &Palette) -> (Hsla, Hsla) {
    match p.is_dark() {
        true => (hsla(0.667, 0.02, 0.335, 1.), black().opacity(0.82)),
        false => (white(), black().opacity(0.22)),
    }
}

fn float_shadows(float: Float, p: &Palette) -> Vec<BoxShadow> {
    let (down, blur, strength) = match float {
        Float::Menu => (4., 7.8, 0.25),
        Float::Panel => (7.5, 5.2, 0.18),
        Float::Alert if p.is_dark() => (13.7, 21., 0.45),
        Float::Alert => (13.7, 21., 0.25),
        Float::Sheet if p.is_dark() => (17.5, 18., 0.62),
        Float::Sheet => (17.5, 18., 0.22),
    };
    let mut shadow = drop_shadow(float_edges(p).1, 0., 0.);
    shadow[0].spread_radius = px(0.5);
    shadow.extend(drop_shadow(black().opacity(strength), down, blur));
    shadow
}

/// The line of light inside the edge of what floats.
pub(crate) fn float_rim(radius: f32, p: &Palette) -> Div {
    let line = div().absolute().inset_0().rounded(px(radius));
    line.border_1().border_color(float_edges(p).0)
}

/// The shadow of what floats, as a child of it. Nothing of it is under the
/// parent, where it would show through while that comes or goes.
pub(crate) fn float_shadow(float: Float, radius: f32, p: &Palette) -> impl IntoElement + use<> {
    shadow_around(radius, float_shadows(float, p))
}

/// Shadows outside of the parent only, for one that lets something through.
pub(crate) fn shadow_around(radius: f32, shadows: Vec<BoxShadow>) -> impl IntoElement + use<> {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| paint_around(bounds, radius, &shadows, window),
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Puts `body` into the frame of what floats over the window: with a line of
/// light inside its edge, over the body, and a dark one outside.
/// While it comes or goes it has an `opacity`; nothing of the shadow shows
/// through it then.
pub(crate) fn float(
    body: impl IntoElement,
    float: Float,
    radius: f32,
    opacity: f32,
    p: &Palette,
) -> Div {
    let fill = match float {
        Float::Alert => p.bg_alert,
        Float::Sheet => p.bg_popover,
        Float::Menu | Float::Panel => p.bg_panel,
    };
    let frame = div()
        .relative()
        .rounded(px(radius))
        .bg(fill)
        .child(body)
        .child(float_rim(radius, p));
    if opacity >= 1. {
        return frame.shadow(float_shadows(float, p));
    }
    div()
        .relative()
        .opacity(opacity)
        .child(float_shadow(float, radius, p))
        .child(frame)
}

/// Paints the shadows of a round shape outside of it only.
fn paint_around(bounds: Bounds<Pixels>, radius: f32, shadows: &[BoxShadow], window: &mut Window) {
    /// Further away there is nothing to see of them.
    const REACH: f32 = 100.;
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let radius = radius.min(width / 2.).min(height / 2.);
    let corners = Corners::all(px(radius));
    let scale = window.scale_factor();
    for area in around(width, height, radius, REACH) {
        // The parts meet at whole pixels, else a line shows between them.
        let whole = |it: Pixels| px((f32::from(it) * scale).round() / scale);
        let area = area + bounds.origin;
        let (from, to) = (area.origin, area.bottom_right());
        let mask = ContentMask {
            bounds: Bounds::from_corners(
                point(whole(from.x), whole(from.y)),
                point(whole(to.x), whole(to.y)),
            ),
        };
        window.with_content_mask(Some(mask), |window| {
            window.paint_drop_shadows(bounds, corners, shadows);
        });
    }
}

/// The room round a shape with that `radius`, in parts that do not overlap.
fn around(width: f32, height: f32, radius: f32, reach: f32) -> Vec<Bounds<Pixels>> {
    /// The height of the parts beside a corner.
    const STEP: f32 = 1.;
    let part = |left: f32, top: f32, right: f32, bottom: f32| {
        Bounds::from_corners(point(px(left), px(top)), point(px(right), px(bottom)))
    };
    let mut parts = vec![
        part(-reach, -reach, width + reach, 0.),
        part(-reach, height, width + reach, height + reach),
    ];
    let mut beside = |top: f32, bottom: f32, inset: f32| {
        parts.push(part(-reach, top, inset, bottom));
        parts.push(part(width - inset, top, width + reach, bottom));
    };
    let mut top = 0.;
    while top < radius {
        let bottom = (top + STEP).min(radius);
        let up = radius - (top + bottom) / 2.;
        let inset = radius - (radius * radius - up * up).sqrt();
        beside(top, bottom, inset);
        beside(height - bottom, height - top, inset);
        top = bottom;
    }
    if height > 2. * radius {
        beside(radius, height - radius, 0.);
    }
    parts
}

/// Where a label of that width starts, in half points.
fn label_left(width: f32) -> f32 {
    (width.ceil() - width).round() / 2.
}

fn text_run(text: &SharedString, weight: FontWeight, cx: &App) -> TextRun {
    let font = Font {
        weight,
        ..theme(cx).ui_font()
    };
    TextRun {
        len: text.len(),
        font,
        color: black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// The width of a line of text.
pub(crate) fn text_width(
    text: &SharedString,
    size: f32,
    weight: FontWeight,
    window: &Window,
    cx: &App,
) -> Pixels {
    let run = text_run(text, weight, cx);
    let text = text.clone();
    let system = window.text_system();
    system.shape_line(text, px(size), &[run], None).width
}

/// The lines of that `width` in which the toolkit breaks a text.
pub(crate) fn text_lines(
    text: &SharedString,
    size: f32,
    weight: FontWeight,
    width: f32,
    window: &Window,
    cx: &App,
) -> Vec<SharedString> {
    let run = text_run(text, weight, cx);
    let system = window.text_system();
    let lines = system.shape_text(text.clone(), px(size), &[run], Some(px(width)), None);
    let Ok(lines) = lines else {
        return vec![text.clone()];
    };
    let mut parts = Vec::new();
    for line in &lines {
        let mut from = 0;
        for wrap in line.wrap_boundaries() {
            let to = line.runs()[wrap.run_ix].glyphs[wrap.glyph_ix].index;
            parts.push(line.text[from..to].to_owned().into());
            from = to;
        }
        parts.push(line.text[from..].to_owned().into());
    }
    parts
}

/// A label in the middle of a whole number of points, as AppKit places it.
/// `scale` is that of an alert which comes or goes.
pub(crate) fn label(text: SharedString, size: f32, scale: f32, window: &Window, cx: &App) -> Div {
    let width = text_width(&text, size, FontWeight::NORMAL, window, cx);
    let left = label_left(width.into());
    div()
        .w(width.ceil() * scale)
        .pl(px(left * scale))
        .child(text)
}

/// The body of a push button, a pop-up or a stepper.
pub fn bezel<E: Styled>(element: E, p: &Palette) -> E {
    element.rounded(px(RADIUS)).bg(p.control)
}

/// Whether a key cancels: Escape, and ⌘. on a Mac.
pub(crate) fn cancels(key: &Keystroke) -> bool {
    let is_period = key.key == "." && key.modifiers == Modifiers::command();
    key.key == "escape" || cfg!(target_os = "macos") && is_period
}

/// The body of a text field, with its ring while it has the keyboard. Its edge
/// lies outside, as the ring does.
pub fn field(focused: bool, p: &Palette) -> Div {
    round_field(RADIUS, focused, p)
}

pub(crate) fn round_field(radius: f32, focused: bool, p: &Palette) -> Div {
    div()
        .relative()
        .rounded(px(radius))
        .bg(p.bg_field)
        .child(outline(radius, 1., 1., p.field_border))
        .when(focused, |it| it.child(focus_ring(radius, p)))
}

/// What stands out from the ground in the accent colour. AppKit takes the
/// colour away in a window that is not active; each has its own grey there, for
/// light and for dark, and the weaker one while it is disabled.
#[derive(Clone, Copy)]
pub(crate) enum Part {
    Toggle,
    Slider,
    Segment,
}

#[derive(Clone, Copy)]
pub(crate) struct Chosen {
    pub fill: Hsla,
    pub pressed: Hsla,
    /// The mark or the label on it.
    pub ink: Hsla,
}

pub(crate) fn chosen(part: Part, disabled: bool, p: &Palette, window: &Window) -> Chosen {
    let (fill, ink) = match (around::is_active(window), disabled) {
        // A little off the accent of a button.
        (true, false) => (p.accent.blend(p.overlay(0.024, 0.025)), p.on_accent),
        (true, true) => (p.accent_disabled(), p.on_accent.opacity(0.5)),
        (false, false) => {
            let fill = match part {
                Part::Toggle => p.overlay(0.127, 0.168),
                Part::Slider => p.overlay(0.13, 0.157),
                Part::Segment => p.overlay(0.107, 0.155),
            };
            (fill, p.control_text)
        }
        (false, true) => {
            let fill = match part {
                Part::Toggle | Part::Slider => p.overlay(0.07, 0.088),
                Part::Segment => p.overlay(0.063, 0.085),
            };
            (fill, p.text_disabled)
        }
    };
    let mut pressed = fill.blend(p.press);
    if fill.a < 1. {
        // Both are the same black or white, so only their strengths add up.
        pressed = fill;
        pressed.a += p.press.a * (1. - fill.a);
    }
    Chosen { fill, pressed, ink }
}

/// The shadow of the knob of a switch or a slider.
pub fn knob_shadow() -> Vec<BoxShadow> {
    let mut shadow = drop_shadow(black().opacity(NEAR.2), NEAR.0, NEAR.1);
    shadow.extend(drop_shadow(black().opacity(FAR.2), FAR.0, FAR.1));
    shadow
}

type Points = [(f32, f32); 3];

const CHECK: Points = [(4.03, 8.76), (6.91, 12.04), (11.78, 4.78)];
const CHOICE_UP: Points = [(1.35, 3.4), (4.18, 0.75), (7.01, 3.4)];
const CHOICE_DOWN: Points = [(1.35, 6.76), (4.18, 9.47), (7.01, 6.76)];
const FALLING: Points = [(4.6, 4.6), (7., 7.), (9.4, 9.4)];
const RISING: Points = [(4.6, 9.4), (7., 7.), (9.4, 4.6)];
const SMALL_FALLING: Points = [(5., 5.), (7., 7.), (9., 9.)];
const SMALL_RISING: Points = [(5., 9.), (7., 7.), (9., 5.)];
const LEVEL: Points = [(3.7, 7.), (7., 7.), (10.3, 7.)];
const UPRIGHT: Points = [(7., 3.7), (7., 7.), (7., 10.3)];
const STEP_UP: Points = [(1.4, 7.), (6.2, 2.), (11., 7.)];
const MENU_CHECK: Points = [(1.4, 12.8), (4.25, 16.2), (9., 8.7)];
const MENU_ARROW: Points = [(1., 8.45), (4.65, 12.3), (1., 16.15)];
const DOWN: Points = [(0.9, 0.9), (3.75, 3.6), (6.6, 0.9)];
const TITLE_DOWN: Points = [(0.7, 0.7), (4., 3.9), (7.3, 0.7)];
const STEP_DOWN: Points = [(1.4, 1.), (6.2, 6.), (11., 1.)];
const ORDER_UP: Points = [(0.6, 3.5), (3.5, 0.6), (6.4, 3.5)];
const ORDER_DOWN: Points = [(0.6, 0.6), (3.5, 3.5), (6.4, 0.6)];

/// Lines with round ends. The icons are too thin for the marks of controls.
fn mark(
    lines: &'static [Points],
    (width, height): (f32, f32),
    thickness: f32,
    color: Hsla,
) -> impl IntoElement {
    let paint = move |origin: Point<Pixels>, window: &mut Window| {
        let style = StrokeOptions {
            line_width: thickness,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..StrokeOptions::default()
        };
        let mut path = PathBuilder::default().with_style(PathStyle::Stroke(style));
        for points in lines {
            for (index, (x, y)) in points.iter().enumerate() {
                let to = origin + point(px(*x), px(*y));
                match index {
                    0 => path.move_to(to),
                    _ => path.line_to(to),
                }
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    };
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| paint(bounds.origin, window),
    )
    .w(px(width))
    .h(px(height))
    .flex_none()
}

/// The arrows of a pop-up button.
pub(crate) fn choice_arrows(color: Hsla) -> impl IntoElement {
    mark(&[CHOICE_UP, CHOICE_DOWN], (8., 10.), 1.44, color)
}

/// The mark before an entry of a menu that is checked. It is as tall as the
/// entry.
pub(crate) fn menu_check(color: Hsla) -> impl IntoElement {
    mark(&[MENU_CHECK], (14., 24.), 1.9, color)
}

/// The arrow after an entry of a menu with a submenu, as tall as the entry.
pub(crate) fn menu_arrow(color: Hsla) -> impl IntoElement {
    mark(&[MENU_ARROW], (6., 24.), 1.9, color)
}

/// The arrow of a button in a toolbar that opens a menu.
pub(crate) fn down_arrow(color: Hsla) -> impl IntoElement {
    mark(&[DOWN], (7.5, 4.5), 1.5, color)
}

/// The mark of the column by which a table is sorted.
pub(crate) fn order_arrow(up: bool, color: Hsla) -> impl IntoElement {
    let lines = if up { &[ORDER_UP] } else { &[ORDER_DOWN] };
    mark(lines, (7., 4.1), 1.2, color)
}

const TNUM: FontFeatureTag = FontFeatureTag::expect_valid(*b"tnum");

/// The medium weight. That of the font of macOS is a little over 500, for which
/// GPUI takes the regular one.
pub(crate) const MEDIUM: FontWeight = match cfg!(target_os = "macos") {
    true => FontWeight(510.),
    false => FontWeight::MEDIUM,
};

/// Digits of the same width, for numbers under each other.
pub(crate) fn digits() -> FontFeatures {
    FontFeatures::new([(TNUM, 1)])
}

/// The arrow of a title that opens something.
pub(crate) fn title_arrow(color: Hsla) -> impl IntoElement {
    mark(&[TITLE_DOWN], (8., 4.6), 1.25, color)
}

/// The cross in the disc of a button that clears a field.
pub(crate) fn clear_cross(small: bool, color: Hsla) -> impl IntoElement {
    let lines: &[Points] = match small {
        true => &[SMALL_FALLING, SMALL_RISING],
        false => &[FALLING, RISING],
    };
    mark(lines, (14., 14.), 1., color)
}

/// The mark that a button of a window shows while the pointer is near.
pub(crate) fn window_mark(index: usize, color: Hsla) -> impl IntoElement {
    let lines: &[Points] = match index {
        0 => &[FALLING, RISING],
        1 => &[LEVEL],
        _ => &[LEVEL, UPRIGHT],
    };
    mark(lines, (14., 14.), 1.4, color)
}

/// An arrow of a stepper.
pub(crate) fn step_arrow(up: bool, color: Hsla) -> impl IntoElement {
    let lines = if up { &[STEP_UP] } else { &[STEP_DOWN] };
    mark(lines, (11.4, 7.), 1.67, color)
}

pub(crate) fn toggle_radius(round: bool) -> f32 {
    if round { TOGGLE / 2. } else { 5. }
}

/// A radio button (`round`) or a check box.
pub fn toggle(round: bool, on: bool, disabled: bool, p: &Palette, window: &Window) -> Div {
    let Chosen { fill, ink, .. } = chosen(Part::Toggle, disabled, p, window);
    let fill = match (on, disabled) {
        (true, _) => fill,
        (false, false) => p.toggle,
        (false, true) => p.toggle.opacity(0.5),
    };
    div()
        .size(px(TOGGLE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(toggle_radius(round)))
        .bg(fill)
        .when(on && round, |it| {
            it.child(div().size(px(5.)).rounded_full().bg(ink))
        })
        .when(on && !round, |it| {
            it.child(mark(&[CHECK], (TOGGLE, TOGGLE), 2.08, ink))
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::label_left;
    use std::cell::Cell;

    thread_local! {
        /// How often a double click asked for another size of a window.
        pub(crate) static ENLARGED: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn labels_start_where_those_of_appkit_do() {
        // The widths of "Cancel", "Save" and "Fast" in the font of the system.
        for (width, left) in [(41.596, 0.), (29.117, 0.5), (25.327, 0.5), (30., 0.)] {
            assert_eq!(label_left(width), left);
        }
    }
}
