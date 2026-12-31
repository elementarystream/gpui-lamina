//! Sheets: a form over a window, which waits under a veil. For a question or a
//! message, there is [`crate::Alert`]. On a Mac it is a sheet of the system,
//! with the contents that GPUI draws.

use crate::around::{Around, Within};
use crate::baseline::Line;
use crate::control::{self, Corner, Float, cancels, in_corners};
use crate::drawn::is_drawn;
use crate::header::buttons::over_veil;
use crate::motion::{Kind, Look, Stage};
use crate::platform;
use crate::platform::header::Dim;
use crate::popover::{Layer, cover};
use crate::scroll;
pub use crate::sign::Tone;
use crate::theme::{palette, size, theme};
use crate::{Glyph, Palette, icon};
use gpui_kit::TestSupportExt as _;
use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, Deferred, Div, ElementId, FocusHandle, FontWeight, Global, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton,
    ParentElement as _, Pixels, RenderOnce, Role, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, WindowId, deferred, div, px, relative,
};
use std::cell::Cell;
use std::rc::{Rc, Weak};

/// Whether sheets are those of the system, where that has them.
pub fn is_native() -> bool {
    cfg!(target_os = "macos") && !is_drawn("LAMINA_SHEET")
}

type Action = Box<dyn Fn(&mut Window, &mut App)>;

const TILE: f32 = 44.;
/// The corner that AppKit gives a sheet, fitted with a circle.
pub(crate) const RADIUS: f32 = 26.;
const INSET: f32 = 20.;
/// The least room between a sheet and the edges of its window.
pub(crate) const MARGIN: f32 = 16.;
const TITLE_LINE: f32 = 1.3;
const TITLE_GAP: f32 = 3.;

/// The colours of the icon in the header.
fn colors(tone: Tone, p: &Palette) -> (Hsla, Hsla) {
    match tone {
        Tone::Warning => (p.warn_tint, p.warn),
        tone => tone.colors(p),
    }
}

/// A sheet with an icon, a title and a line under it, a body and buttons.
#[derive(IntoElement)]
pub struct Sheet {
    title: SharedString,
    under: SharedString,
    icon: Option<Glyph>,
    beside: Vec<AnyElement>,
    tone: Tone,
    width: f32,
    body: Vec<AnyElement>,
    /// A height and what fills it from edge to edge in place of the body.
    content: Option<(f32, AnyElement)>,
    leading: Vec<AnyElement>,
    buttons: Vec<AnyElement>,
    focus: FocusHandle,
    dismiss: Option<Action>,
    submit: Option<Action>,
}

impl Sheet {
    /// `focus` keeps the keyboard in the sheet; the view gives it the focus
    /// when the sheet opens. Two sheets at once need one each; the later one is
    /// above the other.
    pub fn new(
        focus: &FocusHandle,
        icon: impl Into<Glyph>,
        title: impl Into<SharedString>,
    ) -> Self {
        Self {
            icon: Some(icon.into()),
            ..Self::plain(focus, title)
        }
    }

