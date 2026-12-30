//! The search field.

use crate::Glyph;
use crate::around;
use crate::control;
use crate::form::select_on_entry;
use crate::icons::{self, Icon, Spot};
use crate::theme::{size, theme};
use crate::words::words;
use gpui_kit::TestSupportExt as _;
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
    /// Whether it is a capsule of glass, as in a toolbar.
    in_bar: bool,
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
    in_bar: false,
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
    in_bar: false,
};

const IN_BAR: Shape = Shape {
    height: control::GLASS,
    text: size::BASE,
    line: 16.,
    glass: 10.5,
    begins: 32.,
    down: 0.,
    clear: 13.,
    beside: 11.,
    in_bar: true,
};

/// A field for what to look for, over the state of the toolkit's editor. While
/// it has a text, a button and Escape clear it.
#[derive(IntoElement)]
pub struct SearchField {
    input: Entity<InputState>,
    label: SharedString,
    width: Option<f32>,
    is_small: bool,
    in_bar: bool,
    /// How much of what is in it is to be seen.
    opacity: f32,
    disabled: bool,
}

impl SearchField {
    /// `label` is what a screen reader says.
    pub fn new(input: &Entity<InputState>, label: impl Into<SharedString>) -> Self {
        Self {
            input: input.clone(),
            label: label.into(),
            width: None,
            is_small: false,
            in_bar: false,
            opacity: 1.,
            disabled: false,
        }
    }

    /// A width in points; otherwise the field fills its parent.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// As in a toolbar.
    pub(crate) fn in_bar(mut self) -> Self {
        self.in_bar = true;
        self
    }

    pub(crate) fn faded(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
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
        let p = theme(cx).palette;
        let (shape, spot) = match (self.in_bar, self.is_small) {
            (true, _) => (IN_BAR, Spot::Field),
            (false, true) => (SMALL, Spot::SmallField),
            (false, false) => (NORMAL, Spot::Field),
        };
        let focus = self.input.focus_handle(cx);
        let focused = focus.is_focused(window) && !self.disabled;
        select_on_entry(&self.input, focused, window, cx);
        self.input
            .update(cx, |input, _| input.set_clean_on_escape(true));
        let radius = shape.height / 2.;
        // That of the placeholder.
        let (quiet, ground) = match shape.in_bar {
            true => (p.bg.blend(p.glass).blend(p.overlay(0.5, 0.52)), p.glass),
            false => (p.bg_field.blend(p.overlay(0.46, 0.6)), p.bg_field),
        };
        let ink = match (self.disabled, shape.in_bar && !focused) {
            // The toolkit halves it.
            (true, _) => p.text_disabled.alpha(2. * p.text_disabled.a),
            // As in a toolbar of the system while the keyboard is elsewhere.
            (false, true) => quiet,
            (false, false) => p.control_text,
        };
        let glass = Glyph::from(Icon::Search);
        let (input, name) = (self.input.clone(), words(cx).clear);
        let has_text = !self.input.read(cx).value().is_empty();
        let can_clear = !self.disabled;
        let signs = match self.disabled {
            true => quiet.opacity(0.5),
            false => quiet,
        };
        let clear = has_text.then(|| {
            div()
                .id(("clear", self.input.entity_id()))
                .test_support()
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
                .child(clear_sign(shape.clear, spot, signs, ground, window))
                .when(can_clear, |it| {
                    it
                        // The keyboard stays in the field.
                        .on_mouse_down(MouseButton::Left, |_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click(move |_, window, cx| {
                            input.update(cx, |input, cx| {
                                // As typed, so the app hears of it.
                                input.replace_all("", window, cx);
                                input.focus(window, cx);
                            });
                        })
                })
        });
        let after = match clear.is_some() {
            true => shape.beside + shape.clear + 2.,
            false => shape.beside,
        };
        let room = shape.begins + after;
        let tight = self.width.map_or(1., |it| (it / room).min(1.));
        let text = Input::new(&self.input)
            .appearance(false)
            .text_size(px(shape.text))
            .line_height(px(shape.line))
            .text_color(ink)
            .disabled(self.disabled)
            .px(px(0.))
            .role(Role::SearchInput)
            .aria_label(self.label);
        let field = match shape.in_bar {
            true => control::glass_plate(div().relative(), radius, &p, window),
            false => control::round_field(radius, focused && around::is_active(window), &p),
        };
        around::takes_press(field)
            .h(px(shape.height))
            .flex()
            .items_center()
            // Also narrower than this room while it opens or closes in a bar.
            .pl(px(shape.begins * tight))
            .pr(px(after * tight))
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
                    .opacity(self.opacity)
                    .child(icons::mark(glass, spot, signs, window).element),
            )
            .child(div().flex_1().min_w_0().opacity(self.opacity).child(text))
            .children(clear)
            // A press beside the text goes to it, too.
            .when(!self.disabled, |it| {
                it.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.focus(&focus, cx);
                    if shape.in_bar {
                        // It would move the window.
                        cx.stop_propagation();
                    }
                })
            })
    }
}
