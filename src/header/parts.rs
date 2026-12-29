//! The search field of a header and the tabs of one.

use super::{Act, Header};
use crate::Glyph;
use gpui_kit::component::input::InputState;
use gpui_kit::{App, Entity, EntityId, Focusable as _, SharedString, WeakFocusHandle, Window};
use std::collections::HashMap;
use std::rc::Rc;

/// The field at the end of a header for what to look for, over the state of the
/// toolkit's editor. The state has the text, the placeholder and the events as
/// under a [`crate::SearchField`].
///
/// An app gives it the keyboard as every editor, with [`InputState::focus`],
/// for example for ⌘F. While the header of the system has the field, the text
/// is edited by the system, and [`HeaderSearch::is_active`] tells of the
/// keyboard. Where the window is too narrow, a button stands for the field
/// until it has the keyboard. The system also keeps the button when the app
/// gives the field a text, so an app that filters by itself in a narrow window
/// tells of that elsewhere, too.
pub struct HeaderSearch {
    pub(crate) input: Entity<InputState>,
    pub(crate) label: SharedString,
    pub(crate) placeholder: SharedString,
}

impl HeaderSearch {
    /// `label` is what a screen reader says.
    pub fn new(input: &Entity<InputState>, label: impl Into<SharedString>) -> Self {
        Self {
            input: input.clone(),
            label: label.into(),
            placeholder: SharedString::default(),
        }
    }

    /// Whether the field over `input` has the keyboard, be it drawn or that of
    /// the system.
    pub fn is_active(input: &Entity<InputState>, window: &Window, cx: &App) -> bool {
        input.focus_handle(cx).is_focused(window)
            || cx
                .try_global::<Active>()
                .and_then(|it| it.0.get(&input.entity_id())?.upgrade())
                .is_some_and(|focus| focus.is_focused(window))
    }
}

/// The editors whose fields of the system had the keyboard, each with the focus
/// that stands for it in the toolkit. Each window can have one.
#[derive(Default)]
pub(crate) struct Active(pub HashMap<EntityId, WeakFocusHandle>);

impl gpui_kit::Global for Active {}

/// A page of a preferences window.
pub struct HeaderTab {
    pub(crate) id: SharedString,
    pub(crate) icon: Glyph,
    pub(crate) label: SharedString,
}

impl HeaderTab {
    /// `id` has to differ from those of the other tabs.
    pub fn new(
        id: impl Into<SharedString>,
        icon: impl Into<Glyph>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            icon: icon.into(),
            label: label.into(),
        }
    }
}

type Choose = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

pub(crate) struct Tabs {
    pub chosen: SharedString,
    pub all: Vec<HeaderTab>,
    pub choose: Choose,
}

impl Tabs {
    /// What a press on the tab `id` does.
    pub fn act(&self, id: &SharedString) -> Act {
        let (choose, id) = (self.choose.clone(), id.clone());
        Rc::new(move |window, cx| choose(id.clone(), window, cx))
    }
}

impl Header {
    /// What stands above the tabs: the title of the header, or else the name of
    /// the chosen tab.
    pub(crate) fn name_over(&self, tabs: &Tabs) -> SharedString {
        let chosen = || tabs.all.iter().find(|it| it.id == tabs.chosen);
        match &self.title {
            Some(title) => title.name.clone(),
            None => chosen().map(|it| it.label.clone()).unwrap_or_default(),
        }
    }
}