    /// The same without an icon.
    pub fn plain(focus: &FocusHandle, title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            under: SharedString::default(),
            icon: None,
            beside: Vec::new(),
            tone: Tone::Neutral,
            width: 460.,
            body: Vec::new(),
            content: None,
            leading: Vec::new(),
            buttons: Vec::new(),
            focus: focus.clone(),
            dismiss: None,
            submit: None,
        }
    }

    pub fn under(mut self, text: impl Into<SharedString>) -> Self {
        self.under = text.into();
        self
    }

    /// A control at the right of the title, for what the whole sheet is about.
    pub fn beside_title(mut self, element: impl IntoElement) -> Self {
        self.beside.push(element.into_any_element());
        self
    }

    /// Colours the icon.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Adds to the body, which is as high as what is in it. Where the window is
    /// too low for that, or the screen for a sheet of the system, it scrolls
    /// between the header and the buttons.
    pub fn body(mut self, element: impl IntoElement) -> Self {
        self.body.push(element.into_any_element());
        self
    }

    /// Fills the sheet between its header and its buttons. The sheet is
    /// `height` high, or as high as the window allows, or the screen for a sheet
    /// of the system.
    pub fn content(mut self, height: f32, element: impl IntoElement) -> Self {
        self.content = Some((height, element.into_any_element()));
        self
    }

    /// An element at the other end of the buttons' row.
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading.push(element.into_any_element());
        self
    }

    pub fn button(mut self, button: impl IntoElement) -> Self {
        self.buttons.push(button.into_any_element());
        self
    }

    /// What Escape does, and ⌘. on a Mac.
    pub fn on_dismiss(mut self, dismiss: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.dismiss = Some(Box::new(dismiss));
        self
    }

    /// What Return does. As in a sheet of the system, it does so also while a
    /// control has the keyboard, which Space presses.
    pub fn on_submit(mut self, submit: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.submit = Some(Box::new(submit));
        self
    }

    /// The icon, and beside it the title over the second line. The ink of the
    /// two lines, from the capitals to the last baseline, is centred on the
    /// icon; a second line that wraps grows down.
    fn header(&mut self, window: &Window, cx: &App) -> Div {
        let p = palette(cx);
        let font = theme(cx).ui_font();
        let (background, color) = colors(self.tone, &p);
        // Without an icon it has the size that AppKit gives it.
        let title_size = match self.icon {
            Some(_) => size::HEADLINE,
            None => size::BASE,
        };
        let title = Line::new(font.clone(), title_size)
            .relative(TITLE_LINE)
            .metrics(window, &self.title);
        let under = Line::new(font, size::SMALL).metrics(window, &self.under);
        let bottom = match self.under.is_empty() {
            true => title.baseline,
            false => title.height + TITLE_GAP + under.baseline,
        };
        let top = match self.icon {
            Some(_) => (TILE - (bottom - title.cap_top())) / 2. - title.cap_top(),
            None => 0.,
        };
        let texts = div()
            .flex_1()
            .min_w_0()
            .mt(px(top))
            .child(
                div()
                    .text_size(px(title_size))
                    .font_weight(FontWeight::BOLD)
                    .line_height(relative(TITLE_LINE))
                    .child(self.title.clone()),
            )
            .when(!self.under.is_empty(), |it| {
                it.child(
                    div()
                        .mt(px(TITLE_GAP))
                        .text_size(px(size::SMALL))
                        .text_color(p.text2)
                        .child(self.under.clone()),
                )
            });
        let has_icon = self.icon.is_some();
        let tile = self.icon.take().map(|it| {
            div()
                .size(px(TILE))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(10.))
                .bg(background)
                .child(icon(it, 22., color))
        });
        let beside = (!self.beside.is_empty()).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                // In the middle of the icon, or else of the two lines.
                .when(has_icon, |it| it.h(px(TILE)))
                .children(std::mem::take(&mut self.beside))
        });
        div()
            .flex()
            .flex_none()
            .when(!has_icon, |it| it.items_center())
            .gap(px(14.))
            .px(px(INSET))
            .pt(px(INSET))
            .children(tile)
            .child(texts)
            .children(beside)
    }
}

impl RenderOnce for Sheet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // There can be another sheet beside it, which lies above.
        let id = ElementId::from(&self.focus);
        // Also over a chosen row it has a ground of its own.
        let around = Around::no_row();
        let sheet = around.within(|| window.with_id(id.clone(), |window| self.shown(window, cx)));
        let sheet = Within(around, sheet);
        div().id(id).absolute().inset_0().child(sheet)
    }
}

