//! A turning circle for work that goes on.

use crate::{Icon, icon, palette};
use gpui_kit::{
    App, Context, ElementId, Hsla, IntoElement, ParentElement as _, Render, RenderOnce,
    Styled as _, Task, Transformation, Window, div, percentage, px,
};
use std::time::{Duration, Instant};

const TURN: Duration = Duration::from_millis(900);
/// The circle does not turn with every refresh of the display: on macOS a
/// window that does so can keep the tasks of the main thread waiting.
const FRAME: Duration = Duration::from_millis(50);

struct Circle {
    size: f32,
    color: Hsla,
    start: Instant,
    _turning: Task<()>,
}

impl Circle {
    fn new(cx: &mut Context<Self>) -> Self {
        let turning = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(FRAME).await;
                let turn = |_: &mut Self, cx: &mut Context<Self>| {
                    if !cx.reduce_motion() {
                        cx.notify();
                    }
                };
                if this.update(cx, turn).is_err() {
                    return;
                }
            }
        });
        Self {
            size: 0.,
            color: palette(cx).text,
            start: Instant::now(),
            _turning: turning,
        }
    }
}

impl Render for Circle {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let turn = self.start.elapsed().as_secs_f32() / TURN.as_secs_f32();
        div().flex_none().size(px(self.size)).child(
            icon(Icon::LoaderCircle, self.size, self.color)
                .with_transformation(Transformation::rotate(percentage(turn.fract()))),
        )
    }
}

/// A spinner, which redraws by itself while it is shown. `id` tells it from
/// others in the same view.
pub fn spinner<I: Into<ElementId>>(
    id: I,
    size: f32,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<I> {
    let spinner = window.use_keyed_state(id.into(), cx, |_, cx| Circle::new(cx));
    spinner.update(cx, |spinner, _| {
        spinner.size = size;
        spinner.color = color;
    });
    spinner
}

/// [`spinner`] as an element, for where no window is at hand.
#[derive(IntoElement)]
pub struct Spinner {
    id: ElementId,
    size: f32,
    color: Hsla,
}

impl Spinner {
    /// `id` tells it from others in the same view.
    pub fn new(id: impl Into<ElementId>, size: f32, color: Hsla) -> Self {
        Self {
            id: id.into(),
            size,
            color,
        }
    }
}

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        spinner(self.id, self.size, self.color, window, cx)
    }
}
