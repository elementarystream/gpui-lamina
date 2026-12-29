//! Menus of the system are used on macOS only.

use crate::menu::{Entry, Place};
use gpui_kit::{App, Window};
use std::rc::Rc;

pub(crate) fn change(_: usize, _: Rc<Vec<Entry>>, _: &App) {}

pub(crate) fn pop_up(
    _: Rc<Vec<Entry>>,
    _: Place,
    window: &mut Window,
    cx: &mut App,
    done: impl FnOnce(Option<(usize, usize)>, &mut Window, &mut App) + 'static,
) {
    done(None, window, cx);
}
