//! Menus: a button that opens one, and a menu at the pointer. macOS shows its
//! own; elsewhere GPUI draws them.

use crate::control::{self, Float, bezel, focus_ring};
use crate::drawn::is_drawn;
use crate::icons::{self, Spot};
use crate::motion::Fade;
use crate::platform;
use crate::popover::Layer;
use crate::text::Found;
use crate::text::{tip, tipped};
use crate::theme::{Palette, palette, size, theme};
use crate::{Glyph, Icon, icon};
use gpui_kit::TestSupportExt as _;
use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, Anchored, AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, DispatchPhase,
    Div, FocusHandle, FontWeight, Global, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point,
    RenderOnce, Role, ScrollHandle, SharedString, Size, StatefulInteractiveElement as _,
    Styled as _, Toggled, WeakEntity, Window, anchored, canvas, deferred, div, point, px,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Whether the system shows the menus.
pub fn is_native() -> bool {
    cfg!(target_os = "macos") && !is_drawn("LAMINA_MENU")
}

pub(crate) type Action = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone)]
pub(crate) enum Kind {
    Action(Action),
    Submenu(Rc<Vec<Entry>>),
    /// Text that explains the entries below it.
    Note,
    Separator,
}

/// A row of a menu.
#[derive(Clone)]
pub struct Entry {
    pub(crate) label: SharedString,
    pub(crate) detail: Option<SharedString>,
    pub(crate) icon: Option<Glyph>,
    pub(crate) shortcut: Option<SharedString>,
    pub(crate) kind: Kind,
    pub(crate) checked: bool,
    pub(crate) disabled: bool,
    pub(crate) tip: Option<SharedString>,
}

impl Entry {
    pub fn new(
        label: impl Into<SharedString>,
        action: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self::of(label.into(), Kind::Action(Rc::new(action)))
    }

    /// An entry that opens more of them beside it.
    pub fn submenu(label: impl Into<SharedString>, entries: Vec<Entry>) -> Self {
        Self::of(label.into(), Kind::Submenu(Rc::new(entries)))
    }

    pub fn note(text: impl Into<SharedString>) -> Self {
        Self::of(text.into(), Kind::Note)
    }

    pub fn separator() -> Self {
        Self::of(SharedString::default(), Kind::Separator)
    }

    fn of(label: SharedString, kind: Kind) -> Self {
        Self {
            label,
            detail: None,
            icon: None,
            shortcut: None,
            kind,
            checked: false,
            disabled: false,
            tip: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<Glyph>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// A second line under the label.
    pub fn detail(mut self, text: impl Into<SharedString>) -> Self {
        self.detail = Some(text.into());
        self
    }

    /// The keys that do the same, for example `⇧⌘S`, `Ctrl+S` or `F5`. The entry
    /// only shows them; the app binds them.
    pub fn shortcut(mut self, keys: impl Into<SharedString>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Text beside the entry while the pointer rests on it, for example why it
    /// cannot be chosen.
    pub fn tip(mut self, text: impl Into<SharedString>) -> Self {
        self.tip = Some(text.into());
        self
    }

    pub(crate) fn action(&self) -> Option<&Action> {
        match &self.kind {
            Kind::Action(action) if !self.disabled => Some(action),
            _ => None,
        }
    }

    fn submenu_entries(&self) -> Option<&Rc<Vec<Entry>>> {
        match &self.kind {
            Kind::Submenu(entries) if !self.disabled => Some(entries),
            _ => None,
        }
    }

    /// Whether a menu shows it as `other`. What they do may differ.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn looks_as(&self, other: &Self) -> bool {
        let same_kind = match (&self.kind, &other.kind) {
            (Kind::Submenu(own), Kind::Submenu(other)) => {
                own.len() == other.len() && shared(own, other) == own.len()
            }
            (own, other) => std::mem::discriminant(own) == std::mem::discriminant(other),
        };
        same_kind
            && (&self.label, &self.detail, &self.shortcut, &self.tip)
                == (&other.label, &other.detail, &other.shortcut, &other.tip)
            && self.icon == other.icon
            && (self.checked, self.disabled) == (other.checked, other.disabled)
    }

    fn can_light(&self) -> bool {
        self.action().is_some() || self.submenu_entries().is_some()
    }
}

/// How many entries at the top look the same.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn shared(old: &[Entry], new: &[Entry]) -> usize {
    let pairs = old.iter().zip(new);
    pairs.take_while(|(old, new)| old.looks_as(new)).count()
}

/// The entries that are lit once a menu has `new` ones: those with the same
/// label.
fn relit(lit: &[Option<usize>], old: &[Entry], new: &[Entry]) -> Vec<Option<usize>> {
    let Some((first, inner)) = lit.split_first() else {
        return Vec::new();
    };
    let was = first.and_then(|it| old.get(it));
    let is = was.and_then(|was| {
        let same = |it: &Entry| it.label == was.label && it.can_light();
        // Labels may repeat.
        let stays = first.filter(|it| new.get(*it).is_some_and(same));
        stays.or_else(|| new.iter().position(same))
    });
    let submenus = |index: Option<usize>, entries: &[Entry]| {
        index.and_then(|it| entries.get(it)?.submenu_entries().cloned())
    };
    let mut lit = vec![is];
    if let (Some(old), Some(new)) = (submenus(*first, old), submenus(is, new)) {
        lit.extend(relit(inner, &old, &new));
    }
    lit
}

/// The entry with a number. They count from 0 in the order of reading, that of
/// a submenu before those in it.
pub(crate) fn nth(entries: &[Entry], number: usize) -> Option<&Entry> {
    fn find<'a>(entries: &'a [Entry], left: &mut usize) -> Option<&'a Entry> {
        for entry in entries {
            if *left == 0 {
                return Some(entry);
            }
            *left -= 1;
            if let Kind::Submenu(entries) = &entry.kind
                && let Some(found) = find(entries, left)
            {
                return Some(found);
            }
        }
        None
    }
    find(entries, &mut { number })
}

/// The entry that an arrow key reaches from `from`, over those that cannot be
/// chosen and round the ends.
fn next(entries: &[Entry], from: Option<usize>, down: bool) -> Option<usize> {
    let count = entries.len();
    let start = from.unwrap_or(if down { count.wrapping_sub(1) } else { 0 });
    (1..=count)
        .map(|step| match down {
            true => (start.wrapping_add(step)) % count,
            false => (start + count - step) % count,
        })
        .find(|index| entries[*index].can_light())
}

/// Where a menu opens.
#[derive(Clone, Copy)]
pub(crate) enum Place {
    Pointer(Point<Pixels>),
    Below(Bounds<Pixels>),
    Above(Bounds<Pixels>),
    /// With the checked entry over the button.
    Over(Bounds<Pixels>),
    /// With its corner there, and where what opens it begins at the top. Only the
    /// system goes to the other side of that, beyond the window.
    Corner(
        Point<Pixels>,
        #[cfg_attr(not(target_os = "macos"), allow(dead_code))] Option<Pixels>,
    ),
    /// For a row that is chosen, by the keyboard.
    Row(Bounds<Pixels>),
}

