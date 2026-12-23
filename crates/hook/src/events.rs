//! Tells the scripts what happens in the game.
//!
//! Most of it comes from the callbacks that the game calls in its plugins; their data is described
//! in `docs/research/plugin-data.md`. Sessions and drivers are watched instead: no callback comes
//! when the lights go out, nor always when a driver leaves.

use std::cell::{Cell, RefCell};
use std::ffi::{c_int, c_void};

use krp_script_hook_host::bytes::{float, int};
use krp_script_hook_sdk::{
    Disqualification, DriverState, Event, EventKind, Lap, Offence, SessionKind, SessionState,
    Telemetry,
};

use crate::{
    camera, chat, contacts, effects, entrants, hidden, host, insets, karts, lamps, looks, objects,
    particles, parts, protect, race, state, time, track_objects, trails, watch, weather,
};

#[derive(Clone, Debug, Default, PartialEq)]
struct Watched {
    session: Option<(SessionKind, i32, SessionState)>,
    /// Race numbers, sorted
    drivers: Vec<i32>,
}

thread_local! {
    static WATCHED: RefCell<Watched> = RefCell::default();
    /// The game has started a session, maybe the same one again
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

impl Watched {
    fn changes(&self, now: &Self) -> Vec<Event> {
        let mut events = vec![];
        if let Some((kind, group, state)) = now.session {
            let before = self.session;
            let is_new = before.is_none_or(|before| (before.0, before.1) != (kind, group));
            if is_new {
                events.push(Event::SessionStarted { kind, group });
            }
            if before.is_none_or(|before| before.2 != state) {
                events.push(Event::SessionState(state));
            }
        }
        let missing = |from: &[i32], number: &i32| from.binary_search(number).is_err();
        for number in &self.drivers {
            if missing(&now.drivers, number) {
                events.push(Event::DriverLeft { number: *number });
            }
        }
        for number in &now.drivers {
            if missing(&self.drivers, number) {
                events.push(Event::DriverJoined { number: *number });
            }
        }
        events
    }
}

/// For scripts that have just started: tells them of the event if one is open. The next [`watch`]
/// tells the session, the drivers and what touches again.
pub fn tell_open() {
    let kind = state::opened();
    if kind != EventKind::NONE {
        WATCHED.take();
        contacts::close();
        parts::close();
        host::event(Event::Opened(kind));
    }
}

/// Looks for what no callback tells. For every frame, before the scripts' own.
pub fn watch() {
    let mut now = Watched {
        session: state::session_step(),
        drivers: state::connected(),
    };
    let events = WATCHED.with_borrow_mut(|watched| {
        // While the game changes the session, there may be none for a moment
        if now.session.is_some() && STARTED.take() {
            watched.session = None;
        }
        now.session = now.session.or(watched.session);
        let events = watched.changes(&now);
        *watched = now;
        events
    });
    for event in events {
        host::event(event);
    }
    for event in contacts::watch().into_iter().chain(parts::watch()) {
        host::event(event);
    }
    for line in chat::watch() {
        host::event(Event::Chat(line));
    }
}

fn lap(data: &[u8]) -> Event {
    let time = int(data, 0x14);
    Event::Lap(Lap {
        number: int(data, 0x8),
        lap: int(data, 0xC),
        // An invalid lap has the flag in a race, and no time elsewhere
        is_valid: int(data, 0x10) == 0 && time > 0,
        time,
        splits: [int(data, 0x18), int(data, 0x1C)],
        speed: float(data, 0x20),
    })
}

fn split(data: &[u8]) -> Event {
    Event::Split {
        number: int(data, 0x8),
        lap: int(data, 0xC) + 1,
        split: int(data, 0x10),
        time: int(data, 0x14),
    }
}

fn speed(data: &[u8]) -> Event {
    Event::Speed {
        number: int(data, 0x8),
        lap: int(data, 0xC) + 1,
        speed: float(data, 0x10),
    }
}

/// The game leaves garbage in the fields that don't belong to the type.
fn communication(data: &[u8]) -> Option<Event> {
    const STATE: i32 = 1;
    const PENALTY: i32 = 2;
    const TIME: i32 = 0;
    let number = int(data, 0x8);
    match int(data, 0xC) {
        // On joining, the game also tells who is still racing
        STATE if int(data, 0x10) != DriverState::RACING.0 => {
            let state = DriverState(int(data, 0x10));
            let reason = if state == DriverState::DISQUALIFIED {
                int(data, 0x14)
            } else {
                0
            };
            Some(Event::Out {
                number,
                state,
                reason: Disqualification(reason),
            })
        }
        PENALTY => Some(Event::Penalty {
            number,
            lap: int(data, 0x1C) + 1,
            offence: Offence(int(data, 0x18)),
            time: if int(data, 0x20) == TIME {
                int(data, 0x24) * 1000
            } else {
                0
            },
        }),
        _ => None,
    }
}

/// While joining, the game repeats the best laps, penalties and the like from before.
fn is_joining() -> bool {
    state::screen().ends_with("connection")
}

/// Decodes the data of a callback and tells the scripts.
///
/// # Safety
/// `data` must lead to `size` bytes.
unsafe fn tell(
    data: *const c_void,
    size: c_int,
    needed: usize,
    decode: impl FnOnce(&[u8]) -> Option<Event>,
) {
    if data.is_null() || (size as usize) < needed {
        return;
    }
    // SAFETY: guaranteed by the caller.
    let data = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), needed) };
    protect("an event", || {
        let event = decode(data);
        if let Some(event @ Event::Opened(_)) = event {
            host::event(event);
        } else if let Some(event) = event
            && !is_joining()
        {
            host::event(event);
        }
    });
}

