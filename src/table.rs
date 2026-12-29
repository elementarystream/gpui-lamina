//! A table as AppKit draws it: a header that sorts, rows of which one can be
//! chosen, and a bar beside what scrolls.

use crate::theme::{palette, size};
use crate::{around, control, scroll};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, ParentElement as _, Pixels, RenderOnce, Role, ScrollStrategy,
    SharedString, StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, Window,
    div, px, uniform_list,
};
use std::rc::Rc;

const HEADER: f32 = 28.;
const ROW: f32 = 24.;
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
/// The room that a column takes which has no width.
const LEAST: f32 = 60.;
/// A column has at least the room for the mark of its order.
const NARROW: f32 = 36.;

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
    width: Option<f32>,
    is_number: bool,
    sorts: Option<Order>,
}

impl Column {
    /// Without a [`Self::width`] it takes the room that the others leave.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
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

    /// An element as wide as the column.
    fn room(&self, at: usize) -> Div {
        let room = div().h_full().flex().items_center();
        let left = if at == 0 { LEFT } else { LEFT_NEXT };
        let room = room.pl(px(left)).pr(px(RIGHT));
        let room = room.when(self.is_number, |it| it.justify_end());
        match self.width {
            Some(width) => room.flex_none().w(px(width)),
            None => room.flex_1().min_w(px(LEAST)),
        }
    }

    fn least(&self) -> f32 {
        self.width.unwrap_or(LEAST)
    }

    fn text(&self, text: SharedString) -> Div {
        div().min_w_0().truncate().child(text)
    }
}

/// What is in one cell of a [`Table`].
pub struct Cell {
    text: SharedString,
    color: Option<Hsla>,
}

impl Cell {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            color: None,
        }
    }

    /// Its colour while the row is not chosen.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl<T: Into<SharedString>> From<T> for Cell {
    fn from(text: T) -> Self {
        Self::new(text)
    }
}

type Rows = Rc<dyn Fn(usize, &mut Window, &mut App) -> Vec<Cell>>;
type Sort = Rc<dyn Fn((usize, Order), &mut Window, &mut App)>;
type Select = Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>;

/// Rows of the same columns under a header. It fills its parent, and the rows
/// scroll, also sideways if the columns have no room. Only those rows that are
/// seen are asked for, and the first.
///
/// As every control it keeps nothing: the app sorts the rows, and holds by what
/// and which row is chosen.
#[derive(IntoElement)]
pub struct Table {
    id: SharedString,
    label: SharedString,
    columns: Rc<[Column]>,
    count: usize,
    rows: Rows,
    sorted: Option<(usize, Order)>,
    selected: Option<usize>,
    total: Option<Vec<Cell>>,
    empty: Option<SharedString>,
    sort: Option<Sort>,
    select: Option<Select>,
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
            selected: None,
            total: None,
            empty: None,
            sort: None,
            select: None,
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
        self.selected = row;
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
        self.select = Some(Rc::new(select));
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

/// The colours of a row.
#[derive(Clone, Copy)]
struct Inks {
    ground: Option<Hsla>,
    text: Hsla,
    /// Whether the cells keep their own colours.
    own: bool,
}

/// The cells of a line, or none where the app gave too few.
fn line(columns: &[Column], cells: Vec<Cell>, inks: Inks) -> Vec<AnyElement> {
    let mut cells = cells.into_iter();
    let mut all = Vec::with_capacity(columns.len());
    for (at, column) in columns.iter().enumerate() {
        let cell = cells.next().unwrap_or_else(|| Cell::new(""));
        let color = cell.color.filter(|_| inks.own).unwrap_or(inks.text);
        let room = column.room(at);
        let room = match column.is_number {
            true => room.font_features(control::digits()),
            false => room,
        };
        all.push(
            room.id(("cell", at))
                .role(Role::Cell)
                .aria_column_index(at)
                .aria_label(cell.text.clone())
                .text_color(color)
                .child(column.text(cell.text))
                .into_any_element(),
        );
    }
    all
}

/// Where a key takes the choice.
fn step(key: &str, selected: Option<usize>, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    match (key, selected) {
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
    fn header(&self, cx: &App) -> Div {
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
            let title = column
                .room(at)
                .pt(px(1.))
                .id((self.id.clone(), at))
                .test_support()
                .role(Role::ColumnHeader)
                .aria_label(column.title.clone())
                .aria_column_index(at)
                .aria_selected(order.is_some())
                .relative()
                // Not over the line below.
                .h(px(HEADER - 1.))
                .when(order.is_some(), |it| {
                    it.pr(px(room)).font_weight(FontWeight::BOLD)
                })
                .child(column.text(column.title.clone()))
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
                });
            header = header.child(title);
        }
        header
    }

    fn sums(columns: &[Column], cells: Vec<Cell>, cx: &App) -> Div {
        let p = palette(cx);
        let inks = Inks {
            ground: None,
            text: p.label(),
            own: true,
        };
        let row = div().flex_none().h(px(TOTAL)).px(px(INSET)).flex();
        row.border_t_1()
            .border_color(p.overlay(0.104, 0.152))
            .font_weight(control::MEDIUM)
            .children(line(columns, cells, inks))
    }
}

