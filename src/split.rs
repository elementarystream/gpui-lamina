//! A window with a sidebar beside its contents.
//!
//! From macOS 26 on the sidebar is a panel of glass of the system, which goes
//! up to the top of the window beside the header. Elsewhere GPUI draws the
//! header over the whole width, and a plain sidebar below it. In both the button
//! that hides the sidebar is in the header. It goes with that one: where
//! [`crate::header::is_native`] says that the system draws the header, it draws
//! the sidebar, too.

use crate::control::window_area;
use crate::header::{Act, HEIGHT, Header, HeaderButton, Opens, Start, buttons, is_native};
use crate::platform::split::Pane;
use crate::text::Found;
use crate::theme::palette;
use crate::words::words;
use crate::{Icon, motion};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AccessibleAction, AnyElement, App, AppContext as _, Context, CursorStyle, DragMoveEvent, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Render,
    RenderOnce, Role, SharedString, Size, StatefulInteractiveElement as _, Styled as _, Window,
    container_query, div, px,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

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
/// The name of the button that hides the sidebar.
const BUTTON: &str = "sidebar-toggle";
/// Above the contents of a drawn sidebar.
const ABOVE: f32 = 8.;

type Resize = Rc<dyn Fn(f32, &mut Window, &mut App)>;
type Toggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type LayOut = Box<dyn FnOnce(Room, &mut Window, &mut App) -> AnyElement>;

/// What is beside the sidebar.
enum Content {
    Made(AnyElement),
    ByRoom(LayOut),
}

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
    content: Content,
    width: f32,
    limits: (f32, f32),
    shut: bool,
    line: Option<bool>,
    carded: bool,
    usual: Option<f32>,
    keys: Option<SharedString>,
    resize: Option<Resize>,
    toggle: Option<Toggle>,
}

impl Split {
    /// Where the system draws the sidebar, its contents begin below the button
    /// that hides it, and elsewhere 8 points below the `header`. `content` begins
    /// right below that. The header has no [`Header::tabs`].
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
            content: Content::Made(content.into_any_element()),
            width: WIDTH,
            limits: LIMITS,
            shut: false,
            line: None,
            carded: false,
            usual: None,
            keys: None,
            resize: None,
            toggle: None,
        }
    }

    /// The same, with contents that are laid out by numbers. `content` gets the
    /// room that there is in each picture, also while the sidebar goes or comes.
    pub fn by_room<E: IntoElement>(
        id: impl Into<SharedString>,
        header: Header,
        sidebar: impl IntoElement,
        content: impl FnOnce(Room, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        let content: LayOut =
            Box::new(|room, window, cx| content(room, window, cx).into_any_element());
        Self {
            content: Content::ByRoom(content),
            ..Self::new(id, header, sidebar, div())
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

    /// The width that a double click on the edge gives back, through
    /// [`Self::on_resize`].
    pub fn usual_width(mut self, width: f32) -> Self {
        self.usual = Some(or(width, WIDTH));
        self
    }

    /// Whether the sidebar is away. It goes and comes with a motion.
    pub fn shut(mut self, shut: bool) -> Self {
        self.shut = shut;
        self
    }

    /// Whether there is a line between the header and the contents. This is for
    /// an app some of whose contents bring an edge of their own, such as a card
    /// right under the header: it says so for all of them.
    ///
    /// Without this there is one. On macOS 26 that is part of the header of the
    /// system, which has a ground of its own. With this, on or off, the header
    /// has the ground of the contents there, and its text is a little stronger.
    /// In full screen the system draws its header with the line all the same.
    /// Elsewhere the line goes over the sidebar, too, and stays there.
    pub fn line(mut self, line: bool) -> Self {
        self.line = Some(line);
        self
    }

    /// Whether the contents are a card that stands as [`Room::card`] says. The
    /// line between it and the header then comes and goes with the sidebar. An app
    /// that has other contents, too, turns this off for them and gives them a
    /// [`Self::line`], which also says what holds in full screen.
    pub fn carded(mut self, carded: bool) -> Self {
        self.carded = carded;
        self
    }

    /// Shows the button that hides the sidebar, and gets whether it is to be
    /// shut. A drag far beyond the least width does the same, and
    /// [`Self::on_resize`] then gets the width from before the drag, with which
    /// the sidebar comes back.
    pub fn on_toggle(mut self, toggle: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.toggle = Some(Rc::new(toggle));
        self
    }

    /// The keys that do the same as the button, as its tooltip shows them after
    /// the name: "⌃⌘S". The app binds them.
    pub fn keys(mut self, keys: impl Into<SharedString>) -> Self {
        self.keys = Some(keys.into());
        self
    }
}

/// How a picture, or another part with an edge of its own, stands in the
/// contents of a [`Split`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Card {
    /// What is free at both sides of it and below it.
    pub gap: f32,
    /// The radius of its corners.
    pub corner: f32,
}

impl Card {
    /// Whether it touches the header, which has its line then.
    pub fn is_flush(self) -> bool {
        self.gap <= 0.
    }
}

/// The room for the contents of a [`Split`] in one picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Room {
    /// All below the header, from the sidebar to the edge of the window. If the
    /// sidebar comes back before it was away, it covers some of that on the way.
    pub size: Size<Pixels>,
    /// How a card stands in it. That is something between both kinds of
    /// [`Split::card`] while the sidebar goes or comes.
    pub card: Card,
}

