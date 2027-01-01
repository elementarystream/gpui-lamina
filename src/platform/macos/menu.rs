//! Menus of the system (`NSMenu`): with its material, a choice by typing, a
//! press that goes on to an entry, and room beyond the edges of the window.

use super::symbol;
use crate::menu::{Entry, Kind, Place, shared, split_shortcut};
use block2::RcBlock;
use gpui_kit::{App, AssetSource, Bounds, Pixels, Point, Window};
use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{
    ClassType as _, DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    sel,
};
use objc2_app_kit::{
    NSControlStateValueOff, NSControlStateValueOn, NSEventModifierFlags, NSMenu, NSMenuItem,
    NSScreen, NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSRunLoop, NSSize, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How a menu stands to what opens it.
struct Ways {
    /// Between a button and the menu below it, or above it.
    below: f64,
    above: f64,
    /// How far before the button the menu begins.
    before: f64,
    /// The height of an entry.
    row: f64,
}

impl Ways {
    /// Measured on pop-up buttons of macOS 26 and of macOS 15.
    fn of_system() -> Self {
        match super::header::available() {
            true => Self {
                below: 3.,
                above: 3.,
                before: 5.,
                row: 24.,
            },
            false => Self {
                below: 5.,
                above: 1.,
                before: 0.,
                row: 22.,
            },
        }
    }
}

/// A menu reaches this far above the place that it is given.
const ABOVE: f64 = 5.;
/// Where the label of an entry is in a menu, beyond that of a pop-up button.
const LABEL: f64 = 12.;

/// The view of the toolkit in a window.
pub(super) fn view_of(window: &Window) -> Option<Retained<NSView>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // SAFETY: the handle has the view of a window that is open.
    unsafe { Retained::retain(handle.ns_view.as_ptr().cast::<NSView>()) }
}

/// A menu with `entries`. `wire` gives an item that can be chosen its action;
/// the tag of the item is the number of the entry, see [`crate::menu::nth`].
pub(super) fn build(
    entries: &[Entry],
    wire: &dyn Fn(&NSMenuItem),
    assets: &dyn AssetSource,
    mtm: MainThreadMarker,
) -> Retained<NSMenu> {
    fill(entries, &mut 0, wire, assets, mtm)
}

fn fill(
    entries: &[Entry],
    next: &mut isize,
    wire: &dyn Fn(&NSMenuItem),
    assets: &dyn AssetSource,
    mtm: MainThreadMarker,
) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    // The items say themselves whether they can be chosen.
    menu.setAutoenablesItems(false);
    add(&menu, entries, next, wire, assets, mtm);
    menu
}

fn add(
    menu: &NSMenu,
    entries: &[Entry],
    next: &mut isize,
    wire: &dyn Fn(&NSMenuItem),
    assets: &dyn AssetSource,
    mtm: MainThreadMarker,
) {
    for entry in entries {
        let number = *next;
        *next += 1;
        let label = NSString::from_str(&entry.label);
        let item = match &entry.kind {
            Kind::Separator => NSMenuItem::separatorItem(mtm),
            Kind::Note => note(&label, mtm),
            Kind::Action(_) | Kind::Submenu(_) => NSMenuItem::new(mtm),
        };
        item.setTag(number);
        if matches!(entry.kind, Kind::Action(_) | Kind::Submenu(_)) {
            item.setTitle(&label);
            item.setEnabled(!entry.disabled);
            item.setState(match entry.checked {
                true => NSControlStateValueOn,
                false => NSControlStateValueOff,
            });
            let tip = entry.tip.as_ref().map(|it| NSString::from_str(it));
            item.setToolTip(tip.as_deref());
            add_extras(&item, entry, assets);
        }
        match &entry.kind {
            Kind::Submenu(entries) => {
                item.setSubmenu(Some(&fill(entries, next, wire, assets, mtm)));
            }
            Kind::Action(_) => wire(&item),
            Kind::Note | Kind::Separator => {}
        }
        menu.addItem(&item);
    }
}

/// The icon, the second line and the shortcut of an entry.
fn add_extras(item: &NSMenuItem, entry: &Entry, assets: &dyn AssetSource) {
    if let Some(icon) = &entry.icon {
        item.setImage(symbol::image(icon, "", 14., assets).as_deref());
    }
    // From macOS 14.4 on.
    if let Some(detail) = &entry.detail
        && item.respondsToSelector(sel!(setSubtitle:))
    {
        item.setSubtitle(Some(&NSString::from_str(detail)));
    }
    if let Some((mask, key)) = entry.shortcut.as_ref().and_then(|it| keys(it)) {
        item.setKeyEquivalent(&NSString::from_str(&key));
        item.setKeyEquivalentModifierMask(mask);
    }
}

