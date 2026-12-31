//! A table as AppKit draws it: a header that sorts, rows of which one or more
//! can be chosen, and a bar beside what scrolls.

use crate::around::{self, Around, Within};
use crate::icons::{self, Spot};
use crate::theme::{Palette, palette, size};
use crate::{Glyph, MenuHandle, Selection, control, menu, scroll};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, ContentMask, CursorStyle, Div, ElementId, FocusHandle,
    FontWeight, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, MouseButton,
    MouseDownEvent, ParentElement, Pixels, RenderOnce, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, Window, canvas,
    deferred, div, fill, point, px, size as area, uniform_list,
};
use std::cell::Cell as Shared;
use std::ops::Range;
use std::rc::Rc;

mod press;

use press::{Follow, Goes, How, Presses};

/// How high the titles are, for what an app draws over the rows alone.
pub const HEADER: f32 = 28.;
const ROW: f32 = 24.;
/// The least that a row can be high.
const LOW: f32 = 16.;
const TOTAL: f32 = 26.;
const RADIUS: f32 = 8.;
/// Beside the rows, and above the first and below the last.
const INSET: f32 = 10.;
const ABOVE: f32 = 5.;
/// Inside of a cell.
const LEFT: f32 = 8.;
/// The same after the line to the column before.
const LEFT_NEXT: f32 = 10.;
const RIGHT: f32 = 10.5;
/// From the edge of a column to the mark of its order.
const MARK: f32 = 8.;
/// The room of an icon, and that after it and between what else is in a cell.
const ICON: f32 = 18.;
const GAP: f32 = 6.;
/// The line between two chosen rows ends before their edges.
const RULE: f32 = 6.;
/// The line round the rows that a menu is about.
const OUTLINE: f32 = 2.;
/// The room that a column takes which has no width.
const LEAST: f32 = 60.;
/// Before and after the line between two columns, where a press takes it.
const BEFORE_EDGE: f32 = 4.;
const AFTER_EDGE: f32 = 1.;
/// A column has at least the room for the mark of its order.
const NARROW: f32 = 36.;

/// Where a row of a [`Table`] is in the window, for example for
/// [`crate::MenuHandle::open_for_row`]. The handle is that of
/// [`Table::track_scroll`]. None before the table was drawn, and beyond its last
/// row. A row that is scrolled away is above or below the table.
///
/// It has the width of its ground when that is chosen.
pub fn row_bounds(scroll: &UniformListScrollHandle, row: usize) -> Option<Bounds<Pixels>> {
    let base = scroll.0.borrow().base_handle.clone();
    let mut bounds = base.bounds_for_item(row)?;
    bounds.origin.y += base.offset().y;
    bounds.origin.x += px(INSET);
    bounds.size.width -= px(2. * INSET);
    Some(bounds)
}

/// The rows of a [`Table`] that are seen, also those of which only a part is, as
/// they were drawn last. The handle is that of [`Table::track_scroll`].
pub fn rows_in_view(scroll: &UniformListScrollHandle) -> Range<usize> {
    let base = scroll.0.borrow().base_handle.clone();
    let Some(first) = base.bounds_for_item(0).filter(|it| it.size.height > px(0.)) else {
        return 0..0;
    };
    let (view, top) = (base.bounds(), first.top() + base.offset().y);
    let at = |y: Pixels| f32::from(y - top) / f32::from(first.size.height);
    // One that only touches an edge is not seen.
    let from = (at(view.top()) + 0.001).floor().max(0.) as usize;
    let to = (at(view.bottom()) - 0.001).ceil().max(0.) as usize;
    let is_row = |row: &usize| base.bounds_for_item(*row).is_some();
    from..(from..to).rev().find(is_row).map_or(from, |last| last + 1)
}

/// The order of the rows by one column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// The least first, as names from A to Z.
    Up,
    /// The most first.
    Down,
}

impl Order {
    fn turned(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Down => Self::Up,
        }
    }
}

/// A column of a [`Table`].
#[derive(Clone)]
pub struct Column {
    title: SharedString,
    spoken: Option<SharedString>,
    width: Option<f32>,
    is_number: bool,
    sorts: Option<Order>,
}

impl Column {
    /// Without a [`Self::width`] it takes the room that the others leave.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            spoken: None,
            width: None,
            is_number: false,
            sorts: None,
        }
    }

    /// Its width in points, with about 20 that are beside the text.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width.max(NARROW));
        self
    }

    /// For numbers: at the right, with digits of the same width.
    pub fn numbers(mut self) -> Self {
        self.is_number = true;
        self
    }

    /// Lets a click on the title sort by it, the first time in that `order`.
    pub fn sorts(mut self, order: Order) -> Self {
        self.sorts = Some(order);
        self
    }

    /// What a screen reader says in place of the title, for example with the order
    /// of the rows after it: the toolkit has no other way to tell that.
    pub fn spoken(mut self, text: impl Into<SharedString>) -> Self {
        self.spoken = Some(text.into());
        self
    }

    /// Beside what is in a cell that begins with the column of that number.
    fn beside(at: usize) -> f32 {
        if at == 0 { LEFT } else { LEFT_NEXT }
    }

    /// Whether a cell of these columns is a number. One over more of them is a
    /// text.
    fn are_numbers(columns: &[Self]) -> bool {
        matches!(columns, [one] if one.is_number)
    }

    /// An element as wide as these columns, of which the first has that number.
    fn room(columns: &[Self], at: usize) -> Div {
        let room = div().h_full().flex().items_center();
        let room = room.pl(px(Self::beside(at))).pr(px(RIGHT));
        let is_number = Self::are_numbers(columns);
        let room = room.when(is_number, |it| it.justify_end());
        let fixed: f32 = columns.iter().filter_map(|it| it.width).sum();
        let least: f32 = columns.iter().map(Self::least).sum();
        // As the columns do, it begins with the room beside its contents, and
        // takes as many parts of what is left as there are columns without a
        // width.
        let free = (at..).zip(columns).filter(|it| it.1.width.is_none());
        let beside: Vec<_> = free.map(|it| Self::beside(it.0) + RIGHT).collect();
        match beside.len() {
            0 => room.flex_none().w(px(fixed)),
            1 if columns.len() == 1 => room.flex_1().min_w(px(least)),
            parts => {
                let mut room = room
                    .flex_basis(px(fixed + beside.iter().sum::<f32>()))
                    .min_w(px(least));
                room.style().flex_grow = Some(parts as f32);
                room.style().flex_shrink = Some(1.);
                room
            }
        }
    }

    fn least(&self) -> f32 {
        self.width.unwrap_or(LEAST)
    }
}

