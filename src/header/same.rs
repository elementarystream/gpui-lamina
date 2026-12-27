//! What changed from one header to the next. Only a header of the system
//! needs to know: a drawn one is drawn again.

use super::{Header, HeaderButton, HeaderTitle, Opens};
use crate::menu::{Entry, Kind};

impl Header {
    pub(crate) fn buttons(&self) -> impl Iterator<Item = &HeaderButton> {
        self.leading.iter().chain(&self.groups).flatten()
    }

    /// Whether both have the same buttons in the same places.
    pub(crate) fn is_built_like(&self, other: &Self) -> bool {
        let same = |a: &[Vec<HeaderButton>], b: &[Vec<HeaderButton>]| {
            a.len() == b.len()
                && a.iter().zip(b).all(|(a, b)| {
                    a.len() == b.len()
                        && a.iter().zip(b).all(|(a, b)| {
                            a.id == b.id
                                && a.opens.menu.is_some() == b.opens.menu.is_some()
                                && a.room.is_some() == b.room.is_some()
                        })
                })
        };
        same(&self.leading, &other.leading)
            && same(&self.groups, &other.groups)
            && self.title.as_ref().map(|it| it.opens.is_none())
                == other.title.as_ref().map(|it| it.opens.is_none())
    }

    /// Whether both look the same. What they do is not compared.
    pub(crate) fn looks_like(&self, other: &Self) -> bool {
        self.is_built_like(other)
            && self.disabled == other.disabled
            && self
                .buttons()
                .zip(other.buttons())
                .all(|(a, b)| a.looks_like(b))
            && match (&self.title, &other.title) {
                (Some(a), Some(b)) => a.looks_like(b),
                (a, b) => a.is_none() && b.is_none(),
            }
    }
}

impl HeaderButton {
    pub(crate) fn looks_like(&self, other: &Self) -> bool {
        self.id == other.id
            && self.icon == other.icon
            && self.label == other.label
            && self.tip == other.tip
            && self.worded == other.worded
            && self.room == other.room
            && self.disabled == other.disabled
            && self.badge == other.badge
            && self.marked == other.marked
            && self.ring == other.ring
            && self.opens.looks_like(&other.opens)
    }
}

impl HeaderTitle {
    pub(crate) fn looks_like(&self, other: &Self) -> bool {
        self.name == other.name
            && self.status == other.status
            && self.dot == other.dot
            && self.hollow == other.hollow
            && self.opens.looks_like(&other.opens)
    }
}

impl Opens {
    fn looks_like(&self, other: &Self) -> bool {
        match (&self.menu, &other.menu) {
            (Some(a), Some(b)) => {
                a.len() == b.len() && a.iter().zip(&**b).all(|(a, b)| a.looks_like(b))
            }
            (None, None) => self.click.is_some() == other.click.is_some(),
            _ => false,
        }
    }
}

impl Entry {
    /// Whether both look the same. What they do is not compared.
    pub(crate) fn looks_like(&self, other: &Self) -> bool {
        std::mem::discriminant(&self.kind) == std::mem::discriminant(&other.kind)
            && self.label == other.label
            && self.checked == other.checked
            && self.disabled == other.disabled
            && self.tip == other.tip
            && self.detail == other.detail
            && self.icon == other.icon
            && self.shortcut == other.shortcut
            && match (&self.kind, &other.kind) {
                (Kind::Submenu(a), Kind::Submenu(b)) => {
                    a.len() == b.len() && a.iter().zip(&**b).all(|(a, b)| a.looks_like(b))
                }
                _ => true,
            }
    }
}
