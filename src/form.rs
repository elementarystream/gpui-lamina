//! Controls that edit a value: check boxes, radio buttons, segments, pop-up
//! buttons, text fields and steppers. Each shows the value that it gets and
//! gives a new one to its handler.

use crate::baseline::Line;
use crate::control::{self, Part, bezel, focus_ring};
use crate::menu::{Entry, MenuButton};
use crate::text::keep_words;
use crate::theme::{Palette, palette, size, theme};
use crate::words::{fill, words};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::{Sizable as _, Size};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Div, ElementId, Entity, EntityId, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, px,
};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) type Change<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

const TOGGLE_GAP: f32 = 6.;
/// The height of a line in a text field.
const LINE: f32 = 16.;
/// Those of a small one.
const SMALL_HEIGHT: f32 = 22.;
const SMALL_LINE: f32 = 14.;

/// A check box or a radio button before its label, in line with its capitals,
/// and a dimmed note under the label.
fn toggle_row(
    id: impl Into<ElementId>,
    (round, on, disabled): (bool, bool, bool),
    (focus, ring): (FocusHandle, bool),
    label: SharedString,
    (note, is_mono): (Option<SharedString>, bool),
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    let p = palette(cx);
    let top = Line::new(theme(cx).ui_font(), size::BASE)
        .metrics(window, &label)
        .toggle_top(control::TOGGLE);
    let id = id.into();
    let group = SharedString::from(id.to_string());
    let pressed = match on {
        true => control::chosen(Part::Toggle, disabled, &p, window).pressed,
        false => p.toggle_pressed(),
    };
    let box_ = control::toggle(round, on, disabled, &p, window)
        .id("box")
        .mt(px(top))
        // Round the box alone, as in AppKit.
        .when(ring, |it| {
            it.child(focus_ring(control::toggle_radius(round), &p))
        })
        .when(!disabled, |it| {
            // The toolkit forgets the style of the group for an element that
            // has no hit area. A cursor gives it one.
            it.cursor_default()
                .group_active(group.clone(), |style| style.bg(pressed))
        });
    div()
        .id(id)
        .group(group)
        .aria_label(label.clone())
        .aria_disabled(disabled)
        .when_some(note.clone(), |it, note| it.aria_description(note))
        .flex()
        .items_start()
        .gap(px(TOGGLE_GAP))
        .rounded(px(4.))
        .text_size(px(size::BASE))
        .text_color(if disabled {
            p.text_disabled
        } else {
            p.control_text
        })
        .track_focus(&focus)
        .child(box_)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(label)
                .when_some(note, |it, note| {
                    it.child(
                        div()
                            .text_size(px(size::CAPTION))
                            .text_color(p.text3)
                            .map(|it| match is_mono {
                                true => it.font(theme(cx).mono_font()).child(note),
                                false => it.child(keep_words(&note)),
                            }),
                    )
                }),
        )
}

#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: SharedString,
    on: bool,
    note: Option<SharedString>,
    disabled: bool,
    change: Option<Change<bool>>,
}

impl Checkbox {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on,
            note: None,
            disabled: false,
            change: None,
        }
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, change: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let on = self.on;
        let shape = (false, on, self.disabled);
        let focus = control::focus(self.id.clone(), !self.disabled, window, cx);
        toggle_row(
            self.id,
            shape,
            focus,
            self.label,
            (self.note, false),
            window,
            cx,
        )
        .role(Role::CheckBox)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .when_some(self.change.filter(|_| !self.disabled), |it, change| {
            it.on_click(move |_, window, cx| change(!on, window, cx))
        })
    }
}

type Choose = Rc<dyn Fn(&mut Window, &mut App)>;

/// One radio button, for a group that an app lays out itself. A
/// [`RadioGroup`] also moves with the arrow keys.
#[derive(IntoElement)]
pub struct Radio {
    id: ElementId,
    label: SharedString,
    on: bool,
    note: Option<SharedString>,
    disabled: bool,
    choose: Option<Choose>,
}

impl Radio {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on,
            note: None,
            disabled: false,
            choose: None,
        }
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_choose(mut self, choose: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.choose = Some(Rc::new(choose));
        self
    }
}

