//! Sheets of the system. Its window has nothing in it: the toolkit draws the
//! contents on a surface of their own, which is a child of that window and so
//! comes with it. The window under the sheet keeps the keyboard, whose editor
//! the fields in the sheet are part of.

use super::alert::later;
use super::header::on_screen;
use super::menu::view_of;
use crate::theme::palette;
use block2::RcBlock;
use gpui_kit::{App, AsyncWindowContext, Pixels, Point, SharedString, Size, Window, point, px};
use objc2::rc::{Retained, Weak as WeakObject};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization as _, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBackingStoreType, NSView, NSWindow, NSWindowDidBecomeKeyNotification,
    NSWindowDidEndSheetNotification, NSWindowDidResignKeyNotification, NSWindowOrderingMode,
    NSWindowStyleMask, NSWindowTitleVisibility, NSWindowWillBeginSheetNotification,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSPoint, NSRect, NSSize, NSString,
};
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;

define_class!(
    // SAFETY: the methods answer as NSWindow lets its subclasses do, and the
    // class has no `Drop`.
    #[unsafe(super(NSWindow))]
    #[thread_kind = MainThreadOnly]
    #[name = "GpuiLaminaSheet"]
    struct Frame;

    impl Frame {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            false
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }

        /// By this AppKit chooses the shadow, which is smaller for a window
        /// without the keyboard. It has no public name; without it the shadow
        /// would always be the smaller one.
        #[unsafe(method(_hasActiveAppearanceIgnoringKeyFocus))]
        fn looks_active(&self) -> bool {
            self.is_active()
        }
    }
);

impl Frame {
    /// Whether the window under it or a sheet of that has the keyboard, as one
    /// of AppKit would have it or be under the one that has.
    fn is_active(&self) -> bool {
        self.sheetParent().is_some_and(has_keyboard)
    }
}

/// Whether the window, one that it is a sheet of, or one of its sheets has the
/// keyboard.
fn has_keyboard(window: Retained<NSWindow>) -> bool {
    let mut lowest = window;
    while let Some(parent) = lowest.sheetParent() {
        lowest = parent;
    }
    let mut all = std::iter::successors(Some(lowest), |it| it.attachedSheet());
    all.any(|it| it.isKeyWindow())
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    /// The contents have no surface yet.
    New,
    /// The surface is there, but not to be seen.
    Hidden,
    /// The system moves the sheet, and other work can go on meanwhile.
    Comes,
    Open,
    Over,
}

struct Inner {
    cx: AsyncWindowContext,
    /// The view of the toolkit, under the sheet.
    view: Retained<NSView>,
    frame: Retained<Frame>,
    surface: RefCell<WeakObject<NSWindow>>,
    size: Cell<NSSize>,
    step: Cell<Step>,
    /// Whether the shadow is that of an active window.
    is_active: Cell<bool>,
    /// What is taken from the surface while there is another sheet above.
    taken: RefCell<Option<Taken>>,
    observers: RefCell<Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>>,
}

/// The view with the contents, in the window of the sheet. What the system does
/// to that then happens to the contents, too: it does not reach a child of the
/// window. They go back to their surface when this goes.
struct Taken {
    contents: Retained<NSView>,
    surface: Retained<NSWindow>,
}

impl Taken {
    fn new(surface: Retained<NSWindow>, frame: &NSWindow) -> Option<Self> {
        let contents = surface.contentView()?;
        let place = frame.convertRectFromScreen(surface.frame());
        surface.setContentView(Some(&empty(place.size, surface.mtm())));
        frame.contentView()?.addSubview(&contents);
        contents.setFrame(place);
        Some(Self { contents, surface })
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        self.contents.removeFromSuperview();
        self.surface.setContentView(Some(&self.contents));
    }
}

/// A sheet that is open, or about to. It closes when this goes.
pub(crate) struct Shown(Rc<Inner>);

impl Drop for Inner {
    fn drop(&mut self) {
        let center = NSNotificationCenter::defaultCenter();
        for observer in self.observers.take() {
            // SAFETY: the center gave it out.
            unsafe { center.removeObserver(observer.as_ref()) };
        }
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.end(|_, _| {});
    }
}

