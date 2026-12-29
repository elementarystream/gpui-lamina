//! Values over time. macOS has them in Swift Charts, whose look these follow.
//!
//! An app gives the points, the span of time and what the scales say. Graphs
//! with the same span, under each other, share what the pointer is at and the
//! moment that is held: the app gives each the same.

use crate::theme::{Palette, palette, size, theme};
use crate::{Icon, IconButton, control};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, ContentMask, CursorStyle, ElementId, Font, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, LineCap, LineJoin, MouseButton,
    ParentElement as _, PathBuilder, PathStyle, Pixels, Point, RenderOnce, Role, ShapedLine,
    SharedString, StatefulInteractiveElement as _, StrokeOptions, Styled as _, TextAlign, TextRun,
    Window, canvas, div, fill, linear_color_stop, linear_gradient, point, px,
};
use std::cell::Cell;
use std::rc::Rc;

const HEIGHT: f32 = 150.;
const LOW: f32 = 30.;
/// The room of the values at the right.
const GUTTER: f32 = 48.;
/// The room of the times below.
const TIMES: f32 = 18.;
/// The capsule of the held moment, and what is free under it.
const TAG: f32 = 18.;
const UNDER_TAG: f32 = 2.;
/// From a line of a scale to its text.
const BESIDE: f32 = 4.;
const DASH: f32 = 3.;
const DOT: f32 = 6.75;
const WIDTH: f32 = 1.5;
const THIN: f32 = 1.25;
/// The least room between two times.
const APART: f32 = 74.;
/// Seconds between two times.
const STEPS: [f64; 18] = [
    1., 2., 5., 10., 15., 30., 60., 120., 300., 600., 900., 1800., 3600., 7200., 10800., 21600.,
    43200., 86400.,
];

/// A time in seconds, from any start, and the value then.
pub type Sample = (f64, f32);

/// One line, or one of several areas on top of each other, of a [`Graph`].
#[derive(Clone)]
pub struct Plot {
    points: Rc<[Sample]>,
    color: Hsla,
    is_filled: bool,
}

impl Plot {
    /// The points are in the order of time.
    pub fn new(points: impl Into<Rc<[Sample]>>, color: Hsla) -> Self {
        Self {
            points: points.into(),
            color,
            is_filled: false,
        }
    }

    /// With the colour under the line, paler to the bottom.
    pub fn filled(mut self) -> Self {
        self.is_filled = true;
        self
    }
}

/// Times without a record, in their order and apart from each other.
#[derive(Clone, Default)]
struct Gaps(Rc<[(f64, f64)]>);

impl Gaps {
    fn new(gaps: &[(f64, f64)]) -> Self {
        let mut gaps: Vec<_> = gaps.iter().copied().filter(|it| it.0 < it.1).collect();
        gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
        gaps.dedup_by(|next, last| {
            let is_one = next.0 <= last.1;
            if is_one {
                last.1 = last.1.max(next.1);
            }
            is_one
        });
        Self(gaps.into())
    }

    /// Whether some of the time between the two is without a record.
    fn are_between(&self, from: f64, to: f64) -> bool {
        let next = self.0.partition_point(|it| it.1 <= from);
        self.0.get(next).is_some_and(|it| it.0 < to)
    }

    /// Whether there is no record of that time. The ends are recorded.
    fn have(&self, time: f64) -> bool {
        let next = self.0.partition_point(|it| it.1 <= time);
        self.0.get(next).is_some_and(|it| it.0 < time)
    }

    /// Whether that is a record.
    fn leave(&self, point: &Sample) -> bool {
        point.0.is_finite() && point.1.is_finite() && !self.have(point.0)
    }
}

/// The points between `from` and `to`, and one more at each end, in parts
/// without a gap.
fn runs(points: &[Sample], (from, to): (f64, f64), gaps: &Gaps) -> Vec<Vec<Sample>> {
    let start = points.partition_point(|it| it.0 < from).saturating_sub(1);
    let end = (points.partition_point(|it| it.0 <= to) + 1).min(points.len());
    let mut all: Vec<Vec<Sample>> = Vec::new();
    let mut last: Option<f64> = None;
    for point in points.get(start..end).unwrap_or_default() {
        if !gaps.leave(point) {
            last = None;
            continue;
        }
        match all.last_mut() {
            Some(run) if last.is_some_and(|it| !gaps.are_between(it, point.0)) => run.push(*point),
            _ => all.push(vec![*point]),
        }
        last = Some(point.0);
    }
    all
}

/// Which of many points are enough for a line that wide: the first, the least,
/// the greatest and the last of each `step`. The steps lie still while the time
/// goes on, so the line does not flicker.
fn kept(points: &[Sample], step: f64) -> Vec<usize> {
    let slot = |at: usize| (points[at].0 / step).floor();
    let mut all = Vec::new();
    let mut from = 0;
    while from < points.len() {
        let mut to = from + 1;
        let (mut least, mut most) = (from, from);
        while to < points.len() && slot(to) == slot(from) {
            if points[to].1 < points[least].1 {
                least = to;
            }
            if points[to].1 > points[most].1 {
                most = to;
            }
            to += 1;
        }
        let mut some = [from, least, most, to - 1];
        some.sort_unstable();
        for at in some {
            if all.last() != Some(&at) {
                all.push(at);
            }
        }
        from = to;
    }
    all
}