impl Sheet {
    fn shown(mut self, window: &mut Window, cx: &mut App) -> AnyElement {
        let p = palette(cx);
        let header = self.header(window, cx);
        // Its size stays, as its contents have theirs.
        let stage = window.use_keyed_state("sheet-stage", cx, |_, _| Rc::new(Stage::default()));
        let stage = stage.read(cx).clone();
        let native = is_native().then(|| native(&self.title, &stage, window, cx));
        let native = native.flatten();
        let waits = Shown::note(&stage, native.as_ref(), window, cx);
        let goes = stage.goes();
        let is_covered = native.as_ref().is_some_and(|it| it.is_covered());
        let look = match native {
            Some(_) => Look::STILL,
            None => stage.look(Kind::Sheet, window, cx),
        };
        let (dismiss, submit) = (self.dismiss, self.submit);
        let submitted =
            window.use_keyed_state("sheet-return", cx, |_, _| Rc::new(Cell::new(false)));
        let submitted = submitted.read(cx).clone();
        let released = submitted.clone();
        let (height, body) = match self.content {
            Some((height, content)) => (
                Some(height),
                div()
                    .flex_1()
                    .min_h_0()
                    .mt(px(16.))
                    .pt(px(1.))
                    .relative()
                    .child(content)
                    .child(line(&p))
                    .into_any_element(),
            ),
            None => (None, scrolling(self.body, &p, window, cx)),
        };
        let sheet = div()
            .id("sheet")
            .test_support()
            .role(Role::Dialog)
            .aria_label(self.title)
            .aria_description(self.under)
            // What is under the veil is out of reach for a screen reader, too.
            .a11y_synthetic_children(|builder| builder.parent_node().set_modal())
            .tab_group()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if goes {
                    cx.stop_propagation();
                    return;
                }
                let is_return = event.keystroke.key == "enter";
                let action = match is_return {
                    _ if cancels(&event.keystroke) => &dismiss,
                    // Not that of a popover in the sheet.
                    true if !window.default_prevented() => &submit,
                    _ => return,
                };
                if let Some(action) = action {
                    submitted.set(is_return);
                    action(window, cx);
                    cx.stop_propagation();
                }
            })
            // A control is pressed once the key comes up.
            .capture_key_up(move |event: &KeyUpEvent, _, cx| {
                if event.keystroke.key == "enter" && released.take() {
                    cx.stop_propagation();
                }
            })
            .w(px(self.width))
            .map(|it| match native {
                // It may be larger than its window, but not than the screen.
                Some(_) => it.max_h(px((screen(window, cx) - 2. * MARGIN).max(200.))),
                None => it.max_w_full().max_h_full(),
            })
            .when_some(height, |it, height| it.h(px(height)))
            .flex()
            .flex_col()
            // The system draws its own frame.
            .when(native.is_none(), |it| {
                let it = it.rounded(px(RADIUS)).bg(p.bg_popover);
                it.child(control::float_shadow(Float::Sheet, RADIUS, &p))
            })
            .relative()
            .top(px(-look.up))
            .opacity(look.opacity)
            .text_size(px(size::BASE))
            .text_color(p.text)
            .child(header)
            .child(body)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .px(px(INSET))
                    .pt(px(21.))
                    .pb(px(20.))
                    .relative()
                    .child(line(&p))
                    .children(self.leading)
                    .child(div().flex_1())
                    .child(
                        // As those of AppKit they are as wide as the widest.
                        div()
                            .grid()
                            .grid_cols(u16::try_from(self.buttons.len()).unwrap_or(1).max(1))
                            .gap(px(8.))
                            .children(self.buttons),
                    ),
            )
            .when(native.is_none(), |it| {
                it.child(control::float_rim(RADIUS, &p))
            })
            .when(goes || is_covered, |it| it.child(cover()))
            .focus_trap("sheet", &self.focus);
        match native {
            Some(native) => over_blind(over_window(sheet, &native, goes, waits)).into_any_element(),
            None => veil(sheet, look.veil, &p, window, cx).into_any_element(),
        }
    }
}

/// The sheets that are shown, each with its window. One is above those before
/// it.
#[derive(Default)]
struct Shown(Vec<Open>);

struct Open {
    window: WindowId,
    stage: Weak<Stage>,
    native: Weak<platform::sheet::Shown>,
}

impl Global for Shown {}

