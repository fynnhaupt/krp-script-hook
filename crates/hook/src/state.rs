//! Reads the state of the game for the scripts. Addresses are RVAs for `release14`, from
//! `docs/research/game-state.md`, `sessions.md`, `result-exports.md` and `track-files.md`.
//!
//! Everything here runs on the main thread. Without the game, or outside an event, the answers
//! are empty.

use std::cell::Cell;
use std::ffi::{CStr, c_char, c_int};

use krp_script_hook_sdk::{
    Conditions, Driver, DriverState, EventKind, Ground, Kart, KartLook, KartState, Lap, Player,
    Pose, Segment, Session, SessionKind, SessionState, Standing, Surface, Text, TrackInfo,
    TrackPosition, Vec3, Wheel,
};

use crate::{ansi, game, karts};

const SCREEN_NAMES: usize = 0x3E98E0;
const SCREEN_STACK: usize = 0x66E300;
/// In the stack: the size of an entry.
const SCREEN_SIZE: usize = 596;
const SCREEN_DEPTH: usize = 0x5722D8;
const PAUSED: usize = 0x663BDC;
const SERVER_STATE: usize = 0x9954A4;
const MAXIMUM_CLIENTS: usize = 0x9A22A0;

const SLOTS: usize = 0x6F8540;
const SLOT_SIZE: usize = 0x9ED8;
const SLOT_COUNT: usize = 50;
const LOCAL_SLOT: usize = 0x67AD10;
/// In a slot: the copy of the vehicle's state that the game keeps for each kart.
const LIVE_BLOCK: usize = 0x85A4;
const LIVE_BLOCK_SIZE: usize = 5716;
/// The recorder's table of drivers, the only place with the names of a replay's karts.
const RECORDED: usize = 0x606568;
const RECORDED_SIZE: usize = 452;

const PLAYERS: usize = 0x672CA0;
const PLAYER_SIZE: usize = 64;
const PLAYER_COUNT: usize = 100;
/// The player at this computer.
const ME: usize = 0x67ACE0;

const EVENT: usize = 0x5BC1A0;
const TRACK_ID: usize = 0x67B900;
const TRACK_LAYOUT: usize = 0x67B920;
/// The physics world of the player's kart.
const WORLD: c_int = 1;
const WORLD_ADDRESS: usize = 0x95A0A0;

const READ_VEHICLE: c_int = 512;
/// The game uses 0 to 2, and reading resets the averages that belong to them.
const OWN_INDEX: c_int = 3;
const TRACK_POINT: c_int = 312;
const TRACK_PLACE: c_int = 313;
const TRACK_LENGTH: c_int = 315;
const TRACK_SEGMENTS: c_int = 346;

thread_local! {
    /// The kind of the open event, as the game told its plugins.
    static OPEN: Cell<EventKind> = const { Cell::new(EventKind::NONE) };
    static TRACK_NAME: Cell<Text<128>> = Cell::default();
    /// The finish line, the splits and the speed trap of a replay file.
    static REPLAY_LINES: Cell<[f32; 4]> = const { Cell::new([0.0; 4]) };
}

/// An event was opened, on a track with this name.
pub fn open_event(kind: EventKind, track_name: &[u8]) {
    OPEN.set(kind);
    TRACK_NAME.set(text(track_name));
}

pub fn close_event() {
    OPEN.set(EventKind::NONE);
}

pub fn set_replay_lines(lines: [f32; 4]) {
    REPLAY_LINES.set(lines);
}

/// The open event. `NONE` without the game, so nothing below reads its memory then.
fn open() -> EventKind {
    if game::is_hooked() {
        OPEN.get()
    } else {
        EventKind::NONE
    }
}

pub fn is_open() -> bool {
    open() != EventKind::NONE
}

/// Whether an event runs that has sessions, which a replay file hasn't.
pub fn has_sessions() -> bool {
    !matches!(open(), EventKind::NONE | EventKind::REPLAY)
}

/// A text with a fixed place, up to its zero.
fn text<const N: usize>(bytes: &[u8]) -> Text<N> {
    let end = bytes.iter().position(|byte| *byte == 0);
    let bytes = &bytes[..end.unwrap_or(bytes.len())];
    Text::from(ansi::decode(bytes).as_str())
}

