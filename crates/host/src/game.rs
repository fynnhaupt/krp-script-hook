//! The running game: which version it is, and the places where the hook gets control. The
//! addresses are RVAs for `release14`; where they come from: `docs/research/hook-points.md`.

use std::arch::global_asm;
use std::cell::Cell;
use std::ffi::{CStr, c_char, c_int};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::Graphics::Gdi::HDC;
use windows_sys::Win32::System::Diagnostics::Debug::{
    IMAGE_DIRECTORY_ENTRY_IMPORT, IMAGE_NT_HEADERS64,
};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW,
    GetModuleHandleW,
};
use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::SystemServices::{IMAGE_DOS_HEADER, IMAGE_IMPORT_DESCRIPTOR};

pub const VERSION: &str = "release14";
/// The time stamp in the header of `release14`, which needs no address of the game's own.
const TIME_STAMP: u32 = 0x68E2_7CCB;
const VERSION_FUNCTION: usize = 0x3BE60;
const DISPATCHER_POINTER: usize = 0x60BDB8;
const ENGINE_DISPATCHER: usize = 0x16FD90;

/// The image base of `kart.exe`.
pub fn base() -> usize {
    static BASE: AtomicUsize = AtomicUsize::new(0);
    match BASE.load(Relaxed) {
        0 => {
            // SAFETY: a null name asks for the running executable, which always exists.
            let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
            BASE.store(base, Relaxed);
            base
        }
        base => base,
    }
}

fn headers() -> &'static IMAGE_NT_HEADERS64 {
    // SAFETY: every loaded executable starts with these headers.
    unsafe {
        let dos = base() as *const IMAGE_DOS_HEADER;
        &*dos.byte_add((*dos).e_lfanew as usize).cast()
    }
}

/// Whether this is the version whose addresses the hook knows.
pub fn is_known() -> bool {
    if headers().FileHeader.TimeDateStamp != TIME_STAMP {
        return false;
    }
    // SAFETY: the time stamp fits, so the function is there. It returns a static string.
    let version = unsafe {
        let version: extern "C" fn() -> *const c_char =
            std::mem::transmute(base() + VERSION_FUNCTION);
        CStr::from_ptr(version())
    };
    version.to_bytes() == VERSION.as_bytes()
}

/// The place where `kart.exe` keeps the address of a function it imports.
fn import(library: &str, function: &str) -> Option<*mut usize> {
    let base = base();
    let table = headers().OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT as usize];
    let mut descriptor = (base + table.VirtualAddress as usize) as *const IMAGE_IMPORT_DESCRIPTOR;
    // SAFETY: Windows has used this table to load the executable, so it is well formed: a list of
    // libraries, each with a list of names and one of addresses, all ended by zeros.
    unsafe {
        while (*descriptor).Name != 0 {
            let name = CStr::from_ptr((base + (*descriptor).Name as usize) as *const c_char);
            let names = (*descriptor).Anonymous.OriginalFirstThunk as usize;
            if names != 0 && name.to_bytes().eq_ignore_ascii_case(library.as_bytes()) {
                let mut entry = (base + names) as *const usize;
                let mut address = (base + (*descriptor).FirstThunk as usize) as *mut usize;
                while *entry != 0 {
                    // The highest bit marks an import by number, others lead to a name after two
                    // bytes
                    if (*entry as isize) > 0 {
                        let name = CStr::from_ptr((base + *entry + 2) as *const c_char);
                        if name.to_bytes() == function.as_bytes() {
                            return Some(address);
                        }
                    }
                    entry = entry.add(1);
                    address = address.add(1);
                }
            }
            descriptor = descriptor.add(1);
        }
    }
    None
}

/// A pointer of the game's that the hook replaced with a function of its own.
struct Replaced {
    place: *mut usize,
    own: usize,
}

impl Replaced {
    /// Returns what the pointer held.
    ///
    /// # Safety
    /// Must run on the main thread. `place` must hold a function that fits `own`.
    unsafe fn new(place: *mut usize, own: usize) -> (Self, usize) {
        // SAFETY: guaranteed by the caller.
        let before = unsafe { place.read() };
        // SAFETY: as above.
        unsafe { write_pointer(place, own) };
        (Self { place, own }, before)
    }