/// The top of a scale that has room for `most`.
fn top_for(most: f32) -> f32 {
    if !most.is_finite() || most <= 0. {
        return 1.;
    }
    // A tenth is free over the line.
    let step = nice(most * 1.1 / 3.);
    let top = step * (most * 1.1 / step).ceil();
    // Not for the least and the greatest numbers that there are.
    if top.is_normal() { top } else { most }
}

/// The least step that is at least that much: 1, 2, 2.5 or 5 and zeros.
fn nice(least: f32) -> f32 {
    let ten = 10_f32.powf(least.log10().floor());
    let steps = [1., 2., 2.5, 5., 10.].map(|it| it * ten);
    let is_enough = |it: &f32| *it >= least * 0.9999;
    steps.into_iter().find(is_enough).unwrap_or(10. * ten)
}

/// The values that a scale up to `top` shows: 0, the top and one to three
/// between them.
fn marks(top: f32) -> Vec<f32> {
    let parts = (2..=4).find(|parts| {
        let step = top / *parts as f32;
        (nice(step) / step - 1.).abs() < 0.001
    });
    let parts = parts.unwrap_or(2);
    (0..=parts)
        .map(|it| match it == parts {
            // Not a little off it.
            true => top,
            false => top * it as f32 / parts as f32,
        })
        .collect()
}

/// The times that a scale of that `width` shows, at least so far `apart`.
fn times((from, to): (f64, f64), width: f32, apart: f32) -> Vec<f64> {
    let least = (to - from) / f64::from(width / apart);
    let last = STEPS[STEPS.len() - 1];
    let step = STEPS.into_iter().find(|it| *it >= least);
    let step = step.unwrap_or_else(|| (least / last).ceil() * last);
    let first = (from / step).ceil();
    let count = ((to / step).floor() - first).clamp(-1., 1000.) as i64 + 1;
    (0..count).map(|it| (first + it as f64) * step).collect()
}

/// The point nearest to a time, if there is a record of that.
fn nearest(points: &[Sample], at: f64, gaps: &Gaps) -> Option<Sample> {
    if gaps.have(at) {
        return None;
    }
    let next = points.partition_point(|it| it.0 < at);
    let is_right = |it: &&Sample| gaps.leave(it);
    let near = [
        points[..next].iter().rev().find(is_right),
        points[next..].iter().find(is_right),
    ];
    let near = near.into_iter().flatten();
    near.min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs()))
        .copied()
}

/// Those of the points that are seen.
fn within(points: &[Sample], (from, to): (f64, f64)) -> &[Sample] {
    let start = points.partition_point(|it| it.0 < from);
    let end = points.partition_point(|it| it.0 <= to);
    points.get(start..end).unwrap_or_default()
}

/// Areas on top of each other: the upper edge of each. All have the times of
/// the first, and none has a value where one of them has no number.
fn heaped(stack: &[Plot]) -> Vec<Vec<Sample>> {
    let Some(first) = stack.first() else {
        return Vec::new();
    };
    let value = |plot: &Plot, at: usize| plot.points.get(at).map_or(0., |it| it.1);
    let mut sums: Vec<f32> = (0..first.points.len())
        .map(|at| {
            let mut values = stack.iter().map(|it| value(it, at));
            let is_right = values.all(f32::is_finite)
                && stack
                    .iter()
                    .map(|it| value(it, at).max(0.))
                    .sum::<f32>()
                    .is_finite();
            if is_right { 0. } else { f32::NAN }
        })
        .collect();
    let mut all = Vec::new();
    for plot in stack {
        for (at, sum) in sums.iter_mut().enumerate() {
            *sum += value(plot, at).max(0.);
        }
        let points = first.points.iter().zip(&sums);
        all.push(points.map(|(point, sum)| (point.0, *sum)).collect());
    }
    all
}

/// Where times and values are.
#[derive(Clone, Copy)]
struct Scale {
    bounds: Bounds<Pixels>,
    span: (f64, f64),
    /// The values at the bottom and at the top.
    range: (f32, f32),
}

impl Scale {
    fn x(&self, time: f64) -> f32 {
        let part = (time - self.span.0) / (self.span.1 - self.span.0);
        f32::from(self.bounds.left()) + part as f32 * f32::from(self.bounds.size.width)
    }

    fn y(&self, value: f32) -> f32 {
        let part = (value - self.range.0) / (self.range.1 - self.range.0);
        f32::from(self.bounds.bottom()) - part * f32::from(self.bounds.size.height)
    }

    /// Far outside it is not exact, since no path can go to all numbers.
    fn at(&self, (time, value): Sample) -> Point<Pixels> {
        let near = |it: f32| if it.is_nan() { 0. } else { it.clamp(-1e5, 1e5) };
        point(px(near(self.x(time))), px(near(self.y(value))))
    }

    fn has(&self, time: f64) -> bool {
        self.span.0 <= time && time <= self.span.1
    }

