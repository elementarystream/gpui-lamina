//! The header as a toolbar of the window, and the frame of its panel as a
//! popover, from macOS 26 on.
//!
//! AppKit calls the toolkit back while it changes a window, and the toolkit
//! cannot be entered twice. So drawing only notes what the header should be,
//! and [`Inner::sync`] gives it to AppKit on a later turn of the main loop.

use super::{menu, symbol};
use crate::header::{Act, HEIGHT, Header, HeaderButton, HeaderTitle, Opens, PanelSpot, TITLE};
use crate::icons::Icons;
use crate::menu::{Entry, nth};
use crate::progress;
use block2::RcBlock;
use gpui_kit::{
    App, AssetSource, AsyncWindowContext, Hsla, Pixels, SharedString, Size, Window, point, px,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    AllocAnyThread as _, DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class,
    msg_send, sel,
};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The first version whose toolbars are of Liquid Glass has this class.
pub(crate) fn available() -> bool {
    AnyClass::get(c"NSGlassEffectView").is_some()
}

/// What an item is comes before its name in its identifier, since an item
/// cannot turn into one of the other kind.
const PRESS: &str = "press:";
const MENU: &str = "menu:";
/// A button that keeps its width.
const ROOM: &str = "room:";
const SPACE: &str = "NSToolbarSpaceItem";
const STRETCH: &str = "NSToolbarFlexibleSpaceItem";

/// What a popover has round its contents, on one side of it for the arrow.
const ROOM_OF_ARROW: f64 = 13.;

/// After this a popover is there for sure. The system needs 0.55 seconds.
const COMES: Duration = Duration::from_millis(600);

/// The widest title. A longer one ends in dots.
const TITLE_WIDTH: f64 = 320.;

fn identifiers(header: &Header) -> Vec<String> {
    let group = |buttons: &Vec<HeaderButton>| -> Vec<String> {
        let name = |it: &HeaderButton| {
            let kind = match (&it.opens.menu, &it.room) {
                (Some(_), _) => MENU,
                (None, Some(_)) => ROOM,
                (None, None) => PRESS,
            };
            format!("{kind}{}", it.id)
        };
        buttons.iter().map(name).collect()
    };
    let mut names = Vec::new();
    for buttons in &header.leading {
        names.extend(group(buttons));
        names.push(SPACE.into());
    }
    if header.title.is_some() {
        names.push(TITLE.into());
    }
    names.push(STRETCH.into());
    for (index, buttons) in header.groups.iter().enumerate() {
        if index > 0 {
            names.push(SPACE.into());
        }
        names.extend(group(buttons));
    }
    names
}

fn name_of(identifier: &NSString) -> SharedString {
    let identifier = identifier.to_string();
    let kinds = [PRESS, MENU, ROOM];
    let name = kinds.iter().find_map(|it| identifier.strip_prefix(it));
    name.unwrap_or(&identifier).to_string().into()
}

fn color(color: Hsla) -> Retained<NSColor> {
    let color = color.to_rgb();
    let part = |it: f32| f64::from(it);
    NSColor::colorWithSRGBRed_green_blue_alpha(
        part(color.r),
        part(color.g),
        part(color.b),
        part(color.a),
    )
}

/// The name over the state, with the dot of the state.
fn title_text(title: &HeaderTitle) -> Retained<NSAttributedString> {
    let text = NSMutableAttributedString::new();
    let add = |part: &str, font: &NSFont, color: &NSColor| {
        let style = NSMutableParagraphStyle::new();
        style.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let values: [&AnyObject; 3] = [font, color, &style];
        // SAFETY: the keys are constants of AppKit, each with a value of its
        // class.
        let part = unsafe {
            let keys = [
                NSFontAttributeName,
                NSForegroundColorAttributeName,
                NSParagraphStyleAttributeName,
            ];
            let attributes = NSDictionary::from_slices(&keys, &values);
            NSAttributedString::initWithString_attributes(
                NSAttributedString::alloc(),
                &NSString::from_str(part),
                Some(&attributes),
            )
        };
        text.appendAttributedString(&part);
    };
    // SAFETY: a constant of AppKit.
    let semibold = unsafe { NSFontWeightSemibold };
    let name = NSFont::systemFontOfSize_weight(13., semibold);
    let small = NSFont::systemFontOfSize(11.);
    add(&title.name, &name, &NSColor::labelColor());
    if !title.status.is_empty() {
        add("\n", &small, &NSColor::labelColor());
        if let Some(dot) = title.dot {
            add(
                if title.hollow { "○ " } else { "● " },
                &NSFont::systemFontOfSize(8.),
                &color(dot),
            );
        }
        add(&title.status, &small, &NSColor::secondaryLabelColor());
    }
    text.into_super()
}

