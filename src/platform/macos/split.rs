//! The sidebar as a panel of glass, from macOS 26 on: a split view under the
//! view of the toolkit, which is clear there. It has no contents of its own.
//!
//! As the header, it changes only on a later turn of the main loop.

use super::menu;
use crate::header::Act;
use crate::split::{Place, Wanted};
use crate::theme;
use gpui_kit::{App, AsyncWindowContext, Hsla, Window};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// After this the sidebar is in its place for sure. The system needs 0.25
/// seconds.
const MOVES: Duration = Duration::from_millis(400);

/// The least width of the sidebar. The toolbar keeps that much for the buttons
/// of the window and that of the sidebar, also without this. With less it puts
/// that button away.
const LEAST: f64 = 140.;
/// The system warns of what is far more.
const MOST: f64 = 5000.;

define_class!(
    // SAFETY: the method keeps to what NSView expects of it, and the class has
    // no `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Retained<NSColor>>]
    #[name = "GpuiLaminaGround"]
    /// The ground of the contents. The toolkit cannot paint it: the shadow of
    /// the panel falls on it.
    struct Ground;

    impl Ground {
        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            self.ivars().borrow().setFill();
            NSBezierPath::fillRect(self.bounds());
        }
    }
);

define_class!(
    // SAFETY: the method keeps to what NSSplitViewController expects of it, and
    // the class has no `Drop`.
    #[unsafe(super(NSSplitViewController))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Weak<Inner>]
    #[name = "GpuiLaminaSplit"]
    struct Controller;

    impl Controller {
        /// The button of the toolbar and an entry of a menu ask for this. The
        /// app decides.
        #[unsafe(method(toggleSidebar:))]
        fn toggle(&self, _: Option<&AnyObject>) {
            if let Some(inner) = self.ivars().upgrade() {
                inner.turn();
            }
        }
    }
);

impl Controller {
    fn new(inner: Weak<Inner>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(inner);
        // SAFETY: the initializer of NSObject.
        unsafe { msg_send![super(this), init] }
    }

    /// Hides the sidebar, or shows it, as the system does.
    fn slide(&self) {
        // SAFETY: the method takes any sender, also none.
        unsafe { msg_send![super(self), toggleSidebar: None::<&AnyObject>] }
    }
}

impl Ground {
    fn new(color: Retained<NSColor>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RefCell::new(color));
        // SAFETY: the initializer of NSView.
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }
}

/// What is under the view of the toolkit.
struct Built {
    controller: Retained<Controller>,
    item: Retained<NSSplitViewItem>,
    sidebar: Retained<NSView>,
    ground: Retained<Ground>,
    /// The ground round the panel.
    back: Retained<NSVisualEffectView>,
    color: Cell<Hsla>,
}

impl Built {
    fn new(inner: &Rc<Inner>, color: Hsla) -> Option<Self> {
        let (view, mtm) = (&inner.view, inner.mtm);
        // SAFETY: a view is in the window longer than this call.
        let content = unsafe { view.superview() }?;
        let all = NSAutoresizingMaskOptions::ViewWidthSizable
            | NSAutoresizingMaskOptions::ViewHeightSizable;
        let controller = Controller::new(Rc::downgrade(inner), mtm);
        let part = |view: &NSView| {
            let part = NSViewController::new(mtm);
            part.setView(view);
            part
        };
        let sidebar = NSView::new(mtm);
        let item = NSSplitViewItem::sidebarWithViewController(&part(&sidebar));
        // The app says how wide it is, and when it goes.
        item.setMaximumThickness(MOST);
        item.setCanCollapse(true);
        item.setCanCollapseFromWindowResize(false);
        controller.setMinimumThicknessForInlineSidebars(0.);
        let ground = Ground::new(super::color(color), mtm);
        let main = NSSplitViewItem::splitViewItemWithViewController(&part(&ground));
        main.setMinimumThickness(1.);
        controller.addSplitViewItem(&item);
        controller.addSplitViewItem(&main);
        let back = NSVisualEffectView::new(mtm);
        back.setMaterial(NSVisualEffectMaterial::WindowBackground);
        let split = controller.view();
        // A screen reader has the parts that the toolkit tells of.
        controller.splitView().setAccessibilityElement(false);
        // SAFETY: an empty list has nothing of another kind.
        unsafe {
            controller
                .splitView()
                .setAccessibilityChildren(Some(&NSArray::new()));
        }
        let below = NSWindowOrderingMode::Below;
        for part in [&*split, &back] {
            part.setFrame(content.bounds());
            part.setAutoresizingMask(all);
            content.addSubview_positioned_relativeTo(part, below, None);
        }
        Some(Self {
            controller,
            item,
            sidebar,
            ground,
            back,
            color: Cell::new(color),
        })
    }

    fn place(&self) -> Place {
        let of = |it: &NSView| it.convertRect_toView(it.bounds(), None);
        let (sidebar, content) = (of(&self.sidebar), of(&self.ground));
        Place {
            sidebar: sidebar.origin.x as f32,
            width: sidebar.size.width as f32,
            content: content.origin.x as f32,
        }
    }

    fn dress(&self, color: Hsla) {
        if self.color.replace(color) != color {
            self.ground.ivars().replace(super::color(color));
            self.ground.setNeedsDisplay(true);
        }
    }
}

