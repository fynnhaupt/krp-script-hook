//! Turns the test session into another one and back. The steps are from
//! `docs/research/sessions.md`.

use std::cell::Cell;
use std::ffi::c_int;

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Pose, SessionKind, SessionPlan, SessionState, Vec3};

use crate::vehicle::{self, Refusal};
use crate::{game, state, time, weather};

/// The event as the server and the client each have it.
const SERVER: usize = 0x572410;
const CLIENT: usize = 0x5BC1A0;
/// Numbers in it: its kind and the lengths and rules of its sessions, with its name between them.
const KIND: usize = 0x0;
const RULES: usize = 0x68;
const RULE_COUNT: usize = 18;
const FORCE_START: usize = (0x9C - RULES) / 4;
const STALL_COUNT: usize = 0x128C;
const STALLS: usize = 0x1290;
const STALL_SIZE: usize = 72;
const MOST_STALLS: i32 = 50;
const ENTRY_COUNT: usize = 0x2874;
const ENTRIES: usize = 0x2878;
const ENTRY_SIZE: usize = 576;
/// In an entry: how long the kart has been on the track, in milliseconds.
const TIME_ON_TRACK: usize = 0xD4;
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
    let (session, offset) = match kind {
        SessionKind::PRACTICE => (1, 0x68),
        SessionKind::QUALIFYING => (2, 0x6C),
        SessionKind::WARMUP => (3, 0x70),
        SessionKind::PREFINAL => (6, 0x7C),
        SessionKind::FINAL => (7, 0x80),
        _ => return None,
    };
    Some((session, (offset - RULES) / 4))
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

pub fn grid() -> Vec<Pose> {
    if !state::is_alone() {
        return vec![];
    }
    // SAFETY: static data.
    let count = unsafe { game::read::<i32>(SERVER + STALL_COUNT) }.clamp(0, MOST_STALLS);
    (0..count as usize)
        .map(|index| {
            // SAFETY: as above. Three numbers for the place along the track, four corners and a
            // direction
            let stall: [f32; 18] = unsafe { game::read(SERVER + STALLS + STALL_SIZE * index) };
            let vector = |first: usize| Vec3::new(stall[first], stall[first + 1], stall[first + 2]);
            let middle = (vector(3) + vector(6) + vector(9) + vector(12)) * 0.25;
            let direction = vector(15);
            let heading = direction.x.atan2(direction.z).to_degrees();
            let above = middle + Vec3::new(0.0, 1.0, 0.0);
            let height = state::ground(above).map_or(middle.y, |ground| ground.position.y);
            Pose::upright(Vec3::new(middle.x, height, middle.z), heading)
        })
        .collect()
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
    // SAFETY: static data, looked at only in an open event.
    let is_test = || unsafe { game::read::<i32>(SERVER + KIND) } == TESTING;
    if !state::is_alone() || (started.is_none() && !is_test()) {
        return Err("works only in a test session alone".into());
    }
    let kart = state::player_vehicle().map_or(0, |(number, _)| number);
    vehicle::on_track(kart)?;
    if plan.kind.is_race() {
        let Some(stall) = grid().first().copied() else {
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
        let count = game::read::<i32>(SERVER + ENTRY_COUNT).clamp(0, MOST_STALLS);
        for index in 0..count as usize {
            game::write(SERVER + ENTRIES + ENTRY_SIZE * index + TIME_ON_TRACK, 0_i32);
        }
        write(RACE, &rules(plan, length, &before));
        let start: unsafe extern "C" fn(c_int, c_int, c_int) -> c_int =
            std::mem::transmute(game::base() + START_SESSION);
        start(session, 0, game::read(SERVER_TIME)) != 0
    };
    if failed {
        STARTED.set(None);
        write(TESTING, &before);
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
        write(TESTING, &started.before);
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
    fn heats_and_testing_cannot_be_started() {
        for kind in [SessionKind::HEAT, SessionKind::TESTING, SessionKind(77)] {
            assert!(start(1, &SessionPlan::timed(kind, 1)).is_err());
        }
        assert!(start(1, &SessionPlan::race(0)).is_err());
        assert!(start(1, &SessionPlan::race(3)).is_err());
    }
}
