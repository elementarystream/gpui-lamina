//! What an app tells and leaves standing: in a panel under what it is about,
//! or over a corner of the contents.

use crate::control::{Float, float};
use crate::icons::{Icon, icon};
use crate::popover::RADIUS;
use crate::sign::Tone;
use crate::theme::{palette, size};
use crate::{Glyph, IconButton};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A title, a text and what the user can do. The frame round it is that of a
/// panel; [`Floating`] brings one along.
#[derive(IntoElement)]
pub struct Message {
    id: SharedString,
    title: SharedString,
    text: SharedString,
    tone: Tone,
    icon: Option<Glyph>,
    is_next: bool,
    close: Option<(Glyph, SharedString, Click)>,
    buttons: Vec<AnyElement>,
}

impl Message {
    pub fn new(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            text: text.into(),
            tone: Tone::Neutral,
            icon: None,
            is_next: false,
            close: None,
            buttons: Vec::new(),
        }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Without this the tone chooses it.
    pub fn icon(mut self, icon: impl Into<Glyph>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Whether another message is above it.
    pub fn next(mut self, next: bool) -> Self {
        self.is_next = next;
        self
    }

    /// A button at the corner that puts the message away.
    pub fn on_close(
        mut self,
        icon: impl Into<Glyph>,
        label: impl Into<SharedString>,
        close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.close = Some((icon.into(), label.into(), Box::new(close)));
        self
    }

    pub fn button(mut self, button: impl IntoElement) -> Self {
        self.buttons.push(button.into_any_element());
        self
    }
}

impl RenderOnce for Message {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let (mark, sign) = match self.tone {
            Tone::Neutral => (p.text3, Icon::Info),
            Tone::Accent => (p.accent_text, Icon::Info),
            Tone::Ok => (p.ok, Icon::Check),
            Tone::Warning => (p.warn, Icon::CircleAlert),
            Tone::Danger => (p.err, Icon::CircleAlert),
        };
        let glyph = self.icon.unwrap_or_else(|| sign.into());
        let spoken = format!("{}. {}", self.title, self.text);
        let close = self.close.map(|(icon, label, close)| {
            let id = SharedString::from(format!("{}-close", self.id));
            let button = IconButton::new(id, icon, label).small().on_click(close);
            div().flex_none().mt(px(-3.)).mr(px(-4.)).child(button)
        });
        let title = div()
            .flex()
            .items_start()
            .gap(px(9.))
            .child(div().flex_none().mt(px(1.)).child(icon(glyph, 16., mark)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(18.))
                    .child(self.title),
            )
            .children(close);
        let text = div()
            .pl(px(25.))
            .text_size(px(size::SMALL))
            .line_height(px(17.))
            .text_color(p.text2)
            .child(self.text);
        let buttons = (!self.buttons.is_empty()).then(|| {
            div()
                .mt(px(2.))
                .flex()
                .justify_end()
                .gap(px(6.))
                .children(self.buttons)
        });
        div()
            .id(self.id)
            .test_support()
            .role(Role::Alert)
            .aria_label(spoken)
            .px(px(14.))
            .py(px(12.))
            .flex()
            .flex_col()
            .gap(px(7.))
            .text_size(px(size::BASE))
            .text_color(p.text)
            .when(self.is_next, |it| it.border_t_1().border_color(p.separator))
            .child(title)
            .child(text)
            .children(buttons)
    }
}

/// The frame of a panel that nothing opened, so it has no arrow. The app puts
/// it where it belongs, for example with `absolute`.
#[derive(IntoElement)]
pub struct Floating {
    id: ElementId,
    width: f32,
    children: Vec<AnyElement>,
}

impl Floating {
    pub fn new(id: impl Into<ElementId>, width: f32) -> Self {
        Self {
            id: id.into(),
            width,
            children: Vec::new(),
        }
    }
}

impl ParentElement for Floating {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Floating {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let body = div()
            .id(self.id)
            .test_support()
            .occlude()
            .w(px(self.width))
            .overflow_x_hidden()
            .children(self.children);
        let panel = float(body, Float::Panel, RADIUS, 1., &p);
        // Its width stays where a parent would stretch it.
        div().flex().items_start().child(panel)
    }
}