/// What is in one cell of a [`Table`]: an icon, a text, and after it what the app
/// adds as children, for example a [`crate::Badge`].
pub struct Cell {
    text: SharedString,
    spoken: Option<SharedString>,
    icon: Option<Glyph>,
    icon_color: Option<Hsla>,
    color: Option<Hsla>,
    is_quiet: bool,
    cuts_middle: bool,
    spans: usize,
    children: Vec<AnyElement>,
}

impl Cell {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            spoken: None,
            icon: None,
            icon_color: None,
            color: None,
            is_quiet: false,
            cuts_middle: false,
            spans: 1,
            children: Vec::new(),
        }
    }

    /// An element in place of the text, for example a [`crate::ProgressBar`] or
    /// a [`crate::Button`]. `spoken` is what a screen reader says for the cell.
    ///
    /// A press on a control does not choose the row. An element of the app that
    /// takes presses calls `Window::prevent_default` for that when the mouse
    /// goes down. For the colours on a chosen row it asks [`palette`].
    pub fn element(spoken: impl Into<SharedString>, element: impl IntoElement) -> Self {
        Self::new("").child(element).spoken(spoken)
    }

    /// What a screen reader says in place of the text, for example with the word
    /// of a badge after it.
    pub fn spoken(mut self, text: impl Into<SharedString>) -> Self {
        self.spoken = Some(text.into());
        self
    }

    /// Before the text. The texts of a column in which each cell has one begin
    /// at the same place.
    pub fn icon(mut self, icon: impl Into<Glyph>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// The colour of the icon, while the row does not have the accent colour.
    pub fn icon_color(mut self, color: Hsla) -> Self {
        self.icon_color = Some(color);
        self
    }

    /// Its colour, while the row does not have the accent colour.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Fainter than the others, for what matters less than the name of a row.
    pub fn quiet(mut self) -> Self {
        self.is_quiet = true;
        self
    }

    /// Puts the dots into the middle of a text that is too long, so that the
    /// end of the name of a file stays.
    pub fn cut_middle(mut self) -> Self {
        self.cuts_middle = true;
        self
    }

    /// Takes the room of so many columns, for a text that is longer than others.
    /// The next cell is that of the column after them.
    pub fn spans(mut self, columns: usize) -> Self {
        self.spans = columns.max(1);
        self
    }
}

