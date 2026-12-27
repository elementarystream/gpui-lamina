//! A form of a settings window: groups of rows, each with a label at its left
//! and a control at its right.

use crate::text::section_label;
use crate::theme::{palette, size};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Div, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, px,
};

const INSET: f32 = 12.;

/// A row of a [`Group`].
#[derive(IntoElement)]
pub struct Row {
    label: SharedString,
    note: Option<SharedString>,
    disabled: bool,
    /// The control gets the room that the label leaves.
    wide: bool,
    control: Option<AnyElement>,
}

impl Row {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            note: None,
            disabled: false,
            wide: false,
            control: None,
        }
    }

    /// A dimmed line under the label.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// A control that fills the row, such as a field for a path.
    pub fn wide(self, control: impl IntoElement) -> Self {
        Self {
            wide: true,
            ..self.control(control)
        }
    }

    /// A text that can only be read.
    pub fn value(self, value: impl Into<SharedString>) -> Self {
        let value = value.into();
        self.wide(ReadOnly(value))
    }
}

#[derive(IntoElement)]
struct ReadOnly(SharedString);

impl RenderOnce for ReadOnly {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .w_full()
            .text_right()
            .text_color(palette(cx).text2)
            .child(self.0)
    }
}

impl RenderOnce for Row {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let label = div()
            .map(|it| match self.wide {
                true => it.w(px(150.)).flex_none(),
                false => it.flex_1().min_w_0(),
            })
            .when(self.disabled, |it| it.text_color(p.text_disabled))
            .child(self.label)
            .when_some(self.note, |it, note| {
                it.child(
                    div()
                        .text_size(px(size::CAPTION))
                        .text_color(if self.disabled {
                            p.text_disabled
                        } else {
                            p.text3
                        })
                        .child(note),
                )
            });
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(38.))
            .px(px(INSET))
            .py(px(6.))
            .child(label)
            .when_some(self.control, |it, control| match self.wide {
                true => it.child(div().flex_1().min_w_0().child(control)),
                false => it.child(div().flex_none().child(control)),
            })
    }
}

/// Rows in a frame, with a title above and an explanation below.
#[derive(IntoElement)]
pub struct Group {
    title: SharedString,
    rows: Vec<AnyElement>,
    footer: Option<SharedString>,
}

impl Group {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            rows: Vec::new(),
            footer: None,
        }
    }

    pub fn row(mut self, row: impl IntoElement) -> Self {
        self.rows.push(row.into_any_element());
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.rows
            .extend(rows.into_iter().map(IntoElement::into_any_element));
        self
    }

    pub fn footer(mut self, footer: impl Into<SharedString>) -> Self {
        self.footer = Some(footer.into());
        self
    }
}

impl RenderOnce for Group {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let has_rows = !self.rows.is_empty();
        let rows = self.rows.into_iter().enumerate().map(|(index, row)| {
            div()
                .when(index > 0, |it| {
                    it.child(div().h(px(1.)).mx(px(INSET)).bg(p.separator))
                })
                .child(row)
        });
        let outside = |it: Div| it.px(px(INSET));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(6.))
            .child(outside(section_label(self.title, cx)))
            .when(has_rows, |it| {
                it.child(
                    div()
                        .rounded(px(10.))
                        .bg(p.tile)
                        .flex()
                        .flex_col()
                        .children(rows),
                )
            })
            .when_some(self.footer, |it, footer| {
                it.child(outside(
                    div()
                        .text_size(px(size::CAPTION))
                        .text_color(p.text3)
                        .child(footer),
                ))
            })
    }
}