/// # Safety
/// As for [`game::read`], with a text of 32 bytes.
unsafe fn text32<const N: usize>(rva: usize) -> Text<N> {
    // SAFETY: guaranteed by the caller.
    text(&unsafe { game::read::<[u8; 32]>(rva) })
}

pub fn screen() -> String {
    if !game::is_hooked() {
        return String::new();
    }
    // SAFETY: the screen stack is static data; indices are checked before use.
    unsafe {
        let Ok(depth @ 1..) = usize::try_from(game::read::<i32>(SCREEN_DEPTH)) else {
            return String::new();
        };
        let entry = SCREEN_STACK + SCREEN_SIZE * (depth - 1);
        let count = game::read::<i32>(entry + 0x4).clamp(0, 4) as usize;
        let names: Vec<_> = (0..count)
            .map(|index| match game::read::<i32>(entry + 0x8 + 4 * index) {
                number @ 1..=35 => {
                    let name = SCREEN_NAMES + 40 * (number as usize - 1);
                    CStr::from_ptr(game::read::<*const c_char>(name))
                        .to_string_lossy()
                        .into_owned()
                }
                number => number.to_string(),
            })
            .collect();
        names.join("/")
    }
}

pub fn is_paused() -> bool {
    // SAFETY: static data.
    game::is_hooked() && unsafe { game::read::<i32>(PAUSED) } != 0
}

/// The game's own test: it runs the server, which takes a single player.
pub fn is_alone() -> bool {
    has_sessions()
        // SAFETY: static data.
        && unsafe {
            game::read::<i32>(SERVER_STATE) != 0 && game::read::<i32>(MAXIMUM_CLIENTS) == 1
        }
}

/// The slots in use.
fn slots() -> impl Iterator<Item = usize> {
    let count = if is_open() { SLOT_COUNT } else { 0 };
    (0..count)
        .map(|index| SLOTS + SLOT_SIZE * index)
        // SAFETY: the slots are static data.
        .filter(|slot| unsafe { game::read::<i32>(*slot) } != 0)
}

fn number(slot: usize) -> i32 {
    // SAFETY: the slots are static data.
    unsafe { game::read(slot + 0xC) }
}

/// Whether the driver of this slot has left the running session. The game keeps the slot for its
/// recording.
pub fn has_left(slot: usize) -> bool {
    has_sessions() && !is_connected(slot)
}

/// Whether the models and sounds of a slot aren't freed. Their handles stay there afterwards.
pub fn has_models(slot: usize) -> bool {
    /// Above this, only the recording needs the slot
    const LOADED: i32 = 2;
    // SAFETY: the slots are static data.
    unsafe { game::read::<i32>(slot + 0x194) <= LOADED }
}

fn is_connected(slot: usize) -> bool {
    // SAFETY: the slots are static data.
    unsafe { game::read::<i32>(slot + 0x8590) != 0 }
}

fn player_slot() -> Option<usize> {
    if !is_open() {
        return None;
    }
    // SAFETY: static data.
    let slot = unsafe { game::read::<i32>(LOCAL_SLOT) };
    (1..=SLOT_COUNT as i32)
        .contains(&slot)
        .then(|| SLOTS + SLOT_SIZE * (slot as usize - 1))
}

/// The slot of a kart, by its race number.
pub fn slot(kart: i32) -> Option<usize> {
    slots().find(|slot| number(*slot) == kart)
}

/// Whether a slot begins at this place.
pub fn is_slot(place: usize) -> bool {
    place
        .checked_sub(SLOTS)
        .is_some_and(|place| place % SLOT_SIZE == 0 && place / SLOT_SIZE < SLOT_COUNT)
}

/// The race number of the kart in a slot, by the slot's place.
pub fn kart_in_slot(index: i32) -> Option<i32> {
    let slot = SLOTS + SLOT_SIZE * usize::try_from(index).ok()?;
    slots().find(|other| *other == slot).map(number)
}

/// Whether a screen is the one of an open replay, which on a server may belong to the chat.
pub fn is_replay(screen: &str) -> bool {
    screen.rsplit('/').next() == Some("replay")
}

/// Whether the open screen was opened from another one. Going back from it would end the game or
/// leave the server otherwise.
pub fn can_go_back() -> bool {
    // SAFETY: static data; the callers have an open screen.
    unsafe {
        let depth = game::read::<i32>(SCREEN_DEPTH);
        depth > 0 && game::read::<i32>(SCREEN_STACK + SCREEN_SIZE * (depth as usize - 1) + 0x20) > 0
    }
}