impl ParentElement for Cell {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl<T: Into<SharedString>> From<T> for Cell {
    fn from(text: T) -> Self {
        Self::new(text)
    }
}

/// A row that was pressed, what was chosen then, and what a release chooses.
type Waits = Rc<Shared<Option<(usize, Rc<Selection>, Selection)>>>;
type Rows = Rc<dyn Fn(usize, &mut Window, &mut App) -> Vec<Cell>>;
type Sort = Rc<dyn Fn((usize, Order), &mut Window, &mut App)>;
type Select = Rc<dyn Fn(Selection, &mut Window, &mut App)>;
type Movable = Rc<dyn Fn(usize) -> bool>;
type Label = Rc<dyn Fn(usize, &mut Window, &mut App) -> SharedString>;
type Key = Rc<dyn Fn(usize) -> ElementId>;
type Move = Rc<dyn Fn((Selection, usize), &mut Window, &mut App)>;
type Resize = Rc<dyn Fn((usize, f32), &mut Window, &mut App)>;
type Open = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type Entries = Rc<dyn Fn(Option<usize>, &mut Window, &mut App) -> Vec<menu::Entry>>;

/// Rows of the same columns under a header. It fills its parent, and the rows
/// scroll, also sideways if the columns have no room. Only those rows that are
/// seen are asked for, and the first.
///
/// As every control it keeps nothing: the app sorts the rows, and holds by what
/// and which row is chosen.
///
/// A press beside the rows chooses none, but one outside of the table changes
/// nothing, as on macOS: a button there may be for the chosen rows. An app that
/// wants it otherwise gives the ground of its window an `on_mouse_down` that
/// chooses none unless `Window::default_prevented`, which is so after a press
/// that a control took. A press on a table whose rows can be chosen does not come
/// that far.
#[derive(IntoElement)]
pub struct Table {
    id: SharedString,
    label: SharedString,
    columns: Rc<[Column]>,
    count: usize,
    rows: Rows,
    sorted: Option<(usize, Order)>,
    selected: Selection,
    /// Whether more than one row can be chosen.
    takes_many: bool,
    is_striped: bool,
    is_ruled: bool,
    drag_selects: bool,
    row: f32,
    total: Option<Vec<Cell>>,
    empty: Option<SharedString>,
    sort: Option<Sort>,
    select: Option<Select>,
    open: Option<Open>,
    key: Option<Key>,
    movable: Option<Movable>,
    moves: Option<Move>,
    resize: Option<Resize>,
    menu: Option<(MenuHandle, Entries)>,
    scroll: Option<UniformListScrollHandle>,
    focus: Option<FocusHandle>,
    row_label: Option<Label>,
}

impl Table {
    /// `label` is what a screen reader says.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        columns: impl IntoIterator<Item = Column>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            columns: columns.into_iter().collect(),
            count: 0,
            rows: Rc::new(|_, _, _| Vec::new()),
            sorted: None,
            selected: Selection::default(),
            takes_many: false,
            is_striped: false,
            is_ruled: false,
            drag_selects: false,
            row: ROW,
            total: None,
            empty: None,
            sort: None,
            select: None,
            open: None,
            key: None,
            movable: None,
            moves: None,
            resize: None,
            menu: None,
            scroll: None,
            focus: None,
            row_label: None,
        }
    }

    /// How many rows there are, and the cells of each, one for a column.
    pub fn rows(
        mut self,
        count: usize,
        rows: impl Fn(usize, &mut Window, &mut App) -> Vec<Cell> + 'static,
    ) -> Self {
        self.count = count;
        self.rows = Rc::new(rows);
        self
    }

    /// The column by which the app sorted the rows.
    pub fn sorted(mut self, by: usize, order: Order) -> Self {
        self.sorted = Some((by, order));
        self
    }

    /// Gets the column of a title that was clicked, and the order: the first of
    /// that column, or the other one if the rows are sorted by it.
    pub fn on_sort(
        mut self,
        sort: impl Fn((usize, Order), &mut Window, &mut App) + 'static,
    ) -> Self {
        self.sort = Some(Rc::new(sort));
        self
    }

    /// The chosen row. Its place changes with the order.
    pub fn selected(mut self, row: Option<usize>) -> Self {
        self.selected = row.map(Selection::row).unwrap_or_default();
        self
    }

    /// The chosen rows of a table in which there can be more than one.
    pub fn selected_rows(mut self, rows: Selection) -> Self {
        self.selected = rows;
        self
    }

    /// Lets a press and the arrow keys choose a row. A press beside the rows,
    /// or with ⌘ (Ctrl on other systems) on the chosen one, chooses none. The
    /// number is that of a row as it was drawn, so an app that sorts at any time
    /// looks it up in what it gave to [`Self::rows`].
    pub fn on_select(
        mut self,
        select: impl Fn(Option<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.select = Some(Rc::new(move |rows, window, cx| {
            select(rows.first(), window, cx);
        }));
        self.takes_many = false;
        self
    }

    /// Lets the user choose more than one row, in place of [`Self::on_select`]:
    /// also with ⇧ up to a row, with ⌘ (Ctrl on other systems) one by one, and
    /// all with ⌘A.
    pub fn on_select_rows(
        mut self,
        select: impl Fn(Selection, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.select = Some(Rc::new(select));
        self.takes_many = true;
        self
    }

    /// Lets the user choose rows by a rectangle, from a press on a row or below
    /// the last one. It is for a table with [`Self::on_select_rows`]. From a row,
    /// the choice goes on with ⇧, and with ⌘ (Ctrl on other systems) the rectangle
    /// turns what it touches. From below the rows it does so with both, and what was
    /// chosen stays. Beyond an end the rows scroll.
    ///
    /// Something in a cell with an `on_drag` of the app is dragged instead, and
    /// so is a row that [`Self::on_move`] lets go.
    pub fn drag_selects(mut self) -> Self {
        self.drag_selects = true;
        self
    }

    /// Lets the user drag rows to another place: the chosen ones by one of them,
    /// or a row that is not chosen. The app gets them, and the row before which
    /// they go, which is the number of all rows for the end. Both are places from
    /// before the move. If the number of rows changes meanwhile, nothing moves. A
    /// list whose rows come, go or change their places needs [`Self::row_key`].
    ///
    /// ```
    /// use gpui_lamina::Selection;
    ///
    /// fn moved<T: Clone>(all: &mut Vec<T>, rows: &Selection, before: usize) -> Selection {
    ///     let lifted: Vec<T> = rows.iter().map(|row| all[row].clone()).collect();
    ///     let to = before - rows.iter().filter(|row| *row < before).count();
    ///     let mut row = 0..;
    ///     all.retain(|_| !rows.contains(row.next().unwrap()));
    ///     let count = lifted.len();
    ///     all.splice(to..to, lifted);
    ///     (to..to + count).collect()
    /// }
    ///
    /// let mut all = vec!["a", "b", "c", "d"];
    /// let chosen = moved(&mut all, &[0, 2].into_iter().collect(), 4);
    /// assert_eq!(all, ["b", "d", "a", "c"]);
    /// assert_eq!(chosen.iter().collect::<Vec<_>>(), [2, 3]);
    /// ```
    ///
    /// As on macOS a press chooses such a row when it is released, and not
    /// before.
    pub fn on_move(
        mut self,
        moves: impl Fn((Selection, usize), &mut Window, &mut App) + 'static,
    ) -> Self {
        self.moves = Some(Rc::new(moves));
        self
    }

    /// By what the app knows a row, such as the number of a job, for a list that
    /// changes while the user drags rows of it to another place. The table then
    /// finds them in their new places, and leaves out those that went. Each row has
    /// a key of its own.
    ///
    /// The places that [`Self::on_move`] gets are those of the rows as they were
    /// drawn last. An app whose list can have changed since looks them up in what it
    /// gave to [`Self::rows`].
    pub fn row_key<K: Into<ElementId>>(mut self, key: impl Fn(usize) -> K + 'static) -> Self {
        self.key = Some(Rc::new(move |row| key(row).into()));
        self
    }

    /// What a screen reader says for a row, before the names of its cells, for
    /// example a sentence with its state. Without it a row has no name, as in
    /// AppKit. As [`Self::rows`] it is asked only for the rows that are drawn.
    pub fn row_label<L: Into<SharedString>>(
        mut self,
        label: impl Fn(usize, &mut Window, &mut App) -> L + 'static,
    ) -> Self {
        self.row_label = Some(Rc::new(move |row, window, cx| {
            label(row, window, cx).into()
        }));
        self
    }

    /// Which rows [`Self::on_move`] is for, for example those that wait. The
    /// others stay, and none goes between two of them.
    pub fn movable(mut self, movable: impl Fn(usize) -> bool + 'static) -> Self {
        self.movable = Some(Rc::new(movable));
        self
    }

    /// Lets the user drag the line between two titles. The app gets a column and
    /// the next [`Column::width`] of it. The column without a width takes what
    /// the other gives; if it is before the line, that is the column after it. More
    /// than one column without a width share it, and then the line does not stay
    /// under the pointer.
    pub fn on_resize(
        mut self,
        resize: impl Fn((usize, f32), &mut Window, &mut App) + 'static,
    ) -> Self {
        self.resize = Some(Rc::new(resize));
        self
    }

    /// Gets a row that is clicked twice.
    pub fn on_open(mut self, open: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// Opens a menu of the app by a press of the right button. `entries` gets
    /// the row, or nothing for the room beside the rows, and gives no entries
    /// where there is no menu. As on macOS the press chooses nothing: a line
    /// goes round the row, or round all that are chosen if it is one of them,
    /// and the menu is about those. The app has the menu among its children, see
    /// [`MenuHandle`].
    pub fn menu(
        mut self,
        menu: &MenuHandle,
        entries: impl Fn(Option<usize>, &mut Window, &mut App) -> Vec<menu::Entry> + 'static,
    ) -> Self {
        self.menu = Some((menu.clone(), Rc::new(entries)));
        self
    }

    /// Gives every other row a ground, also below the last one.
    pub fn striped(mut self) -> Self {
        self.is_striped = true;
        self
    }

    /// Draws a line between each two rows of which none is chosen.
    pub fn ruled(mut self) -> Self {
        self.is_ruled = true;
        self
    }

    /// How high a row is, in points. Without this it is 24.
    pub fn row_height(mut self, height: f32) -> Self {
        self.row = height.max(LOW);
        self
    }

    /// Scrolls by a handle of the app, which can bring a row into view with it.
    pub fn track_scroll(mut self, scroll: &UniformListScrollHandle) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }

    /// Has the keyboard by a handle of the app, which can give it to the table with
    /// that, for example once a window opened or a name was changed. The table
    /// makes it a stop of Tab where rows can be chosen, and leaves its
    /// `tab_index`.
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// A line at the bottom that does not scroll, for sums.
    pub fn total(mut self, cells: impl IntoIterator<Item = Cell>) -> Self {
        self.total = Some(cells.into_iter().collect());
        self
    }

    /// What stands there without rows.
    pub fn empty(mut self, text: impl Into<SharedString>) -> Self {
        self.empty = Some(text.into());
        self
    }
}

/// What a menu is about that the table opened.
struct About {
    row: Option<usize>,
    /// Whether the table had the keyboard before.
    has_keys: bool,
    opening: Rc<Vec<menu::Entry>>,
}

/// The colours of a row.
#[derive(Clone, Copy)]
struct Inks {
    ground: Option<Hsla>,
    text: Hsla,
    quiet: Hsla,
    /// Whether the cells keep their own colours.
    own: bool,
}

impl Inks {
    fn new(is_selected: bool, is_held: bool, p: &Palette) -> Self {
        let ground = match is_held {
            true => p.row_held(),
            false => p.row_resting(),
        };
        let white = is_selected && is_held;
        Self {
            ground: is_selected.then_some(ground),
            text: if white { p.on_accent } else { p.label() },
            quiet: match white {
                true => p.on_accent.opacity(0.733),
                false => p.label2(),
            },
            own: !white,
        }
    }
}

/// The cells of a line, or none where the app gave too few.
fn line(columns: &[Column], cells: Vec<Cell>, inks: Inks, window: &Window) -> Vec<AnyElement> {
    let mut cells = cells.into_iter();
    let mut all = Vec::with_capacity(columns.len());
    let mut at = 0;
    while let Some(rest) = columns.get(at..).filter(|it| !it.is_empty()) {
        let cell = cells.next().unwrap_or_else(|| Cell::new(""));
        let spanned = &rest[..cell.spans.min(rest.len())];
        let own = |color: Option<Hsla>| color.filter(|_| inks.own);
        let ink = if cell.is_quiet { inks.quiet } else { inks.text };
        let room = Column::room(spanned, at);
        let room = match Column::are_numbers(spanned) {
            true => room.font_features(control::digits()),
            false => room,
        };
        let icon = cell.icon.map(|glyph| {
            let quiet = if inks.own { inks.quiet } else { inks.text };
            let color = own(cell.icon_color).unwrap_or(quiet);
            let room = div().w(px(ICON)).flex().flex_none().justify_center();
            room.child(icons::mark(glyph, Spot::Button, color, window).element)
        });
        let text = (!cell.text.is_empty()).then(|| {
            let text = div().min_w_0();
            let text = match cell.cuts_middle {
                true => text
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_middle(),
                false => text.truncate(),
            };
            text.child(cell.text.clone())
        });
        all.push(
            room.id(("cell", at))
                .role(Role::Cell)
                .aria_column_index(at)
                .aria_label(cell.spoken.unwrap_or(cell.text))
                .gap(px(GAP))
                .text_color(own(cell.color).unwrap_or(ink))
                .children(icon)
                .children(text)
                .children(cell.children)
                .into_any_element(),
        );
        at += spanned.len();
    }
    all
}

/// The next choice after a press on a row, or none if that waits for the
/// release: the app may drag all chosen rows by one of them.
fn pressed(
    selected: &Selection,
    row: usize,
    takes_many: bool,
    event: &MouseDownEvent,
    cx: &App,
) -> Option<Selection> {
    let one_by_one = event.modifiers.secondary(cx);
    let is_selected = selected.contains(row);
    match takes_many {
        true if event.modifiers.shift => Some(selected.clone().through(row)),
        true if one_by_one => Some(selected.clone().toggled(row)),
        true if is_selected && selected.len() > 1 => None,
        false if one_by_one && is_selected => Some(Selection::default()),
        _ => Some(Selection::row(row)),
    }
}

/// Paints the grounds of every other row, except where a chosen one has its own.
/// The empty room below the rows has them, too.
fn paint_stripes(
    bounds: Bounds<Pixels>,
    offset: Pixels,
    row: f32,
    selected: &Selection,
    color: Hsla,
    window: &mut Window,
) {
    let first = ((-f32::from(offset) - ABOVE) / row).floor().max(0.) as usize;
    let seen = (f32::from(bounds.size.height) / row).ceil() as usize + 2;
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        for at in (first..first + seen).filter(|it| it % 2 == 1 && !selected.contains(*it)) {
            let top = bounds.top() + offset + px(ABOVE + at as f32 * row);
            let origin = point(bounds.left() + px(INSET), top);
            let stripe = area(bounds.size.width - px(2. * INSET), px(row));
            let stripe = Bounds::new(origin, stripe);
            window.paint_quad(fill(stripe, color).corner_radii(px(RADIUS)));
        }
    });
}