    /// Puts the pointer back, unless somebody else has replaced it since: their function still
    /// calls the hook's.
    ///
    /// # Safety
    /// Must run on the main thread.
    unsafe fn restore(self, before: usize) {
        // SAFETY: `new` got a valid place.
        unsafe {
            if self.place.read() == self.own {
                write_pointer(self.place, before);
            }
        }
    }
}

/// Keeps the hook's DLL in memory until the game has closed. Other plugins may still call its
/// functions, and so may threads that a script left behind.
pub fn stay_loaded() {
    let mut module = std::ptr::null_mut();
    // SAFETY: the address belongs to this DLL.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
            stay_loaded as *const () as *const u16,
            &mut module,
        );
    }
}

/// # Safety
/// `place` must be a pointer in the game that may hold `value`.
unsafe fn write_pointer(place: *mut usize, value: usize) {
    let size = size_of::<usize>();
    let mut protection = 0;
    // SAFETY: the caller answers for the place; imports are read-only until this.
    unsafe {
        VirtualProtect(place.cast(), size, PAGE_READWRITE, &mut protection);
        place.write(value);
        VirtualProtect(place.cast(), size, protection, &mut protection);
    }
}

type SwapBuffers = unsafe extern "system" fn(HDC) -> c_int;

static SWAP_BEFORE: AtomicUsize = AtomicUsize::new(0);
/// What the engine dispatcher pointer held; the trampoline goes on there.
static ENGINE_BEFORE: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static SWAP: Cell<Option<Replaced>> = const { Cell::new(None) };
    static DISPATCH: Cell<Option<Replaced>> = const { Cell::new(None) };
    static ON_SWAP: Cell<fn(HDC)> = const { Cell::new(|_| {}) };
    static ON_ENGINE_CALL: Cell<fn(&mut EngineCall) -> bool> = const { Cell::new(|_| false) };
}

/// Calls a function before the finished picture is shown. Finds its place by name, so it works
/// with every version of the game.
///
/// # Safety
/// Must run on the main thread of the game.
pub unsafe fn hook_swap(on_swap: fn(HDC)) -> bool {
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
    // SAFETY: `hook_swap` stored what was there before. Nothing can call this earlier, as the
    // game's main thread, which is the one that swaps, is in `hook_swap` until then.
    unsafe {
        let before: SwapBuffers = std::mem::transmute(SWAP_BEFORE.load(Relaxed));
        before(dc)
    }
}

/// Shows every engine call to a function, which may change its arguments or answer it: then it
/// sets [`EngineCall::answer`] and returns `true`.
///
/// # Safety
/// Must run on the main thread of a game that [`is_known`].
pub unsafe fn hook_engine_calls(on_engine_call: fn(&mut EngineCall) -> bool) {
    let place = (base() + DISPATCHER_POINTER) as *mut usize;
    // SAFETY: guaranteed by the caller. Another plugin may have replaced the pointer already.
    let before = unsafe { place.read() };
    ENGINE_BEFORE.store(before, Relaxed);
    ON_ENGINE_CALL.set(on_engine_call);
    // SAFETY: as above.
    let (replaced, _) = unsafe { Replaced::new(place, krp_engine_call as *const () as usize) };
    DISPATCH.set(Some(replaced));
}

/// Whether the hook runs in a game whose memory it can read.
pub fn is_hooked() -> bool {
    ENGINE_BEFORE.load(Relaxed) != 0
}

/// The engine dispatcher itself, so the hook's own calls don't come back to it. The first argument
/// is the engine call's id; a `float` goes as a `double`.
///
/// # Safety
/// Only in a game that [`is_hooked`]. The arguments of a call must be the ones that the engine
/// call takes, and only the main thread may call.
pub unsafe fn engine() -> unsafe extern "C" fn(c_int, ...) -> c_int {
    // SAFETY: the caller has checked the version, which has the function there.
    unsafe { std::mem::transmute(base() + ENGINE_DISPATCHER) }
}

