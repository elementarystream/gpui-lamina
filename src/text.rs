//! Labels, tooltips and what a screen reader says.

use crate::control;
use crate::theme::{palette, size, theme};
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, ElementId, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled as _, Window, div, px,
};

/// An element with an id that the UI tests of an app can find. Without the
/// feature `test-support` of the toolkit it is the element itself.
pub(crate) type Found = gpui_kit::base::ObservedElement<gpui_kit::Stateful<Div>>;

pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}

/// Shows a text beside the pointer. A screen reader says it after the name and
/// what stands below that, unless it is the name.
pub(crate) fn tipped<E: StatefulInteractiveElement>(
    it: E,
    name: &str,
    note: Option<&str>,
    text: SharedString,
) -> E {
    let it = match note {
        _ if text == name => it,
        Some(note) if text != note => it.aria_description(format!("{note}\n{text}")),
        _ => it.aria_description(text.clone()),
    };
    it.tooltip(tip(text))
}

/// The box of a tooltip. It stands on its own only where an app places it.
#[derive(IntoElement)]
pub struct Tooltip {
    text: SharedString,
}

impl Tooltip {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into() }
    }
}

impl RenderOnce for Tooltip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let (_, outer) = control::float_edges(&p);
        let mut shadow = control::drop_shadow(outer, 0., 0.);
        shadow[0].spread_radius = px(0.5);
        shadow.extend(control::drop_shadow(p.shadow, 2., 4.));
        div()
            .max_w(px(320.))
            .px(px(6.))
            .py(px(3.))
            .rounded(px(control::RADIUS))
            .bg(p.bg_panel)
            .shadow(shadow)
            .font(theme(cx).ui_font())
            .text_size(px(size::CAPTION))
            .line_height(px(14.))
            .text_color(p.control_text)
            .child(self.text)
    }
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // Under the pointer, not on it.
        div()
            .pt(px(16.))
            .pl(px(4.))
            .child(Tooltip::new(self.0.clone()))
    }
}

/// A block that a screen reader reads as one text. Plain text of GPUI is not
/// in the accessibility tree.
pub fn said(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Found {
    div()
        .id(id)
        .test_support()
        .role(Role::Label)
        .aria_label(text)
}

/// The name of a group of values or rows.
pub fn section_label(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(size::CAPTION))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette(cx).text3)
        .child(text.into())
}

/// Korean text that wraps only between words. The line breaker may otherwise
/// break between any two syllables, so a word joiner goes between them.
pub fn keep_words(text: &str) -> String {
    let hangul =
        |c: char| matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '가'..='힣');
    let mut result = String::with_capacity(text.len());
    let mut previous = ' ';
    for c in text.chars() {
        if (hangul(previous) || hangul(c)) && !previous.is_whitespace() && !c.is_whitespace() {
            result.push('\u{2060}');
        }
        result.push(c);
        previous = c;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::keep_words;

    #[test]
    fn korean_words_hold_together() {
        assert_eq!(keep_words("되돌릴 수"), "되\u{2060}돌\u{2060}릴 수");
        assert_eq!(keep_words("HTTPS를"), "HTTPS\u{2060}를");
        assert_eq!(keep_words("Power off"), "Power off");
    }
}