struct Links {
    inner: RefCell<Weak<Inner>>,
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and the class has no
    // `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Links]
    #[name = "GpuiLaminaHeader"]
    struct Delegate;

    impl Delegate {
        #[unsafe(method(press:))]
        fn press(&self, item: &NSToolbarItem) {
            if let Some(inner) = self.inner() {
                inner.press(&name_of(&item.itemIdentifier()));
            }
        }

        #[unsafe(method(pressView:))]
        fn press_view(&self, button: &NSButton) {
            if let (Some(inner), Some(name)) = (self.inner(), button.identifier()) {
                inner.press(&name_of(&name));
            }
        }

        #[unsafe(method(pressTitle:))]
        fn press_title(&self, button: &NSButton) {
            if let Some(inner) = self.inner() {
                inner.press_title(button);
            }
        }

        #[unsafe(method(choose:))]
        fn choose(&self, item: &NSMenuItem) {
            let name = item.representedObject();
            let name = name.and_then(|it| it.downcast::<NSString>().ok());
            if let (Some(inner), Some(name)) = (self.inner(), name) {
                inner.choose(&name.to_string().into(), item.tag() as usize);
            }
        }
    }

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSToolbarDelegate for Delegate {
        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn item(
            &self,
            _: &NSToolbar,
            identifier: &NSString,
            _: bool,
        ) -> Option<Retained<NSToolbarItem>> {
            self.make(identifier)
        }

        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn defaults(&self, _: &NSToolbar) -> Retained<NSArray<NSString>> {
            self.identifiers()
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn allowed(&self, _: &NSToolbar) -> Retained<NSArray<NSString>> {
            self.identifiers()
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Links {
            inner: RefCell::default(),
        });
        // SAFETY: the initializer of NSObject.
        unsafe { msg_send![super(this), init] }
    }

    fn inner(&self) -> Option<Rc<Inner>> {
        self.ivars().inner.borrow().upgrade()
    }

    fn identifiers(&self) -> Retained<NSArray<NSString>> {
        let names = self.inner().map(|it| identifiers(&it.wanted()));
        let names: Vec<_> = names
            .unwrap_or_default()
            .iter()
            .map(|it| NSString::from_str(it))
            .collect();
        NSArray::from_retained_slice(&names)
    }

    fn make(&self, identifier: &NSString) -> Option<Retained<NSToolbarItem>> {
        let mtm = self.mtm();
        let header = self.inner()?.wanted();
        let name = name_of(identifier);
        if name == TITLE {
            let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), identifier);
            item.setBordered(false);
            self.dress_title(&item, header.title.as_ref()?, header.disabled);
            return Some(item);
        }
        let button = header.buttons().find(|it| it.id == name)?;
        let item = match button.opens.menu {
            Some(_) => {
                let item = NSMenuToolbarItem::initWithItemIdentifier(
                    NSMenuToolbarItem::alloc(mtm),
                    identifier,
                );
                item.setShowsIndicator(true);
                item.into_super()
            }
            None => {
                let item =
                    NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), identifier);
                // SAFETY: this object has the method, with an item as its
                // argument, and lives as long as the toolbar.
                unsafe {
                    item.setTarget(Some(self));
                    item.setAction(Some(sel!(press:)));
                }
                item
            }
        };
        if identifier.to_string().starts_with(ROOM) {
            item.setView(Some(&self.view_of(identifier)));
        }
        item.setAutovalidates(false);
        item.setBordered(true);
        self.dress(&item, button, header.disabled);
        Some(item)
    }

    /// An item is as wide as its label. Only one with a view of its own can
    /// have another width.
    fn view_of(&self, identifier: &NSString) -> Retained<NSButton> {
        let view = NSButton::new(self.mtm());
        view.setBezelStyle(NSBezelStyle::Toolbar);
        view.setControlSize(NSControlSize::Large);
        view.setImagePosition(NSCellImagePosition::ImageLeading);
        view.setAlignment(NSTextAlignment::Left);
        view.setIdentifier(Some(identifier));
        // SAFETY: as for the other items; `pressView:` expects a button.
        unsafe {
            view.setTarget(Some(self));
            view.setAction(Some(sel!(pressView:)));
        }
        view
    }

    /// Gives the view of an item its look, and the width that it has with the
    /// label `room`.
    fn dress_view(view: &NSButton, button: &HeaderButton, room: &str, image: Option<&NSImage>) {
        view.setImage(image);
        view.setTitle(&NSString::from_str(room));
        let width = view.intrinsicContentSize().width;
        let anchor = view.widthAnchor();
        let old = view.constraints().iter().find(|it| {
            let name = it.identifier();
            name.is_some_and(|it| it.to_string() == ROOM)
        });
        match old {
            Some(old) => old.setConstant(width),
            None => {
                let new = anchor.constraintEqualToConstant(width);
                new.setIdentifier(Some(&NSString::from_str(ROOM)));
                new.setActive(true);
            }
        }
        view.setTitle(&NSString::from_str(&button.label));
        view.setToolTip(Some(&NSString::from_str(&button.tooltip())));
    }

    /// Gives an item the look of its button.
    fn dress(&self, item: &NSToolbarItem, button: &HeaderButton, disabled: bool) {
        let label = NSString::from_str(&button.label);
        let assets = self.inner().map(|it| it.assets.clone());
        let shown = match button.ring {
            Some(ring) => symbol::picture(&ring.file(), f64::from(progress::FILE)),
            None => assets.and_then(|it| symbol::image(&button.icon, &button.label, 18., &*it)),
        };
        let view = item.view().and_then(|it| it.downcast::<NSButton>().ok());
        if let (Some(view), Some(room)) = (&view, &button.room) {
            Self::dress_view(view, button, room, shown.as_deref());
            view.setEnabled(!disabled && !button.disabled);
        }
        item.setImage(shown.as_deref());
        item.setLabel(&label);
        item.setToolTip(Some(&NSString::from_str(&button.tooltip())));
        item.setTitle(if button.worded {
            &label
        } else {
            ns_string!("")
        });
        item.setEnabled(!disabled && !button.disabled);
        let badge = match (button.badge, button.marked) {
            (0, false) => None,
            (0, true) => Some(NSItemBadge::indicatorBadge()),
            (count, _) => Some(NSItemBadge::badgeWithCount(count as isize)),
        };
        item.setBadge(badge.as_deref());
        if let (Some(entries), Some(item)) =
            (&button.opens.menu, item.downcast_ref::<NSMenuToolbarItem>())
        {
            item.setMenu(&self.menu(&button.id, entries));
        }
    }

    fn dress_title(&self, item: &NSToolbarItem, title: &HeaderTitle, disabled: bool) {
        let mtm = self.mtm();
        let text = title_text(title);
        let label = NSString::from_str(&title.name);
        item.setLabel(&label);
        let view: Retained<NSView> = if title.opens.is_none() {
            let view = NSTextField::labelWithAttributedString(&text, mtm);
            view.setMaximumNumberOfLines(2);
            view.into_super().into_super()
        } else {
            let button = NSButton::new(mtm);
            button.setBordered(false);
            button.setAttributedTitle(&text);
            button.setEnabled(!disabled);
            let arrow = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                ns_string!("chevron.down"),
                None,
            );
            // SAFETY: a constant of AppKit.
            let weight = unsafe { NSFontWeightSemibold };
            let small = NSImageSymbolConfiguration::configurationWithPointSize_weight(9., weight);
            button.setImage(
                arrow
                    .and_then(|it| it.imageWithSymbolConfiguration(&small))
                    .as_deref(),
            );
            button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
            button.setImagePosition(NSCellImagePosition::ImageTrailing);
            // SAFETY: as for the other items.
            unsafe {
                button.setTarget(Some(self));
                button.setAction(Some(sel!(pressTitle:)));
            }
            button.into_super().into_super()
        };
        view.widthAnchor()
            .constraintLessThanOrEqualToConstant(TITLE_WIDTH)
            .setActive(true);
        item.setView(Some(&view));
    }

    fn menu(&self, name: &str, entries: &[Entry]) -> Retained<NSMenu> {
        let name = NSString::from_str(name);
        let assets = self
            .inner()
            .map_or_else(|| Arc::new(Icons) as Arc<_>, |it| it.assets.clone());
        let wire = |item: &NSMenuItem| {
            // SAFETY: as for the items; `choose:` expects a string.
            unsafe {
                item.setRepresentedObject(Some(&name));
                item.setTarget(Some(self));
                item.setAction(Some(sel!(choose:)));
            }
        };
        menu::build(entries, &wire, &*assets, self.mtm())
    }
}

