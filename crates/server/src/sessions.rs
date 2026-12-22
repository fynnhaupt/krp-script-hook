//! The sessions, their results, and what a script changes about them; see
//! `docs/research/server-scripting.md`.

use std::ffi::c_int;

use krp_script_hook_host::bytes::{int, text, vector};
use krp_script_hook_host::game;
use krp_script_hook_host::results::{self, Current, MOST_KARTS, SERVER};
use krp_script_hook_sdk::server::Driver;
use krp_script_hook_sdk::{DriverState, EventKind, Lap, Session, SessionKind, Standing, Vec3};

use crate::players::{self, GUID_SIZE};

const DISQUALIFY: usize = 0x131790;
const START_SESSION: usize = 0x139000;
const SERVER_TIME: usize = 0x562F80;

/// In the event: the drivers of the results
const ENTRY_COUNT: usize = 0x2874;
const ENTRIES: usize = 0x2878;
const ENTRY_SIZE: usize = 576;
/// In the event: the pit stalls
const STALLS: usize = 0x47C;
const STALL_SIZE: usize = 72;
const MOST_STALLS: i32 = 50;
/// In the event: the last session that the server's settings let it run (`pause_session`), or 0
const LAST_SESSION: usize = 0x320;

/// The game's number for the time before the first session, which knows no karts: getters that
/// ask for them crash.
const WAITING: i32 = 0;

pub fn event_kind() -> EventKind {
    if game::is_hooked() {
        // SAFETY: the game is hooked.
        unsafe { SERVER.event_kind() }
    } else {
        EventKind::NONE
    }
}

pub fn current() -> Option<Current> {
    if event_kind() == EventKind::NONE {
        return None;
    }
    // SAFETY: the server has an event, and every event of a server has sessions.
    unsafe { SERVER.current() }
}

/// The current session, if it knows karts.
fn with_karts() -> Option<Current> {
    current().filter(|now| now.session != WAITING && now.is_in_use)
}

pub fn session() -> Option<Session> {
    current().map(Current::read)
}

pub fn standings() -> Vec<Standing> {
    with_karts().map(Current::standings).unwrap_or_default()
}

fn driver(entry: &[u8]) -> Driver {
    Driver {
        number: int(entry, 0xC4),
        name: text(&entry[0x0..0x28]),
        guid: players::guid(&entry[0xA8..0xA8 + GUID_SIZE]),
        kart: text(&entry[0x28..0x68]),
        is_connected: int(entry, 0xC8) == 0,
    }
}

fn entries() -> impl Iterator<Item = [u8; ENTRY_SIZE]> {
    let count = if event_kind() == EventKind::NONE {
        0
    } else {
        // SAFETY: static data.
        unsafe { game::read::<i32>(SERVER.event + ENTRY_COUNT) }.clamp(0, MOST_KARTS)
    };
    (0..count as usize).map(|index| {
        let place = SERVER.event + ENTRIES + ENTRY_SIZE * index;
        // SAFETY: static data, with room for the most karts.
        unsafe { game::read(place) }
    })
}

pub fn drivers() -> Vec<Driver> {
    entries().map(|entry| driver(&entry)).collect()
}

/// A place in the pit.
pub struct Stall {
    pub middle: Vec3,
    /// Where its kart looks
    pub ahead: Vec3,
}

impl Stall {
    fn decode(stall: &[u8]) -> Self {
        let corner = |index: usize| vector(stall, 0xC + 0xC * index);
        let sum = (1..4).fold(corner(0), |sum, index| sum + corner(index));
        Self {
            middle: sum * 0.25,
            ahead: vector(stall, 0x3C),
        }
    }

    /// How far ahead and to the side a point is, in metres and regardless of its height.
    pub fn seen_from(&self, point: Vec3) -> (f32, f32) {
        let (x, z) = (point.x - self.middle.x, point.z - self.middle.z);
        let Vec3 { x: dx, z: dz, .. } = self.ahead;
        (x * dx + z * dz, x * dz - z * dx)
    }
}

/// The pit stall of a driver, by race number.
pub fn stall(number: i32) -> Option<Stall> {
    let entry = entries().find(|entry| int(entry, 0xC4) == number)?;
    let index = int(&entry, 0xCC);
    (0..MOST_STALLS).contains(&index).then(|| {
        let place = SERVER.event + STALLS + STALL_SIZE * index as usize;
        // SAFETY: static data, with room for the most stalls.
        Stall::decode(&unsafe { game::read::<[u8; STALL_SIZE]>(place) })
    })
}

pub fn laps(number: i32) -> Vec<Lap> {
    with_karts()
        .filter(|_| drivers().iter().any(|driver| driver.number == number))
        .map(|now| now.laps(number))
        .unwrap_or_default()
}

/// The game's own function doesn't check whether the driver is out already.
fn check_disqualify(
    event: EventKind,
    session: SessionKind,
    is_here: bool,
    state: DriverState,
) -> Result<(), &'static str> {
    if event != EventKind::RACE {
        Err("a testing day has no races, and only in a race can a driver be disqualified")
    } else if !session.is_race() {
        Err("a driver can only be disqualified in a race, and none runs")
    } else if !is_here {
        Err("no driver has this race number")
    } else if state == DriverState::DISQUALIFIED {
        Err("this driver is disqualified already")
    } else {
        Ok(())
    }
}