/// The race numbers of the drivers who are there, sorted.
pub fn connected() -> Vec<i32> {
    if !has_sessions() {
        return vec![];
    }
    let mut numbers: Vec<_> = slots()
        .filter(|slot| is_connected(*slot))
        .map(number)
        .collect();
    numbers.sort_unstable();
    numbers
}

/// The recorder's entry for a kart.
fn recorded(slot: usize) -> Option<usize> {
    // SAFETY: the slots and the recorder's table are static data; the index is checked.
    unsafe {
        usize::try_from(game::read::<i32>(slot + 0x9ED0))
            .ok()
            .filter(|index| *index < SLOT_COUNT)
            .map(|index| RECORDED + RECORDED_SIZE * index)
            .filter(|entry| game::read::<i32>(*entry) != 0)
    }
}

pub fn karts() -> Vec<Kart> {
    let player = if has_sessions() { player_slot() } else { None };
    slots()
        .map(|slot| {
            // SAFETY: the slots and the recorder's table are static data; the index is checked.
            unsafe {
                let recorded = recorded(slot);
                let mut kart = Kart {
                    number: number(slot),
                    is_player: player == Some(slot),
                    is_connected: is_connected(slot),
                    on_track: game::read::<i32>(slot + LIVE_BLOCK + 0x14) != 0,
                    driver: Text::default(),
                    suit_name: text32(slot + 0x10),
                    kart: text32(slot + 0x30),
                    bodywork: text32(slot + 0x50),
                    paint: text32(slot + 0x70),
                    helmet: text32(slot + 0xD4),
                    helmet_paint: text32(slot + 0xF4),
                    suit_paint: text32(slot + 0x114),
                };
                if let Some(recorded) = recorded {
                    kart.driver = text32(recorded + 0x4);
                    // The slots of a replay file have no texts
                    if kart.kart.is_empty() {
                        kart.kart = text32(recorded + 0x24);
                        kart.bodywork = text32(recorded + 0x44);
                        kart.paint = text32(recorded + 0x64);
                        kart.suit_name = text32(recorded + 0x18C);
                    }
                }
                kart
            }
        })
        .collect()
}

/// The state of a vehicle as the game lays it out.
struct Block([u8; LIVE_BLOCK_SIZE]);

impl Block {
    fn bytes(&self, offset: usize) -> [u8; 4] {
        self.0[offset..offset + 4].try_into().unwrap_or_default()
    }

    fn int(&self, offset: usize) -> i32 {
        i32::from_le_bytes(self.bytes(offset))
    }

    fn float(&self, offset: usize) -> f32 {
        f32::from_le_bytes(self.bytes(offset))
    }

    fn vector(&self, offset: usize) -> Vec3 {
        let [x, y, z] = [0, 4, 8].map(|part| self.float(offset + part));
        Vec3::new(x, y, z)
    }

    /// A matrix of three rows, 16 bytes each. Its columns are the axes and the position.
    fn pose(&self, offset: usize) -> Pose {
        let column = |column: usize| {
            let [x, y, z] = [0, 16, 32].map(|row| self.float(offset + row + 4 * column));
            Vec3::new(x, y, z)
        };
        Pose {
            right: column(0),
            up: column(1),
            forward: column(2),
            position: column(3),
        }
    }

    fn wheel(&self, index: usize) -> Wheel {
        let wheel = 0xF4 + 188 * index;
        Wheel {
            on_ground: self.int(wheel) != 0,
            surface: Surface(self.int(wheel + 0x4)),
            wetness: self.float(wheel + 0x8),
            load: self.float(wheel + 0xC),
            contact: self.vector(wheel + 0x10),
            normal: self.vector(wheel + 0x1C),
            pose: self.pose(wheel + 0x28),
            slip_ratio: self.float(wheel + 0x74),
            slip_angle: self.float(wheel + 0x78),
            angular_speed: self.float(wheel + 0x8C),
            radius: self.float(wheel + 0x94),
            wear: [0xAC, 0xB0, 0xB4].map(|zone| self.float(wheel + zone)),
        }
    }

