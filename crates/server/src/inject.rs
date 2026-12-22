//! Loads the hook into a server that has not run yet.

use std::ffi::c_void;
use std::io::Error;
use std::mem::transmute;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::process::Child;
use std::ptr::null;
use std::time::Duration;

use krp_server_hook::start::INIT;
use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE,
    TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::LibraryLoader::{
    DONT_RESOLVE_DLL_REFERENCES, GetModuleHandleW, GetProcAddress, LoadLibraryExW,
};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx};
use windows_sys::Win32::System::Threading::{
    CreateRemoteThread, GetExitCodeThread, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
    WaitForSingleObject,
};
use windows_sys::w;

/// How long loading the hook and its preparation may take
const PATIENCE: Duration = Duration::from_secs(20);

type Result<T> = std::result::Result<T, String>;

fn last_error() -> String {
    Error::last_os_error().to_string()
}

/// Loads the hook and calls its [`INIT`] function; returns the answer.
pub fn load(server: &Child, hook: &Path) -> Result<u32> {
    let path: Vec<u16> = hook.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the names end with a zero. Windows has `kernel32.dll` at the same address in every
    // process, and so its functions.
    let load_library = unsafe {
        let kernel = GetModuleHandleW(w!("kernel32.dll"));
        GetProcAddress(kernel, c"LoadLibraryW".as_ptr().cast())
    };
    let load_library = load_library.ok_or_else(last_error)? as usize;
    let path_there = copy(server, &path)?;
    // The answer is a part of the address, so it isn't used further
    if call(server, load_library, path_there)? == 0 {
        return Err(format!(
            "Windows didn't load {}; a virus scanner may have blocked it",
            hook.display()
        ));
    }

    let name = hook.file_name().unwrap_or_default().to_string_lossy();
    let init = module(server.id(), &name)? + init_offset(&path)?;
    call(server, init, std::ptr::null_mut())
}

/// Copies a text into the server's memory.
fn copy(server: &Child, text: &[u16]) -> Result<*mut c_void> {
    let process: HANDLE = server.as_raw_handle();
    let size = size_of_val(text);
    // SAFETY: the new memory in the server has room for the text.
    unsafe {
        let place = VirtualAllocEx(
            process,
            null(),
            size,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if place.is_null()
            || WriteProcessMemory(
                process,
                place,
                text.as_ptr().cast(),
                size,
                std::ptr::null_mut(),
            ) == 0
        {
            return Err(last_error());
        }
        Ok(place)
    }
}

/// Runs a function in the server, in a thread of its own.
fn call(server: &Child, function: usize, argument: *mut c_void) -> Result<u32> {
    // SAFETY: the function takes one pointer and returns a number of the thread's size, or half of
    // a pointer.
    unsafe {
        let thread = CreateRemoteThread(
            server.as_raw_handle(),
            null(),
            0,
            Some(transmute::<
                usize,
                unsafe extern "system" fn(*mut c_void) -> u32,
            >(function)),
            argument,
            0,
            std::ptr::null_mut(),
        );
        if thread.is_null() {
            return Err(last_error());
        }
        let thread = OwnedHandle::from_raw_handle(thread);
        if WaitForSingleObject(thread.as_raw_handle(), PATIENCE.as_millis() as u32) != WAIT_OBJECT_0
        {
            return Err("it takes too long".to_owned());
        }
        let mut answer = 0;
        if GetExitCodeThread(thread.as_raw_handle(), &mut answer) == 0 {
            return Err(last_error());
        }
        Ok(answer)
    }
}

fn snapshot(what: u32, process: u32) -> Result<OwnedHandle> {
    // SAFETY: always safe to call.
    let snapshot = unsafe { CreateToolhelp32Snapshot(what, process) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(last_error());
    }
    // SAFETY: the handle is new.
    Ok(unsafe { OwnedHandle::from_raw_handle(snapshot) })
}

/// Where a DLL is in the server. Asking may fail so early in the life of a process, so this tries
/// for a second.
fn module(process: u32, name: &str) -> Result<usize> {
    let mut result = Err(String::new());
    for _ in 0..100 {
        result = find_module(process, name);
        if result.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    result
}

fn find_module(process: u32, name: &str) -> Result<usize> {
    let snapshot = snapshot(TH32CS_SNAPMODULE, process)?;
    let mut entry = MODULEENTRY32W {
        dwSize: size_of::<MODULEENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: the entry has its size set.
    let mut found = unsafe { Module32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while found != 0 {
        let end = entry.szModule.iter().position(|unit| *unit == 0);
        let module = String::from_utf16_lossy(&entry.szModule[..end.unwrap_or_default()]);
        if module.eq_ignore_ascii_case(name) {
            return Ok(entry.modBaseAddr as usize);
        }
        // SAFETY: as above.
        found = unsafe { Module32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    Err(format!("{name} is not in the server"))
}

/// How far [`INIT`] is from the start of the hook's DLL, which is the same in every process.
fn init_offset(hook: &[u16]) -> Result<usize> {
    // SAFETY: the path ends with a zero. This way of loading runs nothing of the DLL.
    unsafe {
        let module = LoadLibraryExW(
            hook.as_ptr(),
            std::ptr::null_mut(),
            DONT_RESOLVE_DLL_REFERENCES,
        );
        if module.is_null() {
            return Err(last_error());
        }
        let init = GetProcAddress(module, INIT.as_ptr().cast()).ok_or_else(last_error)?;
        Ok(init as usize - module as usize)
    }
}

/// Lets the server run.
pub fn resume(server: &Child) -> Result<()> {
    let snapshot = snapshot(TH32CS_SNAPTHREAD, 0)?;
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut is_resumed = false;
    // SAFETY: the entry has its size set.
    let mut found = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) };
    while found != 0 {
        if entry.th32OwnerProcessID == server.id() {
            // SAFETY: always safe to call. Threads of Windows' own in there run already, and stay
            // as they are.
            unsafe {
                let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                if !thread.is_null() {
                    let thread = OwnedHandle::from_raw_handle(thread);
                    is_resumed |= ResumeThread(thread.as_raw_handle()) == 1;
                }
            }
        }
        // SAFETY: as above.
        found = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) };
    }
    if is_resumed {
        Ok(())
    } else {
        Err("its main thread doesn't start".to_owned())
    }
}