/// Takes all hooks out.
///
/// # Safety
/// Must run on the main thread of the game.
pub unsafe fn unhook() {
    ON_SWAP.set(|_| {});
    ON_ENGINE_CALL.set(|_| false);
    // SAFETY: guaranteed by the caller.
    unsafe {
        if let Some(swap) = SWAP.take() {
            swap.restore(SWAP_BEFORE.load(Relaxed));
        }
        if let Some(dispatch) = DISPATCH.take() {
            dispatch.restore(ENGINE_BEFORE.load(Relaxed));
        }
    }
}

/// An engine call on its way from the game module to the engine, as [`krp_engine_call`] lays it
/// out on the stack: the registers that can hold the first arguments, and what lies above them.
#[repr(C)]
pub struct EngineCall {
    xmm: [[u64; 2]; 4],
    pub answer: u64,
    id: u64,
    registers: [u64; 3],
    return_address: u64,
    shadow_space: [u64; 4],
    stack: [u64; 8],
}

impl EngineCall {
    pub fn id(&self) -> u32 {
        self.id as u32
    }

    /// An argument after the id, counted from 0, as the bits that the register or the stack has.
    pub fn argument(&self, index: usize) -> u64 {
        match index {
            0..3 => self.registers[index],
            _ => self.stack[index - 3],
        }
    }

    /// Replaces an argument, counted as in [`argument`](Self::argument).
    fn set(&mut self, index: usize, bits: u64) {
        match index {
            0..3 => self.registers[index] = bits,
            _ => self.stack[index - 3] = bits,
        }
    }

    pub fn set_int(&mut self, index: usize, value: i32) {
        self.set(index, value as u32 as u64);
    }

    pub fn set_pointer(&mut self, index: usize, value: usize) {
        self.set(index, value as u64);
    }

    /// Among variable arguments a `double` comes in both kinds of register.
    pub fn set_double(&mut self, index: usize, value: f64) {
        self.set(index, value.to_bits());
        if index < 3 {
            self.xmm[index + 1][0] = value.to_bits();
        }
    }
}

unsafe extern "C" {
    /// Stands in for the engine dispatcher. Unless the call was answered, it jumps to the
    /// original with registers and stack as they came, so variable arguments pass through.
    fn krp_engine_call();
}

global_asm!(
    ".globl krp_engine_call",
    ".seh_proc krp_engine_call",
    "krp_engine_call:",
    "push r9",
    ".seh_stackalloc 8",
    "push r8",
    ".seh_stackalloc 8",
    "push rdx",
    ".seh_stackalloc 8",
    "push rcx",
    ".seh_stackalloc 8",
    "sub rsp, 0x68",
    ".seh_stackalloc 0x68",
    ".seh_endprologue",
    "movups [rsp + 0x20], xmm0",
    "movups [rsp + 0x30], xmm1",
    "movups [rsp + 0x40], xmm2",
    "movups [rsp + 0x50], xmm3",
    "lea rcx, [rsp + 0x20]",
    "call {on_engine_call}",
    "test al, al",
    "jne 2f",
    "movups xmm0, [rsp + 0x20]",
    "movups xmm1, [rsp + 0x30]",
    "movups xmm2, [rsp + 0x40]",
    "movups xmm3, [rsp + 0x50]",
    "add rsp, 0x68",
    "pop rcx",
    "pop rdx",
    "pop r8",
    "pop r9",
    "jmp qword ptr [rip + {before}]",
    "2:",
    "mov rax, [rsp + 0x60]",
    "add rsp, 0x88",
    "ret",
    ".seh_endproc",
    on_engine_call = sym on_engine_call,
    before = sym ENGINE_BEFORE,
);

unsafe extern "C" fn on_engine_call(call: *mut EngineCall) -> bool {
    // SAFETY: the trampoline passes its own stack frame.
    let call = unsafe { &mut *call };
    ON_ENGINE_CALL.get()(call)
}

/// # Safety
/// `rva` must hold a `T` in a game that [`is_known`], and only the main thread may ask.
pub unsafe fn read<T: Copy>(rva: usize) -> T {
    // SAFETY: guaranteed by the caller.
    unsafe { ((base() + rva) as *const T).read_unaligned() }
}

/// # Safety
/// As for [`read`], and the game must cope with the new value.
pub unsafe fn write<T: Copy>(rva: usize, value: T) {
    // SAFETY: guaranteed by the caller.
    unsafe { ((base() + rva) as *mut T).write_unaligned(value) };
}
