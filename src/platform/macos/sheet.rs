//! Sheets of the system. The toolkit draws the contents on a surface of their
//! own, a window of which the sheet takes the picture in, so that it goes with
//! the sheet in all that the system does to that. What is left of the surface
//! lies over the sheet, not to be seen, and hands the pointer to the toolkit.
//! The window under the sheet keeps the keyboard, whose editor the fields in
//! the sheet are part of.

use super::alert::later;
use super::header::on_screen;
use super::menu::view_of;
use super::pointer::Pointer;
use crate::theme::palette;
use block2::RcBlock;
use gpui_kit::{
    App, AsyncWindowContext, Bounds, Pixels, SharedString, Size, Window, point, px, size,
};
use objc2::rc::{Retained, Weak as WeakObject};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization as _, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSAutoresizingMaskOptions, NSBackingStoreType, NSView, NSWindow,
    NSWindowDidBecomeKeyNotification, NSWindowDidChangeOcclusionStateNotification,
    NSWindowDidDeminiaturizeNotification, NSWindowDidEndSheetNotification,
    NSWindowDidResignKeyNotification, NSWindowOcclusionState, NSWindowOrderingMode,
    NSWindowStyleMask, NSWindowTitleVisibility, NSWindowWillBeginSheetNotification,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSPoint, NSRect, NSSize, NSString,
    NSTimer,
};
use objc2_quartz_core::{CALayer, kCAGravityResize, kCAGravityTopLeft};
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// What a sheet knows of itself.
struct Own {
    /// The view of the toolkit, under the sheet.
    view: Retained<NSView>,
    /// It is about to go, and looks as if it had lost the keyboard by then.
    goes: Cell<bool>,
}

