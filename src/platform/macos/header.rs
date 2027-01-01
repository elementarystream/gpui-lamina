//! The header as a toolbar of the window, and the frame of its panel as a
//! popover, from macOS 26 on.
//!
//! AppKit calls the toolkit back while it changes a window, and the toolkit
//! cannot be entered twice. So drawing only notes what the header should be,
//! and [`Inner::sync`] gives it to AppKit on a later turn of the main loop.

use super::veil::Veil;
use super::{color, menu, symbol};
use crate::header::{
    Act, Active, HEIGHT, Header, HeaderButton, HeaderSearch, HeaderSegments, HeaderTab,
    HeaderTitle, Opens, PanelSpot, Start, TABS_HEIGHT, TITLE,
};
use crate::icons::Icons;
use crate::menu::{Entry, nth};
use crate::progress;
use crate::sheet::Covered;
use block2::RcBlock;
use gpui_kit::component::input::{self, InputEvent, InputState};
use gpui_kit::{
    App, AssetSource, AsyncWindowContext, Bounds, Context, Div, Entity, FocusHandle,
    Focusable as _, Hsla, InteractiveElement as _, Keystroke, Pixels, SharedString, Size,
    Styled as _, WeakFocusHandle, Window, div, point, px, size,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{
    AllocAnyThread as _, DefinedClass as _, MainThreadMarker, MainThreadOnly, Message as _,
    define_class, msg_send, sel,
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

/// How high the traffic lights are: 14 points from macOS 26 on, and 16 before.
pub(crate) fn lights_height() -> f32 {
    let button = MainThreadMarker::new().and_then(|mtm| {
        NSWindow::standardWindowButton_forStyleMask(
            NSWindowButton::CloseButton,
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            mtm,
        )
    });
    button.map_or(14., |it| it.frame().size.height as f32)
}

/// What an item is comes before its name in its identifier, since an item
/// cannot turn into one of the other kind.
const PRESS: &str = "press:";
const MENU: &str = "menu:";
/// A button that keeps its width.
const ROOM: &str = "room:";
/// A button that is on or off.
const TOGGLE: &str = "toggle:";
const TAB: &str = "tab:";
/// Buttons in one control.
const SEGMENTS: &str = "segments:";
/// The search field.
const SEARCH: &str = "header-search";
/// The button that hides the sidebar, which is one of the system.
const SIDEBAR: &str = "NSToolbarToggleSidebarItem";
/// Keeps what comes after it beside the sidebar.
const TRACK: &str = "header-track";
const SPACE: &str = "NSToolbarSpaceItem";
const STRETCH: &str = "NSToolbarFlexibleSpaceItem";

/// What a popover has round its contents, on one side of it for the arrow.
const ROOM_OF_ARROW: f64 = 13.;

/// After this a popover is there for sure. The system needs 0.55 seconds.
const COMES: Duration = Duration::from_millis(600);

/// How far from the front of its item the title beside a sidebar is, as that of
/// the system.
const TITLE_INDENT: f64 = 11.5;

/// The widest title. A longer one ends in dots.
const TITLE_WIDTH: f64 = 320.;

fn identifiers(header: &Header) -> Vec<String> {
    if let Some(tabs) = &header.tabs {
        return tabs
            .all
            .iter()
            .map(|it| format!("{TAB}{}", it.id))
            .collect();
    }
    let group = |buttons: &Vec<HeaderButton>| -> Vec<String> {
        let name = |it: &HeaderButton| {
            let kind = match (&it.opens.menu, it.pressed, &it.room) {
                (Some(_), ..) => MENU,
                (None, Some(_), _) => TOGGLE,
                (None, None, Some(_)) => ROOM,
                (None, None, None) => PRESS,
            };
            format!("{kind}{}", it.id)
        };
        buttons.iter().map(name).collect()
    };
    let mut names = Vec::new();
    if let Start::Beside(_, toggle) = &header.start {
        if toggle.is_some() {
            names.extend([STRETCH.into(), SIDEBAR.into()]);
        }
        names.push(TRACK.into());
    }
    for buttons in &header.leading {
        names.extend(group(buttons));
        names.push(SPACE.into());
    }
    if let Some(title) = &header.title {
        // The system centres only what has room on both sides.
        if title.centered {
            names.push(STRETCH.into());
        }
        names.push(title_identifier(title));
    }
    names.push(STRETCH.into());
    if let Some(it) = &header.middle {
        names.extend([format!("{SEGMENTS}{}", it.id), STRETCH.into()]);
    }
    if let Some(it) = &header.segments {
        names.push(format!("{SEGMENTS}{}", it.id));
        if !header.groups.is_empty() || header.search.is_some() {
            names.push(SPACE.into());
        }
    }
    for (index, buttons) in header.groups.iter().enumerate() {
        if index > 0 {
            names.push(SPACE.into());
        }
        names.extend(group(buttons));
    }
    if header.search.is_some() {
        if !header.groups.is_empty() {
            names.push(SPACE.into());
        }
        names.push(SEARCH.into());
    }
    names
}

/// The title is another item for each kind of thing it does, as buttons are.
fn title_identifier(title: &HeaderTitle) -> String {
    match (&title.opens.menu, title.opens.is_none()) {
        (_, true) => TITLE.into(),
        (Some(_), _) => format!("{MENU}{TITLE}"),
        (None, _) => format!("{PRESS}{TITLE}"),
    }
}

fn choose(view: &NSSegmentedControl, segments: &HeaderSegments) {
    let chosen = segments.chosen_at().map_or(-1, |it| it as isize);
    if segments.chosen.is_some() && view.selectedSegment() != chosen {
        view.setSelectedSegment(chosen);
    }
}

fn name_of(identifier: &NSString) -> SharedString {
    let identifier = identifier.to_string();
    let kinds = [PRESS, MENU, ROOM, TOGGLE, TAB, SEGMENTS];
    let name = kinds.iter().find_map(|it| identifier.strip_prefix(it));
    name.unwrap_or(&identifier).to_string().into()
}

/// The name over the state, with the dot of the state. The system fades a label
/// in a window that is not active, but not the text of a button, and not a label
/// beside a sidebar; `faded` is for those.
fn title_text(title: &HeaderTitle, faded: bool, indent: f64) -> Retained<NSAttributedString> {
    let (ink, quiet) = match faded {
        true => (NSColor::tertiaryLabelColor(), NSColor::tertiaryLabelColor()),
        false => (NSColor::labelColor(), NSColor::secondaryLabelColor()),
    };
    let text = NSMutableAttributedString::new();
    let add = |part: &str, font: &NSFont, color: &NSColor| {
        let style = NSMutableParagraphStyle::new();
        style.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        if title.centered {
            style.setAlignment(NSTextAlignment::Center);
        }
        style.setFirstLineHeadIndent(indent);
        style.setHeadIndent(indent);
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
    let name = match title.bold {
        true => NSFont::boldSystemFontOfSize(13.),
        // SAFETY: a constant of AppKit.
        false => NSFont::systemFontOfSize_weight(13., unsafe { NSFontWeightSemibold }),
    };
    let small = NSFont::systemFontOfSize(11.);
    add(&title.name, &name, &ink);
    if !title.status.is_empty() {
        add("\n", &small, &ink);
        if let Some(dot) = title.dot {
            add(
                if title.hollow { "○ " } else { "● " },
                &NSFont::systemFontOfSize(8.),
                &color(if faded { dot.opacity(0.5) } else { dot }),
            );
        }
        add(&title.status, &small, &quiet);
    }
    text.into_super()
}

/// Gives the keyboard back to what had it before the search field.
fn focus_before(before: Option<&WeakFocusHandle>, window: &mut Window, cx: &mut App) {
    match before.and_then(|it| it.upgrade()) {
        Some(before) => window.focus(&before, cx),
        None => window.blur(cx),
    }
}

/// Tells an editor that its field no longer has the keyboard.
fn leave(input: &Entity<InputState>, cx: &mut App) {
    cx.default_global::<Active>().0.remove(&input.entity_id());
    input.update(cx, |_, cx| cx.emit(InputEvent::Blur));
}

fn arrow_color(faded: bool) -> Retained<NSColor> {
    match faded {
        true => NSColor::tertiaryLabelColor(),
        false => NSColor::secondaryLabelColor(),
    }
}

impl Header {
    fn title_indent(&self) -> f64 {
        let is_centered = self.title.as_ref().is_some_and(|it| it.centered);
        match self.start {
            Start::Beside(..) if !is_centered && self.leading.is_empty() => TITLE_INDENT,
            _ => 0.,
        }
    }
}

struct Links {
    inner: RefCell<Weak<Inner>>,
}

/// What a menu of the header was built from.
struct Origin {
    inner: Weak<Inner>,
    /// The button that opens it, or the title.
    name: SharedString,
    entries: Rc<Vec<Entry>>,
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and the class has no
    // `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Origin]
    #[name = "GpuiLaminaMenuOrigin"]
    /// Each entry of a menu has it. So a choice does what the entry said, also
    /// if the app has changed the menu since, and copies tell what they are of.
    struct MenuOrigin;
);

impl MenuOrigin {
    fn new(origin: Origin, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(origin);
        // SAFETY: the initializer of NSObject.
        unsafe { msg_send![super(this), init] }
    }

    fn of(entry: &NSMenuItem) -> Option<Retained<Self>> {
        entry.representedObject()?.downcast().ok()
    }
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

        /// The system asks for each item of the `»` menu of a narrow toolbar,
        /// and without an answer turns on what the header has turned off.
        #[unsafe(method(validateToolbarItem:))]
        fn is_on(&self, item: &NSToolbarItem) -> bool {
            let name = name_of(&item.itemIdentifier());
            self.inner().is_some_and(|it| {
                let header = it.wanted();
                let button = header.buttons().find(|it| it.id == name);
                button.map_or(!header.disabled, |it| !it.is_off(header.disabled))
            })
        }

        #[unsafe(method(pressView:))]
        fn press_view(&self, button: &NSButton) {
            if let (Some(inner), Some(name)) = (self.inner(), button.identifier()) {
                inner.press(&name_of(&name));
            }
        }

        #[unsafe(method(pressSegment:))]
        fn press_segment(&self, view: &NSSegmentedControl) {
            let (Some(inner), Some(name)) = (self.inner(), view.identifier()) else {
                return;
            };
            let (header, name) = (inner.wanted(), name_of(&name));
            let segments = header.all_segments().find(|it| it.id == name);
            let index = usize::try_from(view.selectedSegment()).ok();
            if let Some(part) = segments.zip(index).and_then(|(it, at)| it.parts.get(at)) {
                inner.press(&part.id);
            }
        }

        #[unsafe(method(pressEntry:))]
        fn press_entry(&self, item: &NSMenuItem) {
            let name = item.representedObject();
            let name = name.and_then(|it| it.downcast::<NSString>().ok());
            if let (Some(inner), Some(name)) = (self.inner(), name) {
                inner.press(&name.to_string().into());
            }
        }

        #[unsafe(method(menuOpens:))]
        fn menu_opens(&self, notification: &NSNotification) {
            let menu = notification.object();
            if let Some(menu) = menu.and_then(|it| it.downcast::<NSMenu>().ok()) {
                self.renew(&menu);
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
            if let (Some(inner), Some(origin)) = (self.inner(), MenuOrigin::of(item)) {
                inner.choose(origin.ivars(), item.tag() as usize);
            }
        }
    }

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSControlTextEditingDelegate for Delegate {
        #[unsafe(method(controlTextDidChange:))]
        fn typed(&self, _: &NSNotification) {
            if let Some(inner) = self.inner() {
                inner.typed();
            }
        }

        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn command(&self, _: &NSControl, _: &NSTextView, command: Sel) -> bool {
            self.inner().is_some_and(|it| it.command(command))
        }
    }

    unsafe impl NSTextFieldDelegate for Delegate {}

    unsafe impl NSSearchFieldDelegate for Delegate {
        #[unsafe(method(searchFieldDidEndSearching:))]
        fn cleared(&self, _: &NSSearchField) {
            if let Some(inner) = self.inner() {
                inner.typed();
            }
        }
    }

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

        /// The system makes its own button for the sidebar, and only once the
        /// toolbar comes on screen.
        #[unsafe(method(toolbarWillAddItem:))]
        fn adds(&self, _: &NSNotification) {
            if let Some(inner) = self.inner() {
                inner.sync_later();
            }
        }

        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn defaults(&self, _: &NSToolbar) -> Retained<NSArray<NSString>> {
            self.identifiers()
        }

        #[unsafe(method_id(toolbarSelectableItemIdentifiers:))]
        fn selectable(&self, _: &NSToolbar) -> Retained<NSArray<NSString>> {
            let has_tabs = self.inner().is_some_and(|it| it.wanted().tabs.is_some());
            match has_tabs {
                true => self.identifiers(),
                false => NSArray::new(),
            }
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn allowed(&self, _: &NSToolbar) -> Retained<NSArray<NSString>> {
            self.identifiers()
        }
    }
);

/// Tells when it gets the keyboard. Its delegate hears of that only once
/// something was typed.
struct FieldLinks {
    inner: RefCell<Weak<Inner>>,
}

define_class!(
    // SAFETY: the methods call those of NSSearchField, and the class has no
    // `Drop`.
    #[unsafe(super(NSSearchField))]
    #[thread_kind = MainThreadOnly]
    #[ivars = FieldLinks]
    #[name = "GpuiLaminaSearchField"]
    struct SearchField;

    impl SearchField {
        #[unsafe(method(becomeFirstResponder))]
        fn become_first(&self) -> bool {
            // SAFETY: the method of the class above.
            let does: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            self.tell();
            does
        }

        /// The system uses this alone for the field of a narrow toolbar.
        #[unsafe(method(selectText:))]
        fn select(&self, sender: Option<&AnyObject>) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), selectText: sender] };
            self.tell();
        }

        #[unsafe(method(textDidEndEditing:))]
        fn ended(&self, notification: &NSNotification) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), textDidEndEditing: notification] };
            self.tell();
        }
    }
);

