//! Buttons in one control of the header, and how GPUI draws them.

use super::drawn::Look;
use super::{HeaderButton, Opens};
use crate::Entry;
use crate::control::{self, focus_ring, glass_ink};
use crate::form::{arrow_keys, stop_at};
use crate::icons::{self, Spot};
use crate::text::tipped;
use crate::theme::size;
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Div, FontWeight, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};
use std::rc::Rc;

/// Inside of the capsule, and between two parts, where the line is.
const EDGE: f32 = 4.;
const GAP: f32 = 3.;
/// The height of a part, and how wide one with an icon alone is.
const PART: f32 = 28.;
const ICON: f32 = 31.;
/// Beside a label.
const BESIDE: f32 = 10.;
const LINE: f32 = 20.;

/// Buttons in one capsule with lines between them, for example to go back and
/// forth, or a choice of one of them.
pub struct HeaderSegments {
    pub(crate) id: SharedString,
    pub(crate) label: SharedString,
    pub(crate) parts: Vec<HeaderButton>,
    pub(crate) chosen: Option<SharedString>,
}

impl HeaderSegments {
    /// `label` is what a screen reader says for the whole, and what it is called
    /// in the menu of a narrow window. A button shows its label or its icon, and
    /// has no menu, no panel and no signs here.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        buttons: impl IntoIterator<Item = HeaderButton>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            parts: buttons.into_iter().collect(),
            chosen: None,
        }
    }

    /// Makes it a choice. The button with that id is the chosen one, and a click
    /// on another one does not change that by itself.
    pub fn chosen(mut self, id: impl Into<SharedString>) -> Self {
        self.chosen = Some(id.into());
        self
    }

    /// Without a button there is nothing to show.
    pub(super) fn or_none(self) -> Option<Self> {
        (!self.parts.is_empty()).then_some(self)
    }

    pub(crate) fn chosen_at(&self) -> Option<usize> {
        let chosen = self.chosen.as_ref()?;
        self.parts.iter().position(|it| it.id == *chosen)
    }

    /// How wide it is as GPUI draws it.
    pub(super) fn width(&self, window: &Window, cx: &App) -> f32 {
        let gaps = self.parts.len().saturating_sub(1) as f32 * GAP;
        let parts = self.parts.iter().map(|it| width(it, window, cx));
        2. * EDGE + gaps + parts.sum::<f32>()
    }

    /// The button that stands for it in the menu of what has no room.
    pub(super) fn into_menu(self) -> HeaderButton {
        let is_choice = self.chosen.is_some();
        let entries = self.parts.into_iter().map(|it| {
            let is_chosen = is_choice && self.chosen.as_ref() == Some(&it.id);
            let entry = match it.opens.click {
                Some(click) => Entry::new(it.label, move |window, cx| click(window, cx)),
                None => Entry::new(it.label, |_, _| {}),
            };
            entry.checked(is_chosen).disabled(it.disabled)
        });
        let mut button = HeaderButton::text(self.id, self.label);
        button.opens = Opens {
            menu: Some(Rc::new(entries.collect())),
            ..Opens::default()
        };
        button
    }

    /// Inside of its capsule.
    pub(super) fn draw(self, look: &Look, window: &mut Window, cx: &mut App) -> Div {
        let (p, chosen) = (look.palette, self.chosen_at());
        let is_choice = self.chosen.is_some();
        let fill = p.overlay(0.114, 0.145);
        let off: Vec<_> = self
            .parts
            .iter()
            .map(|it| it.is_off(look.disabled))
            .collect();
        // Tab stops once at a choice, and at each of other buttons.
        let stop = stop_at(chosen, &off);
        let mut keys = Vec::new();
        let mut row = div()
            .id(self.id)
            .test_support()
            .role(if is_choice {
                Role::RadioGroup
            } else {
                Role::Toolbar
            })
            .aria_label(self.label)
            .flex()
            .items_center()
            .px(px(EDGE - 1.));
        let mut acts = Vec::new();
        for (at, part) in self.parts.into_iter().enumerate() {
            let is_off = off[at];
            let is_chosen = chosen == Some(at);
            if at > 0 {
                let is_beside = is_chosen || (chosen == Some(at - 1));
                let line = div().w(px(1.)).h(px(LINE)).mx(px((GAP - 1.) / 2.));
                row = row.child(
                    line.flex_none()
                        .when(!is_beside, |it| it.bg(p.overlay(0.061, 0.092))),
                );
            }
            let takes_tab = !is_off && (!is_choice || at == stop);
            let (focus, ring) = control::focus(part.id.clone(), takes_tab, window, cx);
            keys.push((at, (!is_off).then(|| focus.clone())));
            let click = part.opens.click.clone();
            acts.push(click.clone());
            let ink = glass_ink(is_off, p, window);
            let wide = width(&part, window, cx);
            let icon = part
                .icon
                .map(|it| icons::mark(it, Spot::Bar, ink, window).element);
            let has_words = part.worded || icon.is_none();
            let says = part.tip.or((!has_words).then(|| part.label.clone()));
            let it = div()
                .id(part.id)
                .test_support()
                .role(if is_choice {
                    Role::RadioButton
                } else {
                    Role::Button
                })
                .aria_label(part.label.clone())
                .aria_disabled(is_off)
                .when(is_choice, |it| it.aria_selected(is_chosen))
                .flex_none()
                .relative()
                .w(px(wide))
                .h(px(PART))
                .rounded(px(PART / 2.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(ink)
                .when(is_chosen, |it| it.bg(fill))
                .children(icon)
                .when(has_words, |it| it.child(part.label.clone()))
                .when_some(says, |it, text| tipped(it, &part.label, None, text))
                .track_focus(&focus)
                .when(ring, |it| it.child(focus_ring(PART / 2., p)))
                // A press does not move the window.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .when(!is_off, |it| {
                    it.active(|style| style.bg(fill))
                        .when_some(click, |it, click| {
                            it.on_click(move |_, window, cx| click(window, cx))
                        })
                });
            row = row.child(it);
        }
        let row = row.when(is_choice && !look.disabled, |it| {
            let change = move |at: usize, window: &mut Window, cx: &mut App| {
                if let Some(Some(act)) = acts.get(at) {
                    act(window, cx);
                }
            };
            it.on_key_down(arrow_keys(keys, stop, 1, Rc::new(change)))
        });
        look.capsule(window).child(row.into_any_element())
    }
}

/// How wide a part is.
fn width(part: &HeaderButton, window: &Window, cx: &App) -> f32 {
    if !part.worded && part.icon.is_some() {
        return ICON;
    }
    let icon = if part.icon.is_some() { ICON - 12. } else { 0. };
    let words = control::text_width(&part.label, size::BASE, FontWeight::NORMAL, window, cx);
    // The system has whole pixels, too.
    let words = (f32::from(words) * 2.).ceil() / 2.;
    words + icon + 2. * BESIDE
}
