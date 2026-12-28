//! The search field.

use crate::Glyph;
use crate::control;
use crate::form::select_on_entry;
use crate::icons::{self, Icon, Spot};
use crate::theme::{palette, size};
use crate::words::words;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Entity, Focusable as _, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// The measures of AppKit, from the edges of the field.
struct Shape {
    height: f32,
    text: f32,
    line: f32,
    /// Where the glass and the text begin.
    glass: f32,
    begins: f32,
    /// How far the signs are below the middle.
    down: f32,
    /// The side of the button that clears the field, and the room beside it.
    clear: f32,
    beside: f32,
}

const NORMAL: Shape = Shape {
    height: control::HEIGHT,
    text: size::BASE,
    line: 16.,
    glass: 6.5,
    begins: 24.,
    down: 0.5,
    clear: 13.,
    beside: 5.5,
};

const SMALL: Shape = Shape {
    height: 20.,
    text: size::CAPTION,
    line: 14.,
    glass: 4.5,
    begins: 17.5,
    down: 0.,
    clear: 11.,
    beside: 3.5,
};

/// A field for what to look for, over the state of the toolkit's editor. While
/// it has a text, a button and Escape clear it.
#[derive(IntoElement)]
pub struct SearchField {
    input: Entity<InputState>,
    label: SharedString,
    width: Option<f32>,
    is_small: bool,
}

impl SearchField {
    /// `label` is what a screen reader says.
    pub fn new(input: &Entity<InputState>, label: impl Into<SharedString>) -> Self {
        Self {
            input: input.clone(),
            label: label.into(),
            width: None,
            is_small: false,
        }
    }

    /// A width in points; otherwise the field fills its parent.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// With the small text of AppKit, as above a list.
    pub fn small(mut self) -> Self {
        self.is_small = true;
        self
    }
}

/// A cross cut out of a disc. No icon of the toolkit has that.
fn clear_sign(side: f32, spot: Spot, color: Hsla, ground: Hsla, window: &Window) -> AnyElement {
    let sign = Glyph::from(Icon::CircleX).symbol("xmark.circle.fill");
    if icons::has_symbols() {
        return icons::mark(sign, spot, color, window).element;
    }
    div()
        .size(px(side))
        .rounded_full()
        .bg(color)
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .flex_none()
                .child(control::clear_cross(spot == Spot::SmallField, ground)),
        )
        .into_any_element()
}

impl RenderOnce for SearchField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let (shape, spot) = match self.is_small {
            true => (SMALL, Spot::SmallField),
            false => (NORMAL, Spot::Field),
        };
        let focus = self.input.focus_handle(cx);
        let focused = focus.is_focused(window);
        select_on_entry(&self.input, focused, window, cx);
        self.input
            .update(cx, |input, _| input.set_clean_on_escape(true));
        let radius = shape.height / 2.;
        // That of the placeholder.
        let quiet = p.bg_field.blend(p.overlay(0.46, 0.6));
        let glass = Glyph::from(Icon::Search).symbol("magnifyingglass");
        let (input, name) = (self.input.clone(), words(cx).clear);
        let clear = (!self.input.read(cx).value().is_empty()).then(|| {
            div()
                .id(("clear", self.input.entity_id()))
                .role(Role::Button)
                .aria_label(name)
                .absolute()
                .right(px(shape.beside))
                .top(px(shape.down))
                .h_full()
                .w(px(shape.clear))
                .flex()
                .items_center()
                .justify_center()
                .cursor_default()
                .child(clear_sign(shape.clear, spot, quiet, p.bg_field, window))
                // The keyboard stays in the field.
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(move |_, window, cx| {
                    input.update(cx, |input, cx| {
                        input.set_value("", window, cx);
                        input.focus(window, cx);
                    });
                })
        });
        let after = match clear.is_some() {
            true => shape.beside + shape.clear + 2.,
            false => shape.beside,
        };
        let text = Input::new(&self.input)
            .appearance(false)
            .text_size(px(shape.text))
            .line_height(px(shape.line))
            .text_color(p.control_text)
            .px(px(0.))
            .role(Role::SearchInput)
            .aria_label(self.label);
        control::round_field(radius, focused && window.is_window_active(), &p)
            .h(px(shape.height))
            .flex()
            .items_center()
            .pl(px(shape.begins))
            .pr(px(after))
            .map(|it| match self.width {
                Some(width) => it.w(px(width)).flex_none(),
                None => it.w_full(),
            })
            .child(
                div()
                    .absolute()
                    .left(px(shape.glass))
                    .top(px(shape.down))
                    .h_full()
                    .flex()
                    .items_center()
                    .child(icons::mark(glass, spot, quiet, window).element),
            )
            .child(text)
            .children(clear)
            // A press beside the text goes to it, too.
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&focus, cx);
            })
    }
}
