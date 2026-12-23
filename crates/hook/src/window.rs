//! The game's window: gives its messages to the script that has the input.

use std::cell::Cell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::input;

#[derive(Clone, Copy)]
struct Hooked {
    window: HWND,
    before: isize,
}

thread_local! {
    static HOOKED: Cell<Option<Hooked>> = const { Cell::new(None) };
}

/// Listens to this window. A change of the display mode makes a new one, so this is for every
/// frame.
///
/// # Safety
/// The window must belong to this thread.
pub unsafe fn hook(window: HWND) {
    if window.is_null() || HOOKED.get().is_some_and(|hooked| hooked.window == window) {
        return;
    }
    // SAFETY: the window is this thread's, and `procedure` passes on what it doesn't use. The
    // game's window is an ANSI window, and the variants for those leave its messages as they are.
    unsafe {
        let before = GetWindowLongPtrA(window, GWLP_WNDPROC);
        HOOKED.set(Some(Hooked { window, before }));
        SetWindowLongPtrA(window, GWLP_WNDPROC, procedure as *const () as isize);
    }
}

/// Whether the player uses the game right now, and no other program.
pub fn has_focus() -> bool {
    let mut process = 0;
    // SAFETY: always safe to call; without a window in front it leaves the zero.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut process);
        process == GetCurrentProcessId()
    }
}

/// # Safety
/// Must run on the thread that called [`hook`].
pub unsafe fn unhook() {
    let Some(hooked) = HOOKED.get() else { return };
    // SAFETY: asking a window that is gone does no harm. If somebody else has replaced the
    // procedure since, it stays.
    unsafe {
        if GetWindowLongPtrA(hooked.window, GWLP_WNDPROC) == procedure as *const () as isize {
            SetWindowLongPtrA(hooked.window, GWLP_WNDPROC, hooked.before);
        }
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Windows calls this with a message for the window.
    unsafe {
        if input::message(message, wparam, lparam) {
            return 0;
        }
        match HOOKED.get() {
            Some(hooked) => CallWindowProcA(
                std::mem::transmute::<isize, WNDPROC>(hooked.before),
                window,
                message,
                wparam,
                lparam,
            ),
            None => DefWindowProcA(window, message, wparam, lparam),
        }
    }
}