    /// Nothing if the kart isn't on the track.
    fn decode(&self) -> Option<KartState> {
        (self.int(0x14) != 0).then(|| KartState {
            pose: self.pose(0x18),
            velocity: self.vector(0x64),
            speed: self.float(0x70),
            angular_velocity: self.vector(0x74),
            acceleration: self.vector(0x80),
            steering: self.float(0x58),
            throttle: self.float(0x8C),
            brake: self.float(0x90),
            front_brake: self.float(0x94),
            clutch: self.float(0x98),
            rpm: self.float(0xA4) * 60.0,
            gear: self.int(0xB8),
            is_stalled: self.int(0xA8) != 0,
            is_tucked: self.int(0x1364) != 0,
            fuel: self.float(0xC0),
            cylinder_temperature: self.float(0xC4),
            engine_temperature: self.float(0xC8),
            water_temperature: self.float(0xCC),
            engine_damage: self.float(0x148C),
            distance: self.float(0x139C),
            time: self.int(0x13A4),
            wheels: [0, 1, 2, 3].map(|index| self.wheel(index)),
        })
    }
}

/// The race number of the player's kart and the engine's handle for its vehicle.
pub fn player_vehicle() -> Option<(i32, i32)> {
    let slot = player_slot()?;
    // SAFETY: the slots are static data.
    let vehicle = unsafe { game::read::<i32>(slot + 0x4) };
    (vehicle != 0).then(|| (number(slot), vehicle))
}

/// The number of the player's kart in the network.
pub fn player_entity() -> Option<i32> {
    // SAFETY: the slots are static data.
    player_slot().map(|slot| unsafe { game::read(slot + 0x8594) })
}

/// The number of the set of cameras on the player's kart.
pub fn player_cameras() -> Option<i32> {
    // SAFETY: the slots are static data.
    player_slot().map(|slot| unsafe { game::read(slot + 0x8588) })
}

/// The race numbers of the other players' karts, and the engine's handles for their bodies.
pub fn remote_bodies() -> Vec<(i32, i32)> {
    if !has_sessions() {
        return vec![];
    }
    slots()
        // SAFETY: the slots are static data.
        .map(|slot| (number(slot), unsafe { game::read(slot + 0x8598) }))
        .filter(|(_, body)| *body != 0)
        .collect()
}

/// The race numbers of the karts, and the addresses of what the game keeps for their sounds.
pub fn kart_sounds() -> Vec<(i32, usize)> {
    slots()
        .filter(|slot| has_models(*slot))
        .map(|slot| (number(slot), game::base() + slot + 0x5FB8))
        .collect()
}

/// The parts and paints of a kart.
pub fn kart_look(race_number: i32) -> Option<KartLook> {
    if race_number < 0 {
        return karts::look(race_number);
    }
    let slot = slots().find(|slot| number(*slot) == race_number)?;
    // SAFETY: the slots and the recorder's table are static data.
    unsafe {
        // The slots of a replay file have no texts
        if game::read::<u8>(slot + 0x30) == 0 {
            let entry = recorded(slot)?;
            return Some(KartLook {
                kart: text32(entry + 36),
                bodywork: text32(entry + 68),
                paint: text32(entry + 100),
                intake: text32(entry + 136),
                intake_paint: text32(entry + 168),
                helmet: text32(entry + 200),
                helmet_paint: text32(entry + 232),
                suit_paint: text32(entry + 264),
                suit_font: text32(entry + 296),
                dash: text32(entry + 328),
                dash_paint: text32(entry + 360),
                name: text32(entry + 396),
                plate_number: race_number,
                has_colored_plates: game::read::<i32>(entry + 132) != 0,
            });
        }
        Some(KartLook {
            kart: text32(slot + 0x30),
            bodywork: text32(slot + 0x50),
            paint: text32(slot + 0x70),
            intake: text32(slot + 0x94),
            intake_paint: text32(slot + 0xB4),
            helmet: text32(slot + 0xD4),
            helmet_paint: text32(slot + 0xF4),
            suit_paint: text32(slot + 0x114),
            suit_font: text32(slot + 0x134),
            dash: text32(slot + 0x154),
            dash_paint: text32(slot + 0x174),
            name: text32(slot + 0x10),
            plate_number: race_number,
            has_colored_plates: game::read::<i32>(slot + 0x90) != 0,
        })
    }
}

