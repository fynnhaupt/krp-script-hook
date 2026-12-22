//! What the probe reads and calls inside `kart.exe`. The addresses are RVAs for `release14`;
//! where they come from: `docs/research/launch.md` and `docs/research/game-state.md`.

use std::ffi::{CStr, c_char, c_int};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use crate::memory::{Origins, SLOT_SIZE};

const DISPATCHER_POINTER: usize = 0x60BDB8;
const DISPATCHER: usize = 0x16FD90;
const SCREEN_NAMES: usize = 0x3E98E0;
const SCREEN_STACK: usize = 0x66E300;
const SCREEN_DEPTH: usize = 0x5722D8;
const LOCAL_SLOT: usize = 0x67AD10;
const SLOTS: usize = 0x6F8540;
/// The window's width as the game read it when it made the window.
const WINDOW_WIDTH: usize = 0x66B9C8;
const FIND_VEHICLE: usize = 0x1E90B0;

const TESTING_PIT_CALLBACK: usize = 0x111BC0;
const TRACK_PANEL_CALLBACK: usize = 0x11FCD0;
const EXIT_DIALOG_CALLBACK: usize = 0x112790;

/// The image base of `kart.exe`, set once [`hook`] has recognized the game.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The engine dispatcher; the trampoline jumps to it.
pub static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

type Dispatch = unsafe extern "C" fn(c_int, ...) -> c_int;
/// Variadic, because such a call puts each `double` into the integer register too. So it reaches
/// functions that take integers, floats or both.
type AnyFunction = unsafe extern "C" fn(f64, ...) -> i64;
type PanelCallback = unsafe extern "C" fn(u32, c_int, i64, *const c_char) -> i64;

unsafe extern "system" {
    fn GetModuleHandleA(name: *const c_char) -> usize;
}

/// Replaces the engine dispatcher pointer. Fails, changing nothing, if it does not hold the
/// address known from `release14`.
///
/// # Safety
/// Must run on the game's main thread, inside a plugin's `Startup`.
pub unsafe fn hook(trampoline: usize) -> Result<(), usize> {
    // SAFETY: a null name asks for the running executable, which always exists.
    let base = unsafe { GetModuleHandleA(ptr::null()) };
    let pointer = (base + DISPATCHER_POINTER) as *mut usize;
    // SAFETY: the caller is inside the game, whose image covers this address.
    let current = unsafe { pointer.read() };
    if current != base + DISPATCHER {
        return Err(current);
    }
    BASE.store(base, Relaxed);
    ORIGINAL.store(current, Relaxed);
    // SAFETY: the pointer lies in `.data`, and only the main thread uses it.
    unsafe { pointer.write(trampoline) };
    Ok(())
}

/// Puts the engine dispatcher pointer back.
///
/// # Safety
/// Must run on the game's main thread.
pub unsafe fn unhook() {
    let base = BASE.load(Relaxed);
    if base != 0 {
        // SAFETY: `hook` checked and wrote this address.
        unsafe { ((base + DISPATCHER_POINTER) as *mut usize).write(ORIGINAL.load(Relaxed)) };
    }
}

/// # Safety
/// `rva` must hold a `T` in the hooked game.
unsafe fn read<T: Copy>(rva: usize) -> T {
    // SAFETY: guaranteed by the caller.
    unsafe { ptr::read_unaligned((BASE.load(Relaxed) + rva) as *const T) }
}

/// The current screen's path, such as `pit/time_trial`.
///
/// # Safety
/// Must run on the main thread of the hooked game.
pub unsafe fn screen() -> String {
    // SAFETY: the screen stack is static data; indices are checked before use.
    unsafe {
        let Ok(depth @ 1..) = usize::try_from(read::<i32>(SCREEN_DEPTH)) else {
            return String::new();
        };
        let entry = SCREEN_STACK + 596 * (depth - 1);
        let count = read::<i32>(entry + 0x4).clamp(0, 4) as usize;
        let names: Vec<_> = (0..count)
            .map(|i| match read::<i32>(entry + 0x8 + 4 * i) {
                number @ 1..=35 => {
                    let name: *const c_char = read(SCREEN_NAMES + 40 * (number as usize - 1));
                    CStr::from_ptr(name).to_string_lossy().into_owned()
                }
                number => number.to_string(),
            })
            .collect();
        names.join("/")
    }
}