define_class!(
    // SAFETY: the methods answer as NSWindow lets its subclasses do, and the
    // class has no `Drop`.
    #[unsafe(super(NSWindow))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Own]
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

        /// What is in the sheet is known to a screen reader as a dialog of the
        /// window under it, and this would be an empty one beside that.
        #[unsafe(method(isAccessibilityElement))]
        fn is_accessible(&self) -> bool {
            false
        }

        /// What a screen reader finds there is in that window, too. The view
        /// in which it is all known is around that of the toolkit.
        #[unsafe(method_id(accessibilityHitTest:))]
        fn element_at(&self, place: NSPoint) -> Option<Retained<AnyObject>> {
            self.known_at(place)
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
    fn known_at(&self, place: NSPoint) -> Option<Retained<AnyObject>> {
        let known = self.ivars().view.window()?.contentView()?;
        // SAFETY: NSView has the method, which returns an object or none.
        unsafe { msg_send![&known, accessibilityHitTest: place] }
    }

    /// Whether the window under it or a sheet of that has the keyboard, as one
    /// of AppKit would have it or be under the one that has.
    fn is_active(&self) -> bool {
        !self.ivars().goes.get() && self.sheetParent().is_some_and(has_keyboard)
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
    Ready,
    /// The system moves the sheet, and other work can go on meanwhile.
    Comes,
    Open,
    Over,
}

thread_local! {
    /// The sheets that are there or about to, in the order in which they came.
    static ALL: RefCell<Vec<Weak<Inner>>> = const { RefCell::new(Vec::new()) };
    /// What waits until no sheet is on its way.
    static WAITING: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
}

/// The sheets of the window with that view.
fn all_over(view: &NSView) -> Vec<Rc<Inner>> {
    let all = ALL.with_borrow(|all| all.iter().filter_map(Weak::upgrade).collect::<Vec<_>>());
    all.into_iter().filter(|it| *it.view == *view).collect()
}

/// Does `work` once no sheet of the window is on its way, which could come
/// above what `work` shows.
pub(super) fn after_sheets(view: Retained<NSView>, work: impl FnOnce() + 'static) {
    let comes = |it: &Rc<Inner>| matches!(it.step.get(), Step::New | Step::Ready | Step::Comes);
    match all_over(&view).iter().any(comes) {
        true => {
            let again = move || after_sheets(view, work);
            WAITING.with_borrow_mut(|all| all.push(Box::new(again)));
        }
        false => work(),
    }
}

type Then = Box<dyn FnOnce(&mut Window, &mut App)>;

struct Inner {
    cx: AsyncWindowContext,
    /// The view of the toolkit, under the sheet.
    view: Retained<NSView>,
    frame: Retained<Frame>,
    /// Shows the contents in the sheet.
    picture: Retained<NSView>,
    surface: RefCell<WeakObject<NSWindow>>,
    /// Keep the look of the pointer over the sheet and over the surface.
    _pointer: Pointer,
    pointer: RefCell<Option<Pointer>>,
    taken: RefCell<Option<Taken>>,
    size: Cell<NSSize>,
    /// Where the contents are in the view of the toolkit as of the last frame,
    /// how much of that this draws, and where it has the surface then.
    place: Cell<Bounds<Pixels>>,
    area: Cell<Bounds<Pixels>>,
    laid: Cell<Option<Bounds<Pixels>>>,
    /// Where the contents belong since then, while they are not there.
    moved: Cell<Option<(Bounds<Pixels>, Instant)>>,
    /// Whether another frame was waited for.
    has_waited: Cell<bool>,
    step: Cell<Step>,
    /// Whether the shadow is that of an active window.
    is_active: Cell<bool>,
    /// What to do once the contents are drawn as those of a sheet that goes.
    then: RefCell<Option<Then>>,
    observers: RefCell<Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>>,
}

/// The picture of the contents, in the sheet. It goes back to the surface when
/// this goes: the toolkit uses that for something else then.
struct Taken {
    contents: Retained<NSView>,
    layer: Retained<CALayer>,
    picture: Retained<NSView>,
}

impl Taken {
    fn new(surface: &NSWindow, picture: &Retained<NSView>) -> Option<Self> {
        let contents = surface.contentView()?;
        let layer = contents.layer()?;
        contents.setLayer(Some(&CALayer::new()));
        // While the sheet has its new size already, but the picture is that of
        // the frame before.
        // SAFETY: a constant of Core Animation.
        layer.setContentsGravity(unsafe { kCAGravityTopLeft });
        picture.setLayer(Some(&layer));
        Some(Self {
            contents,
            layer,
            picture: picture.clone(),
        })
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        self.picture.setLayer(Some(&CALayer::new()));
        // SAFETY: a constant of Core Animation.
        self.layer.setContentsGravity(unsafe { kCAGravityResize });
        self.contents.setLayer(Some(&self.layer));
        self.layer.setFrame(self.contents.bounds());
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
        let inner = self.0.clone();
        later(move || inner.finish());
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

fn top(it: NSRect) -> f64 {
    it.origin.y + it.size.height
}

impl Shown {
    /// None where the window is not one of the system, as in a test.
    pub fn new(window: &Window, cx: &App) -> Option<Self> {
        let view = view_of(window)?;
        view.window()?;
        let mtm = MainThreadMarker::new()?;
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::FullSizeContentView;
        let this = Frame::alloc(mtm).set_ivars(Own {
            view: view.clone(),
            goes: Cell::new(false),
        });
        // SAFETY: the initializer of NSWindow.
        let frame: Retained<Frame> = unsafe {
            msg_send![
                super(this),
                initWithContentRect: NSRect::new(NSPoint::ZERO, NSSize::new(100., 100.)),
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: true
            ]
        };
        // SAFETY: this owns the window, so it must not release itself.
        unsafe { frame.setReleasedWhenClosed(false) };
        frame.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        frame.setTitlebarAppearsTransparent(true);
        // An app with an open sheet could not quit otherwise.
        frame.setPreventsApplicationTerminationWhenModal(false);
        let picture = NSView::new(mtm);
        picture.setLayer(Some(&CALayer::new()));
        picture.setWantsLayer(true);
        // It stays at the upper left corner.
        picture.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        let contents = frame.contentView()?;
        contents.addSubview(&picture);
        let inner = Rc::new(Inner {
            cx: window.to_async(cx),
            _pointer: Pointer::new(contents, &view, mtm),
            pointer: RefCell::default(),
            view,
            frame,
            picture,
            surface: RefCell::default(),
            taken: RefCell::default(),
            size: Cell::new(NSSize::ZERO),
            place: Cell::default(),
            area: Cell::default(),
            laid: Cell::default(),
            moved: Cell::default(),
            has_waited: Cell::new(false),
            step: Cell::new(Step::New),
            is_active: Cell::new(false),
            then: RefCell::default(),
            observers: RefCell::default(),
        });
        inner.watch();
        ALL.with_borrow_mut(|all| {
            all.retain(|it| it.strong_count() > 0);
            all.push(Rc::downgrade(&inner));
        });
        Some(Self(inner))
    }

    /// Whether the contents are to be drawn. They are not on a surface that
    /// would show them before the sheet comes.
    pub fn is_ready(&self) -> bool {
        self.0.step.get() != Step::New
    }

    /// Whether there is another sheet above.
    pub fn is_covered(&self) -> bool {
        self.0.frame.attachedSheet().is_some()
    }

    /// Whether the system shows it. Another one can come only then.
    pub fn is_open(&self) -> bool {
        self.0.step.get() == Step::Open
    }

    pub fn is_over(&self) -> bool {
        self.0.step.get() == Step::Over
    }

    /// Gives it its name, and makes it as light or dark as the app, which can
    /// differ from the system.
    pub fn dress(&self, title: &SharedString, cx: &App) {
        let frame = &self.0.frame;
        if frame.title().to_string() != title.as_ref() {
            frame.setTitle(&NSString::from_str(title));
        }
        // SAFETY: both names are constants of AppKit.
        let name = match palette(cx).is_dark() {
            true => unsafe { NSAppearanceNameDarkAqua },
            false => unsafe { NSAppearanceNameAqua },
        };
        if frame.appearance().is_none_or(|it| &*it.name() != name) {
            frame.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
        }
    }

    /// Where the contents go, which are of this size: that in the view of the
    /// toolkit, which draws no more than what is in `area`.
    pub fn place(&self) -> impl Fn(Size<Pixels>, Bounds<Pixels>) -> Option<Bounds<Pixels>> + use<> {
        let inner = self.0.clone();
        move |size, area| inner.place(size, area)
    }

    /// The contents are about to be on their surface.
    pub fn painted(&self) -> impl Fn() + use<> {
        let (inner, is_ready) = (self.0.clone(), self.is_ready());
        let goes = inner.then.borrow().is_some();
        move || {
            inner.fit();
            let inner = Rc::downgrade(&inner);
            later(move || {
                if let Some(inner) = inner.upgrade() {
                    inner.settle(is_ready);
                    if goes {
                        inner.finish();
                    }
                }
            });
        }
    }

    /// Lets the sheet go once it is drawn so, and then does `then`.
    pub fn end(&self, then: impl FnOnce(&mut Window, &mut App) + 'static) {
        self.0.then.replace(Some(Box::new(then)));
        // A window that nobody sees is not drawn.
        let window = self.0.view.window();
        let is_seen = window.is_some_and(|it| {
            it.occlusionState()
                .contains(NSWindowOcclusionState::Visible)
        });
        let inner = self.0.clone();
        let finish = move || inner.finish();
        match is_seen {
            true => after(0.1, finish),
            false => later(finish),
        }
    }
}

/// Does `work` after so many seconds.
fn after(seconds: f64, work: impl FnOnce() + 'static) {
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move |_: NonNull<NSTimer>| {
        if let Some(work) = work.take() {
            work();
        }
    });
    // SAFETY: the timer runs on this thread, on which the block stays.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block) };
}

/// Where the toolkit has a surface for what is at `place`, of which it draws
/// what is in `area`: with some room round that, and where it was `last` as long
/// as that holds it.
fn surface(
    place: Bounds<Pixels>,
    area: Bounds<Pixels>,
    last: Option<Bounds<Pixels>>,
) -> Bounds<Pixels> {
    const ROOM: f32 = 16.;
    let drawn = place.intersect(&area);
    let needed = drawn.dilate(px(ROOM)).intersect(&area);
    let extent = |it: Bounds<Pixels>| f32::from(it.size.width) * f32::from(it.size.height);
    let fits = |it: Bounds<Pixels>| extent(it) <= 4. * extent(needed);
    match last {
        Some(last) if last.union(&drawn) == last && fits(last) => last,
        Some(last) => {
            let grown = last.union(&needed).intersect(&area);
            if fits(grown) { grown } else { needed }
        }
        None => needed,
    }
}

impl Inner {
    /// Follows what is above the sheet, where the keyboard goes, and whether
    /// the window under it is to be seen.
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
        let window = self.view.window();
        let below: Option<&AnyObject> = window.as_deref().map(|it| it.as_ref());
        // SAFETY: the names are constants of AppKit.
        let all = unsafe {
            vec![
                on(NSWindowWillBeginSheetNotification, own, Self::redraw_later),
                on(NSWindowDidEndSheetNotification, own, Self::redraw_later),
                on(NSWindowDidBecomeKeyNotification, None, Self::shade_later),
                on(NSWindowDidResignKeyNotification, None, Self::shade_later),
                // The toolkit puts the surface on its own window then, under
                // the sheet.
                on(
                    NSWindowDidDeminiaturizeNotification,
                    below,
                    Self::redraw_later,
                ),
                on(
                    NSWindowDidChangeOcclusionStateNotification,
                    below,
                    Self::redraw_later,
                ),
            ]
        };
        *self.observers.borrow_mut() = all;
    }

    /// One window loses the keyboard before another one gets it.
    fn shade_later(self: &Rc<Self>) {
        let inner = Rc::downgrade(self);
        later(move || {
            if let Some(inner) = inner.upgrade()
                && inner.step.get() == Step::Open
            {
                inner.shade();
            }
        });
    }

    /// Lets the system choose the shadow again if it is to be another one.
    fn shade(&self) {
        let is_active = self.frame.is_active();
        if self.is_active.replace(is_active) != is_active {
            self.frame.setHasShadow(false);
            self.frame.setHasShadow(true);
        }
    }

    /// The system can tell of a sheet while the toolkit is at work.
    fn redraw_later(self: &Rc<Self>) {
        let cx = self.cx.clone();
        later(move || {
            let _ = cx.clone().update(|window, _| window.refresh());
        });
    }

    fn place(self: &Rc<Self>, of: Size<Pixels>, area: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
        // One that this comes instead of still has the surface in this frame.
        if self.step.get() == Step::New && !self.has_waited.replace(true) {
            let has_others = all_over(&self.view).iter().any(|it| !Rc::ptr_eq(it, self));
            if has_others {
                self.redraw_later();
                return None;
            }
        }
        // A window has whole points.
        let whole = |it: Pixels| f64::from(f32::from(it).ceil());
        self.size
            .set(NSSize::new(whole(of.width), whole(of.height)));
        let (room, view) = (self.room()?, on_screen(&self.view)?);
        let mut place = Bounds {
            origin: point(
                px((room.origin.x - view.origin.x) as f32),
                px((top(view) - top(room)) as f32),
            ),
            size: size(px(room.size.width as f32), px(room.size.height as f32)),
        };
        // The system finds a place for the sheet where all of it shows. Its
        // contents have to be all there for that.
        if matches!(self.step.get(), Step::New | Step::Ready) {
            let most = area.bottom_right() - place.size.into();
            place.origin = place.origin.min(&most).max(&area.origin);
        }
        let place = self.held(place, area);
        self.place.set(place);
        self.area.set(area);
        Some(place)
    }

    /// Where the sheet is on the screen, or will be, with its size of now.
    fn room(&self) -> Option<NSRect> {
        let around = match self.step.get() {
            Step::New | Step::Ready => topmost(self.view.window()?).frame(),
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

    /// Where the toolkit has the surface that was at `last`.
    fn surface_from(&self, last: Option<Bounds<Pixels>>) -> Bounds<Pixels> {
        surface(self.place.get(), self.area.get(), last)
    }

    fn on_screen(&self, it: Bounds<Pixels>) -> Option<NSRect> {
        let view = on_screen(&self.view)?;
        let number = |it: Pixels| f64::from(f32::from(it));
        Some(NSRect::new(
            NSPoint::new(
                view.origin.x + number(it.left()),
                top(view) - number(it.bottom()),
            ),
            NSSize::new(number(it.size.width), number(it.size.height)),
        ))
    }

    /// The surface that the toolkit made for the contents.
    fn find(&self) -> Option<Retained<NSWindow>> {
        let (room, window) = (
            self.on_screen(self.place.get().intersect(&self.area.get()))?,
            self.view.window()?,
        );
        let holds = |it: NSRect| {
            it.origin.x <= room.origin.x + 1.
                && it.origin.y <= room.origin.y + 1.
                && it.origin.x + it.size.width >= room.origin.x + room.size.width - 1.
                && top(it) >= top(room) - 1.
        };
        let area = |it: &Retained<NSWindow>| it.frame().size.width * it.frame().size.height;
        let all = window.childWindows()?;
        let is_it = |it: &Retained<NSWindow>| {
            it.class().name() == c"GPUIBeyondWindowPanel" && it.isVisible() && holds(it.frame())
        };
        let found = all.iter().filter(is_it);
        found.min_by(|a, b| area(a).total_cmp(&area(b)))
    }

    /// Finds the surface, and hides it until the sheet has the picture: that
    /// has to be on the screen once.
    fn conceal(&self) -> bool {
        let last = self.surface.borrow().load();
        // After another sheet took this one along, it still has its own.
        let own = last.filter(|it| {
            let parent = it.parentWindow();
            parent.is_some_and(|it| *it == **self.frame)
        });
        let Some(surface) = self.find().or(own) else {
            return false;
        };
        surface.setAlphaValue(0.);
        self.taken.take();
        // The area goes before another one comes.
        self.pointer.take();
        if let Some(contents) = surface.contentView() {
            let pointer = Pointer::new(contents, &self.view, self.frame.mtm());
            self.pointer.replace(Some(pointer));
        }
        self.surface.replace(WeakObject::from_retained(&surface));
        true
    }

    /// Takes the picture of the contents in.
    fn take(&self, surface: &NSWindow) {
        if self.taken.borrow().is_none() {
            self.taken.replace(Taken::new(surface, &self.picture));
        }
        surface.setAlphaValue(1.);
    }

    fn settle(self: &Rc<Self>, is_drawn: bool) {
        match self.step.get() {
            Step::New => {
                if self.conceal() {
                    self.step.set(Step::Ready);
                }
                self.redraw();
            }
            Step::Ready if is_drawn => self.begin(),
            Step::Open => self.follow(),
            _ => {}
        }
    }

    /// Gives the sheet the size of its contents, and those their place in it.
    fn fit(&self) {
        if self.step.get() == Step::Open
            && let Some(room) = self.room()
            && self.frame.frame().size != room.size
        {
            self.frame.setFrame_display(room, false);
        }
        let laid = self.surface_from(self.laid.get());
        self.laid.set(Some(laid));
        self.lay_out(laid);
    }

    /// Puts the picture where the contents in it are at the place of the sheet.
    fn lay_out(&self, laid: Bounds<Pixels>) {
        let number = |it: Pixels| f64::from(f32::from(it));
        let from = laid.origin - self.place.get().origin;
        let size = NSSize::new(number(laid.size.width), number(laid.size.height));
        let y = self.size.get().height - number(from.y) - size.height;
        let frame = NSRect::new(NSPoint::new(number(from.x), y), size);
        if self.picture.frame() != frame {
            self.picture.setFrame(frame);
        }
    }

    fn begin(self: &Rc<Self>) {
        let surface = self.surface.borrow().load();
        let (Some(surface), Some(room), Some(window)) = (surface, self.room(), self.view.window())
        else {
            return;
        };
        self.step.set(Step::Comes);
        self.frame.setFrame_display(room, false);
        if let Some(laid) = self.laid.get() {
            self.lay_out(laid);
        }
        self.take(&surface);
        self.carry(&surface);
        // It is back once the sheet is in its place.
        self.is_active.set(has_keyboard(window.clone()));
        topmost(window).beginSheet_completionHandler(&self.frame, None);
        if self.step.get() == Step::Comes {
            self.step.set(Step::Open);
            self.shade();
        }
        Self::go_on();
        self.redraw();
    }

    /// Lets what waited for a sheet look again.
    fn go_on() {
        for work in WAITING.take() {
            later(work);
        }
    }

    /// Lays the surface over the sheet. The toolkit attaches it to its own
    /// window again after that was hidden.
    fn carry(&self, surface: &NSWindow) {
        let parent = surface.parentWindow();
        if parent.as_ref().is_some_and(|it| **it == **self.frame) {
            return;
        }
        if let Some(parent) = parent {
            parent.removeChildWindow(surface);
        }
        surface.orderOut(None);
        // SAFETY: neither window is a child of the other now.
        unsafe {
            self.frame
                .addChildWindow_ordered(surface, NSWindowOrderingMode::Above);
        }
    }

    /// Sees to it that the sheet and the surface are where they are to be once
    /// the toolkit has drawn.
    fn follow(self: &Rc<Self>) {
        let Some(surface) = self.surface.borrow().load() else {
            return;
        };
        self.carry(&surface);
        // While the window gets another size, all goes along with the sheet.
        if self.moved.get().is_some() {
            return;
        }
        let is = surface.frame();
        let mut all = [self.laid.get(), Some(self.surface_from(None))].into_iter();
        let laid = all.find_map(|it| {
            let there = self.on_screen(it?)?;
            let is_so = (there.size.width - is.size.width).abs() < 0.5
                && (there.size.height - is.size.height).abs() < 0.5;
            is_so.then_some((it?, there))
        });
        let Some((laid, there)) = laid else {
            // Something in the contents reaches beyond the sheet, which would
            // cut it off: the surface shows them from now on.
            self.taken.take();
            self.laid.set(None);
            return;
        };
        self.laid.set(Some(laid));
        self.take(&surface);
        self.lay_out(laid);
        // It goes along with the sheet, but the toolkit has it where it was.
        if is != there {
            surface.setFrame_display(there, false);
        }
    }

    /// The place to draw the contents at when they are to be at `to`. The
    /// system moves the sheet in the middle of its window while that gets
    /// another size. What the toolkit draws would be there before or after it,
    /// so it leaves the contents where they are until that is over.
    fn held(self: &Rc<Self>, to: Bounds<Pixels>, area: Bounds<Pixels>) -> Bounds<Pixels> {
        const REST: Duration = Duration::from_millis(150);
        let last = self.place.get();
        let is_whole = last.intersect(&area) == last;
        if self.step.get() != Step::Open || last.size != to.size || last == to || !is_whole {
            self.moved.set(None);
            return to;
        }
        let now = Instant::now();
        let since = match self.moved.get() {
            Some((at, since)) if at == to => since,
            _ => {
                let inner = self.clone();
                after(REST.as_secs_f64() + 0.01, move || inner.redraw());
                now
            }
        };
        if now - since >= REST {
            self.moved.set(None);
            return to;
        }
        self.moved.set(Some((to, since)));
        last
    }

    /// The sheet goes, and does what is to come then.
    fn finish(self: &Rc<Self>) {
        let was_there = self.step.get() != Step::Over;
        if was_there {
            self.end();
        }
        let then = self.then.take();
        if !was_there && then.is_none() {
            return;
        }
        // The window can be gone.
        let _ = self.cx.clone().update(|window, cx| {
            if let Some(then) = then {
                then(window, cx);
            }
            window.refresh();
        });
    }

    fn end(self: &Rc<Self>) {
        let step = self.step.replace(Step::Over);
        let surface = self.surface.take().load();
        // The toolkit may show something else on the surface by now.
        let is_ours = surface.as_ref().is_some_and(|it| {
            let parent = it.parentWindow();
            parent.is_none_or(|it| *it == **self.frame)
        });
        match &surface {
            Some(surface) if is_ours => self.take(surface),
            Some(surface) => {
                self.taken.take();
                surface.setAlphaValue(1.);
            }
            None => {}
        }
        if matches!(step, Step::Comes | Step::Open) {
            // From the uppermost on. The window would go with them otherwise.
            while let Some(above) = self.frame.attachedSheet() {
                let last = topmost(above);
                let Some(parent) = last.sheetParent() else {
                    break;
                };
                parent.endSheet(&last);
                if parent.attachedSheet().is_some() {
                    break;
                }
                for sheet in all_over(&self.view) {
                    if **sheet.frame == *last && sheet.step.get() == Step::Open {
                        // It comes again if it is still to be there.
                        sheet.step.set(Step::New);
                    }
                }
            }
            self.frame.ivars().goes.set(true);
            self.shade();
            if let Some(parent) = self.frame.sheetParent() {
                parent.endSheet(&self.frame);
            }
            self.frame.orderOut(None);
        }
        self.taken.take();
        if let Some(surface) = surface.filter(|_| is_ours) {
            self.frame.removeChildWindow(&surface);
        }
        Self::go_on();
    }

    fn redraw(&self) {
        let _ = self.cx.clone().update(|window, _| window.refresh());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surface_has_room_round_the_contents_and_only_grows() {
        let at = |x: f32, y: f32, width: f32, height: f32| {
            Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
        };
        let area = at(-100., -50., 1000., 700.);
        let first = surface(at(100., 100., 400., 200.), area, None);
        assert_eq!(first, at(84., 84., 432., 232.));
        // As long as they fit it stays.
        let moved = at(110., 90., 400., 200.);
        assert_eq!(surface(moved, area, Some(first)), first);
        let taller = surface(at(100., 80., 400., 240.), area, Some(first));
        assert_eq!(taller, at(84., 64., 432., 272.));
        // No more than what the screen has room for, or than four times that.
        let low = surface(at(100., 500., 400., 200.), area, None);
        assert_eq!(low, at(84., 484., 432., 166.));
        let far = at(-100., -50., 1000., 700.);
        let small = surface(at(100., 100., 100., 100.), area, Some(far));
        assert_eq!(small, at(84., 84., 132., 132.));
    }
}
