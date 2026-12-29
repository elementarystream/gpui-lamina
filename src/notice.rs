//! What an app tells about its state: along an edge of a window, or in a box.

use crate::Glyph;
use crate::icons::{Icon, icon};
use crate::sign::Tone;
use crate::theme::{palette, size};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, px,
};

/// What is wrong, and buttons for what the user can do about it. A screen
/// reader reads it as soon as it appears.
#[derive(IntoElement)]
pub struct Notice {
    id: ElementId,
    text: SharedString,
    title: Option<SharedString>,
    tone: Tone,
    icon: Option<Glyph>,
    is_boxed: bool,
    buttons: Vec<AnyElement>,
}

impl Notice {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            title: None,
            tone: Tone::Warning,
            icon: None,
            is_boxed: false,
            buttons: Vec::new(),
        }
    }

    /// A line in bold before the text.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Without this it is a warning.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn icon(mut self, icon: impl Into<Glyph>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// A box among other contents, in place of a band from edge to edge.
    pub fn boxed(mut self) -> Self {
        self.is_boxed = true;
        self
    }

    pub fn button(mut self, button: impl IntoElement) -> Self {
        self.buttons.push(button.into_any_element());
        self
    }
}

impl RenderOnce for Notice {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let (ground, color) = self.tone.colors(&p);
        let (mark, edge, sign) = match self.tone {
            Tone::Neutral => (p.text2, p.separator, Icon::Info),
            Tone::Accent => (p.accent, p.accent_border, Icon::Info),
            Tone::Ok => (p.ok, p.ok.opacity(0.35), Icon::CircleCheck),
            Tone::Warning => (p.warn, p.warn_border, Icon::TriangleAlert),
            Tone::Danger => (p.err, p.err_border, Icon::CircleAlert),
        };
        let glyph = self.icon.unwrap_or_else(|| sign.into());
        let spoken = match &self.title {
            Some(title) => format!("{title} {}", self.text).into(),
            None => self.text.clone(),
        };
        div()
            .flex()
            .flex_none()
            .gap(px(8.))
            .map(|it| match self.is_boxed {
                true => it
                    .items_start()
                    .px(px(12.))
                    .py(px(9.))
                    .rounded(px(10.))
                    .border_1(),
                false => it
                    .items_center()
                    .min_h(px(34.))
                    .pl(px(16.))
                    .pr(px(8.))
                    .py(px(6.))
                    .border_b_1(),
            })
            .bg(ground)
            .border_color(edge)
            .text_size(px(size::SMALL))
            .line_height(px(16.))
            .text_color(color)
            .child(icon(glyph, 14., mark).when(self.is_boxed, |it| it.mt(px(1.))))
            .child(
                div()
                    .id(self.id)
                    .test_support()
                    .role(Role::Alert)
                    .aria_label(spoken)
                    .flex_1()
                    .min_w_0()
                    .children(
                        self.title
                            .map(|it| div().font_weight(FontWeight::SEMIBOLD).child(it)),
                    )
                    .child(self.text),
            )
            .children(self.buttons)
    }
}
