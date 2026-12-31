//! Push buttons, words that act as one, and the borderless buttons of toolbars and rows.

use crate::Glyph;
use crate::around;
use crate::control;
use crate::icons::{Spot, mark};
use crate::text::tipped;
use crate::theme::{palette, size};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

const SMALL_RADIUS: f32 = 5.;

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    /// The action that a dialog or an empty window expects.
    Primary,
    /// An action that loses something.
    Destructive,
    /// The same in an alert, where AppKit has a red of its own.
    Alarm,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    kind: Kind,
    icon: Option<Glyph>,
    icon_only: bool,
    large: bool,
    small: bool,
    scale: f32,
    width: Option<f32>,
    grows: bool,
    disabled: bool,
    tip: Option<SharedString>,
    click: Option<Click>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: Kind::Plain,
            icon: None,
            icon_only: false,
            large: false,
            small: false,
            scale: 1.,
            width: None,
            grows: false,
            disabled: false,
            tip: None,
            click: None,
        }
    }

    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }

    pub fn destructive(mut self) -> Self {
        self.kind = Kind::Destructive;
        self
    }

    pub(crate) fn alarm(mut self) -> Self {
        self.kind = Kind::Alarm;
        self
    }

    pub fn icon(mut self, icon: impl Into<Glyph>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Shows no label, which stays the tooltip and what a screen reader says.
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    /// A width in points; otherwise the button is as wide as its label.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Takes a share of the free room of a line, as the buttons of an alert.
    pub fn grow(mut self) -> Self {
        self.grows = true;
        self
    }

    /// Drawn smaller or larger, in an alert that comes or goes.
    pub(crate) fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// As the small one of macOS, for the rows of a [`crate::Table`].
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    pub fn on_click(
        mut self,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = Some(Box::new(click));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let alone = self.icon_only && self.icon.is_some();
        let (focus, ring) = control::focus(self.id.clone(), !self.disabled, window, cx);
        let (fill, pressed, text) = match self.kind {
            Kind::Plain => (p.control, p.control_pressed, p.control_text),
            // As AppKit, none stands out in a window that is not active.
            Kind::Primary if !around::is_active(window) => {
                (p.control, p.control_pressed, p.control_text)
            }
            Kind::Primary => (p.accent, p.accent_pressed(), p.on_accent),
            Kind::Destructive => (p.err_tint, p.err_border, p.err_text),
            Kind::Alarm => (p.alarm_fill, p.alarm_fill.blend(p.press), p.alarm),
        };
        let (fill, text) = match self.disabled {
            true => (p.control_disabled, p.text_disabled),
            false => (fill, text),
        };
        let (height, radius) = match (self.large, self.small) {
            (true, _) => (control::LARGE, control::LARGE / 2.),
            (_, true) => (control::SMALL, SMALL_RADIUS),
            _ => (control::HEIGHT, control::RADIUS),
        };
        let (room, text_size) = match (self.large, self.small) {
            (true, _) => (14., size::BASE),
            (_, true) => (10., size::CAPTION),
            _ => (12., size::BASE),
        };
        let scale = self.scale;
        let radius = radius * scale;
        let icon = self.icon.map(|it| {
            let icon = mark(it, Spot::Button, text, window);
            let gap = icon.gap();
            match alone {
                true => div().child(icon.alone()),
                false => div().flex_none().mr(px(gap)).child(icon.element),
            }
        });
        div()
            .id(self.id)
            .test_support()
            .role(Role::Button)
            .aria_label(self.label.clone())
            .aria_disabled(self.disabled)
            .flex()
            .map(|it| match self.grows {
                true => it.flex_1(),
                false => it.flex_none(),
            })
            .when_some(self.width, |it, width| it.w(px(width * scale)))
            .items_center()
            .justify_center()
            .h(px(height * scale))
            .px(px(room * scale))
            .rounded(px(radius))
            .bg(fill)
            .text_size(px(text_size * scale))
            .text_color(text)
            .whitespace_nowrap()
            .children(icon)
            .when(!alone, |it| {
                it.child(control::label(
                    self.label.clone(),
                    text_size,
                    scale,
                    window,
                    cx,
                ))
            })
            .when_some(
                self.tip.or(alone.then(|| self.label.clone())),
                |it, text| tipped(it, &self.label, None, text),
            )
            // Also while it is disabled, else a button that is disabled by its
            // own click would lose the keyboard, and with it the sheet around
            // it.
            .track_focus(&focus)
            .when(ring, |it| it.child(control::focus_ring(radius, &p)))
            .when(!self.disabled, |it| {
                it.active(|style| style.bg(pressed))
                    .when_some(self.click, |it, click| it.on_click(click))
            })
    }
}