/// A menu and the button that opens it.
#[derive(Default)]
pub(crate) struct Menu {
    open: Option<Open>,
    /// The one that was drawn last, while it goes.
    last: Option<Last>,
    button: Rc<Cell<Bounds<Pixels>>>,
    /// What that of a [`MenuHandle`] shows, first what it opened with.
    versions: Vec<Rc<Vec<Entry>>>,
    closed: Option<Action>,
}

impl Menu {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Whether there is something to see of it. As long the button is held.
    pub fn is_seen(&self) -> bool {
        self.is_open()
            || self
                .last
                .as_ref()
                .is_some_and(|it| it.fade.look().is_some())
    }

    pub fn button(&self) -> Bounds<Pixels> {
        self.button.get()
    }

    /// Notes where the element around it is, which is the button.
    pub fn mark(&self) -> impl IntoElement {
        let button = self.button.clone();
        canvas(move |bounds, _, _| button.set(bounds), |_, (), _, _| {})
            .absolute()
            .top_0()
            .left_0()
            .size_full()
    }
}

struct Last {
    menu: Drawn,
    entries: Rc<Vec<Entry>>,
    fade: Fade,
}

enum Open {
    /// The system shows it.
    Native,
    Drawn(Drawn),
}

struct Drawn {
    /// Where a corner of the menu is, and which one.
    at: (Point<Pixels>, Anchor),
    /// The least width.
    least: Pixels,
    /// For the menu and each submenu that is open, the entry that is lit.
    lit: Vec<Option<usize>>,
    /// Where the menu and its submenus are.
    places: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    /// How far each of them is scrolled.
    scrolls: Rc<RefCell<Vec<ScrollHandle>>>,
    pointer: Rc<Pointer>,
    /// The window, and whether it was active when the menu opened.
    window: (AnyWindowHandle, bool),
    focus: FocusHandle,
    /// Where the keyboard was before.
    before: Option<FocusHandle>,
}

impl Drawn {
    fn scroll(&self, level: usize) -> ScrollHandle {
        let mut scrolls = self.scrolls.borrow_mut();
        while scrolls.len() <= level {
            scrolls.push(ScrollHandle::new());
        }
        scrolls[level].clone()
    }

    fn has(&self, at: Point<Pixels>) -> bool {
        self.places.borrow().iter().any(|it| it.contains(&at))
    }
}

/// What an open menu knows of the pointer.
#[derive(Default)]
struct Pointer {
    /// Where the press that opened the menu began, and when. It may go on to an
    /// entry.
    press: Cell<Option<(Point<Pixels>, Instant)>>,
    /// Whether it was on the menu.
    inside: Cell<bool>,
    /// Where it was a moment ago, and before that.
    last: Cell<[Point<Pixels>; 2]>,
    /// Counts what it does, so that something later can tell whether it still
    /// does the same.
    turn: Cell<usize>,
}

impl Pointer {
    fn turn(&self) -> usize {
        self.turn.set(self.turn.get() + 1);
        self.turn.get()
    }

    /// Notes where it is and tells where it came from.
    fn go(&self, to: Point<Pixels>) -> Point<Pixels> {
        /// Shorter ways have no direction.
        const STEP: f32 = 8.;
        let [last, before] = self.last.get();
        let way = to - last;
        if f32::from(way.x).hypot(way.y.into()) >= STEP {
            self.last.set([to, last]);
            return last;
        }
        before
    }
}

pub(crate) type State = gpui_kit::Entity<Menu>;

/// The menu that was drawn last.
struct Current(WeakEntity<Menu>);

impl Global for Current {}

/// Whether a press belongs to an open menu. It closes the menu or chooses an
/// entry and does nothing else, so what is under the menu stays as it is.
pub(crate) fn takes_press(window: &Window, cx: &App) -> bool {
    let menu = cx.try_global::<Current>().and_then(|it| it.0.upgrade());
    menu.is_some_and(|it| match &it.read(cx).open {
        Some(Open::Drawn(menu)) => menu.window.0 == window.window_handle(),
        _ => false,
    })
}

/// `pressed` tells whether a button of the mouse is still down.
pub(crate) fn show(
    state: &State,
    entries: &Rc<Vec<Entry>>,
    place: Place,
    pressed: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if state.read(cx).is_open() {
        return;
    }
    let menu = match is_native() {
        true => Open::Native,
        false => {
            cx.set_global(Current(state.downgrade()));
            Open::Drawn(drawn(entries, place, pressed, window, cx))
        }
    };
    let native = matches!(menu, Open::Native);
    state.update(cx, |state, cx| {
        state.open = Some(menu);
        state.last = None;
        cx.notify();
    });
    if native {
        let (state, chosen) = (state.clone(), entries.clone());
        platform::menu::pop_up(
            entries.clone(),
            place,
            window,
            cx,
            move |chosen_now, window, cx| {
                let action = chosen_now.and_then(|(version, number)| {
                    let versions = &state.read(cx).versions;
                    let entries = versions.get(version).unwrap_or(&chosen);
                    nth(entries, number)?.action().cloned()
                });
                close(&state, None, window, cx);
                if let Some(action) = action {
                    action(window, cx);
                }
            },
        );
    }
}

fn drawn(
    entries: &[Entry],
    place: Place,
    pressed: bool,
    window: &mut Window,
    cx: &mut App,
) -> Drawn {
    let focus = cx.focus_handle();
    let before = window.focused(cx);
    window.focus(&focus, cx);
    let lit = match place {
        Place::Over(_) => entries.iter().position(|it| it.checked),
        _ => None,
    };
    let least = match place {
        Place::Over(button) => button.size.width,
        _ => px(0.),
    };
    let pointer = Pointer::default();
    let at = window.mouse_position();
    pointer.last.set([at, at]);
    pointer.press.set(pressed.then(|| (at, Instant::now())));
    Drawn {
        at: corner(place, entries),
        least,
        lit: vec![lit],
        places: Rc::default(),
        scrolls: Rc::default(),
        pointer: Rc::new(pointer),
        window: (window.window_handle(), window.is_window_active()),
        focus,
        before,
    }
}

/// Where a menu is, as AppKit places its own.
fn corner(place: Place, entries: &[Entry]) -> (Point<Pixels>, Anchor) {
    let by = |x: f32, y: f32| point(px(x), px(y));
    match place {
        Place::Pointer(at) => (at + by(1., -6.), Anchor::TopLeft),
        Place::Below(button) => (button.bottom_left() + by(-5., 3.), Anchor::TopLeft),
        Place::Above(button) => (button.origin + by(-5., -3.), Anchor::BottomLeft),
        Place::Over(button) => {
            let chosen = entries.iter().position(|it| it.checked).unwrap_or(0);
            let before: f32 = entries[..chosen].iter().map(height).sum();
            let at = point(button.left(), button.center().y);
            let up = PADDING + before + ROW / 2.;
            (at + by(-12., -up), Anchor::TopLeft)
        }
        Place::Corner(at, _) => (at, Anchor::TopLeft),
        Place::Row(row) => (row.bottom_left() + by(1., -1.), Anchor::TopLeft),
    }
}

