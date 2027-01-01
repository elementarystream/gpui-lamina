//! No system but macOS draws the header of a window.

use crate::header::{Act, Header, HeaderSearch, PanelSpot};
use crate::sheet::Covered;
use gpui_kit::{App, Div, Hsla, Pixels, SharedString, Size, Window};
use std::time::Instant;

pub(crate) fn available() -> bool {
    false
}

pub(crate) fn lights_height() -> f32 {
    0.
}

enum Never {}

/// There is none, since [`available`] says so.
pub(crate) struct Bar(Never);

impl Bar {
    pub fn new(_: &Window, _: &App) -> Option<Self> {
        None
    }

    pub fn search(&self, _: Option<&HeaderSearch>, _: &Window, _: &App) -> Option<Div> {
        match self.0 {}
    }

    pub fn show(&self, _: Header) -> Pixels {
        match self.0 {}
    }

    pub fn point_at(&self, _: Option<(SharedString, Act, bool)>) {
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

/// Nothing is over the toolkit here.
pub(crate) struct Dim(Never);

impl Dim {
    pub fn of(_: &Window) -> Option<Self> {
        None
    }

    pub fn is_there(&self) -> bool {
        match self.0 {}
    }

    pub fn show(&self, _: f32, _: Hsla) -> Covered {
        match self.0 {}
    }
}

impl Clone for Bar {
    fn clone(&self) -> Self {
        match self.0 {}
    }
}