impl Shown {
    /// Notes a sheet of this frame, and returns whether one below it is not
    /// there yet.
    fn note(
        stage: &Rc<Stage>,
        native: Option<&Rc<platform::sheet::Shown>>,
        window: &Window,
        cx: &mut App,
    ) -> bool {
        let id = window.window_handle().window_id();
        let shown = &mut cx.default_global::<Self>().0;
        let stage = Rc::downgrade(stage);
        let native = native.map(Rc::downgrade).unwrap_or_default();
        shown.retain(|it| it.stage.strong_count() > 0);
        let place = shown.iter().position(|it| it.stage.ptr_eq(&stage));
        let place = place.unwrap_or(shown.len());
        let below = shown[..place].iter().filter(|it| it.window == id);
        let waits = below
            .filter_map(|it| it.native.upgrade())
            .any(|it| !it.is_open());
        match shown.get_mut(place) {
            Some(open) => open.native = native,
            None => shown.push(Open {
                window: id,
                stage,
                native,
            }),
        }
        waits
    }
}

/// Lets the sheet of the window, or the upper one of several, go as that of the
/// system does, and then does `then`, in which the view leaves the sheet out.
/// One that GPUI draws is gone at once when it is left out without this. For
/// the buttons of a sheet and [`Sheet::on_dismiss`]. While a sheet goes, another
/// call does nothing, and drops its `then`.
pub fn leave(
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    let id = window.window_handle().window_id();
    let shown = cx.try_global::<Shown>().and_then(|shown| {
        let mut own = shown.0.iter().rev().filter(|it| it.window == id);
        own.find_map(|it| Some((it.stage.upgrade()?, it.native.upgrade())))
    });
    let Some((stage, native)) = shown else {
        then(window, cx);
        return;
    };
    let left = Rc::downgrade(&stage);
    let then = move |window: &mut Window, cx: &mut App| {
        then(window, cx);
        // The view may show it again, or another one in its place.
        if let Some(stage) = left.upgrade() {
            stage.reset();
        }
    };
    match native {
        // The system has a motion of its own.
        Some(native) => {
            if stage.go(window) {
                native.end(then);
            }
        }
        None => stage.leave(Kind::Sheet, window, cx, then),
    }
}

/// The sheet of the system for this one.
fn native(
    title: &SharedString,
    stage: &Stage,
    window: &mut Window,
    cx: &mut App,
) -> Option<Rc<platform::sheet::Shown>> {
    let state = window.use_keyed_state("sheet-native", cx, |_, _| None);
    let last: Option<Rc<platform::sheet::Shown>> = state.read(cx).clone();
    let last = last.filter(|it| !it.is_over() || stage.goes());
    let shown = last.or_else(|| platform::sheet::Shown::new(window, cx).map(Rc::new));
    if let Some(shown) = &shown {
        shown.dress(title, cx);
    }
    state.update(cx, |state, _| state.clone_from(&shown));
    shown
}

/// How high the screen of the window is.
fn screen(window: &Window, cx: &App) -> f32 {
    let screen = window.display(cx).map(|it| it.visible_bounds());
    screen.map_or(f32::MAX, |it| it.size.height.into())
}

/// The contents of a sheet of the system, above the window.
fn over_window(
    sheet: impl IntoElement,
    native: &platform::sheet::Shown,
    goes: bool,
    waits: bool,
) -> Deferred {
    let place = native.place();
    let opacity = if native.is_ready() { 1. } else { 0. };
    let around = Around {
        is_native: true,
        goes,
        on_accent: false,
    };
    let sheet = Within(around, sheet.into_any_element());
    let layer = Layer {
        child: div().opacity(opacity).child(sheet).into_any_element(),
        place: Box::new(move |_, size, window, _| {
            // The sheet below has to be there first.
            let area = window.content_mask().bounds;
            let place = (!waits).then(|| place(size, area)).flatten()?;
            Some(place.origin.into())
        }),
        painted: Box::new(native.painted()),
        system_frame: Some(1.),
        ..Layer::default()
    };
    deferred(layer).with_priority(1).beyond_window()
}

