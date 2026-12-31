//! The rows of a list or a sidebar.

use crate::Glyph;
use crate::around::{self, Around, Within};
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
/// The least room of a number and its unit.
const VALUE: f32 = 64.;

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
    leading: Vec<AnyElement>,
    is_selected: bool,
    is_resting: bool,
    is_low: bool,
    is_source: bool,
    value: Option<(SharedString, SharedString)>,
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
            leading: Vec::new(),
            is_selected: false,
            is_resting: false,
            is_low: false,
            is_source: false,
            value: None,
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

    /// An element between the icon and the name, for example a [`crate::Badge`].
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading.push(element.into_any_element());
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

    /// As the rows in a sidebar of macOS: the chosen one is grey, and has the
    /// accent colour while it has the keyboard, also after a click.
    pub fn source(mut self) -> Self {
        self.is_source = true;
        self
    }

    /// A number at the end, after the children, and its unit. Up to 64 points
    /// have the same room in each row, so that what is before them lines up.
    pub fn value(mut self, value: impl Into<SharedString>, unit: impl Into<SharedString>) -> Self {
        self.value = Some((value.into(), unit.into()));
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
        let is_held = self.is_source && is_active && focus.is_focused(window);
        let (ground, mark) = match (self.is_selected, is_active) {
            (true, _) if is_held => (Some(p.accent), p.on_accent),
            (true, _) if self.is_source => (Some(p.overlay(0.096, 0.17)), p.text2),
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
        let is_held = is_held && self.is_selected;
        // The main text and the quiet one.
        let (main, quiet) = match (self.is_source, is_held) {
            (_, true) => (p.on_accent, p.on_accent.opacity(0.75)),
            (true, _) if self.is_selected => (p.overlay(1., 0.95), p.overlay(0.6, 0.638)),
            (true, _) => (p.overlay(1., 0.95), p.overlay(0.517, 0.638)),
            (false, _) => (p.text, p.text3),
        };
        let is_strong = self.is_selected && !self.is_source;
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
                    .text_color(color(main))
                    .when(is_strong, |it| it.font_weight(FontWeight::SEMIBOLD))
                    .child(self.name.clone()),
            )
            .children(self.detail.clone().map(|it| {
                let tone = match self.tone {
                    _ if is_held => quiet,
                    Tone::Neutral => quiet,
                    tone => tone.colors(&p).1,
                };
                line()
                    .text_size(px(size::CAPTION))
                    .line_height(px(if self.is_source { 14. } else { 15. }))
                    // Letters of Malgun Gothic reach below that line.
                    .pb(px(2.))
                    .mb(px(-2.))
                    .text_color(color(tone))
                    .child(it)
            }));
        let spoken = match &self.value {
            Some((value, unit)) => format!("{}, {value} {unit}", self.name).into(),
            None => self.name.clone(),
        };
        let value = self.value.map(|(value, unit)| {
            div()
                .flex_none()
                .min_w(px(VALUE))
                .flex()
                .items_end()
                .justify_end()
                .gap(px(2.))
                .whitespace_nowrap()
                .child(
                    div()
                        .text_size(px(size::HEADLINE))
                        .line_height(px(19.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(main))
                        .child(value),
                )
                .when(!unit.is_empty(), |it| {
                    it.child(
                        div()
                            .text_size(px(size::CAPTION))
                            .line_height(px(16.))
                            .text_color(color(quiet))
                            .child(unit),
                    )
                })
        });
        let around = Around {
            on_accent: is_held,
            ..Around::now()
        };
        let on_ground = |element| Within(around, element);
        div()
            .id(self.id)
            .test_support()
            .role(Role::ListItem)
            .aria_label(spoken)
            .aria_selected(self.is_selected)
            .aria_disabled(self.disabled)
            .when_some(self.detail, |it, detail| {
                it.aria_description(detail.clone()).tooltip(tip(detail))
            })
            .relative()
            .w_full()
            .flex_none()
            .min_h(px(if self.is_low { LOW } else { HEIGHT }))
            .px(px(if self.is_source { 6. } else { 10. }))
            .flex()
            .items_center()
            .gap(px(if self.is_source { 8. } else { 10. }))
            .rounded(px(RADIUS))
            .text_size(px(size::BASE))
            .line_height(px(if self.is_source { 16. } else { 17. }))
            .when_some(ground, |it, color| it.bg(color))
            .children(icon_)
            .children(self.leading.into_iter().map(on_ground))
            .child(text)
            .children(self.children.into_iter().map(on_ground))
            .children(value)
            .when(self.leads_on, |it| {
                it.child(icon(Icon::ChevronRight, 14., color(p.text3)))
            })
            .when(pressable, |it| {
                it.track_focus(&focus)
                    .when(ring, |it| it.child(focus_ring(RADIUS, &p)))
                    // Those of the system do not answer to the pointer.
                    .when(ground.is_none() && !self.is_source, |it| {
                        it.hover(|style| style.bg(p.hover))
                            .active(|style| style.bg(p.pressed))
                    })
                    .when_some(self.click, |it, click| it.on_click(click))
            })
    }
}
