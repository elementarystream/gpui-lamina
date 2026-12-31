//! A panel with an arrow beside what opened it, as a popover of macOS 26. It
//! takes no room and lies over the rest of the window.

use crate::around::{Around, Within};
use crate::control::{self, Float, float, float_edges};
use crate::header::PanelSpot;
use crate::menu;
use crate::motion::{Close, Kind, Look};
use crate::stay::Stay;
use crate::theme::{Palette, size, theme};
use gpui_kit::TestSupportExt as _;
use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ContentMask, Div, Edges, Element, ElementId, FocusHandle,
    GlobalElementId, Hsla, InspectorElementId, InteractiveElement as _, IntoElement, KeyDownEvent,
    LayoutId, ParentElement, Path, PathBuilder, Pixels, Point, Position, RenderOnce, Role,
    SharedString, Size, StatefulInteractiveElement as _, Style, Styled as _, Window, black,
    deferred, div, fill, point, px, relative,
};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) const RADIUS: f32 = 20.;
/// The least room between a panel and the edges of the window.
const MARGIN: f32 = 8.;
/// How far the shadow of a panel reaches, and more.
const SHADOW: f32 = 60.;
/// Between a control and its panel, for the arrow.
const GAP: f32 = 13.;

/// Where a panel of that `width` begins, and the middle of its arrow: with the
/// middle of both at `middle`, as far as the window has room.
pub(crate) fn beside(middle: Pixels, width: Pixels, window: Pixels) -> (Pixels, Pixels) {
    let most = window - width - px(MARGIN);
    let left = (middle - width / 2.).min(most).max(px(MARGIN));
    // The arrow stays off the round corners.
    let edge = px(RADIUS + Arrow::HALF);
    let arrow = middle.min(left + width - edge).max(left + edge);
    (left, arrow)
}

/// A panel under or above a control. It is a child of an element round the
/// control, there only while it is open:
///
/// ```ignore
/// div()
///     .relative()
///     .child(Button::new("size", "Size"))
///     .children(is_open.then(|| Popover::new("size-panel", 240., close).child(content)))
/// ```
///
/// The header of a window has panels of its own, see
/// [`crate::HeaderPanel`].
#[derive(IntoElement)]
pub struct Popover {
    id: ElementId,
    label: Option<SharedString>,
    width: f32,
    above: bool,
    focus: Option<FocusHandle>,
    close: Close,
    children: Vec<AnyElement>,
}

impl Popover {
    /// `close` runs when the user leaves the panel, with Escape or with a
    /// press outside of it, once the panel went. One that the view leaves out
    /// by itself is gone at once.
    pub fn new(
        id: impl Into<ElementId>,
        width: f32,
        close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: None,
            width,
            above: false,
            focus: None,
            close: Rc::new(close),
            children: Vec::new(),
        }
    }

    /// What a screen reader says.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Opens above the control. Otherwise it does so only where the window has
    /// no room below.
    pub fn above(mut self) -> Self {
        self.above = true;
        self
    }

    /// What has the keyboard first. Without this it is the panel itself.
    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }
}