/// The local kart's state, for the log.
///
/// # Safety
/// Must run on the main thread of the hooked game.
pub unsafe fn kart() -> String {
    // SAFETY: the kart slots are static data; the index is checked before use.
    unsafe {
        let number: i32 = read(LOCAL_SLOT);
        if !(1..=50).contains(&number) {
            return "no kart".to_owned();
        }
        let slot = SLOTS + SLOT_SIZE * (number as usize - 1);
        let float = |offset| read::<f32>(slot + offset);
        format!(
            "on-track={} x={:.2} y={:.2} z={:.2} data={:?}",
            read::<i32>(slot + 0x85B8),
            float(0x85C8),
            float(0x85D8),
            float(0x85E8),
            // The six values behind `RaceVehicleData`, not all of them understood
            [0x85FC, 0x8614, 0x8630, 0x8634, 0x8648, 0x865C].map(float),
        )
    }
}

/// # Safety
/// Must run on the main thread of the hooked game, with no screen function on the stack.
unsafe fn panel(rva: usize, event: c_int, widget: *const c_char) {
    // SAFETY: the address is one of the panel callbacks, which all have this signature.
    unsafe {
        let callback: PanelCallback = std::mem::transmute(BASE.load(Relaxed) + rva);
        callback(0, event, 0, widget);
    }
}

/// # Safety
/// As for [`panel`], and the current screen must be `pit/time_trial`.
pub unsafe fn start() {
    // SAFETY: guaranteed by the caller.
    unsafe { panel(TESTING_PIT_CALLBACK, 9, c"ID_START".as_ptr()) }
}

/// # Safety
/// As for [`panel`], and the current screen must be `mtrack`.
pub unsafe fn to_pit() {
    // SAFETY: guaranteed by the caller.
    unsafe { panel(TRACK_PANEL_CALLBACK, 7, ptr::null()) }
}

/// # Safety
/// As for [`panel`], and the current screen must be `pit/time_trial`.
pub unsafe fn leave() {
    // SAFETY: guaranteed by the caller.
    unsafe { panel(EXIT_DIALOG_CALLBACK, 7, ptr::null()) }
}

/// # Safety
/// Must run on the main thread of the hooked game.
unsafe fn dispatcher() -> Dispatch {
    // SAFETY: `hook` stored the engine dispatcher's address, and this is its signature.
    unsafe { std::mem::transmute(ORIGINAL.load(Relaxed)) }
}

#[repr(align(16))]
struct Scratch(std::cell::UnsafeCell<[u8; 0x10000]>);
// SAFETY: only the game's main thread reads and writes it, through addresses.
unsafe impl Sync for Scratch {}
static SCRATCH: Scratch = Scratch(std::cell::UnsafeCell::new([0; 0x10000]));

/// Where address expressions start from; see [`crate::memory::address`].
///
/// # Safety
/// Must run on the main thread of the hooked game.
pub unsafe fn origins() -> Origins {
    let base = BASE.load(Relaxed);
    // SAFETY: the kart slots are static data; the index is checked before use, and the lookup
    // takes any handle.
    unsafe {
        let number: i32 = read(LOCAL_SLOT);
        let slot = (1..=50)
            .contains(&number)
            .then(|| SLOTS + SLOT_SIZE * (number as usize - 1));
        let find: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(base + FIND_VEHICLE);
        Origins {
            base,
            kart: slot
                .map(|slot| find(read(slot + 4)))
                .filter(|kart| *kart != 0),
            slot: slot.map(|slot| base + slot),
            slots: base + SLOTS,
            scratch: SCRATCH.0.get() as usize,
        }
    }
}

pub const MAX_ARGUMENTS: usize = 16;

/// Calls any function with raw arguments and returns `rax`.
///
/// # Safety
/// Must run on the main thread of the hooked game. The address must hold a function that takes
/// these arguments.
pub unsafe fn call(address: usize, arguments: &[u64]) -> i64 {
    let mut all = [0.0; MAX_ARGUMENTS];
    for (slot, argument) in all.iter_mut().zip(arguments) {
        *slot = f64::from_bits(*argument);
    }
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = all;
    // SAFETY: guaranteed by the caller. Arguments beyond the function's own are ignored.
    unsafe {
        let function: AnyFunction = std::mem::transmute(address);
        function(a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p)
    }
}

/// # Safety
/// Must run on the main thread of the hooked game.
pub unsafe fn quit() {
    // SAFETY: engine call 35 takes no arguments.
    unsafe { dispatcher()(35) };
}

/// Takes a screenshot; `false` if the game started minimized. Its window then has no size, and the
/// JPEG library ends the game over an empty picture.
///
/// # Safety
/// Must run on the main thread of the hooked game.
pub unsafe fn screenshot(folder: &CStr) -> bool {
    // SAFETY: static data.
    if unsafe { read::<i32>(WINDOW_WIDTH) } == 0 {
        return false;
    }
    // SAFETY: engine call 29 takes a folder and copies it.
    unsafe { dispatcher()(29, folder.as_ptr()) };
    true
}
