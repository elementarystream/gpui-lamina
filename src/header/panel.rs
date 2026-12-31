//! The panel under a button of the header. GPUI lays out and draws its
//! contents in both forms of the header; the frame round them with its arrow
//! is a popover of the system or drawn here.

use super::drawn::Spots;
use super::{HEIGHT, HeaderPanel, State};
use crate::control;
use crate::menu;
use crate::motion::{Kind, Look, Stage, gently};
use crate::platform::header::Bar;
use crate::popover::{Arrow, Layer, beside, cover, framed};
use crate::theme::{palette, size};
use gpui_kit::TestSupportExt as _;
use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::{
    AnyElement, App, Bounds, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseDownEvent, ParentElement as _, Pixels, Point, Role, SharedString, Size,
    StatefulInteractiveElement as _, Styled as _, Window, deferred, div, point, px,
};
use std::cell::Cell;
use std::rc::Rc;

/// Between the header and the panel, for a part of the arrow.
const GAP: f32 = 5.;
/// The least room between the panel and the lower edge of the window.
const MARGIN: f32 = 8.;

/// The panel that is open.
pub(super) struct Open {
    id: SharedString,
    focus: FocusHandle,
    /// Where the keyboard was before.
    before: Option<FocusHandle>,
    /// Whether it had the keyboard yet.
    entered: Rc<Cell<bool>>,
    /// How it comes and goes where it is drawn.
    stage: Rc<Stage>,
}

/// Where the panel is, in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PanelSpot {
    pub origin: Point<Pixels>,
    /// The middle of the arrow. The system does not always tell it.
    pub arrow: Option<Pixels>,
    /// Whether the panel is above what opened it.
    pub is_above: bool,
}

/// Notes which panel is open, and gives the keyboard back after the last one.
pub(super) fn follow(
    state: &Entity<State>,
    panel: Option<&(SharedString, HeaderPanel)>,
    window: &mut Window,
    cx: &mut App,
) {
    let id = panel.map(|it| &it.0);
    if state.read(cx).open.as_ref().map(|it| &it.id) == id {
        return;
    }
    let last = state.update(cx, |state, _| state.open.take());
    let had_focus = |it: &Open, window: &Window, cx: &App| it.focus.contains_focused(window, cx);
    let before = match last {
        Some(last) if had_focus(&last, window, cx) => last.before,
        _ => window.focused(cx),
    };
    match id {
        Some(id) => {
            let open = Open {
                id: id.clone(),
                focus: cx.focus_handle(),
                before,
                entered: Rc::default(),
                stage: Rc::default(),
            };
            state.update(cx, |state, _| state.open = Some(open));
        }
        None => {
            if let Some(before) = before {
                window.defer(cx, move |window, cx| {
                    control::give_back(&before, window, cx)
                });
            }
        }
    }
}

/// What gets the keyboard when the panel opens.
fn first(panel: &HeaderPanel, open: &Open) -> Option<FocusHandle> {
    let first = panel.focus.clone().unwrap_or_else(|| open.focus.clone());
    (!panel.stays).then_some(first)
}

/// The contents, with what both forms need. `leaves` tells whether a press
/// outside of the panel closes it.
fn body(
    panel: HeaderPanel,
    open: &Open,
    leaves: impl Fn(&MouseDownEvent, &Window) -> bool + 'static,
    window_height: Pixels,
    cx: &App,
) -> AnyElement {
    let p = palette(cx);
    let (escape, outside) = (panel.close.clone(), panel.close);
    let room = window_height - px(HEIGHT + GAP + MARGIN);
    let stays = panel.stays;
    div()
        .id("panel")
        .test_support()
        .role(Role::Dialog)
        .occlude()
        .w(px(panel.width))
        .max_h(room.max(px(100.)))
        .overflow_y_scroll()
        .text_size(px(size::BASE))
        .text_color(p.text)
        .on_mouse_down_out(move |event, window, cx| {
            if !stays && !menu::takes_press(window, cx) && leaves(event, window) {
                outside(window, cx);
            }
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if control::cancels(&event.keystroke) {
                escape(window, cx);
                cx.stop_propagation();
            }
        })
        .child(panel.content)
        .children(open.stage.goes().then(cover))
        // Tab goes round in the panel, so that Escape still reaches it.
        .focus_trap("panel", &open.focus)
        .into_any_element()
}

