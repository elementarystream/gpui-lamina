//! The header that GPUI draws, with the measures of the system's on macOS 26.

use super::buttons::{self, Buttons};
use super::{
    HEIGHT, Header, HeaderButton, HeaderSearch, HeaderTitle, Opens, TABS_HEIGHT, TITLE, Tabs,
};
use crate::capsule::{self, BUTTON, Face};
use crate::control::{self, focus_ring, glass, glass_shadow, window_drag};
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
    App, Bounds, ContentMask, Corners, Div, Focusable as _, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Point, Role,
    SharedString, StatefulInteractiveElement as _, Styled, Toggled, Window, canvas, deferred, div,
    point, px, size as area,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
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
/// The widest one that takes the room of others while it is used.
const SEARCH_USED: f32 = 240.;
/// Between the search field and the button for what it covers.
const MORE_GAP: f32 = 8.;

/// The name of the button that stands for those without room.
const MORE: &str = "header-more";

/// Where the buttons are, and which of them lost its panel to the press that
/// goes on: its click does not open the panel again.
#[derive(Clone, Default)]
pub(super) struct Spots {
    places: Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>,
    left: Rc<RefCell<Option<SharedString>>>,
    /// How wide some parts were when they were last there.
    widths: Rc<RefCell<HashMap<SharedString, f32>>>,
    /// The buttons that the one at the end stands for.
    behind: Rc<RefCell<HashSet<SharedString>>>,
}

impl Spots {
    fn width(&self, part: &str) -> Option<f32> {
        self.widths.borrow().get(part).copied()
    }