/// A shortcut as AppKit wants it. `None` for a key that it has no name for.
fn keys(shortcut: &str) -> Option<(NSEventModifierFlags, String)> {
    const WORDS: [(&str, NSEventModifierFlags); 8] = [
        ("Ctrl+", NSEventModifierFlags::Control),
        ("Control+", NSEventModifierFlags::Control),
        ("Alt+", NSEventModifierFlags::Option),
        ("Option+", NSEventModifierFlags::Option),
        ("Shift+", NSEventModifierFlags::Shift),
        ("Cmd+", NSEventModifierFlags::Command),
        ("Command+", NSEventModifierFlags::Command),
        ("Super+", NSEventModifierFlags::Command),
    ];
    let (signs, mut key) = split_shortcut(shortcut);
    let mut mask = NSEventModifierFlags::empty();
    for sign in signs.chars() {
        mask |= match sign {
            '⌃' => NSEventModifierFlags::Control,
            '⌥' => NSEventModifierFlags::Option,
            '⇧' => NSEventModifierFlags::Shift,
            _ => NSEventModifierFlags::Command,
        };
    }
    while let Some((word, flag)) = WORDS.iter().find(|(word, _)| key.starts_with(word)) {
        mask |= *flag;
        key = &key[word.len()..];
    }
    let number = key.strip_prefix('F').and_then(|it| it.parse::<u32>().ok());
    let key = match (key, number) {
        // The function keys follow each other from that of F1 on.
        (_, Some(number @ 1..=35)) => char::from_u32(0xf703 + number)?.to_string(),
        ("↑" | "Up", _) => "\u{f700}".into(),
        ("↓" | "Down", _) => "\u{f701}".into(),
        ("←" | "Left", _) => "\u{f702}".into(),
        ("→" | "Right", _) => "\u{f703}".into(),
        ("↩" | "Enter" | "Return", _) => "\r".into(),
        ("⇥" | "Tab", _) => "\t".into(),
        ("⎋" | "Esc" | "Escape", _) => "\u{1b}".into(),
        ("⌫" | "Backspace", _) => "\u{8}".into(),
        ("⌦" | "Del" | "Delete", _) => "\u{7f}".into(),
        ("Space", _) => " ".into(),
        // A capital would stand for the shift key too.
        (key, _) if key.chars().count() == 1 => key.to_lowercase(),
        _ => return None,
    };
    Some((mask, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_those_of_appkit() {
        use NSEventModifierFlags as Flags;
        let shift_command = Flags::Shift | Flags::Command;
        assert_eq!(keys("⇧⌘S"), Some((shift_command, "s".into())));
        let control_shift = Flags::Control | Flags::Shift;
        assert_eq!(keys("Ctrl+Shift+S"), Some((control_shift, "s".into())));
        assert_eq!(keys("⌘F5"), Some((Flags::Command, "\u{f708}".into())));
        assert_eq!(keys("F"), Some((Flags::empty(), "f".into())));
        assert_eq!(keys("⌘⌫"), Some((Flags::Command, "\u{8}".into())));
        assert_eq!(keys("Pause"), None);
    }

    #[test]
    fn a_menu_stays_on_the_screen() {
        let room = (-100., 500.);
        assert_eq!(fitted(300., Some(80.), 200., room), 300.);
        // On the other side of the button, if it fits there.
        assert_eq!(fitted(301., Some(80.), 200., room), 80.);
        assert_eq!(fitted(301., Some(-101.), 200., room), 300.);
        assert_eq!(fitted(301., None, 200., room), 300.);
        // The system scrolls one that is higher than the screen.
        assert_eq!(fitted(301., Some(80.), 700., room), -100.);
    }
}

fn note(label: &NSString, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    // From macOS 14 on.
    let headers = NSMenuItem::class().class_method(sel!(sectionHeaderWithTitle:));
    if headers.is_some() {
        return NSMenuItem::sectionHeaderWithTitle(label, mtm);
    }
    let item = NSMenuItem::new(mtm);
    item.setTitle(label);
    item.setEnabled(false);
    item
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and the class has no
    // `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<Option<usize>>]
    #[name = "GpuiLaminaMenuTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(choose:))]
        fn choose(&self, item: &NSMenuItem) {
            self.ivars().set(usize::try_from(item.tag()).ok());
        }
    }

    unsafe impl NSObjectProtocol for Target {}
);

impl Target {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::default());
        // SAFETY: the initializer of NSObject.
        unsafe { msg_send![super(this), init] }
    }
}

