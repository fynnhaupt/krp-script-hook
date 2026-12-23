//! Loads the scripts and calls them. What the two kinds of script don't have in common comes with
//! a [`Kind`].
//!
//! The state belongs to the main thread. It is never borrowed while a script runs: a script calls
//! back into it, and a crash inside would leave it borrowed for good.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{CStr, c_char, c_void};
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use krp_script_hook_sdk::abi::{self, Call, Descriptor, Entry, Level, ScriptId, Status, Str};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::LibraryLoader::{
    AddDllDirectory, GetProcAddress, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LoadLibraryExW,
};

use crate::talk::Presence;
use crate::{guard, log, talk};

/// A kind of script: for players or for a server.
pub struct Kind {
    /// The version of the interface that the hook has for it
    pub version: abi::Version,
    /// The name of the function that such a script exports
    pub entry: &'static CStr,
    /// The hook's functions, which a script gets when it starts: a static of the `Api` of its kind
    pub api: *const c_void,
    /// What a user updates if a script needs a newer version of the interface
    pub product: &'static str,
    /// The entry of the other kind, and what such a script is
    pub other: (&'static CStr, &'static str),
    /// Frees what a script owned
    pub forget: fn(ScriptId),
    /// Tells a script that the one with this name has started or stopped
    pub tell_presence: fn(ScriptId, &str, Presence),
}

// SAFETY: `api` leads to a static that never changes.
unsafe impl Sync for Kind {}

pub struct Script {
    pub name: String,
    pub folder: PathBuf,
    descriptor: Descriptor,
    state: *mut c_void,
    last_error: String,
}

#[derive(Default)]
pub struct Host {
    kind: Option<&'static Kind>,
    scripts_folder: PathBuf,
    scripts: BTreeMap<ScriptId, Script>,
    /// The names of those that crashed, which stay off until the game or the server ends
    crashed: BTreeSet<String>,
    /// How many calls into scripts are on the stack
    calls: u32,
    /// Tell scripts what happened where they couldn't be called
    events: Vec<Box<dyn FnOnce()>>,
}

impl Host {
    pub fn script(&self, id: ScriptId) -> Option<&Script> {
        self.scripts.get(&id)
    }

    fn kind(&self) -> &'static Kind {
        self.kind.expect("scripts are started after `init`")
    }
}

thread_local! {
    static HOST: RefCell<Host> = RefCell::default();
}

/// None has 0: that is the server among the scripts in a player's game.
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

pub fn with<R>(run: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with_borrow_mut(run)
}

/// Sets where the scripts are, and of which kind.
pub fn init(scripts_folder: &Path, kind: &'static Kind) {
    with(|host| {
        host.scripts_folder = scripts_folder.to_owned();
        host.kind = Some(kind);
    });
}

/// The names of the folders in the scripts folder.
fn installed() -> Vec<String> {
    let folder = with(|host| host.scripts_folder.clone());
    let Ok(entries) = fs::read_dir(&folder) else {
        return vec![];
    };
    let mut names: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_unstable();
    names
}

/// The numbers of the scripts that run.
pub fn ids() -> Vec<ScriptId> {
    with(|host| host.scripts.keys().copied().collect())
}

/// The names of the scripts that run.
pub fn running() -> Vec<String> {
    with(|host| {
        host.scripts
            .values()
            .map(|script| script.name.clone())
            .collect()
    })
}

/// The number of the script with this name, if it runs.
pub fn find(name: &str) -> Option<ScriptId> {
    with(|host| {
        let mut scripts = host.scripts.iter();
        scripts.find_map(|(id, script)| (script.name == name).then_some(*id))
    })
}

pub fn is_running(name: &str) -> bool {
    find(name).is_some()
}

/// The name of a script that runs.
pub fn name(id: ScriptId) -> String {
    with(|host| host.script(id).map(|script| script.name.clone())).unwrap_or_default()
}

/// Starts all scripts but those that have crashed, also again after [`stop_all`].
pub fn start_all() {
    let mut names = installed();
    with(|host| names.retain(|name| !host.crashed.contains(name)));
    for name in names {
        if let Err(error) = start(&name) {
            log::error(error);
        }
    }
}

