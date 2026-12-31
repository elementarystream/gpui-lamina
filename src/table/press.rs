//! What a press on a table becomes once the pointer moves: a rectangle that
//! chooses rows, rows on their way to another place, or a column of another
//! width.

use super::{ABOVE, INSET, Key, Movable, Move, NARROW, Resize, Select};
use crate::Selection;
use crate::theme::Palette;
use gpui_kit::{
    App, Bounds, ContentMask, CursorStyle, DispatchPhase, ElementId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollHandle, Subscription, Window, fill, point,
    px, quad, size as area,
};
use std::cell::{Cell as Shared, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Instant;

/// A press that moves less is a click.
const SLACK: f64 = 3.;
/// Rows on their way scroll the table where they are this near to its end.
const NEAR: f32 = 20.;
/// Points in a second for each that the pointer is beyond the end, and at most.
const PULL: f32 = 12.;
const FASTEST: f32 = 1500.;
/// The line where the rows would go.
const LINE: f32 = 2.;

/// What the rectangle does with the rows that it touches.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum How {
    /// Only those are chosen.
    Only,
    /// The choice goes on to them, with Shift.
    Range,
    /// Those that were chosen are not, and the others are, with ⌘.
    Turn,
}

pub(super) enum Goes {
    Choose {
        /// From the first point of the rows, however far they scrolled.
        from: Point<Pixels>,
        how: How,
        before: Selection,
    },
    Move {
        rows: Selection,
        row: usize,
        /// From the top of the row to the pointer.
        grab: Pixels,
        /// By what the app knows them, in the order of the rows.
        keys: Option<Vec<ElementId>>,
    },
    Size {
        column: usize,
        width: f32,
        most: f32,
        /// It becomes wider to the left.
        is_turned: bool,
    },
}

struct Press {
    start: Point<Pixels>,
    at: Point<Pixels>,
    is_on: bool,
    goes: Goes,
    /// What the app got last.
    chosen: Option<Selection>,
    width: Option<f32>,
    scrolled: Instant,
    /// Where the rows were when the app heard last.
    offset: Pixels,
    /// How many rows and columns there were.
    count: (usize, usize),
    /// Takes the Escape key while rows are on their way.
    escape: Option<Subscription>,
}

/// Rows that follow the pointer: those, the one that was pressed, and where its
/// first point is, seen from the rows.
pub(super) struct Lifted {
    pub rows: Selection,
    pub row: usize,
    pub origin: Point<Pixels>,
}

/// Finds the places of the rows with these keys, and of the one that was pressed.
/// Those that went are left out.
fn follow(
    lifted: &mut Selection,
    row: &mut usize,
    keys: &mut Vec<ElementId>,
    key: &Key,
    count: usize,
) {
    let is_same = |(row, was): (usize, &ElementId)| row < count && key(row) == *was;
    if lifted.iter().zip(keys.iter()).all(is_same) {
        return;
    }
    let pressed = lifted.iter().position(|it| it == *row);
    let pressed = pressed.and_then(|at| keys.get(at)).cloned();
    let known: HashSet<_> = keys.drain(..).collect();
    let mut places = Vec::new();
    for place in 0..count {
        let key = key(place);
        if known.contains(&key) {
            if pressed.as_ref() == Some(&key) {
                *row = place;
            }
            places.push(place);
            keys.push(key);
        }
    }
    // One that went has no place, also if another row is there now.
    if pressed.is_none_or(|it| !keys.contains(&it)) {
        *row = usize::MAX;
    }
    *lifted = places.into_iter().collect();
}

/// The press that a table is under, from one frame to the next.
#[derive(Default)]
pub(super) struct Presses {
    now: RefCell<Option<Press>>,
    /// The room of the rows as it was drawn last.
    pub body: Shared<Bounds<Pixels>>,
    /// The part of it that is seen.
    pub seen: Shared<Bounds<Pixels>>,
    /// The number of rows and columns.
    count: Shared<(usize, usize)>,
}

