//! Reads the session, the standings and the laps with the game's own getters. The game has its
//! event twice, for the client and the server, and most getters too, with the same arguments; see
//! `docs/research/result-exports.md`. Addresses are RVAs for `release14`.

use std::ffi::c_int;

use krp_script_hook_sdk::{
    Conditions, DriverState, EventKind, Lap, Session, SessionKind, SessionState, Standing,
};

use crate::bytes::int;
use crate::game;

/// In an event: its entries, one for each driver.
pub const ENTRY_COUNT: usize = 0x2874;
pub const ENTRIES: usize = 0x2878;
pub const ENTRY_SIZE: usize = 576;
/// Finds the record of a session in either event.
const RECORD: usize = 0x149300;
/// In the record: the state of the session
const RECORD_STATE: usize = 0xC;
/// The most karts in an event
pub const MOST_KARTS: i32 = 50;

/// In a record: the time in its state.
const TIME_IN_STATE: usize = 0x282C;
/// In a record: how many karts it has, their race numbers, and their results in the same order.
const KART_COUNT: usize = 0x10;
const KART_NUMBERS: usize = 0x14;
const RESULTS: usize = 0xE0;
const RESULT_SIZE: usize = 184;
/// In a result.
const HAS_FINISHED: usize = 0x2C;
const PENALTY_COUNT: usize = 0x50;
/// In a record: the race number at each place of the starting grid, and whether the leader has
/// finished the race
const GRID: usize = 0x24D0;
const LEADER_HAS_FINISHED: usize = 0x2808;
/// In a record: the milliseconds since then, which only the server counts
const SINCE_LEADER: usize = 0x280C;

/// One of the two events, with its getters.
pub struct Side {
    pub event: usize,
    session: usize,
    time: usize,
    minutes: usize,
    laps: usize,
    weather: usize,
    kart_count: usize,
    kart_at: usize,
    lap_count: usize,
    best_lap: usize,
    lap: usize,
    state: usize,
    penalty: usize,
    gap: usize,
    in_pit: usize,
}

pub const CLIENT: Side = Side {
    event: 0x5BC1A0,
    session: 0x144370,
    time: 0x1444D0,
    minutes: 0x146D90,
    laps: 0x146E80,
    weather: 0x1482F0,
    kart_count: 0x1441D0,
    kart_at: 0x1473C0,
    lap_count: 0x146810,
    best_lap: 0x1450F0,
    lap: 0x146FA0,
    state: 0x141660,
    penalty: 0x141F30,
    gap: 0x1458C0,
    in_pit: 0x148600,
};

/// Works only where the server runs.
pub const SERVER: Side = Side {
    event: 0x572410,
    session: 0x13C4A0,
    time: 0x13C680,
    minutes: 0x13D6F0,
    laps: 0x13D7E0,
    weather: 0x13DDC0,
    kart_count: 0x13B500,
    kart_at: 0x13CFB0,
    lap_count: 0x13B7F0,
    best_lap: 0x13C140,
    lap: 0x13B5C0,
    state: 0x13B8A0,
    penalty: 0x130180,
    gap: 0x13E2D0,
    in_pit: 0x13E8F0,
};

/// Calls a getter of the game, which answers `0` if there is something to tell and writes it
/// through pointers.
macro_rules! getter {
    ($rva:expr, $($argument:expr => $kind:ty),*) => {{
        // SAFETY: the function at this address takes these arguments and only reads the event,
        // which is open. Callers make sure that the session exists.
        unsafe {
            let getter: unsafe extern "C" fn($($kind),*) -> c_int =
                std::mem::transmute(game::base() + $rva);
            getter($($argument),*) == 0
        }
    }};
}

/// A session as the game numbers it. Only for the moment: the event may close, and the next
/// session may begin.
#[derive(Clone, Copy)]
pub struct Current {
    side: &'static Side,
    pub session: i32,
    pub group: i32,
    pub state: i32,
    /// Where the event has the record, as an RVA
    record: usize,
    /// The event has begun to fill the record of this session
    pub is_in_use: bool,
}