/// What an app needs that lays its contents out by numbers. They are not the
/// same for the panel of the system and for a drawn sidebar, so an app asks for
/// them and has no cases of its own.
impl Split {
    /// That of a picture that fills the contents: a card with the corners of the
    /// panel of the system beside that, and up to the edges elsewhere. This is
    /// for a sidebar at rest. A [`Room`] has it for each picture, and
    /// [`Self::carded`] gives the header the line for it.
    pub fn card(shut: bool) -> Card {
        match is_native() && !shut {
            true => Card {
                gap: PANEL_GAP,
                corner: PANEL_RADIUS,
            },
            false => Card::default(),
        }
    }

    /// The room for the contents of a sidebar, where that of the split is
    /// [`Self::width`].
    pub fn sidebar_room(width: f32) -> f32 {
        // The line is in a drawn one.
        width - if is_native() { PANEL_GAP } else { 1. }
    }

    /// How wide the header is, without the buttons that the window has at its
    /// end, for an app that leaves out words where there is little room.
    pub fn header_room(width: f32, shut: bool, window: &Window, cx: &App) -> f32 {
        let whole = f32::from(window_area(window).size.width);
        match is_native() {
            true if shut => whole,
            true => whole - width,
            false => whole - buttons::room(window, cx),
        }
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

impl Place {
    /// How a card stands in the contents, here also on the way.
    fn card(&self, is_panel: bool) -> Card {
        if !is_panel {
            return Card::default();
        }
        let part = (self.content / (self.width + PANEL_GAP)).clamp(0., 1.);
        Card {
            gap: PANEL_GAP * part,
            corner: PANEL_RADIUS * part,
        }
    }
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
    /// Whether the panel is one of the system.
    is_panel: bool,
    /// Whether the system draws the grounds.
    is_clear: bool,
}

impl Split {
    fn native(&self, pane: Pane, header: Header, window: &mut Window, cx: &mut App) -> Shown {
        let (act, says) = self.turn(cx).unzip();
        let tip = says.map(|it| self.tip(it));
        let wanted = Wanted {
            width: self.width,
            least: self.limits.0.min(self.width),
            shut: self.shut,
            still: cx.reduce_motion(),
            ground: palette(cx).bg,
        };
        let edges = pane.show(
            wanted,
            act.filter(|_| !header.disabled),
            window.current_view(),
        );
        let is_moving = pane.moves();
        let rest = if self.shut { 0. } else { self.width };
        let edges = edges.unwrap_or(Edges::both(rest));
        // The panel can be wider for a moment, and narrower in a narrow window.
        let width = match (is_moving, self.shut) {
            (true, _) => pane.whole().unwrap_or(self.width).max(edges.content),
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
        Shown {
            place,
            has_sidebar: !self.shut || is_moving,
            header: header.starting(Start::Beside(pane, tip)),
            is_panel: true,
            is_clear,
        }
    }

    fn drawn(&self, mut header: Header, window: &mut Window, cx: &mut App) -> Shown {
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
        // Before all that the app has there.
        if let Some((act, says)) = self.turn(cx) {
            let button = HeaderButton::new(BUTTON, Icon::PanelLeft, says.clone());
            let mut button = button.tip(self.tip(says));
            button.opens = Opens {
                click: Some(act),
                shown: Some(!self.shut),
                ..Opens::default()
            };
            header.leading.insert(0, vec![button]);
        }
        Shown {
            place: Place {
                sidebar: content - self.width,
                width: self.width,
                content,
            },
            has_sidebar: open > 0.,
            header,
            is_panel: false,
            is_clear: false,
        }
    }

    fn tip(&self, says: SharedString) -> SharedString {
        match &self.keys {
            Some(keys) => format!("{says} ({keys})").into(),
            None => says,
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
    hold: Rc<Hold>,
}

/// The edge of the sidebar in the hand of the user.
#[derive(Default)]
struct Hold {
    /// How far beside the edge the pointer holds that.
    beside: Cell<f32>,
    /// How wide the sidebar was when the drag began.
    width: Cell<f32>,
    /// What was drawn last: the width, and whether the sidebar is shut.
    drawn: Cell<(f32, bool)>,
}

impl Hold {
    /// Gives the sidebar that a drag shut the width that it had before, as the
    /// system does. It is away by then, so nothing jumps.
    fn give_back(self: &Rc<Self>, resize: &Resize, window: &mut Window, cx: &mut App) {
        /// More than the sidebar needs to go.
        const GOES: Duration = Duration::from_millis(450);
        if cx.reduce_motion() {
            resize(self.width.get(), window, cx);
            return;
        }
        let (hold, resize) = (Rc::downgrade(self), resize.clone());
        window
            .spawn(cx, async move |cx| {
                cx.background_executor().timer(GOES).await;
                let Some(hold) = hold.upgrade() else { return };
                let (width, is_shut) = hold.drawn.get();
                if is_shut && width != hold.width.get() {
                    // The window may be gone.
                    cx.update(|window, cx| resize(hold.width.get(), window, cx))
                        .ok();
                }
            })
            .detach();
    }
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
        hold.drawn.set((self.width, self.shut));
        let mut header = std::mem::replace(&mut self.header, Header::new(""));
        header.line = self.line;
        let is_carded = self.carded;
        let mut shown = match pane {
            Some(pane) => self.native(pane, header, window, cx),
            None => self.drawn(header, window, cx),
        };
        let place = shown.place;
        let card = place.card(shown.is_panel);
        if is_carded {
            shown.header.line = Some(card.is_flush());
        }
        let content = match self.content {
            Content::Made(content) => content,
            Content::ByRoom(lay_out) => {
                container_query(move |size, window, cx| lay_out(Room { size, card }, window, cx))
                    .size_full()
                    .into_any_element()
            }
        };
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
                    .child(content),
            );
        let content = div().relative().flex_1().min_h(px(0.)).child(content);
        let main = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(place.content))
            .right_0()
            .flex()
            .flex_col();
        let (top, main) = match shown.is_panel {
            true => (None, main.child(shown.header)),
            false => {
                // The header has it over the contents, or not.
                let line = (self.line == Some(false) && place.content > 0.).then(|| {
                    let line = div().absolute().bottom_0().left_0().h(px(1.));
                    line.w(px(place.content)).bg(p.separator)
                });
                let top = div().relative().flex_none().bg(p.bg);
                let top = top.child(shown.header).children(line);
                (Some(top), main)
            }
        };
        let main = main.when(!shown.is_clear, |it| it.bg(p.bg)).child(content);
        let sidebar = shown.has_sidebar.then(|| {
            let gap = if shown.is_panel { PANEL_GAP } else { 0. };
            let above = if shown.is_panel { HEIGHT - gap } else { ABOVE };
            let bar = div()
                .absolute()
                .top(px(gap))
                .bottom(px(gap))
                .left(px(place.sidebar))
                .w(px(place.width))
                .overflow_hidden()
                .flex()
                .flex_col()
                .when(!shown.is_clear, |it| it.bg(p.bg_sidebar))
                .child(div().flex_none().h(px(above)).w_full())
                .child(div().flex_1().min_h(px(0.)).child(self.sidebar));
            match shown.is_panel {
                true => bar.rounded(px(PANEL_RADIUS)),
                false => bar.border_r_1().border_color(p.separator),
            }
        });
        let edge = (self.resize.is_some() && shown.has_sidebar).then(|| {
            let held = hold.clone();
            let resize = self.resize.clone();
            let width = self.width;
            edge(self.id.clone(), width, self.limits, resize)
                .left(px(place.content - STRIP / 2.))
                .on_mouse_down(MouseButton::Left, move |event, _, _| {
                    held.beside.set(f32::from(event.position.x) - place.content);
                    held.width.set(width);
                })
                .when_some(
                    self.usual.zip(self.resize.clone()),
                    |it, (usual, resize)| {
                        let (least, most) = self.limits;
                        it.on_click(move |event, window, cx| {
                            if event.click_count() == 2 {
                                resize(usual.clamp(least, most), window, cx);
                            }
                        })
                    },
                )
        });
        // In the order of the Tab key. The button comes first.
        let body = div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .children(sidebar)
            .child(main)
            .children(edge);
        let (id, limits, was_shut) = (self.id.clone(), self.limits, self.shut);
        div()
            .id(self.id)
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .children(top)
            .child(body)
            // Also without the edge: the drag that shut the sidebar goes on.
            .when_some(self.resize, |it, resize| {
                let toggle = self.toggle;
                it.on_drag_move(move |event: &DragMoveEvent<Drag>, window, cx| {
                    if event.drag(cx).0 != id {
                        return;
                    }
                    let x = f32::from(event.event.position.x) - hold.beside.get();
                    let (shut, width) = dragged(x, limits, toggle.is_some());
                    if let Some(toggle) = toggle.as_ref().filter(|_| shut != was_shut) {
                        toggle(shut, window, cx);
                        if shut {
                            hold.give_back(&resize, window, cx);
                        }
                    }
                    if !shut {
                        resize(width, window, cx);
                    }
                })
            })
    }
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
    fn a_card_comes_and_goes_with_the_panel() {
        let at = |content| Place {
            sidebar: 0.,
            width: 240. - PANEL_GAP,
            content,
        };
        assert_eq!(at(240.).card(true).gap, PANEL_GAP);
        assert_eq!(at(240.).card(true).corner, PANEL_RADIUS);
        assert_eq!(at(60.).card(true).corner, PANEL_RADIUS / 4.);
        assert!(!at(1.).card(true).is_flush());
        assert!(at(0.).card(true).is_flush());
        assert!(at(240.).card(false).is_flush());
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