/// Closes a menu. With its entries and whether one of them was chosen, it goes
/// as the system's does then; otherwise it is gone at once, as after a press
/// outside of it.
fn close(state: &State, how: Option<(&Rc<Vec<Entry>>, bool)>, window: &mut Window, cx: &mut App) {
    let closed = state.read(cx).closed.clone();
    let closed = closed.filter(|_| state.read(cx).is_open());
    let before = state.update(cx, |state, cx| {
        cx.notify();
        let Some(Open::Drawn(menu)) = state.open.take() else {
            return None;
        };
        let before = menu.before.clone();
        let how = how.filter(|_| !cx.reduce_motion());
        state.last = how.map(|(entries, chosen)| Last {
            menu,
            entries: entries.clone(),
            fade: Fade::new(chosen),
        });
        before
    });
    if let Some(before) = before {
        control::give_back(&before, window, cx);
    }
    if let Some(closed) = closed {
        closed(window, cx);
    }
}

/// Closes the menu with the choice of an entry. As the system does it, what the
/// entry stands for follows once the menu is gone.
fn choose_entry(
    state: &State,
    entries: &Rc<Vec<Entry>>,
    action: Action,
    window: &mut Window,
    cx: &mut App,
) {
    close(state, Some((entries, true)), window, cx);
    if cx.reduce_motion() {
        window.defer(cx, move |window, cx| action(window, cx));
        return;
    }
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(Fade::CHOICE).await;
            // The window may be gone.
            cx.update(|window, cx| action(window, cx)).ok();
        })
        .detach();
}

/// Changes which entries are lit.
fn relight(state: &State, cx: &mut App, change: impl FnOnce(&mut Vec<Option<usize>>)) {
    state.update(cx, |state, cx| {
        if let Some(Open::Drawn(menu)) = &mut state.open {
            let mut lit = menu.lit.clone();
            change(&mut lit);
            if lit != menu.lit {
                // A submenu that opens now begins at its top.
                let same = lit.iter().zip(&menu.lit).take_while(|(a, b)| a == b);
                menu.scrolls.borrow_mut().truncate(same.count() + 1);
                menu.lit = lit;
                cx.notify();
            }
        }
    });
}

/// The pointer is on an entry, or on one that cannot be chosen (`None`). An
/// entry with a submenu opens it.
fn hover(lit: &mut Vec<Option<usize>>, level: usize, index: Option<usize>, has_submenu: bool) {
    if lit.get(level) == Some(&index) && has_submenu == (lit.len() > level + 1) {
        return;
    }
    lit.truncate(level + 1);
    if let Some(last) = lit.get_mut(level) {
        *last = index;
        if has_submenu {
            lit.push(None);
        }
    }
}

/// The pointer moved on an entry.
fn point_at(
    state: &State,
    (level, index, has_submenu): (usize, Option<usize>, bool),
    at: Point<Pixels>,
    cx: &mut App,
) {
    /// How long a submenu waits for the pointer that is on its way there.
    const WAIT: Duration = Duration::from_millis(300);
    let Some(Open::Drawn(menu)) = &state.read(cx).open else {
        return;
    };
    let pointer = menu.pointer.clone();
    let (from, turn) = (pointer.go(at), pointer.turn());
    let submenu = menu.places.borrow().get(level + 1).copied();
    let waits = menu.lit.get(level) != Some(&index)
        && submenu.is_some_and(|submenu| heads_for(from, at, submenu));
    if !waits {
        relight(state, cx, |lit| hover(lit, level, index, has_submenu));
        return;
    }
    let state = state.clone();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(WAIT).await;
        cx.update(|cx| {
            if pointer.turn.get() == turn {
                relight(&state, cx, |lit| hover(lit, level, index, has_submenu));
            }
        });
    })
    .detach();
}

/// Whether the way of the pointer leads to a submenu beside it.
fn heads_for(from: Point<Pixels>, to: Point<Pixels>, submenu: Bounds<Pixels>) -> bool {
    /// How far beside the submenu the way may end.
    const MISS: f32 = 20.;
    let edge = match to.x < submenu.center().x {
        true => submenu.left(),
        false => submenu.right(),
    };
    let (way, left) = (f32::from(to.x - from.x), f32::from(edge - to.x));
    if way == 0. || way.signum() != left.signum() {
        return false;
    }
    let end = to.y + (to.y - from.y) * (left / way);
    end > submenu.top() - px(MISS) && end < submenu.bottom() + px(MISS)
}

/// Follows the pointer beyond the entries while the menu is open.
fn follow_pointer(state: &State, menu: &Drawn, window: &mut Window) {
    let (pressed, released, moved) = (state.clone(), state.clone(), state.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        let Some(Open::Drawn(menu)) = &pressed.read(cx).open else {
            return;
        };
        if phase != DispatchPhase::Capture || menu.has(event.position) {
            return;
        }
        close(&pressed, None, window, cx);
        // One of the right button may open another menu.
        if event.button != MouseButton::Right {
            cx.stop_propagation();
            window.prevent_default();
        }
    });
    let pointer = menu.pointer.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        /// Until then a press that opened the menu leaves it open.
        const HOLD: Duration = Duration::from_millis(400);
        const MOVE: f32 = 4.;
        if phase != DispatchPhase::Capture {
            return;
        }
        let Some((from, since)) = pointer.press.take() else {
            return;
        };
        let way = event.position - from;
        let has_moved = f32::from(way.x).hypot(way.y.into()) > MOVE;
        let Some(Open::Drawn(menu)) = &released.read(cx).open else {
            return;
        };
        if !menu.has(event.position) {
            if has_moved {
                close(&released, None, window, cx);
            }
        } else if !has_moved && since.elapsed() < HOLD {
            cx.stop_propagation();
        }
    });
    let pointer = menu.pointer.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        let Some(Open::Drawn(menu)) = &moved.read(cx).open else {
            return;
        };
        if phase != DispatchPhase::Capture {
            return;
        }
        let is_inside = menu.has(event.position);
        if pointer.inside.replace(is_inside) && !is_inside {
            pointer.turn();
            relight(&moved, cx, |lit| {
                if let Some(last) = lit.last_mut() {
                    *last = None;
                }
            });
        }
    });
}

const PADDING: f32 = 5.;
const RADIUS: f32 = 14.;
/// The least room between a menu and the edges of the window.
const EDGE: f32 = 8.;
/// The height of an entry of one line.
const ROW: f32 = 24.;
/// Between the edge of a menu and its text.
const MARGIN: f32 = 16.;
/// How much the marks of checked entries and the icons move the text.
const CHECKS: f32 = 8.;
const ICONS: f32 = 21.;
/// The room of an arrow after a label, and that before the keys of a shortcut.
const ARROW: f32 = 31.;
const KEYS: f32 = 22.25;
/// The width of a modifier key and the least of another key.
const MODIFIER: f32 = 13.75;
const KEY: f32 = 9.;