    /// As many points as can be told apart, in all of what has the same times.
    fn thinned(&self, layers: &[&[Sample]]) -> Vec<usize> {
        let width = f64::from(f32::from(self.bounds.size.width)).max(1.);
        let count = layers.first().map_or(0, |it| it.len());
        if count as f64 <= 2. * width {
            return (0..count).collect();
        }
        let step = (self.span.1 - self.span.0) / width;
        let mut all: Vec<_> = layers.iter().flat_map(|it| kept(it, step)).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// A line through the points of each run.
    fn line(&self, runs: &[Vec<Sample>], width: f32, color: Hsla, window: &mut Window) {
        let style = StrokeOptions {
            line_width: width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..StrokeOptions::default()
        };
        let mut path = PathBuilder::default().with_style(PathStyle::Stroke(style));
        for run in runs {
            for (index, at) in self.thinned(&[run]).into_iter().enumerate() {
                match index {
                    0 => path.move_to(self.at(run[at])),
                    _ => path.line_to(self.at(run[at])),
                }
            }
            if let [only] = run[..] {
                // A dot, as a line of no length.
                path.line_to(self.at(only) + point(px(0.01), px(0.)));
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }

    /// What is between the `kept` points of each run and those of the one
    /// below, or the value 0.
    fn area<'a>(
        &self,
        runs: impl Iterator<Item = (&'a [Sample], Option<&'a [Sample]>, &'a [usize])>,
        paint: impl Into<gpui_kit::Background>,
        window: &mut Window,
    ) {
        let mut path = PathBuilder::fill();
        let mut has_some = false;
        for (run, below, kept) in runs {
            if run.len() < 2 {
                continue;
            }
            has_some = true;
            let mut outline: Vec<_> = kept.iter().map(|at| self.at(run[*at])).collect();
            outline.extend(kept.iter().rev().map(|at| {
                let value = below.map_or(0., |it| it[*at].1);
                self.at((run[*at].0, value))
            }));
            path.add_polygon(&outline, true);
        }
        if let Some(path) = has_some.then(|| path.build().ok()).flatten() {
            window.paint_path(path, paint);
        }
    }
}

/// What a scale or a mark says, ready to be painted.
fn shaped(
    text: SharedString,
    weight: FontWeight,
    color: Hsla,
    window: &Window,
    cx: &App,
) -> ShapedLine {
    let font = theme(cx).ui_font();
    // A line is all that it can be.
    let text = match text.contains('\n') {
        true => text.replace('\n', " ").into(),
        false => text,
    };
    // What changes in place has digits of the same width.
    let features = match weight == FontWeight::NORMAL {
        true => font.features.clone(),
        false => control::digits(),
    };
    let run = TextRun {
        len: text.len(),
        font: Font {
            weight,
            features,
            ..font
        },
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let system = window.text_system();
    system.shape_line(text, px(size::CAPTION), &[run], None)
}

/// Paints a text that begins at `left` and stands on `line`.
fn write(text: &ShapedLine, left: f32, line: f32, window: &mut Window, cx: &mut App) {
    let origin = point(px(left), px(line) - text.ascent);
    let height = text.ascent + text.descent;
    let _ = text.paint(origin, height, TextAlign::Left, None, window, cx);
}

/// The height of the capitals and digits of a scale.
const DIGITS: f32 = 7.75;

fn upright(x: f32, top: f32, bottom: f32, color: Hsla, window: &mut Window) {
    let from = point(px(x - 0.5), px(top));
    let bounds = Bounds::from_corners(from, point(px(x + 0.5), px(bottom)));
    window.paint_quad(fill(bounds, color));
}

type Say<T> = Rc<dyn Fn(T) -> SharedString>;
type At = Rc<dyn Fn(Option<f64>, &mut Window, &mut App)>;

/// A moment that a [`Graph`] marks.
#[derive(Clone)]
pub struct Moment {
    time: f64,
    name: SharedString,
    value: Option<SharedString>,
}

impl Moment {
    /// `name` is what the time is called.
    pub fn new(time: f64, name: impl Into<SharedString>) -> Self {
        Self {
            time,
            name: name.into(),
            value: None,
        }
    }

    /// The value then, after the name.
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = Some(value.into());
        self
    }

    fn spoken(&self) -> SharedString {
        match &self.value {
            Some(value) => format!("{}, {value}", self.name).into(),
            None => self.name.clone(),
        }
    }
}

/// Lines or areas over time, with scales at the right and below. The values
/// begin at 0: what is less is not seen. As every control it keeps nothing.
#[derive(IntoElement)]
pub struct Graph {
    id: SharedString,
    label: SharedString,
    span: (f64, f64),
    lines: Vec<Plot>,
    stack: Vec<Plot>,
    gaps: Gaps,
    height: Option<f32>,
    gutter: f32,
    top: Option<f32>,
    is_low: bool,
    values: Option<Say<f32>>,
    times: Option<Say<f64>>,
    held: Option<Moment>,
    pointed: Option<Moment>,
    /// Whether the app marks moments, also if there is none now.
    marks: (bool, bool),
    point: Option<At>,
    hold: Option<At>,
}

impl Graph {
    /// From the time at the left to that at the right. `label` is what a screen
    /// reader says.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        from: f64,
        to: f64,
    ) -> Self {
        let is_right = from < to && (to - from).is_finite();
        Self {
            id: id.into(),
            label: label.into(),
            span: if is_right { (from, to) } else { (0., 1.) },
            lines: Vec::new(),
            stack: Vec::new(),
            gaps: Gaps::default(),
            height: None,
            gutter: GUTTER,
            top: None,
            is_low: false,
            values: None,
            times: None,
            held: None,
            pointed: None,
            marks: (false, false),
            point: None,
            hold: None,
        }
    }

    /// Adds a line.
    pub fn plot(mut self, plot: Plot) -> Self {
        self.lines.push(plot);
        self
    }

    /// Areas on top of each other, from the bottom. All have values for the
    /// times of the first. Where one of them is no number, there is none.
    pub fn stack(mut self, plots: impl IntoIterator<Item = Plot>) -> Self {
        self.stack = plots.into_iter().collect();
        self
    }

    /// From when to when there is no record. No line goes over that.
    pub fn gaps(mut self, gaps: impl AsRef<[(f64, f64)]>) -> Self {
        self.gaps = Gaps::new(gaps.as_ref());
        self
    }

    /// The height of the graph itself. The times and the mark of a held moment
    /// are outside of it.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// The room at the right for the values. Graphs under each other need the
    /// same one.
    pub fn gutter(mut self, gutter: f32) -> Self {
        self.gutter = gutter;
        self
    }

    /// The value at the top. Otherwise it is one with room for all that is
    /// seen.
    pub fn top(mut self, top: f32) -> Self {
        self.top = (top.is_finite() && top > 0.).then_some(top);
        self
    }

    /// One of several under another: low, with nothing but the value at the
    /// top as its scale.
    pub fn low(mut self) -> Self {
        self.is_low = true;
        self
    }

    /// Shows the scale of the values, each with what this says.
    pub fn values(mut self, say: impl Fn(f32) -> SharedString + 'static) -> Self {
        self.values = Some(Rc::new(say));
        self
    }

    /// Shows the scale of the time, each with what this says.
    pub fn times(mut self, say: impl Fn(f64) -> SharedString + 'static) -> Self {
        self.times = Some(Rc::new(say));
        self
    }

    /// Marks a moment, with what it is called over it.
    pub fn held(mut self, moment: Option<Moment>) -> Self {
        self.held = moment;
        self.marks.0 = true;
        self
    }

    /// Marks the moment under the pointer. A graph that is low shows no words.
    pub fn pointed(mut self, moment: Option<Moment>) -> Self {
        self.pointed = moment;
        self.marks.1 = true;
        self
    }

    /// Gets the time of the point nearest to the pointer, and nothing once that
    /// left or is where there is no record. An app that takes the graph away
    /// under the pointer forgets the moment itself.
    pub fn on_point(
        mut self,
        point: impl Fn(Option<f64>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.point = Some(Rc::new(point));
        self
    }

    /// Gets the time of the point that a click is to hold. The arrow keys go to
    /// the next one, and Escape lets go of it.
    pub fn on_hold(mut self, hold: impl Fn(Option<f64>, &mut Window, &mut App) + 'static) -> Self {
        self.hold = Some(Rc::new(hold));
        self
    }

    /// What is free over the graph.
    fn over(&self) -> f32 {
        // Also without a moment, so that nothing moves once there is one.
        let has_words = self.marks.0 || self.marks.1 || self.point.is_some() || self.hold.is_some();
        match has_words && !self.is_low {
            true => TAG + UNDER_TAG,
            false => 0.,
        }
    }
}

/// What the canvas of a graph needs.
struct Picture {
    span: (f64, f64),
    lines: Vec<Plot>,
    stack: Vec<(Hsla, Vec<Sample>)>,
    gaps: Gaps,
    top: f32,
    is_low: bool,
    values: Option<Say<f32>>,
    times: Option<Say<f64>>,
    held: Option<Moment>,
    pointed: Option<Moment>,
    palette: Palette,
}

impl Picture {
    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let p = &self.palette;
        let scale = Scale {
            bounds,
            span: self.span,
            range: (0., self.top),
        };
        let [left, right, top, bottom] =
            [bounds.left(), bounds.right(), bounds.top(), bounds.bottom()].map(f32::from);
        if right <= left {
            return;
        }
        let grid = p.overlay(0.115, 0.166);
        for (from, to) in self.gaps.0.iter() {
            let (from, to) = (scale.x(*from).max(left), scale.x(*to).min(right));
            if from < to {
                let area =
                    Bounds::from_corners(point(px(from), px(top)), point(px(to), px(bottom)));
                window.paint_quad(fill(area, p.control_disabled));
            }
        }
        let foot = if self.times.is_some() { TIMES } else { 0. };
        let shaped_at = |times: Vec<f64>| -> Vec<_> {
            let say = self.times.as_ref();
            let text = |time| {
                let say = say?;
                let normal = FontWeight::NORMAL;
                Some(shaped(say(time), normal, p.label2(), window, cx))
            };
            times.into_iter().map(|it| (it, text(it))).collect()
        };
        let width = right - left;
        let mut all = shaped_at(times(self.span, width, APART));
        let widest = all.iter().flat_map(|it| &it.1);
        let widest = widest.map(|it| f32::from(it.width)).fold(0., f32::max);
        // So that no time is over the next one.
        if widest + 2. * BESIDE > APART {
            all = shaped_at(times(self.span, width, widest + 2. * BESIDE));
        }
        for (time, text) in all {
            let x = scale.x(time);
            let mut y = top;
            while y < bottom + foot {
                upright(x, y, (y + DASH).min(bottom + foot), grid, window);
                y += 2. * DASH;
            }
            let has_room = |it: &ShapedLine| x + BESIDE + f32::from(it.width) <= right;
            if let Some(text) = text.filter(has_room) {
                write(&text, x + BESIDE, bottom + 15., window, cx);
            }
        }
        for value in marks(self.top) {
            let y = scale.y(value);
            if !self.is_low || value == 0. {
                let from = point(px(left), px(y - 0.5));
                let area = Bounds::from_corners(from, point(px(right), px(y + 0.5)));
                window.paint_quad(fill(area, grid));
            }
            if let Some(say) = self
                .values
                .as_ref()
                .filter(|_| !self.is_low || value == self.top)
            {
                let text = shaped(say(value), FontWeight::NORMAL, p.label2(), window, cx);
                // That of a low graph is not over its top.
                let middle = if self.is_low { y + DIGITS / 2. } else { y };
                write(&text, right + BESIDE, middle + DIGITS / 2., window, cx);
            }
        }
        // A line may be as high as the top, and then half of it is over that.
        let mask = ContentMask {
            bounds: Bounds::from_corners(
                point(px(left), px(top - 1.)),
                point(px(right), px(bottom + 1.)),
            ),
        };
        window.with_content_mask(Some(mask), |window| self.plots(&scale, window));
        let moments = [
            (&self.held, p.label2(), control::MEDIUM, p.label()),
            (&self.pointed, p.label3(), FontWeight::NORMAL, p.label2()),
        ];
        for (moment, line, weight, ink) in moments {
            let Some(moment) = moment.as_ref().filter(|it| scale.has(it.time)) else {
                continue;
            };
            self.moment(moment.time, line, &scale, window);
            if self.is_low {
                continue;
            }
            let mut words = vec![shaped(moment.name.clone(), weight, ink, window, cx)];
            if let Some(value) = &moment.value {
                let bold = FontWeight::SEMIBOLD;
                words.push(shaped(value.clone(), bold, p.label(), window, cx));
            }
            self.tag(&words, moment.time, &scale, window, cx);
        }
    }

    fn plots(&self, scale: &Scale, window: &mut Window) {
        let layers = self.stack.iter();
        let layers: Vec<_> = layers
            .map(|it| runs(&it.1, self.span, &self.gaps))
            .collect();
        // They have numbers at the same times, so their parts are the same. With
        // the same points, too, they meet.
        let parts = layers.first().map_or(0, Vec::len);
        let kept: Vec<_> = (0..parts)
            .map(|part| {
                let same: Vec<_> = layers.iter().map(|it| &it[part][..]).collect();
                scale.thinned(&same)
            })
            .collect();
        for (index, (layer, (color, _))) in layers.iter().zip(&self.stack).enumerate() {
            let below = index.checked_sub(1).map(|it| &layers[it]);
            let runs = layer.iter().zip(&kept).enumerate().map(|(part, it)| {
                let below = below.map(|it| &it[part][..]);
                (&it.0[..], below, &it.1[..])
            });
            scale.area(runs, *color, window);
        }
        let all = self.lines.iter();
        let all: Vec<_> = all
            .map(|it| (it, runs(&it.points, self.span, &self.gaps)))
            .collect();
        for (plot, runs) in all.iter().filter(|it| it.0.is_filled) {
            let stop = |alpha, at| linear_color_stop(plot.color.opacity(alpha), at);
            let paint = linear_gradient(180., stop(0.18, 0.), stop(0.03, 1.));
            let kept: Vec<_> = runs.iter().map(|it| scale.thinned(&[it])).collect();
            let runs = runs.iter().zip(&kept);
            scale.area(runs.map(|it| (&it.0[..], None, &it.1[..])), paint, window);
        }
        let width = if self.is_low { THIN } else { WIDTH };
        for (plot, runs) in &all {
            scale.line(runs, width, plot.color, window);
        }
    }

    /// A line at a moment, and a dot where each line is then.
    fn moment(&self, time: f64, color: Hsla, scale: &Scale, window: &mut Window) {
        let (top, bottom) = (scale.bounds.top(), scale.bounds.bottom());
        upright(scale.x(time), top.into(), bottom.into(), color, window);
        let upper = self.stack.last().map(|it| (it.0, &it.1[..]));
        let lines = self.lines.iter().map(|it| (it.color, &it.points[..]));
        for (color, points) in lines.chain(upper) {
            let Some((_, value)) = nearest(points, time, &self.gaps) else {
                continue;
            };
            let half = point(px(DOT / 2.), px(DOT / 2.));
            let middle = scale.at((time, value));
            let area = Bounds::from_corners(middle - half, middle + half);
            window.paint_quad(fill(area, color).corner_radii(px(DOT / 2.)));
        }
    }

    /// Words in a capsule over a moment, as far as that is inside.
    fn tag(
        &self,
        words: &[ShapedLine],
        time: f64,
        scale: &Scale,
        window: &mut Window,
        cx: &mut App,
    ) {
        const BESIDE: f32 = 7.;
        let gaps = words.len().saturating_sub(1) as f32 * BESIDE;
        let texts: f32 = words.iter().map(|it| f32::from(it.width)).sum();
        let width = texts + gaps + 2. * BESIDE;
        let (left, right) = (scale.bounds.left().into(), f32::from(scale.bounds.right()));
        let x = (scale.x(time) - width / 2.).min(right - width).max(left);
        // On whole points the ends are the same.
        let (x, top) = (x.round(), f32::from(scale.bounds.top()) - UNDER_TAG - TAG);
        let area = Bounds::from_corners(point(px(x), px(top)), point(px(x + width), px(top + TAG)));
        let p = &self.palette;
        // Over another one it covers that.
        let ground = p.bg.blend(p.overlay(0.086, 0.138));
        window.paint_quad(fill(area, ground).corner_radii(px(TAG / 2.)));
        let mut x = x + BESIDE;
        for text in words {
            write(text, x, top + TAG / 2. + DIGITS / 2. + 0.25, window, cx);
            x += f32::from(text.width) + BESIDE;
        }
    }
}

impl RenderOnce for Graph {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let over = self.over();
        let can_hold = self.hold.is_some();
        let (focus, ring) = control::focus(self.id.clone(), can_hold, window, cx);
        let edges = heaped(&self.stack);
        // All points of what the pointer finds are of the first plot.
        let points = match self.stack.first() {
            Some(first) => Some(first.points.clone()),
            None => self.lines.first().map(|it| it.points.clone()),
        };
        let seen = |points: &[Sample]| {
            let runs = runs(points, self.span, &self.gaps);
            runs.iter().flatten().map(|it| it.1).fold(0., f32::max)
        };
        let highest = self.lines.iter().map(|it| seen(&it.points));
        let highest = highest.chain(edges.last().map(|it| seen(it)));
        let top = self
            .top
            .unwrap_or_else(|| top_for(highest.fold(0., f32::max)));
        let foot = if self.times.is_some() { TIMES } else { 0. };
        let height = match self.is_low {
            true => self.height.unwrap_or(LOW),
            false => self.height.unwrap_or(HEIGHT),
        };
        let latest = self.pointed.as_ref().or(self.held.as_ref());
        let latest = latest.map(Moment::spoken);
        let held = self.held.as_ref().map(|it| it.time);
        // What the app knows of the pointer, if it says so.
        let known = self
            .marks
            .1
            .then(|| self.pointed.as_ref().map(|it| it.time));
        let picture = Picture {
            span: self.span,
            lines: self.lines,
            stack: self.stack.iter().map(|it| it.color).zip(edges).collect(),
            gaps: self.gaps.clone(),
            top,
            is_low: self.is_low,
            values: self.values,
            times: self.times,
            held: self.held,
            pointed: self.pointed,
            palette: p,
        };
        // Where the graph is, for the pointer.
        let place = Rc::new(Cell::new((0., 1.)));
        let measured = place.clone();
        let drawing = canvas(
            move |bounds, _, _| measured.set((bounds.left().into(), bounds.size.width.into())),
            move |bounds, (), window, cx| picture.paint(bounds, window, cx),
        );
        let (span, gaps) = (self.span, self.gaps);
        let (near, records) = (points.clone(), gaps.clone());
        let find = Rc::new(move |x: Pixels| -> Option<f64> {
            let (left, width): (f32, f32) = place.get();
            let part = f64::from(((f32::from(x) - left) / width.max(1.)).clamp(0., 1.));
            let time = span.0 + part * (span.1 - span.0);
            let near = within(near.as_deref()?, span);
            Some(nearest(near, time, &records)?.0)
        });
        let plot = div()
            .id(self.id.clone())
            .test_support()
            .role(Role::Figure)
            .aria_label(self.label)
            .when_some(latest, |it, text| it.aria_value(text))
            .absolute()
            .top(px(over))
            .left_0()
            .right(px(self.gutter))
            .h(px(height))
            .child(drawing.size_full())
            .when(self.point.is_some() || can_hold, |it| {
                it.cursor(CursorStyle::Crosshair)
            })
            .when_some(self.point, |it, act| {
                let (find, left) = (find.clone(), act.clone());
                it.on_mouse_move(move |event, window, cx| {
                    let at = find(event.position.x);
                    if known != Some(at) {
                        act(at, window, cx);
                    }
                })
                .on_hover(move |is_over, window, cx| {
                    if !is_over {
                        left(None, window, cx);
                    }
                })
            })
            .when_some(self.hold, |it, act| {
                let press = act.clone();
                let held_by = focus.clone();
                it.track_focus(&focus)
                    .when(ring, |it| it.child(control::focus_ring(4., &p)))
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        window.focus(&held_by, cx);
                        cx.stop_propagation();
                        if let Some(time) = find(event.position.x) {
                            press(Some(time), window, cx);
                        }
                    })
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        let points = points.as_deref().unwrap_or_default();
                        let beside = |is_later| beside(within(points, span), held, is_later, &gaps);
                        let to = match event.keystroke.key.as_str() {
                            _ if event.keystroke.modifiers.modified() => return,
                            "left" => beside(false),
                            "right" => beside(true),
                            "escape" if held.is_some() => None,
                            _ => return,
                        };
                        cx.stop_propagation();
                        if to != held {
                            act(to, window, cx);
                        }
                    })
            });
        div()
            .relative()
            .flex_none()
            .w_full()
            .h(px(over + height + foot))
            .child(plot)
    }
}