impl ParentElement for Popover {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// The place of a control in the contents of the window.
fn within(control: Bounds<Pixels>, inside: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(control.origin - inside.origin, control.size)
}

/// The most that a panel may be high beside the control.
fn room(button: Bounds<Pixels>, window: Pixels) -> Pixels {
    let (up, down) = (button.top(), window - button.bottom());
    (up.max(down) - px(GAP + MARGIN)).max(px(100.))
}

/// Whether a panel of that `height` is above the control, and where it begins.
fn side(button: Bounds<Pixels>, height: Pixels, window: Pixels, above: bool) -> (bool, Pixels) {
    let (up, down) = (button.top() - px(GAP) - height, button.bottom() + px(GAP));
    let fits_down = down + height <= window - px(MARGIN);
    match up >= px(MARGIN) && (above || !fits_down) {
        true => (true, up),
        false => (false, down),
    }
}

impl RenderOnce for Popover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Also over a chosen row it has a ground of its own.
        let p = theme(cx).palette;
        let around = Around::no_row();
        let stay = Stay::follow(&self.id, window, cx);
        let (focus, entered, look, goes, close) = {
            let stay = stay.read(cx);
            (
                stay.focus.clone(),
                stay.entered.clone(),
                stay.stage.look(Kind::Popover, window, cx),
                stay.stage.goes(),
                stay.gently(Kind::Popover, self.close),
            )
        };
        // Where the control is.
        let button = window.use_keyed_state((self.id.clone(), "button"), cx, |_, _| {
            Rc::new(Cell::new(Bounds::default()))
        });
        let button = button.read(cx).clone();
        let first = self.focus.unwrap_or_else(|| focus.clone());
        let (escape, outside) = (close.clone(), close);
        let marked = button.clone();
        let inside = control::window_area(window);
        let panel = div()
            .id(self.id.clone())
            .test_support()
            .role(Role::Dialog)
            .when_some(self.label, |it, label| it.aria_label(label))
            .occlude()
            .w(px(self.width))
            .max_h(room(within(button.get(), inside), inside.size.height))
            .overflow_y_scroll()
            .rounded(px(RADIUS))
            .text_size(px(size::BASE))
            .text_color(p.text)
            .on_mouse_down_out(move |event, window, cx| {
                if menu::takes_press(window, cx) {
                    return;
                }
                // A press on the control would open the panel again.
                if button.get().contains(&event.position) {
                    cx.stop_propagation();
                    window.prevent_default();
                }
                outside(window, cx);
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if control::cancels(&event.keystroke) {
                    escape(window, cx);
                    cx.stop_propagation();
                } else if event.keystroke.key == "enter" {
                    // A sheet that it is in leaves this one to the panel.
                    window.prevent_default();
                }
            })
            .children(self.children.into_iter().map(|it| Within(around, it)))
            .when(goes, |it| it.child(cover()))
            // Tab goes round in the panel, so that Escape still reaches it.
            .focus_trap(self.id, &focus);
        let above = self.above;
        // A sheet of the system shows nothing beyond its edges.
        let is_beyond = Around::now().is_native;
        let (child, frame) = framed(panel, look, &p);
        let layer = Layer {
            child,
            frame,
            system_frame: None,
            is_beyond,
            look,
            place: Box::new(move |bounds, size, window, _| {
                // The room beside the control is known from the next frame on.
                if marked.replace(bounds) != bounds {
                    window.on_next_frame(|window, _| window.refresh());
                }
                let inside = control::window_area(window);
                let (room, bounds) = (inside.size, within(bounds, inside));
                let (left, arrow) = beside(bounds.center().x, size.width, room.width);
                let (is_above, top) = side(bounds, size.height, room.height, above);
                Some(PanelSpot {
                    origin: inside.origin + point(left, top),
                    arrow: Some(inside.left() + arrow),
                    is_above,
                })
            }),
            painted: Box::new(|| {}),
            arrow: Arrow::new(&p),
            first: Some(first),
            entered,
        };
        let layer = deferred(layer).with_priority(1);
        match is_beyond {
            true => layer.beyond_window(),
            false => layer,
        }
    }
}

/// Lies over the contents of a panel that goes, which take no press then.
pub(crate) fn cover() -> Div {
    div().absolute().inset_0().occlude()
}

/// The frame of a panel that comes or goes, for the size of its contents.
type Frame = Box<dyn FnOnce(Size<Pixels>) -> AnyElement>;

/// The contents of a panel in its frame. While the panel comes or goes, the
/// frame has another size, so the [`Layer`] puts it behind them then. The
/// toolkit cannot scale the contents: they go with the corner of the frame,
/// show as far as it reaches, and are fainter than it.
pub(crate) fn framed(
    body: impl IntoElement,
    look: Look,
    p: &Palette,
) -> (AnyElement, Option<Frame>) {
    if look.is_still() {
        let still = float(body, Float::Panel, RADIUS, 1., p);
        return (still.into_any_element(), None);
    }
    let body = div()
        .relative()
        .opacity(look.opacity * look.scale.min(1.))
        .child(body);
    let p = *p;
    let frame = move |size: Size<Pixels>| {
        let room = div().w(size.width).h(size.height);
        let radius = RADIUS * look.scale;
        float(room, Float::Panel, radius, look.opacity, &p).into_any_element()
    };
    (body.into_any_element(), Some(Box::new(frame)))
}

/// The arrow of a popover of macOS 26, measured on one: 10.5 points high,
/// with sides of 45 degrees and three bends of a radius of 5.
#[derive(Clone, Copy, Default)]
pub(crate) struct Arrow {
    fill: Hsla,
    rim: Hsla,
    outer: Hsla,
    /// Whether it is under the panel and points down.
    down: bool,
    look: Look,
}