/// The player's kart, read from the vehicle itself: the copy in the slot is up to a frame old.
pub fn player_state() -> Option<KartState> {
    vehicle_state(player_vehicle()?.1)
}

fn vehicle_state(vehicle: i32) -> Option<KartState> {
    let mut block = Block([0; LIVE_BLOCK_SIZE]);
    // SAFETY: the handle belongs to a vehicle as long as its kart is there, and the engine writes
    // a block of this size.
    unsafe { game::engine()(READ_VEHICLE, vehicle, block.0.as_mut_ptr(), OWN_INDEX) };
    block.decode()
}

pub fn kart_state(race_number: i32) -> Option<KartState> {
    if race_number < 0 {
        return vehicle_state(karts::handle(race_number)?);
    }
    let slot = slots().find(|slot| number(*slot) == race_number)?;
    // A replay shows the player's kart as it was, which only the slot has
    if has_sessions()
        && player_slot() == Some(slot)
        && !is_replay(&screen())
        && let Some(state) = player_state()
    {
        return Some(state);
    }
    // SAFETY: the slots are static data.
    Block(unsafe { game::read(slot + LIVE_BLOCK) }).decode()
}

/// Calls one of the game's getters, which answer `0` if there is something to tell and write it
/// through pointers.
macro_rules! getter {
    ($rva:literal, $($argument:expr => $kind:ty),*) => {{
        // SAFETY: the function at this address takes these arguments and only reads the event,
        // which is open. Callers make sure that the session exists.
        unsafe {
            let getter: unsafe extern "C" fn($($kind),*) -> c_int =
                std::mem::transmute(game::base() + $rva);
            getter($($argument),*) == 0
        }
    }};
}

/// The session as the game numbers it.
#[derive(Clone, Copy)]
struct Current {
    session: i32,
    group: i32,
    state: i32,
}

/// The current session, if the event has a record of it: some getters crash without.
fn current() -> Option<Current> {
    if !has_sessions() {
        return None;
    }
    let mut values = [0_i32; 8];
    if !getter!(0x144370, values.as_mut_ptr() => *mut i32) {
        return None;
    }
    let [session, group, _, _, state, ..] = values;
    // SAFETY: the function finds the record of a session in the event, or null.
    let record = unsafe {
        let record: unsafe extern "C" fn(usize, i32, i32) -> *const i32 =
            std::mem::transmute(game::base() + 0x149300);
        record(game::base() + EVENT, session, group)
    };
    // SAFETY: a record starts with whether it is in use.
    (!record.is_null() && unsafe { record.read() } != 0).then_some(Current {
        session,
        group,
        state,
    })
}

