//! Alerts of the system are used on macOS only.

use crate::alert::{Answer, Choice};
use gpui_kit::{App, SharedString, Window};

pub(crate) struct Shown;

pub(crate) fn show(
    _: &SharedString,
    _: &SharedString,
    _: &[Choice],
    _: Option<usize>,
    _: Answer,
    _: &mut Window,
    _: &mut App,
) -> Shown {
    Shown
}
