//! The rows of a list or a sidebar.

use crate::Glyph;
use crate::around;
use crate::control::{self, focus_ring};
use crate::icons::{self, Icon, Spot, icon};
use crate::sign::Tone;
use crate::text::tip;
use crate::theme::{palette, size};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};

const HEIGHT: f32 = 46.;
const LOW: f32 = 28.;
const RADIUS: f32 = 8.;
/// The room of an icon.
const ICON: f32 = 18.;

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A row with an icon, a name and a line under it. What an app adds as children
/// is at its end.
#[derive(IntoElement)]
pub struct ListRow {
    id: ElementId,
    name: SharedString,
    detail: Option<SharedString>,
    tone: Tone,
    icon: Option<(Glyph, Option<Hsla>)>,
    is_selected: bool,
    is_resting: bool,
    is_low: bool,
    leads_on: bool,
    disabled: bool,
    click: Option<Click>,
    children: Vec<AnyElement>,
}

impl ListRow {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            detail: None,
            tone: Tone::Neutral,
            icon: None,
            is_selected: false,
            is_resting: false,
            is_low: false,
            leads_on: false,
            disabled: false,
            click: None,
            children: Vec::new(),
        }
    }

    /// A dimmed line under the name.
    pub fn detail(mut self, text: impl Into<SharedString>) -> Self {
        self.detail = Some(text.into());
        self
    }

    /// The colour of the line under the name.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn icon(mut self, icon: impl Into<Glyph>) -> Self {
        self.icon = Some((icon.into(), None));
        self
    }

    pub fn icon_color(mut self, color: Hsla) -> Self {
        self.icon = self.icon.map(|(icon, _)| (icon, Some(color)));
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.is_selected = selected;
        self
    }

    /// A selected row without the colour, while the window shows something else
    /// than what the row stands for.
    pub fn resting(mut self, resting: bool) -> Self {
        self.is_resting = resting;
        self
    }

    /// A row for one line.
    pub fn low(mut self) -> Self {
        self.is_low = true;
        self
    }

    /// An arrow at the end, for a row that leads to another view.
    pub fn leads_on(mut self) -> Self {
        self.leads_on = true;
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

impl ParentElement for ListRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ListRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let pressable = self.click.is_some() && !self.disabled;
        let (focus, ring) = control::focus(self.id.clone(), pressable, window, cx);
        // The colour goes in a window that is not active.
        let is_active = around::is_active(window) && !self.is_resting;
        let (ground, mark) = match (self.is_selected, is_active) {
            (false, _) => (None, p.text2),
            (true, true) => (Some(p.accent_tint), p.accent_text),
            (true, false) => (Some(p.pressed), p.text2),
        };
        let icon_ = self.icon.map(|(glyph, color)| {
            let color = match self.disabled {
                true => p.text_disabled,
                false => color.unwrap_or(mark),
            };
            // The names of all rows begin at the same place.
            let room = div().w(px(ICON)).flex().flex_none().justify_center();
            room.child(match self.is_low {
                true => icons::mark(glyph, Spot::Button, color, window).element,
                false => icons::mark(glyph, Spot::List, color, window).element,
            })
        });
        let color = |color| {
            if self.disabled {
                p.text_disabled
            } else {
                color
            }
        };
        let line = || div().min_w_0().truncate();
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                line()
                    .text_color(color(p.text))
                    .when(self.is_selected, |it| it.font_weight(FontWeight::SEMIBOLD))
                    .child(self.name.clone()),
            )
            .children(self.detail.clone().map(|it| {
                let tone = match self.tone {
                    Tone::Neutral => p.text3,
                    tone => tone.colors(&p).1,
                };
                line()
                    .text_size(px(size::CAPTION))
                    .line_height(px(15.))
                    .text_color(color(tone))
                    .child(it)
            }));
        div()
            .id(self.id)
            .test_support()
            .role(Role::ListItem)
            .aria_label(self.name)
            .aria_selected(self.is_selected)
            .aria_disabled(self.disabled)
            .when_some(self.detail, |it, detail| {
                it.aria_description(detail.clone()).tooltip(tip(detail))
            })
            .relative()
            .w_full()
            .flex_none()
            .min_h(px(if self.is_low { LOW } else { HEIGHT }))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(RADIUS))
            .text_size(px(size::BASE))
            .line_height(px(17.))
            .when_some(ground, |it, color| it.bg(color))
            .children(icon_)
            .child(text)
            .children(self.children)
            .when(self.leads_on, |it| {
                it.child(icon(Icon::ChevronRight, 14., color(p.text3)))
            })
            .when(pressable, |it| {
                it.track_focus(&focus)
                    .when(ring, |it| it.child(focus_ring(RADIUS, &p)))
                    .when(ground.is_none(), |it| {
                        it.hover(|style| style.bg(p.hover))
                            .active(|style| style.bg(p.pressed))
                    })
                    .when_some(self.click, |it, click| it.on_click(click))
            })
    }
}
