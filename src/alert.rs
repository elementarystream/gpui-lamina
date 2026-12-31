//! Alerts: a short question or message over a window, which waits for the
//! answer. macOS shows its own; elsewhere GPUI draws one with the same
//! measures. `LAMINA_ALERT=drawn` or [`crate::draw_all`] chooses the second one
//! on every system.

use crate::Button;
use crate::control::{self, Float, float};
use crate::drawn::is_drawn;
use crate::menu::Action;
use crate::motion::{Kind as Way, Look};
use crate::platform;
use crate::sheet::{MARGIN, RADIUS, veil};
use crate::stay::Stay;
use crate::theme::{palette, size};
use gpui_kit::TestSupportExt as _;
use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Div, ElementId, Empty, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The width of an alert, and of one with much to say.
const NARROW: f32 = 260.;
const WIDE: f32 = 448.;
/// The height from which on an alert is wide.
const TALL: f32 = 440.;
/// Beside the text, above it, and round the buttons.
const INSET: f32 = 22.;
const TOP: f32 = 20.;
/// The toolkit counts the space at the end of a line, AppKit does not.
const SPACE: f32 = 4.;
const EDGE: f32 = 16.;
const LINE: f32 = 16.;
const TEXT_GAP: f32 = 10.;
const WIDE_TEXT_GAP: f32 = 14.;
/// Between buttons beside each other, and in a column.
const BESIDE: f32 = 8.;
const BELOW: f32 = 6.;
/// What a button has beside its label, and in a wide alert.
const BUTTON: f32 = 28.;
const WIDE_BUTTON: f32 = 54.;
const LEAST_BUTTON: f32 = 91.;

/// Whether the system shows the alerts.
pub fn is_native() -> bool {
    cfg!(target_os = "macos") && !is_drawn("LAMINA_ALERT")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Plain,
    Destructive,
    Cancel,
}

#[derive(Clone)]
pub(crate) struct Choice {
    pub label: SharedString,
    pub kind: Kind,
    act: Action,
}

/// A question or a message. It is open as long as the view has it as a child:
///
/// ```ignore
/// .children(self.asks.then(|| {
///     Alert::new("delete", "Delete “Example”?")
///         .text("This cannot be undone.")
///         .destructive("Delete", delete)
///         .cancel("Cancel", cancel)
/// }))
/// ```
///
/// Each button closes the alert and acts once it is gone, so the view has to
/// leave it out then. The next
/// question needs an ID of its own; what an open alert says does not change.
///
/// The first button is the one that the title asks about, and Return presses it
/// unless it is destructive. Escape stands for the button of
/// [`Alert::cancel`].
#[derive(IntoElement)]
pub struct Alert {
    id: ElementId,
    title: SharedString,
    text: SharedString,
    choices: Vec<Choice>,
}

impl Alert {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            text: SharedString::default(),
            choices: Vec::new(),
        }
    }

    /// What there is to know before the answer.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = text.into();
        self
    }

    pub fn button(
        self,
        label: impl Into<SharedString>,
        act: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.choice(label.into(), Kind::Plain, Rc::new(act))
    }

    /// A button that loses something.
    pub fn destructive(
        self,
        label: impl Into<SharedString>,
        act: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.choice(label.into(), Kind::Destructive, Rc::new(act))
    }

    /// The button that leaves everything as it is.
    pub fn cancel(
        self,
        label: impl Into<SharedString>,
        act: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.choice(label.into(), Kind::Cancel, Rc::new(act))
    }

    fn choice(mut self, label: SharedString, kind: Kind, act: Action) -> Self {
        self.choices.push(Choice { label, kind, act });
        self
    }
}

/// In the order in which AppKit wants the buttons: the first, the one that
/// cancels, and the others.
fn in_order(choices: Vec<Choice>) -> Vec<Choice> {
    let mut choices = choices;
    // The sort keeps the order of equals.
    let mut number = 0;
    choices.sort_by_cached_key(|it| {
        number += 1;
        match (number, it.kind) {
            (1, _) => 0,
            (_, Kind::Cancel) => 1,
            _ => 2,
        }
    });
    choices
}

/// The button that Return presses.
fn default_choice(choices: &[Choice]) -> Option<usize> {
    let first = choices.first()?;
    (first.kind == Kind::Plain).then_some(0)
}

/// What an alert keeps while it is open.
#[derive(Default)]
struct State {
    /// What the buttons do as of the last frame.
    acts: Rc<RefCell<Vec<Action>>>,
    /// Whether a button was pressed. The alert is gone then, even if the view
    /// still has it.
    answered: Rc<Cell<bool>>,
    /// The alert of the system, which closes when this goes.
    shown: Option<platform::alert::Shown>,
}

pub(crate) type Answer = Rc<dyn Fn(usize, &mut Window, &mut App)>;