impl Side {
    /// The current session, if the event has a record for it: some getters crash without.
    ///
    /// # Safety
    /// Only on the main thread of a hooked game, while this side has an event with sessions. The
    /// result must not be kept.
    pub unsafe fn current(&'static self) -> Option<Current> {
        let mut values = [0_i32; 8];
        if !getter!(self.session, values.as_mut_ptr() => *mut i32) {
            return None;
        }
        let [session, group, _, _, state, ..] = values;
        let record = self.record(session, group);
        (!record.is_null()).then(|| Current {
            side: self,
            session,
            group,
            state,
            record: record as usize - game::base(),
            // SAFETY: a record starts with this.
            is_in_use: unsafe { record.read() } != 0,
        })
    }

    /// Any session of the event that has begun, also one that is over: the event keeps its results
    /// until the same one or an earlier one begins.
    ///
    /// # Safety
    /// As for [`current`](Self::current).
    pub unsafe fn session(&'static self, kind: SessionKind, group: i32) -> Option<Current> {
        // SAFETY: guaranteed by the caller.
        let session = session_number(unsafe { self.event_kind() }, kind, group)?;
        let record = self.record(session, group);
        if record.is_null() {
            return None;
        }
        // SAFETY: a record starts with this, and has its state there.
        let (is_in_use, state) =
            unsafe { (record.read() != 0, record.byte_add(RECORD_STATE).read()) };
        is_in_use.then_some(Current {
            side: self,
            session,
            group,
            record: record as usize - game::base(),
            state,
            is_in_use,
        })
    }

    /// The sessions of the event that have begun and have this driver, by their numbers and groups.
    ///
    /// # Safety
    /// As for [`current`](Self::current).
    pub unsafe fn sessions_with(&'static self, number: i32) -> Vec<(i32, i32)> {
        // SAFETY: guaranteed by the caller.
        let event = unsafe { self.event_kind() };
        let all = SessionKind::ALL
            .iter()
            .flat_map(|kind| [(*kind, 0), (*kind, 1)]);
        all.filter_map(|(kind, group)| {
            session_number(event, kind, group)?;
            // SAFETY: as above.
            let session = unsafe { self.session(kind, group) }?;
            session
                .has(number)
                .then_some((session.session, session.group))
        })
        .collect()
    }

    /// The place of a session in the event, or null. The group isn't checked.
    fn record(&self, session: i32, group: i32) -> *const i32 {
        // SAFETY: the function only calculates it. There is a side only in a hooked game.
        unsafe {
            let record: unsafe extern "C" fn(usize, i32, i32) -> *const i32 =
                std::mem::transmute(game::base() + RECORD);
            record(game::base() + self.event, session, group)
        }
    }

    /// # Safety
    /// Only in a hooked game.
    pub unsafe fn event_kind(&self) -> EventKind {
        // SAFETY: static data.
        EventKind(unsafe { game::read(self.event) })
    }
}

/// The game numbers the sessions differently in each kind of event.
fn session_kind(event: EventKind, session: i32) -> SessionKind {
    match (event, session) {
        (EventKind::TESTING, 1) => SessionKind::TESTING,
        (EventKind::RACE, 1..=7) => SessionKind(session + 1),
        (EventKind::CHALLENGE, 1) => SessionKind::PRACTICE,
        (EventKind::CHALLENGE, 2) => SessionKind::FINAL,
        _ => SessionKind::WAITING,
    }
}

/// The game's number for a session with karts, if this kind of event has it, and room for the group.
fn session_number(event: EventKind, kind: SessionKind, group: i32) -> Option<i32> {
    /// As many as practice, qualifying and warmup have room for
    const GROUPS: i32 = 2;
    let is_timed = [
        SessionKind::PRACTICE,
        SessionKind::QUALIFYING,
        SessionKind::WARMUP,
    ]
    .contains(&kind);
    let groups = if event == EventKind::RACE && is_timed {
        GROUPS
    } else {
        1
    };
    let session = (1..=7).find(|session| session_kind(event, *session) == kind)?;
    (kind != SessionKind::WAITING && (0..groups).contains(&group)).then_some(session)
}

/// The game uses one number for the start lights and for the end of a timed session.
fn session_state(kind: SessionKind, state: i32) -> SessionState {
    match SessionState(state) {
        SessionState::LIGHTS if !kind.is_race() => SessionState::OVER,
        state => state,
    }
}