fn event_kind() -> EventKind {
    // SAFETY: static data.
    EventKind(unsafe { game::read(EVENT) })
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

/// The game uses one number for the start lights and for the end of a timed session.
fn session_state(kind: SessionKind, state: i32) -> SessionState {
    match SessionState(state) {
        SessionState::LIGHTS if !kind.is_race() => SessionState::OVER,
        state => state,
    }
}

/// What tells one session from another, and how far it is.
pub fn session_step() -> Option<(SessionKind, i32, SessionState)> {
    let now = current()?;
    let kind = session_kind(event_kind(), now.session);
    Some((kind, now.group, session_state(kind, now.state)))
}

pub fn session() -> Option<Session> {
    let now = current()?;
    let (kind, group, state) = session_step()?;
    let mut session = Session {
        event: event_kind(),
        kind,
        group,
        state,
        ..Session::default()
    };
    let _ = getter!(0x1444D0, &mut session.time => *mut i32);
    if !getter!(0x146D90, now.session => i32, now.group => i32, &mut session.minutes => *mut i32) {
        session.minutes = 0;
    }
    if !getter!(0x146E80, now.session => i32, now.group => i32, &mut session.laps => *mut i32) {
        session.laps = 0;
    }
    let mut conditions = 0;
    let _ = getter!(0x1482F0, now.session => i32, now.group => i32, &mut conditions => *mut i32,
        &mut session.air_temperature => *mut f32, &mut session.track_temperature => *mut f32,
        &mut session.wind_speed => *mut f32, &mut session.wind_direction => *mut f32);
    session.conditions = Conditions(conditions);
    Some(session)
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

fn milliseconds(seconds: f32) -> i32 {
    (seconds * 1000.0) as i32
}

fn lap_count(now: Current, number: i32) -> i32 {
    let mut laps = 0;
    let _ = getter!(0x146810, number => i32, now.session => i32, now.group => i32, &mut laps => *mut i32);
    laps
}

fn best_lap(now: Current, number: i32) -> (i32, i32) {
    let mut lap = LapRecord::default();
    let mut lap_number = 0;
    if getter!(0x1450F0, number => i32, now.session => i32, now.group => i32,
        &mut lap => *mut LapRecord, &mut lap_number => *mut i32)
        && lap.time > 0.0
    {
        (milliseconds(lap.time), lap_number)
    } else {
        (0, 0)
    }
}

pub fn standings() -> Vec<Standing> {
    let Some(now) = current() else { return vec![] };
    let is_race = session_kind(event_kind(), now.session).is_race();
    let mut count = 0;
    let _ = getter!(0x1441D0, now.session => i32, now.group => i32, &mut count => *mut i32);
    let mut leader_best = 0;
    let mut standings = vec![];
    for position in 0..count.clamp(0, SLOT_COUNT as i32) {
        let mut number = 0;
        if !getter!(0x1473C0, now.session => i32, now.group => i32, position => i32,
            &mut number => *mut i32)
            || number <= 0
        {
            continue;
        }
        let (best_lap, best_lap_number) = best_lap(now, number);
        let mut standing = Standing {
            number,
            position: position + 1,
            laps: lap_count(now, number),
            best_lap,
            best_lap_number,
            ..Standing::default()
        };
        if position == 0 {
            leader_best = best_lap;
        }
        if is_race {
            let (mut state, mut reason) = (0, 0);
            let _ = getter!(0x141660, number => i32, now.session => i32, now.group => i32,
                &mut state => *mut i32, &mut reason => *mut i32);
            standing.state = DriverState(state);
            let mut penalty = 0.0;
            if getter!(0x141F30, number => i32, now.session => i32, now.group => i32,
                &mut penalty => *mut f32)
            {
                standing.penalty = milliseconds(penalty);
            }
            let (mut gap, mut laps) = (0.0, 0);
            if getter!(0x1458C0, number => i32, now.session => i32, now.group => i32, 0 => i32,
                &mut gap => *mut f32, &mut laps => *mut i32)
            {
                standing.gap = milliseconds(gap);
                standing.gap_laps = laps;
            }
        } else if best_lap > 0 && leader_best > 0 {
            standing.gap = best_lap - leader_best;
        }
        let mut in_pit = 0;
        let _ = getter!(0x148600, number => i32, &mut in_pit => *mut i32);
        standing.in_pit = in_pit != 0;
        standings.push(standing);
    }
    standings
}

pub fn drivers() -> Vec<Driver> {
    if !has_sessions() {
        return vec![];
    }
    let mut count = 0;
    let _ = getter!(0x144140, &mut count => *mut i32);
    (0..count.clamp(0, SLOT_COUNT as i32))
        .filter_map(|index| {
            let mut number = 0;
            let mut texts = [[0_u8; 256]; 4];
            let [name, kart, short, categories] = &mut texts;
            (getter!(0x144180, index => i32, &mut number => *mut i32)
                && getter!(0x144290, number => i32, name.as_mut_ptr() => *mut u8,
                    kart.as_mut_ptr() => *mut u8, short.as_mut_ptr() => *mut u8,
                    categories.as_mut_ptr() => *mut u8))
            .then(|| Driver {
                number,
                name: text(&texts[0]),
                kart: text(&texts[1]),
                kart_short: text(&texts[2]),
                categories: text(&texts[3]),
            })
        })
        .collect()
}

pub fn laps(number: i32) -> Vec<Lap> {
    let Some(now) = current() else { return vec![] };
    // The getters don't check the race number everywhere
    if !drivers().iter().any(|driver| driver.number == number) {
        return vec![];
    }
    (0..lap_count(now, number))
        .filter_map(|index| {
            let mut lap = LapRecord::default();
            let mut best = [0_i32; 5];
            getter!(0x146FA0, number => i32, now.session => i32, now.group => i32, index => i32,
                &mut lap => *mut LapRecord, best.as_mut_ptr() => *mut i32)
            .then(|| Lap {
                number,
                lap: index + 1,
                is_valid: lap.flags & 1 == 0 && lap.time > 0.0,
                time: milliseconds(lap.time),
                splits: lap.splits.map(milliseconds),
                speed: lap.speed,
            })
        })
        .collect()
}

pub fn players() -> Vec<Player> {
    if !has_sessions() {
        return vec![];
    }
    // SAFETY: static data; the slot's index is checked before use.
    let race_number = |slot: i32| match slot {
        1..=50 => number(SLOTS + SLOT_SIZE * (slot as usize - 1)),
        _ => 0,
    };
    let mut players = vec![];
    // SAFETY: static data.
    unsafe {
        if game::read::<i32>(ME) != 0 {
            players.push(Player {
                id: game::read(ME + 0x4),
                name: text32(ME + 0x8),
                is_me: true,
                is_spectator: game::read::<i32>(ME + 0x2C) != 0,
                number: race_number(game::read(ME + 0x30)),
            });
        }
        for index in 0..PLAYER_COUNT {
            let player = PLAYERS + PLAYER_SIZE * index;
            if game::read::<i32>(player) != 0 {
                players.push(Player {
                    id: game::read(player + 0x4),
                    name: text32(player + 0x8),
                    is_me: false,
                    is_spectator: game::read::<i32>(player + 0x2C) != 0,
                    number: race_number(game::read(player + 0x30)),
                });
            }
        }
    }
    players
}

/// The length of the centre line, if a track is loaded.
fn track_length() -> Option<f32> {
    if !is_open() {
        return None;
    }
    let mut length = 0.0_f32;
    // SAFETY: the engine checks whether the world has a track.
    let failed = unsafe { game::engine()(TRACK_LENGTH, WORLD, &raw mut length) };
    (failed == 0 && length > 0.0).then_some(length)
}

pub fn track() -> Option<TrackInfo> {
    let length = track_length()?;
    let [finish, first, second, speed_trap] = if open() == EventKind::REPLAY {
        REPLAY_LINES.get()
    } else {
        // SAFETY: static data.
        [0x394, 0x3B8, 0x3DC, 0x400].map(|line| unsafe { game::read::<f32>(EVENT + line) })
    };
    Some(TrackInfo {
        // SAFETY: static data.
        id: unsafe { text32(TRACK_ID) },
        // SAFETY: as above.
        layout: unsafe { text32(TRACK_LAYOUT) },
        name: TRACK_NAME.get(),
        length,
        finish,
        splits: [first, second],
        speed_trap,
    })
}

pub fn centre_line() -> Vec<Segment> {
    if track_length().is_none() {
        return vec![];
    }
    let mut count = 0_i32;
    let mut segments = std::ptr::null::<[f32; 7]>();
    let mut unused = [0_i32; 5];
    let [left, right, columns, rows, block] = &mut unused;
    // SAFETY: the engine writes through each pointer, and the track is loaded.
    let failed = unsafe {
        game::engine()(
            TRACK_SEGMENTS,
            WORLD,
            0,
            &raw mut count,
            &raw mut segments,
            &raw mut *left,
            &raw mut *right,
            &raw mut *columns,
            &raw mut *rows,
            &raw mut *block,
        )
    };
    if failed != 0 || segments.is_null() || count <= 0 {
        return vec![];
    }
    // SAFETY: the engine gave this many, and they stay as long as the track.
    let segments = unsafe { std::slice::from_raw_parts(segments, count as usize) };
    // Each has the height of its end
    let mut height = segments.last().map_or(0.0, |segment| segment[6]);
    segments
        .iter()
        .map(|[_, length, radius, heading, x, z, end]| Segment {
            length: *length,
            radius: *radius,
            heading: *heading,
            start: Vec3::new(*x, std::mem::replace(&mut height, *end), *z),
        })
        .collect()
}

/// A point as the engine describes it.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    position: Vec3,
    normal: Vec3,
    surface: i32,
    area: i32,
    on_height_map: i32,
    rubber: f32,
    marbles: f32,
    wetness: f32,
    direction: Vec3,
    line: i32,
    along: f32,
    beside: f32,
}

/// The engine makes an index from a number without checking that it is one.
fn is_finite(point: Vec3) -> bool {
    [point.x, point.y, point.z]
        .iter()
        .all(|part| part.is_finite())
}

pub fn ground(below: Vec3) -> Option<Ground> {
    const GROUND: usize = 0x1E54F0;
    type FindGround = unsafe extern "C" fn(usize, f32, f32, f32, i32, *mut Point) -> i32;
    /// Rubber, marbles and wetness too
    const EVERYTHING: i32 = 0;

    track_length().filter(|_| is_finite(below))?;
    let mut point = Point::default();
    // SAFETY: the track is loaded, and the function has this signature. The engine call for it
    // leaves out what is on the ground.
    let failed = unsafe {
        let find: FindGround = std::mem::transmute(game::base() + GROUND);
        let world = game::base() + WORLD_ADDRESS;
        find(world, below.x, below.z, below.y, EVERYTHING, &mut point)
    };
    (failed == 0).then_some(Ground {
        position: point.position,
        normal: point.normal,
        surface: Surface(point.surface),
        rubber: point.rubber,
        marbles: point.marbles,
        wetness: point.wetness,
    })
}

pub fn track_position(point: Vec3) -> Option<TrackPosition> {
    track_length().filter(|_| is_finite(point))?;
    let [x, y, z] = [point.x, point.y, point.z].map(f64::from);
    let mut position = TrackPosition::default();
    // SAFETY: the track is loaded, and the engine writes one number through each pointer.
    let failed = unsafe {
        game::engine()(
            TRACK_PLACE,
            WORLD,
            x,
            z,
            y,
            &raw mut position.along,
            &raw mut position.beside,
        )
    };
    (failed == 0).then_some(position)
}

pub fn track_pose(position: TrackPosition) -> Option<Pose> {
    track_length().filter(|_| position.along.is_finite() && position.beside.is_finite())?;
    let mut point = Point::default();
    // SAFETY: the track is loaded, and the engine writes the first 60 bytes of a point.
    let failed = unsafe {
        game::engine()(
            TRACK_POINT,
            WORLD,
            0,
            f64::from(position.along),
            f64::from(position.beside),
            &raw mut point,
        )
    };
    (failed == 0).then(|| {
        let Vec3 { x, z, .. } = point.direction;
        Pose::upright(point.position, x.atan2(z).to_degrees())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_empty_off_the_track() {
        assert!(Block([0; LIVE_BLOCK_SIZE]).decode().is_none());
    }

    #[test]
    fn decodes_a_block() {
        let mut block = Block([0; LIVE_BLOCK_SIZE]);
        let mut put = |offset: usize, bytes: [u8; 4]| {
            block.0[offset..offset + 4].copy_from_slice(&bytes);
        };
        put(0x14, 1_i32.to_le_bytes());
        // The rows of a kart that faces +x, at (1, 2, 3)
        let rows = [
            [0.0, 0.0, 1.0, 1.0],
            [0.0, 1.0, 0.0, 2.0],
            [-1.0, 0.0, 0.0, 3.0_f32],
        ];
        for (index, value) in rows.iter().flatten().enumerate() {
            put(0x18 + 4 * index, value.to_le_bytes());
        }
        put(0xA4, 100_f32.to_le_bytes());
        put(0xB8, 3_i32.to_le_bytes());
        // The surface under the last wheel
        put(0xF4 + 3 * 188 + 4, 6_i32.to_le_bytes());
        let state = block.decode().unwrap();
        assert_eq!(state.pose.position, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(state.pose.heading(), 90.0);
        assert_eq!((state.rpm, state.gear), (6000.0, 3));
        assert_eq!(state.wheels.map(|wheel| wheel.surface.0), [0, 0, 0, 6]);
    }

    #[test]
    fn sessions_have_one_number_in_all_kinds_of_events() {
        assert_eq!(session_kind(EventKind::RACE, 7), SessionKind::FINAL);
        assert_eq!(session_kind(EventKind::CHALLENGE, 2), SessionKind::FINAL);
        assert_eq!(session_kind(EventKind::TESTING, 1), SessionKind::TESTING);
        assert_eq!(session_kind(EventKind::RACE, 0), SessionKind::WAITING);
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
    fn without_the_game_there_is_nothing() {
        open_event(EventKind::TESTING, b"Essay\0");
        assert_eq!(screen(), "");
        assert!(!is_paused() && !is_alone());
        assert!(karts().is_empty() && players().is_empty() && standings().is_empty());
        assert!(session().is_none() && track().is_none() && kart_state(1).is_none());
        assert!(ground(Vec3::default()).is_none());
    }
}
