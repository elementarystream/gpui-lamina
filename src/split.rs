//! A window with a sidebar beside its contents.
//!
//! From macOS 26 on the sidebar is a panel of glass of the system, and the
//! button that hides it is in the toolbar; elsewhere GPUI draws both. It goes
//! with the header: where [`crate::header::is_native`] says that the system
//! draws that one, it draws the sidebar, too.

use crate::control::{glass_plate, window_drag};
use crate::header::{Act, HEIGHT, Header, Start, is_native};
use crate::platform::split::Pane;
use crate::text::Found;
use crate::theme::palette;
use crate::words::words;
use crate::{Glyph, Icon, capsule, control, motion};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AccessibleAction, AnyElement, App, AppContext as _, Context, CursorStyle, Div, DragMoveEvent,
    Hsla, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, black,
    div, linear_color_stop, linear_gradient, px,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

/// How wide the sidebar is if the app does not say it, and the least and the
/// most that a drag gives it.
const WIDTH: f32 = 240.;
const LIMITS: (f32, f32) = (180., 420.);
/// The least that there is. The toolbar of the system keeps that much for the
/// buttons of the window and that of the sidebar, and puts the latter away with
/// less.
const LEAST: f32 = 148.;
/// How far a screen reader moves the edge at once.
const STEP: f32 = 10.;
/// What takes the pointer at the edge between both parts.
const STRIP: f32 = 7.;
/// From the edge of the sidebar to the middle of its button.
const BUTTON: f32 = 21.5;
/// How wide the button is, with what is free beside it.
const BUTTON_WIDTH: f32 = 39.5;
/// Where that button goes without a sidebar, after the traffic lights of a Mac
/// and without them.
const LIGHTS: f32 = 104.5;
const CORNER: f32 = 8.;
/// From the edge of the sidebar, or from its button, to the header.
const BEFORE_HEADER: f32 = 12.;

type Resize = Rc<dyn Fn(f32, &mut Window, &mut App)>;
type Toggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A header, a sidebar and the contents beside it. It fills the window, whose
/// view paints nothing under it: the ground of both parts is that of the
/// system, or is drawn here.
///
/// As every control it keeps nothing. An app holds the width and whether the
/// sidebar is shut, and changes them in [`Self::on_resize`] and
/// [`Self::on_toggle`], or by itself for an entry of a menu.
#[derive(IntoElement)]
pub struct Split {
    id: SharedString,
    header: Header,
    sidebar: AnyElement,
    content: AnyElement,
    width: f32,
    limits: (f32, f32),
    shut: bool,
    line: bool,
    resize: Option<Resize>,
    toggle: Option<Toggle>,
}

impl Split {
    /// The `sidebar` begins below the button that hides it, and `content` below
    /// the `header`. That one has no [`Header::tabs`].
    pub fn new(
        id: impl Into<SharedString>,
        header: Header,
        sidebar: impl IntoElement,
        content: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            header,
            sidebar: sidebar.into_any_element(),
            content: content.into_any_element(),
            width: WIDTH,
            limits: LIMITS,
            shut: false,
            line: true,
            resize: None,
            toggle: None,
        }
    }

    /// From the edge of the window to the contents, 148 points or more.
    pub fn width(mut self, width: f32) -> Self {
        self.width = or(width, WIDTH).max(LEAST);
        self
    }

    /// The least and the most that a drag of the edge gives, 148 points or more.
    pub fn limits(mut self, least: f32, most: f32) -> Self {
        let least = or(least, LIMITS.0).max(LEAST);
        self.limits = (least, or(most, LIMITS.1).max(least));
        self
    }

    /// Lets the user drag the edge, and gets the new width.
    pub fn on_resize(mut self, resize: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.resize = Some(Rc::new(resize));
        self
    }

    /// Whether the sidebar is away. It goes and comes with a motion.
    pub fn shut(mut self, shut: bool) -> Self {
        self.shut = shut;
        self
    }

    /// Whether there is a line between the header and the contents, as there is
    /// if the app does not say it. Contents that bring an edge of their own can
    /// do without. In full screen macOS 26 draws it all the same, over the
    /// sidebar, too.
    pub fn line(mut self, line: bool) -> Self {
        self.line = line;
        self
    }

    /// Shows the button that hides the sidebar, and gets whether it is to be
    /// shut. A drag far beyond the least width does the same.
    pub fn on_toggle(mut self, toggle: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.toggle = Some(Rc::new(toggle));
        self
    }
}

