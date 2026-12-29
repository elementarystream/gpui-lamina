//! Sheets of the system are used on macOS only.

use gpui_kit::{App, Bounds, Pixels, SharedString, Size, Window};

enum Never {}

/// There is none, since [`Shown::new`] makes none.
pub(crate) struct Shown(Never);

impl Shown {
    pub fn new(_: &Window, _: &App) -> Option<Self> {
        None
    }

    pub fn is_ready(&self) -> bool {
        match self.0 {}
    }

    pub fn is_covered(&self) -> bool {
        match self.0 {}
    }

    pub fn is_open(&self) -> bool {
        match self.0 {}
    }

    pub fn is_over(&self) -> bool {
        match self.0 {}
    }

    pub fn dress(&self, _: &SharedString, _: &App) {
        match self.0 {}
    }

    pub fn place(&self) -> impl Fn(Size<Pixels>, Bounds<Pixels>) -> Option<Bounds<Pixels>> + use<> {
        |_, _| None
    }

    pub fn painted(&self) -> impl Fn() + use<> {
        || {}
    }

    pub fn end(&self, _: impl FnOnce(&mut Window, &mut App) + 'static) {
        match self.0 {}
    }
}
