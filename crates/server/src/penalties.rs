//! Penalties in a race; see `docs/research/sessions.md`.

use std::ffi::c_int;

use krp_script_hook_host::game;
use krp_script_hook_host::results::{Current, SERVER};
use krp_script_hook_sdk::server::Penalty;
use krp_script_hook_sdk::{DriverState, Offence};

use crate::sessions;

const GIVE: usize = 0x12FB40;
const DROP_TO_LAST: usize = 0x12FE60;
const COUNT: usize = 0x1301D0;
const READ: usize = 0x130320;

/// As many as a result has room for. The game disqualifies a driver who gets one more.
const MOST: i32 = 5;
/// Longer than any race, and far from where the milliseconds of an event overflow
const MOST_SECONDS: u32 = 86_400;

/// Checks what the game doesn't.
fn check(state: DriverState, count: i32, offence: Offence) -> Result<(), String> {
    if !Offence::ALL.contains(&offence) {
        Err(format!("there is no {offence:?}"))
    } else if state != DriverState::RACING {
        Err(format!("this driver is out of the race: {state:?}"))
    } else if count >= MOST {
        Err(format!(
            "this driver has {MOST} penalties already, and one more would disqualify him: use \
             disqualify for that"
        ))
    } else {
        Ok(())
    }
}

fn count(now: Current, number: i32) -> i32 {
    let mut count = 0;
    // SAFETY: the function has this signature, and there is a session with karts.
    unsafe {
        let ask: unsafe extern "C" fn(c_int, c_int, c_int, *mut c_int) -> c_int =
            std::mem::transmute(game::base() + COUNT);
        ask(number, now.session, now.group, &raw mut count);
    }
    count
}

/// What the game has noted: the offence, the lap from 0, the type, and seconds or a number.
fn penalty([offence, lap, kind, value]: [i32; 4]) -> Penalty {
    const TIME: i32 = 0;
    Penalty {
        offence: Offence(offence),
        lap: lap + 1,
        time: if kind == TIME {
            value.saturating_mul(1000)
        } else {
            0
        },
    }
}

/// The penalties of a driver in the race that runs.
pub fn all(number: i32) -> Vec<Penalty> {
    let Some(now) = sessions::race().filter(|_| sessions::is_driver(number)) else {
        return vec![];
    };
    (0..count(now, number))
        .map_while(|index| {
            let mut values = [0; 4];
            let [offence, lap, kind, value] = &mut values;
            // SAFETY: the function has this signature and checks the index. The race has karts, and
            // the event has the driver.
            let failed = unsafe {
                let read: unsafe extern "C" fn(
                    c_int,
                    c_int,
                    c_int,
                    c_int,
                    *mut c_int,
                    *mut c_int,
                    *mut c_int,
                    *mut c_int,
                ) -> c_int = std::mem::transmute(game::base() + READ);
                read(
                    number,
                    now.session,
                    now.group,
                    index,
                    offence,
                    lap,
                    kind,
                    value,
                ) != 0
            };
            (!failed).then(|| penalty(values))
        })
        .collect()
}

fn check_driver(number: i32, offence: Offence) -> Result<(), String> {
    let (now, state) = sessions::in_race(number, "get a penalty")?;
    check(state, count(now, number), offence)
}

fn check_answer(answer: c_int) -> Result<(), String> {
    if answer != 0 {
        return Err("this driver isn't in the race".into());
    }
    Ok(())
}

pub fn give(number: i32, offence: Offence, seconds: u32) -> Result<(), String> {
    if !(1..=MOST_SECONDS).contains(&seconds) {
        return Err(format!(
            "{seconds} seconds are not from 1 to {MOST_SECONDS}"
        ));
    }
    check_driver(number, offence)?;
    // SAFETY: the function has this signature, and a race has this driver.
    check_answer(unsafe {
        let give: unsafe extern "C" fn(usize, c_int, c_int, f32) -> c_int =
            std::mem::transmute(game::base() + GIVE);
        let event = game::base() + SERVER.event;
        give(event, number, offence.0, seconds as f32)
    })
}

pub fn drop_to_last(number: i32, offence: Offence) -> Result<(), String> {
    check_driver(number, offence)?;
    if !sessions::laps(number).is_empty() {
        // The game would note the penalty, but it only orders drivers without a lap by it
        return Err(
            "this driver has completed a lap, and from then on only laps and times count".into(),
        );
    }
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
        assert!(fine(5).unwrap_err().contains("use disqualify"));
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
    fn a_penalty_has_a_time_or_the_last_place() {
        let time = penalty([2, 0, 0, 5]);
        assert_eq!(
            (time.offence, time.lap, time.time),
            (Offence::CUTTING, 1, 5000)
        );
        let last = penalty([4, 1, 1, 3]);
        assert_eq!(
            (last.offence, last.lap, last.time),
            (Offence::TOO_SLOW, 2, 0)
        );
    }

    #[test]
    fn a_time_is_at_least_a_second_and_at_most_a_day() {
        for seconds in [0, 86_401, u32::MAX] {
            assert!(
                give(7, Offence::CUTTING, seconds)
                    .unwrap_err()
                    .contains("not from 1")
            );
        }
        assert!(
            give(7, Offence::CUTTING, 86_400)
                .unwrap_err()
                .contains("no server")
        );
    }
}