/// A number that is one.
fn or(number: f32, other: f32) -> f32 {
    if number.is_finite() { number } else { other }
}

/// What a drag of the edge carries: the sidebar that it belongs to.
struct Drag(SharedString);

/// The view under the pointer during a drag, which shows nothing.
struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// What a drag of the edge to `x` asks for: whether the sidebar is shut, and
/// how wide it is.
fn dragged(x: f32, (least, most): (f32, f32), can_shut: bool) -> (bool, f32) {
    (can_shut && x < least / 2., x.clamp(least, most))
}

/// Whether the sidebar was shut, and since when it goes or comes.
#[derive(Default)]
struct Moves {
    is_shut: Option<bool>,
    /// How much of it was there then.
    from: Option<(f32, Instant)>,
    open: f32,
}

impl Moves {
    /// How much of the sidebar is there.
    fn follow(&mut self, is_shut: bool, is_still: bool) -> f32 {
        let to = if is_shut { 0. } else { 1. };
        if self
            .is_shut
            .replace(is_shut)
            .is_some_and(|it| it != is_shut)
        {
            self.from = Some((self.open, Instant::now()));
        }
        let way = self
            .from
            .filter(|_| !is_still)
            .map(|(from, since)| (from, motion::slid(since.elapsed())))
            .filter(|(_, way)| *way < 1.);
        self.open = match way {
            Some((from, way)) => from + (to - from) * way,
            None => {
                self.from = None;
                to
            }
        };
        self.open
    }
}

/// Where the sidebar ends and the contents begin, from the left edge of the
/// window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Edges {
    pub sidebar: f32,
    pub content: f32,
}

impl Edges {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn both(at: f32) -> Self {
        Self {
            sidebar: at,
            content: at,
        }
    }
}

/// Where the parts are, from the left edge of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    sidebar: f32,
    /// How wide the sidebar is, also on its way.
    width: f32,
    content: f32,
}

/// What a sidebar of the system has to be.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Wanted {
    pub width: f32,
    /// The least width that a drag gives.
    pub least: f32,
    pub shut: bool,
    /// Whether it goes and comes at once.
    pub still: bool,
    /// The ground of the contents.
    pub ground: Hsla,
}

/// The panel of the system: what is free round it, and its corners.
pub(crate) const PANEL_GAP: f32 = 8.;
const PANEL_RADIUS: f32 = 18.;

/// How the parts are to be drawn.
struct Shown {
    place: Place,
    /// Whether some of the sidebar is there.
    has_sidebar: bool,
    header: Header,
    /// The button that hides the sidebar, where the system has none.
    button: Option<Div>,
    /// Whether the panel is one of the system.
    is_panel: bool,
    /// Whether the system draws the grounds.
    is_clear: bool,
}

