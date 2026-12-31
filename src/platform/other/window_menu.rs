//! The menu of a window of Windows. The system opens it only over a title bar of
//! its own.

use gpui_kit::{App, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ptr::null;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnableMenuItem, GWL_STYLE, GetCursorPos, GetSystemMenu, GetWindowLongW, IsZoomed, MF_BYCOMMAND,
    MF_ENABLED, MF_GRAYED, PostMessageW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_MOVE, SC_RESTORE,
    SC_SIZE, SetMenuDefaultItem, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_SYSCOMMAND,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_THICKFRAME,
};

/// Opens the menu at the pointer.
pub(crate) fn open(window: &Window, cx: &App) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let handle = handle.hwnd.get();
    // The menu runs the messages of the window until it closes, and those need
    // the app, which is in use here.
    cx.spawn(async move |_| track(handle as HWND)).detach();
}

fn track(window: HWND) {
    // SAFETY: the system checks the handle, which may be of a window that has
    // gone, and all else that it gets is here.
    unsafe {
        let menu = GetSystemMenu(window, 0);
        if menu.is_null() {
            return;
        }
        let style = GetWindowLongW(window, GWL_STYLE) as u32;
        let has = |it: u32| style & it != 0;
        let is_large = IsZoomed(window) != 0;
        for (entry, is_on) in [
            (SC_RESTORE, is_large),
            (SC_MOVE, !is_large),
            (SC_SIZE, !is_large && has(WS_THICKFRAME)),
            (SC_MINIMIZE, has(WS_MINIMIZEBOX)),
            (SC_MAXIMIZE, !is_large && has(WS_MAXIMIZEBOX)),
        ] {
            let state = if is_on { MF_ENABLED } else { MF_GRAYED };
            EnableMenuItem(menu, entry, MF_BYCOMMAND | state);
        }
        SetMenuDefaultItem(menu, SC_CLOSE, 0);
        let mut at = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut at) == 0 {
            return;
        }
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, at.x, at.y, 0, window, null());
        if chosen != 0 {
            PostMessageW(window, WM_SYSCOMMAND, chosen as usize, 0);
        }
    }
}
