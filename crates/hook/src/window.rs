//! The game's window: takes the keys for the console out of its messages.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use windows_sys::Win32::Foundation::{HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::console::Key;
use crate::{ansi, input};

const CF_UNICODETEXT: u32 = 13;

#[derive(Clone, Copy)]
struct Hooked {
    window: HWND,
    before: isize,
}

thread_local! {
    static HOOKED: Cell<Option<Hooked>> = const { Cell::new(None) };
    static TOGGLE_KEY: Cell<u16> = const { Cell::new(VK_F8) };
    static OPEN: Cell<bool> = const { Cell::new(false) };
    static KEYS: RefCell<VecDeque<Key>> = const { RefCell::new(VecDeque::new()) };
    static ON_TOGGLE: Cell<fn(bool)> = const { Cell::new(|_| {}) };
}

pub fn init(toggle_key: u16, on_toggle: fn(bool)) {
    TOGGLE_KEY.set(toggle_key);
    ON_TOGGLE.set(on_toggle);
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

/// The virtual key code of the console's key.
pub fn console_key() -> u16 {
    TOGGLE_KEY.get()
}

pub fn is_open() -> bool {
    OPEN.get()
}

/// The keys pressed for the console since the last time.
pub fn take_keys() -> Vec<Key> {
    KEYS.with_borrow_mut(|keys| keys.drain(..).collect())
}

fn push(key: Key) {
    KEYS.with_borrow_mut(|keys| keys.push_back(key));
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Windows calls this with a message for the window.
    unsafe {
        if handle(window, message, wparam, lparam) {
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

/// `true` if the message was for the console and the game must not see it.
///
/// # Safety
/// Only for messages from Windows.
unsafe fn handle(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    const REPEATED: isize = 1 << 30;
    let key = wparam as u16;
    if key == TOGGLE_KEY.get() {
        match message {
            // F10 comes as a system key
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                if lparam & REPEATED == 0 {
                    let open = !OPEN.get();
                    OPEN.set(open);
                    ON_TOGGLE.get()(open);
                }
                return true;
            }
            WM_KEYUP | WM_SYSKEYUP => return true,
            _ => {}
        }
    }
    let is_mouse = (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&message);
    if !OPEN.get() || (is_mouse && message != WM_MOUSEWHEEL) {
        return input::message(message, wparam, lparam);
    }
    match message {
        WM_CHAR => {
            // The console drops control characters: those keys are handled as keys
            push(Key::Text(ansi::decode(&[wparam as u8])));
            true
        }
        WM_KEYDOWN => {
            match key {
                VK_RETURN => push(Key::Enter),
                VK_TAB => push(Key::Tab),
                VK_BACK => push(Key::Backspace),
                VK_DELETE => push(Key::Delete),
                VK_LEFT => push(Key::Left),
                VK_RIGHT => push(Key::Right),
                VK_HOME => push(Key::Home),
                VK_END => push(Key::End),
                VK_UP => push(Key::Up),
                VK_DOWN => push(Key::Down),
                VK_PRIOR => push(Key::PageUp),
                VK_NEXT => push(Key::PageDown),
                0x56 if is_down(VK_CONTROL) => {
                    // SAFETY: the window is this thread's.
                    push(Key::Text(unsafe { clipboard(window) }.unwrap_or_default()));
                }
                _ => {}
            }
            true
        }
        WM_KEYUP | WM_DEADCHAR => true,
        // Would open the window's menu. Other system keys, such as Alt+F4, go on working
        WM_SYSKEYDOWN | WM_SYSKEYUP => key == VK_F10,
        WM_MOUSEWHEEL => {
            let delta = (wparam >> 16) as i16;
            push(Key::Wheel(isize::from(delta) / WHEEL_DELTA as isize));
            true
        }
        _ => false,
    }
}

fn is_down(key: u16) -> bool {
    // SAFETY: always safe to call.
    unsafe { GetKeyState(key.into()) < 0 }
}

/// # Safety
/// The window must belong to this thread.
unsafe fn clipboard(window: HWND) -> Option<String> {
    // SAFETY: the clipboard is open while its data is read, and the text ends with a zero.
    unsafe {
        if OpenClipboard(window) == 0 {
            return None;
        }
        let data: HGLOBAL = GetClipboardData(CF_UNICODETEXT);
        let mut text = None;
        if !data.is_null() {
            let start = GlobalLock(data).cast::<u16>();
            if !start.is_null() {
                let length = (0..).take_while(|index| *start.add(*index) != 0).count();
                let wide = std::slice::from_raw_parts(start, length);
                text = Some(String::from_utf16_lossy(wide).replace(['\r', '\n'], " "));
                GlobalUnlock(data);
            }
        }
        CloseClipboard();
        text
    }
}