impl SearchField {
    fn new(inner: &Rc<Inner>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(FieldLinks {
            inner: RefCell::new(Rc::downgrade(inner)),
        });
        // SAFETY: the initializer of NSSearchField.
        unsafe { msg_send![super(this), init] }
    }

    fn tell(&self) {
        if let Some(inner) = self.ivars().inner.borrow().upgrade() {
            inner.follow_keyboard_later();
        }
    }
}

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

    /// What the button does is up to the pane: the system lets nobody change it.
    fn dress_sidebar(item: &NSToolbarItem, header: &Header) {
        let Start::Beside(_, Some(tip)) = &header.start else {
            return;
        };
        item.setAutovalidates(false);
        item.setEnabled(!header.disabled);
        let tip = NSString::from_str(tip);
        if item.toolTip().as_ref() != Some(&tip) {
            item.setToolTip(Some(&tip));
        }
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
        if name == TRACK {
            let Start::Beside(pane, _) = &header.start else {
                return None;
            };
            let split = pane.split_view()?;
            let item = NSTrackingSeparatorToolbarItem::trackingSeparatorToolbarItemWithIdentifier_splitView_dividerIndex(identifier, &split, 0);
            return Some(item.into_super());
        }
        if name == TITLE {
            let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), identifier);
            item.setBordered(false);
            self.dress_title(&item, header.title.as_ref()?, header.disabled);
            return Some(item);
        }
        if name == SEARCH {
            let item = NSSearchToolbarItem::initWithItemIdentifier(
                NSSearchToolbarItem::alloc(mtm),
                identifier,
            );
            let field = SearchField::new(&self.inner()?, mtm);
            // SAFETY: the delegate lives as long as the toolbar.
            unsafe { field.setDelegate(Some(ProtocolObject::from_ref(self))) };
            item.setSearchField(&field);
            Self::dress_search(&item, header.search.as_ref()?, header.disabled);
            return Some(item.into_super());
        }
        if let Some(segments) = header.all_segments().find(|it| it.id == name) {
            let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), identifier);
            let view = NSSegmentedControl::new(mtm);
            view.setIdentifier(Some(identifier));
            // SAFETY: as for the other items; `pressSegment:` expects one of
            // these.
            unsafe {
                view.setTarget(Some(self));
                view.setAction(Some(sel!(pressSegment:)));
            }
            item.setView(Some(&view));
            item.setAutovalidates(false);
            self.dress_segments(&item, segments, header.disabled);
            return Some(item);
        }
        if let Some(tabs) = &header.tabs {
            let tab = tabs.all.iter().find(|it| it.id == name)?;
            let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), identifier);
            // SAFETY: as for the other items.
            unsafe {
                item.setTarget(Some(self));
                item.setAction(Some(sel!(press:)));
            }
            item.setAutovalidates(false);
            self.dress_tab(&item, tab, header.disabled);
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
        let kind = identifier.to_string();
        if kind.starts_with(ROOM) || kind.starts_with(TOGGLE) {
            let view = self.view_of(identifier);
            if kind.starts_with(TOGGLE) {
                view.setButtonType(NSButtonType::PushOnPushOff);
            }
            item.setView(Some(&view));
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

    /// The `»` menu shows copies of the entries. The system keeps them from one
    /// time to the next, so they get here what changed. It takes their state
    /// away after it told that the menu opens.
    fn renew(&self, menu: &NSMenu) {
        let Some(inner) = self.inner() else {
            return;
        };
        let items = inner.toolbar.items();
        let mut states = Vec::new();
        for copy in menu.itemArray() {
            // A menu that its button opens itself, and not a copy.
            if MenuOrigin::of(&copy).is_some() {
                continue;
            }
            if let Some(menu) = copy.submenu() {
                let origin = menu.itemArray().iter().find_map(|it| MenuOrigin::of(&it));
                let origin = origin.as_ref().map(|it| it.ivars());
                let origin = origin.filter(|it| it.inner.ptr_eq(&Rc::downgrade(&inner)));
                if let Some(origin) = origin {
                    self.renew_opening(&copy, &origin.name, &inner.wanted());
                }
                continue;
            }
            let item = copy.representedObject();
            let item = item.and_then(|it| it.downcast::<NSToolbarItem>().ok());
            let Some(item) = item.filter(|it| items.containsObject(it)) else {
                continue;
            };
            copy.setTitle(&item.label());
            copy.setImage(item.image().as_deref());
            if let Some(entry) = item.menuFormRepresentation() {
                states.push((copy, entry.state()));
            }
        }
        if states.is_empty() {
            return;
        }
        let set = RcBlock::new(move || {
            for (copy, state) in &states {
                copy.setState(*state);
            }
        });
        // SAFETY: a constant of Foundation. The block runs on this thread.
        unsafe {
            let modes = NSArray::from_slice(&[NSRunLoopCommonModes]);
            NSRunLoop::mainRunLoop().performInModes_block(&modes, &set);
        }
    }

    /// The same for what opens a menu.
    fn renew_opening(&self, copy: &NSMenuItem, name: &str, header: &Header) {
        let title = header.title.as_ref().filter(|_| name == TITLE);
        let button = header.buttons().find(|it| it.id == name);
        let (label, opens, off) = match (title, button) {
            (Some(it), _) => (&it.name, &it.opens, header.disabled),
            (None, Some(it)) => (&it.label, &it.opens, it.is_off(header.disabled)),
            (None, None) => return,
        };
        if let Some(entries) = &opens.menu {
            copy.setTitle(&NSString::from_str(label));
            copy.setSubmenu(Some(&self.menu(name, entries, off)));
        }
    }

    /// What stands for an item with a view of its own in the `»` menu of a
    /// narrow toolbar. The entry that the system makes for one would send the
    /// action of the view with itself in place of the view.
    fn entry(&self, name: &str, label: &NSString, disabled: bool) -> Retained<NSMenuItem> {
        let entry = NSMenuItem::new(self.mtm());
        entry.setTitle(label);
        entry.setEnabled(!disabled);
        if !disabled {
            // SAFETY: as for the items; `pressEntry:` expects a string.
            unsafe {
                entry.setRepresentedObject(Some(&NSString::from_str(name)));
                entry.setTarget(Some(self));
                entry.setAction(Some(sel!(pressEntry:)));
            }
        }
        entry
    }

    fn dress_segments(&self, item: &NSToolbarItem, segments: &HeaderSegments, disabled: bool) {
        let view = item.view().and_then(|it| it.downcast().ok());
        let (Some(view), Some(inner)) = (view, self.inner()) else {
            return;
        };
        let view: Retained<NSSegmentedControl> = view;
        let label = NSString::from_str(&segments.label);
        item.setLabel(&label);
        item.setEnabled(!disabled);
        view.setAccessibilityLabel(Some(&label));
        view.setTrackingMode(match segments.chosen {
            Some(_) => NSSegmentSwitchTracking::SelectOne,
            None => NSSegmentSwitchTracking::Momentary,
        });
        view.setSegmentCount(segments.parts.len() as isize);
        // For the `»` menu.
        let menu = NSMenu::new(self.mtm());
        menu.setAutoenablesItems(false);
        for (at, part) in segments.parts.iter().enumerate() {
            let is_off = part.is_off(disabled);
            let name = NSString::from_str(&part.label);
            let entry = self.entry(&part.id, &name, is_off);
            if segments.chosen.as_ref() == Some(&part.id) {
                entry.setState(NSControlStateValueOn);
            }
            menu.addItem(&entry);
            let at = at as isize;
            let image = part.icon.as_ref();
            let image = image.and_then(|it| symbol::image(it, &part.label, 18., &*inner.assets));
            view.setImage_forSegment(image.as_deref(), at);
            let has_words = part.worded || image.is_none();
            view.setLabel_forSegment(if has_words { &name } else { ns_string!("") }, at);
            view.setEnabled_forSegment(!is_off, at);
            let tip = (!has_words || part.tip.is_some()).then(|| part.tooltip());
            let tip = tip.map(|it| NSString::from_str(&it));
            view.setToolTip_forSegment(tip.as_deref(), at);
        }
        choose(&view, segments);
        let all = NSMenuItem::new(self.mtm());
        all.setTitle(&label);
        all.setEnabled(!disabled);
        all.setSubmenu(Some(&menu));
        item.setMenuFormRepresentation(Some(&all));
    }

    fn dress_tab(&self, item: &NSToolbarItem, tab: &HeaderTab, disabled: bool) {
        let assets = self.inner().map(|it| it.assets.clone());
        let image = assets.and_then(|it| symbol::of_tab(&tab.icon, &tab.label, &*it));
        item.setImage(image.as_deref());
        item.setLabel(&NSString::from_str(&tab.label));
        item.setEnabled(!disabled);
    }

    fn dress_search(item: &NSSearchToolbarItem, search: &HeaderSearch, disabled: bool) {
        let label = NSString::from_str(&search.label);
        let field = item.searchField();
        field.setPlaceholderString(Some(&NSString::from_str(&search.placeholder)));
        field.setAccessibilityLabel(Some(&label));
        field.setEnabled(!disabled);
        item.setLabel(&label);
        item.setEnabled(!disabled);
    }

    /// Gives the view of an item its look, and with `room` the width that it
    /// has with that label.
    fn dress_view(
        view: &NSButton,
        button: &HeaderButton,
        room: Option<&str>,
        image: Option<&NSImage>,
    ) {
        view.setImage(image);
        view.setToolTip(Some(&NSString::from_str(&button.tooltip())));
        let label = NSString::from_str(&button.label);
        view.setAccessibilityLabel(Some(&label));
        view.setImagePosition(match (image, button.worded) {
            (None, _) => NSCellImagePosition::NoImage,
            (Some(_), false) => NSCellImagePosition::ImageOnly,
            (Some(_), true) => NSCellImagePosition::ImageLeading,
        });
        let Some(room) = room else {
            return view.setTitle(&label);
        };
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
        view.setTitle(&label);
    }

    /// Gives an item the look of its button.
    fn dress(&self, item: &NSToolbarItem, button: &HeaderButton, disabled: bool) {
        let off = button.is_off(disabled);
        let label = NSString::from_str(&button.label);
        let assets = self.inner().map(|it| it.assets.clone());
        let shown = match button.ring {
            Some(ring) => symbol::picture(&ring.file(), f64::from(progress::FILE)),
            None => {
                let icon = button.icon.as_ref().zip(assets);
                icon.and_then(|(icon, it)| symbol::image(icon, &button.label, 18., &*it))
            }
        };
        let view = item.view().and_then(|it| it.downcast::<NSButton>().ok());
        if let Some(view) = &view {
            Self::dress_view(view, button, button.room.as_deref(), shown.as_deref());
            view.setEnabled(!off);
            let entry = self.entry(&button.id, &label, off);
            entry.setImage(shown.as_deref());
            entry.setState(match button.pressed {
                Some(true) => NSControlStateValueOn,
                _ => NSControlStateValueOff,
            });
            item.setMenuFormRepresentation(Some(&entry));
        }
        item.setImage(shown.as_deref());
        item.setLabel(&label);
        item.setToolTip(Some(&NSString::from_str(&button.tooltip())));
        item.setTitle(if button.worded {
            &label
        } else {
            ns_string!("")
        });
        item.setEnabled(!off);
        let badge = match (button.badge, button.marked) {
            (0, false) => None,
            (0, true) => Some(NSItemBadge::indicatorBadge()),
            (count, _) => Some(NSItemBadge::badgeWithCount(count as isize)),
        };
        item.setBadge(badge.as_deref());
        if let (Some(entries), Some(item)) =
            (&button.opens.menu, item.downcast_ref::<NSMenuToolbarItem>())
        {
            item.setMenu(&self.menu(&button.id, entries, off));
        }
    }

    fn dress_title(&self, item: &NSToolbarItem, title: &HeaderTitle, disabled: bool) {
        let mtm = self.mtm();
        let inner = self.inner();
        let is_away = inner.as_ref().is_some_and(|it| !it.window.isMainWindow());
        let indent = inner.map_or(0., |it| it.wanted().title_indent());
        let fades = !title.opens.is_none() || indent > 0.;
        let text = title_text(title, is_away && fades, indent);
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
            button.setContentTintColor(Some(&arrow_color(is_away)));
            button.setImagePosition(NSCellImagePosition::ImageTrailing);
            // SAFETY: as for the other items.
            unsafe {
                button.setTarget(Some(self));
                button.setAction(Some(sel!(pressTitle:)));
            }
            let entry = match &title.opens.menu {
                Some(entries) => {
                    let entry = NSMenuItem::new(mtm);
                    entry.setTitle(&label);
                    entry.setSubmenu(Some(&self.menu(TITLE, entries, disabled)));
                    entry
                }
                None => self.entry(TITLE, &label, disabled),
            };
            item.setMenuFormRepresentation(Some(&entry));
            button.into_super().into_super()
        };
        view.widthAnchor()
            .constraintLessThanOrEqualToConstant(TITLE_WIDTH)
            .setActive(true);
        if indent > 0. {
            // The view does not count it as a part of its width. In a narrow
            // window it gives way.
            let width = view.intrinsicContentSize().width + indent;
            let width = view.widthAnchor().constraintEqualToConstant(width);
            width.setPriority(NSLayoutPriorityDragThatCannotResizeWindow);
            width.setActive(true);
        }
        item.setView(Some(&view));
    }

    /// The `»` menu of a narrow toolbar opens the menu of what is `off` all the
    /// same, so its entries are off too.
    fn menu(&self, name: &str, entries: &Rc<Vec<Entry>>, off: bool) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let inner = self.inner();
        let origin = Origin {
            inner: inner.as_ref().map(Rc::downgrade).unwrap_or_default(),
            name: name.to_owned().into(),
            entries: entries.clone(),
        };
        let origin = MenuOrigin::new(origin, mtm);
        let assets = inner.map_or_else(|| Arc::new(Icons) as Arc<_>, |it| it.assets.clone());
        let wire = |item: &NSMenuItem| {
            // SAFETY: this object has the method, with an entry as its argument.
            unsafe {
                item.setRepresentedObject(Some(&origin));
                item.setTarget(Some(self));
                item.setAction(Some(sel!(choose:)));
            }
        };
        let menu = menu::build(entries, &wire, &*assets, mtm);
        if entries.is_empty() {
            // Tells what the menu is of.
            let entry = NSMenuItem::new(mtm);
            entry.setHidden(true);
            menu.addItem(&entry);
        }
        for entry in menu.itemArray() {
            // SAFETY: any object will do.
            unsafe { entry.setRepresentedObject(Some(&origin)) };
            if off {
                entry.setEnabled(false);
            }
        }
        menu
    }
}

