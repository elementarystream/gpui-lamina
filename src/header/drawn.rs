//! The header that GPUI draws, with the measures of the system's on macOS 26.

use super::{HEIGHT, Header, HeaderButton, HeaderTitle, Opens, TITLE};
use crate::capsule::{self, BUTTON, Face};
use crate::control::{self, focus_ring, glass, glass_shadow};
use crate::menu::{Menu, Place};
use crate::motion::room_left;
use crate::theme::{palette, size};
use crate::{Palette, StatusDot, menu};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, ContentMask, Corners, Div, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Pixels, Point, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled, Window, canvas, deferred, div, point, px,
    size as area,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

/// Where the header begins, after the traffic lights of a Mac and without them.
const LIGHTS: f32 = 96.;
const EDGE: f32 = 8.;
/// How far below the header the shadow of a capsule can be seen.
const BELOW: f32 = 48.;
const TITLE_RADIUS: f32 = 8.;
const TITLE_PADDING: f32 = 8.;

/// Where the buttons are, and which of them lost its panel to the press that
/// goes on: its click does not open the panel again.
#[derive(Clone, Default)]
pub(super) struct Spots {
    places: Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>,
    left: Rc<RefCell<Option<SharedString>>>,
}

impl Spots {
    pub fn of(&self, id: &SharedString) -> Option<Bounds<Pixels>> {
        self.places.borrow().get(id).copied()
    }

    /// A press left the panel of `id`.
    pub fn leave(&self, id: &SharedString, pressed: Point<Pixels>) {
        let on_button = self.of(id).is_some_and(|it| it.contains(&pressed));
        *self.left.borrow_mut() = on_button.then(|| id.clone());
    }

    fn was_left(&self, id: &SharedString) -> bool {
        self.left.take().as_ref() == Some(id)
    }