/// Starts a script from the scripts folder.
fn start(name: &str) -> Result<(), String> {
    let id = NEXT_ID.fetch_add(1, Relaxed);
    log::set_name(id, name);
    let (folder, descriptor) = load(name)?;
    with(|host| {
        host.scripts.insert(
            id,
            Script {
                name: name.to_owned(),
                folder,
                descriptor,
                state: std::ptr::null_mut(),
                last_error: String::new(),
            },
        );
    });
    talk::started(id, name);
    let api = with(|host| host.kind().api).cast();
    let mut state = std::ptr::null_mut();
    // SAFETY: the script gets the hook's own functions and a place for its state.
    let result = counted(|| guard::call(|| unsafe { (descriptor.load)(api, id, &mut state) }));
    if result == Ok(abi::OK) {
        with(|host| {
            if let Some(script) = host.scripts.get_mut(&id) {
                script.state = state;
            }
        });
        log::info(format!("started {name}"));
        return Ok(());
    }
    remove(id);
    if result != Ok(abi::FAILED) {
        note_crash(name);
    }
    // The script has logged the reason, unless it is a fault
    let reason = match result {
        Err(fault) => format!(": {fault}"),
        Ok(_) => String::new(),
    };
    Err(format!("{name} did not start{reason}"))
}

/// Loads a script's DLL.
fn load(name: &str) -> Result<(PathBuf, Descriptor), String> {
    let crashed = |fault| {
        note_crash(name);
        format!("{name} can't be loaded: {fault}")
    };
    let folder = with(|host| host.scripts_folder.join(name));
    let dll = folder.join(format!("{name}.dll"));
    if !dll.is_file() {
        return Err(format!(
            "{name} is no script: scripts\\{name}\\{name}.dll is missing"
        ));
    }

    // DLLs that the script brings along
    let wide_folder = wide(&folder);
    let wide_dll = wide(&dll);
    // SAFETY: both paths end with a zero.
    let module = guard::call(|| unsafe {
        AddDllDirectory(wide_folder.as_ptr());
        LoadLibraryExW(
            wide_dll.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        )
    })
    .map_err(crashed)?;
    if module.is_null() {
        // SAFETY: always safe to call.
        let error = std::io::Error::from_raw_os_error(unsafe { GetLastError() } as i32);
        return Err(format!("{name} can't be loaded: {error}"));
    }
    let kind = with(|host| host.kind());
    // SAFETY: the module stays loaded, and the name ends with a zero.
    let export = |entry: &CStr| unsafe { GetProcAddress(module, entry.as_ptr().cast()) };
    let Some(entry) = export(kind.entry) else {
        let (other, what) = kind.other;
        return Err(match export(other) {
            Some(_) => format!("{name} is {what}"),
            None => format!("{name} is not a script: it doesn't use the SDK's macro"),
        });
    };
    // SAFETY: a function of this name has this signature. The kinds differ only in where `api` leads.
    let entry: Entry = unsafe { std::mem::transmute(entry) };
    // SAFETY: the version is the first field in every version of the interface, and the rest is
    // only read if it fits.
    let descriptor = guard::call(|| unsafe {
        let descriptor = entry();
        let version = descriptor.cast::<abi::Version>().read();
        if kind.version.runs(version) {
            Ok(descriptor.read())
        } else {
            Err(version)
        }
    })
    .map_err(crashed)?;
    match descriptor {
        Ok(descriptor) => Ok((folder, descriptor)),
        Err(version) => {
            let hook = kind.version;
            let advice = if (version.major, version.minor) > (hook.major, hook.minor) {
                format!("update {}", kind.product)
            } else {
                "the script needs a new build".to_owned()
            };
            Err(format!(
                "{name} was built for version {}.{} of the interface, {} has {}.{}: {advice}",
                version.major, version.minor, kind.product, hook.major, hook.minor
            ))
        }
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn note_crash(name: &str) {
    with(|host| host.crashed.insert(name.to_owned()));
}

/// Stops all scripts. Must not run while a script is called. Returns whether [`start_all`] can
/// start any of them again: not those that crash while they stop.
pub fn stop_all() -> bool {
    let ids = ids();
    let mut can_return = false;
    for id in ids {
        if call_with(id, Call::Unload, std::ptr::null()) {
            let name = remove(id);
            log::info(format!("stopped {name}"));
            can_return = true;
        }
    }
    // Not for those that start later
    with(|host| host.events.clear());
    talk::clear();
    can_return
}

/// Forgets a script and frees what it owns. Its DLL stays in memory: a thread it left behind
/// would crash the game otherwise.
fn remove(id: ScriptId) -> String {
    // First of all, so that a crash further down doesn't leave a crashed script running
    let script = with(|host| host.scripts.remove(&id));
    let name = script.map(|script| script.name).unwrap_or_default();
    talk::stopped(id, &name);
    with(|host| host.kind().forget)(id);
    name
}

/// Counts a call into a script while it runs. The call must come back even if the script crashes.
fn counted<R>(call: impl FnOnce() -> R) -> R {
    with(|host| host.calls += 1);
    let result = call();
    with(|host| host.calls -= 1);
    result
}

/// Calls a script with the data that belongs to the kind. Returns whether it runs on; if not, it
/// crashed.
pub fn call<T>(id: ScriptId, kind: Call, data: &T) -> bool {
    call_with(id, kind, (&raw const *data).cast())
}

/// Calls a script; `false` if it crashed and is gone.
fn call_with(id: ScriptId, kind: Call, data: *const c_void) -> bool {
    let Some((call, state)) = with(|host| {
        let script = host.scripts.get(&id)?;
        Some((script.descriptor.call, script.state))
    }) else {
        return false;
    };
    // SAFETY: the state is the script's own, and callers pass the data that fits the kind.
    let result = counted(|| guard::call(|| unsafe { call(state, kind as u32, data) }));
    let reason = match result {
        Ok(abi::PANICKED) => "a panic".to_owned(),
        Err(fault) => fault.to_string(),
        Ok(_) => return true,
    };
    let name = remove(id);
    note_crash(&name);
    log::error(format!("{name} is switched off after {reason}"));
    false
}

pub fn call_all<T>(kind: Call, data: &T) {
    for id in ids() {
        call(id, kind, data);
    }
}

/// Asks one script after the other until one has an answer. None has one while a script is being
/// called: it can't be called twice at a time.
pub fn find_answer<R>(ask: impl FnMut(ScriptId) -> Option<R>) -> Option<R> {
    if is_calling() {
        log::warning("the scripts can't be asked while one of them runs");
        return None;
    }
    ids().into_iter().find_map(ask)
}

/// Calls every script once.
pub fn frame(elapsed: f32) {
    // First, as the scripts can send messages while they hear of events
    talk::begin_frame();
    for tell in with(|host| std::mem::take(&mut host.events)) {
        tell();
    }
    if let Some(kind) = with(|host| host.kind) {
        talk::deliver(kind.tell_presence);
    }
    call_all(Call::Frame, &abi::Frame { elapsed });
}

pub fn has_scripts() -> bool {
    with(|host| !host.scripts.is_empty())
}

/// Tells every script what happened, with the `Event` of the kind of script that runs here. If
/// a script made it happen, which it did in a call that is still running, this waits for the next
/// frame: a script can't be called twice at a time.
pub fn event<E: 'static>(event: E) {
    if is_calling() || with(|host| !host.events.is_empty()) {
        event_later(event);
    } else {
        call_all(Call::Event, &event);
    }
}

/// Tells every script in the next frame, before its [`Call::Frame`]: for what happens where
/// scripts must not run.
pub fn event_later<E: 'static>(event: E) {
    later(move || call_all(Call::Event, &event));
}

