//! The header of a window: its title, groups of buttons, and what those open.
//!
//! An app describes the header once. From macOS 26 on the system draws it as
//! a toolbar of Liquid Glass; elsewhere GPUI draws one with the same measures.
//! `LAMINA_HEADER=drawn` or [`crate::draw_all`] chooses the second one on every
//! system.
//!
//! The window needs the title bar of [`Header::title_bar`] and the decorations
//! of [`Header::decorations`], and the header goes to the top of its contents.
//! On Windows and Linux it takes the place of the title bar of the system, and
//! has the buttons of the window as that system draws them. To see those on a
//! Mac, `LAMINA_BUTTONS` can be `windows`, `windows10` or `gnome` for a drawn
//! header.

pub(crate) mod buttons;
mod drawn;
mod panel;
mod parts;
#[cfg(any(target_os = "macos", test))]
mod same;
mod segments;

use crate::Glyph;
use crate::drawn::is_drawn;
use crate::menu::Entry;
use crate::platform;
use crate::progress::Ring;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, FocusHandle, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Point, RenderOnce, SharedString, Styled as _, TitlebarOptions, Window,
    WindowDecorations, div, point, px,
};
use panel::Open;
pub(crate) use panel::PanelSpot;
#[cfg(target_os = "macos")]
pub(crate) use parts::Active;
pub(crate) use parts::Tabs;
pub use parts::{HeaderSearch, HeaderTab};
pub use segments::HeaderSegments;
use std::rc::Rc;

/// The height of the drawn header, which is that of the system's.
pub const HEIGHT: f32 = 52.;
/// That of one with tabs.
pub const TABS_HEIGHT: f32 = 88.;

/// Where a header begins.
#[derive(Clone, Default)]
pub(crate) enum Start {
    /// At the edge of the window.
    #[default]
    Window,
    /// Beside a sidebar of the system, with what its button says.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    Beside(platform::split::Pane, Option<SharedString>),
}

#[cfg(any(target_os = "macos", test))]
impl Start {
    /// What items the start of the header needs.
    fn kind(&self) -> (bool, bool) {
        match self {
            Self::Beside(_, toggle) => (true, toggle.is_some()),
            _ => (false, false),
        }
    }
}

pub(crate) type Act = Rc<dyn Fn(&mut Window, &mut App)>;

/// Whether the system draws the header.
pub fn is_native() -> bool {
    platform::header::available() && !is_drawn("LAMINA_HEADER")
}

/// What a press opens or does. A menu goes before an action.
#[derive(Clone, Default)]
pub(crate) struct Opens {
    pub menu: Option<Rc<Vec<Entry>>>,
    pub click: Option<Act>,
    /// Whether what a press shows and hides is there, for a screen reader.
    pub shown: Option<bool>,
}

impl Opens {
    pub fn is_none(&self) -> bool {
        self.menu.is_none() && self.click.is_none()
    }
}

/// What a button or the title of the header opens under itself. Its content
/// is a part of the window, so its text fields and its actions work as others.
pub struct HeaderPanel {
    width: f32,
    content: AnyElement,
    focus: Option<FocusHandle>,
    stays: bool,
    close: Act,
}

impl HeaderPanel {
    /// `close` runs when the user leaves the panel, with Escape or with a
    /// press outside of it. The panel goes when the header no longer has it.
    pub fn new(
        width: f32,
        content: impl IntoElement,
        close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            width,
            content: content.into_any_element(),
            focus: None,
            stays: false,
            close: Rc::new(close),
        }
    }

    /// For a message: the panel takes no keyboard, and a press outside of it
    /// leaves it open. It needs a button that closes it.
    pub fn stays(mut self) -> Self {
        self.stays = true;
        self
    }

    /// What has the keyboard first. Without this it is the panel itself.
    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }
}

pub struct HeaderButton {
    pub(crate) id: SharedString,
    pub(crate) icon: Option<Glyph>,
    pub(crate) label: SharedString,
    pub(crate) tip: Option<SharedString>,
    /// Whether the label is beside the icon.
    pub(crate) worded: bool,
    /// The label whose room it keeps.
    pub(crate) room: Option<SharedString>,
    pub(crate) disabled: bool,
    /// Whether it is on, for one that turns something on and off.
    pub(crate) pressed: Option<bool>,
    pub(crate) badge: usize,
    pub(crate) marked: bool,
    progress: Option<f32>,
    /// The progress in the colours of the header, which gives them.
    pub(crate) ring: Option<Ring>,
    pub(crate) opens: Opens,
    panel: Option<HeaderPanel>,
}

