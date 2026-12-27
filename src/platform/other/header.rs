//! No system but macOS draws the header of a window.

use crate::header::{Act, Header, PanelSpot};
use gpui_kit::{App, Pixels, SharedString, Size, Window};
use std::time::Instant;

pub(crate) fn available() -> bool {
    false
}

enum Never {}

/// There is none, since [`available`] says so.
pub(crate) struct Bar(Never);

impl Bar {
    pub fn new(_: &Window, _: &App) -> Option<Self> {
        None
    }

    pub fn show(&self, _: Header) -> Pixels {
        match self.0 {}
    }

    pub fn point_at(&self, _: Option<(SharedString, Act)>) {
        match self.0 {}
    }

    pub fn panel(&self, _: Size<Pixels>) -> Option<PanelSpot> {
        match self.0 {}
    }

    pub fn frame_since(&self, _: &SharedString) -> Option<Instant> {
        match self.0 {}
    }

    pub fn fade(&self, _: f32) {
        match self.0 {}
    }

    pub fn is_away(&self) -> bool {
        match self.0 {}
    }

    pub fn painted(&self) {
        match self.0 {}
    }
}

impl Clone for Bar {
    fn clone(&self) -> Self {
        match self.0 {}
    }
}
