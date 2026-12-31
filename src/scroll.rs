//! The scroll bar beside what scrolls, as AppKit has it: one that hides itself
//! under a trackpad, one that stays with a mouse.

use crate::motion::bar_left;
use crate::theme::Palette;
use gpui_kit::base::{Scrollbar, ScrollbarMode};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Div, ElementId, InteractiveElement as _, ParentElement as _, Pixels, Point, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::time::Instant;

/// Between the bar and the edges.
const INSET: f32 = 3.;
/// Under the pointer a narrow one is as wide as one that stays.
const WIDE: f32 = 11.;
const NARROW: f32 = 6.;
const LEAST: f32 = 26.;

/// When what scrolls last moved.
struct Moved {
    offset: Point<Pixels>,
    since: Instant,
    /// Whether the pointer is on the bar, which stays then.
    held: bool,
}

/// Lies over what `scroll` scrolls, in an element of its size. Each needs its
/// own `id`: two with one would each take the other's place for a movement.
pub(crate) fn bar(
    id: impl Into<ElementId>,
    scroll: &ScrollHandle,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let layer = div().absolute().inset_0();
    if scroll.max_offset().y <= px(0.) {
        return layer;
    }
    let hides = cx.should_auto_hide_scrollbars();
    let offset = scroll.offset();
    let moved = window.use_keyed_state(id, cx, |_, _| Moved {
        offset,
        since: Instant::now(),
        held: false,
    });
    let left = moved.update(cx, |moved, _| {
        if moved.held || moved.offset != offset {
            (moved.offset, moved.since) = (offset, Instant::now());
        }
        match hides {
            true => bar_left(moved.since.elapsed()),
            false => 1.,
        }
    });
    if left <= 0. {
        return layer;
    }
    if hides {
        window.request_animation_frame();
    }
    let width = if hides { NARROW } else { WIDE };
    let knob = p.overlay(0.457, 0.588);
    let thumb = Scrollbar::vertical(scroll)
        .id("scroll-bar")
        .mode(ScrollbarMode::Always)
        .styles(|it| {
            let wide = |it: gpui_kit::base::ScrollbarThumbStyle| {
                it.bg(knob).width(px(WIDE)).radius(px(WIDE / 2.))
            };
            it.track(|it| it.width(px(WIDE + 2. * INSET)))
                .thumb(|it| {
                    it.bg(knob)
                        .width(px(width))
                        .inset(px(INSET))
                        .radius(px(width / 2.))
                        .min_length(px(LEAST))
                })
                .thumb_hover(wide)
                .thumb_active(wide)
        });
    let slot = div()
        .id("scroll-slot")
        .absolute()
        .top(px(INSET))
        .bottom(px(INSET))
        .right(px(INSET))
        .w(px(WIDE))
        .rounded(px(WIDE / 2.))
        .when(!hides, |it| it.bg(p.overlay(0.04, 0.057)))
        .on_hover(move |held, _, cx| moved.update(cx, |it, _| it.held = *held));
    layer.opacity(left).child(slot).child(thumb)
}