impl Presses {
    pub fn begin(&self, at: Point<Pixels>, goes: Goes, chosen: Option<Selection>) {
        self.now.replace(Some(Press {
            start: at,
            at,
            is_on: false,
            goes,
            chosen,
            width: None,
            scrolled: Instant::now(),
            offset: px(0.),
            count: self.count.get(),
            escape: None,
        }));
    }

    /// Follows the pressed rows to their places of now, and gives up a press on
    /// what is not there any more. Then it says so.
    pub fn check(
        &self,
        rows: usize,
        columns: usize,
        key: Option<&Key>,
        can_move: impl Fn(usize) -> bool,
    ) -> bool {
        self.count.set((rows, columns));
        let mut now = self.now.borrow_mut();
        let Some(press) = now.as_mut() else {
            return false;
        };
        let is_there = match &mut press.goes {
            Goes::Choose { .. } => true,
            Goes::Size { .. } => press.count.1 == columns,
            Goes::Move { keys: None, .. } if press.count.0 != rows => false,
            Goes::Move {
                rows: lifted,
                row,
                keys,
                ..
            } => {
                let was = *row;
                if let Some((keys, key)) = keys.as_mut().zip(key) {
                    follow(lifted, row, keys, key, rows);
                }
                // One that must stay by now does.
                if !lifted.iter().all(&can_move) {
                    if let Some(keys) = keys {
                        let mut places = lifted.iter();
                        keys.retain(|_| places.next().is_some_and(&can_move));
                    }
                    *lifted = lifted.iter().filter(|it| can_move(*it)).collect();
                }
                if let Some(first) = lifted.first()
                    && !lifted.contains(*row)
                {
                    *row = first;
                }
                // A click is for the row that was pressed.
                !lifted.is_empty() && (press.is_on || *row == was)
            }
        };
        if !is_there {
            *now = None;
        }
        !is_there
    }

    pub fn lifted(&self) -> Option<Lifted> {
        let now = self.now.borrow();
        let press = now.as_ref().filter(|it| it.is_on)?;
        let Goes::Move {
            rows, row, grab, ..
        } = &press.goes
        else {
            return None;
        };
        let body = self.body.get();
        Some(Lifted {
            rows: rows.clone(),
            row: *row,
            origin: point(
                px(INSET) + press.at.x - press.start.x,
                press.at.y - *grab - body.top(),
            ),
        })
    }
}

/// All that a press needs to go on, as it was in the last frame.
pub(super) struct Follow {
    pub presses: Rc<Presses>,
    pub scroll: ScrollHandle,
    /// The height of a row on the screen.
    pub row: f32,
    pub count: usize,
    pub select: Option<Select>,
    pub movable: Option<Movable>,
    pub moves: Option<Move>,
    pub resize: Option<Resize>,
    /// Lets a click know that it is none.
    pub begins: Rc<dyn Fn()>,
}

impl Follow {
    /// A point of the window, seen from the first point of the rows.
    pub fn within(&self, at: Point<Pixels>) -> Point<Pixels> {
        let body = self.presses.body.get();
        point(
            at.x - body.left(),
            at.y - body.top() - self.scroll.offset().y,
        )
    }

    /// The rows from one height to another: that of the first, and of the other.
    fn touched(&self, from: Pixels, to: Pixels) -> Option<(usize, usize)> {
        let row = |y: Pixels| ((f32::from(y) - ABOVE) / self.row).floor();
        let (first, last) = (row(from.min(to)), row(from.max(to)));
        if self.count == 0 || last < 0. || first >= self.count as f32 {
            return None;
        }
        let end = self.count - 1;
        let (first, last) = (first.max(0.) as usize, (last as usize).min(end));
        Some(if from <= to {
            (first, last)
        } else {
            (last, first)
        })
    }