struct Inner {
    cx: AsyncWindowContext,
    view: Retained<NSView>,
    mtm: MainThreadMarker,
    wanted: Cell<Option<Wanted>>,
    /// What the button of the sidebar does.
    act: RefCell<Option<Act>>,
    built: RefCell<Option<Built>>,
    is_waiting: Cell<bool>,
    /// Since when the sidebar goes or comes.
    moves: Cell<Option<Instant>>,
    /// Where the parts are, if that is not where the app wants them.
    off: Cell<Option<Place>>,
}

/// The sidebar of one window.
#[derive(Clone)]
pub(crate) struct Pane(Rc<Inner>);

impl Pane {
    /// Nothing of the window changes before [`Self::show`].
    pub fn new(window: &Window, cx: &App) -> Option<Self> {
        Some(Self(Rc::new(Inner {
            cx: window.to_async(cx),
            view: menu::view_of(window)?,
            mtm: MainThreadMarker::new()?,
            wanted: Cell::default(),
            act: RefCell::default(),
            built: RefCell::default(),
            is_waiting: Cell::default(),
            moves: Cell::default(),
            off: Cell::default(),
        })))
    }

    /// Makes the sidebar `wanted`. Returns where the parts are if they are
    /// elsewhere, as on their way.
    pub fn show(&self, wanted: Wanted, act: Option<Act>) -> Option<Place> {
        let inner = &self.0;
        inner.act.replace(act);
        let is_new = inner.wanted.replace(Some(wanted)) != Some(wanted);
        let is_there = inner.moves.get().is_some_and(|it| it.elapsed() > MOVES);
        if is_there {
            inner.moves.take();
        }
        if is_new || is_there {
            inner.sync_later();
        }
        match (&*inner.built.borrow(), self.moves()) {
            (Some(built), true) => Some(built.place()),
            _ => inner.off.get(),
        }
    }

    /// Whether the system draws the grounds by now.
    pub fn is_ready(&self) -> bool {
        self.0.built.borrow().is_some()
    }

    /// Whether the sidebar is on its way.
    pub fn moves(&self) -> bool {
        self.0.moves.get().is_some()
    }

    /// What the toolbar keeps in line with.
    pub(super) fn split_view(&self) -> Option<Retained<NSSplitView>> {
        self.0.build();
        let built = self.0.built.borrow();
        built.as_ref().map(|it| it.controller.splitView())
    }
}

impl Inner {
    fn sync_later(self: &Rc<Self>) {
        if self.is_waiting.replace(true) {
            return;
        }
        let inner = Rc::downgrade(self);
        self.cx
            .spawn(async move |_| {
                if let Some(inner) = inner.upgrade() {
                    inner.is_waiting.set(false);
                    inner.sync();
                }
            })
            .detach();
    }

    /// Not while the toolkit is at work.
    fn build(self: &Rc<Self>) {
        let Some(wanted) = self.wanted.get() else {
            return;
        };
        if self.built.borrow().is_some() {
            return;
        }
        let Some(built) = Built::new(self, wanted.ground) else {
            return;
        };
        built
            .item
            .setMinimumThickness(f64::from(wanted.least).max(LEAST));
        built.controller.view().layoutSubtreeIfNeeded();
        built.set_width(wanted.width);
        built.item.setCollapsed(wanted.shut);
        self.built.replace(Some(built));
        let _ = self.cx.clone().update(|window, cx| {
            theme::see_through(window, cx);
            window.refresh();
        });
    }

    /// The button is pressed.
    fn turn(&self) {
        let act = self.act.borrow().clone();
        self.cx
            .spawn(async move |cx| {
                if let Some(act) = act {
                    // The window can be gone.
                    let _ = cx.update(|window, cx| act(window, cx));
                }
            })
            .detach();
    }

    fn sync(self: &Rc<Self>) {
        self.build();
        let (Some(wanted), Some(built)) = (self.wanted.get(), &*self.built.borrow()) else {
            return;
        };
        built.dress(wanted.ground);
        let mut is_changed = false;
        if built.item.isCollapsed() != wanted.shut {
            is_changed = true;
            if wanted.still {
                built.item.setCollapsed(wanted.shut);
            } else {
                self.moves.set(Some(Instant::now()));
                built.controller.slide();
            }
        }
        if self.moves.get().is_none() {
            if !wanted.shut && built.place().content != wanted.width {
                built.set_width(wanted.width);
            }
            let place = built.place();
            let is_right = wanted.shut || (place.content - wanted.width).abs() < 0.6;
            let off = (!is_right).then_some(place);
            is_changed |= self.off.replace(off) != off;
        }
        if is_changed {
            let _ = self.cx.clone().update(|window, _| window.refresh());
        }
    }
}

impl Built {
    fn set_width(&self, width: f32) {
        let split = self.controller.splitView();
        split.setPosition_ofDividerAtIndex(width.into(), 0);
        split.layoutSubtreeIfNeeded();
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        let Some(built) = self.built.take() else {
            return;
        };
        // As for every change: not while the toolkit is at work.
        self.cx
            .spawn(async move |cx| {
                // The window can be gone.
                let _ = cx.update(theme::see_nothing);
                built.controller.view().removeFromSuperview();
                built.back.removeFromSuperview();
            })
            .detach();
    }
}
