//! What the hook for players and the server hook share: loading and calling scripts, the way
//! into the game, and reading and changing what both sides of it have.

pub mod acts;
pub mod ansi;
pub mod bytes;
pub mod channel;
pub mod game;
pub mod guard;
pub mod inbox;
pub mod kart;
pub mod limit;
pub mod lists;
pub mod log;
pub mod outbox;
pub mod penalties;
pub mod places;
pub mod results;
pub mod scripts;
pub mod talk;
pub mod track;
pub mod values;
pub mod weather;

use std::panic::{AssertUnwindSafe, catch_unwind};

/// Runs a part of a hook. A panic must not get into the game, which it would end.
pub fn protect(part: &str, run: impl FnOnce()) {
    if let Err(panic) = catch_unwind(AssertUnwindSafe(run)) {
        let text = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("unknown");
        log::error(format!("{part} failed, this is a bug in the hook: {text}"));
    }
}