    /// The place between two rows where those on their way would go.
    pub fn place(&self) -> Option<usize> {
        let now = self.presses.now.borrow();
        let press = now.as_ref().filter(|it| it.is_on)?;
        if !matches!(press.goes, Goes::Move { .. }) {
            return None;
        }
        if !self.presses.seen.get().contains(&press.at) {
            return None;
        }
        let y = f32::from(self.within(press.at).y) - ABOVE;
        let place = ((y / self.row).round().max(0.) as usize).min(self.count);
        let can_move = |row: usize| self.movable.as_ref().is_none_or(|it| it(row));
        let is_beside = place > 0 && can_move(place - 1) || place < self.count && can_move(place);
        is_beside.then_some(place)
    }

    fn moved(&self, event: &MouseMoveEvent, window: &mut Window, cx: &mut App) {
        {
            let mut now = self.presses.now.borrow_mut();
            let Some(press) = now.as_mut() else { return };
            // The release was somewhere else, or the app drags what is in a cell.
            let is_over = event.pressed_button != Some(MouseButton::Left) || cx.has_active_drag();
            if is_over {
                *now = None;
                window.refresh();
                return;
            }
            press.at = event.position;
            if !press.is_on {
                if (press.at - press.start).magnitude() < SLACK {
                    return;
                }
                press.is_on = true;
                press.scrolled = Instant::now();
                if matches!(press.goes, Goes::Move { .. }) {
                    let presses = Rc::downgrade(&self.presses);
                    press.escape = Some(cx.intercept_keystrokes(move |event, window, cx| {
                        if event.keystroke.key != "escape" {
                            return;
                        }
                        let press = presses.upgrade().and_then(|it| it.now.take());
                        if press.is_some() {
                            window.refresh();
                            cx.stop_propagation();
                        }
                    }));
                }
                (self.begins)();
            }
        }
        self.update(window, cx);
        window.refresh();
        cx.stop_propagation();
    }

    /// Tells the app what is new.
    fn update(&self, window: &mut Window, cx: &mut App) {
        let mut now = self.presses.now.borrow_mut();
        let Some(press) = now.as_mut().filter(|it| it.is_on) else {
            return;
        };
        press.offset = self.scroll.offset().y;
        match &press.goes {
            Goes::Choose { from, how, before } => {
                let touched = self.touched(from.y, self.within(press.at).y);
                let before = || before.clone().within(self.count);
                let next = match (how, touched) {
                    (How::Only, None) => Selection::default(),
                    (How::Only, Some((from, to))) => Selection::row(from).through(to),
                    (_, None) => before(),
                    (How::Range, Some((_, to))) => before().through(to),
                    (How::Turn, Some((from, to))) => before().turned(from, to),
                };
                if press.chosen.as_ref() == Some(&next) {
                    return;
                }
                press.chosen = Some(next.clone());
                drop(now);
                if let Some(select) = &self.select {
                    select(next, window, cx);
                }
            }
            Goes::Size {
                column,
                width,
                most,
                is_turned,
            } => {
                let by = f32::from(press.at.x - press.start.x);
                let next = if *is_turned { width - by } else { width + by };
                let next = f32::from(window.pixel_snap(px(next.clamp(NARROW, *most))));
                if press.width == Some(next) {
                    return;
                }
                let column = *column;
                press.width = Some(next);
                drop(now);
                if let Some(resize) = &self.resize {
                    resize((column, next), window, cx);
                }
            }
            Goes::Move { .. } => {}
        }
    }

    fn ended(&self, window: &mut Window, cx: &mut App) {
        // The wheel may have moved the rows since.
        self.update(window, cx);
        let place = self.place();
        let Some(press) = self.presses.now.take().filter(|it| it.is_on) else {
            return;
        };
        window.refresh();
        if let (Goes::Move { rows, .. }, Some(place), Some(moves)) =
            (press.goes, place, &self.moves)
            && !rows.is_at(place)
        {
            moves((rows, place), window, cx);
        }
    }

