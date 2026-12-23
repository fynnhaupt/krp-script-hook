//! The chat. The server keeps only the last message; see `docs/research/server-scripting.md`.

use std::cell::Cell;
use std::ffi::{CString, c_char};

use krp_script_hook_host::bytes::int;
use krp_script_hook_host::{ansi, bytes, game, log};
use krp_script_hook_sdk::Text;
use krp_script_hook_sdk::server::PlayerId;

use crate::{commands, mutes, players};

/// The game copies longer texts over what lies behind their place.
pub const MOST_BYTES: usize = 99;
/// More than a packet has: the game copies a message without a limit.
const BUFFER: usize = 2048;

/// Engine calls
const SEND: i32 = 802;
const READ: i32 = 803;
/// In place of a client: all of them, and the server as the sender
const EVERYBODY: i32 = -1;

/// The client message with a line of the chat: whom it is for, then for a private one the client that
/// gets it, then the text with a zero at its end
const LINE: i32 = 0x1D;
const TO_ALL: i32 = 1;
const TO_ONE: i32 = 2;

/// The last line that the operator has typed into the server's window or sent through the remote admin
const OPERATOR_LINE: usize = 0x66BE80;
const OPERATOR_LINE_SIZE: usize = 300;

thread_local! {
    /// A line that is too long has been logged
    static IS_LOGGED: Cell<bool> = const { Cell::new(false) };
}

/// A text as the game can send it: one line that fits.
pub fn line(text: &str) -> Result<CString, String> {
    ansi::line(text, MOST_BYTES)
}

/// Sends to one player or to everybody.
pub fn send(to: Option<PlayerId>, text: &str) -> Result<(), String> {
    let text = line(text)?;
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

/// Tells a player something about his command. A text that is too long is cut.
pub fn answer(player: PlayerId, text: &str) {
    let text = ansi::cut(&text.replace(char::is_control, " "), MOST_BYTES);
    // The player may be gone
    if players::is_joined(player)
        && let Err(error) = send(Some(player), &text)
    {
        log::warning(error);
    }
}

/// The text of a client message that is a line of the chat, and whether it is for everybody.
fn written(message: &[u8]) -> Option<(&[u8], bool)> {
    if message.len() < 8 || int(message, 0) != LINE {
        return None;
    }
    let (start, is_for_all) = match int(message, 4) {
        TO_ALL => (8, true),
        TO_ONE => (12, false),
        _ => return None,
    };
    let text = message.get(start..).unwrap_or_default();
    let end = text.iter().position(|byte| *byte == 0);
    Some((&text[..end.unwrap_or(text.len())], is_for_all))
}

/// Looks at a client message before the game does. Returns whether the game must not get it: a line of
/// the chat that is a command, that comes from a muted player, or that is too long. The game's own
/// text field allows only what fits, and the server would write past the place for the text.
pub fn drops(player: PlayerId, message: &[u8]) -> bool {
    let Some((text, is_for_all)) = written(message) else {
        return false;
    };
    if text.len() > MOST_BYTES {
        if !IS_LOGGED.replace(true) {
            log::warning(format!(
                "the player with the number {} wrote a line that is too long for the server; such \
                 lines are dropped",
                player.0
            ));
        }
        return true;
    }
    is_for_all && commands::take(player, &ansi::decode(text)) || mutes::holds_back(player)
}

/// The line of the operator that the server is handling.
pub fn operator_line() -> Text<300> {
    // SAFETY: static data, which the game has just written.
    bytes::text(&unsafe { game::read::<[u8; OPERATOR_LINE_SIZE]>(OPERATOR_LINE) })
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

#[cfg(test)]
mod tests {
    use super::*;

    fn message(head: &[i32], text: &[u8]) -> Vec<u8> {
        let head: Vec<u8> = head.iter().flat_map(|part| part.to_le_bytes()).collect();
        [&head, text].concat()
    }

    #[test]
    fn a_line_of_the_chat_has_its_text_and_whom_it_is_for() {
        let to_all = message(&[0x1D, 1], b"hello\0rest");
        assert_eq!(written(&to_all), Some((&b"hello"[..], true)));
        let to_one = message(&[0x1D, 2, 11], b"psst\0");
        assert_eq!(written(&to_one), Some((&b"psst"[..], false)));
    }

    #[test]
    fn a_line_that_ends_too_early_is_read_only_to_its_end() {
        assert_eq!(
            written(&message(&[0x1D, 1], b"hel")),
            Some((&b"hel"[..], true))
        );
        assert_eq!(written(&message(&[0x1D, 1], b"")), Some((&b""[..], true)));
        assert_eq!(
            written(&message(&[0x1D, 2], b"\x0b")),
            Some((&b""[..], false))
        );
        assert_eq!(written(&message(&[0x1D], b"\x01")), None);
        assert_eq!(written(b""), None);
    }

    #[test]
    fn only_lines_of_the_chat_are_looked_at() {
        assert_eq!(written(&message(&[0x1F, 1], b"hello\0")), None);
        assert_eq!(written(&message(&[0x1D, 3], b"hello\0")), None);
        assert!(!drops(PlayerId(11), &message(&[0x28, 1], &[b'x'; 500])));
    }

    #[test]
    fn without_scripts_only_a_line_that_is_too_long_for_the_server_is_dropped() {
        for head in [&[0x1D, 1][..], &[0x1D, 2, 11]] {
            let drops = |size| drops(PlayerId(11), &message(head, &vec![b'/'; size]));
            assert!(!drops(0) && !drops(99));
            assert!(drops(100) && drops(1300));
        }
    }
}
