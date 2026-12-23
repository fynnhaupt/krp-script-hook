//! Tells the scripts what happens on the server.
//!
//! It is noted while the game handles it, as that is when the data is right, but told in the next
//! frame: scripts must not run inside a handler of the game, and what a script does is handled
//! while that script runs. Where each comes from: `docs/research/server-scripting.md`.

use std::cell::Cell;
use std::ffi::c_int;

use krp_script_hook_host::bytes::{float, int};
use krp_script_hook_host::results::{Current, is_valid, milliseconds};
use krp_script_hook_host::scripts;
use krp_script_hook_sdk::server::{ChatMessage, Event, LeaveReason, PlayerId};
use krp_script_hook_sdk::{Disqualification, DriverState, Lap, Offence, SessionKind, SessionState};

use crate::players::Gone;
use crate::{
    admins, chat, commands, game_polls, messages, mutes, players, polls, sessions, setups, weather,
};

/// Game events; the first argument is mostly the client
const EVENT_START: c_int = 5;
const STEP: c_int = 7;
const PLAYER_LOADED: c_int = 9;
const PLAYER_GONE: c_int = 10;
/// A spectator has become a driver
const PLAYER_DRIVES: c_int = 13;
const EVENT_END: c_int = 14;
/// One of the game's own polls wants to start
const POLL: c_int = 15;
/// The setup of a kart has come; the first argument is the kart's number in the network
const SETUP: c_int = 18;
const CHAT: c_int = 16;
/// The operator has typed a line
const OPERATOR: c_int = 47;
/// Of the end of an event: another one starts
const ANOTHER: c_int = 1;

/// Session messages of the kind that tells what happens, and their numbers
pub const NEWS: i32 = 9;
const LAP: i32 = 1;
const SPLIT: i32 = 3;
const SESSION: i32 = 5;
const OUT_OR_PENALTY: i32 = 7;

type Step = (SessionKind, i32, SessionState);

