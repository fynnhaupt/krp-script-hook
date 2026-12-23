//! The shared state: values that a server script sets, for all who run its counterpart or for one
//! player. This is what holds on the server; [`messages`](crate::messages) sends it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use krp_script_hook_host::values::Values;
use krp_script_hook_host::{channel, scripts};
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::server::PlayerId;

use crate::{messages, players};

/// The most bytes that a script can have for all, and for each player. A player who joins gets all
/// of it, which takes some seconds.
const MOST: usize = 64 * 1024;

#[derive(Default)]
struct State {
    all: Values,
    /// These go before those for all
    own: BTreeMap<PlayerId, Values>,
}

impl State {
    fn value(&self, player: PlayerId, key: &str) -> Option<&Rc<[u8]>> {
        let own = self.own.get(&player).and_then(|values| values.get(key));
        own.or_else(|| self.all.get(key))
    }

    /// The keys that a player has a value for. Some may come twice.
    fn keys(&self, player: PlayerId) -> impl Iterator<Item = &String> {
        let own = self.own.get(&player).into_iter().flat_map(Values::keys);
        own.chain(self.all.keys())
    }
}

thread_local! {
    /// By the name of the script
    static STATES: RefCell<BTreeMap<String, State>> = RefCell::default();
}

/// Changes the state of a script.
fn change<R>(script: &str, change: impl FnOnce(&mut State) -> R) -> R {
    STATES.with_borrow_mut(|states| change(states.entry(script.into()).or_default()))
}

fn too_much(whose: &str) -> impl Fn(String) -> String {
    move |error| format!("too much shared state for {whose}: {error}")
}

/// Sets a value for one player, or for all.
pub fn set(id: ScriptId, to: Option<PlayerId>, key: &str, value: &[u8]) -> Result<(), String> {
    let script = scripts::name(id);
    channel::check_key(&script, key)?;
    if let Some(player) = to {
        players::check_joined(player)?;
    }
    let is_new = change(&script, |state| match to {
        Some(player) => {
            let values = state.own.entry(player).or_default();
            values
                .set(key, value, MOST)
                .map_err(too_much("this player"))
        }
        None => state.all.set(key, value, MOST).map_err(too_much("all")),
    })?;
    if is_new {
        messages::tell_state(&script, to, key);
    }
    Ok(())
}

/// Takes a value away that was set for this player, or for all.
pub fn clear(id: ScriptId, to: Option<PlayerId>, key: &str) {
    let script = scripts::name(id);
    let was_there = change(&script, |state| match to {
        Some(player) => {
            let values = state.own.get_mut(&player);
            values.is_some_and(|values| values.remove(key))
        }
        None => state.all.remove(key),
    });
    if was_there {
        messages::tell_state(&script, to, key);
    }
}

/// What a player has under a key: the value for him, or else that for all.
pub fn value(script: &str, player: PlayerId, key: &str) -> Option<Rc<[u8]>> {
    STATES.with_borrow(|states| states.get(script)?.value(player, key).cloned())
}

/// The keys that a player has a value for.
pub fn keys(script: &str, player: PlayerId) -> Vec<String> {
    STATES.with_borrow(|states| {
        let state = states.get(script);
        state.map_or(vec![], |state| state.keys(player).cloned().collect())
    })
}

/// A player isn't there any more.
pub fn leave(player: PlayerId) {
    STATES.with_borrow_mut(|states| {
        for state in states.values_mut() {
            state.own.remove(&player);
        }
    });
}

/// Forgets the state of scripts that don't run any more.
pub fn frame() {
    STATES.with_borrow_mut(|states| states.retain(|script, _| scripts::is_running(script)));
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX: PlayerId = PlayerId(11);
    const ZOE: PlayerId = PlayerId(12);

    #[test]
    fn the_value_for_a_player_goes_before_that_for_all() {
        let mut state = State::default();
        state.all.set("color", b"red", MOST).unwrap();
        let own = state.own.entry(MAX).or_default();
        own.set("color", b"blue", MOST).unwrap();
        own.set("team", b"1", MOST).unwrap();
        let value =
            |state: &State, player, key| state.value(player, key).map(|value| value.to_vec());
        assert_eq!(value(&state, MAX, "color"), Some(b"blue".to_vec()));
        assert_eq!(value(&state, ZOE, "color"), Some(b"red".to_vec()));
        assert_eq!(value(&state, ZOE, "team"), None);
        assert_eq!(
            state.keys(MAX).collect::<Vec<_>>(),
            ["color", "team", "color"]
        );
        assert_eq!(state.keys(ZOE).collect::<Vec<_>>(), ["color"]);
        state.own.remove(&MAX);
        assert_eq!(value(&state, MAX, "color"), Some(b"red".to_vec()));
    }
}
