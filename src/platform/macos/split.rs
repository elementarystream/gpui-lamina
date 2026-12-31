//! The sidebar as a panel of glass, from macOS 26 on: a split view under the
//! view of the toolkit, which is clear there. It has no contents of its own.
//!
//! As the header, it changes only on a later turn of the main loop.

use super::menu;
use crate::header::Act;
use crate::split::{Edges, PANEL_GAP, Wanted};
use crate::{motion, theme};
use gpui_kit::{App, AsyncWindowContext, Hsla, Window};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// After this the sidebar is in its place for sure. The system needs 0.25
/// seconds.
const MOVES: Duration = Duration::from_millis(400);

/// The system warns of what is far more.
const MOST: f32 = 5000.;

thread_local! {
    static PANES: RefCell<Vec<Weak<Inner>>> = const { RefCell::new(Vec::new()) };
}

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

        /// An entry of a menu is off where there is no button, or that is off.
        #[unsafe(method(validateUserInterfaceItem:))]
        fn is_on(&self, item: &ProtocolObject<dyn NSValidatedUserInterfaceItem>) -> bool {
            if item.action() != Some(sel!(toggleSidebar:)) {
                // SAFETY: the method of the parent takes the same.
                return unsafe { msg_send![super(self), validateUserInterfaceItem: item] };
            }
            let inner = self.ivars().upgrade();
            inner.is_some_and(|it| it.act.borrow().is_some())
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
        item.setMaximumThickness(MOST.into());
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
            ground,
            back,
            color: Cell::new(color),
        })
    }

    /// Where the contents begin. The sidebar ends there also on its way, and is
    /// in no window once it is away.
    fn edge(&self) -> f32 {
        let all = self.ground.convertRect_toView(self.ground.bounds(), None);
        all.origin.x as f32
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
    /// When the system began to move it, as far as its place tells.
    began: Cell<Option<Instant>>,
    /// Where the contents began at that time, and where they go.
    from: Cell<f32>,
    to: Cell<f32>,
    /// Where the contents begin, if that is not where the app wants them.
    off: Cell<Option<f32>>,
    /// Whether the panel threw a shadow when the window was last drawn.
    has_shadow: Cell<bool>,
}

/// The sidebar of one window.
#[derive(Clone)]
pub(crate) struct Pane(Rc<Inner>);

impl Pane {
    /// Nothing of the window changes before [`Self::show`].
    pub fn new(window: &Window, cx: &App) -> Option<Self> {
        let inner = Rc::new(Inner {
            cx: window.to_async(cx),
            view: menu::view_of(window)?,
            mtm: MainThreadMarker::new()?,
            wanted: Cell::default(),
            act: RefCell::default(),
            built: RefCell::default(),
            is_waiting: Cell::default(),
            moves: Cell::default(),
            began: Cell::default(),
            from: Cell::default(),
            to: Cell::default(),
            off: Cell::default(),
            has_shadow: Cell::default(),
        });
        PANES.with_borrow_mut(|all| {
            all.retain(|it| it.strong_count() > 0);
            all.push(Rc::downgrade(&inner));
        });
        Some(Self(inner))
    }

    /// Makes the sidebar `wanted`. Returns where the parts are if that is
    /// elsewhere, as on the way.
    pub fn show(&self, wanted: Wanted, act: Option<Act>) -> Option<Edges> {
        let inner = &self.0;
        inner.act.replace(act);
        let is_new = inner.wanted.replace(Some(wanted)) != Some(wanted);
        let is_there = inner.is_there();
        if is_there {
            inner.moves.take();
        }
        if is_new || is_there {
            inner.sync_later();
        }
        match &*inner.built.borrow() {
            Some(built) if inner.moves.get().is_some() => Some(inner.on_the_way(built)),
            // It goes on the next turn.
            Some(built) if built.item.isCollapsed() != wanted.shut => {
                Some(Edges::both(built.edge()))
            }
            // It is as wide as the app wants it on the next turn.
            Some(built) if !inner.is_waiting.get() => {
                built.off(wanted.width, wanted.shut).map(Edges::both)
            }
            _ => inner.off.get().map(Edges::both),
        }
    }

    /// How wide the sidebar comes, which the app may have changed since.
    pub fn comes_with(&self) -> Option<f32> {
        let inner = &self.0;
        let built = inner.built.borrow();
        let comes = |it: &Built| inner.moves.get().is_some() && !it.item.isCollapsed();
        built.as_ref().is_some_and(comes).then(|| inner.to.get())
    }

    /// Whether the system draws the grounds by now.
    pub fn is_ready(&self) -> bool {
        self.0.built.borrow().is_some()
    }

    /// Whether the panel throws a shadow, as it does in the main window.
    pub fn has_shadow(&self) -> bool {
        let inner = &self.0;
        let is_main = inner.is_main();
        inner.has_shadow.set(is_main);
        // The window gets the keyboard first, and is drawn then.
        let is_key = inner.view.window().is_some_and(|it| it.isKeyWindow());
        if is_key != is_main {
            inner.sync_later();
        }
        is_main
    }