    /// Notes how wide the element around it is without its `words`, for the
    /// next frame.
    fn measure<P: Into<SharedString>>(&self, part: P, words: f32) -> impl IntoElement + use<P> {
        /// Parts of headers that were shown long ago go then.
        const MOST: usize = 200;
        let (widths, part) = (self.widths.clone(), part.into());
        canvas(
            move |bounds, window, _| {
                let width = f32::from(bounds.size.width) - words;
                let mut widths = widths.borrow_mut();
                if widths.len() > MOST {
                    widths.clear();
                }
                let old = widths.insert(part.clone(), width);
                if old.is_none_or(|it| (it - width).abs() > 0.1) {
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

    /// Where the button is, or the one that stands for it.
    pub fn of(&self, id: &SharedString) -> Option<Bounds<Pixels>> {
        let places = self.places.borrow();
        match self.behind.borrow().contains(id) {
            true => places.get(MORE).copied(),
            false => places.get(id).copied(),
        }
    }

    /// A press left the panel of `id`.
    pub fn leave(&self, id: &SharedString, pressed: Point<Pixels>) {
        let is_there = !self.behind.borrow().contains(id);
        let on_button = is_there && self.of(id).is_some_and(|it| it.contains(&pressed));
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

/// What the parts of a header are drawn with.
pub(super) struct Look<'a> {
    pub palette: &'a Palette,
    pub disabled: bool,
    marks: &'a Capsules,
}

impl Look<'_> {
    pub fn capsule(&self, window: &Window) -> Div {
        let capsule = glass(div(), self.palette, window).occlude();
        capsule.child(self.marks.mark())
    }
}

pub(super) fn bar(mut header: Header, spots: &Spots, window: &mut Window, cx: &mut App) -> Div {
    let p = palette(cx);
    let marks = Capsules::default();
    let disabled = header.disabled;
    let has_leading = !header.leading.is_empty();
    let own_buttons = Buttons::of(window, cx);
    let (left, right) = own_buttons.as_ref().map_or((0., 0.), Buttons::widths);
    let moves = moves_window(&own_buttons);
    let lights = cfg!(target_os = "macos") && !window.is_fullscreen() && own_buttons.is_none();
    let start = if lights { LIGHTS } else { EDGE };
    // The text of a title is in line, and not what lights under the pointer. At
    // the edge of the window that has to stay in it.
    let own = match lights || left > 0. || has_leading {
        true => TITLE_PADDING,
        false => 0.,
    };
    let begins = match &header.title {
        Some(title) if !title.centered => start + TITLE_PADDING - own,
        _ => start,
    };
    let search = header
        .search
        .take()
        .map(|it| slot(it, &header, begins, spots, window, cx));
    let after = search.as_ref().map(|it| it.width);
    let hidden = hidden(&mut header, begins, after, spots, window, cx);
    let ids = hidden.iter().flatten().map(|it| it.id.clone());
    *spots.behind.borrow_mut() = ids.collect();
    let is_full = !hidden.is_empty();
    // As the system, which centres a title only as long as all has room.
    let has_middle = header.middle.is_some();
    let is_centered =
        !is_full && !has_middle && header.title.as_ref().is_some_and(|it| it.centered);
    // What is in the middle is there of the window, and not of what its buttons
    // leave. So their room is a part of both sides then.
    let has_sides = is_centered || has_middle;
    let (before, after) = if has_sides { (left, right) } else { (0., 0.) };
    let row = div()
        .relative()
        .h(px(HEIGHT))
        .pl(px(left - before))
        .pr(px(right - after))
        .overflow_hidden()
        .flex()
        .items_center()
        .gap(px(APART))
        .whitespace_nowrap()
        .text_size(px(size::BASE))
        .text_color(p.text)
        // All that follows goes by what the buttons of the window leave.
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(left))
                .right(px(right))
                .child(spots.measure("bar", 0.)),
        );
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
    let look = Look {
        palette: &p,
        disabled,
        marks: &marks,
    };
    let middle = header.middle.map(|it| it.draw(&look, window, cx));
    let segments = header.segments.map(|it| it.draw(&look, window, cx));
    let title = header.title.map(|it| {
        title(it, disabled, spots, &p, window, cx).when(!is_centered, |it| {
            // There is a gap before it also without buttons.
            let is_first = has_middle && !has_leading;
            it.ml(px(-own - if has_leading || is_first { 0. } else { APART }))
                .mr(px(-TITLE_PADDING))
        })
    });
    let has_title = title.is_some();
    let has_groups = !header.groups.is_empty() || segments.is_some();
    let mut end = part().children(segments);
    for (number, group) in header.groups.into_iter().enumerate() {
        let (side, name) = (Side::Trailing(number), GroupWidth::of(&group, window, cx));
        let marks = (spots, &marks);
        let group = capsules(group, side, disabled, marks, &p, window, cx).relative();
        end = end.child(group.child(spots.measure(name.key, name.words)));
    }
    let mut last = div().flex().flex_none().gap(px(MORE_GAP));
    if is_full {
        let marks = (spots, &marks);
        last = last.child(more(hidden, disabled, marks, &p, window, cx));
    }
    let has_search = search.is_some();
    let search = search.map(|it| it.show(disabled, (spots, &marks), &p, window, cx));
    match is_full {
        true => last = last.children(search),
        false => end = end.children(search),
    }
    // Both sides of a title in the middle take the same room, as far as they
    // can.
    let side = |it: Div| match has_sides {
        true => div().flex().flex_1().flex_basis(px(0.)).child(it),
        false => it,
    };
    // A title goes with the start if something else is in the middle.
    let (beside, title) = match has_middle {
        true => (title, None),
        false => (None, title),
    };
    let row = row
        .child(side(
            div()
                .flex()
                .flex_none()
                // Without a title there is no gap before what comes next.
                .pl(px(match is_full && !has_leading && !has_title {
                    true => before + start - APART,
                    false => before + start,
                }))
                .when(has_leading, |it| {
                    it.child(leading.child(spots.measure("leading", 0.)))
                })
                .when_some(beside, |it, title| it.gap(px(APART)).child(title)),
        ))
        .children(title)
        .children(middle)
        // Without groups there is no gap for them, either.
        .when(has_groups || !is_full, |it| {
            let end = div()
                .flex()
                .flex_none()
                .when(!is_full, |it| it.pr(px(EDGE + after)))
                .when(has_groups || has_search, |it| it.child(end));
            // Beside what has no room, the rest stays near the title.
            let apart = !is_centered && !is_full;
            match has_middle && is_full {
                true => it.child(end),
                false => it.child(side(end).justify_end().when(apart, |it| it.ml_auto())),
            }
        })
        .when(is_full, |it| {
            let last = last.ml_auto().mr(px(EDGE + after));
            it.child(if has_middle { side(last) } else { last })
        });
    let bar = div().relative().child(row);
    let bar = match own_buttons {
        Some(it) => bar.children(it.draw(HEIGHT, window, cx)),
        None => bar,
    };
    let bar = bar.child(marks.shadows_below(&p));
    if moves {
        window_drag(bar, window, cx)
    } else {
        bar
    }
}

/// Whether the header moves the window: where it is in place of a title bar.
fn moves_window(buttons: &Option<Buttons>) -> bool {
    cfg!(target_os = "macos") || buttons.is_some()
}

/// What the width of a group goes by: what is in it, and apart from that how
/// wide its words are. So one that has no room can change its words.
struct GroupWidth {
    key: SharedString,
    words: f32,
    /// How wide the rest is about, until it was measured.
    rest: f32,
}

impl GroupWidth {
    fn of(group: &[HeaderButton], window: &Window, cx: &App) -> Self {
        let mut key = String::from("group");
        let (mut words, mut rest) = (0., 2.);
        for it in group {
            let has_menu = it.opens.menu.is_some();
            let has_icon = it.icon.is_some() || it.ring.is_some();
            let _ = write!(key, " {}:{}{has_menu}{has_icon}", it.id, it.worded);
            rest += BUTTON + if has_menu { 14. } else { capsule::GAP };
            if it.worded {
                let text = it.room.as_ref().filter(|_| !has_menu).unwrap_or(&it.label);
                let width = control::text_width(text, size::BASE, FontWeight::NORMAL, window, cx);
                words += f32::from(width).ceil();
            }
        }
        Self {
            key: key.into(),
            words,
            rest,
        }
    }

    fn width(&self, spots: &Spots) -> f32 {
        spots.width(&self.key).unwrap_or(self.rest) + self.words
    }
}

/// Those of all that comes after the title.
fn widths(header: &Header, spots: &Spots, window: &Window, cx: &App) -> Vec<f32> {
    let group = |it: &Vec<HeaderButton>| GroupWidth::of(it, window, cx).width(spots);
    let segments = header.all_segments().map(|it| it.width(window, cx));
    segments.chain(header.groups.iter().map(group)).collect()
}

/// Where the title begins.
fn before_title(header: &Header, start: f32, spots: &Spots) -> f32 {
    let is_centered = header.title.as_ref().is_some_and(|it| it.centered);
    match header.leading.is_empty() {
        true if is_centered => start + APART,
        true => start,
        false => start + spots.width("leading").unwrap_or(BUTTON) + APART,
    }
}

/// Takes the segments and groups that have no room beside the title out of
/// `header`, from the last one on. As in a toolbar of the system, the title goes after them.
/// `search` is how wide the search field is.
fn hidden(
    header: &mut Header,
    start: f32,
    search: Option<f32>,
    spots: &Spots,
    window: &Window,
    cx: &App,
) -> Vec<Vec<HeaderButton>> {
    let whole = spots.width("bar");
    let whole = whole.unwrap_or_else(|| window.viewport_size().width.into());
    let leading = before_title(header, start, spots);
    let title = header.title.as_ref();
    let title = title.map_or(0., |it| title_width(it, window, cx) + APART);
    let widths = widths(header, spots, window, cx);
    let room = whole - leading - title - EDGE - search.map_or(0., |it| it + APART);
    // The button for the others is nearer to the field than they are.
    let more = control::GLASS - search.map_or(0., |_| APART - MORE_GAP);
    let fits = fitting(&widths, room, more);
    let segments = header.all_segments().count();
    let mut hidden = header.groups.split_off(fits.saturating_sub(segments));
    for number in (fits..segments).rev() {
        let last = match number {
            0 => header.middle.take().or_else(|| header.segments.take()),
            _ => header.segments.take(),
        };
        hidden.splice(0..0, last.map(|it| vec![it.into_menu()]));
    }
    // Then the title has to go, too. What it opens stays.
    let is_narrow = match hidden.is_empty() {
        // It has a gap after it that nothing needs.
        true => widths.is_empty() && search.is_some() && room < -1.,
        false => room < more - 1.,
    };
    if is_narrow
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
/// the others needs some, too, which is `more`.
fn fitting(widths: &[f32], room: f32, more: f32) -> usize {
    let all: f32 = widths.iter().map(|it| it + APART).sum();
    // The last one has no gap after it, and widths are not exact.
    if all - APART <= room + 1. {
        return widths.len();
    }
    let mut left = room - more;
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
    let leading = before_title(header, start, spots);
    let groups = widths(header, spots, window, cx);
    let has_groups = !groups.is_empty();
    let groups: f32 = groups.iter().map(|it| it + APART).sum();
    let title = header.title.as_ref();
    let title_width = title.map_or(0., |it| title_width(it, window, cx) + APART);
    let free = match title.is_some_and(|it| it.centered) {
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
            let has_more = has_groups || title.is_some_and(|it| !it.opens.is_none());
            let more = if has_more {
                control::GLASS + MORE_GAP
            } else {
                0.
            };
            (whole - leading - more - EDGE).clamp(control::GLASS, SEARCH_USED)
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
    Slot {
        search,
        width,
        unfolded,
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
            .occlude()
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
        ..Opens::default()
    };
    let id = SharedString::from(MORE);
    let button = pressable(
        |is_open, window| face.show(MORE.into(), is_open, p, window),
        id,
        label,
        opens,
        (disabled, None),
        spots,
        p,
        window,
        cx,
    );
    let capsule = glass(div(), p, window).occlude();
    capsule.child(marks.mark()).child(button)
}

/// How wide the title is with its whole text.
fn weight(title: &HeaderTitle) -> FontWeight {
    match title.bold {
        true => FontWeight::BOLD,
        false => FontWeight::SEMIBOLD,
    }
}

fn title_width(title: &HeaderTitle, window: &Window, cx: &App) -> f32 {
    let name = control::text_width(&title.name, size::BASE, weight(title), window, cx);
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
    let own_buttons = Buttons::of(window, cx);
    let moves = moves_window(&own_buttons);
    let bar = match own_buttons {
        Some(it) => bar.children(it.draw(buttons::OVER_TABS, window, cx)),
        None => bar,
    };
    if moves {
        window_drag(bar, window, cx)
    } else {
        bar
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
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(!disabled, |it| {
            it.on_click(move |_, window, cx| act(window, cx))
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
            glass(div(), p, window)
                .occlude()
                .gap(px(capsule::GAP))
                .map(|it| match side {
                    _ if room == 0. => it,
                    Side::Leading(_) => it.pr(px(1. + room)),
                    Side::Trailing(_) | Side::Search => it.pl(px(1. + room)),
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
        .font_weight(weight(&title))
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
    let shown = opens.shown;
    let mark = state.read(cx).mark();
    let press = {
        let (id, spots) = (id.clone(), spots.clone());
        move |pressed: bool, window: &mut Window, cx: &mut App| {
            let left = spots.was_left(&id);
            if let Some(entries) = &opens.menu {
                let button = state.read(cx).button();
                let place = match id == TITLE {
                    true => {
                        let at = button.bottom_left() + point(px(TITLE_PADDING), px(-1.));
                        Place::Corner(at, Some(button.top()))
                    }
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
        .when_some(shown, |it, shown| it.aria_expanded(shown))
        .when_some(pressed.filter(|_| !has_menu), |it, on| {
            it.aria_toggled(if on { Toggled::True } else { Toggled::False })
        })
        // A press on a button does not move the window.
        .occlude()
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
        use control::GLASS;
        let groups = [36., 70., 36.];
        assert_eq!(fitting(&groups, 174., GLASS), 3);
        // The button for the last one has its room.
        assert_eq!(fitting(&groups, 172., GLASS), 1);
        assert_eq!(fitting(&groups, 174. + 0.5 - 1., GLASS), 3);
        assert_eq!(fitting(&groups, 88., GLASS), 1);
        assert_eq!(fitting(&groups, 80., GLASS), 0);
        assert_eq!(fitting(&[], 10., GLASS), 0);
    }
}