/// A borderless button that shows an icon only.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: Glyph,
    label: SharedString,
    color: Option<Hsla>,
    is_active: bool,
    is_small: bool,
    disabled: bool,
    tip: Option<SharedString>,
    click: Option<Click>,
}

impl IconButton {
    /// `label` is what a screen reader says, and the tooltip without
    /// [`Self::tip`].
    pub fn new(
        id: impl Into<ElementId>,
        icon: impl Into<Glyph>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            icon: icon.into(),
            label: label.into(),
            color: None,
            is_active: false,
            is_small: false,
            disabled: false,
            tip: None,
            click: None,
        }
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Whether what the button turns on is on.
    pub fn active(mut self, active: bool) -> Self {
        self.is_active = active;
        self
    }

    /// A tooltip that differs from the label, for example with the shortcut.
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    /// As high as a push button.
    pub fn small(mut self) -> Self {
        self.is_small = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = Some(Box::new(click));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let (focus, ring) = control::focus(self.id.clone(), !self.disabled, window, cx);
        let color = match (self.disabled, self.is_active) {
            (true, _) => p.text_disabled,
            (false, true) => self.color.unwrap_or(p.accent_text),
            (false, false) => self.color.unwrap_or(p.text2),
        };
        div()
            .id(self.id)
            .test_support()
            .role(Role::Button)
            .aria_label(self.label.clone())
            .aria_disabled(self.disabled)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(if self.is_small { control::HEIGHT } else { 28. }))
            .when(self.is_active, |it| it.bg(p.pressed))
            .rounded(px(control::RADIUS))
            .child(mark(self.icon, Spot::Button, color, window).element)
            .map(|it| {
                let text = self.tip.unwrap_or_else(|| self.label.clone());
                tipped(it, &self.label, None, text)
            })
            .track_focus(&focus)
            .when(ring, |it| {
                it.child(control::focus_ring(control::RADIUS, &p))
            })
            .when(!self.disabled, |it| {
                it.hover(|style| style.bg(p.hover))
                    .active(|style| style.bg(p.pressed))
                    .when_some(self.click, |it, click| it.on_click(click))
            })
    }
}

/// Words in the accent colour without a box: a way back, or a quiet act beside
/// a text.
#[derive(IntoElement)]
pub struct LinkButton {
    id: ElementId,
    label: SharedString,
    icon: Option<Glyph>,
    disabled: bool,
    tip: Option<SharedString>,
    click: Option<Click>,
}

impl LinkButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            disabled: false,
            tip: None,
            click: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<Glyph>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    pub fn on_click(
        mut self,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = Some(Box::new(click));
        self
    }
}

impl RenderOnce for LinkButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let (focus, ring) = control::focus(self.id.clone(), !self.disabled, window, cx);
        let color = match self.disabled {
            true => p.text_disabled,
            false => p.accent_text,
        };
        div()
            .id(self.id)
            .test_support()
            .role(Role::Link)
            .aria_label(self.label.clone())
            .aria_disabled(self.disabled)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(3.))
            .h(px(control::HEIGHT))
            .px(px(6.))
            .rounded(px(control::RADIUS))
            .text_size(px(size::BASE))
            .text_color(color)
            .whitespace_nowrap()
            .children(self.icon.map(|it| {
                let icon = mark(it, Spot::Button, color, window);
                // That of a file has some room of its own.
                let own = if icon.lack() > 0. { -3. } else { 0. };
                div().ml(px(own)).child(icon.element)
            }))
            .child(self.label.clone())
            .when_some(self.tip, |it, text| tipped(it, &self.label, None, text))
            .track_focus(&focus)
            .when(ring, |it| {
                it.child(control::focus_ring(control::RADIUS, &p))
            })
            .when(!self.disabled, |it| {
                it.hover(|style| style.bg(p.hover))
                    .active(|style| style.bg(p.pressed))
                    .when_some(self.click, |it, click| it.on_click(click))
            })
    }
}