impl RenderOnce for Table {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let key = SharedString::from(format!("{}-scroll", self.id));
        let scroll = window.use_keyed_state(key, cx, |_, _| UniformListScrollHandle::new());
        let scroll = scroll.read(cx).clone();
        let can_select = self.select.is_some();
        let (focus, _) = control::focus(self.id.clone(), can_select, window, cx);
        // As a text field: Tab stops at a list also where it passes buttons.
        let focus = focus.tab_stop(can_select);
        let is_held = around::is_active(window) && focus.is_focused(window);
        let header = self.header(cx);
        let total = self.total.take();
        let total = total.map(|cells| Self::sums(&self.columns, cells, cx));
        let (columns, rows, selected) = (self.columns.clone(), self.rows, self.selected);
        let selected = selected.filter(|it| *it < self.count);
        let (id, select, held) = (self.id.clone(), self.select.clone(), focus.clone());
        let mut list = uniform_list(
            SharedString::from(format!("{}-rows", self.id)),
            self.count,
            move |range, window, cx| {
                range
                    .map(|at| {
                        let is_selected = selected == Some(at);
                        let inks = match (is_selected, is_held) {
                            (true, true) => Inks {
                                ground: Some(p.row_held()),
                                text: p.on_accent,
                                own: false,
                            },
                            (true, false) => Inks {
                                ground: Some(p.row_resting()),
                                text: p.label(),
                                own: true,
                            },
                            (false, _) => Inks {
                                ground: None,
                                text: p.label(),
                                own: true,
                            },
                        };
                        let cells = line(&columns, rows(at, window, cx), inks);
                        let row = div()
                            .id(SharedString::from(format!("{id}-row-{at}")))
                            .test_support()
                            .role(Role::Row)
                            .aria_row_index(at)
                            .aria_selected(is_selected)
                            .h_full()
                            .mx(px(INSET))
                            .flex()
                            .rounded(px(RADIUS))
                            .when_some(inks.ground, |it, color| it.bg(color))
                            .children(cells)
                            .when_some(select.clone(), |it, select| {
                                let (press, focus) = (select.clone(), held.clone());
                                it.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                                    window.focus(&focus, cx);
                                    let leaves = is_selected && event.modifiers.secondary(cx);
                                    press((!leaves).then_some(at), window, cx);
                                    // The table would choose none.
                                    cx.stop_propagation();
                                })
                                // What a screen reader does is no press.
                                .on_click(
                                    move |event, window, cx| {
                                        if !matches!(event, ClickEvent::Mouse(_)) {
                                            select(Some(at), window, cx);
                                        }
                                    },
                                )
                            });
                        // Of a height that does not depend on the text.
                        div().h(px(ROW)).w_full().child(row)
                    })
                    .collect()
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
        let count = self.count;
        let body = div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .child(list)
            .children(empty);
        let body = body.when_some(self.select.clone(), |it, select| {
            let focus = focus.clone();
            it.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&focus, cx);
                if selected.is_some() {
                    select(None, window, cx);
                }
                cx.stop_propagation();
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
            .when_some(self.select, |it, select| {
                it.track_focus(&focus)
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        let key = event.keystroke.key.as_str();
                        if event.keystroke.modifiers.modified() {
                            return;
                        }
                        if let Some(at) = step(key, selected, count) {
                            scroll.scroll_to_item(at, ScrollStrategy::Nearest);
                            if selected != Some(at) {
                                select(Some(at), window, cx);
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
        assert_eq!(step("down", None, 3), Some(0));
        assert_eq!(step("up", None, 3), Some(2));
        assert_eq!(step("down", Some(2), 3), Some(2));
        assert_eq!(step("up", Some(0), 3), Some(0));
        assert_eq!(step("up", Some(9), 3), Some(2));
        assert_eq!(step("down", None, 0), None);
        assert_eq!(step("a", None, 3), None);
    }
}