/// The sheet of the window that is above the others, or the window.
pub(super) fn topmost(window: Retained<NSWindow>) -> Retained<NSWindow> {
    let mut top = window;
    while let Some(sheet) = top.attachedSheet() {
        top = sheet;
    }
    top
}

fn empty(size: NSSize, mtm: MainThreadMarker) -> Retained<NSView> {
    NSView::initWithFrame(NSView::alloc(mtm), NSRect::new(NSPoint::ZERO, size))
}

impl Shown {
    /// None where the window is not one of the system, as in a test.
    pub fn new(title: &SharedString, window: &Window, cx: &App) -> Option<Self> {
        let view = view_of(window)?;
        view.window()?;
        let mtm = MainThreadMarker::new()?;
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::FullSizeContentView;
        // SAFETY: the initializer of NSWindow, whose class has no fields.
        let frame: Retained<Frame> = unsafe {
            msg_send![
                Frame::alloc(mtm),
                initWithContentRect: NSRect::new(NSPoint::ZERO, NSSize::new(100., 100.)),
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: true
            ]
        };
        // SAFETY: this owns the window, so it must not release itself.
        unsafe { frame.setReleasedWhenClosed(false) };
        frame.setTitle(&NSString::from_str(title));
        frame.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        frame.setTitlebarAppearsTransparent(true);
        // An app with an open sheet could not quit otherwise.
        frame.setPreventsApplicationTerminationWhenModal(false);
        let inner = Rc::new(Inner {
            cx: window.to_async(cx),
            view,
            frame,
            surface: RefCell::default(),
            size: Cell::new(NSSize::ZERO),
            step: Cell::new(Step::New),
            is_active: Cell::new(false),
            taken: RefCell::default(),
            observers: RefCell::default(),
        });
        inner.watch();
        Some(Self(inner))
    }

    /// Whether the contents are to be drawn. They are not on a surface that
    /// would show them before the sheet comes.
    pub fn is_ready(&self) -> bool {
        self.0.step.get() != Step::New
    }

    /// Whether there is another sheet above.
    pub fn is_covered(&self) -> bool {
        self.0.taken.borrow().is_some()
    }

    /// Whether the system shows it. Another one can come only then.
    pub fn is_open(&self) -> bool {
        self.0.step.get() == Step::Open
    }

    pub fn is_over(&self) -> bool {
        self.0.step.get() == Step::Over
    }

    /// As light or dark as the app, which can differ from the system.
    pub fn dress(&self, cx: &App) {
        // SAFETY: both names are constants of AppKit.
        let name = match palette(cx).is_dark() {
            true => unsafe { NSAppearanceNameDarkAqua },
            false => unsafe { NSAppearanceNameAqua },
        };
        let is_so = self
            .0
            .frame
            .appearance()
            .is_some_and(|it| &*it.name() == name);
        if !is_so {
            self.0
                .frame
                .setAppearance(NSAppearance::appearanceNamed(name).as_deref());
        }
    }

    /// Where the contents go, which are of this size: that in the view of the
    /// toolkit.
    pub fn place(&self) -> impl Fn(Size<Pixels>) -> Option<Point<Pixels>> + use<> {
        let inner = self.0.clone();
        move |size| {
            // A window has whole points.
            let whole = |it: Pixels| f64::from(f32::from(it).ceil());
            let size = NSSize::new(whole(size.width), whole(size.height));
            inner.size.set(size);
            let (room, view) = (inner.room()?, on_screen(&inner.view)?);
            let top = |it: NSRect| it.origin.y + it.size.height;
            Some(point(
                px((room.origin.x - view.origin.x) as f32),
                px((top(view) - top(room)) as f32),
            ))
        }
    }

    /// The contents are about to be on their surface.
    pub fn painted(&self) -> impl Fn() + use<> {
        let (inner, is_ready) = (self.0.clone(), self.is_ready());
        move || {
            let inner = Rc::downgrade(&inner);
            later(move || {
                if let Some(inner) = inner.upgrade() {
                    inner.settle(is_ready);
                }
            });
        }
    }