/// The panel that the app wants.
#[derive(Clone)]
struct Target {
    name: SharedString,
    close: Act,
    /// None until its contents were laid out.
    size: Option<Size<Pixels>>,
}

/// The popover that is open. Its own content is empty: the contents of the
/// panel are on a surface of the toolkit above it.
struct Shown {
    name: SharedString,
    popover: Retained<NSPopover>,
    /// Behind the contents and in the arrow while the window is not active.
    /// The glass of the popover is dark then, also in a light app.
    ground: Retained<NSVisualEffectView>,
    place: Retained<NSView>,
    size: Size<Pixels>,
    in_full_screen: bool,
    /// When the system began to let it grow.
    came: Instant,
    /// Where it grows from: the middle of its button in the view of the
    /// toolkit.
    tip: Option<Pixels>,
    /// Whether it was all there when it began to go.
    went_whole: Cell<Option<bool>>,
}

impl Shown {
    fn settle(&self, is_active: bool) {
        // SAFETY: the view above it lives as long as the popover.
        let content = unsafe { self.place.superview() };
        if let Some(content) = content {
            self.place.setFrame(content.safeAreaRect());
        }
        let Some(frame) = self.place.window() else {
            return;
        };
        self.ground.setHidden(is_active || frame.isKeyWindow());
    }