    /// Whether the sidebar is on its way.
    pub fn moves(&self) -> bool {
        let built = self.0.built.borrow();
        let shut = self.0.wanted.get().map(|it| it.shut);
        let waits = |it: &Built| shut.is_some_and(|shut| it.item.isCollapsed() != shut);
        self.0.moves.get().is_some() || built.as_ref().is_some_and(waits)
    }

    /// What the toolbar keeps in line with.
    pub(super) fn split_view(&self) -> Option<Retained<NSSplitView>> {
        self.0.build();
        let built = self.0.built.borrow();
        built.as_ref().map(|it| it.controller.splitView())
    }
}

impl Inner {
    fn is_main(&self) -> bool {
        self.view.window().is_some_and(|it| it.isMainWindow())
    }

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
        built.keep(wanted.least, MOST);
        built.controller.view().layoutSubtreeIfNeeded();
        built.set_width(wanted.width);
        built.item.setCollapsed(wanted.shut);
        self.built.replace(Some(built));
        let _ = self.cx.clone().update(|window, cx| {
            theme::see_through(window, cx);
            window.refresh();
        });
    }

    /// Where the contents begin in the next frame. What the toolkit draws is on
    /// screen one frame after what the system moves, so this looks ahead.
    fn on_the_way(&self, built: &Built) -> Edges {
        // It turns round only on the next turn.
        let shut = built.item.isCollapsed();
        let (from, edge) = (self.from.get(), built.edge());
        let to = if shut { 0. } else { self.to.get() };
        // The system has a sidebar that comes back before it was away in its
        // place at once, and moves only the contents.
        let edges = |content| Edges {
            sidebar: if !shut && from > 0. { to } else { content },
            content,
        };
        let way = (edge - from) / (to - from);
        if !way.is_finite() || way <= 0. {
            return edges(edge);
        }
        let now = Instant::now();
        // The system may not have moved yet for this frame, but it is never
        // ahead.
        let start = now.checked_sub(motion::slid_at(way)).unwrap_or(now);
        let start = self.began.get().map_or(start, |it| it.min(start));
        self.began.set(Some(start));
        let screen = self.view.window().and_then(|it| it.screen());
        let rate = screen.map_or(60, |it| it.maximumFramesPerSecond()).max(30);
        let ahead = Duration::from_secs_f64(1. / rate as f64);
        edges(from + (to - from) * motion::slid(now + ahead - start))
    }

    /// Whether the sidebar came to the end of its way.
    fn is_there(&self) -> bool {
        let Some(since) = self.moves.get() else {
            return false;
        };
        // At the edge of its way already in the first moment, it may still go
        // the other way.
        let has_begun = self.began.get().is_some();
        let built = self.built.borrow();
        let edge = built.as_ref().map(Built::edge);
        let is_near = edge.is_some_and(|it| (it - self.to.get()).abs() < 0.5);
        since.elapsed() > MOVES || has_begun && is_near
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
        let mut is_changed = self.has_shadow.get() != self.is_main();
        if built.item.isCollapsed() != wanted.shut {
            is_changed = true;
            if wanted.still {
                built.item.setCollapsed(wanted.shut);
            } else {
                self.moves.set(Some(Instant::now()));
                self.began.take();
                self.from.set(built.edge());
                self.to.set(if wanted.shut { 0. } else { wanted.width });
                if !wanted.shut {
                    // The system forgets the width if it was hidden on its way,
                    // and does not know of another one.
                    built.keep(wanted.width, wanted.width);
                    built.controller.view().layoutSubtreeIfNeeded();
                }
                built.controller.slide();
            }
        }
        if self.moves.get().is_none() {
            built.keep(wanted.least, MOST);
            if !wanted.shut && built.edge() != wanted.width {
                built.set_width(wanted.width);
            }
            let off = built.off(wanted.width, wanted.shut);
            is_changed |= self.off.replace(off) != off;
        }
        if is_changed {
            let _ = self.cx.clone().update(|window, _| window.refresh());
        }
    }
}

impl Built {
    /// The contents begin between these places. The system counts without the
    /// gap round the panel.
    fn keep(&self, least: f32, most: f32) {
        let [least, most] = [least, most].map(|it| f64::from(it - PANEL_GAP));
        let (now, limit) = (self.item.minimumThickness(), self.item.maximumThickness());
        // The least one never goes over the most.
        if least < now {
            self.item.setMinimumThickness(least);
        }
        if most != limit {
            self.item.setMaximumThickness(most);
        }
        if least > now {
            self.item.setMinimumThickness(least);
        }
    }

    /// Where the contents begin, if the system has them elsewhere than at the
    /// `width`, as in a window that is too narrow.
    fn off(&self, width: f32, shut: bool) -> Option<f32> {
        let edge = self.edge();
        (!shut && (edge - width).abs() >= 0.6).then_some(edge)
    }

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
        let view = self.view.clone();
        // As for every change: not while the toolkit is at work.
        self.cx
            .spawn(async move |cx| {
                // The one that took its place needs the window as it is.
                let is_last = PANES.with_borrow(|all| {
                    let mut others = all.iter().filter_map(Weak::upgrade);
                    !others.any(|it| it.view == view && it.built.borrow().is_some())
                });
                if is_last {
                    // The window can be gone.
                    let _ = cx.update(theme::see_nothing);
                }
                built.controller.view().removeFromSuperview();
                built.back.removeFromSuperview();
            })
            .detach();
    }
}