fn height(entry: &Entry) -> f32 {
    match entry.kind {
        Kind::Separator => 11.,
        Kind::Note => ROW,
        Kind::Action(_) | Kind::Submenu(_) if entry.detail.is_some() => 36.,
        Kind::Action(_) | Kind::Submenu(_) => ROW,
    }
}

/// The modifier keys of a shortcut, written as those of a Mac, and the rest.
pub(crate) fn split_shortcut(shortcut: &str) -> (&str, &str) {
    let rest = shortcut.trim_start_matches(['⌃', '⌥', '⇧', '⌘']);
    shortcut.split_at(shortcut.len() - rest.len())
}

/// The width of a shortcut with the room before it.
fn keys_width(shortcut: &str, window: &Window, cx: &App) -> f32 {
    let (modifiers, key) = split_shortcut(shortcut);
    let key: SharedString = key.to_owned().into();
    // A wide letter reaches a little into the margin.
    let key = match key.chars().count() {
        0 | 1 => KEY,
        _ => {
            f32::from(control::text_width(&key, size::BASE, FontWeight::NORMAL, window, cx).ceil())
        }
    };
    KEYS + MODIFIER * modifiers.chars().count() as f32 + key
}

fn keys(shortcut: &str, color: Hsla) -> Div {
    let (modifiers, key) = split_shortcut(shortcut);
    let modifiers = modifiers.chars().map(|it| {
        let cell = div().w(px(MODIFIER)).flex().justify_center();
        cell.child(it.to_string())
    });
    let modifiers: Vec<_> = modifiers.collect();
    let is_letter = key.chars().count() < 2;
    div()
        .flex()
        .justify_end()
        .text_color(color)
        .children(modifiers)
        .child(
            div()
                .when(is_letter, |it| it.w(px(KEY)).pl(px(1.5)))
                .whitespace_nowrap()
                .child(key.to_owned()),
        )
}

/// How an entry stands out.
#[derive(Clone, Copy, PartialEq)]
enum Light {
    Off,
    On,
    /// An entry of its submenu stands out.
    Path,
}

/// What the entries of a menu have room for.
#[derive(Clone, Copy)]
struct Columns {
    checks: bool,
    icons: bool,
    /// The room of the icons where an entry has none beside it. The menu is as
    /// wide as if all had it.
    spare: f32,
    after: f32,
}

impl Columns {
    fn of(entries: &[Entry], window: &Window, cx: &App) -> Self {
        let after = entries.iter().map(|it| match (&it.kind, &it.shortcut) {
            (Kind::Submenu(_), _) => ARROW,
            (_, Some(shortcut)) => keys_width(shortcut, window, cx),
            _ => 0.,
        });
        Self {
            checks: entries.iter().any(|it| it.checked),
            icons: false,
            spare: 0.,
            after: after.fold(0., f32::max),
        }
    }

    /// Those of one entry: only the entries between the same two lines make
    /// room for the icons of each other.
    fn at(self, index: usize, entries: &[Entry]) -> Self {
        let ends = |it: &&Entry| !matches!(it.kind, Kind::Separator);
        let before = entries[..index].iter().rev().take_while(ends);
        let mut part = before.chain(entries[index..].iter().take_while(ends));
        let icons = part.any(|it| it.icon.is_some());
        let some = entries.iter().any(|it| it.icon.is_some());
        Self {
            icons,
            spare: if some && !icons { ICONS } else { 0. },
            ..self
        }
    }
}

fn row(
    index: usize,
    entry: &Entry,
    light: Light,
    columns: Columns,
    p: &Palette,
    window: &Window,
    cx: &App,
) -> Found {
    let faint = p.overlay(0.225, 0.295);
    let row = div()
        .id(index)
        .test_support()
        .flex_none()
        .h(px(height(entry)));
    let line = |text: &SharedString, size, weight| {
        let width = control::text_width(text, size, weight, window, cx);
        let line = div().min_w(width.ceil()).text_size(px(size));
        line.font_weight(weight).child(text.clone())
    };
    let left = MARGIN - PADDING + if columns.checks { CHECKS } else { 0. };
    match entry.kind {
        Kind::Separator => {
            let line = div().h(px(1.)).w_full().bg(p.overlay(0.1, 0.14));
            return row.px(px(MARGIN - PADDING)).pt(px(5.)).child(line);
        }
        Kind::Note => {
            return row
                .pl(px(left))
                .pr(px(MARGIN - PADDING + columns.after))
                .pt(px(4.))
                .flex()
                .items_center()
                .text_color(faint)
                .child(line(&entry.label, size::CAPTION, FontWeight::SEMIBOLD));
        }
        Kind::Action(_) | Kind::Submenu(_) => {}
    }
    let lit = light == Light::On;
    let color = match (entry.disabled, lit) {
        (true, _) => faint,
        (_, true) => p.on_accent,
        _ => p.control_text,
    };
    let quiet = |quiet: Hsla| if lit { p.on_accent } else { quiet };
    let has_submenu = matches!(entry.kind, Kind::Submenu(_));
    let check = columns.checks.then(|| {
        let mark = entry.checked.then(|| control::menu_check(color));
        div()
            .w(px(left))
            .h(px(ROW))
            .flex_none()
            .pl(px(5.))
            .children(mark)
    });
    let icon = columns.icons.then(|| {
        let icon = entry.icon.clone();
        let icon = icon.map(|it| icons::mark(it, Spot::Menu, color, window).element);
        div()
            .w(px(ICONS))
            .h(px(ROW))
            .pr(px(5.5))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .children(icon)
    });
    let text = div()
        .flex_1()
        .pr(px(columns.spare))
        .line_height(px(16.))
        .child(line(&entry.label, size::BASE, FontWeight::NORMAL))
        .when_some(entry.detail.as_ref(), |it, detail| {
            let color = match entry.disabled {
                true => faint,
                false => quiet(p.overlay(0.5, 0.55)),
            };
            it.child(
                line(detail, size::CAPTION, FontWeight::NORMAL)
                    .line_height(px(14.))
                    .text_color(color),
            )
        });
    let after = div()
        .w(px(columns.after))
        .h(px(ROW))
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .when(has_submenu, |it| {
            it.pr(px(1.)).child(control::menu_arrow(color))
        })
        .when_some(
            entry.shortcut.as_ref().filter(|_| !has_submenu),
            |it, keys_| it.child(keys(keys_, quiet(faint))),
        );
    row.role(Role::MenuItem)
        .aria_label(entry.label.clone())
        .aria_disabled(entry.disabled)
        .when(entry.checked, |it| it.aria_toggled(Toggled::True))
        .when(has_submenu, |it| it.aria_expanded(light != Light::Off))
        .when_some(entry.tip.clone(), |it, text| {
            tipped(it, &entry.label, None, text)
        })
        .when(!columns.checks, |it| it.pl(px(left)))
        .pr(px(MARGIN - PADDING))
        .rounded(px(7.))
        .flex()
        .items_center()
        .text_color(color)
        .map(|it| match light {
            Light::Off => it,
            Light::On => it.bg(p.menu_selection),
            Light::Path => it.bg(p.overlay(0.172, 0.415)),
        })
        .children(check)
        .children(icon)
        .child(text)
        .child(after)
}