pub fn disqualify(number: i32) -> Result<(), String> {
    let Some(now) = current() else {
        return Err("there is no server".into());
    };
    let is_here = number > 0
        && drivers()
            .iter()
            .any(|driver| driver.number == number && driver.is_connected);
    let state = with_karts().map_or(DriverState::RACING, |now| now.driver_state(number).0);
    check_disqualify(event_kind(), now.kind(), is_here, state)?;
    // SAFETY: the function has this signature and takes any race number.
    let failed = unsafe {
        let disqualify: unsafe extern "C" fn(c_int) -> c_int =
            std::mem::transmute(game::base() + DISQUALIFY);
        disqualify(number) != 0
    };
    if failed {
        return Err("this driver isn't in the race".into());
    }
    Ok(())
}

fn check_start(
    event: EventKind,
    kind: SessionKind,
    length: i32,
    is_allowed: bool,
    has_drivers: bool,
) -> Result<(), String> {
    if event != EventKind::RACE {
        Err("a testing day has only its one session".into())
    } else if length == 0 {
        Err(format!(
            "the event has no {kind:?}: its length in server.ini is 0"
        ))
    } else if !is_allowed {
        // The game would end the session that runs and then not start this one
        Err(format!(
            "{kind:?} comes after the last session that pause_session in server.ini allows"
        ))
    } else if !has_drivers {
        Err("there is no driver, and without one a session ends at once".into())
    } else {
        Ok(())
    }
}

pub fn start(kind: SessionKind) -> Result<(), String> {
    let Some((session, length)) = results::startable(kind) else {
        return Err(format!(
            "{kind:?} can't be started, only practice, qualifying, warmup, prefinal and final"
        ));
    };
    let Some(before) = current() else {
        return Err("there is no server".into());
    };
    // SAFETY: static data.
    let (length, last): (i32, i32) = unsafe {
        (
            game::read(SERVER.event + length),
            game::read(SERVER.event + LAST_SESSION),
        )
    };
    let is_allowed = last == 0 || session <= last;
    let has_drivers = drivers().iter().any(|driver| driver.is_connected);
    check_start(event_kind(), kind, length, is_allowed, has_drivers)?;
    // SAFETY: the function has this signature and refuses what the event doesn't have.
    let failed = unsafe {
        let start: unsafe extern "C" fn(c_int, c_int, c_int) -> c_int =
            std::mem::transmute(game::base() + START_SESSION);
        start(session, 0, game::read(SERVER_TIME)) != 0
    };
    // While the server waits, the session starts at once, and the answer doesn't tell if it did
    let is_waiting = || current().is_none_or(|now| now.session == WAITING);
    if failed || (before.session == WAITING && is_waiting()) {
        return Err(format!("the game refused to start {kind:?}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_driver_who_left_stays_in_the_results() {
        let mut entry = vec![0; ENTRY_SIZE];
        entry[..4].copy_from_slice(b"Eva\0");
        entry[0x28..0x2C].copy_from_slice(b"KZ2\0");
        entry[0xA8] = 0xAB;
        entry[0xC4] = 12;
        assert!(driver(&entry).is_connected);
        entry[0xC8] = 1;
        let driver = driver(&entry);
        assert_eq!((&*driver.name, &*driver.kart), ("Eva", "KZ2"));
        assert_eq!((driver.number, &*driver.guid), (12, "AB"));
        assert!(!driver.is_connected);
    }

    /// Stall 0 of the test track.
    #[test]
    fn a_point_is_seen_from_the_middle_of_a_stall() {
        let numbers: [f32; 18] = [
            5.0, 0.0, 0.0, -95.0, 0.0, -29.0, -95.0, 0.0, -31.0, -101.0, 0.0, -31.0, -101.0, 0.0,
            -29.0, 1.0, 0.0, 0.0,
        ];
        let stall = Stall::decode(&numbers.map(f32::to_le_bytes).concat());
        let (ahead, side) = stall.seen_from(Vec3::new(-93.5, 1.4, -28.8));
        assert!((ahead - 4.5).abs() < 1e-3 && (side + 1.2).abs() < 1e-3);
    }

    #[test]
    fn disqualifies_only_in_a_race_and_only_once() {
        let check = |event, session, is_here, state| {
            check_disqualify(event, session, is_here, state).map_err(str::to_owned)
        };
        let (race, racing) = (EventKind::RACE, DriverState::RACING);
        assert!(check(race, SessionKind::FINAL, true, racing).is_ok());
        assert!(check(race, SessionKind::FINAL, true, DriverState::RETIRED).is_ok());
        for (event, session, is_here, state, reason) in [
            (
                EventKind::TESTING,
                SessionKind::TESTING,
                true,
                racing,
                "testing day",
            ),
            (race, SessionKind::PRACTICE, true, racing, "none runs"),
            (race, SessionKind::WAITING, true, racing, "none runs"),
            (race, SessionKind::FINAL, false, racing, "no driver"),
            (
                race,
                SessionKind::FINAL,
                true,
                DriverState::DISQUALIFIED,
                "already",
            ),
        ] {
            let error = check(event, session, is_here, state).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn starts_only_what_the_event_has() {
        let check = |event, length, has_drivers| {
            check_start(event, SessionKind::WARMUP, length, true, has_drivers)
        };
        assert!(check(EventKind::RACE, 5, true).is_ok());
        let error = |result: Result<(), String>| result.unwrap_err();
        assert!(error(check(EventKind::TESTING, 5, true)).contains("testing day"));
        assert!(error(check(EventKind::RACE, 0, true)).contains("no WARMUP"));
        assert!(error(check(EventKind::RACE, 5, false)).contains("no driver"));
        let late = check_start(EventKind::RACE, SessionKind::FINAL, 5, false, true);
        assert!(error(late).contains("pause_session"));
        assert!(error(start(SessionKind::HEAT)).contains("HEAT can't be started"));
    }
}
