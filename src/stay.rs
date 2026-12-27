//! The keyboard in what floats over a window: it goes there with the first
//! frame, and back to where it was once that is gone.

use crate::motion::{Close, Kind, Stage, gently};
use gpui_kit::{App, AppContext as _, Context, ElementId, Entity, FocusHandle, Window};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct Stay {
    pub focus: FocusHandle,
    /// Where the keyboard was before.
    before: Option<FocusHandle>,
    /// Whether the keyboard was given to it.
    pub entered: Rc<Cell<bool>>,
    /// What had the keyboard in it.
    last: Option<FocusHandle>,
    /// How it comes and goes.
    pub stage: Rc<Stage>,
}

impl Stay {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.on_release_in(window, |this, window, cx| {
            // The contents may have closed it, or given the keyboard to
            // something else.
            let focused = window.focused(cx);
            if let Some(before) = &this.before
                && this.last.is_some()
                && (focused.is_none() || focused == this.last)
            {
                window.focus(before, cx);
            }
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            before: window.focused(cx),
            entered: Rc::default(),
            last: None,
            stage: Rc::default(),
        }
    }

    /// Gives the keyboard back before what floats goes, if it has it.
    pub fn leave(&self, window: &mut Window, cx: &mut App) {
        if let Some(before) = &self.before
            && self.focus.contains_focused(window, cx)
        {
            window.focus(before, cx);
        }
    }

    /// Does `close` once what floats went. The keyboard is back at once.
    pub fn gently(&self, kind: Kind, close: Close) -> Close {
        let stay = Self {
            // Else this would keep the stage.
            stage: Rc::default(),
            ..self.clone()
        };
        let first = move |window: &mut Window, cx: &mut App| stay.leave(window, cx);
        gently(&self.stage, kind, first, close)
    }

    /// What `id` floats. To be called in each frame that shows it.
    pub fn follow(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let stay = window.use_keyed_state((id.clone(), "stay"), cx, Self::new);
        cx.update_entity(&stay, |stay, cx| {
            let has_focus = stay.focus.contains_focused(window, cx);
            stay.last = window.focused(cx).filter(|_| has_focus);
        });
        stay
    }
}