/// The time of the point before or after the one that is held. The last one is
/// the first to be held.
fn beside(points: &[Sample], held: Option<f64>, is_later: bool, gaps: &Gaps) -> Option<f64> {
    let mut all = points.iter().filter(|it| gaps.leave(it)).map(|it| it.0);
    let next = match (held, is_later) {
        (None, _) => all.next_back(),
        (Some(at), true) => all.find(|it| *it > at),
        (Some(at), false) => all.take_while(|it| *it < at).last(),
    };
    next.or(held)
}

/// A low [`Graph`] with its name and its value over it, under a line. Such rows
/// follow a large graph.
#[derive(IntoElement)]
pub struct GraphRow {
    id: SharedString,
    name: SharedString,
    value: SharedString,
    graph: Graph,
    remove: Option<(SharedString, At)>,
}

impl GraphRow {
    pub fn new(
        id: impl Into<SharedString>,
        name: impl Into<SharedString>,
        value: impl Into<SharedString>,
        graph: Graph,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            value: value.into(),
            graph: graph.low(),
            remove: None,
        }
    }

    /// A button that removes the row, seen while the pointer or the keyboard is
    /// there. `label` is its tooltip.
    pub fn on_remove(
        mut self,
        label: impl Into<SharedString>,
        remove: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        let remove = move |_: Option<f64>, window: &mut Window, cx: &mut App| remove(window, cx);
        self.remove = Some((label.into(), Rc::new(remove)));
        self
    }
}

