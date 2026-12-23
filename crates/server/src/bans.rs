//! Who is banned until the server ends. The game's own ban goes by the network address and the port,
//! so it misses a player who comes back from another port; see `docs/research/network.md`. This one
//! goes by the licence as well.

use std::cell::RefCell;
use std::collections::HashSet;

use krp_script_hook_host::game;
use krp_script_hook_sdk::Text;

use crate::players::{self, GUID_SIZE};

/// Engine call: what a player sent to log in
const LOGIN: i32 = 778;
/// The room that the game itself has for it
const LOGIN_SIZE: usize = 656;
/// In it: the GUID
const GUID: usize = 428;

/// What the game answers to somebody whose licence is banned: the player reads that
pub const REFUSED: i32 = 3;

type Guid = Text<32>;

thread_local! {
    static BANNED: RefCell<HashSet<String>> = RefCell::default();
}

pub fn add(guid: Guid) {
    // Somebody without one would ban all others without one
    if !guid.is_empty() {
        BANNED.with_borrow_mut(|banned| banned.insert(guid.to_string()));
    }
}

fn is_banned(guid: Guid) -> bool {
    BANNED.with_borrow(|banned| banned.contains(&*guid))
}

/// Whether somebody who wants in is banned. The server has no entry for him yet.
pub fn refuses(client: i32) -> bool {
    if BANNED.with_borrow(HashSet::is_empty) {
        return false;
    }
    let mut login = [0_u8; LOGIN_SIZE];
    // SAFETY: the hook sees somebody come only in a hooked game, and the data has as much room as in
    // the game itself.
    let failed = unsafe { game::engine()(LOGIN, client, login.as_mut_ptr()) };
    failed == 0 && is_banned(players::guid(&login[GUID..GUID + GUID_SIZE]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_banned_licence_is_refused() {
        add("AB12".into());
        add("".into());
        assert!(is_banned("AB12".into()));
        assert!(!is_banned("AB13".into()) && !is_banned("".into()));
    }
}