/// The tags of the items count anew in each version of the entries, from here
/// on.
const VERSION: usize = 1 << 20;

/// The menu that is open, and one that is about to open.
struct Shown {
    menu: Option<(Retained<NSMenu>, Retained<Target>)>,
    version: usize,
    entries: Rc<Vec<Entry>>,
}

thread_local! {
    /// The system shows one at a time.
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

fn wire(target: &Target) -> impl Fn(&NSMenuItem) {
    move |item| {
        // SAFETY: the target has the method, with an item as its argument, and
        // lives longer than the menu.
        unsafe {
            item.setTarget(Some(target));
            item.setAction(Some(sel!(choose:)));
        }
    }
}

/// Gives the menu that is open other entries. Those at the top that look the
/// same stay as they are, and with them the one under the pointer.
pub(crate) fn change(version: usize, entries: Rc<Vec<Entry>>, cx: &App) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    // The system may call back while the menu changes.
    let Some((menu, old)) = SHOWN.with_borrow_mut(|shown| {
        let shown = shown.as_mut()?;
        let old = std::mem::replace(&mut shown.entries, entries.clone());
        shown.version = version;
        Some((shown.menu.clone(), old))
    }) else {
        return;
    };
    // One that is not open yet begins with them.
    let Some((menu, target)) = menu else {
        return;
    };
    let same = shared(&old, &entries);
    let assets = cx.asset_source().clone();
    let mut next = (version * VERSION).cast_signed();
    for (item, entry) in menu.itemArray().iter().zip(&entries[..same]) {
        count(&item, entry, &mut next);
    }
    add(
        &menu,
        &entries[same..],
        &mut next,
        &wire(&target),
        &*assets,
        mtm,
    );
    // Only now: a menu that gets smaller first keeps that width for the entry
    // that is lit.
    for index in (same..old.len()).rev() {
        menu.removeItemAtIndex(index.cast_signed());
    }
}

/// Gives an item that stays the number of its entry, and those in its submenu.
fn count(item: &NSMenuItem, entry: &Entry, next: &mut isize) {
    item.setTag(*next);
    *next += 1;
    if let (Kind::Submenu(entries), Some(menu)) = (&entry.kind, item.submenu()) {
        for (item, entry) in menu.itemArray().iter().zip(&**entries) {
            count(&item, entry, next);
        }
    }
}

/// Shows a menu and gives `done` the entry that was chosen, if any: the version
/// of the entries (see [`change`]) and its number. Returns before the menu is
/// open.
pub(crate) fn pop_up(
    entries: Rc<Vec<Entry>>,
    place: Place,
    window: &mut Window,
    cx: &mut App,
    done: impl FnOnce(Option<(usize, usize)>, &mut Window, &mut App) + 'static,
) {
    let assets = cx.asset_source().clone();
    let mut cx = window.to_async(cx);
    let view = view_of(window);
    SHOWN.set(Some(Shown {
        menu: None,
        version: 0,
        entries,
    }));
    let work = Cell::new(Some(move || {
        let chosen = view.and_then(|view| track(place, &view, &*assets));
        SHOWN.set(None);
        // The window may have closed in the meantime.
        let _ = cx.update(|window, cx| done(chosen, window, cx));
    }));
    let block = RcBlock::new(move || {
        if let Some(work) = work.take() {
            work();
        }
    });
    // The menu runs the main loop until it closes. The toolkit cannot be
    // entered twice, so that must not be from within one of its calls. A task
    // of the toolkit will not do either: those are on the main queue, which
    // would then wait for the menu, and with it everything that the app does.
    //
    // SAFETY: the block stays on this thread, which is the main one.
    unsafe { NSRunLoop::mainRunLoop().performBlock(&block) };
}