impl RenderOnce for Radio {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shape = (true, self.on, self.disabled);
        let focus = control::focus(self.id.clone(), !self.disabled, window, cx);
        toggle_row(
            self.id,
            shape,
            focus,
            self.label,
            (self.note, false),
            window,
            cx,
        )
        .role(Role::RadioButton)
        .aria_selected(self.on)
        .when_some(self.choose.filter(|_| !self.disabled), |it, choose| {
            it.on_click(move |_, window, cx| choose(window, cx))
        })
    }
}

/// One of the values of a [`RadioGroup`], a [`Segmented`] or a
/// [`PopupButton`].
pub struct Choice<T> {
    pub value: T,
    pub label: SharedString,
    pub note: Option<SharedString>,
}

impl<T> Choice<T> {
    pub fn new(value: T, label: impl Into<SharedString>) -> Self {
        Self {
            value,
            label: label.into(),
            note: None,
        }
    }

    /// A line under the label of a radio button, or a quiet word after that of a
    /// segment.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// What the three controls that choose one of some values have in common.
macro_rules! chooser {
    ($name:ident) => {
        #[derive(IntoElement)]
        pub struct $name<T: Copy + PartialEq + 'static> {
            id: SharedString,
            label: SharedString,
            choices: Vec<Choice<T>>,
            chosen: T,
            disabled: bool,
            // Only a segmented control has it.
            #[allow(dead_code)]
            is_even: bool,
            // Only a radio group has it.
            #[allow(dead_code)]
            is_mono: bool,
            // Only a pop-up button has it.
            #[allow(dead_code)]
            width: Option<f32>,
            change: Change<T>,
        }

        impl<T: Copy + PartialEq + 'static> $name<T> {
            /// `label` is what a screen reader says.
            pub fn new(
                id: impl Into<SharedString>,
                label: impl Into<SharedString>,
                chosen: T,
                choices: impl IntoIterator<Item = Choice<T>>,
                change: impl Fn(T, &mut Window, &mut App) + 'static,
            ) -> Self {
                Self {
                    id: id.into(),
                    label: label.into(),
                    choices: choices.into_iter().collect(),
                    chosen,
                    disabled: false,
                    is_even: false,
                    is_mono: false,
                    width: None,
                    change: Rc::new(change),
                }
            }

            pub fn disabled(mut self, disabled: bool) -> Self {
                self.disabled = disabled;
                self
            }
        }
    };
}

impl<T: Copy + PartialEq + 'static> Segmented<T> {
    /// Fills the width of its parent with segments of the same width.
    pub fn even(mut self) -> Self {
        self.is_even = true;
        self
    }
}

impl<T: Copy + PartialEq + 'static> RadioGroup<T> {
    /// Shows the notes in the font of code, as for paths or the fingerprints of
    /// keys. They break anywhere then.
    pub fn mono_notes(mut self) -> Self {
        self.is_mono = true;
        self
    }
}

impl<T: Copy + PartialEq + 'static> PopupButton<T> {
    /// A width in points; otherwise it has room for the widest of its choices.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
}

/// The choice that Tab stops at: the chosen one, or the first.
fn stop_of<T: PartialEq>(choices: &[Choice<T>], chosen: T) -> usize {
    let at = choices.iter().position(|it| it.value == chosen);
    at.unwrap_or(0)
}

/// Moves the choice, and the keyboard with it, from the one `at` to the next
/// or the previous one.
fn arrow_keys<T: Copy + 'static>(
    choices: Vec<(T, FocusHandle)>,
    at: usize,
    change: Change<T>,
) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) {
    move |event, window, cx| {
        let next = match event.keystroke.key.as_str() {
            "left" | "up" => at.checked_sub(1),
            "right" | "down" => Some(at + 1),
            _ => return,
        };
        cx.stop_propagation();
        if let Some((value, focus)) = next.and_then(|it| choices.get(it)) {
            window.focus(focus, cx);
            change(*value, window, cx);
        }
    }
}

chooser!(RadioGroup);
chooser!(Segmented);
chooser!(PopupButton);