    /// Notes where the element around it is.
    fn mark(&self, id: SharedString) -> impl IntoElement {
        let places = self.places.clone();
        canvas(
            move |bounds, _, _| {
                places.borrow_mut().insert(id, bounds);
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

/// Where the capsules of a header are.
#[derive(Clone, Default)]
struct Capsules(Rc<RefCell<Vec<Bounds<Pixels>>>>);

impl Capsules {
    /// Notes where the capsule around it is.
    fn mark(&self) -> impl IntoElement {
        let places = self.0.clone();
        canvas(
            move |bounds, _, _| places.borrow_mut().push(bounds),
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The part of their shadows that falls below the header. What is there
    /// is drawn after the header and would cut them off, so this comes later,
    /// under all that floats.
    fn shadows_below(self, p: &Palette) -> impl IntoElement {
        let shadows = glass_shadow(p);
        let paint = move |bar: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            if !window.is_window_active() {
                return;
            }
            let room = area(bar.size.width, px(BELOW));
            let bounds = Bounds::new(bar.bottom_left(), room);
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                for capsule in self.0.borrow().iter() {
                    let corners = Corners::all(capsule.size.height / 2.);
                    window.paint_drop_shadows(*capsule, corners, &shadows);
                }
            });
        };
        let layer = canvas(|_, _, _| {}, paint).absolute().top_0().left_0();
        deferred(layer.size_full())
    }
}

pub(super) fn bar(header: Header, spots: &Spots, window: &mut Window, cx: &mut App) -> Div {
    let p = palette(cx);
    let marks = Capsules::default();
    let mac = cfg!(target_os = "macos");
    let disabled = header.disabled;
    let has_leading = !header.leading.is_empty();
    let lights = mac && !window.is_fullscreen();
    let mut row = div()
        .h(px(HEIGHT))
        .overflow_hidden()
        .flex()
        .items_center()
        .gap(px(16.))
        .pl(px(if lights { LIGHTS } else { EDGE }))
        .pr(px(EDGE))
        .whitespace_nowrap()
        .text_size(px(size::BASE))
        .text_color(p.text);
    if mac {
        row = move_window(row);
    }
    for (number, group) in header.leading.into_iter().enumerate() {
        let side = Side::Leading(number);
        row = row.child(capsules(
            group,
            side,
            disabled,
            (spots, &marks),
            &p,
            window,
            cx,
        ));
    }
    row = row
        .children(header.title.map(|it| {
            title(it, disabled, spots, &p, window, cx)
                // Its text is in line, and not what lights under the pointer.
                .when(lights || has_leading, |it| it.ml(px(-TITLE_PADDING)))
        }))
        .child(div().flex_1());
    for (number, group) in header.groups.into_iter().enumerate() {
        let side = Side::Trailing(number);
        row = row.child(capsules(
            group,
            side,
            disabled,
            (spots, &marks),
            &p,
            window,
            cx,
        ));
    }
    div().relative().child(row).child(marks.shadows_below(&p))
}

/// The header is where the title bar would be. The system moves a window by
/// that one only.
fn move_window(row: Div) -> Div {
    let held = Rc::new(Cell::new(false));
    let moved = held.clone();
    row.on_mouse_down(MouseButton::Left, move |event, window, _| {
        match event.click_count {
            2 => window.titlebar_double_click(),
            _ => held.set(true),
        }
    })
    .on_mouse_move(move |event, window, _| {
        if moved.take() && event.dragging() {
            window.start_window_move();
        }
    })
}

/// Where a group is, and its number there.
#[derive(Clone, Copy)]
enum Side {
    Leading(usize),
    Trailing(usize),
}

/// How many buttons a capsule has, and the room of those that went, since when.
#[derive(Default)]
struct Count {
    buttons: usize,
    gone: Option<(f32, Instant)>,
}

/// The room that a capsule still has for the buttons that went out of it. As in
/// a toolbar of the system, those that stay are in their places at once and the
/// capsule follows; it has the room for a new one at once.
fn room(key: SharedString, buttons: usize, window: &mut Window, cx: &mut App) -> f32 {
    let count = window.use_keyed_state(key, cx, |_, _| Count::default());
    let gone = count.update(cx, |count, _| {
        let went = count.buttons.saturating_sub(buttons) as f32;
        if went > 0. {
            count.gone = Some((went * (BUTTON + capsule::GAP), Instant::now()));
        } else if count.buttons < buttons {
            count.gone = None;
        }
        count.buttons = buttons;
        count.gone
    });
    let left = gone.and_then(|(room, since)| Some(room * room_left(since.elapsed())?));
    if left.is_some() {
        window.request_animation_frame();
    }
    left.unwrap_or(0.)
}

/// The buttons of a group in one capsule. As in a toolbar of the system, one
/// that opens a menu and one with words have capsules of their own.
fn capsules(
    buttons: Vec<HeaderButton>,
    side: Side,
    disabled: bool,
    (spots, marks): (&Spots, &Capsules),
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let mut parts: Vec<(bool, Vec<HeaderButton>)> = Vec::new();
    for it in buttons {
        let alone = it.opens.menu.is_some() || it.worded;
        match parts.last_mut() {
            Some((false, part)) if !alone => part.push(it),
            _ => parts.push((alone, vec![it])),
        }
    }
    let parts = parts
        .into_iter()
        .enumerate()
        .map(|(number, (alone, part))| {
            let is_lone = part.len() == 1;
            let (name, group) = match side {
                Side::Leading(group) => ("leading", group),
                Side::Trailing(group) => ("trailing", group),
            };
            let room = match alone {
                true => 0.,
                false => {
                    let key = format!("header-{name}-{group}-{number}");
                    room(key.into(), part.len(), window, cx)
                }
            };
            let part = part.into_iter().map(|it| {
                let state = (disabled, is_lone);
                button(it, state, spots, p, window, cx)
            });
            let part: Vec<_> = part.collect();
            // The buttons keep off the edge that moves.
            glass(div(), p, window)
                .gap(px(capsule::GAP))
                .map(|it| match side {
                    _ if room == 0. => it,
                    Side::Leading(_) => it.pr(px(1. + room)),
                    Side::Trailing(_) => it.pl(px(1. + room)),
                })
                .child(marks.mark())
                .children(part)
        });
    div()
        .flex()
        .flex_none()
        .gap(px(8.))
        .children(parts.collect::<Vec<_>>())
}

fn button(
    button: HeaderButton,
    (disabled, is_lone): (bool, bool),
    spots: &Spots,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let disabled = disabled || button.disabled;
    let room = button.room.filter(|_| button.opens.menu.is_none());
    let room = room.map(|it| {
        let width = control::text_width(&it, size::BASE, FontWeight::NORMAL, window, cx);
        width.ceil()
    });
    let face = Face {
        icon: Some(button.icon),
        label: button.label.clone(),
        tip: button.tip,
        worded: button.worded,
        room,
        has_menu: button.opens.menu.is_some(),
        badge: button.badge,
        marked: button.marked,
        ring: button.ring,
        is_lone,
        disabled,
        ..Face::default()
    };
    let shown = button.id.clone();
    pressable(
        |is_open, window| face.show(shown, is_open, p, window),
        button.id,
        button.label,
        button.opens,
        disabled,
        spots,
        p,
        window,
        cx,
    )
}

fn title(
    title: HeaderTitle,
    disabled: bool,
    spots: &Spots,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    const ROOM: f32 = 2.;
    let quiet = p.overlay(0.5, 0.55);
    // Some fonts are taller than a line, so what is cut off begins outside of it.
    let name = div()
        .overflow_hidden()
        .text_ellipsis()
        .py(px(ROOM))
        .my(px(-ROOM))
        .text_size(px(size::BASE))
        .line_height(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.control_text)
        .child(title.name.clone());
    let status = div()
        .flex()
        .items_center()
        .gap(px(3.5))
        .text_size(px(size::CAPTION))
        .line_height(px(14.))
        .text_color(quiet)
        .children(title.dot.map(|it| StatusDot::new(it).hollow(title.hollow)))
        .child(title.status.clone());
    let face = div()
        .id(TITLE)
        .relative()
        .min_w(px(0.))
        .h(px(BUTTON))
        .px(px(TITLE_PADDING))
        .rounded(px(TITLE_RADIUS))
        .flex()
        .items_center()
        .gap(px(7.))
        .child(
            div()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(name)
                .when(!title.status.is_empty(), |it| it.child(status)),
        );
    let label = match title.status.is_empty() {
        true => title.name,
        false => format!("{}, {}", title.name, title.status).into(),
    };
    if title.opens.is_none() {
        let face = face.role(Role::Label).aria_label(label);
        return div()
            .min_w(px(0.))
            .child(face.child(spots.mark(TITLE.into())));
    }
    let face = face.child(control::title_arrow(quiet));
    pressable(
        |_, _| face,
        TITLE.into(),
        label,
        title.opens,
        disabled,
        spots,
        p,
        window,
        cx,
    )
    .min_w(px(0.))
}

/// Gives a button of the header its menu or its action.
fn pressable(
    face: impl FnOnce(bool, &Window) -> Stateful<Div>,
    id: SharedString,
    label: SharedString,
    opens: Opens,
    disabled: bool,
    spots: &Spots,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let (focus, ring) = control::focus(id.clone(), !disabled, window, cx);
    // As the title of the system, it only opens what it has.
    let is_title = id == TITLE;
    let radius = if is_title { TITLE_RADIUS } else { BUTTON / 2. };
    let key = SharedString::from(format!("{id}-menu"));
    let state: menu::State = window.use_keyed_state(key, cx, |_, _| Menu::default());
    let is_open = state.read(cx).is_open();
    let is_seen = state.read(cx).is_seen();
    let list = opens
        .menu
        .clone()
        .and_then(|it| menu::panel(&state, it, window, cx));
    let has_menu = opens.menu.is_some();
    let mark = state.read(cx).mark();
    let press = {
        let (id, spots) = (id.clone(), spots.clone());
        move |pressed: bool, window: &mut Window, cx: &mut App| {
            let left = spots.was_left(&id);
            if let Some(entries) = &opens.menu {
                let button = state.read(cx).button();
                let place = match id == TITLE {
                    true => Place::Corner(button.bottom_left() + point(px(TITLE_PADDING), px(-1.))),
                    false => capsule::below(button),
                };
                menu::show(&state, entries, place, pressed, window, cx);
            } else if let Some(click) = opens.click.as_ref().filter(|_| !left) {
                click(window, cx);
            }
        }
    };
    let face = face(is_seen, window)
        .role(Role::Button)
        .aria_label(label)
        .aria_disabled(disabled)
        .when(has_menu, |it| it.aria_expanded(is_open))
        // A press on a button does not move the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(spots.mark(id))
        .child(mark)
        .track_focus(&focus)
        .when(ring, |it| it.child(focus_ring(radius, p)))
        .when(!disabled, |it| {
            // The menu closes itself when the press is outside of it.
            it.when(!is_open, |it| match has_menu {
                true => menu::opens_menu(it, press),
                false => it.on_click(move |_, window, cx| press(false, window, cx)),
            })
        });
    div().child(face).children(list)
}
