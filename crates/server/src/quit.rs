//! Ends the server when the launcher is asked to end, by Ctrl+C or by closing its console. The
//! server is a program with a window, so Windows doesn't ask it itself.

use std::io::{Write, stderr, stdout};
use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, WAIT_TIMEOUT};
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::Threading::{GetProcessId, TerminateProcess, WaitForSingleObject};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetDlgItem, GetWindowThreadProcessId, PostMessageW, WM_COMMAND,
};
use windows_sys::core::BOOL;

/// The server's `Quit` button
const QUIT: i32 = 1;
/// How long the server may take to end, or to have its window
const PATIENCE: Duration = Duration::from_secs(10);

/// What a server returns that had to be stopped by force. A number that nothing else returns by
/// chance.
pub const FORCED: u32 = 0x4B52_5046;

/// The handle of the server's process, which stays open as long as the launcher runs
static SERVER: AtomicUsize = AtomicUsize::new(0);
static IS_ASKED: AtomicBool = AtomicBool::new(false);

pub fn watch_console() {
    // SAFETY: the function stays.
    unsafe { SetConsoleCtrlHandler(Some(on_end), 1) };
}

pub fn set_server(server: &Child) {
    SERVER.store(server.as_raw_handle() as usize, Relaxed);
}

/// Whether the launcher was asked to end the server.
pub fn is_asked() -> bool {
    IS_ASKED.load(Relaxed)
}

/// Windows calls this in a thread of its own. After Ctrl+C the launcher goes on until the server
/// has ended; when its console closes, it ends as soon as this returns.
unsafe extern "system" fn on_end(_event: u32) -> BOOL {
    let server = SERVER.load(Relaxed) as _;
    if SERVER.load(Relaxed) == 0 {
        // Windows ends the launcher, and with it a server that is just being made
        return 0;
    }
    IS_ASKED.store(true, Relaxed);
    // Not `println`, which would panic without a console
    let _ = writeln!(stdout(), "Ending the server.");
    let started = Instant::now();
    let mut is_pressed = false;
    // SAFETY: the handle stays open.
    unsafe {
        while WaitForSingleObject(server, 100) == WAIT_TIMEOUT {
            is_pressed = is_pressed || press_quit(GetProcessId(server));
            if started.elapsed() > PATIENCE {
                let text = "The server doesn't answer, so it is stopped by force.";
                let _ = writeln!(stderr(), "{text}");
                TerminateProcess(server, FORCED);
                break;
            }
        }
    }
    1
}

struct Search {
    process: u32,
    is_pressed: bool,
}

/// Returns whether the server had the button.
fn press_quit(process: u32) -> bool {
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
