//! The C interface between the server hook and a server script. A script written with the crate
//! doesn't need it.
//!
//! It works like [that for players' scripts](crate::abi) and shares its types, but has a version
//! and an entry of its own.

use std::ffi::{c_char, c_void};

pub use crate::abi::{Call, Frame, ScriptId, Status, Str, Version};

/// The version of the interface in this crate.
pub const VERSION: Version = Version { major: 0, minor: 1 };

/// The name of the function that a server script exports; see [`Entry`].
pub const ENTRY: &std::ffi::CStr = c"krp_script_hook_server_script";

/// The function that a server script exports as [`ENTRY`].
pub type Entry = unsafe extern "C" fn() -> *const Descriptor;

/// What a server script tells the hook about itself. Differs from
/// [`Descriptor`](crate::abi::Descriptor) only in what `api` leads to.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Descriptor {
    /// The interface the script was built with. Stays the first field in every version.
    pub version: Version,
    /// Starts the script and writes its state, which the hook passes back to `call`.
    pub load:
        unsafe extern "C" fn(api: *const Api, script: ScriptId, state: *mut *mut c_void) -> Status,
    /// Calls the script. `data` depends on the kind. Of the kinds, a server script gets
    /// [`Call::Unload`] and [`Call::Frame`].
    pub call: unsafe extern "C" fn(state: *mut c_void, kind: u32, data: *const c_void) -> Status,
}

/// What the hook offers. All functions but `log` may only be called on the server's main thread,
/// from inside a call into the script.
#[repr(C)]
pub struct Api {
    /// The hook's version of the interface. Stays the first field in every version.
    pub version: Version,
    /// Writes a line into the log, with a [`Level`](crate::abi::Level). Works on every thread.
    pub log: unsafe extern "C" fn(ScriptId, level: u32, text: Str),
    /// Writes the script's name into a buffer and returns the size it needs.
    pub name: unsafe extern "C" fn(ScriptId, buffer: *mut c_char, size: usize) -> usize,
    /// Writes the script's folder into a buffer and returns the size it needs.
    pub folder: unsafe extern "C" fn(ScriptId, buffer: *mut c_char, size: usize) -> usize,
}

impl std::fmt::Debug for Api {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Api")
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}