/// # Safety
/// The game calls this and the functions below on its main thread, with the data that belongs to
/// each.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RaceEvent(data: *const c_void, size: c_int) {
    // SAFETY: guaranteed by the caller.
    unsafe {
        tell(data, size, 208, |data| {
            let kind = EventKind(int(data, 0));
            state::open_event(kind, &data[0x68..0xCC]);
            WATCHED.take();
            Some(Event::Opened(kind))
        });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn RaceDeinit() {
    protect("an event", || {
        // The game frees the track next, but nothing that isn't its own
        camera::close();
        insets::close();
        entrants::close();
        karts::close();
        objects::close();
        track_objects::close();
        lamps::close();
        particles::close();
        trails::close();
        effects::close();
        time::close();
        race::close();
        weather::close();
        looks::close();
        hidden::close();
        watch::close();
        contacts::close();
        parts::close();
        state::close_event();
        WATCHED.take();
        host::event(Event::Closed);
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn RaceSession(_data: *const c_void, _size: c_int) {
    STARTED.set(true);
}

/// The game writes the results of a session that is over right after this.
#[unsafe(no_mangle)]
pub extern "C" fn RaceSessionState(_data: *const c_void, _size: c_int) {
    protect("the results", entrants::hold_export);
}

#[unsafe(no_mangle)]
pub extern "C" fn RunInit(_data: *const c_void, _size: c_int) {
    protect("an event", || host::event(Event::Entered));
}

#[unsafe(no_mangle)]
pub extern "C" fn RunDeinit() {
    protect("an event", || host::event(Event::Left));
}

#[unsafe(no_mangle)]
pub extern "C" fn RunStart() {
    protect("an event", || host::event(Event::Started));
}

#[unsafe(no_mangle)]
pub extern "C" fn RunStop() {
    protect("an event", || host::event(Event::Stopped));
}

/// # Safety
/// As for [`RaceEvent`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RaceLap(data: *const c_void, size: c_int) {
    // SAFETY: guaranteed by the caller.
    unsafe { tell(data, size, 40, |data| Some(lap(data))) };
}

/// # Safety
/// As for [`RaceEvent`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RaceSplit(data: *const c_void, size: c_int) {
    // SAFETY: guaranteed by the caller.
    unsafe { tell(data, size, 24, |data| Some(split(data))) };
}

/// # Safety
/// As for [`RaceEvent`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RaceSpeed(data: *const c_void, size: c_int) {
    // SAFETY: guaranteed by the caller.
    unsafe { tell(data, size, 20, |data| Some(speed(data))) };
}

/// # Safety
/// As for [`RaceEvent`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RaceCommunication(data: *const c_void, size: c_int) {
    // SAFETY: guaranteed by the caller.
    unsafe { tell(data, size, 40, communication) };
}

/// # Safety
/// As for [`RaceEvent`]; `lines` leads to four numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn TrackCenterline(
    _count: c_int,
    _segments: *const c_void,
    lines: *const [f32; 4],
) {
    if !lines.is_null() {
        // SAFETY: guaranteed by the caller.
        state::set_replay_lines(unsafe { lines.read() });
    }
}

