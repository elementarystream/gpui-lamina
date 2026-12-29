//! The menu bar of a Mac app with the items that every app has. Elsewhere it
//! only binds the keys.

use crate::platform;
use crate::words::{MenuBarWords, fill, words};
use gpui_kit::component::input;
use gpui_kit::{App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, Window, actions};

actions!(
    gpui_lamina,
    [
        About,
        Hide,
        HideOthers,
        ShowAll,
        Quit,
        CloseWindow,
        Minimize,
        Zoom,
        FullScreen,
        BringAllToFront
    ]
);

/// Installs the menu bar of the app `name` with the app's own `menus` between
/// Edit and Window, and the handlers of the items that every app has. The words
/// are those of [`crate::Words`].
pub fn install(name: &'static str, version: &'static str, menus: Vec<Menu>, cx: &mut App) {
    platform::keep_own_full_screen_item();
    bind(name, version, cx);
    let words = words(cx).menu_bar;
    let mut bar = vec![app_menu(name, &words), edit_menu(&words)];
    bar.extend(menus);
    bar.push(window_menu(&words));
    bar.push(Menu::new(words.help.clone()));
    cx.set_menus(bar);
    platform::adopt_own_menus(&words);
}

fn app_menu(name: &str, words: &MenuBarWords) -> Menu {
    Menu::new(name.to_owned()).items([
        MenuItem::action(fill(&words.about, name), About),
        MenuItem::separator(),
        MenuItem::os_submenu(words.services.clone(), SystemMenuType::Services),
        MenuItem::separator(),
        MenuItem::action(fill(&words.hide, name), Hide),
        MenuItem::action(words.hide_others.clone(), HideOthers),
        MenuItem::action(words.show_all.clone(), ShowAll),
        MenuItem::separator(),
        MenuItem::action(fill(&words.quit, name), Quit),
    ])
}

fn edit_menu(words: &MenuBarWords) -> Menu {
    Menu::new(words.edit.clone()).items([
        MenuItem::os_action(words.undo.clone(), input::Undo, OsAction::Undo),
        MenuItem::os_action(words.redo.clone(), input::Redo, OsAction::Redo),
        MenuItem::separator(),
        MenuItem::os_action(words.cut.clone(), input::Cut, OsAction::Cut),
        MenuItem::os_action(words.copy.clone(), input::Copy, OsAction::Copy),
        MenuItem::os_action(words.paste.clone(), input::Paste, OsAction::Paste),
        MenuItem::os_action(
            words.select_all.clone(),
            input::SelectAll,
            OsAction::SelectAll,
        ),
    ])
}

fn window_menu(words: &MenuBarWords) -> Menu {
    Menu::new(words.window.clone()).items([
        MenuItem::action(words.minimize.clone(), Minimize),
        MenuItem::action(words.zoom.clone(), Zoom),
        MenuItem::action(words.full_screen.clone(), FullScreen),
        MenuItem::separator(),
        MenuItem::action(words.close_window.clone(), CloseWindow),
        MenuItem::separator(),
        MenuItem::action(words.bring_all_to_front.clone(), BringAllToFront),
    ])
}

fn bind(name: &'static str, version: &'static str, cx: &mut App) {
    cx.on_action(move |_: &About, _| platform::show_about(name, version));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &BringAllToFront, cx| cx.activate(true));
    cx.on_action(|_: &CloseWindow, cx| in_window(cx, Window::remove_window));
    cx.on_action(|_: &Minimize, cx| in_window(cx, |window| window.minimize_window()));
    cx.on_action(|_: &Zoom, cx| in_window(cx, |window| window.zoom_window()));
    cx.on_action(|_: &FullScreen, cx| in_window(cx, |window| window.toggle_fullscreen()));
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("alt-cmd-h", HideOthers, None),
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-w", CloseWindow, None),
            KeyBinding::new("cmd-m", Minimize, None),
            KeyBinding::new("ctrl-cmd-f", FullScreen, None),
        ]);
    } else {
        cx.bind_keys([
            KeyBinding::new("ctrl-q", Quit, None),
            KeyBinding::new("ctrl-w", CloseWindow, None),
            KeyBinding::new("f11", FullScreen, None),
        ]);
    }
}

fn in_window(cx: &mut App, action: impl FnOnce(&mut Window)) {
    if let Some(window) = cx.active_window() {
        // The window can be gone when the action runs.
        let _ = window.update(cx, |_, window, _| action(window));
    }
}