/// The menu while it is open, unless the system shows it.
pub(crate) fn panel(
    state: &State,
    entries: Rc<Vec<Entry>>,
    window: &Window,
    cx: &App,
) -> Option<AnyElement> {
    let Some(Open::Drawn(menu)) = &state.read(cx).open else {
        return going(state, window, cx);
    };
    menu.places.borrow_mut().clear();
    let keys = state.clone();
    let panel = list(state, menu, (&entries, &entries), 0, (1., true), window, cx)
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            press_key(event, &keys, &entries, window, cx);
        })
        // The keyboard stays with the menu.
        .focus_trap("menu", &menu.focus);
    let placed = placed(menu, panel);
    let (followed, menu) = (state.clone(), menu.window.1);
    let follow = canvas(
        |_, _, _| {},
        move |_, (), window, cx| {
            let open = followed.clone();
            // As that of the system, a menu closes when the user goes to
            // another window.
            if menu && !window.is_window_active() {
                window.defer(cx, move |window, cx| close(&open, None, window, cx));
                return;
            }
            if let Some(Open::Drawn(menu)) = &followed.read(cx).open {
                follow_pointer(&open, menu, window);
            }
        },
    );
    Some(
        deferred(div().absolute().child(follow).child(placed))
            .with_priority(2)
            .into_any_element(),
    )
}

fn placed(menu: &Drawn, panel: impl IntoElement) -> Anchored {
    let (at, corner) = menu.at;
    anchored()
        .position(at)
        .anchor(corner)
        .snap_to_window_with_margin(px(EDGE))
        .child(panel)
}

/// A menu that was closed, until there is nothing more to see of it. It takes
/// no part in anything.
fn going(state: &State, window: &Window, cx: &App) -> Option<AnyElement> {
    let last = state.read(cx).last.as_ref()?;
    let look = last.fade.look()?;
    window.request_animation_frame();
    let panel = list(
        state,
        &last.menu,
        (&last.entries, &last.entries),
        0,
        look,
        window,
        cx,
    );
    let going = div().absolute().child(placed(&last.menu, panel));
    Some(deferred(going).with_priority(2).into_any_element())
}

/// The entries of the menu or of a submenu, and the submenu that is open
/// beside them. A menu that goes has an opacity, and its chosen entry may be
/// out.
fn list(
    state: &State,
    menu: &Drawn,
    (root, entries): (&Rc<Vec<Entry>>, &Rc<Vec<Entry>>),
    level: usize,
    look: (f32, bool),
    window: &Window,
    cx: &App,
) -> Div {
    // Not those of a chosen row that the button is in.
    let p = theme(cx).palette;
    let (opacity, is_lit) = look;
    let is_open = state.read(cx).is_open();
    let lit = menu.lit.get(level).copied().flatten();
    let is_path = menu.lit.get(level + 1).is_some_and(Option::is_some);
    let columns = Columns::of(entries, window, cx);
    let scroll = menu.scroll(level);
    let rows = entries.iter().enumerate().map(|(index, entry)| {
        let light = match lit == Some(index) {
            true if is_path => Light::Path,
            true if is_lit => Light::On,
            _ => Light::Off,
        };
        let row = row(
            index,
            entry,
            light,
            columns.at(index, entries),
            &p,
            window,
            cx,
        );
        if !is_open {
            return row;
        }
        let (hovered, chosen) = (state.clone(), state.clone());
        let root = root.clone();
        let has_submenu = entry.submenu_entries().is_some();
        let index = entry.can_light().then_some(index);
        let row = row.on_mouse_move(move |event, _, cx| {
            point_at(&hovered, (level, index, has_submenu), event.position, cx);
        });
        let Some(action) = entry.action().cloned() else {
            return row;
        };
        let choose = Rc::new(move |window: &mut Window, cx: &mut App| {
            // A click is also the end of a press.
            if chosen.read(cx).is_open() {
                choose_entry(&chosen, &root, action.clone(), window, cx);
            }
        });
        let (left, right) = (choose.clone(), choose.clone());
        // The press may have begun on the button of the menu.
        row.on_mouse_up(MouseButton::Left, move |_, window, cx| left(window, cx))
            .on_mouse_up(MouseButton::Right, move |_, window, cx| right(window, cx))
            // For a screen reader.
            .on_click(move |_, window, cx| choose(window, cx))
    });
    let submenu = lit
        .filter(|_| menu.lit.len() > level + 1)
        .and_then(|it| Some((it, entries.get(it)?.submenu_entries()?)))
        .map(|(index, inner)| {
            // The first entry of the submenu is level with its own.
            let top: f32 = entries[..index].iter().map(height).sum();
            let scrolled = scroll.clone();
            let inner = list(state, menu, (root, inner), level + 1, look, window, cx);
            Layer {
                child: inner.into_any_element(),
                place: Box::new(move |menu, size, window, _| {
                    let top = px(top) + scrolled.offset().y;
                    Some(aside(menu, top, size, control::window_area(window)).into())
                }),
                ..Layer::default()
            }
        });
    let places = menu.places.clone();
    let mark = canvas(
        move |bounds, _, _| places.borrow_mut().push(bounds),
        |_, (), _, _| {},
    );
    let list = div()
        .id(("menu", level))
        .test_support()
        .role(Role::Menu)
        .when(is_open, |it| it.occlude())
        .flex()
        .flex_col()
        .p(px(PADDING))
        .max_h(control::window_area(window).size.height - px(2. * EDGE))
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .when(level == 0, |it| it.min_w(menu.least))
        .rounded(px(RADIUS))
        .text_size(px(size::BASE))
        .whitespace_nowrap()
        .children(rows);
    div()
        .relative()
        .child(control::float(list, Float::Menu, RADIUS, opacity, &p))
        .child(mark.absolute().top_0().left_0().size_full())
        .children(submenu)
}

/// Where a submenu begins whose own entry is `top` below that of the menu: at
/// the right of the menu, or at the left where the window has no room.
fn aside(
    menu: Bounds<Pixels>,
    top: Pixels,
    submenu: Size<Pixels>,
    window: Bounds<Pixels>,
) -> Point<Pixels> {
    let least = window.origin + point(px(EDGE), px(EDGE));
    let most = window.right() - px(EDGE) - submenu.width;
    // It reaches over the padding of the menu.
    let (right, left) = (
        menu.right() - px(PADDING),
        menu.left() + px(PADDING) - submenu.width,
    );
    let x = match right <= most || left < least.x {
        true => right.min(most),
        false => left,
    };
    let y = (menu.top() + top).min(window.bottom() - px(EDGE) - submenu.height);
    point(x.max(least.x), y.max(least.y))
}

