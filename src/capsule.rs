//! Capsules of buttons, as in a toolbar of macOS 26: those of a drawn header,
//! and those that an app puts over its contents.

use crate::control::{self, Part, focus_ring, glass, glass_ink};
use crate::icons::{self, Spot};
use crate::menu::{self, Entry, Menu, Place};
use crate::progress::Ring;
use crate::text::Found;
use crate::text::tip;
use crate::theme::{Palette, palette, size};
use crate::{Glyph, StatusDot};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, ParentElement, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, rgb,
};
use std::rc::Rc;

/// The height of a button inside of the line round the capsule.
pub(crate) const BUTTON: f32 = control::GLASS - 2.;
/// Between a ring and its label, more than after a symbol, whose room is wider
/// than its lines.
const RING_GAP: f32 = 4.;
/// Between two buttons of a capsule.
pub(crate) const GAP: f32 = 1.5;

/// A capsule round some [`CapsuleButton`]s or other small controls.
#[derive(IntoElement)]
pub struct Capsule {
    id: ElementId,
    label: Option<SharedString>,
    children: Vec<AnyElement>,
}

impl Capsule {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            children: Vec::new(),
        }
    }

    /// What a screen reader says for the group.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl ParentElement for Capsule {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Capsule {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        glass(div(), &palette(cx), window)
            .id(self.id)
            .test_support()
            .gap(px(GAP))
            .when_some(self.label, |it, label| {
                it.role(Role::Toolbar).aria_label(label)
            })
            .children(self.children)
    }
}

/// What a button in a capsule shows.
#[derive(Clone, Default)]
pub(crate) struct Face {
    pub icon: Option<Glyph>,
    pub label: SharedString,
    /// Shown while the pointer rests on it, in place of the label.
    pub tip: Option<SharedString>,
    /// Whether the label is beside the icon.
    pub worded: bool,
    pub has_menu: bool,
    /// Whether it has the capsule for itself.
    pub is_lone: bool,
    /// The width of the label, if it is not that of its text.
    pub room: Option<Pixels>,
    pub badge: usize,
    pub marked: bool,
    /// Stands in place of the icon.
    pub ring: Option<Ring>,
    pub dot: Option<Hsla>,
    pub color: Option<Hsla>,
    pub disabled: bool,
    /// Whether it is on, for one that turns something on and off.
    pub pressed: Option<bool>,
    /// Whether it is in a header, where a label alone has less room.
    pub in_header: bool,
}