    fn fade(&self, opacity: f64) {
        let Some(frame) = self.place.window() else {
            return;
        };
        let is_there = self.went_whole.get().unwrap_or(self.came.elapsed() > COMES);
        self.went_whole.set(Some(is_there));
        if is_there {
            return frame.setAlphaValue(opacity);
        }
        // The system shows its own opacity of the window for as long as the
        // popover comes. That of the views counts, but it leaves the shadow.
        frame.setHasShadow(false);
        let content = frame.contentView();
        // SAFETY: a view is in the window longer than this call.
        if let Some(root) = content.and_then(|it| unsafe { it.superview() }) {
            root.setAlphaValue(opacity);
        }
    }
}

fn on_screen(view: &NSView) -> Option<NSRect> {
    let bounds = view.convertRect_toView(view.bounds(), None);
    view.window().map(|it| it.convertRectToScreen(bounds))
}

/// The button in `view` that shows this very picture.
fn button_with(view: &NSView, picture: &NSImage) -> Option<Retained<NSView>> {
    view.subviews().iter().find_map(|it| {
        let own = it.downcast_ref::<NSButton>().and_then(|it| it.image());
        match own.is_some_and(|it| std::ptr::eq(&*it, picture)) {
            true => Some(it),
            false => button_with(&it, picture),
        }
    })
}

