//! Reads the state of the game for the scripts. Addresses are RVAs for `release14`, from
//! `docs/research/game-state.md`, `sessions.md`, `result-exports.md` and `track-files.md`.
//!
//! Everything here runs on the main thread. Without the game, or outside an event, the answers
//! are empty.

use std::cell::Cell;
use std::ffi::{CStr, c_char, c_int};

use krp_script_hook_host::bytes::text;
use krp_script_hook_host::kart::{BLOCK_SIZE, Block, TYRES_SIZE, Tyres};
use krp_script_hook_host::results::{self, Current};
use krp_script_hook_host::track::World;
use krp_script_hook_sdk::{
    BodyworkPart, Driver, EventKind, Ground, Kart, KartLook, KartState, Lap, Player, Pose, Segment,
    Session, SessionKind, SessionState, Standing, Text, TrackInfo, TrackPosition, Vec3,
};

use crate::{game, karts};

const SCREEN_NAMES: usize = 0x3E98E0;
const SCREEN_STACK: usize = 0x66E300;
/// In the stack: the size of an entry.
const SCREEN_SIZE: usize = 596;
const SCREEN_DEPTH: usize = 0x5722D8;
const PAUSED: usize = 0x663BDC;
const SERVER_STATE: usize = 0x9954A4;
const MAXIMUM_CLIENTS: usize = 0x9A22A0;
const CLIENT_STATE: usize = 0xE07124;
/// How the game reaches the server that it is connected to. Set when it starts to connect.
const ADDRESS_FAMILY: usize = 0xE06E40;

const SLOTS: usize = 0x6F8540;
const SLOT_SIZE: usize = 0x9ED8;
const SLOT_COUNT: usize = 50;
const LOCAL_SLOT: usize = 0x67AD10;
/// In a slot: the copy of the vehicle's state that the game keeps for each kart.
const LIVE_BLOCK: usize = 0x85A4;
/// In a slot: the handle of the kart's description.
const DESCRIPTION: usize = 0x9EBC;
/// The recorder's table of drivers, the only place with the names of a replay's karts.
const RECORDED: usize = 0x606568;
const RECORDED_SIZE: usize = 452;

const PLAYERS: usize = 0x672CA0;
const PLAYER_SIZE: usize = 64;
const PLAYER_COUNT: usize = 100;
/// The player at this computer.
const ME: usize = 0x67ACE0;

pub const TRACK_ID: usize = 0x67B900;
pub const TRACK_LAYOUT: usize = 0x67B920;
const READ_VEHICLE: c_int = 512;
const READ_TYRES: c_int = 491;
const CURRENT_SET: c_int = 0;
/// The game uses 0 to 2, and reading resets the averages that belong to them.
const OWN_INDEX: c_int = 3;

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

/// The event that the game has opened, as it told its plugins.
pub fn opened() -> EventKind {
    OPEN.get()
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
    // The game is hooked if it has sessions
    has_sessions() && serves_one_player()
}

/// Whether a server for a single player runs in this game. Only for the hooked game.
fn serves_one_player() -> bool {
    // SAFETY: static data.
    unsafe { game::read::<i32>(SERVER_STATE) != 0 && game::read::<i32>(MAXIMUM_CLIENTS) == 1 }
}

/// What the game is connected to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    /// To nothing: in the menus, or in the replay of a file.
    None,
    /// To its own server, which takes a single player.
    Alone,
    /// It asks a server to let the player in.
    Joining,
    /// The server has let the player in or starts its event again, and the game loads.
    Loading,
    /// The player is in the session.
    Joined,
    /// The connection has ended, but the player still is in the pit or on the track.
    Lost,
}

