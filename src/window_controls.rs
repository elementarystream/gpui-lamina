//! The three buttons of a window that has no title bar of the system, with the
//! measures and the colours of macOS 26.

use crate::control;
use crate::text::Found;
use crate::theme::palette;
use crate::words::words;
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, black, div, px, rgb,
};

const SIDE: f32 = 14.;
const GAP: f32 = 9.;

type Close = Box<dyn Fn(&mut Window, &mut App)>;

/// They close, minimise and enlarge the window that they are in. A Mac draws
/// its own.
#[derive(IntoElement)]
pub struct WindowControls {
    id: SharedString,
    labels: Option<[SharedString; 3]>,
    close: Option<Close>,
}

impl WindowControls {
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            labels: None,
            close: None,
        }
    }

    /// What a screen reader says for each button, in place of [`crate::Words`].
    pub fn labels(mut self, labels: [impl Into<SharedString>; 3]) -> Self {
        self.labels = Some(labels.map(Into::into));
        self
    }

    /// What the first button does in place of closing the window at once.
    pub fn on_close(mut self, close: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Box::new(close));
        self
    }
}

impl RenderOnce for WindowControls {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let group = self.id.clone();
        let is_active = window.is_window_active();
        let labels = self.labels.unwrap_or_else(|| {
            let words = words(cx);
            [words.close, words.minimize, words.zoom]
        });
        let button = |index: usize, color: u32| -> Found {
            let mark = control::window_mark(index, black().opacity(0.5));
            div()
                .id((self.id.clone(), index))
                .test_support()
                .role(Role::Button)
                .aria_label(labels[index].clone())
                .size(px(SIDE))
                .flex_none()
                .rounded_full()
                .border(px(0.5))
                .border_color(p.overlay(0.1, 0.1))
                .map(|it| match is_active {
                    true => it.bg(rgb(color)),
                    false => it.bg(p.overlay(0.15, 0.2)),
                })
                .child(
                    div()
                        .invisible()
                        .group_hover(group.clone(), |style| style.visible())
                        .child(mark),
                )
        };
        let close = self.close;
        let close = button(0, 0xff5f57).on_click(move |_, window, cx| match &close {
            Some(close) => close(window, cx),
            None => window.remove_window(),
        });
        let minimise = button(1, 0xfebc2e).on_click(|_, window, _| window.minimize_window());
        let enlarge = button(2, 0x28c840).on_click(|_, window, _| window.zoom_window());
        div()
            .group(group)
            .flex()
            .flex_none()
            .gap(px(GAP))
            .child(close)
            .child(minimise)
            .child(enlarge)
    }
}
