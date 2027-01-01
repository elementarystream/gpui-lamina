//! The buttons of a window at the end of its header, where the header takes the
//! place of the title bar of the system: on Windows, and on Linux where the
//! desktop leaves the frame of the window to the app. They look as those of the
//! system do.

use super::HEIGHT;
use crate::control::window_drag;
use crate::text::Found;
use crate::theme::palette;
use crate::words::words;
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AccessibleAction, App, Bounds, ContentMask, Decorations, Div, Global, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, PathBuilder, Pixels,
    Role, SharedString, StatefulInteractiveElement as _, StrokeOptions, Styled as _, Window,
    WindowButton, WindowControlArea, WindowId, canvas, div, point, px, rgb, white,
};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;

/// How high they are over the tabs of a header.
pub(super) const OVER_TABS: f32 = 32.;

/// Whether the window may close.
type Asks = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

/// Whose buttons they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Windows11,
    Windows10,
    Gnome,
}

impl Look {
    fn is_windows(self) -> bool {
        self != Self::Gnome
    }

    /// How wide one is, and what is free after the last one.
    fn width(self) -> (f32, f32) {
        match self {
            // From the disc, 11 to the edge of the window with the line round that.
            Self::Gnome => (37., 4.),
            _ => (46., 0.),
        }
    }

    /// The one of `LAMINA_BUTTONS`.
    fn tried() -> Option<Self> {
        match std::env::var("LAMINA_BUTTONS").ok()?.as_str() {
            "windows" => Some(Self::Windows11),
            "windows10" => Some(Self::Windows10),
            "gnome" => Some(Self::Gnome),
            _ => None,
        }
    }

    fn of(window: &Window, cx: &App) -> Option<Self> {
        if window.is_fullscreen() {
            return None;
        }
        #[cfg(test)]
        if let Some(look) = tests::TRIED.get() {
            return Some(look);
        }
        if let Some(look) = Self::tried() {
            return Some(look);
        }
        if cfg!(target_os = "windows") {
            // The font for the symbols of Windows came with that version.
            static IS_11: OnceLock<bool> = OnceLock::new();
            let is_11 = IS_11.get_or_init(|| {
                let fonts = cx.text_system().all_font_names();
                fonts.iter().any(|it| it == "Segoe Fluent Icons")
            });
            return Some(if *is_11 {
                Self::Windows11
            } else {
                Self::Windows10
            });
        }
        // Where the desktop draws the frame, it has buttons of its own.
        let is_own = matches!(window.window_decorations(), Decorations::Client { .. });
        (cfg!(target_os = "linux") && is_own).then_some(Self::Gnome)
    }
}

/// Whether those of another system are to be seen on a Mac.
pub(super) fn is_tried() -> bool {
    Look::tried().is_some()
}

/// The room that the buttons of the window take from its header.
pub(crate) fn room(window: &Window, cx: &App) -> f32 {
    Buttons::of(window, cx).map_or(0., |it| {
        let (left, right) = it.widths();
        left + right
    })
}

/// A button, and whether it is on.
type Part = (WindowButton, bool);

/// The buttons of a window, at its left and at its right.
pub(super) struct Buttons {
    look: Look,
    left: Vec<Part>,
    right: Vec<Part>,
}

impl Buttons {
    /// None where the system draws them, and in full screen.
    pub fn of(window: &Window, cx: &App) -> Option<Self> {
        let look = Look::of(window, cx)?;
        let all = [
            WindowButton::Minimize,
            WindowButton::Maximize,
            WindowButton::Close,
        ];
        // GNOME lets its users choose them, and their side.
        let layout = cx.button_layout().filter(|_| cfg!(target_os = "linux"));
        let (left, right) = match layout {
            Some(it) => (it.left.to_vec(), it.right.to_vec()),
            None => (Vec::new(), all.map(Some).to_vec()),
        };
        let can = window.window_controls();
        let can = (
            can.minimize && window.is_minimizable(),
            can.maximize && window.is_resizable(),
        );
        let parts = |all: Vec<Option<WindowButton>>| parts(look, all.into_iter().flatten(), can);
        Some(Self {
            look,
            left: parts(left),
            right: parts(right),
        })
    }