fn press_key(
    event: &KeyDownEvent,
    state: &State,
    entries: &Rc<Vec<Entry>>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(Open::Drawn(menu)) = &state.read(cx).open else {
        return;
    };
    let mut lit = menu.lit.clone();
    // The pointer opens a submenu but stays on its own entry, so the keys go on
    // from there.
    let is_beside = lit.len() > 1 && lit.last() == Some(&None);
    if is_beside {
        lit.pop();
    }
    // The entries that the keys move over: those of the last submenu.
    let (all, mut entries) = (entries.clone(), entries.clone());
    for index in &lit[..lit.len() - 1] {
        match index.and_then(|it| entries.get(it)?.submenu_entries().cloned()) {
            Some(inner) => entries = inner,
            None => return,
        }
    }
    let last = lit.last().copied().flatten();
    let entry = last.and_then(|it| entries.get(it));
    let scroll = menu.scroll(lit.len() - 1);
    menu.pointer.turn();
    let step = |down: bool, cx: &mut App| {
        let next = next(&entries, last, down);
        if let Some(next) = next {
            scroll.scroll_to_item(next);
        }
        let above = &lit[..lit.len() - 1];
        relight(state, cx, |lit| *lit = [above, &[next]].concat());
    };
    let key = event.keystroke.key.as_str();
    match key {
        "left" if is_beside => relight(state, cx, |it| *it = lit),
        "left" if lit.len() > 1 => relight(state, cx, |it| *it = lit[..lit.len() - 1].to_vec()),
        _ if control::cancels(&event.keystroke) => {
            close(state, Some((&all, false)), window, cx);
        }
        "up" => step(false, cx),
        "down" => step(true, cx),
        "enter" | "space" | "right" => {
            if let Some(inner) = entry.and_then(Entry::submenu_entries) {
                let first = next(inner, None, true);
                relight(state, cx, |it| *it = [&lit[..], &[first]].concat());
            } else if let Some(action) = entry.and_then(Entry::action).filter(|_| key != "right") {
                choose_entry(state, &all, action.clone(), window, cx);
            }
        }
        _ => return,
    }
    cx.stop_propagation();
}

/// Opens the menu of a button when the button goes down, so that a press can go
/// on to an entry. `show` gets whether it is a press.
pub(crate) fn opens_menu(
    button: Found,
    show: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Found {
    let show = Rc::new(show);
    let pressed = show.clone();
    button
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            pressed(true, window, cx);
            // The menu has the keyboard now, not the button.
            window.prevent_default();
        })
        // By the keyboard.
        .on_click(move |_, window, cx| show(false, window, cx))
}

/// An icon with its room before the label of a button that shows a choice.
const CHOICE_ICON: f32 = 17.;
const CHOICE_ICON_GAP: f32 = 2.;

/// What such a button shows of an entry. A label without room ends in dots.
fn face(icon: Option<Glyph>, label: SharedString, color: Hsla, window: &Window) -> Div {
    let icon = icon.map(|it| icons::mark(it, Spot::Button, color, window).element);
    div()
        .flex()
        .items_center()
        .gap(px(CHOICE_ICON_GAP))
        .children(icon)
        .child(div().min_w_0().truncate().child(label))
}

/// A button that opens a menu.
#[derive(IntoElement)]
pub struct MenuButton {
    id: SharedString,
    label: SharedString,
    spoken: Option<SharedString>,
    icon: Option<Glyph>,
    entries: Vec<Entry>,
    disabled: bool,
    choice: bool,
    below: bool,
    borderless: bool,
    width: Option<f32>,
}

impl MenuButton {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        entries: Vec<Entry>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            spoken: None,
            icon: None,
            entries,
            disabled: false,
            choice: false,
            below: false,
            borderless: false,
            width: None,
        }
    }

    /// A button that shows only an icon. `label` is what a screen reader says.
    pub fn sign(
        id: impl Into<SharedString>,
        icon: impl Into<Glyph>,
        label: impl Into<SharedString>,
        entries: Vec<Entry>,
    ) -> Self {
        Self::new(id, "", entries).icon(icon).spoken(label.into())
    }

    /// Opens the menu under the button, as in a bar at the top of a window.
    /// Without this it opens above.
    pub fn below(mut self) -> Self {
        self.below = true;
        self
    }

    /// A width in points; otherwise it is as wide as its label. One that is too
    /// long for it ends in dots.
    pub fn width(self, width: f32) -> Self {
        self.width_or_not(Some(width))
    }

    pub(crate) fn width_or_not(mut self, width: Option<f32>) -> Self {
        self.width = width;
        self
    }

    /// Looks as an [`crate::IconButton`], for a button beside the rows of a
    /// list. It has only an icon.
    pub fn borderless(mut self) -> Self {
        self.borderless = true;
        self
    }

    pub fn icon(mut self, icon: impl Into<Glyph>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// What a screen reader says before the label.
    pub(crate) fn spoken(mut self, name: SharedString) -> Self {
        self.spoken = Some(name);
        self
    }

    /// Shows the arrows of a button whose label is the chosen entry.
    pub(crate) fn choice(mut self) -> Self {
        self.choice = true;
        self
    }
}