impl<T: Copy + PartialEq + 'static> RenderOnce for RadioGroup<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut group = div()
            .id(self.id.clone())
            .role(Role::RadioGroup)
            .aria_label(self.label)
            .flex()
            .flex_col()
            .gap(px(6.));
        let stop = stop_of(&self.choices, self.chosen);
        let mut keys = Vec::new();
        for (index, choice) in self.choices.into_iter().enumerate() {
            let on = choice.value == self.chosen;
            let change = self.change.clone();
            let note = (choice.note, self.is_mono);
            let shape = (true, on, self.disabled);
            let id = ElementId::from((self.id.clone(), index));
            let takes_tab = !self.disabled && index == stop;
            let focus = control::focus(id.clone(), takes_tab, window, cx);
            keys.push((choice.value, focus.0.clone()));
            group = group.child(
                toggle_row(id, shape, focus, choice.label, note, window, cx)
                    .role(Role::RadioButton)
                    .aria_selected(on)
                    .when(!self.disabled, |it| {
                        it.on_click(move |_, window, cx| change(choice.value, window, cx))
                    }),
            );
        }
        match self.disabled {
            true => group,
            false => group.on_key_down(arrow_keys(keys, stop, self.change)),
        }
    }
}

impl<T: Copy + PartialEq + 'static> RenderOnce for Segmented<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let mut track = bezel(div(), &p)
            .id(self.id.clone())
            .role(Role::RadioGroup)
            .aria_label(self.label)
            .flex()
            .flex_none()
            .when(self.is_even, |it| it.w_full())
            .items_center()
            .h(px(control::HEIGHT))
            .text_size(px(size::BASE));
        let colors = control::chosen(Part::Segment, self.disabled, &p, window);
        let pressed = |on| {
            if on {
                colors.pressed
            } else {
                p.control_pressed
            }
        };
        let stop = stop_of(&self.choices, self.chosen);
        let mut keys = Vec::new();
        let mut after_chosen = true;
        for (index, choice) in self.choices.into_iter().enumerate() {
            let on = choice.value == self.chosen;
            // No rule at the start and beside the chosen segment.
            let rule = !after_chosen && !on;
            after_chosen = on;
            let change = self.change.clone();
            let id = ElementId::from((self.id.clone(), index));
            let takes_tab = !self.disabled && index == stop;
            let (focus, ring) = control::focus(id.clone(), takes_tab, window, cx);
            keys.push((choice.value, focus.clone()));
            let segment = div()
                .id(id)
                .track_focus(&focus)
                .when(ring, |it| it.child(focus_ring(control::RADIUS, &p)))
                .role(Role::RadioButton)
                .aria_label(choice.label.clone())
                .aria_selected(on)
                .h_full()
                .flex()
                .map(|it| match self.is_even {
                    true => it.flex_1().min_w_0().overflow_hidden(),
                    false => it.flex_none(),
                })
                .items_center()
                .justify_center()
                .px(px(10.))
                .rounded(px(control::RADIUS))
                .whitespace_nowrap()
                .text_color(if self.disabled {
                    p.text_disabled
                } else {
                    p.control_text
                })
                .when(on, |it| {
                    // Half a point wider than the others.
                    it.pl(px(10.5))
                        .mr(px(-0.5))
                        .bg(colors.fill)
                        .text_color(colors.ink)
                })
                .when(!self.disabled, |it| {
                    it.active(|style| style.bg(pressed(on)))
                        .on_click(move |_, window, cx| change(choice.value, window, cx))
                })
                .child(control::label(choice.label, 1., window, cx))
                .children(choice.note.map(|note| {
                    div()
                        .ml(px(5.))
                        .text_size(px(size::CAPTION))
                        .opacity(0.6)
                        .child(note)
                }));
            let rule = (index > 0).then(|| {
                div()
                    .w(px(1.))
                    .h(px(14.))
                    .flex_none()
                    .when(rule, |it| it.bg(p.control_rule))
            });
            track = track.children(rule).child(segment);
        }
        match self.disabled {
            true => track,
            false => track.on_key_down(arrow_keys(keys, stop, self.change)),
        }
    }
}

