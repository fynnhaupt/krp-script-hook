//! Penalties in a race; see `docs/research/sessions.md`.

use std::ffi::c_int;

use krp_script_hook_host::results::Current;
use krp_script_hook_host::{game, penalties};
use krp_script_hook_sdk::server::Penalty;
use krp_script_hook_sdk::{DriverState, Offence};

use crate::sessions;

const COUNT: usize = 0x1301D0;
const READ: usize = 0x130320;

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

fn check(state: DriverState, count: i32, offence: Offence) -> Result<(), String> {
    penalties::check(state, count, offence).map_err(|error| {
        if state == DriverState::RACING && count >= penalties::MOST {
            format!("{error}: use disqualify for that")
        } else {
            error
        }
    })
}

fn check_driver(number: i32, offence: Offence) -> Result<(), String> {
    let (now, state) = sessions::in_race(number, "get a penalty")?;
    check(state, count(now, number), offence)
}

pub fn give(number: i32, offence: Offence, seconds: u32) -> Result<(), String> {
    penalties::check_seconds(seconds)?;
    check_driver(number, offence)?;
    // SAFETY: a race has this driver.
    unsafe { penalties::give(number, offence, seconds) }
}

pub fn drop_to_last(number: i32, offence: Offence) -> Result<(), String> {
    check_driver(number, offence)?;
    penalties::check_laps(sessions::laps(number).len() as i32)?;
    // SAFETY: as above.
    unsafe { penalties::drop_to_last(number, offence) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sixth_penalty_is_a_disqualification() {
        let error = check(DriverState::RACING, 5, Offence::CUTTING).unwrap_err();
        assert!(error.contains("use disqualify"), "{error}");
        let error = check(DriverState::RETIRED, 0, Offence::CUTTING).unwrap_err();
        assert!(!error.contains("use disqualify"), "{error}");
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
    fn without_a_server_nobody_gets_a_penalty() {
        for seconds in [0, 86_401] {
            let error = give(7, Offence::CUTTING, seconds).unwrap_err();
            assert!(error.contains("not from 1"), "{error}");
        }
        let error = give(7, Offence::CUTTING, 86_400).unwrap_err();
        assert!(error.contains("no server"), "{error}");
    }
}
