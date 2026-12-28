//! Sheets: a form over a window, which waits under a veil. For a question or a
//! message, there is [`crate::Alert`].

use crate::baseline::Line;
use crate::control::{self, Float, cancels};
use crate::motion::{Kind, Stage};
use crate::platform::header::Dim;
use crate::popover::cover;
use crate::scroll;
pub use crate::sign::Tone;
use crate::theme::{palette, size, theme};
use crate::{Glyph, Palette, icon};
use gpui_kit::TestSupportExt as _;
use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, Corners, Deferred, Div, FocusHandle, FontWeight, Global, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton,
    ParentElement as _, Pixels, RenderOnce, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, WindowId, deferred, div, px, relative,
};
use std::cell::Cell;
use std::rc::{Rc, Weak};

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
    /// when the sheet opens.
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
    /// too low for that, it scrolls between the header and the buttons.
    pub fn body(mut self, element: impl IntoElement) -> Self {
        self.body.push(element.into_any_element());
        self
    }

    /// Fills the sheet between its header and its buttons. The sheet is
    /// `height` high, or as high as the window allows.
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
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let header = self.header(window, cx);
        // Its size stays, as its contents have theirs.
        let stage = window.use_keyed_state("sheet-stage", cx, |_, _| Rc::new(Stage::default()));
        let stage = stage.read(cx).clone();
        Shown::note(&stage, window, cx);
        let (look, goes) = (stage.look(Kind::Sheet, window, cx), stage.goes());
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
                    .border_t_1()
                    .border_color(p.tile)
                    .child(content)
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
            .max_w_full()
            .max_h_full()
            .when_some(height, |it, height| it.h(px(height)))
            .flex()
            .flex_col()
            .rounded(px(RADIUS))
            .bg(p.bg_popover)
            // Always there, so that its contents stay the same children.
            .child(control::float_shadow(Float::Sheet, RADIUS, &p))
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
                    .py(px(20.))
                    .border_t_1()
                    .border_color(p.tile)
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
            .child(control::float_rim(RADIUS, &p))
            .when(goes, |it| it.child(cover()))
            .focus_trap("sheet", &self.focus);
        veil(sheet, look.veil, &p, window, cx)
    }
}

/// The sheets that are shown, each with its window.
#[derive(Default)]
struct Shown(Vec<(WindowId, Weak<Stage>)>);

impl Global for Shown {}

impl Shown {
    fn note(stage: &Rc<Stage>, window: &Window, cx: &mut App) {
        let id = window.window_handle().window_id();
        let shown = &mut cx.default_global::<Self>().0;
        if !shown.iter().any(|it| it.1.ptr_eq(&Rc::downgrade(stage))) {
            shown.retain(|it| it.0 != id && it.1.strong_count() > 0);
            shown.push((id, Rc::downgrade(stage)));
        }
    }
}

/// Lets the sheet of the window go as that of the system does, and then does
/// `then`, in which the view leaves the sheet out. One that is left out without
/// this is gone at once. For the buttons of a sheet and [`Sheet::on_dismiss`].
pub fn leave(
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    let id = window.window_handle().window_id();
    let shown = cx.try_global::<Shown>().and_then(|shown| {
        let found = shown.0.iter().find(|it| it.0 == id)?;
        found.1.upgrade()
    });
    let Some(stage) = shown else {
        then(window, cx);
        return;
    };
    let left = Rc::downgrade(&stage);
    stage.leave(Kind::Sheet, window, cx, move |window, cx| {
        then(window, cx);
        // The view may show it again, or another one in its place.
        if let Some(stage) = left.upgrade() {
            stage.reset();
        }
    });
}

/// The body of a sheet, which scrolls when there is no room for it. A line parts
/// it from the header then, as soon as it goes under that.
fn scrolling(body: Vec<AnyElement>, p: &Palette, window: &mut Window, cx: &mut App) -> AnyElement {
    let scroll = window.use_keyed_state("sheet-scroll", cx, |_, _| ScrollHandle::new());
    let scroll = scroll.read(cx).clone();
    let line = (scroll.offset().y < px(0.)).then(|| {
        div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(1.))
            .bg(p.tile)
    });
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
        .child(scroll::bar(&scroll, p, window, cx))
        .children(line)
        .into_any_element()
}

/// What a toolbar of the system dims itself: that much of the window from its
/// upper edge, but for the holes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Covered {
    pub height: Pixels,
    pub holes: Vec<(Bounds<Pixels>, Corners<Pixels>)>,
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
    let cloth = || div().absolute().bg(p.scrim.opacity(strength));
    let veil = div()
        .id("sheet-veil")
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .p(px(MARGIN))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .child(cloth().top(covered.height).left_0().right_0().bottom_0())
        .children(covered.holes.into_iter().map(|(it, corners)| {
            let place = cloth().left(it.left()).top(it.top());
            let place = place.w(it.size.width).h(it.size.height);
            let place = place.rounded_tl(corners.top_left);
            let place = place.rounded_tr(corners.top_right);
            let place = place.rounded_br(corners.bottom_right);
            place.rounded_bl(corners.bottom_left)
        }))
        .child(sheet);
    deferred(veil).with_priority(1)
}