/// The number of a session in a race event, and the offset of its length in the event. None for
/// those that the game can't start.
pub fn startable(kind: SessionKind) -> Option<(c_int, usize)> {
    match kind {
        SessionKind::PRACTICE => Some((1, 0x68)),
        SessionKind::QUALIFYING => Some((2, 0x6C)),
        SessionKind::WARMUP => Some((3, 0x70)),
        SessionKind::PREFINAL => Some((6, 0x7C)),
        SessionKind::FINAL => Some((7, 0x80)),
        _ => None,
    }
}

/// A lap as the game keeps it.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct LapRecord {
    flags: i32,
    splits: [f32; 2],
    time: f32,
    /// The time of the session when it ended
    end: f32,
    speed: f32,
}

/// Cuts, as the game does for its plugins and the live feed.
pub fn milliseconds(seconds: f32) -> i32 {
    (seconds * 1000.0) as i32
}

impl Current {
    fn event_kind(self) -> EventKind {
        // SAFETY: there is a current session only in a hooked game.
        unsafe { self.side.event_kind() }
    }

    pub fn kind(self) -> SessionKind {
        session_kind(self.event_kind(), self.session)
    }

    /// What tells one session from another, and how far it is.
    pub fn step(self) -> (SessionKind, i32, SessionState) {
        let kind = self.kind();
        (kind, self.group, session_state(kind, self.state))
    }

    pub fn read(self) -> Session {
        let side = self.side;
        let (kind, group, state) = self.step();
        let mut session = Session {
            event: self.event_kind(),
            kind,
            group,
            state,
            ..Session::default()
        };
        let _ = getter!(side.time, &mut session.time => *mut i32);
        if !getter!(side.minutes, self.session => i32, self.group => i32,
            &mut session.minutes => *mut i32)
        {
            session.minutes = 0;
        }
        if !getter!(side.laps, self.session => i32, self.group => i32,
            &mut session.laps => *mut i32)
        {
            session.laps = 0;
        }
        let mut conditions = 0;
        let _ = getter!(side.weather, self.session => i32, self.group => i32,
            &mut conditions => *mut i32, &mut session.air_temperature => *mut f32,
            &mut session.track_temperature => *mut f32, &mut session.wind_speed => *mut f32,
            &mut session.wind_direction => *mut f32);
        session.conditions = Conditions(conditions);
        session
    }

    fn lap_count(self, number: i32) -> i32 {
        let mut laps = 0;
        let _ = getter!(self.side.lap_count, number => i32, self.session => i32,
            self.group => i32, &mut laps => *mut i32);
        laps
    }

    fn best_lap(self, number: i32) -> (i32, i32) {
        let mut lap = LapRecord::default();
        let mut lap_number = 0;
        if getter!(self.side.best_lap, number => i32, self.session => i32, self.group => i32,
            &mut lap => *mut LapRecord, &mut lap_number => *mut i32)
            && lap.time > 0.0
        {
            (milliseconds(lap.time), lap_number)
        } else {
            (0, 0)
        }
    }

    /// Whether a driver is still in the race, and why not if disqualified.
    pub fn driver_state(self, number: i32) -> (DriverState, i32) {
        let (mut state, mut reason) = (0, 0);
        let _ = getter!(self.side.state, number => i32, self.session => i32, self.group => i32,
            &mut state => *mut i32, &mut reason => *mut i32);
        (DriverState(state), reason)
    }

    /// Reads from the session's record.
    ///
    /// # Safety
    /// The record must have a `T` at this offset.
    pub unsafe fn read_record<T: Copy>(self, offset: usize) -> T {
        // SAFETY: guaranteed by the caller; the session exists.
        unsafe { game::read(self.record + offset) }
    }

    /// Writes to the session's record.
    ///
    /// # Safety
    /// As for [`read_record`](Self::read_record), and the game must cope with the value.
    pub unsafe fn write_record<T: Copy>(self, offset: usize, value: T) {
        // SAFETY: guaranteed by the caller; the session exists.
        unsafe { game::write(self.record + offset, value) }
    }

    /// How long the session has been in its state, in milliseconds. Goes on when the time of a
    /// timed session is over. The game takes the start of a lap from it.
    pub fn time_in_state(self) -> i32 {
        // SAFETY: the session exists.
        unsafe { self.read_record(TIME_IN_STATE) }
    }

    /// Whether a driver has finished. The game's own getter looks the result up with another order
    /// of the karts.
    pub fn has_finished(self, number: i32) -> bool {
        self.result(number)
            // SAFETY: the result has this number.
            .is_some_and(|result| unsafe { game::read::<i32>(result + HAS_FINISHED) } != 0)
    }