/// Lets the panel go on its stage when it closes, whatever closes it.
pub(super) fn go_gently(panel: &mut HeaderPanel, state: &Entity<State>, cx: &App) {
    let Some(open) = &state.read(cx).open else {
        return;
    };
    let back = {
        let (focus, before) = (open.focus.clone(), open.before.clone());
        move |window: &mut Window, cx: &mut App| {
            if let Some(before) = &before
                && focus.contains_focused(window, cx)
            {
                control::give_back(before, window, cx);
            }
        }
    };
    panel.close = gently(&open.stage, Kind::Popover, back, panel.close.clone());
}

pub(super) fn drawn(
    (id, panel): (SharedString, HeaderPanel),
    spots: Spots,
    state: &Entity<State>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let p = palette(cx);
    let Some(open) = &state.read(cx).open else {
        return div().into_any_element();
    };
    let first = first(&panel, open);
    let entered = open.entered.clone();
    let leaves = {
        let (id, spots) = (id.clone(), spots.clone());
        move |event: &MouseDownEvent, _: &Window| {
            spots.leave(&id, event.position);
            true
        }
    };
    let look = open.stage.look(Kind::Popover, window, cx);
    let height = control::window_area(window).size.height;
    let body = body(panel, open, leaves, height, cx);
    let (child, frame) = framed(body, look, &p);
    let layer = Layer {
        child,
        frame,
        system_frame: None,
        is_beyond: false,
        look,
        place: Box::new(move |_, size, window, _| {
            let button = spots.of(&id)?;
            Some(under(button, size, control::window_area(window)))
        }),
        painted: Box::new(|| {}),
        arrow: Arrow::new(&p),
        first,
        entered,
    };
    deferred(layer).with_priority(1).into_any_element()
}

pub(super) fn native(
    (id, panel): (SharedString, HeaderPanel),
    bar: Bar,
    state: &Entity<State>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let Some(open) = &state.read(cx).open else {
        return div().into_any_element();
    };
    let first = first(&panel, open);
    let entered = open.entered.clone();
    let (placed, painted, away) = (bar.clone(), bar.clone(), bar.clone());
    // A press that the window did not see, as one in a file dialog, comes from
    // far outside. So does the news that the window went away.
    let leaves = move |event: &MouseDownEvent, _: &Window| {
        event.position.x > px(-100_000.) || away.is_away()
    };
    // The contents wait for the frame, which the system lets grow.
    let look = match bar.frame_since(&id) {
        Some(came) => {
            let (look, left) = open.stage.look_in_place(came, Kind::Popover, window, cx);
            if open.stage.goes() {
                // Both fade where they are. The system would let its frame go
                // by itself too, but it moves the contents to another place.
                bar.fade(left);
            }
            look
        }
        None => Look::STILL,
    };
    let height = control::window_area(window).size.height;
    let body = body(panel, open, leaves, height, cx);
    let layer = Layer {
        child: div().opacity(look.opacity).child(body).into_any_element(),
        place: Box::new(move |_, size, _, _| placed.panel(size)),
        system_frame: Some(Kind::LARGEST),
        look,
        painted: Box::new(move || painted.painted()),
        first,
        entered,
        ..Layer::default()
    };
    // On a surface above the window, and with it above the popover.
    deferred(layer)
        .with_priority(1)
        .beyond_window()
        .into_any_element()
}

/// The place of a panel under a button: with its middle below that of the
/// button, as far as the window has room.
fn under(button: Bounds<Pixels>, panel: Size<Pixels>, window: Bounds<Pixels>) -> PanelSpot {
    let middle = button.center();
    let from = window.left();
    let (left, arrow) = beside(middle.x - from, panel.width, window.size.width);
    PanelSpot {
        origin: point(from + left, middle.y + px(HEIGHT / 2. + GAP)),
        arrow: Some(from + arrow),
        is_above: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::size;

    fn place(x: f32) -> (f32, f32, f32) {
        let button = Bounds::new(point(px(x - 17.), px(9.)), size(px(34.), px(34.)));
        let window = Bounds::new(Default::default(), size(px(1000.), px(600.)));
        let spot = under(button, size(px(300.), px(200.)), window);
        let arrow = spot.arrow.unwrap();
        (spot.origin.x.into(), spot.origin.y.into(), arrow.into())
    }

    #[test]
    fn a_panel_is_under_the_middle_of_its_button() {
        assert_eq!(place(500.), (350., 57., 500.));
    }

    #[test]
    fn a_panel_stays_in_the_window_and_its_arrow_off_the_corners() {
        assert_eq!(place(900.), (692., 57., 900.));
        assert_eq!(place(980.), (692., 57., 992. - 34.7));
        assert_eq!(place(20.), (8., 57., 8. + 34.7));
    }
}