    /// The room that they take at both sides.
    pub fn widths(&self) -> (f32, f32) {
        let width = |parts: &[Part]| {
            let (each, rest) = self.look.width();
            match parts.len() {
                0 => 0.,
                count => count as f32 * each + rest,
            }
        };
        (width(&self.left), width(&self.right))
    }

    /// Lays them over a header, at whose top they are `height` high.
    pub fn draw(self, height: f32, window: &mut Window, cx: &mut App) -> [Div; 2] {
        Known::note(height, window, cx);
        self.show(height, false, window, cx)
    }

    /// `is_dim` leaves out what a veil over them lets through.
    fn show(self, height: f32, is_dim: bool, window: &Window, cx: &App) -> [Div; 2] {
        let (_, rest) = self.look.width();
        let is_gnome = self.look == Look::Gnome;
        let side = |parts: Vec<Part>, is_left: bool| {
            let parts = parts.into_iter();
            let parts = parts.map(|it| {
                let button = button(it, self.look, is_dim, window, cx);
                // The disc is in the middle but for half a pixel, which would blur it
                // or move it at one side of the window.
                match is_left {
                    _ if !is_gnome => button,
                    true => button.justify_start().pl(px(6.)),
                    false => button.justify_end().pr(px(6.)),
                }
            });
            let row = div().absolute().top_0().h(px(height)).flex();
            row.children(parts.collect::<Vec<_>>())
        };
        let (left, right) = (side(self.left, true), side(self.right, false));
        [left.left_0().pl(px(rest)), right.right_0().pr(px(rest))]
    }
}

/// Which buttons of `all` a window has that can be made small and large or not.
/// Windows shows the one of both that does nothing, too.
fn parts(look: Look, all: impl Iterator<Item = WindowButton>, can: (bool, bool)) -> Vec<Part> {
    let (minimize, maximize) = can;
    let any = look.is_windows() && (minimize || maximize);
    let parts = all.map(|it| match it {
        WindowButton::Minimize => (it, minimize),
        WindowButton::Maximize => (it, maximize),
        WindowButton::Close => (it, true),
    });
    parts.filter(|(_, is_on)| *is_on || any).collect()
}

