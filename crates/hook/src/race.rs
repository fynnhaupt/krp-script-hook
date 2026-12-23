//! Turns the test session into another one and back. The steps are from
//! `docs/research/sessions.md`.

use std::cell::Cell;
use std::ffi::c_int;

use krp_script_hook_host::results;
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{SessionKind, SessionPlan, SessionState};

use crate::vehicle::{self, Refusal};
use crate::{game, places, state, time, weather};

/// The event as the server and the client each have it.
const SERVER: usize = results::SERVER.event;
const CLIENT: usize = results::CLIENT.event;
/// Numbers in it: its kind and the lengths and rules of its sessions, with its name between them.
const KIND: usize = 0x0;
const RULES: usize = 0x68;
const RULE_COUNT: usize = 18;
const FORCE_START: usize = (0x9C - RULES) / 4;
const ENTRY_COUNT: usize = 0x2874;
const ENTRIES: usize = 0x2878;
const ENTRY_SIZE: usize = 576;
/// In an entry: how long the kart has been on the track, in milliseconds.
const TIME_ON_TRACK: usize = 0xD4;
/// In an entry: whether the kart has yet to cross the line for its first lap. The start of the lap
/// comes behind it, by the time of the session.
const HAS_NO_LAP: usize = 0x224;
const SESSION: usize = 0xC608;
const SERVER_TIME: usize = 0x562F80;
const START_SESSION: usize = 0x139000;
/// The weather of qualifying, warm-up and races, for the client and the server; that of testing
/// and practice comes before.
const WEATHER: [usize; 6] = [0x410138, 0x410150, 0x410168, 0x562FA8, 0x562FC0, 0x562FD8];

const TESTING: i32 = 1;
const RACE: i32 = 2;
/// The game would start the same session again after 5 seconds.
const LAST_LOOK: f32 = 4.0;

/// Why something is refused elsewhere.
pub const ONLY_IN_TEST: &str = "works only in a test session alone";

type Rules = [i32; RULE_COUNT];

#[derive(Clone, Copy)]
struct Started {
    script: ScriptId,
    kind: SessionKind,
    /// The rules of the test session
    before: Rules,
    /// Seconds of the game's time since the end
    ended: f32,
}

thread_local! {
    static STARTED: Cell<Option<Started>> = const { Cell::new(None) };
}

/// The game's number of a session, and the place of its length among the rules.
fn place(kind: SessionKind) -> Option<(c_int, usize)> {
    results::startable(kind).map(|(session, offset)| (session, (offset - RULES) / 4))
}

fn rules(plan: &SessionPlan, length: usize, before: &Rules) -> Rules {
    let mut rules = [0; RULE_COUNT];
    let mut set = |offset: usize, value: i32| rules[(offset - RULES) / 4] = value;
    // Minutes that the results stay
    set(0x84, 1);
    // Karts per group, one the game never uses, and karts in a race
    set(0x90, 36);
    set(0x94, 6);
    set(0x98, 34);
    let is_race = plan.kind.is_race();
    set(0x88, i32::from(is_race && plan.has_warmup_lap));
    set(0x8C, i32::from(is_race && plan.has_rolling_start));
    rules[length] = plan.length;
    rules[FORCE_START] = before[FORCE_START];
    rules
}

/// Makes the event another one, in which no session has begun.
fn write(kind: i32, rules: &Rules) {
    for event in [SERVER, CLIENT] {
        // SAFETY: static data. The game does the same when it opens an event, and starts the first
        // session on its next step.
        unsafe {
            game::write(event + KIND, kind);
            game::write(event + RULES, *rules);
            game::write(event + SESSION, [0_i32; 2]);
        }
    }
}

/// The places of a number in all entries of the server.
fn in_entries(count: i32, offset: usize) -> impl Iterator<Item = usize> {
    let count = count.clamp(0, results::MOST_KARTS) as usize;
    (0..count).map(move |index| SERVER + ENTRIES + ENTRY_SIZE * index + offset)
}

fn write_to_entries(offset: usize, value: i32) {
    // SAFETY: static data, with room for the most karts.
    unsafe {
        for place in in_entries(game::read(SERVER + ENTRY_COUNT), offset) {
            game::write(place, value);
        }
    }
}

/// Goes back to the test session. The game starts it without a look at the laps, as it only ever
/// comes first: one that runs would go on, and the clock begins at 0 again.
fn write_test(rules: &Rules) {
    write(TESTING, rules);
    write_to_entries(HAS_NO_LAP, 1);
}

/// Whether the player tests alone, and no script has turned that into another session.
pub fn is_test() -> bool {
    // SAFETY: static data, looked at only in an open event.
    state::is_alone() && unsafe { game::read::<i32>(SERVER + KIND) } == TESTING
}

