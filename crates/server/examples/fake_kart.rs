//! Stands in for `kart.exe` in the tests of the launcher: a version of the game that the hook
//! doesn't know. It notes how it was started in `started.txt` in its working folder, and ends
//! when its button `Quit` is pressed, as the game's server does.

// As the game is: Windows sends such a program no Ctrl+C
#![windows_subsystem = "windows"]

use std::fs;
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::System::Threading::ExitProcess;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetMessageW, KillTimer, MSG, SetTimer, WM_COMMAND, WM_TIMER,
    WS_CHILD, WS_OVERLAPPEDWINDOW,
};
use windows_sys::w;

/// What the server returns after its button was pressed.
const CODE_AFTER_QUIT: u32 = 1;
/// In case the test is gone
const LONGEST_RUN: u32 = 60_000;

fn main() {
    let port = std::env::args().nth(2).unwrap_or_default();
    // So the test finds the window of its own server
    let title: Vec<u16> = format!("fake kart {port}\0").encode_utf16().collect();
    let mut lines: Vec<String> = std::env::args().skip(1).collect();
    lines.push(std::env::var("SteamAppId").unwrap_or_default());
    fs::write("started.tmp", lines.join("\n")).unwrap();
    fs::rename("started.tmp", "started.txt").unwrap();
    if fs::exists("crash.txt").unwrap() {
        // SAFETY: ends the process with the code of an access violation.
        unsafe { ExitProcess(0xC000_0005) };
    }
    if fs::exists("hang.txt").unwrap() {
        std::thread::sleep(Duration::from_millis(LONGEST_RUN.into()));
        return;
    }

    // SAFETY: plain windows of a class that Windows brings along, and a loop for their messages.
    unsafe {
        let create = |text, style, parent, id: usize| {
            CreateWindowExW(
                0,
                w!("STATIC"),
                text,
                style,
                0,
                0,
                100,
                100,
                parent,
                id as _,
                null_mut(),
                null(),
            )
        };
        let window = create(title.as_ptr(), WS_OVERLAPPEDWINDOW, null_mut(), 0);
        create(w!("Quit"), WS_CHILD, window, 1);
        let timer = SetTimer(null_mut(), 0, LONGEST_RUN, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if message.message == WM_COMMAND || message.message == WM_TIMER {
                break;
            }
            DispatchMessageW(&message);
        }
        KillTimer(null_mut(), timer);
        ExitProcess(CODE_AFTER_QUIT);
    }
}