/// Tells the script with this name in the next frame, after what waits already: calls `tell` with
/// its number if it still runs then.
pub fn tell_later(name: String, tell: impl FnOnce(ScriptId) + 'static) {
    later(move || {
        if let Some(id) = find(&name) {
            tell(id);
        }
    });
}

/// Runs something in the next frame, after what waits already and before the scripts' frames.
pub fn later(tell: impl FnOnce() + 'static) {
    with(|host| host.events.push(Box::new(tell)));
}

/// Whether a script is being called right now.
pub fn is_calling() -> bool {
    with(|host| host.calls > 0)
}

/// Runs a function of the interface for a script. A panic must not leave it: it would end the
/// game.
pub fn answer(id: ScriptId, run: impl FnOnce(&mut Host) -> Result<(), (Status, String)>) -> Status {
    if !guard::has_stack() {
        return abi::FAILED;
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with(|host| {
            let (status, error) = match run(host) {
                Ok(()) => return abi::OK,
                Err(error) => error,
            };
            if let Some(script) = host.scripts.get_mut(&id) {
                script.last_error = error;
            }
            status
        })
    }));
    result.unwrap_or(abi::FAILED)
}

/// Why a script doesn't get what it wants.
#[derive(Debug, PartialEq)]
pub enum Refusal {
    /// This script has it
    Taken(ScriptId),
    Failed(String),
}