impl<T: Copy + PartialEq + 'static> RenderOnce for PopupButton<T> {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let chosen = self.choices.iter().find(|it| it.value == self.chosen);
        let face = chosen.map(|it| it.label.clone()).unwrap_or_default();
        let entries = self.choices.into_iter().map(|choice| {
            let change = self.change.clone();
            Entry::new(choice.label, move |window, cx| {
                change(choice.value, window, cx);
            })
            .checked(choice.value == self.chosen)
        });
        MenuButton::new(self.id, face, entries.collect::<Vec<_>>())
            .spoken(self.label)
            .disabled(self.disabled)
            .width_or_not(self.width)
            .choice()
    }
}

/// The text of a field that is disabled. Tab still stops at the toolkit's
/// editor then, so this takes its place.
fn fixed_text(
    id: EntityId,
    label: SharedString,
    (value, placeholder, masked): (SharedString, SharedString, bool),
    p: &Palette,
) -> Stateful<Div> {
    let text = match value.is_empty() {
        true => placeholder,
        false if masked => "•".repeat(value.chars().count()).into(),
        false => value,
    };
    div()
        .id(("fixed", id))
        .role(Role::TextInput)
        .aria_label(label)
        .aria_disabled(true)
        .w_full()
        .px(px(4.))
        .overflow_hidden()
        .text_size(px(size::BASE))
        .line_height(px(LINE))
        .text_color(p.text_disabled)
        .child(text)
}

/// Selects the text of a field when the keyboard comes to it, as AppKit does.
pub(crate) fn select_on_entry(
    input: &Entity<InputState>,
    focused: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let key = ("entry", input.entity_id());
    let had = window.use_keyed_state(key, cx, |_, _| Rc::new(Cell::new(false)));
    let had = had.read(cx).replace(focused);
    if focused && !had && window.last_input_was_keyboard() {
        let input = input.clone();
        window.defer(cx, move |window, cx| {
            input.update(cx, |it, cx| it.select_all(window, cx));
        });
    }
}

/// A text field of one line over the state of the toolkit's editor.
#[derive(IntoElement)]
pub struct TextField {
    input: Entity<InputState>,
    label: SharedString,
    width: Option<f32>,
    is_small: bool,
    is_mono: bool,
    is_wrong: bool,
    disabled: bool,
}

impl TextField {
    /// `label` is what a screen reader says.
    pub fn new(input: &Entity<InputState>, label: impl Into<SharedString>) -> Self {
        Self {
            input: input.clone(),
            label: label.into(),
            width: None,
            is_small: false,
            is_mono: false,
            is_wrong: false,
            disabled: false,
        }
    }

    /// With the small text of AppKit.
    pub fn small(mut self) -> Self {
        self.is_small = true;
        self
    }

    /// In the font of code, as for an address or a path.
    pub fn mono(mut self) -> Self {
        self.is_mono = true;
        self
    }

    /// Whether the text cannot be taken as it is.
    pub fn wrong(mut self, wrong: bool) -> Self {
        self.is_wrong = wrong;
        self
    }

    /// A width in points; otherwise the field fills its parent.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for TextField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let focused = !self.disabled && self.input.focus_handle(cx).is_focused(window);
        select_on_entry(&self.input, focused, window, cx);
        let (height, text_size, line) = match self.is_small {
            true => (SMALL_HEIGHT, size::CAPTION, SMALL_LINE),
            false => (control::HEIGHT, size::BASE, LINE),
        };
        let text = match self.disabled {
            true => {
                let input = self.input.read(cx);
                let look = input.presentation();
                let shown = (input.value(), look.placeholder().clone(), look.is_masked());
                fixed_text(self.input.entity_id(), self.label, shown, &p)
                    .whitespace_nowrap()
                    .text_size(px(text_size))
                    .line_height(px(line))
                    .into_any_element()
            }
            false => Input::new(&self.input)
                .appearance(false)
                .text_size(px(text_size))
                .line_height(px(line))
                .text_color(p.control_text)
                .px(px(4.))
                .aria_label(self.label)
                .into_any_element(),
        };
        control::field(focused && window.is_window_active(), &p)
            .when(self.is_wrong, |it| {
                it.child(control::wrong_edge(control::RADIUS, &p))
            })
            .when(self.is_mono, |it| it.font(theme(cx).mono_font()))
            .h(px(height))
            .flex()
            .items_center()
            .px(px(2.))
            .map(|it| match self.width {
                Some(width) => it.w(px(width)).flex_none(),
                None => it.w_full(),
            })
            .child(text)
    }
}