impl RenderOnce for MenuButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let color = match (self.disabled, self.borderless) {
            (true, _) => p.text_disabled,
            (false, true) => p.text2,
            (false, false) => p.control_text,
        };
        let state: State = window.use_keyed_state(self.id.clone(), cx, |_, _| Menu::default());
        let (focus, ring) = control::focus(self.id.clone(), !self.disabled, window, cx);
        let (is_open, is_seen) = (state.read(cx).is_open(), state.read(cx).is_seen());
        let mark = state.read(cx).mark();
        // As in AppKit, the button has room for the widest of its entries, so
        // that its width stays when the choice changes.
        let widths = (self.choice && self.width.is_none()).then(|| {
            let faces = self.entries.iter();
            let faces = faces.map(|it| face(it.icon.clone(), it.label.clone(), color, window));
            div()
                .h_0()
                .overflow_hidden()
                .invisible()
                .children(faces.collect::<Vec<_>>())
        });
        let is_long = self.width.is_some_and(|width| {
            let normal = FontWeight::NORMAL;
            let label = control::text_width(&self.label, size::BASE, normal, window, cx);
            let icon = match self.choice && self.icon.is_some() {
                true => CHOICE_ICON,
                false => 0.,
            };
            f32::from(label) > width - icon - if self.choice { 45. } else { 42. }
        });
        let entries = Rc::new(self.entries);
        let spoken = match self.spoken {
            Some(name) if self.label.is_empty() => name,
            Some(name) => format!("{name}: {}", self.label).into(),
            None => self.label.clone(),
        };
        let menu = panel(&state, entries.clone(), window, cx);
        let (below, choice) = (self.below, self.choice);
        let press = move |pressed: bool, window: &mut Window, cx: &mut App| {
            let button = state.read(cx).button();
            let place = match (choice, below) {
                (true, _) => Place::Over(button),
                (_, true) => Place::Below(button),
                _ => Place::Above(button),
            };
            show(&state, &entries, place, pressed, window, cx);
        };
        let role = match self.choice {
            true => Role::ComboBox,
            false => Role::Button,
        };
        let bare = self.borderless;
        let (ground, lit) = match bare {
            true => (p.hover, p.pressed),
            false => (p.control_pressed, p.control_pressed),
        };
        let button = match bare {
            true => div().rounded(px(control::RADIUS)),
            false => bezel(div(), &p),
        };
        let button = button
            .id(self.id)
            .test_support()
            .relative()
            .role(role)
            .aria_label(spoken.clone())
            .aria_expanded(is_open)
            .track_focus(&focus)
            .when(ring, |it| it.child(focus_ring(control::RADIUS, &p)))
            .aria_disabled(self.disabled)
            .flex()
            .items_center()
            .map(|it| match (bare, self.choice) {
                (true, _) => it.size(px(28.)).justify_center().tooltip(tip(spoken)),
                (_, true) => it.gap(px(18.)).pl(px(12.)).pr(px(10.)),
                _ => it.gap(px(6.)).pl(px(9.)).pr(px(6.)),
            })
            .when_some(self.width.filter(|_| !bare), |it, width| {
                let it = it.w(px(width)).gap(px(13.));
                // AppKit gives a label that is too long some of the room before
                // it.
                it.when(is_long, |it| it.pl(px(5.)))
            })
            .when(!bare, |it| it.h(px(control::HEIGHT)))
            .whitespace_nowrap()
            .text_size(px(size::BASE))
            .text_color(color)
            .when(is_seen, |it| it.bg(lit))
            .when_some(self.icon.clone().filter(|_| !choice), |it, name| {
                it.child(icons::mark(name, Spot::Button, color, window).element)
            })
            .when(
                !self.label.is_empty() || choice && self.icon.is_some(),
                |it| {
                    let icon = self.icon.filter(|_| choice);
                    it.child(
                        div()
                            .flex_1()
                            .when(self.width.is_some(), |it| it.min_w_0().overflow_hidden())
                            .child(face(icon, self.label, color, window))
                            .children(widths),
                    )
                },
            )
            .map(|it| match (self.choice, self.disabled) {
                _ if bare => it,
                (true, _) => it.child(control::choice_arrows(color)),
                (_, true) => it.child(icon(Icon::ChevronDown, 12., color)),
                _ => it.child(icon(Icon::ChevronDown, 12., p.text2)),
            })
            .when(self.disabled && !bare, |it| it.bg(p.control_disabled))
            .when(!self.disabled, |it| {
                let it = it.when(bare && !is_seen, |it| it.hover(|style| style.bg(ground)));
                // A native menu takes the release of the button.
                it.when(!is_native(), |it| it.active(|style| style.bg(lit)))
                    // The menu closes itself when the press is outside of it.
                    .when(!is_open, |it| opens_menu(it, press))
            })
            .child(mark);
        div().flex_none().child(button).children(menu)
    }
}

/// A menu that a view opens itself, with entries that it makes at that moment:
/// for the rows of a table, for the keyboard, or for entries that come only
/// while it is open. The view keeps it, and has it among its children:
///
/// ```
/// use gpui_kit::{Context, Div, InteractiveElement as _, MouseButton, ParentElement as _, div};
/// use gpui_lamina::{Entry, MenuHandle};
///
/// struct Files {
///     menu: MenuHandle,
///     chosen: usize,
/// }
///
/// impl Files {
///     fn row(&self, row: usize, cx: &Context<Self>) -> Div {
///         div().on_mouse_down(
///             MouseButton::Right,
///             cx.listener(move |this, event, window, cx| {
///                 this.chosen = row;
///                 cx.notify();
///                 let entries = vec![Entry::new(format!("Open {row}"), |_, _| {})];
///                 this.menu.open_by(event, entries, window, cx);
///             }),
///         )
///     }
///
///     fn table(&self, cx: &Context<Self>) -> Div {
///         let rows = (0..9).map(|it| self.row(it, cx));
///         div().children(rows).child(self.menu.clone())
///     }
/// }
/// ```
#[derive(Clone, IntoElement)]
pub struct MenuHandle(State);

impl MenuHandle {
    pub fn new(cx: &mut App) -> Self {
        Self(cx.new(|_| Menu::default()))
    }

    /// Does `closed` when the menu closes, before the entry that was chosen
    /// does what it stands for. The keyboard is back where it was by then.
    pub fn on_close(self, closed: impl Fn(&mut Window, &mut App) + 'static, cx: &mut App) -> Self {
        self.0
            .update(cx, |menu, _| menu.closed = Some(Rc::new(closed)));
        self
    }

    pub fn is_open(&self, cx: &App) -> bool {
        self.0.read(cx).is_open()
    }

    /// The entries that it was opened with, while it is open. No two openings
    /// have the same ones.
    pub(crate) fn opening(&self, cx: &App) -> Option<Rc<Vec<Entry>>> {
        let menu = self.0.read(cx);
        menu.versions.first().filter(|_| menu.is_open()).cloned()
    }

    /// Opens it at the pointer. The press may go on to an entry, and nothing
    /// else gets it.
    pub fn open_by(
        &self,
        press: &MouseDownEvent,
        entries: Vec<Entry>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.show(entries, Place::Pointer(press.position), true, window, cx);
        window.prevent_default();
        cx.stop_propagation();
    }

    /// Opens it for a row that is chosen, as the system does for the keyboard:
    /// under the row, or above it where there is no room.
    pub fn open_for_row(
        &self,
        row: Bounds<Pixels>,
        entries: Vec<Entry>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.show(entries, Place::Row(row), false, window, cx);
    }

    /// Opens it under a control.
    pub fn open_below(
        &self,
        control: Bounds<Pixels>,
        entries: Vec<Entry>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.show(entries, Place::Below(control), false, window, cx);
    }

    /// Opens it with its corner at `at`.
    pub fn open_at(
        &self,
        at: Point<Pixels>,
        entries: Vec<Entry>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.show(entries, Place::Corner(at, None), false, window, cx);
    }

    fn show(
        &self,
        entries: Vec<Entry>,
        place: Place,
        pressed: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.is_open(cx) {
            return;
        }
        let entries = Rc::new(entries);
        self.0
            .update(cx, |menu, _| menu.versions = vec![entries.clone()]);
        show(&self.0, &entries, place, pressed, window, cx);
    }

