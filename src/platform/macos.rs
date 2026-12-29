pub(crate) mod alert;
pub(crate) mod header;
pub(crate) mod menu;
mod pointer;
pub(crate) mod sheet;
pub(crate) mod split;
pub(crate) mod symbol;
mod veil;

use crate::words::MenuBarWords;
use gpui_kit::{Hsla, Rgba};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::sel;
use objc2_app_kit::{
    NSAboutPanelOptionApplicationName, NSAboutPanelOptionApplicationVersion, NSApplication,
    NSColor, NSColorSpace, NSMenu, NSWorkspace,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSUserDefaults, ns_string};

fn application() -> Option<Retained<NSApplication>> {
    Some(NSApplication::sharedApplication(MainThreadMarker::new()?))
}

/// The accent colour that the user chose. There is none for the choice
/// "Multicolor", which leaves it to the app.
pub fn accent_color() -> Option<Rgba> {
    NSUserDefaults::standardUserDefaults().objectForKey(ns_string!("AppleAccentColor"))?;
    let color =
        NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    Some(Rgba {
        r: color.redComponent() as f32,
        g: color.greenComponent() as f32,
        b: color.blueComponent() as f32,
        a: 1.,
    })
}

fn color(color: Hsla) -> Retained<NSColor> {
    let color = color.to_rgb();
    let part = |it: f32| f64::from(it);
    NSColor::colorWithSRGBRed_green_blue_alpha(
        part(color.r),
        part(color.g),
        part(color.b),
        part(color.a),
    )
}

pub fn reduce_transparency() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}

/// Whether Tab stops at each control and not only at text fields: the user's
/// choice under "Keyboard navigation".
pub fn tabs_to_all() -> bool {
    application().is_none_or(|it| it.isFullKeyboardAccessEnabled())
}

/// Shows the system's About panel. A program outside of a bundle has no
/// property list that the panel could take the name and the version from.
pub fn show_about(name: &str, version: &str) {
    let Some(application) = application() else {
        return;
    };
    let (name, version) = (NSString::from_str(name), NSString::from_str(version));
    let values: [&AnyObject; 2] = [&name, &version];
    // SAFETY: the keys are constants of AppKit, and both values are the
    // strings that the panel expects for them.
    unsafe {
        let keys = [
            NSAboutPanelOptionApplicationName,
            NSAboutPanelOptionApplicationVersion,
        ];
        let options = NSDictionary::from_slices(&keys, &values);
        application.orderFrontStandardAboutPanelWithOptions(&options);
    }
}

/// Tells AppKit which menus are the Window menu, where it lists the windows,
/// and the Help menu, where it puts its search field.
pub fn adopt_menus(window: &str, help: &str) {
    let words = MenuBarWords {
        window: window.to_owned().into(),
        help: help.to_owned().into(),
        ..MenuBarWords::default()
    };
    adopt_own_menus(&words);
}

/// The same for the menus with these words.
pub(crate) fn adopt_own_menus(words: &MenuBarWords) {
    let Some(application) = application() else {
        return;
    };
    let Some(bar) = application.mainMenu() else {
        return;
    };
    for item in bar.itemArray() {
        let Some(menu) = item.submenu() else {
            continue;
        };
        let title = menu.title().to_string();
        if title == *words.window {
            use_system_actions(&menu, words);
            application.setWindowsMenu(Some(&menu));
        } else if title == *words.help {
            application.setHelpMenu(Some(&menu));
        }
    }
}

/// Gives the items of the Window menu the actions of AppKit, which then draws
/// them as its own.
fn use_system_actions(menu: &NSMenu, words: &MenuBarWords) {
    let actions: [(&str, Sel); 3] = [
        (&words.minimize, sel!(performMiniaturize:)),
        (&words.zoom, sel!(performZoom:)),
        (&words.bring_all_to_front, sel!(arrangeInFront:)),
    ];
    for item in menu.itemArray() {
        let title = item.title().to_string();
        if let Some((_, action)) = actions.iter().find(|it| it.0 == title) {
            // SAFETY: the responders of AppKit have these methods; without a
            // target the first of them gets the message.
            unsafe {
                item.setAction(Some(*action));
                item.setTarget(None);
            }
        }
    }
}

/// Keeps AppKit from adding a second item for the full screen to a menu.
/// Registering a default saves nothing.
pub fn keep_own_full_screen_item() {
    let no = NSNumber::new_bool(false);
    let value: &AnyObject = &no;
    let defaults =
        NSDictionary::from_slices(&[ns_string!("NSFullScreenMenuItemEverywhere")], &[value]);
    // SAFETY: a dictionary from strings to property list values.
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };
}