impl HeaderButton {
    /// `label` is the tooltip and what a screen reader says. `id` has to
    /// differ from those of the other buttons of the header.
    pub fn new(
        id: impl Into<SharedString>,
        icon: impl Into<Glyph>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self::of(id.into(), Some(icon.into()), label.into())
    }

    /// A button that shows its label and has no icon.
    pub fn text(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::of(id.into(), None, label.into()).worded()
    }

    fn of(id: SharedString, icon: Option<Glyph>, label: SharedString) -> Self {
        Self {
            id,
            icon,
            label,
            tip: None,
            worded: false,
            room: None,
            disabled: false,
            pressed: None,
            badge: 0,
            marked: false,
            progress: None,
            ring: None,
            opens: Opens::default(),
            panel: None,
        }
    }

    /// A tooltip other than the label, for example with the keys that do the
    /// same, or why the button is off.
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn tooltip(&self) -> SharedString {
        self.tip.clone().unwrap_or_else(|| self.label.clone())
    }

    /// Shows the label beside the icon.
    pub fn worded(mut self) -> Self {
        self.worded = true;
        self
    }

    /// Shows the label beside the icon, and keeps the room that `widest` needs.
    /// So a label that changes all the time, as one with a number, does not
    /// move the other buttons. One with a menu does not keep it.
    pub fn worded_as(mut self, widest: impl Into<SharedString>) -> Self {
        self.room = Some(widest.into());
        self.worded()
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Whether it is off in a header that is `disabled` or not.
    pub(crate) fn is_off(&self, disabled: bool) -> bool {
        self.disabled || disabled
    }

    /// For a button that turns something on and off, as an inspector: whether
    /// it is on. A click does not change that by itself. One with a menu does
    /// not show it.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// A number at the corner of the button. None is shown for 0.
    pub fn badge(mut self, count: usize) -> Self {
        self.badge = count;
        self
    }

    /// A dot at the corner of the button, for example while something is
    /// attached.
    pub fn marked(mut self, marked: bool) -> Self {
        self.marked = marked;
        self
    }

    /// Shows how much of some work is done, from 0 to 1, as a ring in place of
    /// the icon.
    pub fn progress(mut self, part: f32) -> Self {
        self.progress = Some(part);
        self
    }

    pub fn menu(mut self, entries: Vec<Entry>) -> Self {
        self.opens.menu = Some(Rc::new(entries));
        self
    }

    /// The panel that is open under the button.
    pub fn panel(mut self, panel: Option<HeaderPanel>) -> Self {
        self.panel = panel;
        self
    }

    pub fn on_click(mut self, click: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.opens.click = Some(Rc::new(click));
        self
    }
}

/// The name of what the window shows, with its state below. It is a button
/// if it opens something.
pub struct HeaderTitle {
    pub(crate) name: SharedString,
    pub(crate) status: SharedString,
    pub(crate) dot: Option<Hsla>,
    pub(crate) hollow: bool,
    pub(crate) centered: bool,
    pub(crate) opens: Opens,
    panel: Option<HeaderPanel>,
    /// Beside a sidebar, as the title of a window there.
    pub(crate) bold: bool,
}

impl HeaderTitle {
    pub fn new(name: impl Into<SharedString>, status: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            status: status.into(),
            dot: None,
            hollow: false,
            centered: false,
            bold: false,
            opens: Opens::default(),
            panel: None,
        }
    }

    /// A dot before the state.
    pub fn dot(mut self, color: Hsla) -> Self {
        self.dot = Some(color);
        self
    }

    /// Whether the dot is a ring, as for something that is not there yet.
    pub fn hollow(mut self, hollow: bool) -> Self {
        self.hollow = hollow;
        self
    }

    /// Puts the title in the middle of the window, as far as the buttons leave
    /// room there.
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }

    pub fn menu(mut self, entries: Vec<Entry>) -> Self {
        self.opens.menu = Some(Rc::new(entries));
        self
    }

    /// The panel that is open under the title.
    pub fn panel(mut self, panel: Option<HeaderPanel>) -> Self {
        self.panel = panel;
        self
    }

    pub fn on_click(mut self, click: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.opens.click = Some(Rc::new(click));
        self
    }
}

