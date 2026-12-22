//! The log of the hook and all scripts: a file, and the last lines for the console. Works on
//! every thread.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use krp_script_hook_sdk::abi::{Level, ScriptId};

pub const KEPT_LINES: usize = 2000;
/// The name that the hook's own lines carry.
pub const HOOK: &str = "hook";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub source: String,
    pub level: Level,
    pub text: String,
}

struct Log {
    file: Option<(File, Instant)>,
    names: Option<HashMap<ScriptId, String>>,
    lines: VecDeque<Line>,
    /// How many lines came in all, so a reader can tell what is new
    count: usize,
}

static LOG: Mutex<Log> = Mutex::new(Log {
    file: None,
    names: None,
    lines: VecDeque::new(),
    count: 0,
});

fn lock() -> MutexGuard<'static, Log> {
    LOG.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts a new log file.
pub fn open(path: &Path) -> std::io::Result<()> {
    let file = File::create(path)?;
    lock().file = Some((file, Instant::now()));
    Ok(())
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
    for text in text.lines() {
        if let Some((file, started)) = &mut log.file {
            let mark = match level {
                Level::Info => "",
                Level::Warning => "WARNING ",
                Level::Error => "ERROR ",
            };
            let time = started.elapsed().as_secs_f32();
            let _ = writeln!(file, "{time:>9.3} [{source}] {mark}{text}");
        }
        if log.lines.len() == KEPT_LINES {
            log.lines.pop_front();
        }
        log.lines.push_back(Line {
            source: source.to_owned(),
            level,
            text: text.to_owned(),
        });
        log.count += 1;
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

/// The lines after the first `seen` ones that are still kept, and how many came in all.
pub fn since(seen: usize) -> (Vec<Line>, usize) {
    let log = lock();
    let new = log.count.saturating_sub(seen).min(log.lines.len());
    let lines = log.lines.range(log.lines.len() - new..).cloned().collect();
    (lines, log.count)
}
