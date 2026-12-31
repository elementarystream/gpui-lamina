//! No system but macOS draws the sidebar of a window.

use crate::header::Act;
use crate::split::{Edges, Wanted};
use gpui_kit::{App, Window};

/// There is none, since [`super::header::available`] says so.
#[derive(Clone)]
pub(crate) enum Pane {}

impl Pane {
    pub fn new(_: &Window, _: &App) -> Option<Self> {
        None
    }

    pub fn show(&self, _: Wanted, _: Option<Act>) -> Option<Edges> {
        match *self {}
    }

    pub fn comes_with(&self) -> Option<f32> {
        match *self {}
    }

    pub fn has_shadow(&self) -> bool {
        match *self {}
    }

    pub fn is_ready(&self) -> bool {
        match *self {}
    }

    pub fn moves(&self) -> bool {
        match *self {}
    }
}
