//! The setups of the drivers' karts. The game tells when one comes; see
//! `docs/research/server-scripting.md`.

use std::cell::RefCell;
use std::collections::BTreeMap;

use krp_script_hook_sdk::server::{Event, KartSetup, PlayerId};

use crate::players;

thread_local! {
    /// Of those whom the scripts know, as last seen
    static KNOWN: RefCell<BTreeMap<PlayerId, KartSetup>> = RefCell::default();
}

/// Notes the setup that has come for the kart with this number in the network, and tells if it is
/// another one than before.
pub fn update(entity: i32) -> Option<Event> {
    let (player, setup) = players::setup_of(entity)?;
    let is_new = players::is_joined(player.id) && note(player.id, setup);
    is_new.then_some(Event::SetupChanged {
        number: player.number,
    })
}

fn note(player: PlayerId, setup: KartSetup) -> bool {
    KNOWN.with_borrow_mut(|known| known.insert(player, setup)) != Some(setup)
}

/// The player isn't there any more.
pub fn forget(player: PlayerId) {
    KNOWN.with_borrow_mut(|known| known.remove(&player));
}

/// By race number.
pub fn of(number: i32) -> Option<KartSetup> {
    let player = players::all()
        .into_iter()
        .find(|player| !player.is_spectator && player.number == number)?;
    KNOWN.with_borrow(|known| known.get(&player.id).copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_setup_is_new() {
        let player = PlayerId(11);
        let soft = KartSetup::default();
        let mut choices = [0; KartSetup::ITEMS];
        choices[26] = 1;
        let hard = KartSetup::new(choices);
        assert!(note(player, soft));
        assert!(!note(player, soft));
        assert!(note(PlayerId(12), soft));
        assert!(note(player, hard) && note(player, soft));
        // The next one with this number, or the same player after a restart
        forget(player);
        assert!(note(player, soft));
    }
}
