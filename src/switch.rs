//! Controls for the rows of a form: a switch, and a field for a path.

use crate::control::{self, Part, focus_ring, knob_shadow};
use crate::form::Change;
use crate::theme::palette;
use crate::words::{fill, words};
use crate::{Icon, IconButton, TextField};
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnimationExt as _, AnimationPhase, App, Div, ElementId, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, RenderOnce, Role, SharedString, SpringAnimation, SpringConfig,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, px,
};
use std::rc::Rc;

type Choose = Rc<dyn Fn(&mut Window, &mut App)>;

const WIDTH: f32 = 54.;
const HEIGHT: f32 = 24.;
const KNOB: f32 = 32.;
const MARGIN: f32 = 2.;
/// The knob slides as that of AppKit, which goes a little too far and comes
/// back. The colour changes with it.
const SLIDE: SpringConfig = SpringConfig::new(190.4, 19.9, 1.);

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
        let slide = SpringAnimation::new(SLIDE).to(on);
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
            body.child(fill(off_fill)).child(fill(on_fill)).child(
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
                it.on_click(move |_, window, cx| change(!on, window, cx))
            })
    }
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
