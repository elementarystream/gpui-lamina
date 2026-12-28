pub(crate) mod alert;
pub(crate) mod header;
pub(crate) mod menu;
pub(crate) mod symbol;

use crate::words::MenuBarWords;
use gpui_kit::Rgba;

pub fn accent_color() -> Option<Rgba> {
    None
}

pub fn reduce_transparency() -> bool {
    true
}

pub fn show_about(_name: &str, _version: &str) {}

pub fn adopt_menus(_window: &str, _help: &str) {}

pub(crate) fn adopt_own_menus(_words: &MenuBarWords) {}

pub fn keep_own_full_screen_item() {}