/// Where a key takes the choice.
fn step(key: &str, selected: &Selection, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    match (key, selected.cursor()) {
        ("up", None) => Some(last),
        ("up", Some(at)) => Some(at.saturating_sub(1).min(last)),
        ("down", None) => Some(0),
        ("down", Some(at)) => Some((at + 1).min(last)),
        _ => None,
    }
}

/// How far a key scrolls: to the start, to the end, or by so many pages.
fn page(key: &str) -> Option<f32> {
    match key {
        "home" => Some(f32::NEG_INFINITY),
        "end" => Some(f32::INFINITY),
        "pageup" => Some(-1.),
        "pagedown" => Some(1.),
        _ => None,
    }
}

impl Table {
    /// The column that the line after that one is for, and whether it becomes
    /// wider to the left. The line goes with the pointer in both cases.
    fn sized_by(columns: &[Column], edge: usize) -> Option<(usize, bool)> {
        let free = columns.iter().position(|it| it.width.is_none());
        let has_width = |at: usize| columns.get(at).is_some_and(|it| it.width.is_some());
        match free {
            Some(free) if free <= edge => has_width(edge + 1).then_some((edge + 1, true)),
            _ => Some((edge, false)),
        }
    }

    /// Where a press takes the line after a column.
    fn edge(&self, edge: usize, presses: &Rc<Presses>) -> Option<Div> {
        self.resize.as_ref()?;
        let (column, is_turned) = Self::sized_by(&self.columns, edge)?;
        let (columns, presses) = (self.columns.clone(), presses.clone());
        let handle = div().absolute().top_0().bottom_0().occlude();
        let handle = handle.cursor(CursorStyle::ResizeColumn);
        Some(
            handle.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                cx.stop_propagation();
                window.prevent_default();
                let Some(width) = columns[column].width else {
                    return;
                };
                // It takes no more than the columns without a width can give.
                let all = f32::from(presses.body.get().size.width) - 2. * INSET;
                let least: f32 = columns.iter().map(Column::least).sum();
                let most = match columns.iter().any(|it| it.width.is_none()) {
                    true => width + (all - least).max(0.),
                    false => f32::MAX,
                };
                let goes = Goes::Size {
                    column,
                    width,
                    most,
                    is_turned,
                };
                presses.begin(event.position, goes, None);
                window.refresh();
            }),
        )
    }

    fn header(&self, presses: &Rc<Presses>, cx: &App) -> Div {
        let p = palette(cx);
        let rule = p.overlay(0.104, 0.195);
        let count = self.columns.len();
        let mut header = div()
            .relative()
            .flex_none()
            .h(px(HEADER))
            .px(px(INSET))
            .flex()
            .text_size(px(size::CAPTION))
            .line_height(px(14.))
            .text_color(p.overlay(0.824, 1.))
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(1.))
                    .bg(p.overlay(0.104, 0.152)),
            );
        for (at, column) in self.columns.iter().enumerate() {
            let order = self.sorted.filter(|it| it.0 == at).map(|it| it.1);
            let sort = self.sort.clone();
            let next = column.sorts.map(|first| order.map_or(first, Order::turned));
            // The mark takes the room of the numbers of a column.
            let room = if column.is_number { 24. } else { 22. };
            let title = Column::room(std::slice::from_ref(column), at)
                .pt(px(1.))
                .id((self.id.clone(), at))
                .test_support()
                .role(Role::ColumnHeader)
                .aria_label(
                    column
                        .spoken
                        .clone()
                        .unwrap_or_else(|| column.title.clone()),
                )
                .aria_column_index(at)
                .aria_selected(order.is_some())
                .relative()
                // Not over the line below.
                .h(px(HEADER - 1.))
                .when(order.is_some(), |it| it.font_weight(FontWeight::BOLD))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        // The column keeps its width.
                        .when(order.is_some(), |it| it.mr(px(room - RIGHT)))
                        .child(column.title.clone()),
                )
                .children(order.map(|order| {
                    let mark = div().absolute().right(px(MARK)).top(px(12.));
                    let color = p.overlay(0.498, 0.638);
                    mark.child(control::order_arrow(order == Order::Up, color))
                }))
                .when(at + 1 < count, |it| {
                    let line = div().absolute().right_0().top(px(6.));
                    it.child(line.w(px(1.)).h(px(16.)).bg(rule))
                })
                .when_some(sort.zip(next), |it, (sort, next)| {
                    it.active(|style| {
                        let style = style.bg(p.overlay(0.052, 0.131));
                        style.font_weight(FontWeight::BOLD)
                    })
                    .on_click(move |_, window, cx| sort((at, next), window, cx))
                })
                .children(
                    self.edge(at, presses)
                        .map(|it| it.right_0().w(px(BEFORE_EDGE))),
                )
                .children(
                    at.checked_sub(1)
                        .and_then(|before| self.edge(before, presses))
                        .map(|it| it.left_0().w(px(AFTER_EDGE))),
                );
            header = header.child(title);
        }
        header
    }

    fn sums(columns: &[Column], cells: Vec<Cell>, window: &Window, cx: &App) -> Div {
        let p = palette(cx);
        let inks = Inks::new(false, false, &p);
        let row = div().flex_none().h(px(TOTAL)).px(px(INSET)).flex();
        row.border_t_1()
            .border_color(p.overlay(0.104, 0.152))
            .font_weight(control::MEDIUM)
            .children(line(columns, cells, inks, window))
    }
}

