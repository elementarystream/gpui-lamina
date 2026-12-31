//! A bar and a ring that fill while work goes on.

use crate::sign::Tone;
use crate::theme::{Palette, palette};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, PathBuilder,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas,
    div, point, px, relative,
};

const HEIGHT: f32 = 6.;

#[derive(IntoElement)]
pub struct ProgressBar {
    id: ElementId,
    label: SharedString,
    part: Option<f32>,
    tone: Tone,
    height: f32,
}

impl ProgressBar {
    /// `part` is how much is done, from 0 to 1, or nothing if nobody knows.
    /// The bar stays empty then, so put a spinner near it. `label` is what a
    /// screen reader says.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        part: Option<f32>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            part: part.map(|it| it.clamp(0., 1.)),
            tone: Tone::Accent,
            height: HEIGHT,
        }
    }

    /// The colour of a state, for example [`Tone::Warning`] while it is paused
    /// or [`Tone::Danger`] after it failed.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// A height in points; without this it is 6. That of a large one of macOS
    /// is 8.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.);
        self
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let radius = px(self.height / 2.);
        let color = match self.tone {
            Tone::Neutral => p.text3,
            Tone::Accent => p.accent,
            Tone::Ok => p.ok,
            Tone::Warning => p.warn,
            Tone::Danger => p.err,
        };
        div()
            .id(self.id)
            .test_support()
            .role(Role::ProgressIndicator)
            .aria_label(self.label)
            .w_full()
            .h(px(self.height))
            .flex_none()
            .rounded(radius)
            .bg(p.track)
            .when_some(self.part, |it, part| {
                it.aria_numeric_value(part.into())
                    .aria_min_numeric_value(0.)
                    .aria_max_numeric_value(1.)
                    .child(div().h_full().w(relative(part)).rounded(radius).bg(color))
            })
    }
}

/// The side of a ring.
pub(crate) const RING: f32 = 15.;
const FILE_MARGIN: f32 = 2.;
/// The side of its file.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) const FILE: f32 = RING + 2. * FILE_MARGIN;
const STROKE: f32 = 2.3;

/// A ring that fills from its top, in place of the icon of a button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ring {
    /// From 0 to 1.
    pub part: f32,
    pub color: Hsla,
    pub track: Hsla,
}

impl Ring {
    pub fn new(part: f32, p: &Palette) -> Self {
        Self {
            part: part.clamp(0., 1.),
            color: p.accent,
            track: p.track,
        }
    }

    /// Where the filled part ends, and whether that is more than half of the
    /// ring. A ring that is full ends just before its begin, as an arc needs
    /// two places.
    fn end(self) -> ((f32, f32), bool) {
        let turn = self.part.min(0.9999) * std::f32::consts::TAU;
        let (middle, radius) = (RING / 2., (RING - STROKE) / 2.);
        let place = (middle + radius * turn.sin(), middle - radius * turn.cos());
        (place, self.part > 0.5)
    }

    pub fn draw(self) -> impl IntoElement {
        let filled = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let radius = (RING - STROKE) / 2.;
                let ((x, y), is_large) = self.end();
                let mut path = PathBuilder::stroke(px(STROKE));
                path.move_to(bounds.origin + point(px(RING / 2.), px(STROKE / 2.)));
                let radii = point(px(radius), px(radius));
                let end = bounds.origin + point(px(x), px(y));
                path.arc_to(radii, px(0.), is_large, true, end);
                if let Ok(path) = path.build() {
                    window.paint_path(path, self.color);
                }
            },
        );
        div()
            .relative()
            .flex_none()
            .size(px(RING))
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .border(px(STROKE))
                    .border_color(self.track),
            )
            .when(self.part > 0., |it| {
                it.child(filled.absolute().top_0().left_0().size_full())
            })
    }

    /// The same as an SVG file, for a header of the system. It has a margin, as
    /// a symbol has, which keeps it off its label.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    pub fn file(self) -> String {
        let (middle, radius, start) = (RING / 2., (RING - STROKE) / 2., -FILE_MARGIN);
        let paint = |color: Hsla| {
            let color = color.to_rgb();
            let [r, g, b] = [color.r, color.g, color.b].map(|it| (it * 255.).round());
            format!(r#"stroke="rgb({r},{g},{b})" stroke-opacity="{}""#, color.a)
        };
        let filled = if self.part > 0. {
            let ((x, y), is_large) = self.end();
            let (top, large) = (STROKE / 2., u8::from(is_large));
            let line = format!("M{middle} {top}A{radius} {radius} 0 {large} 1 {x} {y}");
            format!(r#"<path d="{line}" {}/>"#, paint(self.color))
        } else {
            String::new()
        };
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{FILE}" height="{FILE}" viewBox="{start} {start} {FILE} {FILE}" fill="none" stroke-width="{STROKE}"><circle cx="{middle}" cy="{middle}" r="{radius}" {}/>{filled}</svg>"#,
            paint(self.track),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_fills_from_its_top_to_the_right() {
        let ring = |part| Ring {
            part,
            color: gpui_kit::blue(),
            track: gpui_kit::black(),
        };
        let near = |(a, b): (f32, f32), (c, d): (f32, f32)| {
            assert!((a - c).abs() < 0.01 && (b - d).abs() < 0.01, "{a} {b}");
        };
        let (right, is_large) = ring(0.25).end();
        near(right, (RING - STROKE / 2., RING / 2.));
        assert!(!is_large);
        let (left, is_large) = ring(0.75).end();
        near(left, (STROKE / 2., RING / 2.));
        assert!(is_large);
        // A full one does not turn into an empty one.
        assert!(ring(1.).end().0 != (RING / 2., STROKE / 2.));
        assert!(!ring(0.).file().contains("<path"));
        assert!(ring(1.).file().contains("<path"));
    }
}
