//! The log of the hook and all scripts: a file. Works on every thread.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use krp_script_hook_sdk::abi::{Level, ScriptId};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

/// The name that the hook's own lines carry.
pub const HOOK: &str = "hook";

struct Log {
    file: Option<(File, Instant)>,
    names: Option<HashMap<ScriptId, String>>,
}

static LOG: Mutex<Log> = Mutex::new(Log {
    file: None,
    names: None,
});

fn lock() -> MutexGuard<'static, Log> {
    LOG.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts a new log file.
pub fn open(path: &Path) -> std::io::Result<()> {
    start(File::create(path)?);
    Ok(())
}

/// Starts a new log file that no other process can write to meanwhile. Fails, and leaves the file
/// as it is, while another process has it open this way.
pub fn open_alone(path: &Path) -> std::io::Result<()> {
    let mut options = File::options();
    options.write(true).create(true).truncate(true);
    start(options.share_mode(FILE_SHARE_READ).open(path)?);
    Ok(())
}

fn start(file: File) {
    lock().file = Some((file, Instant::now()));
}

/// Sets the name under which a script's lines appear.
pub fn set_name(script: ScriptId, name: &str) {
    lock()
        .names
        .get_or_insert_default()
        .insert(script, name.to_owned());
}

pub fn write_as(script: ScriptId, level: Level, text: &str) {
    let source = lock()
        .names
        .as_ref()
        .and_then(|names| names.get(&script).cloned())
        .unwrap_or_else(|| "?".to_owned());
    write(&source, level, text);
}

pub fn write(source: &str, level: Level, text: &str) {
    let mut log = lock();
    let Some((file, started)) = &mut log.file else {
        return;
    };
    let mark = match level {
        Level::Info => "",
        Level::Warning => "WARNING ",
        Level::Error => "ERROR ",
    };
    let time = started.elapsed().as_secs_f32();
    for text in text.lines() {
        let _ = writeln!(file, "{time:>9.3} [{source}] {mark}{text}");
    }
}

pub fn info(text: impl AsRef<str>) {
    write(HOOK, Level::Info, text.as_ref());
}

pub fn warning(text: impl AsRef<str>) {
    write(HOOK, Level::Warning, text.as_ref());
}

pub fn error(text: impl AsRef<str>) {
    write(HOOK, Level::Error, text.as_ref());
}
