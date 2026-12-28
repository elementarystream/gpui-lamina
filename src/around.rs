//! What a component can know of the sheet that it is in.

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId,
    Pixels, Window,
};
use std::cell::Cell;

/// What there is to know of the sheet that an element is drawn in.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Around {
    /// The system shows the sheet.
    pub is_native: bool,
    /// The sheet goes, and has no longer the keyboard.
    pub goes: bool,
}

thread_local! {
    static AROUND: Cell<Around> = const {
        Cell::new(Around {
            is_native: false,
            goes: false,
        })
    };
}

impl Around {
    pub fn now() -> Self {
        AROUND.get()
    }

    fn within<T>(self, work: impl FnOnce() -> T) -> T {
        let last = AROUND.replace(self);
        let done = work();
        AROUND.set(last);
        done
    }
}

/// Whether controls look as in the window that has the keyboard.
pub(crate) fn is_active(window: &Window) -> bool {
    window.is_window_active() && !Around::now().goes
}

/// An element that is drawn in such a sheet.
pub(crate) struct Within(pub Around, pub AnyElement);

impl Element for Within {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let id = self.0.within(|| self.1.request_layout(window, cx));
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.within(|| {
            self.1.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.within(|| self.1.paint(window, cx));
    }
}