impl Arrow {
    const HALF: f32 = 14.7;
    const BEND: f32 = 5.;
    const HEIGHT: f32 = 10.5;

    pub fn new(p: &Palette) -> Self {
        let (rim, outer) = float_edges(p);
        Self {
            fill: p.bg_panel,
            rim,
            outer,
            down: false,
            look: Look::STILL,
        }
    }

    /// The outline from one end of the foot to the other, moved into the panel
    /// by `into`, on a base of that height.
    fn trace(
        &self,
        mut path: PathBuilder,
        foot: Point<Pixels>,
        into: f32,
        base: f32,
    ) -> Option<Path> {
        let scale = self.look.scale;
        let at = |x: f32, y: f32| {
            let (x, y) = (x * scale, y * scale + into);
            foot + point(px(x), px(if self.down { -y } else { y }))
        };
        let bend = px(Self::BEND * scale);
        let bend = point(bend, bend);
        path.move_to(at(-Self::HALF, 0.));
        path.arc_to(bend, px(0.), false, self.down, at(-11.14, -1.46));
        path.line_to(at(-3.54, -9.06));
        path.arc_to(bend, px(0.), false, !self.down, at(3.54, -9.06));
        path.line_to(at(11.14, -1.46));
        path.arc_to(bend, px(0.), false, self.down, at(Self::HALF, 0.));
        if base > 0. {
            path.line_to(at(Self::HALF, base));
            path.line_to(at(-Self::HALF, base));
        }
        path.build().ok()
    }

    /// `foot` is the point of the panel's edge beside the tip.
    fn paint(&self, foot: Point<Pixels>, window: &mut Window) {
        let line = PathBuilder::stroke(px(1.));
        let parts = [
            // Half of the line is outside of the arrow; the fill covers the
            // other one.
            (self.trace(line, foot, 0., 0.), self.outer),
            (self.trace(PathBuilder::fill(), foot, 0., 1.), self.rim),
            // Along the sides this leaves a rim of one point, and it covers
            // the line of the panel at the foot.
            (self.trace(PathBuilder::fill(), foot, 1.41, 2.), self.fill),
        ];
        for (path, color) in parts {
            if let Some(path) = path {
                window.paint_path(path, color.opacity(self.look.opacity));
            }
        }
    }
}

/// Gets where the layer itself is and the size of its child.
type Place =
    Box<dyn FnOnce(Bounds<Pixels>, Size<Pixels>, &mut Window, &mut App) -> Option<PanelSpot>>;

impl From<Point<Pixels>> for PanelSpot {
    fn from(origin: Point<Pixels>) -> Self {
        Self {
            origin,
            arrow: None,
            is_above: false,
        }
    }
}

/// Where the frame and the arrow of a panel are that is at `scale` on its way:
/// it grows out of the `tip`.
fn grown(panel: Bounds<Pixels>, tip: Point<Pixels>, scale: f32) -> Bounds<Pixels> {
    Bounds {
        origin: tip + (panel.origin - tip) * scale,
        size: panel.size.map(|it| it * scale),
    }
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            child: div().into_any_element(),
            place: Box::new(|_, _, _, _| None),
            painted: Box::new(|| {}),
            arrow: Arrow::default(),
            frame: None,
            system_frame: None,
            is_beyond: false,
            look: Look::STILL,
            first: None,
            entered: Rc::default(),
        }
    }
}

/// Puts its child where `place` says once the size of the child is known, or
/// leaves it out of the frame.
pub(crate) struct Layer {
    pub child: AnyElement,
    pub place: Place,
    pub painted: Box<dyn FnOnce()>,
    pub arrow: Arrow,
    /// What is behind the child while the panel comes or goes.
    pub frame: Option<Frame>,
    /// The system draws the frame and the arrow, which grow by themselves, at
    /// most to that scale. One that does not grow shows no more than what is
    /// within it.
    pub system_frame: Option<f32>,
    /// It leaves the window, or the sheet that it is in.
    pub is_beyond: bool,
    pub look: Look,
    /// What gets the keyboard once the panel is there.
    pub first: Option<FocusHandle>,
    pub entered: Rc<Cell<bool>>,
}

pub(crate) struct Placed {
    spot: PanelSpot,
    /// Where the frame is.
    panel: Bounds<Pixels>,
    frame: Option<AnyElement>,
    is_moving: bool,
    /// All that the panel takes on its way in a frame of the system.
    reach: Option<Bounds<Pixels>>,
}