fn button((part, is_on): Part, look: Look, is_dim: bool, window: &Window, cx: &App) -> Found {
    let p = palette(cx);
    let is_active = window.is_window_active();
    let is_large = window.is_maximized();
    let words = words(cx);
    let label = match part {
        WindowButton::Minimize => words.minimize,
        WindowButton::Maximize if is_large => words.restore,
        WindowButton::Maximize => words.maximize,
        WindowButton::Close => words.close,
    };
    let id = SharedString::from(format!("window-{}", part.id()));
    let (width, _) = look.width();
    let is_close = part == WindowButton::Close;
    let ink = match (look, is_active && is_on) {
        (Look::Gnome, true) => p.overlay(0.8, 1.),
        (Look::Gnome, false) => p.overlay(0.4, 0.5),
        (Look::Windows10, true) => p.overlay(1., 1.),
        (Look::Windows10, false) => p.overlay(0.4, 0.365),
        (Look::Windows11, true) => p.overlay(0.9, 1.),
        (Look::Windows11, false) => p.overlay(0.36, 0.365),
    };
    // The grounds of WinUI, of Windows 10 and of libadwaita.
    let red = |it: u32| Hsla::from(rgb(it));
    let (rest, hover, press) = match look {
        Look::Windows11 if is_close => (None, red(0xc42b1c), red(0xc42b1c).opacity(0.9)),
        Look::Windows10 if is_close => (None, red(0xe81123), red(0xf1707a)),
        Look::Windows11 => (None, p.overlay(0.035, 0.06), p.overlay(0.024, 0.04)),
        Look::Windows10 => (None, p.overlay(0.1, 0.1), p.overlay(0.2, 0.2)),
        Look::Gnome => {
            let part = if is_active { 1. } else { 0.5 };
            let ground = |of: f32| p.overlay(0.8 * of * part, of * part);
            (Some(ground(0.1)), ground(0.15), ground(0.3))
        }
    };
    let rest = rest.filter(|_| !is_dim);
    let over = match look {
        Look::Windows11 if is_close => (white(), white().opacity(0.7)),
        Look::Windows10 if is_close => (white(), white()),
        Look::Windows11 => (p.overlay(0.9, 1.), p.overlay(0.9, 1.)),
        Look::Windows10 => (p.overlay(1., 1.), p.overlay(1., 1.)),
        Look::Gnome => (p.overlay(0.8, 1.), p.overlay(0.8, 1.)),
    };
    let group = id.clone();
    let mark = mark(part, look, is_large);
    let mark = div()
        .flex()
        .when(is_dim, |it| {
            it.invisible()
                .group_hover(group.clone(), |style| style.visible())
        })
        .child(mark);
    // A disc in GNOME, and all of the button in Windows.
    let ground = div()
        .id("ground")
        .flex()
        .items_center()
        .justify_center()
        .map(|it| match look {
            Look::Gnome => it.size(px(24.)).rounded_full(),
            _ => it.size_full(),
        })
        .text_color(ink)
        .when_some(rest, |it, color| it.bg(color))
        .when(is_on, |it| {
            it.group_hover(group.clone(), move |style| {
                style.bg(hover).text_color(over.0)
            })
            .group_active(group.clone(), move |style| {
                style.bg(press).text_color(over.1)
            })
        })
        .child(mark);
    let act = move |window: &mut Window, cx: &mut App| match part {
        WindowButton::Minimize => window.minimize_window(),
        WindowButton::Maximize => window.zoom_window(),
        WindowButton::Close => {
            let id = window.window_handle().window_id();
            let asks = cx.try_global::<Asked>().and_then(|it| it.0.get(&id));
            if asks.cloned().is_none_or(|it| it(window, cx)) {
                window.remove_window();
            }
        }
    };
    div()
        .id(id)
        .test_support()
        .group(group)
        .role(Role::Button)
        .aria_label(label)
        .aria_disabled(!is_on)
        .flex_none()
        .w(px(width))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        // What is under it would move the window.
        .occlude()
        .child(ground)
        .map(|it| match cfg!(target_os = "windows") {
            // The system presses it, which also shows where a window can go.
            true => it
                .window_control_area(match part {
                    WindowButton::Minimize => WindowControlArea::Min,
                    WindowButton::Maximize => WindowControlArea::Max,
                    WindowButton::Close => WindowControlArea::Close,
                })
                .when(is_on, |it| {
                    it.on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                        act(window, cx);
                    })
                }),
            false => it
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    // The keyboard stays where it is.
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .when(is_on, |it| {
                    it.on_click(move |_, window, cx| act(window, cx))
                }),
        })
}

/// The symbol of a button, in the colour of the text round it.
fn mark(part: WindowButton, look: Look, is_large: bool) -> impl IntoElement {
    let side = if look == Look::Gnome { 8. } else { 10. };
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let scale = window.scale_factor();
        // Whole pixels of the screen, as the system has them.
        let whole = (side * scale).round();
        let line = match look {
            Look::Gnome => (2. * scale).round(),
            _ => scale.floor().max(1.),
        };
        let style = StrokeOptions {
            line_width: line / scale,
            ..StrokeOptions::default()
        };
        let snap = |it: Pixels| (f32::from(it) * scale).round();
        let (left, top) = (snap(bounds.left()), snap(bounds.top()));
        let at = |(x, y): (f32, f32)| point(px((left + x) / scale), px((top + y) / scale));
        let mut path = PathBuilder::stroke(px(line / scale));
        path = path.with_style(gpui_kit::PathStyle::Stroke(style));
        for shape in shapes(part, look, is_large, whole, line, scale) {
            for step in shape {
                match step {
                    Step::Go(to) => path.move_to(at(to)),
                    Step::Line(to) => path.line_to(at(to)),
                    Step::Curve(to, by) => path.curve_to(at(to), at(by)),
                    Step::Close => path.close(),
                }
            }
        }
        let Ok(path) = path.build() else {
            return;
        };
        let color = window.text_style().color;
        // The ends of slanted lines reach out of the square, which Windows cuts.
        let square = Bounds::from_corners(at((0., 0.)), at((whole, whole)));
        let mask = ContentMask { bounds: square };
        let mask = look.is_windows().then_some(mask);
        window.with_content_mask(mask, |window| window.paint_path(path, color));
    };
    canvas(|_, _, _| {}, paint).size(px(side)).flex_none()
}