fn track(place: Place, view: &NSView, assets: &dyn AssetSource) -> Option<(usize, usize)> {
    let mtm = MainThreadMarker::new()?;
    let target = Target::new(mtm);
    let shown = SHOWN.with_borrow(|it| it.as_ref().map(|it| (it.version, it.entries.clone())));
    let (version, entries) = shown?;
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    let mut next = (version * VERSION).cast_signed();
    add(&menu, &entries, &mut next, &wire(&target), assets, mtm);
    SHOWN.with_borrow_mut(|it| {
        if let Some(it) = it {
            it.menu = Some((menu.clone(), target.clone()));
        }
    });
    let on_view = |x: f64, y: f64| {
        let y = match view.isFlipped() {
            true => y,
            false => view.bounds().size.height - y,
        };
        NSPoint::new(x, y)
    };
    let ways = Ways::of_system();
    let NSSize { width, height } = menu.size();
    // With its corner there, or on the other side of what opens it. `by` is a
    // place on the screen that it opens on.
    let free = |x: f64, by: f64, top: f64, other: Option<f64>| {
        let room = room(view, NSPoint::new(x, by), mtm);
        let top = room.map_or(top, |(_, it)| fitted(top, other, height, it));
        (None, on_view(x, top + ABOVE))
    };
    let (item, at) = match place {
        // As the system places its own.
        Place::Pointer(Point { x, y }) => {
            let (x, y) = (points(x), points(y));
            // It is on the other side of the pointer at the edge of the screen,
            // but not over it at the lower end.
            let room = room(view, NSPoint::new(x, y), mtm);
            let right = x + 1.;
            let left = room.map_or(right, |(it, _)| fitted(right, Some(x - width), width, it));
            free(left, y, y - 1. - ABOVE, None)
        }
        Place::Below(button) | Place::Above(button) => {
            let (x, y, _, bottom) = edges(button);
            let (below, above) = (bottom + ways.below, y - ways.above - height);
            let (top, other) = match place {
                Place::Below(_) => (below, above),
                _ => (above, below),
            };
            free(x - ways.before, (y + bottom) / 2., top, Some(other))
        }
        Place::Corner(Point { x, y }, begins) => {
            let (x, y) = (points(x), points(y));
            let begins = begins.map(points);
            let by = begins.unwrap_or(y);
            free(x, by, y, begins.map(|it| it + 1. - height))
        }
        Place::Row(row) => {
            let (x, y, _, bottom) = edges(row);
            free(
                x + 1.,
                (y + bottom) / 2.,
                bottom - 1.,
                Some(y + 1. - height),
            )
        }
        Place::Over(button) => {
            let (x, y, right, bottom) = edges(button);
            // It leaves the arrows of the button free.
            menu.setMinimumWidth(right - x);
            let chosen = menu
                .itemArray()
                .iter()
                .find(|it| it.state() == NSControlStateValueOn);
            (chosen, on_view(x - LABEL, (y + bottom - ways.row) / 2.))
        }
    };
    menu.popUpMenuPositioningItem_atLocation_inView(item.as_deref(), at, Some(view));
    let chosen = target.ivars().take()?;
    Some((chosen / VERSION, chosen % VERSION))
}

/// From where to where the screen at that place has room for a menu, across and
/// down, all counted from the corner of the view. The system cuts one that goes
/// beyond.
fn room(view: &NSView, by: NSPoint, mtm: MainThreadMarker) -> Option<(Way, Way)> {
    /// What the system leaves free at the edges of the screen, and at the Dock.
    const EDGE: f64 = 6.;
    let window = view.window()?;
    let place = window.convertRectToScreen(view.convertRect_toView(view.bounds(), None));
    let top = place.origin.y + place.size.height;
    let at = NSPoint::new(place.origin.x + by.x, top - by.y);
    let has = |screen: &NSScreen| {
        let it = screen.frame();
        let (x, y) = (at.x - it.origin.x, at.y - it.origin.y);
        (0. ..it.size.width).contains(&x) && (0. ..it.size.height).contains(&y)
    };
    let screens = NSScreen::screens(mtm);
    let screen = screens.iter().find(|it| has(it)).or(window.screen())?;
    let free = screen.visibleFrame();
    let (left, lower) = (free.origin.x - place.origin.x, top - free.origin.y);
    let within = |from: f64, length: f64| (from + EDGE, from + length - EDGE);
    Some((
        within(left, free.size.width),
        within(lower - free.size.height, free.size.height),
    ))
}

/// From where to where.
type Way = (f64, f64);

/// Where a menu of that length begins that is to begin `at` a place. Without room
/// for all of it there it goes to the `other` side, or else as far as it has to.
fn fitted(at: f64, other: Option<f64>, length: f64, (from, to): Way) -> f64 {
    let fits = |at: &f64| *at >= from && at + length <= to;
    match other {
        _ if fits(&at) => at,
        Some(other) if fits(&other) => other,
        _ => at.min(to - length).max(from),
    }
}

fn points(value: Pixels) -> f64 {
    f64::from(f32::from(value))
}

fn edges(it: Bounds<Pixels>) -> (f64, f64, f64, f64) {
    (
        points(it.left()),
        points(it.top()),
        points(it.right()),
        points(it.bottom()),
    )
}
