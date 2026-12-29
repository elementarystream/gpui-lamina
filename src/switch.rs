//! Controls for the rows of a form: a switch, and a field for a path.

use crate::control::{self, Part, drop_shadow, focus_ring, knob_shadow};
use crate::form::Change;
use crate::motion::Lens;
use crate::theme::{Palette, palette};
use crate::words::{fill, words};
use crate::{Icon, IconButton, TextField};
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnimationExt as _, AnimationPhase, App, Bounds, BoxShadow, DispatchPhase, Div, ElementId,
    Entity, Hsla, InteractiveElement as _, IntoElement, MouseButton, MouseMoveEvent,
    ParentElement as _, Pixels, RenderOnce, Role, SharedString, SpringAnimation, SpringConfig,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, black, canvas, div, hsla, px,
    white,
};
use std::rc::Rc;
use std::time::Instant;

type Choose = Rc<dyn Fn(&mut Window, &mut App)>;

const WIDTH: f32 = 54.;
const HEIGHT: f32 = 24.;
const KNOB: f32 = 32.;
const MARGIN: f32 = 2.;
/// The knob slides as that of AppKit, which goes a little too far and comes
/// back. The colour changes with it.
const SLIDE: SpringConfig = SpringConfig::new(190.4, 19.9, 1.);

/// The knob while it is held down, and how far it is from the end of the track
/// to what shows of that in it.
const LENS: (f32, f32) = (50., 30.);
const LENS_EDGE: f32 = 9.25;
const LENS_TRACK: f32 = 18.;

/// How much the track darkens under the lens, or lightens in the dark.
const TINT: (f32, f32) = (0.09, 0.12);

/// A press on a switch, from when the button of the mouse went down on.
#[derive(Default)]
struct Press {
    down: Option<Instant>,
    up: Option<Instant>,
    /// Where the pointer sent the knob, if it left it.
    to: Option<bool>,
    /// How the lens of the press before looked then.
    from: Lens,
}

impl Press {
    fn is_held(&self) -> bool {
        self.down.is_some() && self.up.is_none()
    }

    /// Ends it, and tells where the pointer sent the knob.
    fn end(&mut self) -> Option<bool> {
        if self.is_held() {
            self.up = Some(Instant::now());
        }
        self.to.take()
    }

    /// How the knob looks now, and whether that still changes.
    fn lens(&self) -> (Lens, bool) {
        let Some(down) = self.down else {
            return (Lens::default(), false);
        };
        let since = down.elapsed();
        let held = self.up.map(|it| it - down);
        let moves = since < held.map_or(Lens::COMES, |it| it + Lens::GOES);
        (Lens::at(since, held, self.from), moves)
    }
}

/// Where the pointer sends the knob: to the other end once it left the knob on
/// that side. `x` is its place in the switch.
fn sent(on: bool, x: f32) -> bool {
    match on {
        true => x >= WIDTH - MARGIN - KNOB,
        false => x > MARGIN + KNOB,
    }
}

/// What the knob throws round it. That of the lens is wide and soft, and in the
/// dark it is a glow.
fn shadows(look: Lens, p: &Palette) -> Vec<BoxShadow> {
    let mut all = knob_shadow();
    for it in &mut all {
        it.color.a *= 1. - look.grown;
    }
    let lens = match p.is_dark() {
        true => drop_shadow(white().opacity(0.065 * look.grown), 6., 5.),
        false => drop_shadow(black().opacity(0.12 * look.grown), 8., 7.),
    };
    all.extend(lens);
    all
}

/// The knob as a lens over the track: it shows the ground round its edge, and
/// the end of the track smaller in the middle.
fn lens(at: AnimationPhase, look: Lens, track: [Hsla; 2], knob: Hsla, p: &Palette) -> Div {
    let between = |from: f32, to: f32| from + (to - from) * look.grown;
    let (width, height) = (between(KNOB, LENS.0), between(HEIGHT - 2. * MARGIN, LENS.1));
    let middle = at.interpolate(MARGIN + KNOB / 2., WIDTH - MARGIN - KNOB / 2.);
    let radius = height / 2.;
    let ground = p.bg.blend(p.overlay(0.01, 0.07));
    let layer = || div().absolute().inset_0().rounded(px(radius));
    let rim = match p.is_dark() {
        true => hsla(0.5, 0.1, 0.6, 0.45),
        false => hsla(0.57, 0.45, 0.6, 0.5),
    };
    let inner = div()
        .absolute()
        .top(px((height - LENS_TRACK) / 2.))
        .h(px(LENS_TRACK))
        .left(px(at.interpolate(LENS_EDGE, 0.5)))
        .right(px(at.interpolate(0.5, LENS_EDGE)))
        .rounded(px(LENS_TRACK / 2.))
        .bg(ground
            .blend(track[0])
            .blend(track[1])
            .blend(p.overlay(0.07, 0.07)));
    div()
        .absolute()
        .left(px(middle - width / 2.))
        .top(px((HEIGHT - height) / 2.))
        .w(px(width))
        .h(px(height))
        .child(control::shadow_around(radius, shadows(look, p)))
        .child(layer().opacity(look.ring).bg(ground).child(inner))
        .child(layer().bg(knob.opacity(1. - look.clear)))
        .child(
            layer()
                .border_color(rim.opacity(look.clear))
                .border(px(0.5)),
        )
}

/// A switch without a label, for the end of a row that has one.
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    label: SharedString,
    on: bool,
    disabled: bool,
    change: Change<bool>,
}

