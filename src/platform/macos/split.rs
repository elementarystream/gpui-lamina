//! The sidebar as a panel of glass, from macOS 26 on: a split view under the
//! view of the toolkit, which is clear there. It has no contents of its own.
//!
//! As the header, it changes only on a later turn of the main loop.

use super::menu;
use crate::header::Act;
use crate::split::{Edges, PANEL_GAP, Wanted};
use crate::theme;
use gpui_kit::{App, AsyncWindowContext, EntityId, Hsla, PowerMode, ThermalState, Window};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// After this the sidebar is in its place for sure. The system needs 0.25
/// seconds, and takes back another width that it gets before.
const MOVES: Duration = Duration::from_millis(400);
/// After this it takes one, if it is not late.
const TAKES: Duration = Duration::from_millis(300);

/// How long the toolkit waits between two pictures of a window that is not
/// active, or in Low Power Mode, and of one in a hot computer.
const SELDOM: Duration = Duration::from_micros(33_333);
const HOT: Duration = Duration::from_micros(16_667);
/// A picture is a little sooner or later than the one of the screen.
const SPARE: Duration = Duration::from_millis(4);

/// The system warns of what is far more.
const MOST: f32 = 5000.;

thread_local! {
    static PANES: RefCell<Vec<Weak<Inner>>> = const { RefCell::new(Vec::new()) };
}

struct GroundState {
    color: RefCell<Retained<NSColor>>,
    inner: Weak<Inner>,
}

