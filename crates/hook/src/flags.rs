//! What the race control shows a driver, and how far the driver's lap and session are. The getters
//! are from `docs/research/sessions.md`, "Flags and lights", and `result-exports.md`,
//! "Getters"; addresses are RVAs for `release14`.

use std::ffi::c_int;

use krp_script_hook_host::results::milliseconds;
use krp_script_hook_sdk::{Flags, PitLight, SessionKind, SessionState, StartLights};

use crate::{game, state};

const FLAGS: usize = 0x13FF10;
const START_LIGHTS: usize = 0x1409E0;
const PIT_LIGHT: usize = 0x140D90;
const LAP_START: usize = 0x148710;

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

/// Whether laps count right now. A test session has no states.
fn are_laps_running(kind: SessionKind, state: SessionState) -> bool {
    kind == SessionKind::TESTING || state == SessionState::RUNNING
}

pub fn lap_time(number: i32) -> Option<i32> {
    let now = state::current()?;
    let (kind, _, state) = now.step();
    if !are_laps_running(kind, state) {
        return None;
    }
    let mut start = 0.0;
    // SAFETY: as for the flags.
    let failed = unsafe {
        let ask: unsafe extern "C" fn(i32, *mut f32) -> c_int =
            std::mem::transmute(game::base() + LAP_START);
        ask(number, &mut start)
    };
    (failed == 0).then(|| (now.time_in_state() - milliseconds(start)).max(0))
}

pub fn has_finished(number: i32) -> bool {
    state::current().is_some_and(|now| now.has_finished(number))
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
    fn laps_run_in_a_test_session_and_after_the_start() {
        let laps_run = are_laps_running;
        assert!(laps_run(SessionKind::TESTING, SessionState::NONE));
        assert!(laps_run(SessionKind::FINAL, SessionState::RUNNING));
        assert!(!laps_run(SessionKind::FINAL, SessionState::LIGHTS));
        assert!(!laps_run(SessionKind::QUALIFYING, SessionState::OVER));
    }

    #[test]
    fn without_a_session_nothing_is_shown() {
        assert!(flags(1).is_none() && start_lights().is_none() && pit_light().is_none());
        assert!(lap_time(1).is_none() && !has_finished(1));
    }
}