impl RenderOnce for Alert {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.choices = in_order(self.choices);
        let key = (self.id.clone(), "alert");
        let state = window.use_keyed_state(key, cx, |_, _| State::default());
        let (acts, answered, is_shown) = {
            let state = state.read(cx);
            let (acts, answered) = (state.acts.clone(), state.answered.clone());
            (acts, answered, state.shown.is_some())
        };
        *acts.borrow_mut() = self.choices.iter().map(|it| it.act.clone()).collect();
        if answered.get() {
            return Empty.into_any_element();
        }
        let answer: Answer = Rc::new(move |number, window, cx| {
            let act = acts.borrow().get(number).cloned();
            if let Some(act) = act
                && !answered.replace(true)
            {
                act(window, cx);
                window.refresh();
            }
        });
        // The keyboard of the window goes to the alert, natively too: AppKit
        // hands a Return that no button takes to the window below.
        let stay = Stay::follow(&self.id, window, cx);
        let focus = stay.read(cx).focus.clone();
        if !stay.read(cx).entered.replace(true) {
            let focus = focus.clone();
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
        // The next question must not take the keyboard from this one.
        let left = stay.clone();
        let answer: Answer = Rc::new(move |number, window, cx| {
            left.read(cx).clone().leave(window, cx);
            answer(number, window, cx);
        });
        if !is_native() {
            let stage = stay.read(cx).stage.clone();
            let look = stage.look(Way::Alert, window, cx);
            // As that of the system, it is gone before the answer has its
            // effect.
            let answer: Answer = Rc::new(move |number, window, cx| {
                let answer = answer.clone();
                stage.leave(Way::Alert, window, cx, move |window, cx| {
                    answer(number, window, cx);
                });
            });
            return self.draw(&focus, answer, look, window, cx);
        }
        if !is_shown {
            let default = default_choice(&self.choices);
            let (title, text) = (&self.title, &self.text);
            let shown =
                platform::alert::show(title, text, &self.choices, default, answer, window, cx);
            state.update(cx, |state, _| state.shown = Some(shown));
        }
        div()
            .absolute()
            .track_focus(&focus)
            .on_key_down(|_, _, cx| cx.stop_propagation())
            .into_any_element()
    }
}

/// The shape of an alert.
struct Shape {
    width: f32,
    text_gap: f32,
    /// Whether the buttons are in a column.
    stacks: bool,
}

/// `lines` are those of the title and the text in the narrow shape, `labels`
/// the widths of the labels.
fn shape((title, text): (usize, usize), labels: &[f32]) -> Shape {
    let share = (NARROW - 2. * EDGE - BESIDE) / 2.;
    let stacks =
        labels.len() > 2 || labels.len() == 2 && labels.iter().any(|it| it.ceil() + BUTTON > share);
    let rows = if stacks { labels.len() } else { 1 } as f32;
    let height = TOP
        + (title + text) as f32 * LINE
        + if text > 0 { TEXT_GAP } else { 0. }
        + EDGE
        + rows * control::LARGE
        + (rows - 1.) * BELOW
        + EDGE;
    match height > TALL {
        true => Shape {
            width: WIDE,
            text_gap: WIDE_TEXT_GAP,
            stacks: false,
        },
        false => Shape {
            width: NARROW,
            text_gap: TEXT_GAP,
            stacks,
        },
    }
}

impl Alert {
    /// The lines of the title and of the text in an alert of that `width`.
    fn lines(
        &self,
        width: f32,
        window: &Window,
        cx: &App,
    ) -> (Vec<SharedString>, Vec<SharedString>) {
        let width = width - 2. * INSET + SPACE;
        let lines = |text: &SharedString, weight| match text.is_empty() {
            true => Vec::new(),
            false => control::text_lines(text, size::BASE, weight, width, window, cx),
        };
        (
            lines(&self.title, FontWeight::BOLD),
            lines(&self.text, FontWeight::NORMAL),
        )
    }

