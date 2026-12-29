//! The look of the pointer over a window above that of the toolkit. The toolkit
//! tells AppKit of it for its own view only, and only when it is to be another
//! one, but AppKit goes back to the arrow where the pointer leaves a window for
//! another one.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{
    AnyThread as _, DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send,
};
use objc2_app_kit::{NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSView};
use objc2_foundation::NSRect;

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and the class has no
    // `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Retained<NSView>]
    #[name = "GpuiLaminaPointer"]
    struct Owner;

    impl Owner {
        #[unsafe(method(mouseEntered:))]
        fn entered(&self, _: &NSEvent) {
            self.choose_again();
        }

        #[unsafe(method(mouseExited:))]
        fn exited(&self, _: &NSEvent) {
            self.choose_again();
        }
    }
);

impl Owner {
    /// Lets AppKit ask the view of the toolkit again.
    fn choose_again(&self) {
        let view = self.ivars();
        if let Some(window) = view.window() {
            window.invalidateCursorRectsForView(view);
        }
    }
}

/// Keeps the look that the toolkit has chosen for `view` over another view, as
/// long as this is there.
pub(super) struct Pointer {
    over: Retained<NSView>,
    area: Retained<NSTrackingArea>,
    /// The area does not hold it.
    _owner: Retained<Owner>,
}

impl Pointer {
    pub fn new(over: Retained<NSView>, view: &Retained<NSView>, mtm: MainThreadMarker) -> Self {
        let this = Owner::alloc(mtm).set_ivars(view.clone());
        // SAFETY: the initializer of NSObject.
        let owner: Retained<Owner> = unsafe { msg_send![super(this), init] };
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveInActiveApp
            | NSTrackingAreaOptions::InVisibleRect;
        let object: &AnyObject = &owner;
        // SAFETY: the owner has the methods for these options, and stays as long
        // as the area is there.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                options,
                Some(object),
                None,
            )
        };
        over.addTrackingArea(&area);
        Self {
            over,
            area,
            _owner: owner,
        }
    }
}

impl Drop for Pointer {
    fn drop(&mut self) {
        self.over.removeTrackingArea(&self.area);
    }
}
