//! What a component can know of the sheet or the row that it is in.

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId,
    InteractiveElement, LayoutId, MouseButton, Pixels, Window,
};
use std::cell::Cell;

/// What there is to know of where an element is drawn.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Around {
    /// The system shows the sheet.
    pub is_native: bool,
    /// The sheet goes, and has no longer the keyboard.
    pub goes: bool,
    /// It lies on the accent colour, in a chosen row that has the keyboard.
    pub on_accent: bool,
    /// It is in a row that takes the presses which no control in it takes.
    pub in_row: bool,
}

thread_local! {
    static AROUND: Cell<Around> = const {
        Cell::new(Around {
            is_native: false,
            goes: false,
            on_accent: false,
            in_row: false,
        })
    };
}

impl Around {
    pub fn now() -> Self {
        AROUND.get()
    }

    /// In a row of a table, which can have the accent colour.
    pub fn row(on_accent: bool) -> Self {
        Self {
            on_accent,
            in_row: true,
            ..Self::now()
        }
    }

    /// Over a row, with a ground of its own.
    pub fn no_row() -> Self {
        Self {
            on_accent: false,
            in_row: false,
            ..Self::now()
        }
    }

    pub fn within<T>(self, work: impl FnOnce() -> T) -> T {
        /// Sets it back, also after a panic.
        struct Back(Around);
        impl Drop for Back {
            fn drop(&mut self) {
                AROUND.set(self.0);
            }
        }
        let _back = Back(AROUND.replace(self));
        work()
    }
}

/// Whether controls look as in the window that has the keyboard.
pub(crate) fn is_active(window: &Window) -> bool {
    window.is_window_active() && !Around::now().goes
}

/// Keeps a press on a control from the row of a table that it is in. Those with
/// a focus do that by themselves.
pub(crate) fn takes_press<E: InteractiveElement>(element: E) -> E {
    match Around::now().in_row {
        true => element.on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default()),
        false => element,
    }
}

/// An element that is drawn there.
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