pub fn start(script: ScriptId, plan: &SessionPlan) -> Result<(), Refusal> {
    let Some((session, length)) = place(plan.kind) else {
        return Err(Refusal::Failed(format!("can't start {:?}", plan.kind)));
    };
    if !(1..=999).contains(&plan.length) {
        return Err(Refusal::Failed(format!(
            "{} is not from 1 to 999",
            plan.length
        )));
    }
    let started = STARTED.get();
    if let Some(other) = started.filter(|started| started.script != script) {
        return Err(Refusal::Taken(other.script));
    }
    if !state::is_alone() || (started.is_none() && !is_test()) {
        return Err(ONLY_IN_TEST.into());
    }
    let kart = state::player_vehicle().map_or(0, |(number, _)| number);
    vehicle::on_track(kart)?;
    if plan.kind.is_race() {
        let Some(stall) = places::grid().first().copied() else {
            return Err("the track has no grid".into());
        };
        vehicle::place(kart, stall.position, stall.heading(), true)?;
    }
    let before = match started {
        Some(started) => started.before,
        // SAFETY: static data.
        None => unsafe { game::read(SERVER + RULES) },
    };
    // SAFETY: static data, all of it for the event that runs here.
    let failed = unsafe {
        weather::copy_to(&WEATHER);
        // Whoever has been outside the grid for 5 seconds is out
        write_to_entries(TIME_ON_TRACK, 0);
        write(RACE, &rules(plan, length, &before));
        let start: unsafe extern "C" fn(c_int, c_int, c_int) -> c_int =
            std::mem::transmute(game::base() + START_SESSION);
        start(session, 0, game::read(SERVER_TIME)) != 0
    };
    if failed {
        STARTED.set(None);
        write_test(&before);
        return Err("the game can't start this session".into());
    }
    STARTED.set(Some(Started {
        script,
        kind: plan.kind,
        before,
        ended: 0.0,
    }));
    Ok(())
}

pub fn end(script: ScriptId) {
    if let Some(started) = STARTED.get()
        && started.script == script
    {
        STARTED.set(None);
        write_test(&started.before);
    }
}

/// Goes back to the test session some time after the end.
pub fn frame(elapsed: f32) {
    let Some(mut started) = STARTED.get() else {
        return;
    };
    let is_over = state::session_step().is_some_and(|(kind, _, state)| {
        kind == started.kind
            && match state {
                SessionState::COMPLETED => true,
                SessionState::OVER => !kind.is_race(),
                _ => false,
            }
    });
    if is_over && !state::is_paused() {
        started.ended += elapsed * time::speed();
        STARTED.set(Some(started));
        if started.ended > LAST_LOOK {
            end(started.script);
        }
    }
}

/// The event closes; the next one brings its own rules.
pub fn close() {
    STARTED.set(None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_race_gets_its_laps_and_nothing_else_a_length() {
        let plan = SessionPlan {
            has_warmup_lap: true,
            ..SessionPlan::race(5)
        };
        let (session, length) = place(plan.kind).unwrap();
        let mut before = [0; RULE_COUNT];
        before[FORCE_START] = 1;
        let rules = rules(&plan, length, &before);
        assert_eq!(session, 7);
        assert_eq!(rules[..8], [0, 0, 0, 0, 0, 0, 5, 1]);
        assert_eq!(rules[8..], [1, 0, 36, 6, 34, 1, 0, 0, 0, 0]);
    }

    #[test]
    fn a_timed_session_has_no_warmup_lap() {
        let plan = SessionPlan {
            has_warmup_lap: true,
            ..SessionPlan::timed(SessionKind::QUALIFYING, 3)
        };
        let (session, length) = place(plan.kind).unwrap();
        let rules = rules(&plan, length, &[0; RULE_COUNT]);
        assert_eq!((session, rules[1], rules[8]), (2, 3, 0));
    }

    #[test]
    fn the_lap_of_every_kart_in_the_event_ends() {
        // The first two places are from the research
        let places: Vec<_> = in_entries(2, HAS_NO_LAP).collect();
        assert_eq!(places, [0x572410 + 0x2A9C, 0x572410 + 0x2CDC]);
        assert_eq!(in_entries(-1, HAS_NO_LAP).count(), 0);
        assert_eq!(in_entries(99, HAS_NO_LAP).count(), 50);
    }

    #[test]
    fn heats_and_testing_cannot_be_started() {
        for kind in [SessionKind::HEAT, SessionKind::TESTING, SessionKind(77)] {
            assert!(start(1, &SessionPlan::timed(kind, 1)).is_err());
        }
        assert!(start(1, &SessionPlan::race(0)).is_err());
        assert!(start(1, &SessionPlan::race(3)).is_err());
    }
}