impl Split {
    fn native(&self, pane: Pane, header: Header, window: &mut Window, cx: &mut App) -> Shown {
        let (act, says) = self.turn(cx).unzip();
        let wanted = Wanted {
            width: self.width,
            least: self.limits.0.min(self.width),
            shut: self.shut,
            still: cx.reduce_motion(),
            ground: palette(cx).bg,
        };
        let edges = pane.show(wanted, act.filter(|_| !header.disabled));
        let is_moving = pane.moves();
        if is_moving {
            window.request_animation_frame();
        }
        let rest = if self.shut { 0. } else { self.width };
        let edges = edges.unwrap_or(Edges::both(rest));
        // The panel can be wider for a moment, and narrower in a narrow window.
        let width = match (is_moving, self.shut) {
            (true, _) => {
                let comes = pane.comes_with().unwrap_or(self.width);
                comes.max(edges.content)
            }
            (false, true) => self.width,
            (false, false) => edges.content,
        };
        let width = width - PANEL_GAP;
        let place = Place {
            sidebar: edges.sidebar - width,
            width,
            content: edges.content,
        };
        let is_clear = pane.is_ready();
        let has_shadow = pane.has_shadow();
        let has_sidebar = !self.shut || is_moving;
        let mut header = header.starting(Start::Beside(pane, says));
        header.cover = (!self.line).then(|| {
            let edge = has_sidebar.then_some(edges.sidebar - edges.content);
            cover(edge, has_shadow, wanted.ground)
        });
        Shown {
            place,
            has_sidebar,
            header,
            button: None,
            is_panel: true,
            is_clear,
        }
    }

    fn drawn(&self, header: Header, window: &mut Window, cx: &mut App) -> Shown {
        let key = SharedString::from(format!("{}-moves", self.id));
        let moves = window.use_keyed_state(key, cx, |_, _| Moves::default());
        let is_still = cx.reduce_motion();
        let (open, is_moving) = moves.update(cx, |it, _| {
            let open = it.follow(self.shut, is_still);
            (open, it.from.is_some())
        });
        if is_moving {
            window.request_animation_frame();
        }
        let content = (self.width * open).round();
        let has_lights = cfg!(target_os = "macos") && !window.is_fullscreen();
        let corner = if has_lights { LIGHTS } else { CORNER };
        let button = self.turn(cx).map(|(act, label)| {
            let left = (content - BUTTON - BUTTON_WIDTH / 2.).max(corner);
            (left, act, label)
        });
        // The header keeps off the button, or the traffic lights.
        let taken = match (&button, has_lights) {
            (Some((left, ..)), _) if content < left + BUTTON_WIDTH => left + BUTTON_WIDTH,
            (None, true) => content.max(LIGHTS - CORNER),
            _ => content,
        };
        let button = button.map(|(left, act, label)| {
            let off = header.disabled;
            toggle_button(label, act, (open, off), window, cx)
                .absolute()
                .top(px((HEIGHT - control::GLASS) / 2.))
                .left(px(left))
        });
        Shown {
            place: Place {
                sidebar: content - self.width,
                width: self.width,
                content,
            },
            has_sidebar: open > 0.,
            header: header.starting(Start::Drawn(taken - content + BEFORE_HEADER)),
            button,
            is_panel: false,
            is_clear: false,
        }
    }

    /// What the button of the sidebar does, and says.
    fn turn(&self, cx: &App) -> Option<(Act, SharedString)> {
        let (toggle, shut) = (self.toggle.clone()?, self.shut);
        let names = words(cx);
        let says = match shut {
            true => names.show_sidebar,
            false => names.hide_sidebar,
        };
        let act = move |window: &mut Window, cx: &mut App| toggle(!shut, window, cx);
        Some((Rc::new(act), says))
    }
}

/// What a window keeps for its sidebar.
struct State {
    /// The one of the system.
    pane: Option<Pane>,
    /// How far beside the edge the pointer holds that.
    hold: Rc<Cell<f32>>,
}

