//! The weather of the running event, and the state of its track. How the game keeps and sends it:
//! `docs/research/effects-and-weather.md` and `dedicated-server.md`, "A hook through a launcher".

use std::cell::{Cell, RefCell};
use std::ffi::c_int;
use std::time::{Duration, Instant};

use krp_script_hook_host::game;
use krp_script_hook_host::scripts::Refusal;
use krp_script_hook_host::weather::{Record, SERVER, check, check_range};
use krp_script_hook_sdk::server::abi::ScriptId;
use krp_script_hook_sdk::{EventKind, Weather};

use crate::{MESSAGE, sessions};

/// The records of practice, qualifying, warmup and races, which the game makes when the event
/// starts and reads when a session does
const RECORDS: usize = 0x562F90;
/// What the game sends of it: the records, and the number that picks the sky
const SENT_SIZE: c_int = 100;
/// The session message with the weather
const WEATHER_MESSAGE: c_int = 8;
/// Engine calls that put something back to what the track came with: rubber and marbles
const RESETS: [c_int; 2] = [317, 327];

/// A script may change the weather in every frame, but the players share the connection with laps
/// and messages.
const PAUSE: Duration = Duration::from_millis(500);

type Records = [Record; 4];

struct Held {
    script: ScriptId,
    wetness: f32,
    /// What the server had, which the game doesn't change before the next event
    before: Records,
    wetness_before: f32,
}

/// What the players were told last.
#[derive(Clone, Copy)]
struct Told {
    records: Records,
    at: Instant,
}

impl Told {
    /// Whether it is time to tell them this.
    fn is_due(told: Option<Self>, now: Instant, records: &Records) -> bool {
        told.is_none_or(|told| told.records != *records && now >= told.at + PAUSE)
    }
}

thread_local! {
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
    /// A script has changed the weather of this event
    static IS_CHANGED: Cell<bool> = const { Cell::new(false) };
    static TOLD: Cell<Option<Told>> = const { Cell::new(None) };
}

fn has_event() -> bool {
    sessions::event_kind() != EventKind::NONE
}

fn require_event() -> Result<(), Refusal> {
    if has_event() {
        Ok(())
    } else {
        Err("there is no server".into())
    }
}

fn session() -> i32 {
    sessions::current().map_or(0, |now| now.session)
}

fn records() -> Records {
    // SAFETY: static data; the callers have an event.
    unsafe { game::read(RECORDS) }
}

/// Changes the weather of every session of the event, and of the one that runs.
fn set(records: &Records) {
    // SAFETY: static data, and the server has an event. This runs on the main thread.
    unsafe {
        game::write(RECORDS, *records);
        let session = session();
        if let Some(record) = SERVER.record(session) {
            SERVER.set(session, &record.read());
        }
    }
}

fn wetness() -> f32 {
    // SAFETY: static data; the callers have an event.
    unsafe { SERVER.wetness() }
}

pub fn track_wetness() -> Option<f32> {
    has_event().then(wetness)
}

pub fn set_track_wetness(script: ScriptId, to: f32) -> Result<(), Refusal> {
    check_range(to, 0.0..=1.0)?;
    require_event()?;
    HELD.with_borrow_mut(|held| match held {
        Some(held) if held.script != script => Err(Refusal::Taken(held.script)),
        Some(held) => {
            held.wetness = to;
            Ok(())
        }
        None => Ok(()),
    })?;
    // SAFETY: the server has an event, on the main thread.
    unsafe { SERVER.set_wetness(to) };
    Ok(())
}

/// Does what the command `!track reset` does, except for the height of soft ground.
pub fn reset_track_surface() -> Result<(), Refusal> {
    require_event()?;
    for reset in RESETS {
        // SAFETY: the engine calls take the world, which has the track of the event.
        unsafe { game::engine()(reset, SERVER.world) };
    }
    Ok(())
}

pub fn hold(script: ScriptId, weather: &Weather) -> Result<(), Refusal> {
    check(weather)?;
    require_event()?;
    let gets_wetness = HELD.with_borrow_mut(|held| match held {
        Some(held) if held.script != script => Err(Refusal::Taken(held.script)),
        // The track goes on drying in the meantime, and keeps its dry line
        Some(held) => Ok(std::mem::replace(&mut held.wetness, weather.wetness) != weather.wetness),
        None => {
            *held = Some(Held {
                script,
                wetness: weather.wetness,
                before: records(),
                wetness_before: wetness(),
            });
            Ok(true)
        }
    })?;
    let to = [Record::from(weather); 4];
    if records() != to {
        set(&to);
        IS_CHANGED.set(true);
    }
    if gets_wetness {
        // SAFETY: the server has an event, on the main thread.
        unsafe { SERVER.set_wetness(weather.wetness) };
    }
    Ok(())
}

pub fn release(script: ScriptId) {
    let held = HELD.with_borrow_mut(|held| held.take_if(|held| held.script == script));
    if let Some(held) = held
        && has_event()
    {
        set(&held.before);
        // SAFETY: the server has an event, on the main thread.
        unsafe { SERVER.set_wetness(held.wetness_before) };
    }
}

/// Another event has started, for which the game has made its own weather.
pub fn start_event() {
    HELD.take();
    IS_CHANGED.set(false);
    TOLD.set(None);
}

/// Tells all players the weather of the coming sessions the way the game does, if a script has
/// changed it. That works without a hook too, and who joins later is told by the game.
pub fn frame(now: Instant) {
    if !IS_CHANGED.get() || !has_event() {
        return;
    }
    let records = records();
    if !Told::is_due(TOLD.get(), now, &records) {
        return;
    }
    // SAFETY: the game sends the same bytes from the same place.
    unsafe {
        let data = (game::base() + RECORDS) as *const u8;
        game::engine()(MESSAGE as c_int, WEATHER_MESSAGE, 0, data, SENT_SIZE);
    }
    TOLD.set(Some(Told { records, at: now }));
}

/// The weather of the session that runs, as the players were told. `None` if no script has changed
/// it in this event, as all have it by themselves then.
pub fn for_players() -> Option<Record> {
    let told = TOLD.get()?;
    if !has_event() {
        return None;
    }
    // SAFETY: the server has an event, on the main thread.
    let record = unsafe { SERVER.record(session()) }? as usize;
    let index = (record - (game::base() + RECORDS)) / Record::SIZE;
    told.records.get(index).copied()
}

#[cfg(test)]
mod tests {
    use krp_script_hook_sdk::Conditions;

    use super::*;

    #[test]
    fn players_are_told_changes_but_not_too_often() {
        let start = Instant::now();
        let [sun, rain] = [Conditions::CLEAR, Conditions::RAIN]
            .map(|conditions| [Record::from(&Weather::new(conditions)); 4]);
        assert!(Told::is_due(None, start, &sun));
        let told = Some(Told {
            records: sun,
            at: start,
        });
        assert!(!Told::is_due(told, start + PAUSE, &sun));
        assert!(!Told::is_due(told, start + PAUSE / 2, &rain));
        assert!(Told::is_due(told, start + PAUSE, &rain));
    }

    #[test]
    fn without_a_server_there_is_no_weather() {
        assert_eq!(track_wetness(), None);
        assert!(hold(1, &Weather::new(Conditions::RAIN)).is_err());
        assert!(HELD.with_borrow(Option::is_none));
        release(1);
        frame(Instant::now());
        assert_eq!(for_players(), None);
    }
}