struct Inner {
    cx: AsyncWindowContext,
    /// Those of the app, for icons that the system does not have.
    assets: Arc<dyn AssetSource>,
    window: Retained<NSWindow>,
    /// The view of the toolkit.
    view: Retained<NSView>,
    toolbar: Retained<NSToolbar>,
    delegate: Retained<Delegate>,
    monitor: RefCell<Option<Retained<AnyObject>>>,
    wanted: RefCell<Rc<Header>>,
    /// What the toolbar shows.
    built: RefCell<Option<Rc<Header>>>,
    target: RefCell<Option<Target>>,
    shown: RefCell<Option<Shown>>,
    spot: Cell<Option<(Size<Pixels>, PanelSpot)>>,
    /// The button that lost its panel to the press that goes on. That press
    /// does not open the panel again.
    left: RefCell<Option<SharedString>>,
    height: Cell<Pixels>,
    is_waiting: Cell<bool>,
}

/// The header of one window.
#[derive(Clone)]
pub(crate) struct Bar(Rc<Inner>);

impl Bar {
    /// Nothing of the window changes before [`Self::show`].
    pub fn new(window: &Window, cx: &App) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let view = menu::view_of(window)?;
        let toolbar =
            NSToolbar::initWithIdentifier(NSToolbar::alloc(mtm), ns_string!("gpui-lamina"));
        let delegate = Delegate::new(mtm);
        let inner = Rc::new(Inner {
            cx: window.to_async(cx),
            assets: cx.asset_source().clone(),
            window: view.window()?,
            view,
            toolbar,
            delegate,
            monitor: RefCell::default(),
            wanted: RefCell::new(Rc::new(Header::new(""))),
            built: RefCell::default(),
            target: RefCell::default(),
            shown: RefCell::default(),
            spot: Cell::default(),
            left: RefCell::default(),
            height: Cell::new(px(HEIGHT)),
            is_waiting: Cell::default(),
        });
        *inner.delegate.ivars().inner.borrow_mut() = Rc::downgrade(&inner);
        Some(Self(inner))
    }

    /// Makes the toolbar show `header`, and returns how much of the window
    /// is under it.
    pub fn show(&self, header: Header) -> Pixels {
        *self.0.wanted.borrow_mut() = Rc::new(header);
        self.0.sync_later();
        self.0.height.get()
    }

    /// The button whose panel is open, and what closes that panel.
    pub fn point_at(&self, panel: Option<(SharedString, Act)>) {
        let mut target = self.0.target.borrow_mut();
        *target = panel.map(|(name, close)| Target {
            size: target
                .as_ref()
                .filter(|it| it.name == name)
                .and_then(|it| it.size),
            name,
            close,
        });
    }

    /// Where the contents of the panel go, which are of this size. None as
    /// long as there is no frame for them; the window is drawn again then.
    pub fn panel(&self, size: Size<Pixels>) -> Option<PanelSpot> {
        let mut target = self.0.target.borrow_mut();
        let target = target.as_mut()?;
        target.size = Some(size);
        self.0.sync_later();
        let shown = self.0.shown.borrow();
        shown.as_ref().filter(|it| it.name == target.name)?;
        self.0.spot.get().map(|(_, spot)| spot)
    }

    /// Since when the frame of the panel with that name is there.
    pub fn frame_since(&self, name: &SharedString) -> Option<Instant> {
        let shown = self.0.shown.borrow();
        let shown = shown.as_ref().filter(|it| it.name == *name);
        shown.map(|it| it.came)
    }

    /// Makes the frame of the panel as opaque as this. It does so at once: a
    /// later turn can come only after the panel went. The toolkit does not
    /// hear of it, since the frame is no window of its own.
    pub fn fade(&self, opacity: f32) {
        if let Some(shown) = &*self.0.shown.borrow() {
            shown.fade(opacity.into());
        }
    }

    /// Whether the window is in the Dock or hidden.
    pub fn is_away(&self) -> bool {
        self.0.window.isMiniaturized() || !self.0.window.isVisible()
    }

    /// The contents of the panel were drawn.
    pub fn painted(&self) {
        let inner = Rc::downgrade(&self.0);
        self.0
            .cx
            .spawn(async move |_| {
                if let Some(inner) = inner.upgrade() {
                    inner.raise_contents();
                }
            })
            .detach();
    }
}

impl Inner {
    fn wanted(&self) -> Rc<Header> {
        self.wanted.borrow().clone()
    }

