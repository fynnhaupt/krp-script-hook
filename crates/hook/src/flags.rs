//! What the race control shows a driver, and how far the driver's lap and session are. The getters
//! are from `docs/research/sessions.md`, "Flags and lights"; addresses are RVAs for `release14`.

use std::ffi::c_int;

use krp_script_hook_host::bytes::int;
use krp_script_hook_host::results::{Current, MOST_KARTS, milliseconds};
use krp_script_hook_sdk::{Flags, PitLight, SessionState, StartLights};

use crate::{game, state};

const FLAGS: usize = 0x13FF10;
const START_LIGHTS: usize = 0x1409E0;
const PIT_LIGHT: usize = 0x140D90;
const LAP_START: usize = 0x148710;

/// In the record of a session: the time in its state, in milliseconds.
const TIME_IN_STATE: usize = 0x282C;
/// Its karts: how many, their race numbers, and their results in the same order.
const KART_COUNT: usize = 0x10;
const KART_NUMBERS: usize = 0x14;
const RESULTS: usize = 0xE0;
const RESULT_SIZE: usize = 184;
const RECORD_START: usize = RESULTS;
/// In a result.
const HAS_FINISHED: usize = 0x2C;

/// The game's two numbers for the flags of a driver.
fn decode_flags(incident: i32, at_the_line: i32) -> Flags {
    Flags {
        yellow: incident == 1,
        green: incident == 2 || at_the_line == 2,
        white: at_the_line == 16,
        chequered: matches!(at_the_line, 32 | 64),
    }
}

pub fn flags(number: i32) -> Option<Flags> {
    state::current()?;
    let (mut incident, mut at_the_line) = (0, 0);
    // SAFETY: the function at this address has this signature, answers `0` if there is something to
    // tell, and only reads the event, whose session exists.
    let failed = unsafe {
        let ask: unsafe extern "C" fn(i32, *mut i32, *mut i32) -> c_int =
            std::mem::transmute(game::base() + FLAGS);
        ask(number, &mut incident, &mut at_the_line)
    };
    (failed == 0).then(|| decode_flags(incident, at_the_line))
}

/// One of the lights.
fn light(function: usize) -> Option<i32> {
    state::current()?;
    let mut light = 0;
    // SAFETY: as for the flags.
    let failed = unsafe {
        let ask: unsafe extern "C" fn(*mut i32) -> c_int =
            std::mem::transmute(game::base() + function);
        ask(&mut light)
    };
    (failed == 0).then_some(light)
}

fn decode_start_lights(light: i32) -> StartLights {
    const GREEN: i32 = 5;
    StartLights {
        red: if light < GREEN { light.max(0) } else { 0 },
        is_green: light == GREEN,
    }
}

pub fn start_lights() -> Option<StartLights> {
    light(START_LIGHTS).map(decode_start_lights)
}

pub fn pit_light() -> Option<PitLight> {
    light(PIT_LIGHT).map(PitLight)
}

/// Whether laps count right now.
fn is_running(now: Current) -> bool {
    let (_, _, state) = now.step();
    state == SessionState::RUNNING
}

pub fn lap_time(number: i32) -> Option<i32> {
    let now = state::current().filter(|now| is_running(*now))?;
    let mut start = 0.0;
    // SAFETY: as for the flags.
    let failed = unsafe {
        let ask: unsafe extern "C" fn(i32, *mut f32) -> c_int =
            std::mem::transmute(game::base() + LAP_START);
        ask(number, &mut start)
    };
    // SAFETY: the session exists. This time goes on when the session's length is over, and the game
    // takes the start of a lap from it.
    let time = unsafe { game::read::<i32>(now.record + TIME_IN_STATE) };
    (failed == 0).then(|| (time - milliseconds(start)).max(0))
}

/// Where the kart with a race number is among the results, by the start of the record.
fn place(record: &[u8; RECORD_START], number: i32) -> Option<usize> {
    let count = int(record, KART_COUNT).clamp(0, MOST_KARTS) as usize;
    (0..count).find(|index| int(record, KART_NUMBERS + 4 * index) == number)
}

pub fn has_finished(number: i32) -> bool {
    let Some(now) = state::current() else {
        return false;
    };
    // SAFETY: the session exists, and has room for the most karts. The game's own getter mixes up
    // two orders of the karts.
    unsafe {
        place(&game::read(now.record), number).is_some_and(|index| {
            game::read::<i32>(now.record + RESULTS + RESULT_SIZE * index + HAS_FINISHED) != 0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_flag_has_its_numbers() {
        let none = Flags::default();
        assert_eq!(decode_flags(0, 0), none);
        // Blue, which isn't told
        assert_eq!(decode_flags(4, 0), none);
        let yellow = Flags {
            yellow: true,
            ..none
        };
        assert_eq!(decode_flags(1, 0), yellow);
        for (incident, at_the_line) in [(2, 0), (0, 2), (2, 2)] {
            let green = Flags {
                green: true,
                ..none
            };
            assert_eq!(decode_flags(incident, at_the_line), green);
        }
        assert!(decode_flags(1, 16).white && decode_flags(1, 16).yellow);
        assert!(decode_flags(0, 32).chequered && decode_flags(0, 64).chequered);
    }

    #[test]
    fn red_lights_are_counted_until_they_are_green() {
        for red in 0..=4 {
            let expected = StartLights {
                red,
                is_green: false,
            };
            assert_eq!(decode_start_lights(red), expected);
        }
        let green = decode_start_lights(5);
        assert!(green.is_green && green.red == 0);
    }

    #[test]
    fn a_kart_is_found_by_its_race_number_only() {
        let mut record = [0; RECORD_START];
        record[KART_COUNT] = 2;
        for (index, number) in [7, 12, 99].into_iter().enumerate() {
            record[KART_NUMBERS + 4 * index] = number;
        }
        assert_eq!(place(&record, 12), Some(1));
        // Behind the last one
        assert_eq!(place(&record, 99), None);
    }

    #[test]
    fn without_a_session_nothing_is_shown() {
        assert!(flags(1).is_none() && start_lights().is_none() && pit_light().is_none());
        assert!(lap_time(1).is_none() && !has_finished(1));
    }
}