impl Switch {
    /// `label` is what a screen reader says.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on: bool,
        change: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on,
            disabled: false,
            change: Rc::new(change),
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let (focus, ring) = control::focus(self.id.clone(), !self.disabled, window, cx);
        let (on, change) = (self.on, self.change);
        let press = window.use_keyed_state((self.id.clone(), "press"), cx, |_, _| Press::default());
        if self.disabled && press.read(cx).is_held() {
            // Nothing tells of the end of this press any more.
            press.update(cx, |it, _| it.end());
        }
        let (look, moves) = match cx.reduce_motion() {
            true => (Lens::default(), false),
            false => press.read(cx).lens(),
        };
        if moves {
            window.request_animation_frame();
        }
        let slide = SpringAnimation::new(SLIDE).to(press.read(cx).to.unwrap_or(on));
        let on_fill = control::chosen(Part::Toggle, self.disabled, &p, window).fill;
        let off_fill = p.toggle.opacity(if self.disabled { 0.5 } else { 1. });
        let knob_height = HEIGHT - 2. * MARGIN;
        let body = move |body: Div, at: AnimationPhase| {
            let part = at.0.clamp(0., 1.);
            let (off_fill, on_fill) = (off_fill.opacity(1. - part), on_fill.opacity(part));
            // Opaque, else its shadow shows through.
            let knob = p.bg.blend(off_fill).blend(on_fill).blend(p.knob);
            let fill = |color| {
                div()
                    .absolute()
                    .size_full()
                    .rounded(px(HEIGHT / 2.))
                    .bg(color)
            };
            let body = body.child(fill(off_fill)).child(fill(on_fill));
            if look != Lens::default() {
                let tint = p.overlay(TINT.0, TINT.1);
                let body = body.child(fill(tint.opacity(look.grown)));
                return body.child(lens(at, look, [off_fill, on_fill], knob, &p));
            }
            body.child(
                div()
                    .absolute()
                    .top(px(MARGIN))
                    .left(px(at.interpolate(MARGIN, WIDTH - KNOB - MARGIN)))
                    .w(px(KNOB))
                    .h(px(knob_height))
                    .rounded(px(knob_height / 2.))
                    .bg(knob)
                    .shadow(knob_shadow()),
            )
        };
        div()
            .id(self.id)
            .test_support()
            .role(Role::Switch)
            .aria_label(self.label)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .aria_disabled(self.disabled)
            .relative()
            .flex_none()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .rounded(px(HEIGHT / 2.))
            .track_focus(&focus)
            .child(
                div()
                    .size_full()
                    .relative()
                    .with_spring("slide", slide, body),
            )
            .when(ring, |it| it.child(focus_ring(HEIGHT / 2., &p)))
            .when(!self.disabled, |it| {
                let (pressed, clicked, left) = (press.clone(), press.clone(), press.clone());
                let changed = change.clone();
                it.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    pressed.update(cx, |it, _| {
                        *it = Press {
                            down: Some(Instant::now()),
                            from: it.lens().0,
                            ..Press::default()
                        };
                    });
                    window.refresh();
                })
                .on_click(move |_, window, cx| {
                    let to = clicked.update(cx, |it, _| it.end()).unwrap_or(!on);
                    if to != on {
                        change(to, window, cx);
                    }
                    window.refresh();
                })
                // The pointer can be let go anywhere after it sent the knob.
                .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                    if !left.read(cx).is_held() {
                        return;
                    }
                    let to = left.update(cx, |it, _| it.end());
                    if let Some(to) = to.filter(|it| *it != on) {
                        changed(to, window, cx);
                    }
                    window.refresh();
                })
                .child(follow(press, on))
            })
    }
}

/// Sends the knob after the pointer while it is held, also outside of the
/// switch.
fn follow(press: Entity<Press>, on: bool) -> impl IntoElement {
    let listen = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !press.read(cx).is_held() || !event.dragging() {
                return;
            }
            let now = press.read(cx).to.unwrap_or(on);
            let to = sent(now, f32::from(event.position.x - bounds.left()));
            if to != now {
                press.update(cx, |it, _| it.to = Some(to));
                window.refresh();
            }
        });
    };
    canvas(|_, _, _| {}, listen)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}

/// A text field for a path, and a button that opens a dialog for it.
#[derive(IntoElement)]
pub struct PathField {
    input: Entity<InputState>,
    label: SharedString,
    is_wrong: bool,
    disabled: bool,
    shown: Option<SharedString>,
    choose: Choose,
}

impl PathField {
    pub fn new(
        input: &Entity<InputState>,
        label: impl Into<SharedString>,
        choose: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            input: input.clone(),
            label: label.into(),
            is_wrong: false,
            disabled: false,
            shown: None,
            choose: Rc::new(choose),
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl PathField {
    /// Whether there is nothing of use at the path.
    pub fn wrong(mut self, wrong: bool) -> Self {
        self.is_wrong = wrong;
        self
    }

    /// As [`TextField::shown`].
    pub fn shown(mut self, text: impl Into<SharedString>) -> Self {
        self.shown = Some(text.into());
        self
    }
}

impl RenderOnce for PathField {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let choose = self.choose;
        let name = fill(&words(cx).choose, &self.label);
        let id = ("choose", self.input.entity_id());
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(
                div().flex_1().min_w_0().child(
                    TextField::new(&self.input, self.label.clone())
                        .wrong(self.is_wrong)
                        .when_some(self.shown, TextField::shown)
                        .disabled(self.disabled),
                ),
            )
            .child(
                IconButton::new(id, Icon::Folder, name)
                    .disabled(self.disabled)
                    .on_click(move |_, window, cx| choose(window, cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::sent;

    #[test]
    fn a_pointer_that_leaves_the_knob_sends_it() {
        assert!(!sent(false, 30.) && sent(false, 35.));
        assert!(sent(true, 21.) && !sent(true, 19.));
        // Beside the switch as in it.
        assert!(!sent(false, -40.) && sent(true, 90.));
    }
}