    /// Where the result of a driver is, as an RVA.
    fn result(self, number: i32) -> Option<usize> {
        // SAFETY: the session exists, and has room for the most karts.
        let start = unsafe { game::read(self.record) };
        place(&start, number).map(|index| self.record + RESULTS + RESULT_SIZE * index)
    }

    /// Whether a driver takes part in the session.
    pub fn has(self, number: i32) -> bool {
        self.result(number).is_some()
    }

    /// How many drivers take part.
    pub fn count(self) -> usize {
        // SAFETY: the session exists.
        let count: i32 = unsafe { self.read_record(KART_COUNT) };
        count.clamp(0, MOST_KARTS) as usize
    }

    /// Lets a driver finish again, for a lap that the game would no longer take.
    ///
    /// # Safety
    /// Only for a driver whom the game doesn't have on the server.
    pub unsafe fn unfinish(self, number: i32) {
        if let Some(result) = self.result(number) {
            // SAFETY: the result has this number.
            unsafe { game::write(result + HAS_FINISHED, 0_i32) };
        }
    }

    /// How many penalties a driver has.
    pub fn penalty_count(self, number: i32) -> i32 {
        self.result(number)
            // SAFETY: the result has this number.
            .map_or(0, |result| unsafe { game::read(result + PENALTY_COUNT) })
    }

    pub fn leader_has_finished(self) -> bool {
        // SAFETY: the session exists.
        unsafe { self.read_record::<i32>(LEADER_HAS_FINISHED) != 0 }
    }

    /// Lets every driver finish at the next crossing of the line, as after the leader.
    ///
    /// # Safety
    /// Only for a race.
    pub unsafe fn finish_leader(self) {
        // SAFETY: the session exists.
        unsafe { self.write_record(LEADER_HAS_FINISHED, 1_i32) };
    }

    /// Lets the race go on as if no leader had finished.
    ///
    /// # Safety
    /// As for [`finish_leader`](Self::finish_leader).
    pub unsafe fn forget_leader(self) {
        // SAFETY: the session exists.
        unsafe {
            self.write_record(LEADER_HAS_FINISHED, 0_i32);
            self.write_record(SINCE_LEADER, 0_i32);
        }
    }

    /// The race numbers of all who take part.
    pub fn numbers(self) -> Vec<i32> {
        // SAFETY: the session exists, and has room for the most karts.
        let numbers: [i32; MOST_KARTS as usize] = unsafe { self.read_record(KART_NUMBERS) };
        numbers[..self.count()].to_vec()
    }

    /// The race numbers on the starting grid.
    pub fn grid(self) -> [i32; MOST_KARTS as usize] {
        // SAFETY: the session exists.
        unsafe { self.read_record(GRID) }
    }

    /// # Safety
    /// Only for a race, and with the numbers of its drivers.
    pub unsafe fn set_grid(self, grid: [i32; MOST_KARTS as usize]) {
        // SAFETY: the session exists.
        unsafe { self.write_record(GRID, grid) };
    }

    pub fn standings(self) -> Vec<Standing> {
        let side = self.side;
        let is_race = self.kind().is_race();
        let mut count = 0;
        let _ = getter!(side.kart_count, self.session => i32, self.group => i32,
            &mut count => *mut i32);
        let mut leader_best = 0;
        let mut standings = vec![];
        for position in 0..count.clamp(0, MOST_KARTS) {
            let mut number = 0;
            if !getter!(side.kart_at, self.session => i32, self.group => i32, position => i32,
                &mut number => *mut i32)
                || number <= 0
            {
                continue;
            }
            let (best_lap, best_lap_number) = self.best_lap(number);
            let mut standing = Standing {
                number,
                position: position + 1,
                laps: self.lap_count(number),
                best_lap,
                best_lap_number,
                ..Standing::default()
            };
            if position == 0 {
                leader_best = best_lap;
            }
            if is_race {
                standing.state = self.driver_state(number).0;
                let mut penalty = 0.0;
                if getter!(side.penalty, number => i32, self.session => i32, self.group => i32,
                    &mut penalty => *mut f32)
                {
                    standing.penalty = milliseconds(penalty);
                }
                let (mut gap, mut laps) = (0.0, 0);
                if getter!(side.gap, number => i32, self.session => i32, self.group => i32,
                    0 => i32, &mut gap => *mut f32, &mut laps => *mut i32)
                {
                    standing.gap = milliseconds(gap);
                    standing.gap_laps = laps;
                }
            } else if best_lap > 0 && leader_best > 0 {
                standing.gap = best_lap - leader_best;
            }
            let mut in_pit = 0;
            let _ = getter!(side.in_pit, number => i32, &mut in_pit => *mut i32);
            standing.in_pit = in_pit != 0;
            standings.push(standing);
        }
        standings
    }