#[derive(Clone, Copy)]
enum Step {
    Go((f32, f32)),
    Line((f32, f32)),
    /// To the first point, bent to the second one.
    Curve((f32, f32), (f32, f32)),
    Close,
}

/// The middles of the lines of a symbol in a square of `whole` pixels, `line`
/// of which are the thickness of one.
fn shapes(
    part: WindowButton,
    look: Look,
    is_large: bool,
    whole: f32,
    line: f32,
    scale: f32,
) -> Vec<Vec<Step>> {
    use Step::*;
    let half = line / 2.;
    let end = whole - half;
    let radius = if look == Look::Windows11 { scale } else { 0. };
    // A square from one corner to the opposite one.
    let square = |from: (f32, f32), to: (f32, f32)| {
        let ((l, t), (r, b), c) = (from, to, radius);
        if c == 0. {
            return vec![Go(from), Line((r, t)), Line(to), Line((l, b)), Close];
        }
        vec![
            Go((l + c, t)),
            Line((r - c, t)),
            Curve((r, t + c), (r, t)),
            Line((r, b - c)),
            Curve((r - c, b), (r, b)),
            Line((l + c, b)),
            Curve((l, b - c), (l, b)),
            Line((l, t + c)),
            Curve((l + c, t), (l, t)),
            Close,
        ]
    };
    match (part, look) {
        (WindowButton::Minimize, Look::Gnome) => vec![vec![Go((0., end)), Line((whole, end))]],
        (WindowButton::Minimize, _) => {
            let middle = (whole / 2.).floor() + half;
            vec![vec![Go((0., middle)), Line((whole, middle))]]
        }
        (WindowButton::Maximize, Look::Gnome) if is_large => {
            let inset = scale.round();
            let (from, to) = (inset + half, end - inset);
            vec![square((from, from), (to, to))]
        }
        (WindowButton::Maximize, _) if is_large => {
            // One square before another, of which the corner is to be seen.
            let back = (2. * scale).round();
            let bend = 2. * radius;
            let behind = vec![
                Go((back + half, half)),
                Line((end - bend, half)),
                Curve((end, half + bend), (end, half)),
                Line((end, end - back)),
            ];
            let behind = match bend == 0. {
                true => vec![
                    Go((back + half, back + half)),
                    Line((back + half, half)),
                    Line((end, half)),
                    Line((end, end - back)),
                    Line((end - back, end - back)),
                ],
                false => behind,
            };
            vec![square((half, back + half), (end - back, end)), behind]
        }
        (WindowButton::Maximize, _) => vec![square((half, half), (end, end))],
        (WindowButton::Close, _) => {
            // The ends of its lines are in the corners.
            let (from, to) = match look {
                Look::Gnome => (half * 0.7, whole - half * 0.7),
                _ => (0., whole),
            };
            vec![
                vec![Go((from, from)), Line((to, to))],
                vec![Go((to, from)), Line((from, to))],
            ]
        }
    }
}

/// What the windows ask before they close.
#[derive(Default)]
struct Asked(HashMap<WindowId, Asks>);

impl Global for Asked {}

/// Asks this before the window closes, by whatever button.
pub(super) fn ask(window: &Window, cx: &mut App, asks: Asks) {
    let ask = asks.clone();
    window.on_window_should_close(cx, move |window, cx| ask(window, cx));
    if !cx.has_global::<Asked>() {
        cx.set_global(Asked::default());
        cx.on_window_closed(|cx, id| {
            cx.global_mut::<Asked>().0.remove(&id);
        })
        .detach();
    }
    let id = window.window_handle().window_id();
    cx.global_mut::<Asked>().0.insert(id, asks);
}

/// The windows whose headers have buttons, and how high those are. The headers
/// hold what is here, so it goes with them.
#[derive(Default)]
struct Known(HashMap<WindowId, Weak<Cell<f32>>>);

impl Global for Known {}

