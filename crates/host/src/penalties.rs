//! Penalties in a race, which the server gives; see `docs/research/sessions.md`. Works only where
//! the server runs: in the game of a player who is alone, and on a dedicated server.

use std::ffi::c_int;

use krp_script_hook_sdk::{DriverState, Offence};

use crate::game;
use crate::results::SERVER;

const GIVE: usize = 0x12FB40;
const DROP_TO_LAST: usize = 0x12FE60;

/// As many as a result has room for. The game disqualifies a driver who gets one more.
pub const MOST: i32 = 5;
/// Longer than any race, and far from where the milliseconds of an event overflow
const MOST_SECONDS: u32 = 86_400;

/// Checks what the game doesn't.
pub fn check(state: DriverState, count: i32, offence: Offence) -> Result<(), String> {
    if !Offence::ALL.contains(&offence) {
        Err(format!("there is no {offence:?}"))
    } else if state != DriverState::RACING {
        Err(format!("this driver is out of the race: {state:?}"))
    } else if count >= MOST {
        Err(format!(
            "this driver has {MOST} penalties already, and one more would disqualify him"
        ))
    } else {
        Ok(())
    }
}

pub fn check_seconds(seconds: u32) -> Result<(), String> {
    if (1..=MOST_SECONDS).contains(&seconds) {
        Ok(())
    } else {
        Err(format!(
            "{seconds} seconds are not from 1 to {MOST_SECONDS}"
        ))
    }
}

/// The game would note the penalty, but it only orders drivers without a lap by it.
pub fn check_laps(laps: i32) -> Result<(), String> {
    if laps > 0 {
        return Err(
            "this driver has completed a lap, and from then on only laps and times count".into(),
        );
    }
    Ok(())
}

fn check_answer(answer: c_int) -> Result<(), String> {
    if answer != 0 {
        return Err("this driver isn't in the race".into());
    }
    Ok(())
}

/// Lets the server give a driver a time penalty.
///
/// # Safety
/// Only on the main thread, while the server has a race.
pub unsafe fn give(number: i32, offence: Offence, seconds: u32) -> Result<(), String> {
    // SAFETY: the function has this signature; the rest is guaranteed by the caller.
    check_answer(unsafe {
        let give: unsafe extern "C" fn(usize, c_int, c_int, f32) -> c_int =
            std::mem::transmute(game::base() + GIVE);
        let event = game::base() + SERVER.event;
        give(event, number, offence.0, seconds as f32)
    })
}

/// Lets the server put a driver behind all others.
///
/// # Safety
/// As for [`give`].
pub unsafe fn drop_to_last(number: i32, offence: Offence) -> Result<(), String> {
    // SAFETY: as above.
    check_answer(unsafe {
        let drop_to_last: unsafe extern "C" fn(usize, c_int, c_int) -> c_int =
            std::mem::transmute(game::base() + DROP_TO_LAST);
        drop_to_last(game::base() + SERVER.event, number, offence.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_penalty_never_disqualifies_and_never_goes_to_who_is_out() {
        let fine = |count| check(DriverState::RACING, count, Offence::CUTTING);
        assert!(fine(0).is_ok() && fine(4).is_ok());
        assert!(fine(5).unwrap_err().contains("would disqualify"));
        for state in [
            DriverState::RETIRED,
            DriverState::DISQUALIFIED,
            DriverState::DID_NOT_START,
        ] {
            let error = check(state, 0, Offence::CUTTING).unwrap_err();
            assert!(error.contains("out of the race"), "{error}");
        }
        for wrong in [Offence(0), Offence(7)] {
            assert!(check(DriverState::RACING, 0, wrong).is_err());
        }
    }

    #[test]
    fn a_time_is_at_least_a_second_and_at_most_a_day() {
        for seconds in [0, 86_401, u32::MAX] {
            assert!(check_seconds(seconds).unwrap_err().contains("not from 1"));
        }
        assert!(check_seconds(1).is_ok() && check_seconds(86_400).is_ok());
    }

    #[test]
    fn only_a_driver_without_a_lap_can_be_put_last() {
        assert!(check_laps(0).is_ok() && check_laps(1).is_err());
    }
}
