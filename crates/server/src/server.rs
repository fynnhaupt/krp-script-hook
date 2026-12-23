//! The server itself: its settings, and its end.

use krp_script_hook_host::{bytes, game};
use krp_script_hook_sdk::server::ServerInfo;

use crate::button;

/// Engine calls
const NAME: i32 = 812;
const PLACES: i32 = 821;
/// Four times what the game has for the name, which it copies without a limit
const BUFFER: usize = 256;

pub fn info() -> Option<ServerInfo> {
    if !game::is_hooked() {
        return None;
    }
    let mut name = [0_u8; BUFFER];
    let [mut players, mut places, mut has_password] = [0_i32; 3];
    // SAFETY: the game is hooked, and each answer has a place.
    unsafe {
        game::engine()(NAME, name.as_mut_ptr());
        game::engine()(
            PLACES,
            &raw mut players,
            &raw mut places,
            &raw mut has_password,
        );
    }
    Some(ServerInfo {
        name: bytes::text(&name),
        players,
        places,
        has_password: has_password != 0,
        is_private: crate::is_private(),
    })
}

/// Ends the server the way its button does. It ends once the script has returned.
pub fn close() -> Result<(), String> {
    if !game::is_hooked() {
        return Err("there is no server".into());
    }
    if !button::press_quit(std::process::id()) {
        return Err("the server's window has no button to end it".into());
    }
    Ok(())
}
