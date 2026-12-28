//! The header that GPUI draws, with the measures of the system's on macOS 26.

use super::{
    HEIGHT, Header, HeaderButton, HeaderSearch, HeaderTitle, OVER_SHEETS, Opens, TABS_HEIGHT,
    TITLE, Tabs,
};
use crate::capsule::{self, BUTTON, Face};
use crate::control::{self, focus_ring, glass, glass_shadow};
use crate::icons::{self, Icon, Spot};
use crate::menu::{Menu, Place};
use crate::motion::{room_left, unfolded};
use crate::search::SearchField;
use crate::text::Found;
use crate::theme::{palette, size};
use crate::words::words;
use crate::{Entry, Glyph, Palette, StatusDot, menu};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ContentMask, Corners, Div, Focusable as _, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Point, Role,
    SharedString, StatefulInteractiveElement as _, Styled, Toggled, Window, canvas, deferred, div,
    point, px, size as area,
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
/// The widest title, as that of the system.
const TITLE_WIDTH: f32 = 320.;
const TITLE_RADIUS: f32 = 8.;
const TITLE_PADDING: f32 = 8.;
/// Between the parts of the header.
const APART: f32 = 16.;
/// How wide the search field is at least and at most. With less room a button
/// stands for it.
const SEARCH: (f32, f32) = (160., 325.);
/// Between the search field and the button for what it covers.
const MORE_GAP: f32 = 8.;

/// Where the buttons are, and which of them lost its panel to the press that
/// goes on: its click does not open the panel again.
#[derive(Clone, Default)]
pub(super) struct Spots {
    places: Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>,
    left: Rc<RefCell<Option<SharedString>>>,
    /// How wide some parts were when they were last there.
    widths: Rc<RefCell<HashMap<SharedString, f32>>>,
}

impl Spots {
    fn width(&self, part: &str) -> Option<f32> {
        self.widths.borrow().get(part).copied()
    }

