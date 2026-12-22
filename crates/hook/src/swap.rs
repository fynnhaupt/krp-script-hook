//! The moment before the finished picture is shown.

use std::cell::Cell;
use std::ffi::c_int;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use krp_script_hook_host::game::{Replaced, import};
use windows_sys::Win32::Graphics::Gdi::HDC;

type SwapBuffers = unsafe extern "system" fn(HDC) -> c_int;

static SWAP_BEFORE: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static SWAP: Cell<Option<Replaced>> = const { Cell::new(None) };
    static ON_SWAP: Cell<fn(HDC)> = const { Cell::new(|_| {}) };
}

/// Calls a function before the finished picture is shown. Finds its place by name, so it works
/// with every version of the game.
///
/// # Safety
/// Must run on the main thread of the game.
pub unsafe fn hook(on_swap: fn(HDC)) -> bool {
    let Some(place) = import("GDI32.dll", "SwapBuffers") else {
        return false;
    };
    ON_SWAP.set(on_swap);
    // SAFETY: the place holds `SwapBuffers`, which `swap` stands in for.
    let (replaced, before) = unsafe { Replaced::new(place, swap as *const () as usize) };
    SWAP_BEFORE.store(before, Relaxed);
    SWAP.set(Some(replaced));
    true
}

unsafe extern "system" fn swap(dc: HDC) -> c_int {
    ON_SWAP.get()(dc);
    // SAFETY: `hook` stored what was there before. Nothing can call this earlier, as the game's
    // main thread, which is the one that swaps, is in `hook` until then.
    unsafe {
        let before: SwapBuffers = std::mem::transmute(SWAP_BEFORE.load(Relaxed));
        before(dc)
    }
}

/// Takes the hook out.
///
/// # Safety
/// Must run on the main thread of the game.
pub unsafe fn unhook() {
    ON_SWAP.set(|_| {});
    if let Some(swap) = SWAP.take() {
        // SAFETY: guaranteed by the caller.
        unsafe { swap.restore(SWAP_BEFORE.load(Relaxed)) };
    }
}
