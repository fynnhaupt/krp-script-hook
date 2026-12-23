//! Who is muted. It goes by the licence, or a player would only have to join again.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use krp_script_hook_host::scripts;
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::server::{Player, PlayerId};

use crate::{chat, players};

/// How long a player who goes on writing isn't told again that he is muted
const PAUSE: Duration = Duration::from_secs(10);

/// Stands for a player without a licence as long as he is there.
fn unlicensed(player: PlayerId) -> String {
    format!("number {}", player.0)
}

/// Names a player also when he comes back. Somebody without a licence gets another number then.
fn licence(player: &Player) -> String {
    if player.guid.is_empty() {
        return unlicensed(player.id);
    }
    player.guid.to_string()
}

#[derive(Default)]
struct Mutes {
    /// By licence: the scripts that have muted the player
    muted: BTreeMap<String, BTreeSet<ScriptId>>,
    /// When a player was told last
    told: BTreeMap<PlayerId, Instant>,
}

impl Mutes {
    fn mute(&mut self, script: ScriptId, player: &Player) {
        self.muted
            .entry(licence(player))
            .or_default()
            .insert(script);
    }

    fn unmute(&mut self, script: ScriptId, player: &Player) {
        let licence = licence(player);
        self.muted.retain(|muted, scripts| {
            if *muted == licence {
                scripts.remove(&script);
            }
            !scripts.is_empty()
        });
    }

    fn forget(&mut self, script: ScriptId) {
        self.muted.retain(|_, scripts| {
            scripts.remove(&script);
            !scripts.is_empty()
        });
    }

    fn is_muted(&self, player: &Player) -> bool {
        self.muted.contains_key(&licence(player))
    }

    /// The next player can get the same number.
    fn leave(&mut self, player: PlayerId) {
        self.told.remove(&player);
        self.muted.remove(&unlicensed(player));
    }

    /// Whether to tell a player now that he is muted.
    fn tells(&mut self, player: PlayerId, now: Instant) -> bool {
        let last = self.told.get(&player);
        let tells = last.is_none_or(|last| now.saturating_duration_since(*last) >= PAUSE);
        if tells {
            self.told.insert(player, now);
        }
        tells
    }
}

thread_local! {
    static MUTES: RefCell<Mutes> = RefCell::default();
}

fn joined(player: PlayerId) -> Result<Player, String> {
    players::check_joined(player)?;
    players::joined(player).ok_or_else(|| "the player has just left".into())
}

pub fn mute(script: ScriptId, player: PlayerId) -> Result<(), String> {
    let player = joined(player)?;
    MUTES.with_borrow_mut(|mutes| mutes.mute(script, &player));
    Ok(())
}

pub fn unmute(script: ScriptId, player: PlayerId) -> Result<(), String> {
    let player = joined(player)?;
    MUTES.with_borrow_mut(|mutes| mutes.unmute(script, &player));
    Ok(())
}

pub fn is_muted(player: PlayerId) -> bool {
    // Also one who still loads, for the first time or after a restart, as a changed game can write
    // then already
    players::find_returning(player)
        .is_some_and(|player| MUTES.with_borrow(|mutes| mutes.is_muted(&player)))
}

/// Ends what a script has muted.
pub fn forget(script: ScriptId) {
    MUTES.with_borrow_mut(|mutes| mutes.forget(script));
}

/// A player isn't there any more.
pub fn leave(player: PlayerId) {
    MUTES.with_borrow_mut(|mutes| mutes.leave(player));
}

/// A player writes something. Returns whether nobody must get it.
pub fn holds_back(player: PlayerId) -> bool {
    if !is_muted(player) {
        return false;
    }
    if MUTES.with_borrow_mut(|mutes| mutes.tells(player, Instant::now())) {
        scripts::later(move || {
            chat::answer(player, "You are muted: nobody can read what you write")
        });
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(id: i32, guid: &str) -> Player {
        Player {
            id: PlayerId(id),
            guid: guid.into(),
            ..Player::default()
        }
    }

    #[test]
    fn a_mute_holds_when_the_player_comes_back() {
        let mut mutes = Mutes::default();
        mutes.mute(1, &player(11, "AB12"));
        assert!(mutes.is_muted(&player(12, "AB12")));
        assert!(!mutes.is_muted(&player(11, "AB13")));
        mutes.mute(1, &player(13, ""));
        assert!(mutes.is_muted(&player(13, "")) && !mutes.is_muted(&player(14, "")));
    }

    #[test]
    fn a_mute_ends_when_every_script_has_ended_it() {
        let mut mutes = Mutes::default();
        let loud = player(11, "AB12");
        for script in [1, 2, 3] {
            mutes.mute(script, &loud);
        }
        mutes.unmute(1, &loud);
        mutes.unmute(4, &loud);
        // This one stops
        mutes.forget(2);
        assert!(mutes.is_muted(&loud));
        mutes.unmute(3, &loud);
        assert!(!mutes.is_muted(&loud));
    }

    #[test]
    fn a_muted_player_is_not_told_at_each_line() {
        let mut mutes = Mutes::default();
        let start = Instant::now();
        let told = (0..25)
            .map(|second| start + Duration::from_secs(second))
            .filter(|now| mutes.tells(PlayerId(11), *now))
            .count();
        assert_eq!(told, 3);
    }

    #[test]
    fn a_mute_without_a_licence_ends_when_the_player_leaves() {
        let player = Player {
            id: PlayerId(7),
            ..Player::default()
        };
        let mut mutes = Mutes::default();
        mutes.mute(1, &player);
        assert!(mutes.is_muted(&player));
        mutes.leave(player.id);
        assert!(!mutes.is_muted(&player));
    }
}