    /// Lets the sheet go, and then does `then`.
    pub fn end(&self, then: impl FnOnce(&mut Window, &mut App) + 'static) {
        let inner = self.0.clone();
        let end = move || {
            inner.end();
            // The window can be gone.
            let _ = inner.cx.clone().update(|window, cx| {
                then(window, cx);
                window.refresh();
            });
        };
        let frame = self.0.frame.clone();
        // One above that goes too does so first.
        later(move || match frame.attachedSheet() {
            Some(_) => later(end),
            None => end(),
        });
    }
}

impl Inner {
    /// Follows what is above the sheet, and where the keyboard goes.
    fn watch(self: &Rc<Self>) {
        let center = NSNotificationCenter::defaultCenter();
        let on = |name: &NSNotificationName, of: Option<&AnyObject>, act: fn(&Rc<Self>)| {
            let inner = Rc::downgrade(self);
            let block = RcBlock::new(move |_: NonNull<NSNotification>| {
                if let Some(inner) = inner.upgrade() {
                    act(&inner);
                }
            });
            // SAFETY: AppKit tells of its windows on this thread, on which the
            // block stays.
            unsafe {
                center.addObserverForName_object_queue_usingBlock(Some(name), of, None, &block)
            }
        };
        let own: Option<&AnyObject> = Some(&self.frame);
        // SAFETY: the names are constants of AppKit.
        let all = unsafe {
            vec![
                on(NSWindowWillBeginSheetNotification, own, |it| it.cover()),
                on(NSWindowDidEndSheetNotification, own, |it| it.uncover()),
                on(NSWindowDidBecomeKeyNotification, None, Self::shade_later),
                on(NSWindowDidResignKeyNotification, None, Self::shade_later),
            ]
        };
        *self.observers.borrow_mut() = all;
    }

    /// One window loses the keyboard before another one gets it.
    fn shade_later(self: &Rc<Self>) {
        let inner = Rc::downgrade(self);
        later(move || {
            if let Some(inner) = inner.upgrade() {
                inner.shade();
            }
        });
    }

    /// Lets the system choose the shadow again if it is to be another one.
    fn shade(&self) {
        let is_active = self.frame.is_active();
        if self.step.get() == Step::Open && self.is_active.replace(is_active) != is_active {
            self.frame.setHasShadow(false);
            self.frame.setHasShadow(true);
        }
    }

    fn cover(&self) {
        let surface = self.surface.borrow().load();
        if self.step.get() == Step::Open && self.taken.borrow().is_none() {
            let taken = surface.and_then(|it| Taken::new(it, &self.frame));
            self.taken.replace(taken);
            self.redraw_later();
        }
    }

    fn uncover(&self) {
        self.taken.take();
        self.redraw_later();
    }

    /// The system can tell of a sheet while the toolkit is at work.
    fn redraw_later(&self) {
        let cx = self.cx.clone();
        later(move || {
            let _ = cx.clone().update(|window, _| window.refresh());
        });
    }

    /// Where the sheet is on the screen, or will be, with its size of now.
    fn room(&self) -> Option<NSRect> {
        let around = match self.step.get() {
            Step::New | Step::Hidden => topmost(self.view.window()?).frame(),
            Step::Comes | Step::Open => self.frame.frame(),
            Step::Over => return None,
        };
        let size = self.size.get();
        let middle = |from: f64, room: f64, own: f64| (from + (room - own) / 2.).round();
        Some(NSRect::new(
            NSPoint::new(
                middle(around.origin.x, around.size.width, size.width),
                middle(around.origin.y, around.size.height, size.height),
            ),
            size,
        ))
    }

    /// The surface that the toolkit made for the contents.
    fn find(&self) -> Option<Retained<NSWindow>> {
        let (room, window) = (self.room()?, self.view.window()?);
        let holds = |it: NSRect| {
            it.origin.x <= room.origin.x + 1.
                && it.origin.y <= room.origin.y + 1.
                && it.origin.x + it.size.width >= room.origin.x + room.size.width - 1.
                && it.origin.y + it.size.height >= room.origin.y + room.size.height - 1.
        };
        let all = window.childWindows()?;
        let is_it = |it: &Retained<NSWindow>| {
            it.class().name() == c"GPUIBeyondWindowPanel" && it.isVisible() && holds(it.frame())
        };
        all.iter().filter(is_it).last()
    }