    fn run(&self, act: &Act) {
        // The window can be gone.
        let _ = self.cx.clone().update(|window, cx| act(window, cx));
    }

    fn redraw(&self) {
        let _ = self.cx.clone().update(|window, _| window.refresh());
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

    fn sync(self: &Rc<Self>) {
        let wanted = self.wanted();
        let built = self.built.replace(Some(wanted.clone()));
        match built {
            None => self.start(),
            Some(built) if built.looks_like(&wanted) => {}
            Some(built) => self.change(&built, &wanted),
        }
        let covered = self.view.frame().size.height - self.window.contentLayoutRect().size.height;
        let height = px(covered.max(0.) as f32);
        let resized = self.height.replace(height) != height;
        if self.sync_panel() || resized {
            self.redraw();
        }
    }

    fn start(self: &Rc<Self>) {
        self.toolbar
            .setDelegate(Some(ProtocolObject::from_ref(&*self.delegate)));
        self.toolbar.setDisplayMode(NSToolbarDisplayMode::IconOnly);
        self.window.setToolbarStyle(NSWindowToolbarStyle::Unified);
        self.window
            .setTitleVisibility(NSWindowTitleVisibility::Hidden);
        self.window.setToolbar(Some(&self.toolbar));
        let inner = Rc::downgrade(self);
        let watch = RcBlock::new(move |event: NonNull<NSEvent>| {
            if let Some(inner) = inner.upgrade() {
                // SAFETY: AppKit gives an event that lives through the call.
                inner.pressed(unsafe { event.as_ref() });
            }
            event.as_ptr()
        });
        let presses = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown;
        // SAFETY: the block returns the event that it got.
        let monitor =
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(presses, &watch) };
        *self.monitor.borrow_mut() = monitor;
    }

    fn change(&self, built: &Header, wanted: &Header) {
        if !built.is_built_like(wanted) {
            self.toolbar
                .setItemIdentifiers(&self.delegate.identifiers());
        }
        let all = built.disabled != wanted.disabled;
        for item in self.toolbar.items() {
            let name = name_of(&item.itemIdentifier());
            if name == TITLE {
                if let Some(title) = &wanted.title
                    && (all || !built.title.as_ref().is_some_and(|it| it.looks_like(title)))
                {
                    self.delegate.dress_title(&item, title, wanted.disabled);
                }
                continue;
            }
            let Some(button) = wanted.buttons().find(|it| it.id == name) else {
                continue;
            };
            let old = built.buttons().find(|it| it.id == name);
            if all || !old.is_some_and(|it| it.looks_like(button)) {
                self.delegate.dress(&item, button, wanted.disabled);
            }
        }
    }

    fn is_in_full_screen(&self) -> bool {
        self.window
            .styleMask()
            .contains(NSWindowStyleMask::FullScreen)
    }

    /// Whether the place of the panel changed.
    fn sync_panel(&self) -> bool {
        // The toolbar goes to another window in full screen, and the popover
        // does not follow it.
        let is_left = self
            .shown
            .borrow()
            .as_ref()
            .is_some_and(|it| it.in_full_screen != self.is_in_full_screen());
        let target = match is_left {
            true => {
                let target = self.target.borrow_mut().take();
                if let Some(target) = target {
                    self.run(&target.close);
                }
                None
            }
            false => self.target.borrow().clone(),
        };
        let stays = |it: &Shown| {
            it.popover.isShown() && target.as_ref().is_some_and(|target| target.name == it.name)
        };
        let old = self.shown.borrow_mut().take_if(|it| !stays(it));
        if let Some(old) = old {
            self.close(old);
        }
        let Some((target, size)) = target.and_then(|it| it.size.map(|size| (it, size))) else {
            return false;
        };
        let whole = |size: Size<Pixels>| {
            NSSize::new(
                f64::from(f32::from(size.width)) + 2. * ROOM_OF_ARROW,
                f64::from(f32::from(size.height)) + 2. * ROOM_OF_ARROW,
            )
        };
        let mut shown = self.shown.take();
        match &mut shown {
            Some(shown) if shown.size != size => {
                // The contents have the new size at once.
                shown.popover.setAnimates(false);
                shown.popover.setContentSize(whole(size));
                shown.size = size;
            }
            Some(_) => {}
            None => shown = self.open(target.name, size, whole(size)),
        }
        if let Some(shown) = &shown {
            shown.settle(self.window.isKeyWindow());
        }
        let spot = shown.as_ref().map(|it| (it.size, self.spot_of(it)));
        *self.shown.borrow_mut() = shown;
        self.spot.replace(spot) != spot
    }