impl RenderOnce for GraphRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let group = SharedString::from(format!("{}-row", self.id));
        let button = self.remove.map(|(label, remove)| {
            let key = SharedString::from(format!("{}-inside", self.id));
            // It has the keyboard while the button in it has that.
            let inside = window.use_keyed_state(key, cx, |_, cx| cx.focus_handle());
            let inside = inside.read(cx).clone().tab_stop(false);
            let id = SharedString::from(format!("{}-remove", self.id));
            let button = IconButton::new(id, Icon::X, label).small();
            div()
                .absolute()
                .top(px(5.))
                .right(px(self.graph.gutter))
                .track_focus(&inside)
                .opacity(0.)
                .group_hover(group.clone(), |it| it.opacity(1.))
                .in_focus(|it| it.opacity(1.))
                .child(button.on_click(move |_, window, cx| remove(None, window, cx)))
        });
        let gutter = self.graph.gutter;
        div()
            .id(ElementId::from(group.clone()))
            .group(group)
            .relative()
            .flex_none()
            .w_full()
            .pt(px(8.))
            .pb(px(12.))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right(px(gutter))
                    .h(px(1.))
                    .bg(p.overlay(0.104, 0.152)),
            )
            .child(
                div()
                    .mb(px(6.))
                    .pr(px(gutter + 24.))
                    .flex()
                    .gap(px(6.))
                    .whitespace_nowrap()
                    .text_size(px(size::SMALL))
                    .line_height(px(16.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(p.label2())
                            .child(self.name),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.label())
                            .child(self.value),
                    ),
            )
            .child(self.graph)
            .children(button)
    }
}

