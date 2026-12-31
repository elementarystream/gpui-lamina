//! Values that stand out: a number over what it is, and a share of a whole.

use crate::theme::{palette, size};
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    App, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
    relative,
};

const LARGE: f32 = 34.;
/// The mark of a legend.
const MARK: f32 = 9.;
const BAR: f32 = 4.;

/// A number and a caption under it, such as `44%` and `All cores`. Several of
/// them in a row stand on one line with `items_end`.
#[derive(IntoElement)]
pub struct Figure {
    id: ElementId,
    value: SharedString,
    unit: Option<SharedString>,
    caption: SharedString,
    color: Option<Hsla>,
    is_large: bool,
}

impl Figure {
    pub fn new(
        id: impl Into<ElementId>,
        value: impl Into<SharedString>,
        caption: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            unit: None,
            caption: caption.into(),
            color: None,
            is_large: false,
        }
    }

    /// A smaller word after the number.
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// The one that matters most.
    pub fn large(mut self) -> Self {
        self.is_large = true;
        self
    }

    /// The colour that stands for it in a graph, as a mark before the caption.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl RenderOnce for Figure {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let (text, line, under) = match self.is_large {
            true => (LARGE, 42., 0.5),
            false => (size::HEADLINE, 20., 1.),
        };
        let unit = self.unit.map(|unit| {
            // On the line of the number.
            let small = if self.is_large { 17. } else { size::CAPTION };
            let up = if self.is_large { 5.5 } else { 1.5 };
            let word = div().pb(px(up)).pl(px(2.)).text_size(px(small));
            (unit.clone(), word.line_height(px(small + 3.)).child(unit))
        });
        let (unit, word) = unit.unzip();
        let says = format!(
            "{}: {}{}{}",
            self.caption,
            self.value,
            if unit.is_some() { " " } else { "" },
            unit.unwrap_or_default()
        );
        let mark = self.color.map(|color| {
            let mark = div().flex_none().size(px(MARK)).rounded(px(2.5));
            mark.bg(color)
        });
        div()
            .id(self.id)
            .test_support()
            .role(Role::Label)
            .aria_label(says)
            .flex_none()
            .flex()
            .flex_col()
            .whitespace_nowrap()
            .child(
                div()
                    .flex()
                    .items_end()
                    .text_size(px(text))
                    .line_height(px(line))
                    .pb(px(under))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.label())
                    .child(self.value)
                    .children(word.map(|it| it.text_color(p.label2()))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .text_size(px(size::CAPTION))
                    .line_height(px(14.))
                    .text_color(p.label2())
                    .children(mark)
                    .child(self.caption),
            )
    }
}

/// A name, a value and a thin bar as long as its share. Unlike a
/// [`crate::ProgressBar`] nothing is to become full.
#[derive(IntoElement)]
pub struct Share {
    id: ElementId,
    name: SharedString,
    value: SharedString,
    part: f32,
    color: Hsla,
}

impl Share {
    /// `part` is the share, from 0 to 1.
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        value: impl Into<SharedString>,
        part: f32,
        color: Hsla,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            value: value.into(),
            part: if part.is_finite() {
                part.clamp(0., 1.)
            } else {
                0.
            },
            color,
        }
    }
}

impl RenderOnce for Share {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        // Something is seen as long as it is not nothing. The room stays.
        let least = if self.part > 0. { 2. } else { 0. };
        let bar = div()
            .mt(px(5.))
            .h(px(BAR))
            .w(relative(self.part))
            .min_w(px(least))
            .rounded(px(BAR / 2.))
            .bg(self.color);
        div()
            .id(self.id)
            .test_support()
            .role(Role::Meter)
            .aria_label(self.name.clone())
            .aria_value(self.value.clone())
            .aria_numeric_value(self.part.into())
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(1.)
            .min_w_0()
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .whitespace_nowrap()
                    .text_size(px(size::SMALL))
                    .line_height(px(16.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(p.label2())
                            .child(self.name),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.label())
                            .child(self.value),
                    ),
            )
            .child(bar)
    }
}
