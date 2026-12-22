//! The server hook once more: the tests of the launcher need it as a DLL, and Cargo builds the
//! library as a DLL only outside `cargo test`. With a `slow.txt` in the server's folder it takes
//! long to load, and writes `loading.txt` before.

use std::ffi::c_void;
use std::path::PathBuf;
use std::time::Duration;

pub use krp_server_hook::krp_server_init;
use krp_server_hook::start::FOLDER;
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

#[unsafe(no_mangle)]
extern "system" fn DllMain(_module: *mut c_void, reason: u32, _: *mut c_void) -> i32 {
    let folder = PathBuf::from(std::env::var_os(FOLDER).unwrap_or_default());
    if reason == DLL_PROCESS_ATTACH && folder.join("slow.txt").exists() {
        let _ = std::fs::write(folder.join("loading.txt"), "");
        std::thread::sleep(Duration::from_secs(15));
    }
    1
}
