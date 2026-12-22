//! The chat. The server keeps only the last message; see `docs/research/server-scripting.md`.

use std::ffi::c_char;

use krp_script_hook_host::{ansi, bytes, game};
use krp_script_hook_sdk::Text;
use krp_script_hook_sdk::server::PlayerId;

use crate::players;

/// The game copies longer texts over what lies behind their place.
const MOST_BYTES: usize = 99;
/// More than a packet has: the game copies a message without a limit.
const BUFFER: usize = 2048;

/// Engine calls
const SEND: i32 = 802;
const READ: i32 = 803;
/// In place of a client: all of them, and the server as the sender
const EVERYBODY: i32 = -1;

/// Sends to one player or to everybody.
pub fn send(to: Option<PlayerId>, text: &str) -> Result<(), String> {
    let text = ansi::line(text, MOST_BYTES)?;
    if text.is_empty() {
        return Err("there is nothing to send".into());
    }
    if !game::is_hooked() {
        return Err("there is no server".into());
    }
    if let Some(player) = to {
        players::check_joined(player)?;
    }
    let client = to.map_or(EVERYBODY, |player| player.0);
    // SAFETY: the text ends with a zero and fits its place.
    if unsafe { game::engine()(SEND, text.as_ptr(), client) } != 0 {
        return Err("the game didn't send this".into());
    }
    Ok(())
}

/// The message that the server is handling, if a player wrote it to everybody.
pub fn received() -> Option<(PlayerId, Text<300>)> {
    let (mut from, mut is_private) = (EVERYBODY, 0);
    let mut text = [0_u8; BUFFER];
    // SAFETY: the hook sees this only in a hooked game, and the text has room.
    let failed = unsafe {
        let text = text.as_mut_ptr().cast::<c_char>();
        game::engine()(READ, &raw mut from, &raw mut is_private, text)
    };
    (failed == 0 && from != EVERYBODY && is_private == 0)
        .then(|| (PlayerId(from), bytes::text(&text)))
}
