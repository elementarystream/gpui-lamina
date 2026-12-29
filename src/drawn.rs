//! Whether GPUI draws what the system would show.

use std::sync::atomic::{AtomicBool, Ordering};

static ALL: AtomicBool = AtomicBool::new(false);

/// Lets GPUI draw the headers, the menus, the alerts, the sheets and the icons
/// on every system, as `LAMINA_HEADER`, `LAMINA_MENU`, `LAMINA_ALERT`,
/// `LAMINA_SHEET` and `LAMINA_ICONS` do with `drawn`. For the tests of an app, which can reach only what GPUI
/// draws. Call it before a window opens; it holds for the whole program. With
/// `App::set_reduce_motion` of GPUI, all of that comes and goes at once, also
/// where the clock of a test stands still.
pub fn draw_all() {
    ALL.store(true, Ordering::Relaxed);
}

/// Whether [`draw_all`] or `variable` asks for it.
pub(crate) fn is_drawn(variable: &str) -> bool {
    ALL.load(Ordering::Relaxed) || std::env::var(variable).is_ok_and(|it| it == "drawn")
}
