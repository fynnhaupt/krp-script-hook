//! Tells the server where the player looks, so that it sends the karts there. From
//! `docs/research/two-drivers.md` and `network.md`.

use std::cell::Cell;

use krp_script_hook_sdk::Vec3;
use krp_script_hook_sdk::abi::ScriptId;

use crate::game::EngineCall;
use crate::state;
use crate::vehicle::{self, Refusal};

/// Carries the watched kart, the camera's place and direction, and whether the player is away.
const WATCH: u32 = 837;
const NO_KART: i32 = 0;

thread_local! {
    static HELD: Cell<Option<(ScriptId, Vec3)>> = const { Cell::new(None) };
    /// The engine reads the point while the call runs.
    static POINT: Cell<Vec3> = Cell::default();
}

pub fn hold(script: ScriptId, point: Vec3) -> Result<(), Refusal> {
    vehicle::check_vector(point, vehicle::FAR)?;
    if !state::has_sessions() {
        return Err("there is no server to tell outside an event".into());
    }
    if state::is_player_on_track() {
        return Err("the player's kart is on the track and needs the karts around it".into());
    }
    match HELD.get() {
        Some((owner, _)) if owner != script => Err(Refusal::Taken(owner)),
        _ => {
            HELD.set(Some((script, point)));
            Ok(())
        }
    }
}

pub fn release(script: ScriptId) {
    if HELD.get().is_some_and(|(owner, _)| owner == script) {
        close();
    }
}

/// The game's own camera counts again.
pub fn close() {
    HELD.set(None);
}

pub fn change(call: &mut EngineCall) {
    if call.id() != WATCH {
        return;
    }
    let Some((_, point)) = HELD.get() else { return };
    // The karts near the player's would be missing, and it would drive through them
    if state::is_player_on_track() {
        close();
        return;
    }
    POINT.set(point);
    call.set_int(0, NO_KART);
    call.set_pointer(1, POINT.with(Cell::as_ptr) as usize);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_no_server_without_the_game() {
        assert!(hold(1, Vec3::default()).is_err());
        assert!(hold(1, Vec3::new(f32::NAN, 0.0, 0.0)).is_err());
    }
}