/// The traffic lights of a window with tabs: how far from the left they are, and
/// how far below the top their middle is.
const LIGHTS_WITH_TABS: (f32, f32) = (9., 16.);
/// Those of another window.
const LIGHTS: (f32, f32) = (19., HEIGHT / 2.);

/// The place of the traffic lights, which the toolkit wants for their corner.
fn lights((left, middle): (f32, f32)) -> Point<Pixels> {
    point(
        px(left),
        px(middle - platform::header::lights_height() / 2.),
    )
}

/// The name of the title among the buttons.
pub(crate) const TITLE: &str = "header-title";

#[derive(IntoElement)]
pub struct Header {
    id: SharedString,
    pub(crate) title: Option<HeaderTitle>,
    pub(crate) leading: Vec<Vec<HeaderButton>>,
    pub(crate) groups: Vec<Vec<HeaderButton>>,
    pub(crate) middle: Option<HeaderSegments>,
    pub(crate) segments: Option<HeaderSegments>,
    pub(crate) search: Option<HeaderSearch>,
    pub(crate) tabs: Option<Tabs>,
    pub(crate) tabs_label: Option<SharedString>,
    pub(crate) disabled: bool,
    pub(crate) start: Start,
    /// Whether there is a line under it, if the app says so.
    pub(crate) line: Option<bool>,
}

impl Header {
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: None,
            leading: Vec::new(),
            groups: Vec::new(),
            middle: None,
            segments: None,
            search: None,
            tabs: None,
            tabs_label: None,
            disabled: false,
            start: Start::default(),
            line: None,
        }
    }

    /// The title bar of a window with a header. Windows shows none then, so a
    /// window with it needs a header.
    pub fn title_bar(title: impl Into<SharedString>) -> TitlebarOptions {
        let mac = cfg!(target_os = "macos");
        TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: mac || cfg!(target_os = "windows"),
            // The system places them by its own header.
            traffic_light_position: (mac && !is_native()).then(|| match buttons::is_tried() {
                // Those of another system are there.
                true => point(px(-200.), px(19.)),
                false => lights(LIGHTS),
            }),
        }
    }

    /// What a window with a header asks of the desktop on Linux, for the
    /// `window_decorations` of its options: that the header takes the place of
    /// the title bar. The toolkit draws the edge and the shadow of the window
    /// then. A desktop that draws a title bar all the same has its own buttons
    /// in it, and the header has none.
    pub fn decorations() -> Option<WindowDecorations> {
        cfg!(target_os = "linux").then_some(WindowDecorations::Client)
    }

    /// Asks before the window closes, and whether it may. An app calls this in
    /// place of `Window::on_window_should_close`, of which the button of a drawn
    /// header knows nothing on Linux.
    pub fn on_should_close(
        window: &Window,
        cx: &mut App,
        ask: impl Fn(&mut Window, &mut App) -> bool + 'static,
    ) {
        buttons::ask(window, cx, Rc::new(ask));
    }

    /// The title bar of a window whose header has [`Self::tabs`].
    pub fn title_bar_with_tabs(title: impl Into<SharedString>) -> TitlebarOptions {
        let mut bar = Self::title_bar(title);
        bar.traffic_light_position = bar.traffic_light_position.map(|it| {
            let place = lights(LIGHTS_WITH_TABS);
            point(it.x.min(place.x), place.y)
        });
        bar
    }

    pub fn title(mut self, title: HeaderTitle) -> Self {
        self.title = Some(title);
        self
    }

    /// Buttons in one capsule before the title.
    pub fn leading(mut self, buttons: impl IntoIterator<Item = HeaderButton>) -> Self {
        self.leading.push(buttons.into_iter().collect());
        self
    }

    /// Buttons in one capsule. The groups are at the end of the header.
    pub fn group(mut self, buttons: impl IntoIterator<Item = HeaderButton>) -> Self {
        self.groups.push(buttons.into_iter().collect());
        self
    }

    /// A choice or some steps in the middle of the header, as far as the title
    /// and the rest leave room there. A title stays at the start then.
    pub fn middle(mut self, segments: HeaderSegments) -> Self {
        self.middle = segments.or_none();
        self
    }

    /// A choice or some steps at the end of the header, before the groups.
    pub fn segments(mut self, segments: HeaderSegments) -> Self {
        self.segments = segments.or_none();
        self
    }

    /// A field for what to look for, at the end of the header.
    pub fn search(mut self, search: HeaderSearch) -> Self {
        self.search = Some(search);
        self
    }

    /// The pages of a preferences window, each with an icon over its name. Such
    /// a header has no buttons and no search field, and its title is a name
    /// above the tabs: that of [`Self::title`], or else that of the chosen tab.
    /// The window needs the title bar of [`Self::title_bar_with_tabs`].
    pub fn tabs(
        mut self,
        chosen: impl Into<SharedString>,
        tabs: impl IntoIterator<Item = HeaderTab>,
        choose: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.tabs = Some(Tabs {
            chosen: chosen.into(),
            all: tabs.into_iter().collect(),
            choose: Rc::new(choose),
        });
        self
    }

    /// What a screen reader says for the tabs as a group. The system has words
    /// of its own for its header.
    pub fn tabs_label(mut self, label: impl Into<SharedString>) -> Self {
        self.tabs_label = Some(label.into());
        self
    }

    /// Turns every button off. An app does so while a sheet is open: a drawn
    /// sheet cannot cover the header of the system.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub(crate) fn all_segments(&self) -> impl Iterator<Item = &HeaderSegments> {
        self.middle.iter().chain(&self.segments)
    }

    pub(crate) fn starting(mut self, start: Start) -> Self {
        if let Some(title) = &mut self.title {
            title.bold = true;
        }
        self.start = start;
        self
    }

    /// The open panel and the name of what it is open under.
    fn take_panel(&mut self) -> Option<(SharedString, HeaderPanel)> {
        let title = self.title.as_mut().and_then(|it| it.panel.take());
        let title = title.map(|it| (TITLE.into(), it));
        let buttons = self.leading.iter_mut().chain(&mut self.groups).flatten();
        buttons.fold(title, |found, button| {
            let panel = button.panel.take();
            found.or(panel.map(|it| (button.id.clone(), it)))
        })
    }
}

