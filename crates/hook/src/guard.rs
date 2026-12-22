//! Calls code that may crash. An access violation or a stack overflow in it ends the call, not
//! the game. How it was tried in the game: `docs/research/hook-points.md`.

use std::arch::global_asm;
use std::ffi::c_void;
use std::fmt;

use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, EXCEPTION_STACK_OVERFLOW};
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, EXCEPTION_RECORD, RtlUnwindEx};
use windows_sys::Win32::System::Threading::GetCurrentThreadStackLimits;

/// What ended a guarded call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Fault {
    pub code: u32,
    /// The instruction that did it.
    pub address: usize,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code as i32 {
            EXCEPTION_ACCESS_VIOLATION => f.write_str("access violation")?,
            EXCEPTION_STACK_OVERFLOW => f.write_str("stack overflow")?,
            _ => write!(f, "exception {:#x}", self.code)?,
        }
        write!(f, " at {:#x}", self.address)
    }
}

unsafe extern "C" {
    /// Calls `run(data)` and returns `0`, or `1` with `fault` filled.
    fn krp_guarded_call(
        run: unsafe extern "C" fn(*mut c_void),
        data: *mut c_void,
        fault: *mut Fault,
    ) -> usize;
    fn krp_guarded_call_landing();
    fn _resetstkoflw() -> i32;
}

// The handler finds the pointer to the fault at the bottom of the frame, above the 32 bytes that
// belong to the called function.
global_asm!(
    ".globl krp_guarded_call",
    ".globl krp_guarded_call_landing",
    ".seh_proc krp_guarded_call",
    "krp_guarded_call:",
    "sub rsp, 0x38",
    ".seh_stackalloc 0x38",
    ".seh_endprologue",
    ".seh_handler {handler}, @except",
    "mov [rsp + 0x20], r8",
    "mov rax, rcx",
    "mov rcx, rdx",
    "call rax",
    "xor eax, eax",
    "krp_guarded_call_landing:",
    "nop",
    "add rsp, 0x38",
    "ret",
    ".seh_endproc",
    handler = sym handler,
);

const CONTINUE_SEARCH: i32 = 1;
const UNWINDING: u32 = 0x66;
const FAULT_OFFSET: usize = 0x20;

#[repr(C)]
struct DispatcherContext {
    control_pc: u64,
    image_base: u64,
    function_entry: *mut c_void,
    establisher_frame: u64,
    target_ip: u64,
    context_record: *mut CONTEXT,
    language_handler: *mut c_void,
    handler_data: *mut c_void,
    history_table: *mut c_void,
}

/// # Safety
/// Only Windows calls this, for an exception under [`krp_guarded_call`].
unsafe extern "system" fn handler(
    record: *mut EXCEPTION_RECORD,
    frame: *mut c_void,
    context: *mut CONTEXT,
    dispatcher: *mut DispatcherContext,
) -> i32 {
    // SAFETY: Windows passes valid pointers, and the frame is that of `krp_guarded_call`.
    unsafe {
        if (*record).ExceptionFlags & UNWINDING != 0 {
            return CONTINUE_SEARCH;
        }
        let fault = frame.byte_add(FAULT_OFFSET).cast::<*mut Fault>().read();
        fault.write(Fault {
            code: (*record).ExceptionCode as u32,
            address: (*record).ExceptionAddress as usize,
        });
        // Goes on at the landing, with `1` as the result; doesn't return
        RtlUnwindEx(
            frame,
            krp_guarded_call_landing as *const () as *const c_void,
            record,
            std::ptr::without_provenance(1),
            context,
            (*dispatcher).history_table.cast(),
        );
    }
    CONTINUE_SEARCH
}

/// Runs a function. After a fault nothing in it was cleaned up: no destructors ran, and what it
/// locked or borrowed stays so.
pub fn call<R>(run: impl FnOnce() -> R) -> Result<R, Fault> {
    struct Job<F, R> {
        run: Option<F>,
        result: Option<R>,
    }
    unsafe extern "C" fn start<F: FnOnce() -> R, R>(job: *mut c_void) {
        // SAFETY: `call` passes its own job.
        let job = unsafe { &mut *job.cast::<Job<F, R>>() };
        if let Some(run) = job.run.take() {
            job.result = Some(run());
        }
    }
    fn starter<F: FnOnce() -> R, R>(_: &Job<F, R>) -> unsafe extern "C" fn(*mut c_void) {
        start::<F, R>
    }

    let mut job = Job {
        run: Some(run),
        result: None,
    };
    let mut fault = Fault {
        code: 0,
        address: 0,
    };
    let run = starter(&job);
    // SAFETY: `run` fits the job, and both live until the call returns.
    let failed = unsafe { krp_guarded_call(run, (&raw mut job).cast(), &mut fault) } != 0;
    if failed && fault.code as i32 == EXCEPTION_STACK_OVERFLOW {
        // Without this, the next overflow ends the game.
        // SAFETY: the overflown part of the stack has been left.
        unsafe { _resetstkoflw() };
    }
    match job.result {
        Some(result) if !failed => Ok(result),
        _ => Err(fault),
    }
}

/// Whether enough of the stack is left for a function of the hook. A script that calls itself
/// without end could otherwise overflow it while the hook holds a lock, which nothing would open
/// again.
pub fn has_stack() -> bool {
    const NEEDED: usize = 0x1_0000;
    let (mut low, mut high) = (0, 0);
    // SAFETY: always safe to call.
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    let here = (&raw const low) as usize;
    here - low > NEEDED
}

#[cfg(test)]
mod tests {
    use std::hint::black_box;

    use super::*;

    fn read(address: usize) -> u8 {
        // SAFETY: none; the test wants the fault.
        unsafe { (black_box(address) as *const u8).read_volatile() }
    }

    #[expect(unconditional_recursion, reason = "the test wants the overflow")]
    fn overflow(depth: usize) -> usize {
        let filler = black_box([depth; 64]);
        overflow(depth + 1) + filler[depth % 64]
    }

    #[test]
    fn returns_what_the_function_returns() {
        assert_eq!(call(|| "done".to_owned()), Ok("done".to_owned()));
    }

    #[test]
    fn survives_access_violations() {
        for _ in 0..3 {
            let fault = call(|| read(8)).unwrap_err();
            assert_eq!(fault.code as i32, EXCEPTION_ACCESS_VIOLATION);
        }
    }

    #[test]
    fn survives_stack_overflows() {
        for _ in 0..3 {
            let fault = call(|| overflow(0)).unwrap_err();
            assert_eq!(fault.code as i32, EXCEPTION_STACK_OVERFLOW);
        }
    }

    #[test]
    fn an_inner_guard_catches_first() {
        let result = call(|| call(|| read(8)).is_err());
        assert_eq!(result, Ok(true));
    }
}
