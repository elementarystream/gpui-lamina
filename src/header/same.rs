//! What changed from one header to the next. Only a header of the system
//! needs to know: a drawn one is drawn again.

use super::{Header, HeaderButton, HeaderSearch, HeaderSegments, HeaderTitle, Opens, Tabs};
use crate::menu::{Entry, Kind};

impl Header {
    pub(crate) fn buttons(&self) -> impl Iterator<Item = &HeaderButton> {
        let segments = self.all_segments().flat_map(|it| &it.parts);
        self.leading
            .iter()
            .chain(&self.groups)
            .flatten()
            .chain(segments)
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
                                && a.pressed.is_some() == b.pressed.is_some()
                        })
                })
        };
        let title = |it: &Self| {
            let title = it.title.as_ref();
            title.map(|it| (it.opens.is_none(), it.opens.menu.is_some(), it.centered))
        };
        let segments = |it: &Option<HeaderSegments>| {
            let it = it.as_ref();
            it.map(|it| (it.id.clone(), it.parts.len(), it.chosen.is_some()))
        };
        let tabs = |it: &Self| -> Option<Vec<_>> {
            let tabs = it.tabs.as_ref();
            tabs.map(|it| it.all.iter().map(|it| it.id.clone()).collect())
        };
        same(&self.leading, &other.leading)
            && same(&self.groups, &other.groups)
            && self.start.kind() == other.start.kind()
            && title(self) == title(other)
            && segments(&self.middle) == segments(&other.middle)
            && segments(&self.segments) == segments(&other.segments)
            && self.search.is_some() == other.search.is_some()
            && tabs(self) == tabs(other)
    }

    /// Whether both look the same. What they do is not compared.
    pub(crate) fn looks_like(&self, other: &Self) -> bool {
        self.is_built_like(other)
            && self.disabled == other.disabled
            && self
                .buttons()
                .zip(other.buttons())
                .all(|(a, b)| a.looks_like(b))
            && self
                .all_segments()
                .zip(other.all_segments())
                .all(|(a, b)| a.looks_like(b))
            && match (&self.title, &other.title) {
                (Some(a), Some(b)) => a.looks_like(b),
                (a, b) => a.is_none() && b.is_none(),
            }
            && match (&self.search, &other.search) {
                (Some(a), Some(b)) => a.looks_like(b),
                (a, b) => a.is_none() && b.is_none(),
            }
            && match (&self.tabs, &other.tabs) {
                (Some(a), Some(b)) => a.looks_like(b),
                (a, b) => a.is_none() && b.is_none(),
            }
    }
}

impl HeaderSegments {
    pub(crate) fn looks_like(&self, other: &Self) -> bool {
        self.label == other.label
            && self.chosen == other.chosen
            && self.parts.len() == other.parts.len()
            && self
                .parts
                .iter()
                .zip(&other.parts)
                .all(|(a, b)| a.looks_like(b))
    }
}

impl HeaderSearch {
    /// What its editor has is not compared.
    fn looks_like(&self, other: &Self) -> bool {
        self.label == other.label && self.placeholder == other.placeholder
    }
}

impl Tabs {
    fn looks_like(&self, other: &Self) -> bool {
        self.chosen == other.chosen
            && self
                .all
                .iter()
                .zip(&other.all)
                .all(|(a, b)| a.icon == b.icon && a.label == b.label)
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
            && self.pressed == other.pressed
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
            && self.centered == other.centered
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