    /// Notes how wide the element around it is, for the next frame.
    fn measure<P: Into<SharedString>>(&self, part: P) -> impl IntoElement + use<P> {
        let (widths, part) = (self.widths.clone(), part.into());
        canvas(
            move |bounds, window, _| {
                let width = f32::from(bounds.size.width);
                if widths.borrow_mut().insert(part.clone(), width) != Some(width) {
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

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

pub(super) fn bar(mut header: Header, spots: &Spots, window: &mut Window, cx: &mut App) -> Div {
    let p = palette(cx);
    let marks = Capsules::default();
    let mac = cfg!(target_os = "macos");
    let disabled = header.disabled;
    let has_leading = !header.leading.is_empty();
    let lights = mac && !window.is_fullscreen();
    let start = if lights { LIGHTS } else { EDGE };
    let hidden = match header.search {
        Some(_) => Vec::new(),
        None => hidden(&mut header, start, spots, window, cx),
    };
    let is_full = !hidden.is_empty();
    // As the system, which centres a title only as long as all has room.
    let is_centered = !is_full && header.title.as_ref().is_some_and(|it| it.centered);
    let search = header
        .search
        .take()
        .map(|it| slot(it, &header, start, spots, window, cx));
    if let Some(slot) = &search {
        header.title = header.title.filter(|_| slot.has_title);
    }
    let mut row = div()
        .relative()
        .h(px(HEIGHT))
        .overflow_hidden()
        .flex()
        .items_center()
        .gap(px(APART))
        .whitespace_nowrap()
        .text_size(px(size::BASE))
        .text_color(p.text)
        .child(spots.measure("bar"));
    if mac {
        row = move_window(row);
    }
    let part = || {
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(APART))
    };
    let mut leading = part();
    for (number, group) in header.leading.into_iter().enumerate() {
        let side = Side::Leading(number);
        let marks = (spots, &marks);
        leading = leading.child(capsules(group, side, disabled, marks, &p, window, cx));
    }
    let title = header.title.map(|it| {
        title(it, disabled, spots, &p, window, cx)
            // Its text is in line, and not what lights under the pointer.
            .when(!is_centered, |it| {
                let own = if lights || has_leading {
                    TITLE_PADDING
                } else {
                    0.
                };
                // There is a gap before it also without buttons.
                it.ml(px(-own - if has_leading { 0. } else { APART }))
                    .mr(px(-TITLE_PADDING))
            })
    });
    let has_groups = !header.groups.is_empty();
    let mut end = part();
    match &search {
        Some(slot) if !slot.has_groups => {
            end = end.child(more(
                header.groups,
                disabled,
                (spots, &marks),
                &p,
                window,
                cx,
            ));
        }
        _ => {
            let mut groups = part();
            for (number, group) in header.groups.into_iter().enumerate() {
                let side = Side::Trailing(number);
                let marks = (spots, &marks);
                let group = capsules(group, side, disabled, marks, &p, window, cx);
                groups = groups.child(group.relative().child(spots.measure(group_name(number))));
            }
            if has_groups {
                end = end.child(groups.child(spots.measure("groups")));
            }
        }
    }
    let more = is_full.then(|| {
        let marks = (spots, &marks);
        more(hidden, disabled, marks, &p, window, cx)
    });
    let has_search = search.is_some();
    if let Some(slot) = search {
        end = end
            .gap(px(if slot.has_groups { APART } else { MORE_GAP }))
            .child(slot.show(disabled, (spots, &marks), &p, window, cx));
    }
    // Both sides of a title in the middle take the same room, as far as they
    // can.
    let side = |it: Div| match is_centered {
        true => div().flex().flex_1().flex_basis(px(0.)).child(it),
        false => it,
    };
    let row = row
        .child(side(
            div()
                .flex()
                .flex_none()
                .pl(px(start))
                .when(has_leading, |it| {
                    it.child(leading.child(spots.measure("leading")))
                }),
        ))
        .children(title)
        .child(
            side(
                div()
                    .flex()
                    .flex_none()
                    .when(!is_full, |it| it.pr(px(EDGE)))
                    .when(has_groups || has_search, |it| it.child(end)),
            )
            .justify_end()
            // Beside what has no room, the rest stays near the title.
            .when(!is_centered && !is_full, |it| it.ml_auto()),
        )
        .children(more.map(|it| it.flex_none().ml_auto().mr(px(EDGE))));
    div().relative().child(row).child(marks.shadows_below(&p))
}

fn group_name(number: usize) -> SharedString {
    format!("group-{number}").into()
}

/// Takes the groups that have no room beside the title out of `header`, from the
/// last one on. As in a toolbar of the system, the title goes before them.
fn hidden(
    header: &mut Header,
    start: f32,
    spots: &Spots,
    window: &Window,
    cx: &App,
) -> Vec<Vec<HeaderButton>> {
    let whole = spots.width("bar");
    let whole = whole.unwrap_or_else(|| window.viewport_size().width.into());
    let leading = match header.leading.is_empty() {
        true => start,
        false => start + spots.width("leading").unwrap_or(BUTTON) + APART,
    };
    let title = header.title.as_ref();
    let title = title.map_or(0., |it| title_width(it, window, cx) + APART);
    let widths: Vec<_> = (0..header.groups.len())
        .map(|it| spots.width(&group_name(it)).unwrap_or(BUTTON))
        .collect();
    let room = whole - leading - title - EDGE;
    let mut hidden = header.groups.split_off(fitting(&widths, room));
    // Then the title has to go, too. What it opens stays.
    if !hidden.is_empty()
        && room < control::GLASS - 1.
        && let Some(title) = header.title.take()
        && !title.opens.is_none()
    {
        let mut button = HeaderButton::text(TITLE, title.name);
        button.opens = title.opens;
        hidden.insert(0, vec![button]);
    }
    hidden
}

/// How many groups of these `widths` have room. If not all have, the button for
/// the others needs some, too.
fn fitting(widths: &[f32], room: f32) -> usize {
    let all: f32 = widths.iter().map(|it| it + APART).sum();
    // The last one has no gap after it, and widths are not exact.
    if all - APART <= room + 1. {
        return widths.len();
    }
    let mut left = room - control::GLASS;
    let fits = widths.iter().take_while(|it| {
        left -= **it + APART;
        left >= -1.
    });
    fits.count()
}

/// Whether the search field was open, and since when it opens or closes.
#[derive(Default)]
struct Fold {
    is_open: Option<bool>,
    /// The width that it had then.
    moves: Option<(f32, Instant)>,
    width: f32,
    /// How wide the header was.
    whole: f32,
}

/// The place of the search field, or of the button for it.
struct Slot {
    search: HeaderSearch,
    width: f32,
    /// How much of the field is to be seen, and not of the button.
    unfolded: f32,
    /// Whether the title and the groups have room beside it.
    has_title: bool,
    has_groups: bool,
}

fn slot(
    search: HeaderSearch,
    header: &Header,
    start: f32,
    spots: &Spots,
    window: &mut Window,
    cx: &mut App,
) -> Slot {
    let whole = spots.width("bar");
    let whole = whole.unwrap_or_else(|| window.viewport_size().width.into());
    let with_gap = |it: f32| if it > 0. { it + APART } else { 0. };
    let part = |is_there: bool, name| match is_there {
        true => with_gap(spots.width(name).unwrap_or(BUTTON)),
        false => 0.,
    };
    let leading = start + part(!header.leading.is_empty(), "leading");
    let groups = part(!header.groups.is_empty(), "groups");
    let title = header.title.as_ref();
    let title_width = title.map_or(0., |it| with_gap(title_width(it, window, cx)));
    let free = match header.title.as_ref().is_some_and(|it| it.centered) {
        true => (whole - title_width) / 2. - APART / 2.,
        false => whole - leading - title_width,
    };
    let free = free - groups - EDGE;
    // While it has something to show, it takes the room of the others.
    let is_used = search.input.focus_handle(cx).is_focused(window)
        || !search.input.read(cx).value().is_empty();
    let (least, most) = SEARCH;
    let is_open = free >= least || is_used;
    let to = match (is_open, free >= least) {
        (false, _) => control::GLASS,
        (true, true) => free.min(most),
        (true, false) => {
            let more = if groups > 0. {
                control::GLASS + MORE_GAP
            } else {
                0.
            };
            (whole - leading - more - EDGE).clamp(control::GLASS, most)
        }
    };
    let id = format!("header-search-{}", search.input.entity_id());
    let fold = window.use_keyed_state(SharedString::from(id), cx, |_, _| Fold::default());
    let is_still = cx.reduce_motion();
    let (width, unfolded, moves) = fold.update(cx, |fold, _| {
        let turned = fold.is_open.replace(is_open);
        // As in a toolbar of the system, it is at once what the window has room
        // for while that gets another size.
        let is_resized = std::mem::replace(&mut fold.whole, whole) != whole;
        if is_resized {
            fold.moves = None;
        } else if turned.is_some_and(|it| it != is_open) {
            fold.moves = Some((fold.width, Instant::now()));
        }
        let done = fold
            .moves
            .filter(|_| !is_still)
            .map_or(1., |(_, since)| unfolded(since.elapsed()));
        if done >= 1. || is_still {
            fold.moves = None;
        }
        let from = fold.moves.map_or(to, |(from, _)| from);
        fold.width = from + (to - from) * done;
        let shown = if is_open { done } else { 1. - done };
        (fold.width, shown, fold.moves.is_some())
    });
    if moves {
        window.request_animation_frame();
    }
    let left = whole - leading - width - EDGE;
    Slot {
        search,
        width,
        unfolded,
        has_title: title.is_some_and(|it| it.centered) || left - groups >= title_width - 1.,
        has_groups: groups == 0. || left >= groups - 1.,
    }
}

impl Slot {
    fn show(
        self,
        disabled: bool,
        (spots, marks): (&Spots, &Capsules),
        p: &Palette,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let input = self.search.input.clone();
        let glass_icon = Glyph::from(Icon::Search);
        if self.unfolded <= 0. {
            let click = move |window: &mut Window, cx: &mut App| {
                input.update(cx, |input, cx| input.focus(window, cx));
            };
            let it = HeaderButton::new("header-search", glass_icon, self.search.label)
                .on_click(click)
                .disabled(disabled);
            return capsules(
                vec![it],
                Side::Search,
                disabled,
                (spots, marks),
                p,
                window,
                cx,
            );
        }
        // The one goes in the first half of the way, and the other comes then.
        let old = (1. - 2. * self.unfolded).max(0.);
        let new = (2. * self.unfolded - 0.6).clamp(0., 1.);
        let ink = control::glass_ink(disabled, p, window);
        let field = SearchField::new(&input, self.search.label)
            .in_bar()
            .disabled(disabled)
            .faded(new)
            .width(self.width);
        div()
            .relative()
            .flex_none()
            .child(marks.mark())
            .child(field)
            .when(old > 0., |it| {
                let icon = icons::mark(glass_icon, Spot::Bar, ink, window).element;
                let icon = div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .size(px(control::GLASS))
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(old)
                    .child(icon);
                it.child(icon)
            })
    }
}

/// The button for the groups that have no room beside the search field.
fn more(
    groups: Vec<Vec<HeaderButton>>,
    disabled: bool,
    (spots, marks): (&Spots, &Capsules),
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let is_over = disabled && groups.iter().flatten().any(|it| it.over_sheets);
    let mut entries = Vec::new();
    for group in groups {
        if !entries.is_empty() {
            entries.push(Entry::separator());
        }
        entries.extend(group.into_iter().map(|it| {
            let off = it.is_off(disabled);
            let entry = match (it.opens.menu, it.opens.click) {
                (Some(menu), _) => Entry::submenu(it.label, (*menu).clone()),
                (None, Some(click)) => Entry::new(it.label, move |window, cx| click(window, cx))
                    .checked(it.pressed == Some(true)),
                (None, None) => Entry::new(it.label, |_, _| {}).disabled(true),
            };
            if off { entry.disabled(true) } else { entry }
        }));
    }
    let disabled = disabled && !is_over;
    let label = words(cx).more;
    let face = Face {
        icon: Some(Glyph::from(Icon::ChevronsRight).symbol("chevron.right.2")),
        label: label.clone(),
        is_lone: true,
        disabled,
        ..Face::default()
    };
    let opens = Opens {
        menu: Some(Rc::new(entries)),
        click: None,
    };
    let id = SharedString::from("header-more");
    let button = pressable(
        |is_open, window| face.show("header-more".into(), is_open, p, window),
        id,
        label,
        opens,
        (disabled, None),
        spots,
        p,
        window,
        cx,
    );
    let capsule = glass(div(), p, window).child(button);
    div().flex_none().child(match is_over {
        true => over_sheets(capsule),
        false => capsule.child(marks.mark()).into_any_element(),
    })
}

/// Draws a capsule over the veil of a sheet, with its whole shadow.
fn over_sheets(capsule: Div) -> AnyElement {
    deferred(capsule)
        .with_priority(OVER_SHEETS)
        .into_any_element()
}

/// How wide the title is with its whole text.
fn title_width(title: &HeaderTitle, window: &Window, cx: &App) -> f32 {
    let name = control::text_width(&title.name, size::BASE, FontWeight::SEMIBOLD, window, cx);
    let normal = FontWeight::NORMAL;
    let status = control::text_width(&title.status, size::CAPTION, normal, window, cx);
    // The dot and the arrow with the room beside them.
    let status = f32::from(status) + if title.dot.is_some() { 10. } else { 0. };
    let arrow = if title.opens.is_none() { 0. } else { 15. };
    (f32::from(name).max(status) + arrow).min(TITLE_WIDTH)
}

/// The name of a preferences window over its pages.
pub(super) fn tabs(header: &Header, tabs: Tabs, window: &mut Window, cx: &mut App) -> Div {
    /// From the top of the window to the name, and to the tabs.
    const NAME: f32 = 7.;
    const TOP: f32 = 32.;
    let p = palette(cx);
    let is_active = window.is_window_active();
    let quiet = match is_active {
        true => p.overlay(0.651, 0.533),
        false => p.overlay(0.278, 0.27),
    };
    let name = div()
        .absolute()
        .top(px(NAME))
        .w_full()
        .text_center()
        .text_size(px(size::BASE))
        .line_height(px(16.))
        .font_weight(FontWeight::BOLD)
        .text_color(quiet)
        .child(header.name_over(&tabs));
    let count = tabs.all.len();
    let all: Vec<_> = tabs
        .all
        .iter()
        .enumerate()
        .map(|(number, it)| {
            tab(it, &tabs, header.disabled, &p, window, cx)
                .aria_position_in_set(number + 1)
                .aria_size_of_set(count)
        })
        .collect();
    let row = div()
        .id("header-tabs")
        .test_support()
        .role(Role::TabList)
        .when_some(header.tabs_label.clone(), |it, label| it.aria_label(label))
        .absolute()
        .top(px(TOP))
        .w_full()
        .flex()
        .justify_center()
        .gap(px(1.))
        .children(all);
    let bar = div()
        .relative()
        .h(px(TABS_HEIGHT))
        .whitespace_nowrap()
        .child(name)
        .child(row);
    match cfg!(target_os = "macos") {
        true => move_window(bar),
        false => bar,
    }
}

fn tab(
    tab: &super::HeaderTab,
    tabs: &Tabs,
    disabled: bool,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Found {
    const RADIUS: f32 = 8.;
    let is_chosen = tab.id == tabs.chosen;
    let (icon, label) = match (window.is_window_active(), is_chosen) {
        _ if disabled => (p.text_disabled, p.text_disabled),
        (true, true) => (p.accent, p.accent),
        (true, false) => (p.overlay(0.557, 0.533), p.overlay(0.565, 0.5)),
        (false, true) => (p.overlay(0.55, 0.548), p.overlay(0.55, 0.5)),
        (false, false) => (p.overlay(0.5, 0.533), p.overlay(0.25, 0.25)),
    };
    let id = SharedString::from(format!("header-tab-{}", tab.id));
    let (focus, ring) = control::focus(id.clone(), !disabled, window, cx);
    let act = tabs.act(&tab.id);
    let mark = icons::mark(tab.icon.clone(), Spot::Tab, icon, window).element;
    div()
        .id(id)
        .test_support()
        .role(Role::Tab)
        .aria_label(tab.label.clone())
        .aria_selected(is_chosen)
        .aria_disabled(disabled)
        .relative()
        .flex_none()
        .min_w(px(55.))
        .h(px(48.))
        .px(px(6.25))
        .flex()
        .flex_col()
        .items_center()
        .when(is_chosen, |it| control::glass_plate(it, RADIUS, p, window))
        // The middle of the icon is 16 points below the upper edge.
        .child(
            div()
                .h(px(29.))
                .pt(px(3.))
                .flex()
                .items_center()
                .child(mark),
        )
        .child(
            div()
                .text_size(px(size::CAPTION))
                .line_height(px(14.))
                .text_color(label)
                .child(tab.label.clone()),
        )
        .track_focus(&focus)
        .when(ring, |it| it.child(focus_ring(RADIUS, p)))
        // A press on a tab does not move the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(!disabled, |it| {
            it.on_click(move |_, window, cx| act(window, cx))
        })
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
    Search,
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
    let is_still = cx.reduce_motion();
    let gone = count.update(cx, |count, _| {
        let went = count.buttons.saturating_sub(buttons) as f32;
        if went > 0. && !is_still {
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
            let is_over = disabled && part.iter().any(|it| it.over_sheets);
            let (name, group) = match side {
                Side::Leading(group) => ("leading", group),
                Side::Trailing(group) => ("trailing", group),
                Side::Search => ("search", 0),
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
            let capsule = glass(div(), p, window)
                .gap(px(capsule::GAP))
                .map(|it| match side {
                    _ if room == 0. => it,
                    Side::Leading(_) => it.pr(px(1. + room)),
                    Side::Trailing(_) | Side::Search => it.pl(px(1. + room)),
                })
                .children(part);
            match is_over {
                true => over_sheets(capsule),
                false => capsule.child(marks.mark()).into_any_element(),
            }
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
    let disabled = button.is_off(disabled);
    let room = button.room.filter(|_| button.opens.menu.is_none());
    let room = room.map(|it| {
        let width = control::text_width(&it, size::BASE, FontWeight::NORMAL, window, cx);
        width.ceil()
    });
    let face = Face {
        icon: button.icon,
        pressed: button.pressed.filter(|_| button.opens.menu.is_none()),
        label: button.label.clone(),
        tip: button.tip,
        worded: button.worded,
        room,
        has_menu: button.opens.menu.is_some(),
        badge: button.badge,
        marked: button.marked,
        ring: button.ring,
        in_header: true,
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
        (disabled, button.pressed),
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
    let is_active = window.is_window_active();
    let quiet = match is_active {
        true => p.overlay(0.5, 0.55),
        false => p.overlay(0.278, 0.27),
    };
    let ink = if is_active { p.control_text } else { quiet };
    let dot = |it: Hsla| if is_active { it } else { it.opacity(0.5) };
    // Some fonts are taller than a line, so what is cut off begins outside of it.
    let name = div()
        .overflow_hidden()
        .text_ellipsis()
        .py(px(ROOM))
        .my(px(-ROOM))
        .text_size(px(size::BASE))
        .line_height(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink)
        .child(title.name.clone());
    let status = div()
        .flex()
        .items_center()
        .gap(px(3.5))
        .text_size(px(size::CAPTION))
        .line_height(px(14.))
        .text_color(quiet)
        .children(
            title
                .dot
                .map(|it| StatusDot::new(dot(it)).hollow(title.hollow)),
        )
        .child(title.status.clone());
    let face = div()
        .id(TITLE)
        .test_support()
        .relative()
        .min_w(px(0.))
        .max_w(px(TITLE_WIDTH + 2. * TITLE_PADDING))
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
                .when(title.centered, |it| it.items_center())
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
        (disabled, None),
        spots,
        p,
        window,
        cx,
    )
    .min_w(px(0.))
}

/// Gives a button of the header its menu or its action.
fn pressable(
    face: impl FnOnce(bool, &Window) -> Found,
    id: SharedString,
    label: SharedString,
    opens: Opens,
    (disabled, pressed): (bool, Option<bool>),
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
        .when_some(pressed.filter(|_| !has_menu), |it, on| {
            it.aria_toggled(if on { Toggled::True } else { Toggled::False })
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_without_room_go_from_the_last_one_on() {
        // With the gaps, 36 + 16 + 70 + 16 + 36.
        let groups = [36., 70., 36.];
        assert_eq!(fitting(&groups, 174.), 3);
        // The button for the last one has its room.
        assert_eq!(fitting(&groups, 172.), 1);
        assert_eq!(fitting(&groups, 174. + 0.5 - 1.), 3);
        assert_eq!(fitting(&groups, 88.), 1);
        assert_eq!(fitting(&groups, 80.), 0);
        assert_eq!(fitting(&[], 10.), 0);
    }
}
