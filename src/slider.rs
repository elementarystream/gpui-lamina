//! A horizontal slider.

use crate::around;
use crate::control::{self, Part, focus_ring, knob_shadow};
use crate::theme::palette;
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Bounds, Context, DragMoveEvent, ElementId, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Render,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::cell::Cell;
use std::rc::Rc;

const KNOB: f32 = 20.;
const HEIGHT: f32 = 16.;
const TRACK: f32 = 6.;
/// How far an arrow key moves the knob.
const KEY_STEP: f32 = 0.05;

type Change = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// Shows a value from 0 to 1 and gives the one under the pointer.
#[derive(IntoElement)]
pub struct Slider {
    id: SharedString,
    label: SharedString,
    value: f32,
    width: f32,
    disabled: bool,
    change: Change,
}

impl Slider {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        value: f32,
        change: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: value.clamp(0., 1.),
            width: 160.,
            disabled: false,
            change: Rc::new(change),
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// What a drag of the knob carries: the slider that it belongs to.
struct Drag(SharedString);

/// The view under the pointer during a drag, which shows nothing.
struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn value_at(bounds: Bounds<Pixels>, x: Pixels) -> f32 {
    let travel = f32::from(bounds.size.width) - KNOB;
    ((f32::from(x - bounds.origin.x) - KNOB / 2.) / travel.max(1.)).clamp(0., 1.)
}

/// How far from the middle of the knob the pointer holds it, or nothing when
/// it is beside the knob.
fn hold(bounds: Bounds<Pixels>, value: f32, x: Pixels) -> Option<Pixels> {
    let travel = f32::from(bounds.size.width) - KNOB;
    let off = x - bounds.origin.x - px(value * travel + KNOB / 2.);
    (f32::from(off).abs() <= KNOB / 2.).then_some(off)
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let (focus, ring) = control::focus(self.id.clone(), !self.disabled, window, cx);
        let filled = (self.width - KNOB) * self.value;
        let bounds = window.use_keyed_state(self.id.clone(), cx, |_, _| {
            Rc::new(Cell::new(Bounds::<Pixels>::default()))
        });
        let bounds = bounds.read(cx).clone();
        let held =
            window.use_keyed_state((ElementId::from(self.id.clone()), "held"), cx, |_, _| {
                Rc::new(Cell::new(Pixels::ZERO))
            });
        let held = held.read(cx).clone();
        let line = || {
            div()
                .absolute()
                .top(px((HEIGHT - TRACK) / 2.))
                .left_0()
                .h(px(TRACK))
                .rounded(px(TRACK / 2.))
        };
        let track = line().w_full().bg(p.track);
        // It ends under the knob.
        let fill = line()
            .w(px(filled + KNOB / 2.))
            .bg(match around::is_active(window) {
                true if self.disabled => p.overlay(0.02, 0.022),
                _ => control::chosen(Part::Slider, self.disabled, &p, window).fill,
            });
        let knob = div()
            .absolute()
            .top_0()
            .left(px(filled))
            .w(px(KNOB))
            .h(px(HEIGHT))
            .rounded(px(HEIGHT / 2.))
            // Opaque, else the track shows through.
            .bg(p.bg.blend(p.knob))
            .shadow(knob_shadow())
            .when(ring, |it| it.child(focus_ring(HEIGHT / 2., &p)));
        let measured = bounds.clone();
        div()
            .on_children_prepainted(move |children: Vec<Bounds<Pixels>>, _, _| {
                measured.set(children.first().copied().unwrap_or_default());
            })
            .id(self.id.clone())
            .test_support()
            .role(Role::Slider)
            .aria_label(self.label)
            .track_focus(&focus)
            .aria_numeric_value(self.value.into())
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(1.)
            .aria_disabled(self.disabled)
            .w(px(self.width))
            .h(px(HEIGHT))
            .flex_none()
            .rounded_full()
            .child(
                div()
                    .relative()
                    .size_full()
                    .child(track)
                    .child(fill)
                    .child(knob),
            )
            .when(!self.disabled, |it| {
                let (value, id) = (self.value, self.id.clone());
                let (press, drag, key) = (self.change.clone(), self.change.clone(), self.change);
                let (pressed, holds) = (bounds.clone(), held.clone());
                it.on_mouse_down(
                    MouseButton::Left,
                    move |event: &MouseDownEvent, window, cx| {
                        let (bounds, x) = (pressed.get(), event.position.x);
                        let off = hold(bounds, value, x);
                        holds.set(off.unwrap_or_default());
                        // A press on the knob leaves it where it is.
                        if off.is_none() {
                            press(value_at(bounds, x), window, cx);
                        }
                    },
                )
                .on_drag(Drag(self.id), |_, _, _, cx| cx.new(|_| Nothing))
                .on_drag_move(move |event: &DragMoveEvent<Drag>, window, cx| {
                    if event.drag(cx).0 == id {
                        let x = event.event.position.x;
                        drag(value_at(bounds.get(), x - held.get()), window, cx);
                    }
                })
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let step = match event.keystroke.key.as_str() {
                        "left" | "down" => -KEY_STEP,
                        "right" | "up" => KEY_STEP,
                        _ => return,
                    };
                    key((value + step).clamp(0., 1.), window, cx);
                    cx.stop_propagation();
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{point, size};

    #[test]
    fn a_knob_held_off_its_middle_does_not_jump() {
        let bounds = Bounds::new(point(px(100.), px(0.)), size(px(120.), px(HEIGHT)));
        assert_eq!(hold(bounds, 0.5, px(160.)), Some(px(0.)));
        assert_eq!(hold(bounds, 0.5, px(167.)), Some(px(7.)));
        assert_eq!(value_at(bounds, px(167.) - px(7.)), 0.5);
        assert_eq!(hold(bounds, 0.5, px(171.)), None);
    }

    #[test]
    fn the_middle_of_the_knob_follows_the_pointer() {
        let bounds = Bounds::new(point(px(100.), px(0.)), size(px(120.), px(HEIGHT)));
        assert_eq!(value_at(bounds, px(110.)), 0.);
        assert_eq!(value_at(bounds, px(160.)), 0.5);
        assert_eq!(value_at(bounds, px(210.)), 1.);
        assert_eq!(value_at(bounds, px(0.)), 0.);
        assert_eq!(value_at(bounds, px(999.)), 1.);
    }
}
