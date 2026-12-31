pub(crate) mod alert;
pub(crate) mod header;
pub(crate) mod menu;
pub(crate) mod sheet;
pub(crate) mod split;
pub(crate) mod symbol;
#[cfg(target_os = "windows")]
pub(crate) mod window_menu;

use crate::words::MenuBarWords;
use gpui_kit::Rgba;

pub fn accent_color() -> Option<Rgba> {
    None
}

pub fn reduce_transparency() -> bool {
    true
}

/// Whether Tab stops at each control and not only at text fields.
pub fn tabs_to_all() -> bool {
    true
}

pub fn show_about(_name: &str, _version: &str) {}

pub fn adopt_menus(_window: &str, _help: &str) {}

pub(crate) fn adopt_own_menus(_words: &MenuBarWords) {}

pub fn keep_own_full_screen_item() {}
