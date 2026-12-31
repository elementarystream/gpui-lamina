//! The words that the controls bring themselves, for an app in another
//! language than English.

use gpui_kit::{App, Global, SharedString};

/// What the controls and the menu bar say of themselves. An app sets the words
/// of its language with [`set_words`], and takes what it does not name from the
/// default, since there may be more of them later:
///
/// ```
/// use gpui_lamina::Words;
///
/// let words = Words {
///     increase: "{} 늘리기".into(),
///     decrease: "{} 줄이기".into(),
///     ..Words::default()
/// };
/// ```
///
/// In some of them, `{}` stands for the name of a control or of the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    /// The arrows of a [`crate::Stepper`] with this label, for a screen reader.
    pub increase: SharedString,
    pub decrease: SharedString,
    /// The button of a [`crate::PathField`] with this label.
    pub choose: SharedString,
    /// The button that clears a [`crate::SearchField`].
    pub clear: SharedString,
    /// The button of a drawn header for the buttons that have no room.
    pub more: SharedString,
    /// The button of a drawn [`crate::Split`].
    pub hide_sidebar: SharedString,
    pub show_sidebar: SharedString,
    /// The buttons of a window, for a screen reader: `close` and `minimize` of
    /// [`crate::WindowControls`] and of a drawn [`crate::Header`], `zoom` of the
    /// first one, and the others of the second one.
    pub close: SharedString,
    pub minimize: SharedString,
    pub zoom: SharedString,
    pub maximize: SharedString,
    pub restore: SharedString,
    pub menu_bar: MenuBarWords,
}

/// The items of [`crate::menu_bar`]. To be set before that is installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuBarWords {
    /// With the name of the app, as `hide` and `quit`.
    pub about: SharedString,
    pub services: SharedString,
    pub hide: SharedString,
    pub hide_others: SharedString,
    pub show_all: SharedString,
    pub quit: SharedString,
    pub edit: SharedString,
    pub undo: SharedString,
    pub redo: SharedString,
    pub cut: SharedString,
    pub copy: SharedString,
    pub paste: SharedString,
    pub select_all: SharedString,
    pub window: SharedString,
    pub minimize: SharedString,
    pub zoom: SharedString,
    pub full_screen: SharedString,
    pub close_window: SharedString,
    pub bring_all_to_front: SharedString,
    pub help: SharedString,
}

impl Default for Words {
    fn default() -> Self {
        Self {
            increase: "Increase: {}".into(),
            decrease: "Decrease: {}".into(),
            choose: "Choose: {}".into(),
            clear: "Clear".into(),
            more: "More".into(),
            hide_sidebar: "Hide Sidebar".into(),
            show_sidebar: "Show Sidebar".into(),
            close: "Close".into(),
            minimize: "Minimize".into(),
            zoom: "Zoom".into(),
            maximize: "Maximize".into(),
            restore: "Restore".into(),
            menu_bar: MenuBarWords::default(),
        }
    }
}

impl Default for MenuBarWords {
    fn default() -> Self {
        Self {
            about: "About {}".into(),
            services: "Services".into(),
            hide: "Hide {}".into(),
            hide_others: "Hide Others".into(),
            show_all: "Show All".into(),
            quit: "Quit {}".into(),
            edit: "Edit".into(),
            undo: "Undo".into(),
            redo: "Redo".into(),
            cut: "Cut".into(),
            copy: "Copy".into(),
            paste: "Paste".into(),
            select_all: "Select All".into(),
            window: "Window".into(),
            minimize: "Minimize".into(),
            zoom: "Zoom".into(),
            full_screen: "Enter Full Screen".into(),
            close_window: "Close Window".into(),
            bring_all_to_front: "Bring All to Front".into(),
            help: "Help".into(),
        }
    }
}

struct Chosen(Words);

impl Global for Chosen {}

/// Says `words` from now on. A menu bar that is installed already stays.
pub fn set_words(words: Words, cx: &mut App) {
    cx.set_global(Chosen(words));
    cx.refresh_windows();
}

pub fn words(cx: &App) -> Words {
    cx.try_global::<Chosen>()
        .map(|it| it.0.clone())
        .unwrap_or_default()
}

/// The word with `name` in its place.
pub(crate) fn fill(word: &str, name: &str) -> SharedString {
    word.replace("{}", name).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_goes_where_the_language_has_it() {
        assert_eq!(fill("Increase: {}", "Port"), "Increase: Port");
        assert_eq!(fill("{} 늘리기", "포트"), "포트 늘리기");
        assert_eq!(fill("Choose", "Port"), "Choose");
    }
}