impl Known {
    fn note(height: f32, window: &mut Window, cx: &mut App) {
        let held = window.use_keyed_state("window-buttons", cx, |window, _| {
            // The desktop may get others while the window is open.
            let sees = window.observe_button_layout_changed(|window, _| window.refresh());
            (Rc::new(Cell::new(height)), sees)
        });
        let held = held.read(cx).0.clone();
        held.set(height);
        let (id, held) = (window.window_handle().window_id(), Rc::downgrade(&held));
        let known = cx.try_global::<Self>().and_then(|it| it.0.get(&id));
        if !known.is_some_and(|it| it.ptr_eq(&held)) {
            let known = &mut cx.default_global::<Self>().0;
            known.retain(|_, it| it.strong_count() > 0);
            known.insert(id, held);
        }
    }

    fn height(window: &Window, cx: &App) -> Option<f32> {
        let id = window.window_handle().window_id();
        let height = cx.try_global::<Self>()?.0.get(&id)?.upgrade()?;
        Some(height.get())
    }
}

/// What a window still has over a veil: its upper edge moves it, and its
/// buttons go on. The title bar of a system is above that, too.
pub(crate) fn over_veil(window: &mut Window, cx: &mut App) -> Option<Div> {
    let height = Known::height(window, cx)?;
    let buttons = Buttons::of(window, cx)?;
    let strip = div().absolute().top_0().left_0().w_full();
    let strip = strip.h(px(HEIGHT)).occlude();
    let buttons = buttons.show(height, true, window, cx);
    Some(window_drag(strip, window, cx).children(buttons))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Header, HeaderButton, HeaderTitle, Icon};
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, Context, Render, TestAppContext, size};

    thread_local! {
        /// The buttons of this test.
        pub(super) static TRIED: Cell<Option<Look>> = const { Cell::new(None) };
    }

    #[test]
    fn a_window_has_the_buttons_that_do_something() {
        use WindowButton::*;
        let all = || [Minimize, Maximize, Close].into_iter();
        let names = |look, can| {
            let parts = parts(look, all(), can);
            parts.into_iter().map(|(it, _)| it).collect::<Vec<_>>()
        };
        assert_eq!(names(Look::Gnome, (true, false)), [Minimize, Close]);
        assert_eq!(names(Look::Windows11, (false, false)), [Close]);
        // The other one is there and off.
        let parts = parts(Look::Windows11, all(), (true, false));
        assert_eq!(parts, [(Minimize, true), (Maximize, false), (Close, true)]);
    }

    struct Page {
        has_header: bool,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button = |id: &'static str| HeaderButton::text(id, id);
            let header = Header::new("header")
                .title(HeaderTitle::new("A name", "What it does"))
                .group([button("one of them")])
                .group([button("another one")])
                .group([HeaderButton::new("last", Icon::Plus, "Last")]);
            div()
                .size_full()
                .when(self.has_header, |it| it.child(header))
        }
    }

    #[gpui_kit::test]
    fn a_header_keeps_off_the_buttons_of_the_window(cx: &mut TestAppContext) {
        crate::draw_all();
        cx.update(crate::init);
        for (look, room) in [(Look::Windows11, 138.), (Look::Gnome, 115.)] {
            TRIED.set(Some(look));
            let asked = Rc::new(Cell::new(0));
            let mut page = None;
            for (width, has_more) in [(700., false), (420., true)] {
                let asks = asked.clone();
                let window = cx.open_window(size(px(width), px(300.)), |window, cx| {
                    Header::on_should_close(window, cx, move |_, _| {
                        asks.set(asks.get() + 1);
                        false
                    });
                    let view = cx.new(|_| Page { has_header: true });
                    page = Some(view.clone());
                    Root::new(view, window, cx)
                });
                let page = page.take().unwrap();
                cx.update_window(window.into(), |_, window, cx| {
                    for _ in 0..3 {
                        window.render_frame(cx);
                    }
                    assert_eq!(window.try_find("header-more").is_some(), has_more);
                    let last = if has_more { "header-more" } else { "last" };
                    let end = window.find(last).bounds().right();
                    // With the line of the capsule.
                    let most = px(width - room - 8.);
                    assert!(end <= most && end > most - px(3.), "{end:?} of {most:?}");
                    let close = window.find("window-close");
                    assert_eq!(close.label(), Some("Close"));
                    assert!(close.bounds().left() > end);
                    // The system presses those of Windows, and asks then.
                    if !cfg!(target_os = "windows") {
                        let before = asked.get();
                        window.click("window-close", cx);
                        assert_eq!(asked.get(), before + 1);
                    }
                    // It may not, so it is still there.
                    window.render_frame(cx);
                    // A veil has them as long as the header does.
                    assert!(Known::height(window, cx).is_some());
                    page.update(cx, |it, cx| {
                        it.has_header = false;
                        cx.notify();
                    });
                })
                .unwrap();
                cx.update_window(window.into(), |_, window, cx| {
                    for _ in 0..3 {
                        window.render_frame(cx);
                    }
                })
                .unwrap();
                cx.update_window(window.into(), |_, window, cx| {
                    assert!(Known::height(window, cx).is_none());
                })
                .unwrap();
            }
        }
        TRIED.set(None);
    }

    /// A header whose button opens a sheet.
    #[cfg(not(target_os = "windows"))]
    struct Asking {
        is_open: bool,
    }

    #[cfg(not(target_os = "windows"))]
    impl Render for Asking {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let open = cx.listener(|this, (), _, cx| {
                this.is_open = true;
                cx.notify();
            });
            let ask = HeaderButton::text("ask", "Ask").on_click(move |w, cx| open(&(), w, cx));
            let p = palette(cx);
            let veil = self
                .is_open
                .then(|| crate::sheet::veil(div().size(px(50.)), 1., &p, window, cx));
            div()
                .size_full()
                .child(Header::new("header").group([ask]))
                .children(veil)
        }
    }

    /// Windows itself tells the clicks on its title bar.
    #[cfg(not(target_os = "windows"))]
    #[gpui_kit::test]
    fn a_window_gets_larger_only_by_two_presses_on_its_title_bar(cx: &mut TestAppContext) {
        use crate::control::tests::ENLARGED;
        use gpui_kit::{MouseDownEvent, MouseUpEvent, PlatformInput};

        crate::draw_all();
        cx.update(crate::init);
        TRIED.set(Some(Look::Gnome));
        ENLARGED.set(0);
        let mut page = None;
        let window = cx.open_window(size(px(600.), px(300.)), |window, cx| {
            let view = cx.new(|_| Asking { is_open: false });
            page = Some(view.clone());
            Root::new(view, window, cx)
        });
        let page = page.unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            let press = |position, click_count, window: &mut Window, cx: &mut App| {
                window.render_frame(cx);
                let (button, modifiers) = (MouseButton::Left, Default::default());
                let down = MouseDownEvent {
                    button,
                    position,
                    modifiers,
                    click_count,
                    first_mouse: false,
                };
                window.dispatch_event(PlatformInput::MouseDown(down), cx);
                let up = MouseUpEvent {
                    button,
                    position,
                    modifiers,
                    click_count,
                };
                window.dispatch_event(PlatformInput::MouseUp(up), cx);
                window.render_frame(cx);
                ENLARGED.get()
            };
            window.render_frame(cx);
            let free = point(px(100.), px(20.));
            assert_eq!(press(free, 1, window, cx), 0);
            assert_eq!(press(free, 2, window, cx), 1);
            assert_eq!(press(free, 1, window, cx), 1);
            // The button is under the veil by the second press.
            let ask = window.find("ask").bounds().center();
            assert_eq!(press(ask, 1, window, cx), 1);
            assert!(page.read(cx).is_open);
            assert_eq!(press(ask, 2, window, cx), 1);
            // The veil leaves the upper edge of the window free.
            assert_eq!(press(ask, 1, window, cx), 1);
            assert_eq!(press(ask, 2, window, cx), 2);
            // The same where the veil went in between.
            assert_eq!(press(free, 1, window, cx), 2);
            page.update(cx, |it, cx| {
                it.is_open = false;
                cx.notify();
            });
            assert_eq!(press(free, 2, window, cx), 2);
        })
        .unwrap();
        TRIED.set(None);
    }
}