    fn settle(&self, is_drawn: bool) {
        match self.step.get() {
            Step::New => {
                if let Some(surface) = self.find() {
                    surface.setAlphaValue(0.);
                    self.surface.replace(WeakObject::from_retained(&surface));
                    self.step.set(Step::Hidden);
                }
                self.redraw();
            }
            Step::Hidden if is_drawn => self.begin(),
            // The sheet below went, and took this one with it.
            Step::Open if self.frame.sheetParent().is_none() => {
                if let Some(surface) = self.surface.borrow().load() {
                    surface.setAlphaValue(0.);
                }
                self.step.set(Step::Hidden);
                self.redraw();
            }
            Step::Open => self.follow(),
            _ => {}
        }
    }

    fn begin(&self) {
        let surface = self.surface.borrow().load();
        let (Some(surface), Some(room), Some(window)) = (surface, self.room(), self.view.window())
        else {
            return;
        };
        self.step.set(Step::Comes);
        self.frame.setFrame_display(room, false);
        if let Some(parent) = surface.parentWindow() {
            parent.removeChildWindow(&surface);
        }
        surface.orderOut(None);
        // SAFETY: neither window is a child of the other now.
        unsafe {
            self.frame
                .addChildWindow_ordered(&surface, NSWindowOrderingMode::Above);
        }
        surface.setAlphaValue(1.);
        // It is back once the sheet is in its place.
        self.is_active.set(has_keyboard(window.clone()));
        topmost(window).beginSheet_completionHandler(&self.frame, None);
        if self.step.get() == Step::Comes {
            self.step.set(Step::Open);
            self.shade();
        }
        self.redraw();
    }

    /// Gives the sheet the size of its contents. The toolkit attaches the
    /// surface to its own window again after that was hidden.
    fn follow(&self) {
        let Some(room) = self.room() else {
            return;
        };
        // The system may have put it elsewhere, as below the menu bar.
        if self.frame.frame().size != room.size {
            self.frame.setFrame_display(room, true);
            self.redraw();
        }
        let Some(surface) = self.surface.borrow().load() else {
            return;
        };
        if let Some(taken) = &*self.taken.borrow() {
            let place = self.frame.convertRectFromScreen(surface.frame());
            taken.contents.setFrame(place);
        }
        let parent = surface.parentWindow();
        let is_ours = parent.as_ref().is_some_and(|it| **it == **self.frame);
        if let Some(parent) = parent.filter(|_| !is_ours) {
            parent.removeChildWindow(&surface);
            // SAFETY: neither window is a child of the other now.
            unsafe {
                self.frame
                    .addChildWindow_ordered(&surface, NSWindowOrderingMode::Above);
            }
        }
    }

    fn end(&self) {
        let step = self.step.replace(Step::Over);
        let surface = self.surface.take().load();
        self.taken.take();
        if let Some(surface) = &surface {
            surface.setAlphaValue(1.);
        }
        if matches!(step, Step::New | Step::Hidden | Step::Over) {
            return;
        }
        // A child of the sheet is gone as soon as that begins to go, so the
        // sheet takes the contents in. The toolkit may show something else on
        // the surface by now.
        let ours = surface.filter(|it| {
            let parent = it.parentWindow();
            parent.is_none_or(|it| *it == **self.frame)
        });
        let taken = ours.and_then(|it| Taken::new(it, &self.frame));
        if let Some(above) = self.frame.attachedSheet() {
            self.frame.endSheet(&above);
        }
        if let Some(parent) = self.frame.sheetParent() {
            parent.endSheet(&self.frame);
        }
        self.frame.orderOut(None);
        if let Some(taken) = taken {
            self.frame.removeChildWindow(&taken.surface);
        }
    }

    fn redraw(&self) {
        let _ = self.cx.clone().update(|window, _| window.refresh());
    }
}
