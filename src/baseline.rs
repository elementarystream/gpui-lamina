//! Where the ink of a line of text sits, to put something beside it on its
//! baseline or the middle of its capitals, as AppKit aligns controls.
//!
//! The numbers come from the shaped text, so they hold for each font, size
//! and language. GPUI centres a line's ascent and descent in its line height.

use gpui_kit::{Font, Hsla, SharedString, TextRun, Window, px};

/// GPUI's default line height, relative to the font size.
const LINE_HEIGHT: f32 = std::f32::consts::GOLDEN_RATIO;
/// The usual height of capitals, relative to the font size. Some fonts, such
/// as DejaVu Sans, do not tell theirs.
const CAPITALS: f32 = 0.72;

#[derive(Clone, Debug)]
pub struct Line {
    font: Font,
    size: f32,
    height: f32,
}

/// Distances in points from the top of the line's box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub baseline: f32,
    /// The middle of the capitals.
    pub cap_center: f32,
    pub height: f32,
}

impl Line {
    pub fn new(font: Font, size: f32) -> Self {
        Self {
            font,
            size,
            height: LINE_HEIGHT * size,
        }
    }

    /// The same line with a height of its own, relative to the font size.
    pub fn relative(mut self, height: f32) -> Self {
        self.height = height * self.size;
        self
    }

    /// Measures `text`, whose characters choose the fallback fonts.
    pub fn metrics(&self, window: &Window, text: &str) -> Metrics {
        let system = window.text_system();
        let size = px(self.size);
        let text = if text.is_empty() { "Hg" } else { text };
        let run = TextRun {
            len: text.len(),
            font: self.font.clone(),
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = system.shape_line(SharedString::new(text), size, &[run], None);
        let (ascent, descent) = (f32::from(shaped.ascent), f32::from(shaped.descent));
        let baseline = (self.height - ascent - descent) / 2. + ascent;
        let capitals = match system.cap_height(system.resolve_font(&self.font), size) {
            height if height > px(0.) => f32::from(height),
            _ => CAPITALS * self.size,
        };
        Metrics {
            baseline,
            cap_center: baseline - capitals / 2.,
            height: self.height,
        }
    }
}

impl Metrics {
    pub fn cap_top(self) -> f32 {
        2. * self.cap_center - self.baseline
    }

    /// The top margin that centres an icon of `size` on the capitals.
    pub fn icon_top(self, size: f32) -> f32 {
        self.cap_center - size / 2.
    }

    /// The same for a check box or radio button, which AppKit puts a quarter
    /// of a point higher.
    pub fn toggle_top(self, size: f32) -> f32 {
        self.icon_top(size) - 0.25
    }
}

#[cfg(test)]
mod tests {
    use super::Metrics;

    #[test]
    fn icons_are_centred_on_the_capitals() {
        let line = Metrics {
            baseline: 14.,
            cap_center: 9.5,
            height: 19.,
        };
        assert_eq!(line.cap_top(), 5.);
        assert_eq!(line.icon_top(13.), 3.);
        assert_eq!(line.toggle_top(16.), 1.25);
    }
}
