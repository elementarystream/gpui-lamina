//! What dims the toolbar while a sheet is open. AppKit lays its veil over the
//! toolbar, too, and that of the toolkit is under it.

use objc2::rc::Retained;
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::RefCell;

struct Look {
    color: Retained<NSColor>,
    /// The parts that stay as they are.
    holes: Vec<NSRect>,
}

define_class!(
    // SAFETY: the methods keep to what NSView expects of them, and the class
    // has no `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Look>]
    #[name = "GpuiLaminaVeil"]
    struct Cloth;

    impl Cloth {
        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            let look = self.ivars().borrow();
            let path = NSBezierPath::bezierPathWithRect(self.bounds());
            for hole in &look.holes {
                path.appendBezierPathWithRect(*hole);
            }
            path.setWindingRule(NSWindingRule::EvenOdd);
            look.color.setFill();
            path.fill();
        }

        /// Presses go to what is under it.
        #[unsafe(method_id(hitTest:))]
        fn hit(&self, _: NSPoint) -> Option<Retained<NSView>> {
            None
        }
    }
);

/// A veil that covers a view, and goes with this.
pub(super) struct Veil(Retained<Cloth>);

impl Veil {
    pub fn new(over: &NSView, color: Retained<NSColor>, mtm: MainThreadMarker) -> Self {
        let look = Look {
            color,
            holes: Vec::new(),
        };
        let this = Cloth::alloc(mtm).set_ivars(RefCell::new(look));
        // SAFETY: the initializer of NSView.
        let view: Retained<Cloth> = unsafe { msg_send![super(this), initWithFrame: over.bounds()] };
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        over.addSubview(&view);
        Self(view)
    }

    /// Whether it is over all that is in `view`.
    pub fn is_over(&self, view: &NSView) -> bool {
        view.subviews()
            .lastObject()
            .is_some_and(|it| *it == **self.0)
    }

    pub fn fade(&self, strength: f32) {
        self.0.setAlphaValue(strength.into());
    }

    pub fn dress(&self, color: Retained<NSColor>, holes: Vec<NSRect>) {
        let mut look = self.0.ivars().borrow_mut();
        if look.color != color || look.holes != holes {
            *look = Look { color, holes };
            self.0.setNeedsDisplay(true);
        }
    }
}

impl Drop for Veil {
    fn drop(&mut self) {
        self.0.removeFromSuperview();
    }
}