thread_local! {
    /// The scripts run
    static LISTENING: Cell<bool> = const { Cell::new(false) };
    /// The session that the scripts know
    static KNOWN: Cell<Option<Step>> = const { Cell::new(None) };
    /// The game has started a session, maybe the same one again
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

fn step() -> Option<Step> {
    sessions::current().map(Current::step)
}

/// The scripts start now, so they are told what happens from now on.
pub fn start() {
    LISTENING.set(true);
    KNOWN.set(step());
    STARTED.set(false);
}

/// A game event comes, and the game hasn't handled it yet.
pub fn before(id: c_int, a: c_int, b: c_int) {
    if !LISTENING.get() {
        return;
    }
    game_polls::check(id == EVENT_END);
    match id {
        PLAYER_GONE => {
            // The game clears what it knows about the player
            if let Some(gone) = players::leave(PlayerId(a)) {
                tell_left(gone, LeaveReason(b));
            }
        }
        EVENT_END if a == ANOTHER => {
            for gone in players::leave_all() {
                tell_left(gone, LeaveReason::RESTART);
            }
        }
        CHAT => {
            if let Some((from, text)) = chat::received()
                && let Some(player) = players::joined(from)
            {
                scripts::event_later(Event::Chat(ChatMessage { player, text }));
            }
        }
        OPERATOR => scripts::event_later(Event::OperatorLine(chat::operator_line())),
        _ => {}
    }
}

fn tell_left(gone: Gone, reason: LeaveReason) {
    let Gone {
        player,
        went_to_pit,
    } = gone;
    if let Some(event) = went_to_pit {
        scripts::event_later(event);
    }
    messages::leave(&player);
    setups::forget(player.id);
    commands::leave(player.id);
    mutes::leave(player.id);
    admins::leave(player.id);
    // At once, as the poll may end in this frame, and behind a vote that still waits for the next one
    polls::leave(player.id);
    scripts::later(move || polls::leave(player.id));
    scripts::event_later(Event::PlayerLeft { player, reason });
}

/// The game has handled an event, with this result.
pub fn after(id: c_int, a: c_int, result: c_int) {
    if !LISTENING.get() {
        return;
    }
    match id {
        EVENT_START if result == 0 => {
            start();
            weather::start_event();
            scripts::event_later(Event::EventStarted);
        }
        // Otherwise the game refuses the player
        PLAYER_LOADED if result == 0 => {
            if let Some(player) = players::join(PlayerId(a)) {
                scripts::event_later(Event::PlayerJoined(player));
                polls::join(player.id);
            }
        }
        // Otherwise it is refused
        POLL if result == 0 => game_polls::begin(),
        PLAYER_DRIVES => {
            if let Some(player) = players::become_driver(PlayerId(a)) {
                scripts::event_later(Event::BecameDriver(player));
            }
        }
        SETUP => {
            if let Some(event) = setups::update(a) {
                scripts::event_later(event);
            }
        }
        STEP => {
            if let Some(now) = step() {
                let is_new = STARTED.take();
                let known = KNOWN.replace(Some(now)).filter(|_| !is_new);
                for event in changes(known, now) {
                    scripts::event_later(event);
                }
            }
            for event in players::moves() {
                scripts::event_later(event);
            }
        }
        _ => {}
    }
}

/// What a step of the server has changed about the session. No message comes when the lights go
/// out, so all of it is compared.
fn changes(known: Option<Step>, now: Step) -> Vec<Event> {
    let (kind, group, state) = now;
    let mut events = vec![];
    if known.is_none_or(|known| (known.0, known.1) != (kind, group)) {
        events.push(Event::SessionStarted { kind, group });
    }
    if known.is_none_or(|known| known.2 != state) {
        events.push(Event::SessionState(state));
    }
    events
}

/// The server sends news to all clients.
pub fn message(sub: i32, data: &[u8]) {
    if !LISTENING.get() {
        return;
    }
    if sub == SESSION {
        STARTED.set(true);
    }
    if let Some(event) = decode(sub, data) {
        scripts::event_later(event);
    }
}

fn decode(sub: i32, data: &[u8]) -> Option<Event> {
    let is_long_enough = |size: usize| data.len() >= size;
    match sub {
        LAP if is_long_enough(40) => {
            let time = float(data, 0x14);
            Some(Event::Lap(Lap {
                number: int(data, 0x0),
                lap: int(data, 0x24),
                is_valid: is_valid(int(data, 0xC), time),
                time: milliseconds(time),
                splits: [0x18, 0x1C].map(|split| milliseconds(float(data, split))),
                speed: float(data, 0x20),
            }))
        }
        SPLIT if is_long_enough(24) => Some(Event::Split {
            number: int(data, 0x0),
            lap: int(data, 0xC) + 1,
            split: int(data, 0x10),
            time: milliseconds(float(data, 0x14)),
        }),
        OUT_OR_PENALTY if is_long_enough(44) => out_or_penalty(data),
        _ => None,
    }
}

/// The game leaves garbage in the fields that don't belong to the type.
fn out_or_penalty(data: &[u8]) -> Option<Event> {
    const OUT: i32 = 1;
    const PENALTY: i32 = 2;
    const TIME: i32 = 0;
    let number = int(data, 0x4);
    match int(data, 0x0) {
        OUT => {
            let state = DriverState(int(data, 0x10));
            let reason = if state == DriverState::DISQUALIFIED {
                int(data, 0x14)
            } else {
                0
            };
            (state != DriverState::RACING).then_some(Event::Out {
                number,
                state,
                reason: Disqualification(reason),
            })
        }
        PENALTY => Some(Event::Penalty {
            number,
            lap: int(data, 0x20) + 1,
            offence: Offence(int(data, 0x1C)),
            time: if int(data, 0x24) == TIME {
                int(data, 0x28) * 1000
            } else {
                0
            },
        }),
        _ => None,
    }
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

    fn show(events: impl IntoIterator<Item = Event>) -> Vec<String> {
        events
            .into_iter()
            .map(|event| format!("{event:?}"))
            .collect()
    }

    /// A lap from the runtime check: the live feed had 43304, 13864, 24925.
    fn lap(flags: i32, time: f32) -> Lap {
        let bits = |value: f32| value.to_bits() as i32;
        let splits = [bits(13.864_971), bits(24.925_762)];
        let data = data(&[
            7,
            1,
            0,
            flags,
            bits(90.0),
            bits(time),
            splits[0],
            splits[1],
            bits(13.5),
            2,
        ]);
        match decode(LAP, &data) {
            Some(Event::Lap(lap)) => lap,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_lap_is_that_of_the_live_feed() {
        let valid = lap(0, 43.304_68);
        assert_eq!((valid.number, valid.lap, valid.time), (7, 2, 43304));
        assert_eq!((valid.splits, valid.speed), ([13864, 24925], 13.5));
        assert!(valid.is_valid);
        // In a race, and in a timed session
        assert!(!lap(1, 49.6).is_valid && !lap(0, 0.0).is_valid);
    }

    #[test]
    fn a_split_belongs_to_the_lap_that_runs() {
        let split = data(&[7, 7, 0, 0, 1, 24.925_762_f32.to_bits() as i32]);
        assert_eq!(
            show(decode(SPLIT, &split)),
            ["Split { number: 7, lap: 1, split: 1, time: 24925 }"]
        );
        assert!(decode(SPLIT, &split[..20]).is_none());
    }

    #[test]
    fn out_and_penalty_ignore_what_does_not_belong_to_them() {
        let events = [
            [1, 5, 7, 0, 2, 99, 99, 99, 99, 99, 99],
            [1, 5, 7, 0, 3, 6, 99, 99, 99, 99, 99],
            [1, 5, 7, 0, 0, 99, 99, 99, 99, 99, 99],
            [2, 5, 7, 0, 99, 99, 0, 2, 0, 0, 5],
            [2, 5, 7, 0, 99, 99, 0, 4, 1, 1, 1],
        ]
        .iter()
        .filter_map(|values| decode(OUT_OR_PENALTY, &data(values)));
        assert_eq!(
            show(events),
            [
                "Out { number: 5, state: RETIRED, reason: JUMP_START }",
                "Out { number: 5, state: DISQUALIFIED, reason: RACE_DIRECTOR }",
                "Penalty { number: 5, lap: 1, offence: CUTTING, time: 5000 }",
                "Penalty { number: 5, lap: 2, offence: TOO_SLOW, time: 0 }",
            ]
        );
    }

    #[test]
    fn a_step_tells_only_changes() {
        let lights = (SessionKind::FINAL, 0, SessionState::LIGHTS);
        let green = (SessionKind::FINAL, 0, SessionState::RUNNING);
        assert!(changes(Some(green), green).is_empty());
        assert_eq!(
            show(changes(Some(lights), green)),
            ["SessionState(RUNNING)"]
        );
        // Also when the same session starts again
        assert_eq!(
            show(changes(None, lights)),
            [
                "SessionStarted { kind: FINAL, group: 0 }",
                "SessionState(LIGHTS)"
            ]
        );
    }
}