    /// Shows other entries in the menu while it is open, for example those that
    /// it was opened to wait for. macOS opens no menu that is empty, so one that
    /// waits has a [`Entry::note`] until then.
    pub fn set_entries(&self, entries: Vec<Entry>, cx: &mut App) {
        let entries = Rc::new(entries);
        let native = self.0.update(cx, |menu, cx| {
            let old = menu.versions.last().cloned().unwrap_or_default();
            match &mut menu.open {
                None => return None,
                Some(Open::Native) => {}
                Some(Open::Drawn(open)) => open.lit = relit(&open.lit, &old, &entries),
            }
            menu.versions.push(entries.clone());
            cx.notify();
            matches!(menu.open, Some(Open::Native)).then_some(menu.versions.len() - 1)
        });
        if let Some(version) = native {
            platform::menu::change(version, entries, cx);
        }
    }
}

impl RenderOnce for MenuHandle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let entries = self.0.read(cx).versions.last().cloned();
        let menu = entries.and_then(|it| panel(&self.0, it, window, cx));
        // It takes no room among the children of a view.
        div().absolute().children(menu)
    }
}

/// Opens a menu at the pointer when `content` gets a press of the right
/// button. [`MenuHandle`] does more.
pub fn context_menu(
    id: impl Into<SharedString>,
    content: Div,
    entries: Vec<Entry>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let state: State = window.use_keyed_state(id.into(), cx, |_, _| Menu::default());
    let entries = Rc::new(entries);
    let menu = panel(&state, entries.clone(), window, cx);
    content
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            let place = Place::Pointer(event.position);
            show(&state, &entries, place, true, window, cx);
            window.prevent_default();
            cx.stop_propagation();
        })
        .children(menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_keys_skip_what_cannot_be_chosen() {
        let action = || Entry::new("a", |_, _| {});
        let entries = [
            Entry::note("n"),
            action(),
            Entry::separator(),
            action().disabled(true),
            action(),
        ];
        assert_eq!(next(&entries, None, true), Some(1));
        assert_eq!(next(&entries, Some(1), true), Some(4));
        assert_eq!(next(&entries, Some(4), true), Some(1));
        assert_eq!(next(&entries, Some(1), false), Some(4));
        assert_eq!(next(&entries, None, false), Some(4));
        assert_eq!(next(&[Entry::separator()], None, true), None);
        assert_eq!(next(&[], None, false), None);
    }

    #[test]
    fn the_lit_entries_stay_when_others_come() {
        let action = |label: &'static str| Entry::new(label, |_, _| {});
        let sub = |inner| Entry::submenu("sub", inner);
        let old = [action("a"), sub(vec![action("b"), action("c")])];
        let new = [
            action("a"),
            action("new"),
            sub(vec![action("c")]),
            action("a"),
        ];
        assert_eq!(relit(&[Some(0)], &old, &new), [Some(0)]);
        assert_eq!(relit(&[Some(1), Some(1)], &old, &new), [Some(2), Some(0)]);
        assert_eq!(relit(&[Some(1), Some(0)], &old, &new), [Some(2), None]);
        assert_eq!(relit(&[Some(1), Some(0)], &old, &old[..1]), [None]);
        assert_eq!(relit(&[None], &old, &new), [None]);
    }

    #[test]
    fn a_menu_keeps_what_looks_the_same() {
        let action = |label: &'static str| Entry::new(label, |_, _| {});
        let old = [
            action("a"),
            Entry::submenu("s", vec![action("b")]),
            action("c"),
        ];
        let mut new = old.clone();
        assert_eq!(shared(&old, &new), 3);
        new[1] = Entry::submenu("s", vec![action("b"), action("d")]);
        assert_eq!(shared(&old, &new), 1);
        new[0] = action("a").checked(true);
        assert_eq!(shared(&old, &new), 0);
    }

    fn nested() -> [Entry; 3] {
        let action = |label: &'static str| Entry::new(label, |_, _| {});
        let inner = vec![action("b"), Entry::separator(), action("c")];
        [action("a"), Entry::submenu("sub", inner), action("d")]
    }

    #[test]
    fn numbers_go_through_submenus() {
        let entries = nested();
        let label = |number| nth(&entries, number).map(|it| it.label.to_string());
        let labels: Vec<_> = (0..7).map(label).collect();
        let expected = ["a", "sub", "b", "", "c", "d"].map(|it| Some(it.to_owned()));
        assert_eq!(labels[..6], expected);
        assert_eq!(labels[6], None);
    }

    #[test]
    fn the_checked_entry_lies_over_its_button() {
        let action = || Entry::new("a", |_, _| {});
        let entries = [action(), action().detail("b"), action().checked(true)];
        let button = Bounds::new(point(px(100.), px(200.)), gpui_kit::size(px(80.), px(24.)));
        let (at, _) = corner(Place::Over(button), &entries);
        assert_eq!(at, point(px(88.), px(200. - 5. - 24. - 36.)));
    }

    #[test]
    fn a_shortcut_begins_with_its_modifiers() {
        assert_eq!(split_shortcut("⇧⌘S"), ("⇧⌘", "S"));
        assert_eq!(split_shortcut("Ctrl+S"), ("", "Ctrl+S"));
        assert_eq!(split_shortcut("F1"), ("", "F1"));
    }

    #[test]
    fn a_submenu_waits_for_the_pointer() {
        let at = |x: f32, y: f32| point(px(x), px(y));
        let submenu = Bounds::new(at(200., 100.), gpui_kit::size(px(120.), px(80.)));
        assert!(heads_for(at(100., 110.), at(108., 116.), submenu));
        assert!(!heads_for(at(100., 110.), at(100., 118.), submenu));
        assert!(!heads_for(at(100., 110.), at(92., 116.), submenu));
        assert!(!heads_for(at(100., 110.), at(102., 130.), submenu));
        // At the other side.
        assert!(heads_for(at(400., 110.), at(392., 116.), submenu));
    }

    #[test]
    fn a_submenu_goes_where_the_window_has_room() {
        let size = |x: f32, y: f32| gpui_kit::size(px(x), px(y));
        let place = |x: f32, height: f32| {
            let menu = Bounds::new(point(px(x), px(100.)), size(150., 200.));
            let window = Bounds::new(Point::default(), size(600., 400.));
            aside(menu, px(48.), size(120., height), window)
        };
        assert_eq!(place(100., 80.), point(px(245.), px(148.)));
        assert_eq!(place(400., 80.), point(px(285.), px(148.)));
        assert_eq!(place(100., 300.), point(px(245.), px(92.)));
    }

    #[test]
    fn pointer_opens_and_closes_submenus() {
        let mut lit = vec![None];
        hover(&mut lit, 0, Some(1), true);
        assert_eq!(lit, [Some(1), None]);
        hover(&mut lit, 1, Some(2), false);
        assert_eq!(lit, [Some(1), Some(2)]);
        // Back over its own entry the submenu stays.
        hover(&mut lit, 0, Some(1), true);
        assert_eq!(lit, [Some(1), Some(2)]);
        hover(&mut lit, 0, Some(0), false);
        assert_eq!(lit, [Some(0)]);
        hover(&mut lit, 0, Some(1), true);
        hover(&mut lit, 0, None, false);
        assert_eq!(lit, [None]);
    }
}