/// The panel that the app wants.
#[derive(Clone)]
struct Target {
    name: SharedString,
    close: Act,
    /// Whether it stays open when the user presses beside it.
    stays: bool,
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

pub(super) fn on_screen(view: &NSView) -> Option<NSRect> {
    let bounds = view.convertRect_toView(view.bounds(), None);
    view.window().map(|it| it.convertRectToScreen(bounds))
}

/// The button in `view` that `is_it`.
fn button_in(view: &NSView, is_it: &dyn Fn(&NSButton) -> bool) -> Option<Retained<NSView>> {
    view.subviews().iter().find_map(
        |it| match it.downcast_ref::<NSButton>().is_some_and(is_it) {
            true => Some(it),
            false => button_in(&it, is_it),
        },
    )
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
    /// Whether the window was active when the title was last drawn.
    was_active: Cell<bool>,
    search: Search,
    /// How much of the veil of a sheet is there, and in which colour.
    dim: Cell<Option<(f32, Hsla)>>,
    veil: RefCell<Option<Veil>>,
    covered: RefCell<Covered>,
}

/// The search field, whose text and keyboard the editor of the toolkit has to
/// follow, and the other way round.
struct Search {
    /// Has the keyboard in the toolkit while the field has that of the window.
    /// The editor itself would take keys that are for the field.
    focus: FocusHandle,
    /// The editor of the field that the toolbar shows.
    input: RefCell<Option<Entity<InputState>>>,
    /// What had the keyboard before.
    before: RefCell<Option<WeakFocusHandle>>,
    /// The text that both have.
    text: RefCell<String>,
    /// Whether the field had the keyboard when it was last looked at.
    is_active: Cell<bool>,
    /// Whether the field is on its way to the keyboard, and with which text
    /// that began.
    opens: RefCell<Option<String>>,
    /// The keys that came in the meantime.
    held: RefCell<Vec<Retained<NSEvent>>>,
}

/// The header of one window.
#[derive(Clone)]
pub(crate) struct Bar(Rc<Inner>);

thread_local! {
    /// The number of toolbars so far.
    static COUNT: Cell<usize> = const { Cell::new(0) };
    static BARS: RefCell<Vec<Weak<Inner>>> = const { RefCell::new(Vec::new()) };
}

/// Dims the toolbar of a window for a sheet, as long as this is there.
pub(crate) struct Dim(Weak<Inner>);

impl Dim {
    pub fn of(window: &Window) -> Option<Self> {
        let view = menu::view_of(window)?;
        BARS.with(|all| {
            let all = all.borrow();
            let is_it = |it: &&Weak<Inner>| it.upgrade().is_some_and(|it| it.view == view);
            all.iter().rfind(is_it).cloned().map(Self)
        })
    }