    /// How fast the pointer scrolls the rows beyond an end, in points a second.
    fn pull(&self) -> f32 {
        let now = self.presses.now.borrow();
        let Some(press) = now.as_ref().filter(|it| it.is_on) else {
            return 0.;
        };
        let body = self.presses.seen.get();
        let near = match press.goes {
            Goes::Choose { .. } => 0.,
            Goes::Move { .. } if body.contains(&press.at) => NEAR,
            _ => return 0.,
        };
        let above = f32::from(body.top() - press.at.y) + near;
        let below = f32::from(press.at.y - body.bottom()) + near;
        let by = if below > 0. { below } else { -above.max(0.) };
        (by * PULL).clamp(-FASTEST, FASTEST)
    }

    fn scroll(&self, window: &mut Window, cx: &mut App) {
        let pull = self.pull();
        if pull == 0. {
            return;
        }
        {
            let mut now = self.presses.now.borrow_mut();
            let Some(press) = now.as_mut() else { return };
            let since = press.scrolled.elapsed().as_secs_f32().min(0.05);
            let mut to = self.scroll.offset();
            let end = if pull > 0. {
                -self.scroll.max_offset().y
            } else {
                px(0.)
            };
            if to.y == end {
                return;
            }
            to.y = (to.y - px(pull * since)).clamp(-self.scroll.max_offset().y, px(0.));
            // In a very long table a short time may be too little for a step.
            if to != self.scroll.offset() {
                press.scrolled = Instant::now();
                self.scroll.set_offset(to);
            }
        }
        self.update(window, cx);
        window.refresh();
    }

    /// Follows the pointer from what is painted now on.
    pub fn listen(self: &Rc<Self>, window: &mut Window) {
        let this = self.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            // An element in a cell comes first, with a drag of its own.
            if phase == DispatchPhase::Bubble {
                this.moved(event, window, cx);
            }
        });
        let this = self.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, _, _| {
            // The release of the last press may have come nowhere.
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                this.presses.now.take();
            }
        });
        let this = self.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                this.ended(window, cx);
            }
        });
        let now = self.presses.now.borrow();
        let Some(press) = now.as_ref() else { return };
        if matches!(press.goes, Goes::Size { .. }) {
            window.set_window_cursor_style(CursorStyle::ResizeColumn);
        }
        let has_moved = press.is_on && press.offset != self.scroll.offset().y;
        drop(now);
        if has_moved {
            let this = self.clone();
            window.on_next_frame(move |window, cx| this.update(window, cx));
        }
        if self.pull() != 0. {
            let this = self.clone();
            window.on_next_frame(move |window, cx| this.scroll(window, cx));
        }
    }

    /// The rectangle, or the line between two rows, over the rows.
    pub fn paint(&self, body: Bounds<Pixels>, p: &Palette, window: &mut Window) {
        let top = body.top() + self.scroll.offset().y;
        let drawn = if let Some(place) = self.place() {
            let y = top + px(ABOVE + place as f32 * self.row - LINE / 2.);
            let origin = point(body.left() + px(INSET), y);
            let line = area(body.size.width - px(2. * INSET), px(LINE));
            fill(Bounds::new(origin, line), p.row_held())
        } else {
            let now = self.presses.now.borrow();
            let Some(press) = now.as_ref().filter(|it| it.is_on) else {
                return;
            };
            let Goes::Choose { from, .. } = &press.goes else {
                return;
            };
            let from = point(body.left() + from.x, top + from.y);
            let bounds = Bounds::from_corners(from.min(&press.at), from.max(&press.at));
            let (ground, edge) = (p.overlay(0.084, 0.12), p.overlay(0.232, 0.283));
            quad(
                bounds,
                px(0.),
                ground,
                px(1.),
                edge,
                gpui_kit::BorderStyle::default(),
            )
        };
        window.with_content_mask(Some(ContentMask { bounds: body }), |window| {
            window.paint_quad(drawn);
        });
    }
}
