//! Alerts of the system (`NSAlert`), as sheets of their window.

use super::menu::view_of;
use super::sheet::topmost;
use crate::alert::{Answer, Choice, Kind};
use crate::theme::palette;
use block2::RcBlock;
use gpui_kit::{App, SharedString, Window};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAppearance, NSAppearanceCustomization as _,
    NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSModalResponse, NSModalResponseAbort, NSView,
};
use objc2_foundation::{NSRunLoop, NSString};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Default)]
struct State {
    alert: RefCell<Option<Retained<NSAlert>>>,
    /// Whether the alert has its answer or nobody waits for one any more.
    is_over: Cell<bool>,
}

/// An alert that is open, or about to. It closes when this goes.
pub(crate) struct Shown(Rc<State>);

impl Drop for Shown {
    fn drop(&mut self) {
        let state = self.0.clone();
        if state.is_over.replace(true) {
            return;
        }
        later(move || {
            let alert = state.alert.take();
            let sheet = alert.map(|it| it.window());
            if let Some(sheet) = sheet
                && let Some(parent) = sheet.sheetParent()
            {
                parent.endSheet_returnCode(&sheet, NSModalResponseAbort);
            }
        });
    }
}

/// Does `work` from the main loop. AppKit tells the toolkit at once what
/// becomes of its windows, and the toolkit cannot be entered twice, so nothing
/// here may happen within one of its calls.
pub(super) fn later(work: impl FnOnce() + 'static) {
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let Some(work) = work.take() {
            work();
        }
    });
    // SAFETY: the block stays on this thread, which is the main one.
    unsafe { NSRunLoop::mainRunLoop().performBlock(&block) };
}

/// Shows an alert and gives `answer` the number of the button that the user
/// chose. `choices` are in the order of AppKit; Return presses `default`.
pub(crate) fn show(
    title: &SharedString,
    text: &SharedString,
    choices: &[Choice],
    default: Option<usize>,
    answer: Answer,
    window: &mut Window,
    cx: &mut App,
) -> Shown {
    let state = Rc::<State>::default();
    let shown = Shown(state.clone());
    let (title, text, choices) = (title.clone(), text.clone(), choices.to_vec());
    let (view, is_dark) = (view_of(window), palette(cx).is_dark());
    let cx = window.to_async(cx);
    later(move || {
        let Some((view, mtm)) = view.zip(MainThreadMarker::new()) else {
            return;
        };
        if state.is_over.get() {
            return;
        }
        let alert = build(&title, &text, &choices, default, is_dark, mtm);
        state.alert.replace(Some(alert.clone()));
        let done = move |response: NSModalResponse| {
            state.alert.take();
            // The answer to a question that is gone does not count.
            if state.is_over.replace(true) {
                return;
            }
            let number = usize::try_from(response - NSAlertFirstButtonReturn);
            let (answer, mut cx) = (answer.clone(), cx.clone());
            later(move || {
                if let Ok(number) = number {
                    // The window may have closed in the meantime.
                    let _ = cx.update(|window, cx| answer(number, window, cx));
                }
            });
        };
        begin(&alert, &view, done);
    });
    shown
}

fn begin(alert: &NSAlert, view: &NSView, done: impl Fn(NSModalResponse) + 'static) {
    let Some(window) = view.window() else {
        return;
    };
    // Under a sheet it would wait until that is gone.
    let window = topmost(window);
    alert.beginSheetModalForWindow_completionHandler(&window, Some(&RcBlock::new(done)));
}

fn build(
    title: &str,
    text: &str,
    choices: &[Choice],
    default: Option<usize>,
    is_dark: bool,
    mtm: MainThreadMarker,
) -> Retained<NSAlert> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(text));
    for (number, choice) in choices.iter().enumerate() {
        let button = alert.addButtonWithTitle(&NSString::from_str(&choice.label));
        button.setHasDestructiveAction(choice.kind == Kind::Destructive);
        // AppKit knows what cancels by its English title only.
        let key = match choice.kind {
            Kind::Cancel => "\u{1b}",
            _ if default == Some(number) => "\r",
            _ => "",
        };
        button.setKeyEquivalent(&NSString::from_str(key));
    }
    let window = alert.window();
    // SAFETY: both names are constants of AppKit.
    let name = match is_dark {
        true => unsafe { NSAppearanceNameDarkAqua },
        false => unsafe { NSAppearanceNameAqua },
    };
    // The mode of the app can be another one than that of the system.
    window.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    // The app asks itself whether it can quit.
    window.setPreventsApplicationTerminationWhenModal(false);
    alert
}