define_class!(
    // SAFETY: the methods keep to what NSView expects of it, and the class has
    // no `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = GroundState]
    #[name = "GpuiLaminaGround"]
    /// The ground of the contents. The toolkit cannot paint it: the shadow of
    /// the panel falls on it.
    struct Ground;

    impl Ground {
        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            self.ivars().color.borrow().setFill();
            NSBezierPath::fillRect(self.bounds());
        }

        #[unsafe(method(setFrameSize:))]
        fn set_size(&self, size: NSSize) {
            // SAFETY: the method of the parent takes the same.
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            if let Some(inner) = self.ivars().inner.upgrade() {
                inner.keep_up();
            }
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
    fn new(color: Retained<NSColor>, inner: Weak<Inner>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(GroundState {
            color: RefCell::new(color),
            inner,
        });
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
        let ground = Ground::new(super::color(color), Rc::downgrade(inner), mtm);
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
            self.ground.ivars().color.replace(super::color(color));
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
    /// When it last began to.
    began: Cell<Option<Instant>>,
    /// Where the contents began at that time, and where they go.
    from: Cell<f32>,
    to: Cell<f32>,
    /// Where they begin beside the whole sidebar that goes or comes.
    whole: Cell<f32>,
    /// The view of the toolkit that has the sidebar.
    owner: Cell<Option<EntityId>>,
    /// When the toolkit last drew it, and where the contents began then.
    drew: Cell<Option<(Instant, f32)>>,
    /// Where the contents begin, if that is not where the app wants them.
    off: Cell<Option<f32>>,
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
            whole: Cell::default(),
            owner: Cell::default(),
            drew: Cell::default(),
            off: Cell::default(),
        });
        PANES.with_borrow_mut(|all| {
            all.retain(|it| it.strong_count() > 0);
            all.push(Rc::downgrade(&inner));
        });
        Some(Self(inner))
    }

    /// Makes the sidebar `wanted`. Returns where the parts are if that is
    /// elsewhere, as on the way.
    pub fn show(&self, wanted: Wanted, act: Option<Act>, owner: EntityId) -> Option<Edges> {
        let inner = &self.0;
        inner.act.replace(act);
        inner.owner.set(Some(owner));
        let is_new = inner.wanted.replace(Some(wanted)) != Some(wanted);
        let is_there = inner.is_there();
        if is_there {
            inner.moves.take();
        }
        if is_new || is_there {
            inner.sync_later();
        }
        let edges = match &*inner.built.borrow() {
            Some(built) if inner.moves.get().is_some() => Some(inner.on_the_way(built)),
            // It goes on the next turn.
            Some(built) if built.item.isCollapsed() != wanted.shut => {
                Some(Edges::both(built.edge()))
            }
            // It is as wide as the app wants it on the next turn, or later.
            Some(built) if !inner.is_waiting.get() || !inner.takes() => {
                built.off(wanted.width, wanted.shut).map(Edges::both)
            }
            _ => inner.off.get().map(Edges::both),
        };
        let rest = if wanted.shut { 0. } else { wanted.width };
        let content = edges.map_or(rest, |it| it.content);
        inner.drew.set(Some((Instant::now(), content)));
        edges
    }

    /// Where the contents begin beside the whole sidebar that goes or comes. The
    /// app may have changed the width since.
    pub fn whole(&self) -> Option<f32> {
        let inner = &self.0;
        let shuts = inner.wanted.get().is_some_and(|it| it.shut);
        match (inner.moves.get(), &*inner.built.borrow()) {
            (Some(_), _) => Some(inner.whole.get()),
            // It goes on the next turn.
            (None, Some(built)) if shuts && !built.item.isCollapsed() => Some(built.edge()),
            _ => None,
        }
    }

    /// Whether the system draws the grounds by now.
    pub fn is_ready(&self) -> bool {
        self.0.built.borrow().is_some()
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

    /// Looks once more when the system is done with the sidebar for sure.
    fn end_later(self: &Rc<Self>) {
        let inner = Rc::downgrade(self);
        self.cx
            .spawn(async move |cx| {
                let pause = MOVES + Duration::from_millis(20);
                cx.background_executor().timer(pause).await;
                let Some(inner) = inner.upgrade() else {
                    return;
                };
                // It may have turned round since.
                if inner.began.get().is_none_or(|it| it.elapsed() < MOVES) {
                    return;
                }
                let is_late = inner.moves.take().is_some();
                inner.sync();
                if is_late {
                    // The window can be gone.
                    let _ = cx.update(|window, _| window.refresh());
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

    /// Draws again if the system has just moved the edge of the contents.
    fn keep_up(self: &Rc<Self>) {
        let edge = self.built.borrow().as_ref().map(Built::edge);
        // At rest a part of a point is left.
        let least = if self.moves.get().is_some() {
            0.01
        } else {
            0.6
        };
        let is_off =
            |(_, drawn): (Instant, f32)| edge.is_some_and(|it| (it - drawn).abs() >= least);
        if self.drew.get().is_some_and(is_off) {
            self.draw();
        }
    }

    /// The toolkit draws before the parts of the system are on the screen, and
    /// then all get there at once: not where it draws less often than the
    /// screen, or while the app is at work.
    fn draw(self: &Rc<Self>) {
        let (Some(owner), Some((since, _))) = (self.owner.get(), self.drew.get()) else {
            return;
        };
        let wait = self.cx.clone().update(|window, cx| {
            // The toolkit would put off what comes sooner, to where the sidebar
            // is elsewhere by then.
            let wait = least_pause(window, cx).filter(|it| since.elapsed() + SPARE < *it);
            if wait.is_none() {
                cx.notify(owner);
            }
            wait
        });
        match wait {
            Ok(None) => self.view.setNeedsDisplay(true),
            Ok(Some(wait)) => self.catch_up_later(since, wait),
            Err(_) => {}
        }
    }

    /// Draws where the sidebar stopped, if nothing did `since`.
    fn catch_up_later(self: &Rc<Self>, since: Instant, wait: Duration) {
        let inner = Rc::downgrade(self);
        self.cx
            .spawn(async move |cx| {
                // The next step of the sidebar comes before.
                let pause = (wait + SPARE * 2).saturating_sub(since.elapsed());
                cx.background_executor().timer(pause).await;
                if let Some(inner) = inner.upgrade()
                    && inner.drew.get().is_some_and(|(it, _)| it == since)
                {
                    inner.keep_up();
                }
            })
            .detach();
    }

    /// Where the parts are while the sidebar goes or comes.
    fn on_the_way(&self, built: &Built) -> Edges {
        // It turns round only on the next turn.
        let shut = built.item.isCollapsed();
        let content = built.edge();
        // The system has a sidebar that comes back before it was away in its
        // place at once, and moves only the contents.
        let is_whole = !shut && self.from.get() > 0.;
        Edges {
            sidebar: if is_whole { self.to.get() } else { content },
            content,
        }
    }

    /// Whether the system takes another width.
    fn takes(&self) -> bool {
        self.began.get().is_none_or(|it| it.elapsed() > TAKES)
    }

    /// Whether the sidebar came to the end of its way.
    fn is_there(&self) -> bool {
        let Some(since) = self.moves.get() else {
            return false;
        };
        // At the edge of its way already in the first moment, it may still go
        // the other way.
        let has_begun = since.elapsed() > MOVES / 4;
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
        let mut is_changed = false;
        if built.item.isCollapsed() != wanted.shut {
            is_changed = true;
            if wanted.still {
                built.item.setCollapsed(wanted.shut);
            } else {
                let (edge, was_moving) = (built.edge(), self.moves.get().is_some());
                self.moves.set(Some(Instant::now()));
                self.began.set(self.moves.get());
                self.from.set(edge);
                self.to.set(if wanted.shut { 0. } else { wanted.width });
                match wanted.shut {
                    // It is as wide as before if it had yet to come.
                    true if was_moving => {}
                    true => self.whole.set(edge),
                    false => self.whole.set(wanted.width),
                }
                if !wanted.shut {
                    // The system forgets the width if it was hidden on its way,
                    // and does not know of another one.
                    built.keep(wanted.width, wanted.width);
                    built.controller.view().layoutSubtreeIfNeeded();
                }
                built.controller.slide();
                // It may have put some of it in its place at once.
                self.draw();
                self.end_later();
            }
        }
        if self.moves.get().is_none() {
            // Otherwise there is another turn at the end.
            let takes = self.takes();
            if takes {
                built.keep(wanted.least, MOST);
                // It may go back to a width from before.
                built.controller.view().layoutSubtreeIfNeeded();
            }
            if takes && !wanted.shut && built.edge() != wanted.width {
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

/// How long the toolkit waits between two pictures of this window, if not only
/// for the screen.
fn least_pause(window: &Window, cx: &App) -> Option<Duration> {
    if !window.is_window_active() || cx.power_mode() == PowerMode::LowPower {
        return Some(SELDOM);
    }
    let is_hot = matches!(
        cx.thermal_state(),
        ThermalState::Serious | ThermalState::Critical
    );
    is_hot.then_some(HOT)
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