/// A line at the upper edge of a part of the sheet, up to the rim of that.
fn line(p: &Palette) -> Div {
    div()
        .absolute()
        .top_0()
        .left(px(1.))
        .right(px(1.))
        .h(px(1.))
        .bg(p.tile)
}

/// The body of a sheet, which scrolls when there is no room for it. A line parts
/// it from the header then, as soon as it goes under that.
fn scrolling(body: Vec<AnyElement>, p: &Palette, window: &mut Window, cx: &mut App) -> AnyElement {
    let scroll = window.use_keyed_state("sheet-scroll", cx, |_, _| ScrollHandle::new());
    let scroll = scroll.read(cx).clone();
    let line = (scroll.offset().y < px(0.)).then(|| line(p));
    let body = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(12.))
        .px(px(INSET))
        .pt(px(6.))
        .pb(px(18.))
        .children(body);
    let scrolls = div()
        .id("sheet-body")
        .flex()
        .flex_col()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .child(body);
    div()
        .relative()
        // The rest of the way from the header.
        .mt(px(10.))
        .flex()
        .flex_col()
        .min_h_0()
        .child(scrolls)
        .child(scroll::bar("scroll-moved", &scroll, p, window, cx))
        .children(line)
        .into_any_element()
}

/// What a toolbar of the system dims itself: that much of the window from its
/// upper edge, but for the holes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Covered {
    pub height: Pixels,
    pub holes: Vec<Bounds<Pixels>>,
}

/// Keeps the pointer from what is under a sheet.
fn blind() -> Stateful<Div> {
    div()
        .id("sheet-veil")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
}

/// Covers the window for the pointer, under a sheet that the system shows. It
/// goes by the place in the window, also on the surface of the sheet.
fn over_blind(sheet: impl IntoElement) -> Div {
    let blind = deferred(blind()).with_priority(1);
    div().absolute().inset_0().child(blind).child(sheet)
}

/// Lays a veil over the window and `sheet` in its middle. `strength` is how
/// much of the veil is there.
pub(crate) fn veil(
    sheet: impl IntoElement,
    strength: f32,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Deferred {
    let dim = window.use_keyed_state("sheet-dim", cx, |_, _| None::<Dim>);
    let covered = dim.update(cx, |dim, _| {
        if !dim.as_ref().is_some_and(Dim::is_there) {
            *dim = Dim::of(window);
        }
        dim.as_ref().map(|it| it.show(strength, p.scrim))
    });
    let covered = covered.unwrap_or_default();
    let part = || div().absolute().bg(p.scrim.opacity(strength));
    let cloth = part().top(covered.height).left_0().right_0().bottom_0();
    let cloth = in_corners(cloth, Corner::All, window, cx);
    let veil = blind()
        .flex()
        .items_center()
        .justify_center()
        .p(px(MARGIN))
        .child(cloth)
        .children(covered.holes.into_iter().map(|it| {
            let place = part().left(it.left()).top(it.top());
            place.w(it.size.width).h(it.size.height)
        }))
        .children(over_veil(window, cx))
        .child(sheet);
    deferred(veil).with_priority(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, Context, Render, TestAppContext, size};

    struct Under(usize);

    impl Render for Under {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let press = cx.listener(|this, _, _, _| this.0 += 1);
            let under = div().id("under").test_support().size_full();
            div()
                .size_full()
                .relative()
                .child(under.on_mouse_down(MouseButton::Left, press))
                .when(self.0 > 0, |it| it.child(over_blind(div())))
        }
    }

    #[gpui_kit::test]
    fn no_press_reaches_the_window_under_a_native_sheet(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let mut page = None;
        let window = cx.open_window(size(px(300.), px(200.)), |window, cx| {
            let view = cx.new(|_| Under(0));
            page = Some(view.clone());
            Root::new(view, window, cx)
        });
        let page = page.unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("under", cx);
            assert_eq!(page.read(cx).0, 1);
            page.update(cx, |_, cx| cx.notify());
            window.render_frame(cx);
            window.click("under", cx);
            assert_eq!(page.read(cx).0, 1);
        })
        .unwrap();
    }
}