/// # Safety
/// As for [`RaceEvent`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RunTelemetry(data: *const c_void, size: c_int, time: f32, position: f32) {
    const STEERING_TORQUE: usize = 0xAC;
    if data.is_null() || (size as usize) < STEERING_TORQUE + 4 {
        return;
    }
    // SAFETY: guaranteed by the caller.
    let steering_torque = unsafe {
        data.byte_add(STEERING_TORQUE)
            .cast::<f32>()
            .read_unaligned()
    };
    protect("the telemetry", || {
        if !host::has_scripts() {
            return;
        }
        if let Some(state) = state::player_state() {
            let telemetry = Telemetry {
                time,
                lap_position: position,
                steering_torque,
                state,
            };
            karts::in_step(|| host::telemetry(&telemetry));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(values: &[i32]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    fn show(events: &[Event]) -> Vec<String> {
        events.iter().map(|event| format!("{event:?}")).collect()
    }

    #[test]
    fn a_lap_without_a_time_is_invalid() {
        let lap_of = |invalid, time| {
            let speed = 13.5_f32.to_bits() as i32;
            match lap(&data(&[1, 0, 7, 2, invalid, time, 13865, 24925, speed, 0])) {
                Event::Lap(lap) => lap,
                other => panic!("{other:?}"),
            }
        };
        let valid = lap_of(0, 43299);
        assert_eq!((valid.number, valid.lap, valid.time), (7, 2, 43299));
        assert_eq!((valid.splits, valid.speed), ([13865, 24925], 13.5));
        assert!(valid.is_valid);
        // In a race, and in a timed session
        assert!(!lap_of(1, 49637).is_valid);
        assert!(!lap_of(0, 0).is_valid);
    }

    #[test]
    fn laps_count_from_1_everywhere() {
        let events = [
            split(&data(&[1, 313, 7, 0, 1, 24925])),
            speed(&data(&[1, 0, 7, 0, 14_f32.to_bits() as i32])),
        ];
        assert_eq!(
            show(&events),
            [
                "Split { number: 7, lap: 1, split: 1, time: 24925 }",
                "Speed { number: 7, lap: 1, speed: 14.0 }"
            ]
        );
    }

    #[test]
    fn a_communication_ignores_what_does_not_belong_to_it() {
        let events: Vec<_> = [
            [7, 0, 5, 1, 0, 99, 99, 99, 99, 99],
            [7, 0, 5, 1, 2, 99, 99, 99, 99, 99],
            [7, 0, 5, 1, 3, 6, 99, 99, 99, 99],
            [7, 0, 5, 2, 99, 99, 2, 0, 0, 5],
            [7, 0, 5, 2, 99, 99, 1, 0, 1, 1],
        ]
        .iter()
        .filter_map(|values| communication(&data(values)))
        .collect();
        assert_eq!(
            show(&events),
            [
                "Out { number: 5, state: RETIRED, reason: JUMP_START }",
                "Out { number: 5, state: DISQUALIFIED, reason: RACE_DIRECTOR }",
                "Penalty { number: 5, lap: 1, offence: CUTTING, time: 5000 }",
                "Penalty { number: 5, lap: 1, offence: JUMP_START, time: 0 }",
            ]
        );
    }

    #[test]
    fn watching_tells_only_changes() {
        let watched = |state, drivers: &[i32]| Watched {
            session: Some((SessionKind::FINAL, 0, state)),
            drivers: drivers.to_vec(),
        };
        let nothing = Watched::default();
        let lights = watched(SessionState::LIGHTS, &[2, 9]);
        assert_eq!(
            show(&nothing.changes(&lights)),
            [
                "SessionStarted { kind: FINAL, group: 0 }",
                "SessionState(LIGHTS)",
                "DriverJoined { number: 2 }",
                "DriverJoined { number: 9 }",
            ]
        );
        assert!(lights.changes(&lights).is_empty());
        let green = watched(SessionState::RUNNING, &[4, 9]);
        assert_eq!(
            show(&lights.changes(&green)),
            [
                "SessionState(RUNNING)",
                "DriverLeft { number: 2 }",
                "DriverJoined { number: 4 }",
            ]
        );
    }
}
