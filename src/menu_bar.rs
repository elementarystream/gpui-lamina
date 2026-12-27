//! The menu bar of a Mac app with the items that every app has. Elsewhere it
//! only binds the keys.

use crate::platform;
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

const WINDOW: &str = "Window";
const HELP: &str = "Help";

/// Installs the menu bar of the app `name` with the app's own `menus` between
/// Edit and Window, and the handlers of the items that every app has.
pub fn install(name: &'static str, version: &'static str, menus: Vec<Menu>, cx: &mut App) {
    platform::keep_own_full_screen_item();
    bind(name, version, cx);
    let mut bar = vec![app_menu(name), edit_menu()];
    bar.extend(menus);
    bar.push(window_menu());
    bar.push(Menu::new(HELP));
    cx.set_menus(bar);
    platform::adopt_menus(WINDOW, HELP);
}

fn app_menu(name: &str) -> Menu {
    Menu::new(name.to_owned()).items([
        MenuItem::action(format!("About {name}"), About),
        MenuItem::separator(),
        MenuItem::os_submenu("Services", SystemMenuType::Services),
        MenuItem::separator(),
        MenuItem::action(format!("Hide {name}"), Hide),
        MenuItem::action("Hide Others", HideOthers),
        MenuItem::action("Show All", ShowAll),
        MenuItem::separator(),
        MenuItem::action(format!("Quit {name}"), Quit),
    ])
}

fn edit_menu() -> Menu {
    Menu::new("Edit").items([
        MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
        MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
        MenuItem::separator(),
        MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
        MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
        MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
        MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
    ])
}

fn window_menu() -> Menu {
    Menu::new(WINDOW).items([
        MenuItem::action("Minimize", Minimize),
        MenuItem::action("Zoom", Zoom),
        MenuItem::action("Enter Full Screen", FullScreen),
        MenuItem::separator(),
        MenuItem::action("Close Window", CloseWindow),
        MenuItem::separator(),
        MenuItem::action("Bring All to Front", BringAllToFront),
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