impl RenderOnce for Split {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let state = window.use_keyed_state(self.id.clone(), cx, |window, cx| State {
            pane: is_native().then(|| Pane::new(window, cx)).flatten(),
            hold: Rc::default(),
        });
        let (pane, hold) = {
            let state = state.read(cx);
            (state.pane.clone(), state.hold.clone())
        };
        let mut header = std::mem::replace(&mut self.header, Header::new(""));
        header.line = self.line;
        let shown = match pane {
            Some(pane) => self.native(pane, header, window, cx),
            None => self.drawn(header, window, cx),
        };
        let place = shown.place;
        // What is under the panel does not show through it.
        let under = (place.sidebar + place.width - place.content).max(0.);
        let content = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(under))
            .right_0()
            .when(under > 0., |it| it.overflow_hidden())
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(-under))
                    .right_0()
                    .child(self.content),
            );
        let main = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(place.content))
            .right_0()
            .flex()
            .flex_col()
            .when(!shown.is_clear, |it| it.bg(p.bg))
            .child(shown.header)
            .child(div().relative().flex_1().min_h(px(0.)).child(content));
        let sidebar = shown.has_sidebar.then(|| {
            let gap = if shown.is_panel { PANEL_GAP } else { 0. };
            let bar = div().flex_none().h(px(HEIGHT - gap)).w_full();
            div()
                .absolute()
                .top(px(gap))
                .bottom(px(gap))
                .left(px(place.sidebar))
                .w(px(place.width))
                .overflow_hidden()
                .flex()
                .flex_col()
                .when(shown.is_panel, |it| it.rounded(px(PANEL_RADIUS)))
                .when(!shown.is_clear, |it| it.bg(p.bg_sidebar))
                .when(!shown.is_panel, |it| {
                    it.border_r_1().border_color(p.separator)
                })
                .child(match cfg!(target_os = "macos") && !shown.is_panel {
                    true => window_drag(bar),
                    false => bar,
                })
                .child(div().flex_1().min_h(px(0.)).child(self.sidebar))
        });
        let edge = (self.resize.is_some() && shown.has_sidebar).then(|| {
            let held = hold.clone();
            let resize = self.resize.clone();
            edge(self.id.clone(), self.width, self.limits, resize)
                .left(px(place.content - STRIP / 2.))
                .on_mouse_down(MouseButton::Left, move |event, _, _| {
                    held.set(f32::from(event.position.x) - place.content);
                })
        });
        let (id, limits, was_shut) = (self.id.clone(), self.limits, self.shut);
        div()
            .id(self.id)
            .relative()
            .size_full()
            .overflow_hidden()
            // In the order of the Tab key. The button comes first.
            .children(sidebar)
            .child(main)
            .children(shown.button)
            .children(edge)
            // Also without the edge: the drag that shut the sidebar goes on.
            .when_some(self.resize, |it, resize| {
                let toggle = self.toggle;
                it.on_drag_move(move |event: &DragMoveEvent<Drag>, window, cx| {
                    if event.drag(cx).0 != id {
                        return;
                    }
                    let x = f32::from(event.event.position.x) - hold.get();
                    let (shut, width) = dragged(x, limits, toggle.is_some());
                    if let Some(toggle) = toggle.as_ref().filter(|_| shut != was_shut) {
                        toggle(shut, window, cx);
                    }
                    if !shut {
                        resize(width, window, cx);
                    }
                })
            })
    }
}

/// The shadow of the panel on the contents: how far from its edge, and how
/// strong. Measured on macOS 26, where only the main window has it.
const SHADOW: [(f32, f32); 5] = [
    (0., 0.045),
    (6., 0.031),
    (13., 0.018),
    (22., 0.006),
    (35., 0.),
];

/// The ground of the contents once more, over the line that the system draws
/// under its toolbar and has no setting for. The panel, whose `edge` is so far
/// from that of the contents, stays free and keeps its shadow.
fn cover(edge: Option<f32>, has_shadow: bool, ground: Hsla) -> Div {
    let from = edge.unwrap_or(0.);
    let strip = div()
        .absolute()
        .top_0()
        .h_full()
        .left(px(from.max(0.)))
        .right_0()
        .overflow_hidden()
        .bg(ground);
    let shadow = edge.filter(|_| has_shadow).map(|_| SHADOW.windows(2));
    strip.children(shadow.into_iter().flatten().map(|it| {
        let [(start, dark), (end, light)] = [it[0], it[1]];
        let stop = |strength, at| linear_color_stop(black().opacity(strength), at);
        div()
            .absolute()
            .top_0()
            .h_full()
            .left(px(start + from.min(0.)))
            .w(px(end - start))
            .bg(linear_gradient(90., stop(dark, 0.), stop(light, 1.)))
    }))
}