/// What a header keeps from one frame to the next.
struct State {
    bar: Option<platform::header::Bar>,
    open: Option<Open>,
    spots: drawn::Spots,
}

impl RenderOnce for Header {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let state = window.use_keyed_state(id.clone(), cx, |window, cx| State {
            bar: is_native()
                .then(|| platform::header::Bar::new(window, cx))
                .flatten(),
            open: None,
            spots: drawn::Spots::default(),
        });
        let mut panel = self.take_panel();
        let p = crate::theme::palette(cx);
        for button in self.leading.iter_mut().chain(&mut self.groups).flatten() {
            button.ring = button.progress.map(|it| Ring::new(it, &p));
        }
        let (bar, spots) = state.update(cx, |state, _| (state.bar.clone(), state.spots.clone()));
        panel::follow(&state, panel.as_ref(), window, cx);
        if self.tabs.is_some() {
            self.leading.clear();
            self.groups.clear();
            self.middle = None;
            self.segments = None;
            self.search = None;
        }
        if let Some(search) = &mut self.search {
            search.placeholder = search.input.read(cx).presentation().placeholder().clone();
        }
        if let Some((_, panel)) = &mut panel {
            panel::go_gently(panel, &state, cx);
        }
        // As under a toolbar of the system whose content begins below it.
        // Over a split view the system draws it, if the app leaves that to it.
        let is_beside = matches!(&self.start, Start::Beside(pane, _) if pane.is_ready());
        let line = self.line.unwrap_or(!is_beside);
        let line = line.then(|| div().absolute().bottom_0().left_0().w_full().h(px(1.)));
        let line = line.map(|it| it.bg(p.separator));
        let frame = div().id(id).relative().flex_none().w_full();
        let frame = frame.children(line);
        let (frame, layer) = match bar {
            Some(bar) => {
                let search = bar.search(self.search.as_ref(), window, cx);
                let height = bar.show(self);
                let target = |it: &(SharedString, HeaderPanel)| {
                    (it.0.clone(), it.1.close.clone(), it.1.stays)
                };
                bar.point_at(panel.as_ref().map(target));
                let layer = panel.map(|it| panel::native(it, bar, &state, window, cx));
                (frame.h(height).children(search), layer)
            }
            None => {
                let layer = panel.map(|it| panel::drawn(it, spots.clone(), &state, window, cx));
                match self.tabs.take() {
                    Some(tabs) => {
                        let bar = drawn::tabs(&self, tabs, window, cx);
                        (frame.h(px(TABS_HEIGHT)).child(bar), layer)
                    }
                    None => {
                        let bar = drawn::bar(self, &spots, window, cx);
                        (frame.h(px(HEIGHT)).child(bar), layer)
                    }
                }
            }
        };
        frame.when_some(layer, |it, layer| it.child(layer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(id: &'static str) -> HeaderButton {
        HeaderButton::new(id, crate::Icon::Plus, id)
    }

    fn panel() -> HeaderPanel {
        HeaderPanel::new(200., div(), |_, _| {})
    }

    #[test]
    fn a_new_action_does_not_change_the_look() {
        let header = |on: bool, count: usize| {
            let entry = Entry::new("a", |_, _| {}).checked(on);
            Header::new("h")
                .title(HeaderTitle::new("name", "state"))
                .group([button("a").on_click(|_, _| {}).badge(count)])
                .group([button("b").menu(vec![entry])])
        };
        assert!(header(true, 1).looks_like(&header(true, 1)));
        assert!(!header(true, 1).looks_like(&header(true, 2)));
        assert!(!header(true, 1).looks_like(&header(false, 1)));
        assert!(header(true, 1).is_built_like(&header(false, 2)));
    }

    #[test]
    fn a_button_that_moves_to_another_group_changes_the_build() {
        let one = Header::new("h").group([button("a"), button("b")]);
        let two = Header::new("h").group([button("a")]).group([button("b")]);
        let before = Header::new("h").leading([button("a"), button("b")]);
        assert!(!one.is_built_like(&two));
        assert!(!one.is_built_like(&before));
        // One that keeps its width is of another kind.
        let kept = Header::new("h").group([button("a").worded_as("wide"), button("b")]);
        assert!(!one.is_built_like(&kept));
    }

    #[test]
    fn a_button_that_turns_on_looks_different_and_is_built_the_same() {
        let header = |on: bool| Header::new("h").group([button("a").pressed(on)]);
        assert!(!header(true).looks_like(&header(false)));
        assert!(header(true).is_built_like(&header(false)));
        // One that cannot be on is of another kind.
        assert!(!header(false).is_built_like(&Header::new("h").group([button("a")])));
    }

    #[test]
    fn a_title_that_goes_to_the_middle_changes_the_build() {
        let title = || HeaderTitle::new("name", "state");
        let header = |title| Header::new("h").title(title);
        assert!(header(title()).is_built_like(&header(title())));
        assert!(!header(title()).is_built_like(&header(title().centered())));
    }

    #[test]
    fn another_tab_changes_the_look_and_the_name() {
        let header = |chosen: &'static str, last: &'static str| {
            let tab = |id| HeaderTab::new(id, crate::Icon::Plus, format!("the {id}"));
            Header::new("h").tabs(chosen, [tab("a"), tab(last)], |_, _, _| {})
        };
        let name = |it: &Header| it.name_over(it.tabs.as_ref().unwrap());
        let (one, two) = (header("a", "b"), header("b", "b"));
        assert!(one.is_built_like(&two) && !one.looks_like(&two));
        assert!(!one.is_built_like(&header("a", "c")));
        assert_eq!((name(&one), name(&two)), ("the a".into(), "the b".into()));
        assert_eq!(name(&two.title(HeaderTitle::new("own", ""))), "own");
    }

    #[test]
    fn one_panel_is_open() {
        let mut header = Header::new("h")
            .title(HeaderTitle::new("name", ""))
            .leading([button("a")])
            .group([
                button("b").panel(Some(panel())),
                button("c").panel(Some(panel())),
            ]);
        assert_eq!(header.take_panel().unwrap().0, "b");
        assert!(header.take_panel().is_none());
        header.title = header.title.map(|it| it.panel(Some(panel())));
        assert_eq!(header.take_panel().unwrap().0, TITLE);
    }
}