impl From<&str> for Refusal {
    fn from(text: &str) -> Self {
        Self::Failed(text.to_owned())
    }
}

impl From<String> for Refusal {
    fn from(text: String) -> Self {
        Self::Failed(text)
    }
}

/// The error for what another script has.
pub fn taken(host: &Host, owner: ScriptId) -> (Status, String) {
    let owner = host.script(owner).map(|script| script.name.clone());
    (abi::TAKEN, owner.unwrap_or_default())
}

/// Does something for a script. The game tells the hook at once what that causes, and may crash,
/// so the state of the scripts must not be borrowed meanwhile.
pub fn attempt<E: Into<Refusal>>(id: ScriptId, action: impl FnOnce() -> Result<(), E>) -> Status {
    let result = ask(Err(Refusal::from("the hook failed")), || {
        action().map_err(Into::into)
    });
    answer(id, |host| {
        result.map_err(|refusal| match refusal {
            Refusal::Taken(owner) => taken(host, owner),
            Refusal::Failed(reason) => (abi::FAILED, reason),
        })
    })
}

/// Copies a text of a script into its buffer.
///
/// # Safety
/// The buffer must have room for `size` bytes.
pub unsafe fn copy(
    id: ScriptId,
    buffer: *mut c_char,
    size: usize,
    text: impl FnOnce(&Script) -> String,
) -> usize {
    if !guard::has_stack() {
        return 0;
    }
    let text = with(|host| host.scripts.get(&id).map(text)).unwrap_or_default();
    // SAFETY: guaranteed by the caller.
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), buffer.cast(), text.len().min(size));
    }
    text.len()
}

/// # Safety
/// A script must pass a valid text.
pub unsafe extern "C" fn api_log(id: ScriptId, level: u32, text: Str) {
    if !guard::has_stack() {
        return;
    }
    let level = match level {
        0 => Level::Info,
        1 => Level::Warning,
        _ => Level::Error,
    };
    // SAFETY: the script passes a valid text. It is copied before the log is locked.
    let text = unsafe { text.read() };
    log::write_as(id, level, &text);
}

/// # Safety
/// A script must pass a buffer of this size.
pub unsafe extern "C" fn api_last_error(id: ScriptId, buffer: *mut c_char, size: usize) -> usize {
    // SAFETY: the script passes a buffer of this size.
    unsafe { copy(id, buffer, size, |script| script.last_error.clone()) }
}

/// # Safety
/// A script must pass a buffer of this size.
pub unsafe extern "C" fn api_name(id: ScriptId, buffer: *mut c_char, size: usize) -> usize {
    // SAFETY: as above.
    unsafe { copy(id, buffer, size, |script| script.name.clone()) }
}

/// # Safety
/// A script must pass a buffer of this size.
pub unsafe extern "C" fn api_folder(id: ScriptId, buffer: *mut c_char, size: usize) -> usize {
    // SAFETY: as above.
    unsafe {
        copy(id, buffer, size, |script| {
            script.folder.display().to_string()
        })
    }
}

/// Answers a question about the game. A panic must not leave it: it would end the game.
pub fn ask<R>(empty: R, question: impl FnOnce() -> R) -> R {
    if !guard::has_stack() {
        return empty;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(question)).unwrap_or(empty)
}

/// # Safety
/// `out` must be a place for a `T`.
pub unsafe fn give<T>(out: *mut T, question: impl FnOnce() -> Option<T>) -> Status {
    match ask(None, question) {
        Some(answer) => {
            // SAFETY: guaranteed by the caller.
            unsafe { out.write(answer) };
            abi::OK
        }
        None => abi::NOTHING,
    }
}

/// # Safety
/// `out` must have room for `room` things.
pub unsafe fn give_list<T>(out: *mut T, room: usize, question: impl FnOnce() -> Vec<T>) -> usize {
    let items = ask(vec![], question);
    let count = items.len();
    for (index, item) in items.into_iter().take(room).enumerate() {
        // SAFETY: guaranteed by the caller.
        unsafe { out.add(index).write(item) };
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_script_makes_happen_waits_for_the_next_frame() {
        let waiting = || with(|host| host.events.len());
        counted(|| event(1));
        // Keeps its place behind the one that waits
        event(2);
        assert_eq!(waiting(), 2);
        frame(0.01);
        assert_eq!(waiting(), 0);
    }
}