/// What the user drags to give the sidebar another width.
fn edge(id: SharedString, width: f32, (least, most): (f32, f32), resize: Option<Resize>) -> Found {
    // For a screen reader.
    let step = |by: f32| {
        let resize = resize.clone();
        move |_: Option<&_>, window: &mut Window, cx: &mut App| {
            if let Some(resize) = &resize {
                resize((width + by).clamp(least, most), window, cx);
            }
        }
    };
    div()
        .id(SharedString::from(format!("{id}-edge")))
        .test_support()
        .role(Role::Splitter)
        .aria_numeric_value(width.into())
        .aria_min_numeric_value(least.into())
        .aria_max_numeric_value(most.into())
        .aria_numeric_value_step(STEP.into())
        .on_a11y_action(AccessibleAction::Increment, step(STEP))
        .on_a11y_action(AccessibleAction::Decrement, step(-STEP))
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(STRIP))
        .cursor_col_resize()
        .occlude()
        .on_drag(Drag(id), |_, _, window, cx| {
            cx.set_active_drag_cursor_style(CursorStyle::ResizeLeftRight, window);
            cx.new(|_| Nothing)
        })
}

/// The button that hides the sidebar. As that of the system it has a capsule
/// only without the sidebar, once that is away.
fn toggle_button(
    label: SharedString,
    act: Act,
    (open, disabled): (f32, bool),
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let p = &palette(cx);
    let id = SharedString::from("sidebar-toggle");
    let (focus, ring) = control::focus(id.clone(), !disabled, window, cx);
    // It is over the other parts, but the first of them.
    let focus = focus.tab_index(-1);
    let face = capsule::Face {
        icon: Some(Glyph::from(Icon::PanelLeft)),
        label: label.clone(),
        is_lone: true,
        disabled,
        ..capsule::Face::default()
    };
    let face = face
        .show(id, false, p, window)
        .w_full()
        .role(Role::Button)
        .aria_label(label)
        .aria_expanded(open > 0.5)
        .aria_disabled(disabled)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .track_focus(&focus)
        .when(ring, |it| {
            it.child(control::focus_ring(capsule::BUTTON / 2., p))
        })
        .when(!disabled, |it| {
            it.on_click(move |_, window, cx| act(window, cx))
        });
    let ground = (open <= 0.).then(|| {
        let ground = div().absolute().inset_0();
        glass_plate(ground, control::GLASS / 2., p, window)
    });
    div()
        .w(px(BUTTON_WIDTH))
        .h(px(control::GLASS))
        .p(px(1.))
        .children(ground)
        .child(face)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_stops_at_the_limits_and_shuts_far_beyond() {
        assert_eq!(dragged(250., LIMITS, true), (false, 250.));
        assert_eq!(dragged(100., LIMITS, true), (false, 180.));
        assert_eq!(dragged(80., LIMITS, true), (true, 180.));
        assert_eq!(dragged(80., LIMITS, false), (false, 180.));
        assert_eq!(dragged(900., LIMITS, true), (false, 420.));
    }

    #[test]
    fn a_width_is_one_that_the_system_takes() {
        let split = || Split::new("split", Header::new("header"), div(), div());
        assert_eq!(split().width(20.).width, LEAST);
        assert_eq!(split().width(f32::NAN).width, WIDTH);
        assert_eq!(split().limits(50., 60.).limits, (LEAST, LEAST));
        assert_eq!(split().limits(f32::NAN, f32::INFINITY).limits, LIMITS);
    }

    #[test]
    fn a_sidebar_is_in_its_place_at_first_and_without_motion() {
        let mut moves = Moves::default();
        assert_eq!(moves.follow(true, false), 0.);
        assert_eq!(moves.follow(false, true), 1.);
        assert!(moves.from.is_none());
        // It goes on from where it is.
        assert!(moves.follow(true, false) > 0.9);
        assert!(moves.follow(false, false) > 0.9);
    }
}