/// How the values of the last moments went, without scales, for a row of a
/// list. It shows their own range, but small changes as small.
#[derive(IntoElement)]
pub struct Sparkline {
    points: Rc<[Sample]>,
    color: Hsla,
    size: (f32, f32),
}

impl Sparkline {
    pub fn new(points: impl Into<Rc<[Sample]>>, color: Hsla) -> Self {
        Self {
            points: points.into(),
            color,
            size: (62., 24.),
        }
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = (width, height);
        self
    }
}

/// The least and the greatest value, apart by at least a quarter of the latter.
fn own_range(points: &[Sample]) -> (f32, f32) {
    let values = || points.iter().map(|it| it.1).filter(|it| it.is_finite());
    let (least, most) = (
        values().fold(f32::INFINITY, f32::min),
        values().fold(f32::NEG_INFINITY, f32::max),
    );
    if least > most {
        return (0., 1.);
    }
    let lack = (most.abs() / 4. - (most - least)).max(0.);
    match most - least + lack > 0. {
        true => (least - lack / 2., most + lack / 2.),
        // All are 0.
        false => (0., 1.),
    }
}

impl RenderOnce for Sparkline {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (points, color) = (self.points, self.color);
        let drawing = canvas(
            |_, _, _| {},
            move |bounds: Bounds<Pixels>, (), window, _| {
                let (Some(first), Some(last)) = (points.first(), points.last()) else {
                    return;
                };
                let span = (first.0, last.0);
                if span.0 >= span.1 || !(span.1 - span.0).is_finite() {
                    return;
                }
                // The line stays inside.
                let bounds = bounds.inset(px(THIN / 2.));
                let range = own_range(&points);
                let scale = Scale {
                    bounds,
                    span,
                    range,
                };
                scale.line(&runs(&points, span, &Gaps::default()), THIN, color, window);
            },
        );
        let (width, height) = self.size;
        drawing.flex_none().w(px(width)).h(px(height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scale_has_round_values() {
        assert_eq!(top_for(25.), 30.);
        assert_eq!(top_for(44.), 60.);
        assert_eq!(top_for(0.), 1.);
        assert_eq!(top_for(f32::NAN), 1.);
        assert_eq!(marks(50.), [0., 25., 50.]);
        assert_eq!(marks(100.), [0., 50., 100.]);
        assert_eq!(marks(60.), [0., 20., 40., 60.]);
        assert_eq!(marks(37.).len(), 3);
    }

    #[test]
    fn a_scale_ends_with_its_top() {
        for top in [750_000_000., 1.5e9, 3e9, 59.96, f32::MAX, 1e-45] {
            assert_eq!(marks(top).last(), Some(&top));
        }
        assert!(top_for(f32::MAX).is_finite() && top_for(1e-45) > 0.);
    }

    #[test]
    fn gaps_come_in_any_order() {
        let gaps = Gaps::new(&[(5., 7.), (1., 2.), (6., 9.), (4., 4.), (f64::NAN, 3.)]);
        assert_eq!(*gaps.0, [(1., 2.), (5., 9.)]);
        assert!(gaps.have(8.) && !gaps.have(5.) && !gaps.have(9.) && !gaps.have(3.));
        assert!(gaps.are_between(2., 6.) && !gaps.are_between(2., 5.));
    }

    #[test]
    fn layers_keep_the_same_points() {
        let size = gpui_kit::size(px(50.), px(100.));
        let scale = Scale {
            bounds: Bounds::new(point(px(0.), px(0.)), size),
            span: (0., 1000.),
            range: (0., 1.),
        };
        let layer = |peak: usize| -> Vec<Sample> {
            let value = |it| if it == peak { 1. } else { 0. };
            (0..1000).map(|it| (it as f64, value(it))).collect()
        };
        let kept = scale.thinned(&[&layer(333), &layer(777)]);
        assert!(kept.contains(&333) && kept.contains(&777) && kept.len() < 400);
    }

    #[test]
    fn times_are_apart_and_whole() {
        assert_eq!(times((3., 123.), 580., APART), [30., 60., 90., 120.]);
        assert_eq!(times((0., 1800.), 300., APART), [0., 600., 1200., 1800.]);
        assert!(times((0., 1e9), 600., APART).len() < 10);
    }

    #[test]
    fn a_line_stops_at_a_gap() {
        let points: Vec<_> = (0..10).map(|it| (f64::from(it), 1.)).collect();
        let runs = |gaps: &[(f64, f64)]| -> Vec<usize> {
            let runs = super::runs(&points, (2., 7.), &Gaps::new(gaps));
            runs.iter().map(Vec::len).collect()
        };
        // One more at each end.
        assert_eq!(runs(&[]), [8]);
        assert_eq!(runs(&[(3., 5.)]), [3, 4]);
        assert_eq!(nearest(&points, 4.4, &Gaps::default()), Some((4., 1.)));
        assert_eq!(nearest(&points, 4.4, &Gaps::new(&[(4., 5.)])), None);
        assert_eq!(nearest(&[], 4.4, &Gaps::default()), None);
    }

    #[test]
    fn many_points_keep_their_peaks() {
        let mut points: Vec<Sample> = (0..1000).map(|it| (f64::from(it), 1.)).collect();
        points[505].1 = 9.;
        points[507].1 = -9.;
        let kept = kept(&points, 100.);
        assert!(kept.contains(&505) && kept.contains(&507));
        assert!(kept.len() < 40);
        assert!(kept.is_sorted());
        assert_eq!(kept.last(), Some(&999));
    }

    #[test]
    fn areas_lie_on_top_of_each_other() {
        let plot = |value: f32| Plot::new(vec![(0., value), (1., value)], gpui_kit::blue());
        let edges = heaped(&[plot(1.), plot(2.), plot(f32::MIN)]);
        let tops: Vec<_> = edges.iter().map(|it| it[1].1).collect();
        assert_eq!(tops, [1., 3., 3.]);
        // Without a number in one, there is none in all.
        let edges = heaped(&[plot(1.), plot(f32::INFINITY), plot(f32::NAN)]);
        assert!(edges.iter().flatten().all(|it| it.1.is_nan()));
        let edges = heaped(&[plot(f32::MAX), plot(f32::MAX)]);
        assert!(edges.iter().flatten().all(|it| it.1.is_nan()));
    }

    #[test]
    fn the_arrow_keys_hold_the_next_point() {
        let points = [(0., 1.), (1., 1.), (2., 1.)];
        let beside = |held, later| beside(&points, held, later, &Gaps::default());
        assert_eq!(beside(None, false), Some(2.));
        assert_eq!(beside(Some(1.), true), Some(2.));
        assert_eq!(beside(Some(2.), true), Some(2.));
        assert_eq!(beside(Some(0.), false), Some(0.));
    }

    #[test]
    fn small_changes_look_small() {
        assert_eq!(own_range(&[(0., 100.), (1., 100.)]), (87.5, 112.5));
        assert_eq!(own_range(&[(0., 10.), (1., 100.)]), (10., 100.));
        assert_eq!(own_range(&[(0., 0.)]), (0., 1.));
        assert_eq!(own_range(&[]), (0., 1.));
    }
}
