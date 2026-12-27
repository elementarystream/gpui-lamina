//! Small signs of a state: a word in a box, and a dot.

use crate::theme::{Palette, palette, size};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, FontWeight, Hsla, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, px,
};

/// What a sign, a notice or a line says about its subject.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Neutral,
    Accent,
    Ok,
    Warning,
    Danger,
}

impl Tone {
    /// The ground of a sign and the text on it.
    pub fn colors(self, p: &Palette) -> (Hsla, Hsla) {
        match self {
            Self::Neutral => (p.tile, p.text2),
            Self::Accent => (p.accent_tint, p.accent_text),
            Self::Ok => (p.ok_tint, p.ok_text),
            Self::Warning => (p.warn_tint, p.warn_text),
            Self::Danger => (p.err_tint, p.err_text),
        }
    }
}

/// A word in a coloured box.
#[derive(IntoElement)]
pub struct Badge {
    text: SharedString,
    tone: Tone,
}

impl Badge {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            tone: Tone::Neutral,
        }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (ground, color) = self.tone.colors(&palette(cx));
        div()
            .flex_none()
            .px(px(6.))
            .py(px(1.))
            .rounded(px(4.))
            .bg(ground)
            .text_color(color)
            .text_size(px(size::CAPTION))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .child(self.text)
    }
}

/// The dot of a state, or its ring for something that is not there yet.
#[derive(IntoElement)]
pub struct StatusDot {
    color: Hsla,
    is_hollow: bool,
}

impl StatusDot {
    pub fn new(color: Hsla) -> Self {
        Self {
            color,
            is_hollow: false,
        }
    }

    pub fn hollow(mut self, hollow: bool) -> Self {
        self.is_hollow = hollow;
        self
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .size(px(7.))
            .flex_none()
            .rounded_full()
            .map(|it| match self.is_hollow {
                true => it.border(px(1.5)).border_color(self.color),
                false => it.bg(self.color),
            })
    }
}
