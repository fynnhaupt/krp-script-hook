//! Takes what the server hook sends out of the game's session messages. How it travels:
//! `docs/research/network.md`, "Data of a script".

use krp_script_hook_host::channel::{self, Permission};
use krp_script_hook_host::game;

use crate::{messages, permission};

/// The session message that the game has just got: kind, sub kind and data, and the size of all.
const PLACE: usize = 0x12393D8;
const SIZE: usize = 0x1239950;
/// The kind and the sub kind
const HEAD: usize = 8;
/// A packet has no room for more.
const MOST_BYTES: usize = 1400;

/// The game is about to read a session message. Takes it if it is one of the server hook.
pub fn receive() {
    // SAFETY: static data, and the main thread is in the event that the message came with.
    let (kind, sub, size) = unsafe {
        (
            game::read::<i32>(PLACE),
            game::read::<i32>(PLACE + 4),
            game::read::<i32>(SIZE),
        )
    };
    if kind != channel::KIND {
        return;
    }
    // SAFETY: as above; the place has room for the largest packet.
    let message = unsafe { game::read::<[u8; MOST_BYTES]>(PLACE) };
    let size = usize::try_from(size).unwrap_or(0).clamp(HEAD, MOST_BYTES);
    let content = &message[HEAD..size];
    if sub == Permission::NUMBER {
        permission::receive(content);
        messages::receive_permission(content);
    } else {
        messages::receive(sub, content);
    }
}