impl Placed {
    /// What of the child shows.
    fn mask(&self) -> Option<ContentMask<Pixels>> {
        self.is_moving.then_some(ContentMask { bounds: self.panel })
    }
}

impl Element for Layer {
    type RequestLayoutState = LayoutId;
    type PrepaintState = Option<Placed>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayoutId) {
        // Absolute, it is as wide as its contents and not as the control.
        let child = std::mem::replace(&mut self.child, div().into_any_element());
        self.child = div().absolute().child(child).into_any_element();
        let child = self.child.request_layout(window, cx);
        // Over the element that it is in, whose place it then knows.
        let mut style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        style.inset.top = px(0.).into();
        style.inset.left = px(0.).into();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [child], cx), child)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child: &mut LayoutId,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Placed> {
        let size = window.layout_bounds(*child).size;
        let place = std::mem::replace(&mut self.place, Box::new(|_, _, _, _| None));
        let spot = place(bounds, size, window, cx)?;
        let mut panel = Bounds::new(spot.origin, size);
        let frame = self.frame.take().zip(spot.arrow).map(|(frame, arrow)| {
            let tip = match spot.is_above {
                true => panel.bottom() + px(Arrow::HEIGHT),
                false => panel.top() - px(Arrow::HEIGHT),
            };
            panel = grown(panel, point(arrow, tip), self.look.scale);
            let mut frame = frame(panel.size);
            frame.prepaint_as_root(panel.origin, panel.size.into(), window, cx);
            frame
        });
        let reach = self.system_frame.map(|most| {
            let arrow = spot.arrow.unwrap_or(panel.center().x);
            let tip = point(arrow, panel.top() - px(Arrow::HEIGHT));
            let largest = panel.union(&grown(panel, tip, most));
            panel = grown(panel, tip, self.look.scale);
            Bounds::new(largest.origin, largest.size.map(|it| it.ceil()))
        });
        let is_still = self.look.is_still() && self.system_frame != Some(1.);
        let is_moving = frame.is_some() || (reach.is_some() && !is_still);
        let reach = reach.or_else(|| {
            let at = spot.arrow.filter(|_| self.is_beyond)?;
            let still = Bounds::new(spot.origin, size);
            let tip = match spot.is_above {
                true => point(at, still.bottom() + px(Arrow::HEIGHT)),
                false => point(at, still.top() - px(Arrow::HEIGHT)),
            };
            let largest = still.union(&grown(still, tip, Kind::LARGEST));
            Some(largest.extend(Edges::all(px(SHADOW))))
        });
        let placed = Placed {
            spot,
            panel,
            is_moving,
            frame,
            reach,
        };
        window.with_content_mask(placed.mask(), |window| {
            window.with_element_offset(placed.panel.origin - bounds.origin, |window| {
                self.child.prepaint(window, cx);
            });
        });
        if !self.entered.replace(true)
            && let Some(first) = self.first.clone()
        {
            window.defer(cx, move |window, cx| window.focus(&first, cx));
        }
        Some(placed)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayoutId,
        placed: &mut Option<Placed>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(placed) = placed else {
            return;
        };
        if let Some(frame) = &mut placed.frame {
            frame.paint(window, cx);
        }
        if let Some(reach) = placed.reach {
            // The surface of the panel is as large as what is on it. The
            // system stretches the last picture when that changes, so this
            // keeps it at one size.
            window.paint_quad(fill(reach, black().opacity(0.001)));
        }
        window.with_content_mask(placed.mask(), |window| self.child.paint(window, cx));
        let spot = placed.spot;
        if let Some(arrow) = spot.arrow.filter(|_| self.system_frame.is_none()) {
            (self.arrow.down, self.arrow.look) = (spot.is_above, self.look);
            let foot = match spot.is_above {
                true => placed.panel.bottom(),
                false => placed.panel.top(),
            };
            self.arrow.paint(point(arrow, foot), window);
        }
        std::mem::replace(&mut self.painted, Box::new(|| {}))();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::size;

    #[test]
    fn a_panel_goes_where_the_window_has_room() {
        let at = |y: f32, above| {
            let button = Bounds::new(point(px(100.), px(y)), size(px(80.), px(24.)));
            side(button, px(200.), px(600.), above)
        };
        assert_eq!(at(100., false), (false, px(137.)));
        assert_eq!(at(500., false), (true, px(287.)));
        assert_eq!(at(300., true), (true, px(87.)));
        // No room above.
        assert_eq!(at(100., true), (false, px(137.)));
    }
}