/// Where others can play counts as somebody's server also if it runs in this game.
pub fn connection() -> Connection {
    const IN_THIS_GAME: i32 = 21;
    if !game::is_hooked() {
        return Connection::None;
    }
    // SAFETY: static data.
    let read = |place| unsafe { game::read::<i32>(place) };
    let client = read(CLIENT_STATE);
    if client < 2 {
        return if has_sessions() {
            Connection::Lost
        } else {
            Connection::None
        };
    }
    // The family and the maximum of clients keep their values when the server ends
    if read(ADDRESS_FAMILY) == IN_THIS_GAME && serves_one_player() {
        return Connection::Alone;
    }
    match client {
        2 | 3 => Connection::Joining,
        7 => Connection::Joined,
        _ => Connection::Loading,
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

/// # Safety
/// The place must be that of a slot.
unsafe fn is_on_track(slot: usize) -> bool {
    // SAFETY: guaranteed by the caller; the slots are static data.
    unsafe { game::read::<i32>(slot + LIVE_BLOCK + 0x14) != 0 }
}

/// Whether the driver of this slot has left the running session. The game keeps the slot for its
/// recording.
pub fn has_left(slot: usize) -> bool {
    has_sessions() && !is_connected(slot)
}

/// Whether a kart is in the event and its driver hasn't left.
pub fn is_there(kart: i32) -> bool {
    slot(kart).is_some_and(|slot| !has_left(slot))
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

/// Whether a screen is the one on which the player drives.
pub fn is_track(screen: &str) -> bool {
    matches!(screen.rsplit('/').next(), Some("mtrack" | "mtrackm"))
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
                    on_track: is_on_track(slot),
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

/// The race number of the player's kart and the engine's handle for its vehicle.
pub fn player_vehicle() -> Option<(i32, i32)> {
    let slot = player_slot()?;
    // SAFETY: the slots are static data.
    let vehicle = unsafe { game::read::<i32>(slot + 0x4) };
    (vehicle != 0).then(|| (number(slot), vehicle))
}

pub fn is_player_on_track() -> bool {
    // SAFETY: the slots are static data.
    player_slot().is_some_and(|slot| unsafe { is_on_track(slot) })
}

/// The number of the player's kart in the network.
pub fn player_entity() -> Option<i32> {
    // SAFETY: the slots are static data.
    player_slot().map(|slot| unsafe { game::read(slot + 0x8594) })
}

/// The race number of the player's kart.
pub fn player_number() -> Option<i32> {
    player_slot().map(number)
}

/// The number of the set of cameras on a kart.
pub fn cameras(kart: i32) -> Option<i32> {
    slots()
        .find(|slot| number(*slot) == kart && has_models(*slot) && !has_left(*slot))
        // SAFETY: the slots are static data.
        .map(|slot| unsafe { game::read(slot + 0x8588) })
}

/// The block that the game has posed a kart's models with for the current picture.
pub fn drawn(kart: i32) -> Option<Block> {
    if kart < 0 {
        return karts::drawn(kart);
    }
    // A driver who left can have had the same number
    slots()
        .find(|slot| number(*slot) == kart && has_models(*slot) && !has_left(*slot))
        .map(slot_block)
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

/// The block of a vehicle that is simulated here.
fn vehicle_block(vehicle: i32) -> Block {
    let mut block = Block([0; BLOCK_SIZE]);
    // SAFETY: the handle belongs to a vehicle as long as its kart is there, and the engine writes
    // a block of this size.
    unsafe { game::engine()(READ_VEHICLE, vehicle, block.0.as_mut_ptr(), OWN_INDEX) };
    block
}

fn vehicle_state(vehicle: i32) -> Option<KartState> {
    let mut state = vehicle_block(vehicle).decode()?;
    let mut tyres = Tyres([0; TYRES_SIZE]);
    // SAFETY: as above, for the set of tyres that is on the kart.
    unsafe { game::engine()(READ_TYRES, vehicle, tyres.0.as_mut_ptr(), CURRENT_SET) };
    tyres.add_to(&mut state.wheels);
    Some(state)
}

/// Where the state of a kart is best read.
enum Source {
    /// From the vehicle that is simulated here
    Vehicle(i32),
    Slot(usize),
}

fn source(race_number: i32) -> Option<Source> {
    if race_number < 0 {
        return karts::handle(race_number).map(Source::Vehicle);
    }
    let slot = slot(race_number)?;
    // A replay shows the player's kart as it was, which only the slot has
    if has_sessions()
        && player_slot() == Some(slot)
        && !is_replay(&screen())
        && let Some((_, vehicle)) = player_vehicle()
    {
        return Some(Source::Vehicle(vehicle));
    }
    Some(Source::Slot(slot))
}

fn slot_block(slot: usize) -> Block {
    // SAFETY: the slots are static data.
    Block(unsafe { game::read(slot + LIVE_BLOCK) })
}

pub fn kart_state(race_number: i32) -> Option<KartState> {
    match source(race_number)? {
        // The slot may have the last state of a kart that has just left the track
        Source::Vehicle(vehicle) => {
            vehicle_state(vehicle).or_else(|| slot_block(slot(race_number)?).decode())
        }
        Source::Slot(slot) => slot_block(slot).decode(),
    }
}

/// The parts of a kart that can be damaged; nothing if it isn't on the track.
pub fn bodywork_parts(race_number: i32) -> Option<Vec<BodyworkPart>> {
    match source(race_number)? {
        Source::Vehicle(vehicle) => vehicle_block(vehicle),
        Source::Slot(slot) => slot_block(slot),
    }
    .parts()
}

/// The engine's handle for the description of a kart in a slot, which the game has as long as the
/// kart's models.
pub fn description(race_number: i32) -> Option<i32> {
    let slot = slot(race_number).filter(|slot| has_models(*slot))?;
    // SAFETY: the slots are static data.
    Some(unsafe { game::read(slot + DESCRIPTION) })
}

/// The current session, if the event has filled a record of it.
pub fn current() -> Option<Current> {
    if !has_sessions() {
        return None;
    }
    // SAFETY: an event with sessions is open, so the game is hooked.
    unsafe { results::CLIENT.current() }.filter(|now| now.is_in_use)
}

/// What tells one session from another, and how far it is.
pub fn session_step() -> Option<(SessionKind, i32, SessionState)> {
    current().map(Current::step)
}

pub fn session() -> Option<Session> {
    current().map(Current::read)
}

pub fn standings() -> Vec<Standing> {
    current().map(Current::standings).unwrap_or_default()
}

pub fn drivers() -> Vec<Driver> {
    if !has_sessions() {
        return vec![];
    }
    type Count = unsafe extern "C" fn(*mut i32) -> c_int;
    type Number = unsafe extern "C" fn(i32, *mut i32) -> c_int;
    type Texts = unsafe extern "C" fn(i32, *mut u8, *mut u8, *mut u8, *mut u8) -> c_int;
    // SAFETY: the functions at these addresses have these signatures, answer `0` if there is
    // something to tell, and only read the event, which is open. The texts are shorter than this.
    unsafe {
        let count_drivers: Count = std::mem::transmute(game::base() + 0x144140);
        let driver_number: Number = std::mem::transmute(game::base() + 0x144180);
        let driver_texts: Texts = std::mem::transmute(game::base() + 0x144290);
        let mut count = 0;
        count_drivers(&mut count);
        (0..count.clamp(0, SLOT_COUNT as i32))
            .filter_map(|index| {
                let mut number = 0;
                let mut texts = [[0_u8; 256]; 4];
                let [name, kart, short, categories] =
                    texts.each_mut().map(|text| text.as_mut_ptr());
                (driver_number(index, &mut number) == 0
                    && driver_texts(number, name, kart, short, categories) == 0)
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
}

pub fn laps(number: i32) -> Vec<Lap> {
    let Some(now) = current() else { return vec![] };
    // The getters don't check the race number everywhere
    if !drivers().iter().any(|driver| driver.number == number) {
        return vec![];
    }
    now.laps(number)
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

pub fn track() -> Option<TrackInfo> {
    let length = world()?.length()?;
    let [finish, first, second, speed_trap] = if open() == EventKind::REPLAY {
        REPLAY_LINES.get()
    } else {
        // SAFETY: static data.
        [0x394, 0x3B8, 0x3DC, 0x400]
            .map(|line| unsafe { game::read::<f32>(results::CLIENT.event + line) })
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

/// The world with the track of the open event.
fn world() -> Option<World> {
    // SAFETY: an event is open, so the game is hooked. This runs on the main thread.
    is_open().then(|| unsafe { World::client() })
}

pub fn centre_line() -> Vec<Segment> {
    world().map(World::centre_line).unwrap_or_default()
}

pub fn is_in_pit_lane(point: Vec3) -> bool {
    world().is_some_and(|world| world.is_in_pit_lane(point))
}

pub fn ground(below: Vec3) -> Option<Ground> {
    world()?.ground(below)
}

pub fn track_position(point: Vec3) -> Option<TrackPosition> {
    world()?.position(point)
}

pub fn track_pose(position: TrackPosition) -> Option<Pose> {
    world()?.pose(position)
}

#[cfg(test)]
mod tests {
    use super::*;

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