    /// The laps of a driver who is in the event: the getters don't check that everywhere.
    pub fn laps(self, number: i32) -> Vec<Lap> {
        (0..self.lap_count(number))
            .filter_map(|index| {
                let mut lap = LapRecord::default();
                let mut best = [0_i32; 5];
                getter!(self.side.lap, number => i32, self.session => i32, self.group => i32,
                    index => i32, &mut lap => *mut LapRecord, best.as_mut_ptr() => *mut i32)
                .then(|| Lap {
                    number,
                    lap: index + 1,
                    is_valid: is_valid(lap.flags, lap.time),
                    time: milliseconds(lap.time),
                    splits: lap.splits.map(milliseconds),
                    speed: lap.speed,
                })
            })
            .collect()
    }
}

/// Where the kart with a race number is among the results, by the start of the record.
fn place(record: &[u8; RESULTS], number: i32) -> Option<usize> {
    let count = int(record, KART_COUNT).clamp(0, MOST_KARTS) as usize;
    (0..count).find(|index| int(record, KART_NUMBERS + 4 * index) == number)
}

/// An invalid lap has the flag in a race, and no time elsewhere.
pub fn is_valid(flags: i32, time: f32) -> bool {
    flags & 1 == 0 && time > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_have_one_number_in_all_kinds_of_events() {
        assert_eq!(session_kind(EventKind::RACE, 7), SessionKind::FINAL);
        assert_eq!(session_kind(EventKind::CHALLENGE, 2), SessionKind::FINAL);
        assert_eq!(session_kind(EventKind::TESTING, 1), SessionKind::TESTING);
        assert_eq!(session_kind(EventKind::RACE, 0), SessionKind::WAITING);
    }

    #[test]
    fn finds_only_sessions_and_groups_that_the_event_has_room_for() {
        let number = |kind, group| session_number(EventKind::RACE, kind, group);
        assert_eq!(number(SessionKind::PRACTICE, 0), Some(1));
        assert_eq!(number(SessionKind::QUALIFYING, 1), Some(2));
        assert_eq!(number(SessionKind::FINAL, 0), Some(7));
        for (kind, group) in [
            (SessionKind::PRACTICE, 2),
            (SessionKind::PRACTICE, -1),
            (SessionKind::FINAL, 1),
            (SessionKind::TESTING, 0),
            (SessionKind::WAITING, 0),
            (SessionKind(99), 0),
        ] {
            assert_eq!(number(kind, group), None, "{kind:?} {group}");
        }
        let other = |event, kind| session_number(event, kind, 0);
        assert_eq!(other(EventKind::TESTING, SessionKind::TESTING), Some(1));
        assert_eq!(other(EventKind::TESTING, SessionKind::WAITING), None);
        assert_eq!(other(EventKind::TESTING, SessionKind::FINAL), None);
        assert_eq!(other(EventKind::CHALLENGE, SessionKind::FINAL), Some(2));
        assert_eq!(other(EventKind::NONE, SessionKind::PRACTICE), None);
    }

    #[test]
    fn a_timed_session_has_no_lights() {
        assert_eq!(
            session_state(SessionKind::QUALIFYING, 32),
            SessionState::OVER
        );
        assert_eq!(session_state(SessionKind::FINAL, 32), SessionState::LIGHTS);
        assert_eq!(session_state(SessionKind::FINAL, 16), SessionState::RUNNING);
    }

    #[test]
    fn a_kart_is_found_by_its_race_number_only() {
        let mut record = [0; RESULTS];
        record[KART_COUNT] = 2;
        for (index, number) in [7, 12, 99].into_iter().enumerate() {
            record[KART_NUMBERS + 4 * index] = number;
        }
        assert_eq!(place(&record, 12), Some(1));
        // Behind the last one
        assert_eq!(place(&record, 99), None);
    }
}