    pub fn is_there(&self) -> bool {
        self.0.strong_count() > 0
    }

    /// Returns what the veil of the toolkit has to leave out.
    pub fn show(&self, strength: f32, color: Hsla) -> Covered {
        let Some(inner) = self.0.upgrade() else {
            return Covered::default();
        };
        inner.dim.set(Some((strength, color)));
        if let Some(veil) = &*inner.veil.borrow() {
            veil.fade(strength);
        }
        inner.sync_later();
        inner.covered.borrow().clone()
    }
}

impl Drop for Dim {
    fn drop(&mut self) {
        if let Some(inner) = self.0.upgrade() {
            inner.dim.take();
            if let Some(veil) = &*inner.veil.borrow() {
                veil.fade(0.);
            }
            inner.sync_later();
        }
    }
}

impl Bar {
    /// Nothing of the window changes before [`Self::show`].
    pub fn new(window: &Window, cx: &App) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let view = menu::view_of(window)?;
        // The system gives toolbars of one name the same items and the same way
        // to show them, and those of two windows differ.
        let number = COUNT.with(|it| it.replace(it.get() + 1));
        let name = NSString::from_str(&format!("gpui-lamina-{number}"));
        let toolbar = NSToolbar::initWithIdentifier(NSToolbar::alloc(mtm), &name);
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
            was_active: Cell::default(),
            search: Search {
                focus: cx.focus_handle(),
                input: RefCell::default(),
                before: RefCell::default(),
                text: RefCell::default(),
                is_active: Cell::default(),
                opens: RefCell::default(),
                held: RefCell::default(),
            },
            dim: Cell::default(),
            veil: RefCell::default(),
            covered: RefCell::default(),
        });
        BARS.with(|all| {
            let mut all = all.borrow_mut();
            all.retain(|it| it.strong_count() > 0);
            all.push(Rc::downgrade(&inner));
        });
        *inner.delegate.ivars().inner.borrow_mut() = Rc::downgrade(&inner);
        // SAFETY: the method takes a notification, and the system forgets an
        // observer that is gone.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                &inner.delegate,
                sel!(menuOpens:),
                Some(NSMenuDidBeginTrackingNotification),
                None,
            );
        }
        Some(Self(inner))
    }

    /// What stands for the search field in the toolkit.
    pub fn search(&self, search: Option<&HeaderSearch>, window: &Window, cx: &App) -> Option<Div> {
        let own = &self.0.search;
        let input = search?.input.read(cx).focus_handle(cx);
        if let Some(focus) = window.focused(cx)
            && focus != own.focus
            && focus != input
        {
            *own.before.borrow_mut() = Some(focus.downgrade());
        }
        let undo = |again: bool| {
            let inner = Rc::downgrade(&self.0);
            move || {
                if let Some(inner) = inner.upgrade() {
                    inner.undo(again);
                    // The field does not say that its text is another one.
                    inner.later(Inner::typed);
                }
            }
        };
        let (undo, redo) = (undo(false), undo(true));
        Some(
            div()
                .absolute()
                .size_0()
                .track_focus(&own.focus)
                .on_action(move |_: &input::Undo, _, _| undo())
                .on_action(move |_: &input::Redo, _, _| redo()),
        )
    }

    /// Makes the toolbar show `header`, and returns how much of the window
    /// is under it.
    pub fn show(&self, header: Header) -> Pixels {
        if self.0.built.borrow().is_none() && header.tabs.is_some() {
            self.0.height.set(px(TABS_HEIGHT));
        }
        *self.0.wanted.borrow_mut() = Rc::new(header);
        self.0.sync_later();
        self.0.height.get()
    }

    /// The button whose panel is open, and what closes that panel.
    pub fn point_at(&self, panel: Option<(SharedString, Act, bool)>) {
        let mut target = self.0.target.borrow_mut();
        *target = panel.map(|(name, close, stays)| Target {
            size: target
                .as_ref()
                .filter(|it| it.name == name)
                .and_then(|it| it.size),
            name,
            close,
            stays,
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
            // A field that is turned off with the keyboard would leave it with
            // nothing, and what is typed would go astray.
            Some(built) if wanted.disabled && self.is_searching() => {
                self.search.opens.take();
                self.window.makeFirstResponder(Some(&self.view));
                self.follow_keyboard_later();
                self.change(&built, &wanted);
            }
            Some(built) => self.change(&built, &wanted),
        }
        self.settle(&wanted);
        self.sync_search(&wanted);
        let covered = self.view.frame().size.height - self.window.contentLayoutRect().size.height;
        let height = px(covered.max(0.) as f32);
        let resized = self.height.replace(height) != height;
        let is_dimmed = self.sync_veil();
        if self.sync_panel() || resized || is_dimmed {
            self.redraw();
        }
    }

    fn start(self: &Rc<Self>) {
        self.toolbar
            .setDelegate(Some(ProtocolObject::from_ref(&*self.delegate)));
        self.style(&self.wanted());
        self.window.setToolbar(Some(&self.toolbar));
        let inner = Rc::downgrade(self);
        let watch = RcBlock::new(move |event: NonNull<NSEvent>| {
            if let Some(inner) = inner.upgrade() {
                // SAFETY: AppKit gives an event that lives through the call.
                let it = unsafe { event.as_ref() };
                if it.r#type() != NSEventType::KeyDown {
                    inner.pressed(it);
                } else if inner.hold(it) {
                    return std::ptr::null_mut();
                }
            }
            event.as_ptr()
        });
        let presses = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown;
        let all = presses | NSEventMask::KeyDown;
        // SAFETY: the block returns the event that it got, or none.
        let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(all, &watch) };
        *self.monitor.borrow_mut() = monitor;
    }

    fn style(&self, wanted: &Header) {
        let (mode, style, title) = match wanted.tabs {
            Some(_) => (
                NSToolbarDisplayMode::IconAndLabel,
                NSWindowToolbarStyle::Preference,
                NSWindowTitleVisibility::Visible,
            ),
            None => (
                NSToolbarDisplayMode::IconOnly,
                NSWindowToolbarStyle::Unified,
                NSWindowTitleVisibility::Hidden,
            ),
        };
        self.toolbar.setDisplayMode(mode);
        self.window.setToolbarStyle(style);
        self.window.setTitleVisibility(title);
        self.centre(wanted);
    }

    fn centre(&self, wanted: &Header) {
        let title = wanted.title.as_ref().filter(|it| it.centered);
        let middle = match (&wanted.middle, title) {
            _ if wanted.tabs.is_some() => None,
            (Some(it), _) => Some(format!("{SEGMENTS}{}", it.id)),
            (None, title) => title.map(title_identifier),
        };
        let middle = middle.map(|it| NSString::from_str(&it));
        let middle = NSSet::from_retained_slice(middle.as_slice());
        self.toolbar.setCenteredItemIdentifiers(&middle);
    }

    /// Puts right what a press changed by itself: the system turns a button on
    /// and chooses a tab, whether the app does so or not.
    fn settle(&self, wanted: &Header) {
        if let Some(tabs) = &wanted.tabs {
            let chosen = NSString::from_str(&format!("{TAB}{}", tabs.chosen));
            if self.toolbar.selectedItemIdentifier().as_deref() != Some(&*chosen) {
                self.toolbar.setSelectedItemIdentifier(Some(&chosen));
            }
            let name = NSString::from_str(&wanted.name_over(tabs));
            if self.window.title() != name {
                self.window.setTitle(&name);
            }
        }
        let is_beside = matches!(wanted.start, Start::Beside(..));
        // The system draws what is on a bar that is clear in other colours, and
        // no line under it. The toolkit makes it clear again after full screen.
        let is_clear = wanted.line.is_some() && !self.is_in_full_screen();
        if is_beside && self.window.titlebarAppearsTransparent() != is_clear {
            self.window.setTitlebarAppearsTransparent(is_clear);
        }
        let is_active = self.window.isMainWindow();
        if self.was_active.replace(is_active) != is_active
            && let Some(title) = &wanted.title
            && (is_beside || !title.opens.is_none())
        {
            self.fade_title(title, !is_active, wanted.title_indent());
        }
        for item in self.toolbar.items() {
            let identifier = item.itemIdentifier().to_string();
            if identifier == SIDEBAR {
                Delegate::dress_sidebar(&item, wanted);
            }
            if let Some(name) = identifier.strip_prefix(SEGMENTS)
                && let Some(segments) = wanted.all_segments().find(|it| it.id == name)
                && let Some(view) = item.view().and_then(|it| it.downcast().ok())
            {
                choose(&view, segments);
            }
            let Some(name) = identifier.strip_prefix(TOGGLE) else {
                continue;
            };
            let button = wanted.buttons().find(|it| it.id == name);
            let view = item.view().and_then(|it| it.downcast::<NSButton>().ok());
            if let (Some(view), Some(is_on)) = (view, button.and_then(|it| it.pressed)) {
                let state = match is_on {
                    true => NSControlStateValueOn,
                    false => NSControlStateValueOff,
                };
                if view.state() != state {
                    view.setState(state);
                }
            }
        }
    }

    fn fade_title(&self, title: &HeaderTitle, faded: bool, indent: f64) {
        let items = self.toolbar.items();
        let item = items
            .iter()
            .find(|it| name_of(&it.itemIdentifier()) == TITLE);
        let Some(view) = item.and_then(|it| it.view()) else {
            return;
        };
        let text = title_text(title, faded, indent);
        if let Some(view) = view.downcast_ref::<NSButton>() {
            view.setAttributedTitle(&text);
            view.setContentTintColor(Some(&arrow_color(faded)));
        } else if let Some(view) = view.downcast_ref::<NSTextField>() {
            view.setAttributedStringValue(&text);
        }
    }

    fn search_item(&self) -> Option<Retained<NSSearchToolbarItem>> {
        self.toolbar
            .items()
            .iter()
            .find_map(|it| it.downcast::<NSSearchToolbarItem>().ok())
    }

    /// Gives the field the text and the keyboard that the app gave its editor.
    fn sync_search(self: &Rc<Self>, wanted: &Header) {
        let (Some(search), Some(item)) = (&wanted.search, self.search_item()) else {
            return self.lose_search();
        };
        let old = self.search.input.replace(Some(search.input.clone()));
        if let Some(old) = old.filter(|it| *it != search.input)
            && self.search.is_active.replace(false)
        {
            let _ = self.cx.clone().update(|_, cx| leave(&old, cx));
            // The field still has the keyboard, now for the other one.
            self.follow_keyboard_later();
        }
        let field = item.searchField();
        let own = self.search.focus.clone();
        let input = search.input.clone();
        let state = self.cx.clone().update(|window, cx| {
            let text = input.read(cx).value();
            let focus = input.read(cx).focus_handle(cx);
            (text, focus.is_focused(window), own.is_focused(window))
        });
        let Ok((text, is_wanted, is_ours)) = state else {
            return;
        };
        if *self.search.text.borrow() != *text {
            *self.search.text.borrow_mut() = text.to_string();
            field.setStringValue(&NSString::from_str(&text));
        }
        let is_active = field.currentEditor().is_some();
        let opens = self.search.opens.borrow().is_some();
        if is_wanted {
            if opens {
                return;
            }
            if wanted.disabled {
                return;
            }
            if !is_active {
                return self.open_search(&item);
            }
            // SAFETY: the field uses no sender.
            unsafe { field.selectText(None) };
            // The window has the keyboard later if it is not active now, and
            // the field then.
            self.follow_keyboard_later();
        } else if !opens && is_active && self.search.is_active.get() && !is_ours {
            // The app gave the keyboard to something else.
            self.window.makeFirstResponder(Some(&self.view));
        }
    }

    /// Lets the field open and get the keyboard.
    fn open_search(self: &Rc<Self>, item: &NSSearchToolbarItem) {
        let text = self.search.text.borrow().clone();
        *self.search.opens.borrow_mut() = Some(text);
        item.beginSearchInteraction();
        self.wait_for_field();
    }

    /// Keeps a key for the field while that is on its way to the keyboard. It
    /// would be lost, as nothing has the keyboard then. Shortcuts go on.
    fn hold(self: &Rc<Self>, event: &NSEvent) -> bool {
        let shortcut = NSEventModifierFlags::Command | NSEventModifierFlags::Control;
        if event.modifierFlags().intersects(shortcut)
            || event.window(self.window.mtm()).as_ref() != Some(&self.window)
        {
            return false;
        }
        let (Some(item), (is_wanted, is_ours)) = (self.search_item(), self.search_focus()) else {
            return false;
        };
        let opens = self.search.opens.borrow().is_some();
        // One that comes after others that wait has to wait, too.
        let is_there = self.search.held.borrow().is_empty() && self.is_searching();
        if is_there || !(is_wanted || opens && is_ours) || self.wanted().disabled {
            return false;
        }
        self.search.held.borrow_mut().push(event.retain());
        if !opens {
            // The app asked for it since the last frame.
            self.open_search(&item);
        }
        true
    }

    /// Gives the keys that waited to the field, before all that come next. They
    /// take the usual way, so that an input method gets them, too.
    fn release(&self) {
        let app = NSApplication::sharedApplication(self.window.mtm());
        for event in self.search.held.take().iter().rev() {
            app.postEvent_atStart(event, true);
        }
    }

    /// Follows a field that opens. It gets its editor when it is wide enough,
    /// and one that got it before that can lose it on the way. So it is asked
    /// again once it no longer grows.
    fn wait_for_field(self: &Rc<Self>) {
        const LOOK: Duration = Duration::from_millis(30);
        const LOOKS: usize = 40;
        /// It stands still for so long before it grows at the most.
        const STILL: usize = 5;
        let inner = Rc::downgrade(self);
        self.cx
            .spawn(async move |cx| {
                let (mut width, mut still) = (0., 0);
                for _ in 0..LOOKS {
                    cx.background_executor().timer(LOOK).await;
                    let Some(inner) = inner.upgrade() else {
                        return;
                    };
                    let Some(item) = inner.search_item() else {
                        break;
                    };
                    if inner.search.opens.borrow().is_none() {
                        inner.search.held.take();
                        return;
                    }
                    let field = item.searchField();
                    let now = field.frame().size.width;
                    still = if now == width { still + 1 } else { 0 };
                    width = now;
                    let is_active = field.currentEditor().is_some();
                    let is_wanted = inner.is_search_wanted();
                    if !is_wanted {
                        // The app gave the keyboard to something else.
                        inner.search.held.take();
                        if is_active {
                            inner.window.makeFirstResponder(Some(&inner.view));
                        }
                    } else if is_active {
                        inner.follow_keyboard();
                        inner.release();
                    }
                    if still >= STILL {
                        if is_active || !is_wanted {
                            break;
                        }
                        still = 0;
                        inner.search_again(&field);
                    }
                }
                if let Some(inner) = inner.upgrade() {
                    inner.search.held.take();
                    if inner.search.opens.take().is_some() {
                        inner.follow_keyboard();
                    }
                }
            })
            .detach();
    }

    /// Whether the field has the keyboard of the window.
    fn is_searching(&self) -> bool {
        let item = self.search_item();
        item.is_some_and(|it| it.searchField().currentEditor().is_some())
    }

    /// Whether the field has the keyboard for the toolkit, or is to get it.
    fn is_search_wanted(&self) -> bool {
        let (is_wanted, is_ours) = self.search_focus();
        is_wanted || is_ours
    }

    /// Whether the editor of the toolkit has its keyboard, so that the field is
    /// to get it, and whether what stands for the field has it.
    fn search_focus(&self) -> (bool, bool) {
        let input = self.search.input.borrow().clone();
        let focus = self.cx.clone().update(|window, cx| {
            let input = input.map(|it| it.read(cx).focus_handle(cx));
            let is_wanted = input.is_some_and(|it| it.is_focused(window));
            (is_wanted, self.search.focus.is_focused(window))
        });
        focus.unwrap_or_default()
    }

    /// Gives the keyboard to a field that lost it while it opened. What was
    /// typed since then stays.
    fn search_again(&self, field: &NSSearchField) {
        // SAFETY: the field uses no sender.
        unsafe { field.selectText(None) };
        let began = self.search.opens.borrow().clone();
        let text = field.stringValue();
        if began.is_some_and(|it| it != text.to_string())
            && let Some(editor) = field.currentEditor()
        {
            editor.setSelectedRange(NSRange::new(text.length(), 0));
        }
    }

    /// The field went. If it had the keyboard, no one tells the app or gives
    /// the keyboard back.
    fn lose_search(&self) {
        let input = self.search.input.take();
        self.search.text.borrow_mut().clear();
        let opened = self.search.opens.take().is_some();
        let was_active = self.search.is_active.replace(false);
        if !was_active && !opened {
            return;
        }
        let own = &self.search.focus;
        let _ = self.cx.clone().update(|window, cx| {
            let wanted = input.as_ref().map(|it| it.read(cx).focus_handle(cx));
            let wanted = opened && wanted.is_some_and(|it| it.is_focused(window));
            if wanted || own.is_focused(window) {
                self.focus_before(window, cx);
            }
            if let Some(input) = input.filter(|_| was_active) {
                leave(&input, cx);
            }
            window.refresh();
        });
        self.window.makeFirstResponder(Some(&self.view));
    }

    /// Gives the keyboard in the toolkit back to what had it before the field.
    fn focus_before(&self, window: &mut Window, cx: &mut App) {
        focus_before(self.search.before.borrow().as_ref(), window, cx);
    }

    /// The field has another text.
    fn typed(&self) {
        let wanted = self.wanted();
        let (Some(search), Some(item)) = (&wanted.search, self.search_item()) else {
            return;
        };
        let text = item.searchField().stringValue().to_string();
        if *self.search.text.borrow() == text {
            return;
        }
        if !self.search.is_active.get() {
            // The app hears of the keyboard before it hears of the text.
            self.follow_keyboard();
        }
        *self.search.text.borrow_mut() = text.clone();
        let _ = self.cx.clone().update(|window, cx| {
            // As typed, so the app hears of it.
            let set = |input: &mut InputState, cx: &mut Context<InputState>| {
                input.replace_all(text, window, cx);
            };
            search.input.update(cx, set);
        });
    }

    /// Gives the keys that a field of one line has no use for to the app, as
    /// the editor of the toolkit does. Returns whether something took it.
    fn command(&self, command: Sel) -> bool {
        let wanted = self.wanted();
        let Some(search) = &wanted.search else {
            return false;
        };
        let is_enter = command == sel!(insertNewline:);
        let key = if is_enter {
            "enter"
        } else if command == sel!(moveUp:) {
            "up"
        } else if command == sel!(moveDown:) {
            "down"
        } else if command == sel!(scrollPageUp:) || command == sel!(pageUp:) {
            "pageup"
        } else if command == sel!(scrollPageDown:) || command == sel!(pageDown:) {
            "pagedown"
        } else if command == sel!(cancelOperation:) && self.search.text.borrow().is_empty() {
            "escape"
        } else {
            return false;
        };
        let taken = self.cx.clone().update(|window, cx| {
            if is_enter {
                search.input.update(cx, |_, cx| {
                    cx.emit(InputEvent::PressEnter {
                        secondary: false,
                        shift: false,
                    });
                });
            }
            let stroke = Keystroke::parse(key).ok();
            stroke.is_some_and(|it| window.dispatch_keystroke(it, cx))
        });
        // The field would do nothing but say it again.
        key == "escape" || taken.unwrap_or_default()
    }

    fn undo(&self, again: bool) {
        let field = self.search_item().map(|it| it.searchField());
        let editor = field.and_then(|it| it.currentEditor());
        let Some(manager) = editor.and_then(|it| it.undoManager()) else {
            return;
        };
        match again {
            true => manager.redo(),
            false => manager.undo(),
        }
    }

    /// The field may still be about to get or to lose the keyboard.
    fn follow_keyboard_later(self: &Rc<Self>) {
        self.later(Self::follow_keyboard);
    }

    /// Does it on a later turn, when the toolkit is not at work.
    fn later(self: &Rc<Self>, work: fn(&Self)) {
        let inner = Rc::downgrade(self);
        self.cx
            .spawn(async move |_| {
                if let Some(inner) = inner.upgrade() {
                    work(&inner);
                }
            })
            .detach();
    }

    fn follow_keyboard(&self) {
        let wanted = self.wanted();
        let (Some(search), Some(item)) = (&wanted.search, self.search_item()) else {
            return;
        };
        let is_active = item.searchField().currentEditor().is_some();
        // On its way it is not there yet, or the app has given the keyboard to
        // something else since, which gets it back then.
        if self.search.opens.borrow().is_some() && !(is_active && self.is_search_wanted()) {
            return;
        }
        let was_active = self.search.is_active.replace(is_active);
        let (own, input) = (&self.search.focus, &search.input);
        let _ = self.cx.clone().update(|window, cx| {
            if is_active {
                let all = &mut cx.default_global::<Active>().0;
                all.insert(input.entity_id(), own.downgrade());
                if !own.is_focused(window) {
                    window.focus(own, cx);
                }
            } else if was_active && own.is_focused(window) {
                self.focus_before(window, cx);
            }
            if is_active != was_active {
                input.update(cx, |_, cx| {
                    cx.emit(match is_active {
                        true => InputEvent::Focus,
                        false => InputEvent::Blur,
                    });
                });
                window.refresh();
            }
        });
        // Nothing has the keyboard after the field let it go.
        let holder = self.window.firstResponder();
        let is_window = holder.is_some_and(|it| it.downcast_ref::<NSWindow>().is_some());
        if was_active && !is_active && is_window {
            self.window.makeFirstResponder(Some(&self.view));
        }
    }

    fn change(&self, built: &Header, wanted: &Header) {
        if built.tabs.is_some() != wanted.tabs.is_some() {
            self.style(wanted);
        }
        if !built.is_built_like(wanted) {
            self.toolbar
                .setItemIdentifiers(&self.delegate.identifiers());
            self.centre(wanted);
        }
        let all = built.disabled != wanted.disabled;
        if let Some(tabs) = &wanted.tabs {
            for item in self.toolbar.items() {
                let name = name_of(&item.itemIdentifier());
                if let Some(tab) = tabs.all.iter().find(|it| it.id == name) {
                    self.delegate.dress_tab(&item, tab, wanted.disabled);
                }
            }
            return;
        }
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
            if let (Some(search), Some(item)) =
                (&wanted.search, item.downcast_ref::<NSSearchToolbarItem>())
            {
                Delegate::dress_search(item, search, wanted.disabled);
                continue;
            }
            if let Some(segments) = wanted.all_segments().find(|it| it.id == name) {
                let old = built.all_segments().find(|it| it.id == name);
                if all || !old.is_some_and(|it| it.looks_like(segments)) {
                    self.delegate
                        .dress_segments(&item, segments, wanted.disabled);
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

    /// Lays the veil over the toolbar and the title bar, and returns whether it
    /// covers something else now. As under a sheet of the system, the buttons
    /// of the window stay as they are.
    fn sync_veil(&self) -> bool {
        let close = self
            .window
            .standardWindowButton(NSWindowButton::CloseButton);
        // SAFETY: a view is in the window longer than this call.
        let bar = close.and_then(|it| unsafe { it.superview()?.superview() });
        let (Some((strength, tone)), Some(bar)) = (self.dim.get(), bar) else {
            self.veil.take();
            return self.covered.take() != Covered::default();
        };
        let mut veil = self.veil.borrow_mut();
        // The toolbar goes to another window in full screen.
        if !veil.as_ref().is_some_and(|it| it.is_over(&bar)) {
            veil.take();
        }
        let veil = veil.get_or_insert_with(|| Veil::new(&bar, color(tone), self.delegate.mtm()));
        let whole = |it: NSRect| {
            bar.backingAlignedRect_options(it, NSAlignmentOptions::AlignAllEdgesOutward)
        };
        let mut holes = Vec::new();
        // They are away in full screen, but not hidden.
        let has_buttons = !self.is_in_full_screen();
        for kind in [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            let button = self.window.standardWindowButton(kind);
            if let Some(button) = button.filter(|it| has_buttons && !it.isHidden()) {
                let place = bar.convertRect_fromView(button.bounds(), Some(&button));
                holes.push(whole(place));
            }
        }
        let covered = self.covered_by(&bar, &holes);
        veil.dress(color(tone), holes);
        veil.fade(strength);
        *self.covered.borrow_mut() != covered && {
            *self.covered.borrow_mut() = covered;
            true
        }
    }

    /// The same places in the view of the toolkit.
    fn covered_by(&self, bar: &NSView, holes: &[NSRect]) -> Covered {
        let (Some(frame), Some(view)) = (bar.window(), on_screen(&self.view)) else {
            return Covered::default();
        };
        let top = view.origin.y + view.size.height;
        let place = |it: NSRect| {
            let it = frame.convertRectToScreen(bar.convertRect_toView(it, None));
            let origin = point(
                px((it.origin.x - view.origin.x) as f32),
                px((top - it.origin.y - it.size.height) as f32),
            );
            let size = size(px(it.size.width as f32), px(it.size.height as f32));
            Bounds { origin, size }
        };
        Covered {
            height: place(bar.bounds()).bottom().max(px(0.)),
            holes: holes.iter().map(|it| place(*it)).collect(),
        }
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
        // In full screen it is in another window.
        let content = frame.parentWindow()?.contentView()?;
        // SAFETY: a view is in the window longer than this call.
        let root = unsafe { content.superview() }?;
        let button = Self::button_of(item, &root)?;
        let (button, view) = (on_screen(&button)?, on_screen(&self.view)?);
        let middle = button.origin.x + button.size.width / 2.;
        Some(px((middle - view.origin.x) as f32))
    }

    /// The view that shows `item`, which is somewhere in `root`.
    fn button_of(item: &NSToolbarItem, root: &NSView) -> Option<Retained<NSView>> {
        item.view().or_else(|| match item.image() {
            // An item does not tell its button, but that has the same picture,
            // or the same words.
            Some(picture) => button_in(root, &|it| {
                it.image().is_some_and(|it| std::ptr::eq(&*it, &*picture))
            }),
            None => button_in(root, &|it| it.title() == item.title()),
        })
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
        if let Some(target) = target.filter(|it| !it.stays) {
            // An item in the menu of a narrow toolbar has no button that this
            // press could be on.
            let items = self.toolbar.items();
            let has_button = items
                .iter()
                .any(|it| it.isVisible() && name_of(&it.itemIdentifier()) == target.name);
            *self.left.borrow_mut() = has_button.then_some(target.name);
            self.forget_left();
            self.run(&target.close);
        }
    }

    fn opens(&self, name: &str) -> Option<Opens> {
        let header = self.wanted();
        if name == TITLE {
            return header.title.as_ref().map(|it| it.opens.clone());
        }
        if let Some(tabs) = &header.tabs {
            return Some(Opens {
                click: Some(tabs.act(&name.to_owned().into())),
                ..Opens::default()
            });
        }
        let button = header.buttons().find(|it| it.id == name);
        button.map(|it| it.opens.clone())
    }

    /// Once the mouse button is up, a press on the button of the panel was
    /// told, and the next one is another.
    fn forget_left(&self) {
        const LOOK: Duration = Duration::from_millis(50);
        let inner = self.delegate.ivars().inner.borrow().clone();
        self.cx
            .spawn(async move |cx| {
                loop {
                    let is_down = NSEvent::pressedMouseButtons() & 1 == 1;
                    cx.background_executor().timer(LOOK).await;
                    if !is_down {
                        break;
                    }
                }
                if let Some(inner) = inner.upgrade() {
                    inner.left.take();
                }
            })
            .detach();
    }

    fn press(&self, name: &SharedString) {
        if self.left.take().as_ref() == Some(name) {
            return;
        }
        if let Some(click) = self.opens(name).and_then(|it| it.click) {
            self.run(&click);
        }
        // For `settle`.
        self.redraw();
    }

    fn press_title(&self, button: &NSButton) {
        let Some(entries) = self.opens(TITLE).and_then(|it| it.menu) else {
            return self.press(&TITLE.into());
        };
        let menu = self.delegate.menu(TITLE, &entries, false);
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

    fn choose(&self, origin: &Origin, index: usize) {
        let header = self.wanted();
        let button = header.buttons().find(|it| it.id == origin.name);
        let is_off = match button {
            Some(it) => it.is_off(header.disabled),
            None => header.disabled || header.title.is_none() || origin.name != TITLE,
        };
        let entry = nth(&origin.entries, index).filter(|_| !is_off);
        if let Some(action) = entry.and_then(|it| it.action().cloned()) {
            self.run(&action);
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        let (window, toolbar) = (self.window.clone(), self.toolbar.clone());
        let is_beside = matches!(self.wanted().start, Start::Beside(..));
        let veil = self.veil.take();
        let monitor = self.monitor.take();
        let shown = self.shown.take();
        let (view, was_searching) = (self.view.clone(), self.is_searching());
        let input = self.search.input.take();
        let input = input.filter(|_| self.search.is_active.get());
        let (own, before) = (self.search.focus.clone(), self.search.before.take());
        // As for every change: not while the toolkit is at work.
        self.cx
            .spawn(async move |cx| {
                drop(veil);
                if let Some(monitor) = monitor {
                    // SAFETY: it is what AppKit gave for this monitor.
                    unsafe { NSEvent::removeMonitor(&monitor) };
                }
                if let Some(shown) = shown {
                    // Its contents are gone, and it would go empty.
                    shown.popover.setAnimates(false);
                    shown.popover.close();
                }
                // The toolkit sees to it after full screen.
                if is_beside && !window.styleMask().contains(NSWindowStyleMask::FullScreen) {
                    window.setTitlebarAppearsTransparent(true);
                }
                if window.isVisible() && window.toolbar().as_ref() == Some(&toolbar) {
                    window.setToolbar(None);
                }
                if was_searching {
                    window.makeFirstResponder(Some(&view));
                }
                // The window can be gone.
                let _ = cx.update(|window, cx| {
                    if own.is_focused(window) {
                        focus_before(before.as_ref(), window, cx);
                    }
                    if let Some(input) = input {
                        leave(&input, cx);
                    }
                });
            })
            .detach();
    }
}
