//! The `Quit` button in the server's window, which ends the server as it should end.

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetDlgItem, GetWindowThreadProcessId, PostMessageW, WM_COMMAND,
};
use windows_sys::core::BOOL;

const QUIT: i32 = 1;

struct Search {
    process: u32,
    is_pressed: bool,
}

/// Presses it in the window of a server. Returns whether the server has one; the server ends a bit
/// later, in its main loop.
pub fn press_quit(process: u32) -> bool {
    let mut search = Search {
        process,
        is_pressed: false,
    };
    // SAFETY: the function gets its own search, which lives until the call returns.
    unsafe { EnumWindows(Some(press_in), &raw mut search as LPARAM) };
    search.is_pressed
}

unsafe extern "system" fn press_in(window: HWND, search: LPARAM) -> BOOL {
    // SAFETY: `press_quit` passes its search.
    unsafe {
        let search = &mut *(search as *mut Search);
        let mut process = 0;
        GetWindowThreadProcessId(window, &mut process);
        if process == search.process && !GetDlgItem(window, QUIT).is_null() {
            search.is_pressed = PostMessageW(window, WM_COMMAND, QUIT as usize, 0) != 0;
        }
        !search.is_pressed as BOOL
    }
}