impl Face {
    /// `is_open` tells whether what the button opens is open.
    pub fn show(self, id: SharedString, is_open: bool, p: &Palette, window: &Window) -> Found {
        let name = SharedString::from(format!("{id}-ground"));
        let is_disc = !self.worded && !self.has_menu && !self.is_lone;
        let on = control::chosen(Part::Toggle, self.disabled, p, window);
        let is_on = self.pressed == Some(true);
        // Beside others in a capsule, an icon has a disc of its own. One that
        // is on and alone fills its capsule.
        let inset = match (is_disc, self.pressed) {
            (true, _) => 3.,
            (false, Some(_)) => -1.,
            (false, None) => 0.,
        };
        let ground = div()
            .id("ground")
            .absolute()
            .inset(px(inset))
            .rounded(px(BUTTON / 2. - inset))
            .when(is_open, |it| it.bg(held(p)))
            .when(is_on, |it| it.bg(on.fill))
            // While it is held down, it looks as after the click.
            .when(self.pressed.is_some() && !self.disabled, |it| {
                let fill = if is_on { held(p) } else { on.pressed };
                let it = it.when(!is_on, |it| {
                    it.group_hover(name.clone(), |style| style.bg(p.hover))
                });
                it.group_active(name.clone(), move |style| style.bg(fill))
            })
            .when(!is_open && !self.disabled && self.pressed.is_none(), |it| {
                let it = it.group_hover(name.clone(), |style| style.bg(p.hover));
                // A native menu takes the release of the button.
                it.when(!(self.has_menu && menu::is_native()), |it| {
                    it.group_active(name.clone(), |style| style.bg(held(p)))
                })
            });
        let plain = glass_ink(self.disabled, p, window);
        let color = match self.color {
            Some(color) if !self.disabled && window.is_window_active() => color,
            _ if is_on && window.is_window_active() => on.ink,
            _ => plain,
        };
        let held_color = if is_on { plain } else { on.ink };
        let has_icon = self.icon.is_some() || self.ring.is_some();
        let (icon, lack) = match (self.ring, self.icon) {
            (Some(ring), _) => {
                let ring = ring.draw().into_any_element();
                (Some(ring), RING_GAP)
            }
            (None, Some(icon)) => {
                let turns = self.pressed.is_some() && !self.disabled;
                let held_icon =
                    turns.then(|| icons::mark(icon.clone(), Spot::Bar, held_color, window));
                let icon = icons::mark(icon, Spot::Bar, color, window);
                let lack = icon.lack();
                match held_icon {
                    Some(held) => (Some(two_faced(icon.element, held.element, &name)), lack),
                    None => (Some(icon.element), lack),
                }
            }
            (None, None) => (None, 0.),
        };
        let badge = match (self.badge, self.marked) {
            (0, false) => None,
            (0, true) => Some(corner(p)),
            (count, _) => Some(badge(count, p)),
        };
        div()
            .id(id)
            .test_support()
            .group(name.clone())
            .relative()
            .flex_none()
            .h(px(BUTTON))
            .rounded(px(BUTTON / 2.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(color)
            .text_size(px(size::BASE))
            .whitespace_nowrap()
            .map(|it| match (self.worded, self.has_menu) {
                _ if self.in_header && !has_icon && !self.has_menu => it.px(px(7.25)),
                (false, false) => it.min_w(px(BUTTON)),
                (true, menu) => it.pl(px(if has_icon { 7.5 } else { 11. })).pr(px(if menu {
                    8.
                } else if has_icon {
                    6.5
                } else {
                    11.
                })),
                (false, true) => it.pl(px(7.25)).pr(px(8.)),
            })
            .child(ground)
            .children(icon)
            .when_some(self.dot, |it, color| {
                it.child(div().pr(px(5.)).child(StatusDot::new(color)))
            })
            .when(self.worded, |it| {
                it.child(
                    div()
                        .when(has_icon, |it| it.pl(px(1.75 + lack)))
                        .child(match self.room {
                            Some(room) => div().w(room).child(self.label.clone()),
                            None => div().child(self.label.clone()),
                        }),
                )
            })
            .when(self.has_menu, |it| {
                it.child(
                    div()
                        .pl(px(3.25 + if self.worded { 0. } else { lack }))
                        .child(control::down_arrow(color)),
                )
            })
            .children(badge)
            .tooltip(tip(self.tip.unwrap_or(self.label)))
    }
}

/// An icon that has another colour while the button is held down.
fn two_faced(icon: AnyElement, held: AnyElement, group: &SharedString) -> AnyElement {
    let shown = div()
        .id("up")
        .group_active(group.clone(), |style| style.invisible());
    let other = div()
        .id("down")
        .absolute()
        .top_0()
        .left_0()
        .invisible()
        .group_active(group.clone(), |style| style.visible());
    div()
        .relative()
        .child(shown.child(icon))
        .child(other.child(held))
        .into_any_element()
}

/// A round sign at the corner of a button.
fn corner(p: &Palette) -> Div {
    div()
        .absolute()
        .top(px(-1.))
        .right(px(-1.))
        .min_w(px(12.))
        .h(px(12.))
        .rounded(px(6.))
        // The red of the system.
        .bg(rgb(if p.is_dark() { 0xff4245 } else { 0xff383c }))
}

fn badge(count: usize, p: &Palette) -> Div {
    corner(p)
        .px(px(3.))
        .text_color(p.on_accent)
        .text_size(px(8.5))
        .line_height(px(12.))
        .text_center()
        .font_weight(FontWeight::SEMIBOLD)
        .child(count.to_string())
}

/// The fill of a button while its menu is open or while it is held down.
pub(crate) fn held(p: &Palette) -> Hsla {
    p.overlay(0.069, 0.118)
}

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A button in a [`Capsule`].
#[derive(IntoElement)]
pub struct CapsuleButton {
    id: SharedString,
    face: Face,
    is_open: bool,
    entries: Option<Rc<Vec<Entry>>>,
    click: Option<Click>,
}

impl CapsuleButton {
    /// `label` is the tooltip and what a screen reader says.
    pub fn new(
        id: impl Into<SharedString>,
        icon: impl Into<Glyph>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self::of(
            id.into(),
            Face {
                icon: Some(icon.into()),
                label: label.into(),
                ..Face::default()
            },
        )
    }

    /// A button without an icon.
    pub fn text(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::of(
            id.into(),
            Face {
                label: label.into(),
                worded: true,
                ..Face::default()
            },
        )
    }

    fn of(id: SharedString, face: Face) -> Self {
        Self {
            id,
            face,
            is_open: false,
            entries: None,
            click: None,
        }
    }

    /// Shows the label beside the icon.
    pub fn worded(mut self) -> Self {
        self.face.worded = true;
        self
    }

    /// A number at the corner of the button. None is shown for 0.
    pub fn badge(mut self, count: usize) -> Self {
        self.face.badge = count;
        self
    }

    /// A dot before the label.
    pub fn dot(mut self, color: Hsla) -> Self {
        self.face.dot = Some(color);
        self
    }

    /// The colour of the icon and the label.
    pub fn color(mut self, color: Hsla) -> Self {
        self.face.color = Some(color);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.face.disabled = disabled;
        self
    }

    /// Whether what the button shows, for example a [`crate::Popover`], is
    /// open.
    pub fn open(mut self, open: bool) -> Self {
        self.is_open = open;
        self
    }

    /// Opens a menu under the button. The action of a click does not run then.
    pub fn menu(mut self, entries: Vec<Entry>) -> Self {
        self.face.has_menu = true;
        self.entries = Some(Rc::new(entries));
        self
    }

    pub fn on_click(
        mut self,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = Some(Rc::new(click));
        self
    }
}

impl RenderOnce for CapsuleButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let state: menu::State =
            window.use_keyed_state(self.id.clone(), cx, |_, _| Menu::default());
        let (disabled, label) = (self.face.disabled, self.face.label.clone());
        let has_menu = self.entries.is_some();
        let menu_open = state.read(cx).is_open();
        let is_open = self.is_open || state.read(cx).is_seen();
        let (focus, ring) = control::focus(self.id.clone(), !disabled, window, cx);
        let list = self
            .entries
            .clone()
            .and_then(|it| menu::panel(&state, it, window, cx));
        let mark = state.read(cx).mark();
        let (entries, click) = (self.entries, self.click);
        let button = self
            .face
            .show(self.id, is_open, &p, window)
            .role(Role::Button)
            .aria_label(label)
            .aria_disabled(disabled)
            .when(has_menu, |it| it.aria_expanded(is_open))
            .child(mark)
            .track_focus(&focus)
            .when(ring, |it| it.child(focus_ring(BUTTON / 2., &p)))
            .when(!disabled, |it| {
                match entries {
                    // The menu closes itself when the press is outside of it.
                    Some(_) if menu_open => it,
                    Some(entries) => menu::opens_menu(it, move |pressed, window, cx| {
                        let place = below(state.read(cx).button());
                        menu::show(&state, &entries, place, pressed, window, cx);
                    }),
                    None => it.when_some(click, |it, click| {
                        it.on_click(move |event, window, cx| click(event, window, cx))
                    }),
                }
            });
        div().flex_none().child(button).children(list)
    }
}

/// Where a menu opens under a button of a capsule: over its lower end, as in a
/// toolbar of the system.
pub(crate) fn below(button: gpui_kit::Bounds<gpui_kit::Pixels>) -> Place {
    let corner = button.bottom_left();
    Place::Corner(corner + gpui_kit::point(px(-6.), px(-1.)))
}
