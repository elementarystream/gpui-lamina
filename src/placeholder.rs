//! What stands where there is nothing to show.

use crate::Glyph;
use crate::icons::{self, Spot};
use crate::theme::{palette, size};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

const TITLE: f32 = 26.;
/// The widest that the text is.
const TEXT: f32 = 400.;

/// An icon, a title and a text in the middle of its parent, and under them what
/// an app adds as children, such as a [`crate::Button`]. macOS has the same.
#[derive(IntoElement)]
pub struct Placeholder {
    id: ElementId,
    icon: Glyph,
    title: SharedString,
    text: Option<SharedString>,
    children: Vec<AnyElement>,
}

impl Placeholder {
    pub fn new(
        id: impl Into<ElementId>,
        icon: impl Into<Glyph>,
        title: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            icon: icon.into(),
            title: title.into(),
            text: None,
            children: Vec::new(),
        }
    }

    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }
}

impl ParentElement for Placeholder {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Placeholder {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let icon = icons::mark(self.icon, Spot::Empty, p.label3(), window).element;
        div()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.title.clone())
            .when_some(self.text.clone(), |it, text| it.aria_description(text))
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .px(px(20.))
            .pt(px(20.))
            .pb(px(22.))
            .text_center()
            .text_color(p.label2())
            .child(
                div()
                    .h(px(48.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon),
            )
            .child(
                div()
                    .mt(px(19.))
                    .text_size(px(TITLE))
                    .line_height(px(32.))
                    .font_weight(FontWeight::BOLD)
                    .child(self.title),
            )
            .children(self.text.map(|text| {
                div()
                    .mt(px(12.))
                    .max_w(px(TEXT))
                    .text_size(px(size::BASE))
                    .line_height(px(16.))
                    .child(text)
            }))
            .when(!self.children.is_empty(), |it| {
                let row = div().mt(px(12.)).flex().gap(px(8.));
                it.child(row.children(self.children))
            })
    }
}