    fn open(&self, name: SharedString, size: Size<Pixels>, whole: NSSize) -> Option<Shown> {
        let mtm = self.delegate.mtm();
        let items = self.toolbar.items();
        let item = items
            .iter()
            .find(|it| name_of(&it.itemIdentifier()) == name)?;
        let all = NSRect::new(NSPoint::new(0., 0.), whole);
        let content = NSView::initWithFrame(NSView::alloc(mtm), all);
        let place = NSView::initWithFrame(NSView::alloc(mtm), all);
        let ground = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), all);
        ground.setMaterial(NSVisualEffectMaterial::Popover);
        ground.setState(NSVisualEffectState::Active);
        ground.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        content.addSubview(&ground);
        content.addSubview(&place);
        let controller = NSViewController::new(mtm);
        controller.setView(&content);
        let popover = NSPopover::new(mtm);
        popover.setContentViewController(Some(&controller));
        popover.setContentSize(whole);
        popover.setHasFullSizeContent(true);
        // It would close at a press on its contents, which are not its own.
        popover.setBehavior(NSPopoverBehavior::ApplicationDefined);
        popover.showRelativeToToolbarItem(&item);
        let came = Instant::now();
        let tip = place.window().and_then(|it| self.middle_of(&item, &it));
        popover.isShown().then_some(Shown {
            name,
            popover,
            ground,
            place,
            size,
            in_full_screen: self.is_in_full_screen(),
            came,
            tip,
            went_whole: Cell::default(),
        })
    }

    /// The middle of the button of `item`, from which the popover `frame`
    /// hangs, in the view of the toolkit. None for one in the `»` menu.
    fn middle_of(&self, item: &NSToolbarItem, frame: &NSWindow) -> Option<Pixels> {
        let button = item.view().or_else(|| {
            // An item does not tell its button, but that has the same picture.
            // In full screen it is in another window.
            let content = frame.parentWindow()?.contentView()?;
            // SAFETY: a view is in the window longer than this call.
            let root = unsafe { content.superview() }?;
            button_with(&root, &*item.image()?)
        })?;
        let (button, view) = (on_screen(&button)?, on_screen(&self.view)?);
        let middle = button.origin.x + button.size.width / 2.;
        Some(px((middle - view.origin.x) as f32))
    }

    fn close(&self, shown: Shown) {
        self.spot.set(None);
        if let Some(frame) = shown.place.window() {
            // The toolkit hides them; they must not close with the popover.
            for contents in frame.childWindows().iter().flatten() {
                frame.removeChildWindow(&contents);
                contents.orderOut(None);
            }
        }
        // Nothing of the panel is to be seen by now.
        shown.popover.setAnimates(false);
        shown.popover.close();
    }

    /// Where a panel is in the view of the toolkit.
    fn spot_of(&self, shown: &Shown) -> PanelSpot {
        let (place, view) = (on_screen(&shown.place), on_screen(&self.view));
        let (place, view) = (place.unwrap_or_default(), view.unwrap_or_default());
        let top = |it: NSRect| it.origin.y + it.size.height;
        PanelSpot {
            origin: point(
                px((place.origin.x - view.origin.x) as f32),
                px((top(view) - top(place)) as f32),
            ),
            arrow: shown.tip,
            is_above: false,
        }
    }

    /// Puts the surface with the contents above the popover. The toolkit
    /// attaches it to its own window, and there it is below.
    fn raise_contents(&self) {
        let shown = self.shown.borrow();
        let Some(place) = shown.as_ref().map(|it| &it.place) else {
            return;
        };
        let Some(frame) = place.window() else {
            return;
        };
        let room = frame.convertRectToScreen(place.convertRect_toView(place.bounds(), None));
        let meets = |it: NSRect| {
            it.origin.x < room.origin.x + room.size.width
                && it.origin.y < room.origin.y + room.size.height
                && room.origin.x < it.origin.x + it.size.width
                && room.origin.y < it.origin.y + it.size.height
        };
        for child in self.window.childWindows().iter().flatten() {
            // The surface can be larger than the panel, or smaller where the
            // contents leave its edges free.
            if child != frame && meets(child.frame()) {
                self.window.removeChildWindow(&child);
                // SAFETY: neither window is a child of the other now.
                unsafe { frame.addChildWindow_ordered(&child, NSWindowOrderingMode::Above) };
            }
        }
    }

    /// Closes the panel at a press on the toolbar or the title bar. The
    /// toolkit sees those on its own view only.
    fn pressed(&self, event: &NSEvent) {
        self.left.take();
        let shown = self.shown.borrow();
        let Some(shown) = shown.as_ref() else {
            return;
        };
        let (Some(frame), Some(pressed)) =
            (shown.place.window(), event.window(self.delegate.mtm()))
        else {
            return;
        };
        // In full screen the toolbar is in a window of its own.
        let is_ours = pressed == self.window || frame.parentWindow().as_ref() == Some(&pressed);
        if !is_ours {
            return;
        }
        let content = pressed.contentView();
        // SAFETY: a view is in the window longer than this call.
        let root = content.and_then(|it| unsafe { it.superview() });
        let hit = root.and_then(|it| it.hitTest(event.locationInWindow()));
        if hit.is_some_and(|it| it.isDescendantOf(&self.view)) {
            return;
        }
        let target = self.target.borrow().clone();
        if let Some(target) = target {
            // An item in the menu of a narrow toolbar has no button that this
            // press could be on.
            let items = self.toolbar.items();
            let has_button = items
                .iter()
                .any(|it| it.isVisible() && name_of(&it.itemIdentifier()) == target.name);
            *self.left.borrow_mut() = has_button.then_some(target.name);
            self.run(&target.close);
        }
    }

    fn opens(&self, name: &str) -> Option<Opens> {
        let header = self.wanted();
        if name == TITLE {
            return header.title.as_ref().map(|it| it.opens.clone());
        }
        let button = header.buttons().find(|it| it.id == name);
        button.map(|it| it.opens.clone())
    }

    fn press(&self, name: &SharedString) {
        if self.left.take().as_ref() == Some(name) {
            return;
        }
        if let Some(click) = self.opens(name).and_then(|it| it.click) {
            self.run(&click);
        }
    }

    fn press_title(&self, button: &NSButton) {
        let Some(entries) = self.opens(TITLE).and_then(|it| it.menu) else {
            return self.press(&TITLE.into());
        };
        let menu = self.delegate.menu(TITLE, &entries);
        let below = match button.isFlipped() {
            true => button.bounds().size.height + 6.,
            false => -6.,
        };
        menu.popUpMenuPositioningItem_atLocation_inView(
            None,
            NSPoint::new(0., below),
            Some(button),
        );
    }

    fn choose(&self, name: &SharedString, index: usize) {
        let entries = self.opens(name).and_then(|it| it.menu);
        let action = entries.and_then(|it| nth(&it, index)?.action().cloned());
        if let Some(action) = action {
            self.run(&action);
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        let (window, toolbar) = (self.window.clone(), self.toolbar.clone());
        let monitor = self.monitor.take();
        let shown = self.shown.take();
        // As for every change: not while the toolkit is at work.
        self.cx
            .spawn(async move |_| {
                if let Some(monitor) = monitor {
                    // SAFETY: it is what AppKit gave for this monitor.
                    unsafe { NSEvent::removeMonitor(&monitor) };
                }
                if let Some(shown) = shown {
                    // Its contents are gone, and it would go empty.
                    shown.popover.setAnimates(false);
                    shown.popover.close();
                }
                if window.isVisible() && window.toolbar().as_ref() == Some(&toolbar) {
                    window.setToolbar(None);
                }
            })
            .detach();
    }
}