/// A text field of several lines, which wraps and scrolls its text.
#[derive(IntoElement)]
pub struct TextArea {
    input: Entity<TextareaState>,
    label: SharedString,
    height: f32,
    disabled: bool,
}

impl TextArea {
    /// `label` is what a screen reader says. It fills the width of its parent.
    pub fn new(input: &Entity<TextareaState>, label: impl Into<SharedString>, height: f32) -> Self {
        Self {
            input: input.clone(),
            label: label.into(),
            height,
            disabled: false,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for TextArea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let focused = !self.disabled && self.input.focus_handle(cx).is_focused(window);
        let text = match self.disabled {
            true => {
                let input = self.input.read(cx);
                let look = input.presentation();
                let shown = (input.value(), look.placeholder().clone(), look.is_masked());
                fixed_text(self.input.entity_id(), self.label, shown, &p)
                    .h_full()
                    .overflow_y_scroll()
                    .into_any_element()
            }
            false => Textarea::new(&self.input)
                .appearance(false)
                .h(px(self.height - 8.))
                .text_size(px(size::BASE))
                .line_height(px(LINE))
                .text_color(p.control_text)
                // Its least margins.
                .with_size(Size::XSmall)
                .aria_label(self.label)
                .into_any_element(),
        };
        control::field(focused && window.is_window_active(), &p)
            .w_full()
            .h(px(self.height))
            .px(px(2.))
            .py(px(4.))
            .child(text)
    }
}

/// A number field with two arrows beside it. The arrows give +1 or -1.
#[derive(IntoElement)]
pub struct Stepper {
    id: SharedString,
    label: SharedString,
    input: Entity<InputState>,
    /// Whether it can go down and up.
    ends: (bool, bool),
    width: f32,
    disabled: bool,
    step: Change<i32>,
}

impl Stepper {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        input: &Entity<InputState>,
        step: impl Fn(i32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            input: input.clone(),
            ends: (true, true),
            width: 64.,
            disabled: false,
            step: Rc::new(step),
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The width of the field in points, without the arrows.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Whether the value can become less and more.
    pub fn ends(mut self, less: bool, more: bool) -> Self {
        self.ends = (less, more);
        self
    }

    fn arrow(&self, up: bool, window: &Window, cx: &App) -> Stateful<Div> {
        let p = palette(cx);
        let words = words(cx);
        let name = if up { words.increase } else { words.decrease };
        let disabled = self.disabled || !if up { self.ends.1 } else { self.ends.0 };
        let color = match window.is_window_active() {
            true if disabled => p.text_disabled,
            true => p.control_text,
            false => p.overlay(0.46, 0.58),
        };
        let step = self.step.clone();
        div()
            .id((self.id.clone(), usize::from(up)))
            .role(Role::Button)
            .aria_label(fill(&name, &self.label))
            .w_full()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .aria_disabled(disabled)
            .child(control::step_arrow(up, color))
            .when(!disabled, |it| {
                it.active(|style| style.bg(p.press))
                    .on_click(move |_, window, cx| step(if up { 1 } else { -1 }, window, cx))
            })
    }
}

impl RenderOnce for Stepper {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let arrows = bezel(div(), &p)
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .w(px(20.))
            .h(px(26.))
            .overflow_hidden()
            .child(self.arrow(true, window, cx))
            .child(div().w(px(14.)).h(px(1.)).bg(p.control_rule))
            .child(self.arrow(false, window, cx))
            .when(self.disabled, |it| it.bg(p.control_disabled));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .child(
                TextField::new(&self.input, self.label)
                    .width(self.width)
                    .disabled(self.disabled),
            )
            .child(arrows)
    }
}