    fn draw(
        self,
        focus: &FocusHandle,
        answer: Answer,
        look: Look,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let p = palette(cx);
        let lines = self.lines(NARROW, window, cx);
        let labels = self.choices.iter().map(|it| {
            let normal = FontWeight::NORMAL;
            f32::from(control::text_width(
                &it.label,
                size::BASE,
                normal,
                window,
                cx,
            ))
        });
        let labels: Vec<f32> = labels.collect();
        let shape = shape((lines.0.len(), lines.1.len()), &labels);
        let default = default_choice(&self.choices);
        let cancel = self.choices.iter().position(|it| it.kind == Kind::Cancel);
        let buttons = buttons(&self.choices, &labels, &shape, look.scale, &answer);
        let is_bare = self.text.is_empty();
        // On its way everything has the scale of the alert, and the text breaks
        // where it will.
        let scaled = |length: f32| px(length * look.scale);
        let (title, text) = match look.scale == 1. {
            true => (
                div().child(self.title.clone()),
                div().child(self.text.clone()),
            ),
            false => {
                let lines = match shape.width == WIDE {
                    true => self.lines(WIDE, window, cx),
                    false => lines,
                };
                let broken = |lines: Vec<SharedString>| {
                    let line = |it| div().h(scaled(LINE)).whitespace_nowrap().child(it);
                    div().children(lines.into_iter().map(line).collect::<Vec<_>>())
                };
                (broken(lines.0), broken(lines.1))
            }
        };
        let texts = div()
            .id("alert-text")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(scaled(shape.text_gap))
            .pl(scaled(if is_bare { INSET - SPACE } else { INSET }))
            .pr(scaled(INSET - SPACE))
            .line_height(scaled(LINE))
            .child(
                title
                    .font_weight(FontWeight::BOLD)
                    // As AppKit, only without a text.
                    .when(is_bare, |it| it.text_center()),
            )
            .when(!is_bare, |it| it.child(text));
        let own = focus.clone();
        let body = div()
            .id(self.id.clone())
            .test_support()
            .role(Role::AlertDialog)
            .aria_label(self.title)
            .aria_description(self.text)
            .a11y_synthetic_children(|builder| builder.parent_node().set_modal())
            .tab_group()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                // Nothing under the veil gets a key.
                cx.stop_propagation();
                let number = match event.keystroke.key.as_str() {
                    _ if control::cancels(&event.keystroke) => cancel,
                    // On a button, Return is for the button.
                    "enter" if own.is_focused(window) => default,
                    _ => return,
                };
                if let Some(number) = number {
                    answer(number, window, cx);
                }
            })
            .w(scaled(shape.width))
            .max_h(control::window_area(window).size.height - px(2. * MARGIN))
            .flex()
            .flex_col()
            .gap(scaled(EDGE))
            .pt(scaled(TOP))
            .pb(scaled(EDGE))
            .text_size(scaled(size::BASE))
            .text_color(p.control_text)
            .child(texts)
            .child(buttons)
            .focus_trap(self.id, focus);
        let radius = RADIUS * look.scale;
        let alert = float(body, Float::Alert, radius, look.opacity, &p);
        veil(alert, look.veil, &p, window, cx).into_any_element()
    }
}

fn buttons(choices: &[Choice], labels: &[f32], shape: &Shape, scale: f32, answer: &Answer) -> Div {
    let default = default_choice(choices);
    let button = |number: usize| {
        let (choice, answer) = (&choices[number], answer.clone());
        Button::new(("alert-button", number), choice.label.clone())
            .large()
            .scale(scale)
            .map(|it| match choice.kind {
                Kind::Destructive => it.alarm(),
                _ if default == Some(number) => it.primary(),
                _ => it,
            })
            .on_click(move |_, window, cx| answer(number, window, cx))
    };
    let all = 0..choices.len();
    let bar = div().flex().flex_none().px(px(EDGE * scale));
    if shape.width == WIDE {
        let button = |number: usize| {
            let width = (labels[number].ceil() + WIDE_BUTTON).max(LEAST_BUTTON);
            button(number).width(width)
        };
        // The first two are at the right, the others at the left.
        return bar
            .gap(px(BESIDE * scale))
            .children(all.clone().skip(2).map(button))
            .child(div().flex_1())
            .children(all.take(2).rev().map(button));
    }
    if shape.stacks {
        // What cancels is the last one.
        let is_cancel = |it: &usize| choices[*it].kind == Kind::Cancel;
        let others = all.clone().filter(|it| !is_cancel(it));
        let column = others.chain(all.filter(is_cancel));
        let width = NARROW - 2. * EDGE;
        return bar
            .flex_col()
            .gap(px(BELOW * scale))
            .children(column.map(|it| button(it).width(width)));
    }
    bar.gap(px(BESIDE * scale))
        .children(all.rev().map(|it| button(it).grow()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choices(kinds: &[Kind]) -> Vec<Choice> {
        let choice = |(number, kind): (usize, &Kind)| Choice {
            label: number.to_string().into(),
            kind: *kind,
            act: Rc::new(|_, _| {}),
        };
        kinds.iter().enumerate().map(choice).collect()
    }

    #[test]
    fn buttons_are_in_the_order_of_appkit() {
        use Kind::*;
        let order = |kinds: &[Kind]| {
            let choices = in_order(choices(kinds));
            let labels = choices.iter().map(|it| it.label.to_string());
            labels.collect::<Vec<_>>().concat()
        };
        assert_eq!(order(&[Plain, Plain, Cancel]), "021");
        assert_eq!(order(&[Destructive, Cancel]), "01");
        assert_eq!(order(&[Cancel, Plain]), "01");
    }

    #[test]
    fn return_presses_nothing_that_loses_something() {
        assert_eq!(
            default_choice(&choices(&[Kind::Plain, Kind::Cancel])),
            Some(0)
        );
        assert_eq!(default_choice(&choices(&[Kind::Destructive])), None);
        assert_eq!(default_choice(&[]), None);
    }

    /// The widths of the labels are those in the font of the system.
    #[test]
    fn alerts_have_the_shapes_of_appkit() {
        let cancel = 41.6;
        let stacks = |label| shape((1, 1), &[label, cancel]).stacks;
        // "Copy Comma" and "Copy Comman".
        assert!(!stacks(81.4));
        assert!(stacks(88.9));
        assert!(shape((1, 1), &[29., cancel, 65.]).stacks);
        assert!(!shape((1, 1), &[162.]).stacks);
        let width = |lines| shape((1, lines), &[18.4]).width;
        assert_eq!(width(20), NARROW);
        assert_eq!(width(22), WIDE);
    }
}