impl RenderOnce for Table {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let key = SharedString::from(format!("{}-scroll", self.id));
        let scroll = self.scroll.take().unwrap_or_else(|| {
            let own = window.use_keyed_state(key, cx, |_, _| UniformListScrollHandle::new());
            own.read(cx).clone()
        });
        let can_select = self.select.is_some();
        let tracks = can_select || self.focus.is_some();
        let focus = match self.focus.take() {
            Some(focus) => focus,
            None => control::focus(self.id.clone(), can_select, window, cx).0,
        };
        // As a text field: Tab stops at a list also where it passes buttons.
        let focus = focus.tab_stop(can_select);
        // Also while a field or a button in a row has the keyboard.
        let has_keys = focus.contains_focused(window, cx);
        // What the menu is about that the table opened last.
        let key = SharedString::from(format!("{}-about", self.id));
        let about = window.use_keyed_state(key, cx, |_, _| None::<About>);
        let opening = self.menu.as_ref().and_then(|it| it.0.opening(cx));
        let shown = about.read(cx).as_ref().filter(|it| {
            let opening = opening.as_ref();
            opening.is_some_and(|opening| Rc::ptr_eq(opening, &it.opening))
        });
        let outlined = shown.and_then(|it| it.row);
        // A menu that is drawn has the keyboard, one of the system does not.
        let has_keys = has_keys || shown.is_some_and(|it| it.has_keys);
        // A field that comes into a row with the keyboard is known from the next
        // frame on, so the colour goes a frame later than the keyboard.
        let key = SharedString::from(format!("{}-had-keys", self.id));
        let had_keys = window.use_keyed_state(key, cx, |_, _| Rc::new(Shared::new(false)));
        let had_keys = had_keys.read(cx).replace(has_keys);
        if had_keys && !has_keys {
            window.on_next_frame(|window, _| window.refresh());
        }
        let key = SharedString::from(format!("{}-pressed", self.id));
        let presses = window.use_keyed_state(key, cx, |_, _| Rc::new(Presses::default()));
        let presses = presses.read(cx).clone();
        let is_gone = presses.check(self.count, self.columns.len(), self.key.as_ref(), |row| {
            self.movable.as_ref().is_none_or(|it| it(row))
        });
        // The press on a row that waits for its release.
        let key = SharedString::from(format!("{}-waits", self.id));
        let waits = window.use_keyed_state(key, cx, |_, _| Waits::default());
        let waits = waits.read(cx).clone();
        if is_gone {
            waits.take();
        }
        let follow = Rc::new(Follow {
            presses: presses.clone(),
            scroll: scroll.0.borrow().base_handle.clone(),
            // The rows are as high as whole pixels of the screen.
            row: f32::from(window.pixel_snap(px(self.row))),
            count: self.count,
            select: self.select.clone(),
            movable: self.movable.clone(),
            moves: self.moves.clone(),
            resize: self.resize.clone(),
            begins: {
                let waits = waits.clone();
                Rc::new(move || drop(waits.take()))
            },
        });
        // While rows would come to the table, the line has the colour alone.
        let is_target = follow.place().is_some();
        let is_held = around::is_active(window) && (has_keys || had_keys) && !is_target;
        let header = self.header(&presses, cx);
        let total = self.total.take();
        let total = total.map(|cells| Self::sums(&self.columns, cells, window, cx));
        let (columns, rows) = (self.columns.clone(), self.rows);
        let selected = Rc::new(self.selected.within(self.count));
        // The row that a screen reader goes to, and not while another element
        // around the table has the keyboard: that would lose it to the row.
        let reads = focus.is_focused(window).then(|| selected.cursor());
        let reads = reads.flatten();
        let (count, height, takes_many) = (self.count, self.row, self.takes_many);
        let is_ruled = self.is_ruled;
        let lifted = presses.lifted().map(|lifted| {
            let seen = (f32::from(presses.body.get().size.height) / height) as usize + 1;
            let is_native = around::Around::now().is_native;
            let mut all = div().absolute().left(lifted.origin.x).top(lifted.origin.y);
            all = all.w(presses.body.get().size.width - px(2. * INSET)).h_0();
            for at in lifted
                .rows
                .iter()
                .filter(|it| it.abs_diff(lifted.row) <= seen)
            {
                let cells = line(
                    &columns,
                    rows(at, window, cx),
                    Inks::new(false, false, &p),
                    window,
                );
                let top = (at as f32 - lifted.row as f32) * follow.row;
                let row = div().id(at).absolute().left_0().top(px(top)).w_full();
                all = all.child(row.h(px(height)).flex().children(cells));
            }
            // Also over a sheet that the table is in.
            let layer = deferred(all.id("lifted")).with_priority(2);
            if is_native {
                layer.beyond_window()
            } else {
                layer
            }
        });
        let drag_selects = self.drag_selects && takes_many && self.select.is_some();
        let (movable, has_moves) = (self.movable.clone(), self.moves.is_some());
        let key = self.key.clone();
        let opens = self.menu.map(|(menu, entries)| {
            Rc::new(
                move |row: Option<usize>,
                      event: &MouseDownEvent,
                      window: &mut Window,
                      cx: &mut App| {
                    cx.stop_propagation();
                    let entries = entries(row, window, cx);
                    if entries.is_empty() || menu.is_open(cx) {
                        return;
                    }
                    menu.open_by(event, entries, window, cx);
                    let opening = menu.opening(cx);
                    about.update(cx, |it, _| {
                        *it = opening.map(|opening| About {
                            row,
                            has_keys,
                            opening,
                        });
                    });
                },
            )
        });
        let row_label = self.row_label.take();
        let (id, select, held) = (self.id.clone(), self.select.clone(), focus.clone());
        let (open, opens_at, chosen) = (self.open, opens.clone(), selected.clone());
        let follows = follow.clone();
        let mut list = uniform_list(
            SharedString::from(format!("{}-rows", self.id)),
            count,
            move |range, window, cx| {
                let draw = |at: usize| {
                    let is_selected = chosen.contains(at);
                    let inks = Inks::new(is_selected, is_held, &p);
                    let around = Around::row(is_selected && is_held);
                    let cells = around.within(|| rows(at, window, cx));
                    let label = row_label.as_ref().map(|label| label(at, window, cx));
                    let cells = line(&columns, cells, inks, window);
                    // Chosen rows beside each other are one shape.
                    let joins_last = is_selected && at > 0 && chosen.contains(at - 1);
                    let joins_next = is_selected && chosen.contains(at + 1);
                    let round = |it: Div| {
                        it.when(!joins_last, |it| it.rounded_t(px(RADIUS)))
                            .when(!joins_next, |it| it.rounded_b(px(RADIUS)))
                    };
                    let next_is_chosen = chosen.contains(at + 1);
                    let has_rule = is_ruled && at + 1 < count && !is_selected && !next_is_chosen;
                    let rule = match joins_next {
                        true => Some(p.row_rule(is_held)),
                        false => has_rule.then(|| p.overlay(0.084, 0.117)),
                    };
                    let rule = rule.map(|color| {
                        let rule = div().absolute().bottom_0().left(px(RULE)).right(px(RULE));
                        rule.h(px(1.)).bg(color)
                    });
                    let is_about = outlined
                        .is_some_and(|row| row == at || is_selected && chosen.contains(row));
                    let outline = is_about.then(|| {
                        round(div().absolute().inset_0())
                            .border_color(p.row_held())
                            .border_x(px(OUTLINE))
                            .when(!joins_last, |it| it.border_t(px(OUTLINE)))
                            .when(!joins_next, |it| it.border_b(px(OUTLINE)))
                    });
                    let row = round(div())
                        .id(SharedString::from(format!("{id}-row-{at}")))
                        .test_support()
                        .role(Role::Row)
                        .aria_row_index(at)
                        .aria_selected(is_selected)
                        .when_some(label, |it, label| it.aria_label(label))
                        .when(reads == Some(at), |it| it.aria_active_descendant())
                        .relative()
                        .h_full()
                        .mx(px(INSET))
                        .flex()
                        .when_some(inks.ground, |it, color| it.bg(color))
                        .children(rule)
                        .children(cells)
                        .children(outline)
                        .when_some(opens_at.clone(), |it, opens| {
                            it.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                                opens(Some(at), event, window, cx);
                            })
                        })
                        .when(select.is_some() || open.is_some() || has_moves, |it| {
                            let (focus, chosen) = (held.clone(), chosen.clone());
                            let (select, open) = (select.clone(), open.clone());
                            let (waits, follow) = (waits.clone(), follows.clone());
                            let (movable, key) = (movable.clone(), key.clone());
                            it.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                                // The table would choose none.
                                cx.stop_propagation();
                                waits.take();
                                // A control in the row took it.
                                if window.default_prevented() {
                                    return;
                                }
                                // Not with the release: the rows can have other
                                // places by then.
                                let opens = event.click_count == 2 && !event.modifiers.modified();
                                let open = open.as_ref().filter(|_| opens);
                                let can_move = |row: usize| {
                                    has_moves && movable.as_ref().is_none_or(|it| it(row))
                                };
                                let moves = can_move(at);
                                let next = pressed(&chosen, at, takes_many, event, cx);
                                let waiting = next.is_none() || moves;
                                let next = next.unwrap_or_else(|| Selection::row(at));
                                if let Some(select) = &select {
                                    window.focus(&focus, cx);
                                    match waiting && open.is_none() {
                                        true => waits.set(Some((at, chosen.clone(), next.clone()))),
                                        false => select(next.clone(), window, cx),
                                    }
                                }
                                let from = follow.within(event.position);
                                if moves {
                                    let rows: Selection = match chosen.contains(at) {
                                        true => chosen.iter().filter(|it| can_move(*it)).collect(),
                                        false => Selection::row(at),
                                    };
                                    let grab = from.y - px(ABOVE + at as f32 * follow.row);
                                    let keys = key.as_ref();
                                    let keys =
                                        keys.map(|key| rows.iter().map(|it| key(it)).collect());
                                    let goes = Goes::Move {
                                        rows,
                                        row: at,
                                        grab,
                                        keys,
                                    };
                                    follow.presses.begin(event.position, goes, None);
                                } else if drag_selects {
                                    let how = match () {
                                        () if event.modifiers.shift => How::Range,
                                        () if event.modifiers.secondary(cx) => How::Turn,
                                        () => How::Only,
                                    };
                                    let before = match how {
                                        // Also what it goes on from.
                                        How::Range => next.clone(),
                                        _ => (*chosen).clone(),
                                    };
                                    let goes = Goes::Choose { from, how, before };
                                    let sent = (!waiting).then_some(next);
                                    follow.presses.begin(event.position, goes, sent);
                                }
                                if let Some(open) = open {
                                    open(at, window, cx);
                                }
                            })
                        });
                    let (waits, chosen) = (waits.clone(), chosen.clone());
                    let row = row.when_some(select.clone(), |it, select| {
                        it.on_click(move |event, window, cx| {
                            let waited = waits.take();
                            let next = match event {
                                ClickEvent::Mouse(_) if cx.has_active_drag() => None,
                                ClickEvent::Mouse(_) => waited
                                    .filter(|(row, before, _)| *row == at && *before == chosen)
                                    .map(|it| it.2),
                                // What a screen reader does is no press.
                                _ => Some(Selection::row(at)),
                            };
                            if let Some(next) = next {
                                select(next, window, cx);
                            }
                        })
                    });
                    // Of a height that does not depend on what is in it.
                    let row = div().h(px(height)).w_full().child(row);
                    Within(around, row.into_any_element())
                };
                range.map(draw).collect::<Vec<_>>()
            },
        )
        .track_scroll(&scroll)
        .size_full()
        .py(px(ABOVE));
        // Sideways the table goes, and not the rows.
        list.style().restrict_scroll_to_axis = Some(true);
        let base = scroll.0.borrow().base_handle.clone();
        let key = SharedString::from(format!("{}-moved", self.id));
        let bar = scroll::bar(key, &base, &p, window, cx);
        // Beside the rows, and not moved with the columns.
        let below = if total.is_some() { TOTAL } else { 0. };
        let bar = div()
            .absolute()
            .top(px(HEADER))
            .bottom(px(below))
            .left_0()
            .right_0()
            .child(bar);
        let least: f32 = self.columns.iter().map(Column::least).sum();
        let empty = self.empty.filter(|_| self.count == 0).map(|text| {
            let over = div().absolute().inset_0().flex();
            over.items_center()
                .justify_center()
                .text_color(p.label2())
                .child(text)
        });
        // Below the rows, so that what is in them gets the pointer first.
        let stripes = self.is_striped.then(|| p.stripe());
        let ground = {
            let (follow, chosen) = (follow.clone(), selected.clone());
            let follows = self.moves.is_some() || self.resize.is_some() || drag_selects;
            let paint = move |bounds, (), window: &mut Window, _: &mut App| {
                follow.presses.body.set(bounds);
                let mask = window.content_mask().bounds;
                follow.presses.seen.set(bounds.intersect(&mask));
                if follows {
                    follow.listen(window);
                }
                if let Some(color) = stripes {
                    let offset = follow.scroll.offset().y;
                    paint_stripes(bounds, offset, follow.row, &chosen, color, window);
                }
            };
            canvas(|_, _, _| {}, paint).absolute().inset_0()
        };
        let over = {
            let follow = follow.clone();
            let paint = move |bounds, (), window: &mut Window, _: &mut App| {
                follow.paint(bounds, &p, window);
            };
            canvas(|_, _, _| {}, paint).absolute().inset_0()
        };
        let body = div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .child(ground)
            .child(list)
            .children(empty)
            .child(over)
            .children(lifted);
        let body = body.when_some(self.select.clone(), |it, select| {
            let (focus, selected) = (focus.clone(), selected.clone());
            it.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                window.focus(&focus, cx);
                let keys = event.modifiers;
                let (how, before) = match drag_selects && (keys.shift || keys.secondary(cx)) {
                    true => (How::Turn, (*selected).clone()),
                    false => (How::Only, Selection::default()),
                };
                if how == How::Only && !selected.is_empty() {
                    select(before.clone(), window, cx);
                }
                if drag_selects {
                    let from = follow.within(event.position);
                    let sent = Some(before.clone());
                    let goes = Goes::Choose { from, how, before };
                    follow.presses.begin(event.position, goes, sent);
                }
                cx.stop_propagation();
            })
        });
        let body = body.when_some(opens, |it, opens| {
            it.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                opens(None, event, window, cx);
            })
        });
        // A press on the titles or the sums leaves the keyboard where it is.
        let still = |it: Div| it.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let sheet = div()
            .size_full()
            .min_w(px(least + 2. * INSET))
            .flex()
            .flex_col()
            .child(still(header))
            .child(body)
            .children(total.map(still));
        let wide = div()
            .id(SharedString::from(format!("{}-wide", self.id)))
            .size_full()
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .child(sheet);
        div()
            .id(self.id)
            .test_support()
            .role(Role::Table)
            .aria_label(self.label)
            .aria_row_count(count)
            .aria_column_count(self.columns.len())
            .size_full()
            .overflow_hidden()
            .relative()
            .text_size(px(size::BASE))
            .line_height(px(16.))
            .text_color(p.label())
            .child(wide)
            .child(bar)
            .when(tracks, |it| it.track_focus(&focus))
            .when_some(self.select, |it, select| {
                let keys = focus.clone();
                it.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    // A field or a button in a row has its own keys.
                    if !keys.is_focused(window) {
                        return;
                    }
                    let key = event.keystroke.key.as_str();
                    let modifiers = event.keystroke.modifiers;
                    let extends = takes_many && modifiers == Modifiers::shift();
                    if takes_many && key == "a" && modifiers == Modifiers::secondary_key(cx) {
                        select(Selection::all(count), window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if modifiers.modified() && !extends {
                        return;
                    }
                    if let Some(at) = step(key, &selected, count) {
                        scroll.scroll_to_item(at, ScrollStrategy::Nearest);
                        let next = match extends {
                            true => (*selected).clone().through(at),
                            false => Selection::row(at),
                        };
                        if next != *selected {
                            select(next, window, cx);
                        }
                    } else if let Some(by) = page(key) {
                        let (mut to, most) = (base.offset(), base.max_offset().y);
                        let by = f32::from(base.bounds().size.height) * by;
                        let y = (f32::from(to.y) - by).clamp(-f32::from(most), 0.);
                        to.y = Pixels::from(y);
                        base.set_offset(to);
                        window.refresh();
                    } else {
                        return;
                    }
                    cx.stop_propagation();
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_keys_go_from_row_to_row() {
        let step = |key, row: Option<usize>, count| {
            step(key, &row.map(Selection::row).unwrap_or_default(), count)
        };
        assert_eq!(step("down", None, 3), Some(0));
        assert_eq!(step("up", None, 3), Some(2));
        assert_eq!(step("down", Some(2), 3), Some(2));
        assert_eq!(step("up", Some(0), 3), Some(0));
        assert_eq!(step("up", Some(9), 3), Some(2));
        assert_eq!(step("down", None, 0), None);
        assert_eq!(step("a", None, 3), None);
    }

    #[test]
    fn the_keys_leave_rows_that_the_app_chose_at_the_last_one() {
        let chosen: Selection = [3, 5].into_iter().collect();
        assert_eq!(step("down", &chosen, 9), Some(6));
        assert_eq!(step("up", &chosen, 9), Some(4));
        assert_eq!(step("up", &chosen.with_cursor(3), 9), Some(2));
    }
}
