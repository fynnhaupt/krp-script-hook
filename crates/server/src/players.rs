//! The players. The server has an entry for each, which it fills when the player connects and
//! keeps when the player leaves; see `docs/research/server-scripting.md`.

use std::cell::RefCell;
use std::collections::BTreeMap;

use krp_script_hook_host::bytes::{float, int, pose, text, vector};
use krp_script_hook_host::game;
use krp_script_hook_host::kart::{BLOCK_SIZE, Block};
use krp_script_hook_host::places::Stall;
use krp_script_hook_sdk::server::{Event, Kart, KartSetup, Player, PlayerId};
use krp_script_hook_sdk::{KartState, Text, Vec3};

use crate::bans;
use crate::sessions;

const ENTRIES: usize = 0x4104C0;
const ENTRY_SIZE: usize = 13_872;
const ENTRY_COUNT: usize = 100;
/// In an entry: the state of the kart, from what the player's game sends
const STATE: usize = 0x210;
pub const GUID_SIZE: usize = 9;

/// The connections: whom the server sends what
const CLIENTS: usize = 0x9A26A0;
const CLIENT_SIZE: usize = 4568;
const CLIENT_COUNT: usize = 0x9A22A0;
/// In a connection: the network address
const ADDRESS: usize = 0x8;
/// The level of the player's rights: 0, or 2 for an admin. The game knows a level 1 too, but gives it
/// to nobody
const LEVEL: usize = 0x4C;
/// Whether the player may vote in the game's own poll, and the vote
const MAY_VOTE: usize = 0x10E4;
const VOTE: usize = 0x10E8;
const NO: i32 = 1;
const YES: i32 = 2;
/// The state of the delivery of client messages that must arrive
const DELIVERY: usize = 0x10F0;
pub const ADDRESS_SIZE: usize = 40;
/// The state of a connection in the session; before it the player is still loading
const IN_SESSION: i32 = 4;

/// Where the game's pit screen looks from, seen from the middle of the player's own stall: ahead
/// and to the left, in metres. It is the same on every track.
const PIT_VIEW: (f32, f32) = (4.5, -1.2);
/// Karts differ a bit in where their wheels are
const PIT_VIEW_TOLERANCE: f32 = 1.5;

/// Engine call: removes a client, and bans it if wanted
const REMOVE: i32 = 808;
/// Engine call: whether a player is away
const IS_AWAY: i32 = 801;

thread_local! {
    /// Who has finished loading, as last seen: whom the scripts know
    static JOINED: RefCell<BTreeMap<PlayerId, Player>> = RefCell::default();
    /// Who loads the event again after a restart, as last seen: the game has cleared the entry, but
    /// already takes orders and polls
    static RETURNING: RefCell<BTreeMap<PlayerId, Player>> = RefCell::default();
}

/// A connection as it lies in the server's memory.
struct Client<'a>(&'a [u8]);

impl Client<'_> {
    fn id(&self) -> PlayerId {
        PlayerId(int(self.0, 0x0))
    }

    fn state(&self) -> i32 {
        int(self.0, 0x30)
    }

    /// Where the player looks from. The client sends it all the time, but only the pit screen,
    /// the track and the live replay change it.
    fn camera(&self) -> Vec3 {
        vector(self.0, 0xB2C)
    }

    /// Whether the player may be in the live replay, which no field tells.
    fn may_watch(&self, player: &Player, stall: Option<&Stall>) -> bool {
        if self.state() != IN_SESSION || player.on_track {
            return false;
        }
        // The pit screen of a spectator shows the same as the replay does while nobody drives
        if player.is_spectator {
            return true;
        }
        stall.is_none_or(|stall| {
            let (ahead, side) = stall.seen_from(self.camera());
            (ahead - PIT_VIEW.0).hypot(side - PIT_VIEW.1) > PIT_VIEW_TOLERANCE
        })
    }
}

/// The addresses of the connections.
fn client_places() -> impl Iterator<Item = usize> {
    let count = if game::is_hooked() {
        // SAFETY: static data.
        unsafe { game::read::<i32>(CLIENT_COUNT) }.max(0) as usize
    } else {
        0
    };
    (0..count).map(|index| game::base() + CLIENTS + CLIENT_SIZE * index)
}

fn clients() -> impl Iterator<Item = Client<'static>> {
    client_places().map(|place| {
        // SAFETY: static data, with as many as the number says, which changes only while the game
        // runs and not while a script or the hook does.
        Client(unsafe { std::slice::from_raw_parts(place as *const u8, CLIENT_SIZE) })
    })
}

/// An entry as it lies in the server's memory.
struct Entry<'a>(&'a [u8]);

impl Entry<'_> {
    /// The other fields stay as they were when the player leaves.
    fn is_connected(&self) -> bool {
        int(self.0, 0x0) != 0 && int(self.0, 0x4) == 0
    }

    fn player(&self) -> Player {
        let is_spectator = int(self.0, 0xC) != 0;
        // For a spectator the game leaves it as whoever had this entry before
        let on_track = !is_spectator && int(self.0, 0x3114) != 0;
        Player {
            id: PlayerId(int(self.0, 0x1BC)),
            name: text(&self.0[0x10..0x50]),
            guid: guid(&self.0[0x1C0..0x1C0 + GUID_SIZE]),
            number: int(self.0, 0x208),
            is_spectator,
            on_track,
            may_watch: false,
        }
    }

    /// The kart's setup, which the game copies here when it comes. The notes behind it stay there.
    fn setup(&self) -> KartSetup {
        KartSetup::new(std::array::from_fn(|item| int(self.0, 0x1864 + 4 * item)))
    }

    /// None while the server doesn't know where it is, such as right after driving out.
    fn kart(&self) -> Option<Kart> {
        let is_known = int(self.0, 0x224) != 0;
        let player = self.player();
        (is_known && player.on_track).then(|| Kart {
            number: player.number,
            pose: pose(self.0, 0x228),
            velocity: vector(self.0, 0x274),
            speed: float(self.0, 0x280),
        })
    }

    /// None in the same cases as for [`kart`](Self::kart).
    fn state(&self) -> Option<KartState> {
        let block = self.0[STATE..STATE + BLOCK_SIZE].try_into().ok()?;
        self.player().on_track.then(|| Block(block).decode())?
    }
}

/// The text that the game makes of a GUID, without the zeros at its end.
pub fn guid(bytes: &[u8]) -> Text<32> {
    let text: String = bytes
        .iter()
        .rev()
        .skip_while(|byte| **byte == 0)
        .map(|byte| format!("{byte:02X}"))
        .collect();
    Text::from(text.as_str())
}

/// The entries of those who are connected, also of those who still load.
fn entries() -> impl Iterator<Item = Entry<'static>> {
    let count = if game::is_hooked() { ENTRY_COUNT } else { 0 };
    (0..count)
        .map(|index| {
            let place = game::base() + ENTRIES + ENTRY_SIZE * index;
            // SAFETY: static data, which changes only while the game runs and not while a script
            // or the hook does.
            Entry(unsafe { std::slice::from_raw_parts(place as *const u8, ENTRY_SIZE) })
        })
        .filter(Entry::is_connected)
}

/// Those who are connected, also those who still load.
fn connected() -> impl Iterator<Item = Player> {
    entries().map(|entry| {
        let player = entry.player();
        let client = clients().find(|client| client.id() == player.id && client.state() != 0);
        let may_watch = client.is_some_and(|client| {
            client.may_watch(&player, sessions::stall(player.number).as_ref())
        });
        Player {
            may_watch,
            ..player
        }
    })
}

/// The player with this number, also one who still loads.
pub fn find(id: PlayerId) -> Option<Player> {
    connected().find(|player| player.id == id)
}

/// As [`find`], and also one who loads the event again after a restart.
pub fn find_returning(id: PlayerId) -> Option<Player> {
    find(id).or_else(|| RETURNING.with_borrow(|returning| returning.get(&id).copied()))
}

/// Somebody who is on the track, if anybody is.
pub fn on_track() -> Option<Player> {
    entries()
        .map(|entry| entry.player())
        .find(|player| player.on_track)
}

/// The network address of a client as the game keeps it. Zeros until he has been let in.
pub fn address(id: PlayerId) -> Option<[u8; ADDRESS_SIZE]> {
    client(id)?.0[ADDRESS..ADDRESS + ADDRESS_SIZE]
        .try_into()
        .ok()
}

fn client(id: PlayerId) -> Option<Client<'static>> {
    clients().find(|client| client.id() == id && client.state() != 0)
}

/// The level of a player's rights.
pub fn level(id: PlayerId) -> i32 {
    client(id).map_or(0, |client| int(client.0, LEVEL))
}

/// Changes the level on the server alone. Returns the state of the delivery to this player.
pub fn set_level(id: PlayerId, level: i32) -> Option<*mut u8> {
    // Both have the same order
    let (place, _) = client_places()
        .zip(clients())
        .find(|(_, client)| client.id() == id && client.state() != 0)?;
    let place = place as *mut u8;
    // SAFETY: static data that can be written, in the record of a player who is there. No slice of it
    // is in use, and this is the main thread.
    unsafe {
        place.add(LEVEL).cast::<i32>().write_unaligned(level);
        Some(place.add(DELIVERY))
    }
}

/// The votes in the game's own poll as the engine counts them: for it and against it.
pub fn votes() -> (u32, u32) {
    count_votes(clients())
}

fn count_votes<'a>(clients: impl Iterator<Item = Client<'a>>) -> (u32, u32) {
    clients
        .filter(|client| client.state() == IN_SESSION && int(client.0, MAY_VOTE) != 0)
        .fold((0, 0), |(yes, no), client| match int(client.0, VOTE) {
            YES => (yes + 1, no),
            NO => (yes, no + 1),
            _ => (yes, no),
        })
}

/// Whom the scripts know, as they are now.
pub fn all() -> Vec<Player> {
    JOINED.with_borrow(|joined| {
        connected()
            .filter(|player| joined.contains_key(&player.id))
            .collect()
    })
}

/// The driver whose kart has this number in the network, and its setup.
pub fn setup_of(entity: i32) -> Option<(Player, KartSetup)> {
    entries()
        .filter(|entry| int(entry.0, 0x204) == entity)
        .map(|entry| (entry.player(), entry.setup()))
        .find(|(player, _)| !player.is_spectator)
}

pub fn karts() -> Vec<Kart> {
    entries().filter_map(|entry| entry.kart()).collect()
}

pub fn kart_state(number: i32) -> Option<KartState> {
    entries()
        .filter(|entry| entry.player().number == number)
        .find_map(|entry| entry.state())
}

/// Notes that a player has finished loading, and is in the pit.
pub fn join(id: PlayerId) -> Option<Player> {
    let player = in_pit(find(id)?);
    JOINED.with_borrow_mut(|joined| joined.insert(id, player));
    RETURNING.with_borrow_mut(|returning| returning.remove(&id));
    Some(player)
}

/// Notes that a spectator whom the scripts know drives from now on.
pub fn become_driver(id: PlayerId) -> Option<Player> {
    is_joined(id).then(|| join(id)).flatten()
}

fn in_pit(player: Player) -> Player {
    Player {
        on_track: false,
        ..player
    }
}

/// What has changed since the last time about who is on the track. The game tells it nowhere.
pub fn moves() -> Vec<Event> {
    JOINED.with_borrow_mut(|joined| {
        connected()
            .filter_map(|player| {
                let known = joined.get_mut(&player.id)?;
                // Until the scripts are told that a spectator drives
                if known.is_spectator {
                    return None;
                }
                let before = std::mem::replace(known, player);
                moved(&before, player)
            })
            .collect()
    })
}

fn moved(before: &Player, now: Player) -> Option<Event> {
    match (before.on_track, now.on_track) {
        (false, true) => Some(Event::DroveOut(now)),
        (true, false) => Some(Event::WentToPit(now)),
        _ => None,
    }
}

/// Somebody who isn't there any more.
#[derive(Clone, Copy)]
pub struct Gone {
    /// As last seen
    pub player: Player,
    /// If the scripts believe that the kart is on the track: what ends that
    pub went_to_pit: Option<Event>,
}

/// Forgets a player whom the scripts know. Must come before the game clears the entry.
pub fn leave(id: PlayerId) -> Option<Gone> {
    RETURNING.with_borrow_mut(|returning| returning.remove(&id));
    let before = JOINED.with_borrow_mut(|joined| joined.remove(&id))?;
    let player = in_pit(find(id).unwrap_or(before));
    Some(Gone {
        player,
        went_to_pit: moved(&before, player),
    })
}

/// Forgets all, as their connections stay and they load the event again; as for [`leave`].
pub fn leave_all() -> Vec<Gone> {
    let ids: Vec<_> = JOINED.with_borrow(|joined| joined.keys().copied().collect());
    let gone: Vec<_> = ids.into_iter().filter_map(leave).collect();
    RETURNING.with_borrow_mut(|returning| {
        returning.extend(gone.iter().map(|gone| (gone.player.id, gone.player)));
    });
    gone
}

/// Whether the scripts know a player with this number.
pub fn is_joined(id: PlayerId) -> bool {
    JOINED.with_borrow(|joined| joined.contains_key(&id))
}

/// The player with this number, if the scripts know one.
pub fn joined(id: PlayerId) -> Option<Player> {
    all().into_iter().find(|player| player.id == id)
}

pub fn check_joined(id: PlayerId) -> Result<(), String> {
    match joined(id) {
        Some(_) => Ok(()),
        None => Err(format!("no player with the number {} is here", id.0)),
    }
}

pub fn kick(id: PlayerId) -> Result<(), String> {
    check_joined(id)?;
    remove(id, false)
}

pub fn ban(id: PlayerId) -> Result<(), String> {
    let Some(player) = joined(id) else {
        return check_joined(id);
    };
    remove(id, true)?;
    bans::add(player.guid);
    Ok(())
}

fn remove(id: PlayerId, bans: bool) -> Result<(), String> {
    // SAFETY: a player is there only in a hooked game.
    if unsafe { game::engine()(REMOVE, id.0, i32::from(bans)) } != 0 {
        return Err("the game didn't remove this player".into());
    }
    Ok(())
}

pub fn is_away(id: PlayerId) -> bool {
    let mut is_away = 0_i32;
    // SAFETY: a player is there only in a hooked game, and the answer has a place.
    joined(id).is_some()
        && unsafe { game::engine()(IS_AWAY, id.0, &raw mut is_away) } == 0
        && is_away != 0
}

/// Fails while a restart would crash somebody's game, also that of somebody whom the scripts don't
/// know: on the track and in the live replay.
pub fn check_restart() -> Result<(), String> {
    refuse_restart(&connected().collect::<Vec<_>>())
}

fn refuse_restart(players: &[Player]) -> Result<(), String> {
    let reasons: Vec<_> = players
        .iter()
        .filter_map(|player| {
            let name = &player.name;
            if player.on_track {
                Some(format!("{name} (#{}) is on the track", player.number))
            } else if player.may_watch && player.is_spectator {
                Some(format!("{name} is a spectator and may be watching live"))
            } else if player.may_watch {
                Some(format!("{name} (#{}) may be watching live", player.number))
            } else {
                None
            }
        })
        .collect();
    if reasons.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{}: a restart would crash the game there",
        reasons.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A driver on the track.
    fn entry() -> Vec<u8> {
        let mut entry = vec![0; ENTRY_SIZE];
        let mut put = |offset: usize, bytes: &[u8]| {
            entry[offset..offset + bytes.len()].copy_from_slice(bytes);
        };
        let mut number = |offset: usize, value: i32| put(offset, &value.to_le_bytes());
        number(0x0, 1);
        number(0x1BC, 11);
        number(0x208, 7);
        number(0x224, 1);
        number(0x3114, 1);
        // The position is the last column of a matrix by rows
        for (offset, value) in [(0x234, 1.0_f32), (0x244, 2.0), (0x254, 3.0), (0x280, 14.5)] {
            number(offset, value.to_bits() as i32);
        }
        put(0x10, b"Max\0rest");
        put(0x1C0, &[0x0F, 0xA1, 0, 0x02, 0, 0, 0, 0, 0]);
        entry
    }

    fn with(changes: &[(usize, i32)]) -> Vec<u8> {
        let mut entry = entry();
        for (offset, value) in changes {
            entry[*offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        entry
    }

    #[test]
    fn decodes_a_driver_on_the_track() {
        let entry = entry();
        let entry = Entry(&entry);
        assert!(entry.is_connected());
        let player = entry.player();
        assert_eq!((player.id, player.number), (PlayerId(11), 7));
        assert_eq!((&*player.name, &*player.guid), ("Max", "0200A10F"));
        assert!(player.on_track && !player.is_spectator);
        let kart = entry.kart().unwrap();
        assert_eq!((kart.number, kart.speed), (7, 14.5));
        assert_eq!(kart.pose.position.z, 3.0);
        let state = entry.state().unwrap();
        assert_eq!((state.pose, state.speed), (kart.pose, kart.speed));
    }

    #[test]
    fn who_has_left_is_not_connected_although_still_on_the_track() {
        for state in [1, 2] {
            assert!(!Entry(&with(&[(0x4, state)])).is_connected());
        }
        assert!(!Entry(&with(&[(0x0, 0)])).is_connected());
    }

    #[test]
    fn only_who_drives_has_a_kart() {
        assert!(Entry(&with(&[(0x3114, 0)])).kart().is_none());
        assert!(Entry(&with(&[(0x3114, 0)])).state().is_none());
        // Without a place yet, but the restart must know
        let unknown = with(&[(0x224, 0)]);
        assert!(Entry(&unknown).kart().is_none() && Entry(&unknown).state().is_none());
        assert!(Entry(&unknown).player().on_track);
        let spectator = with(&[(0xC, 1), (0x208, 0)]);
        assert!(Entry(&spectator).player().is_spectator);
        assert!(Entry(&spectator).kart().is_none());
        // Left there by the driver who had the entry before
        assert!(!Entry(&spectator).player().on_track);
    }

    #[test]
    fn driving_out_and_coming_back_are_told_once_each() {
        let driving = Entry(&entry()).player();
        let parked = in_pit(driving);
        assert!(matches!(moved(&parked, driving), Some(Event::DroveOut(max)) if max == driving));
        assert!(matches!(moved(&driving, parked), Some(Event::WentToPit(max)) if max == parked));
        assert!(moved(&driving, driving).is_none() && moved(&parked, parked).is_none());
    }

    #[test]
    fn a_restart_is_refused_with_the_names_of_who_would_crash() {
        let max = Entry(&entry()).player();
        let in_pit = Player {
            on_track: false,
            ..max
        };
        assert!(refuse_restart(&[]).is_ok() && refuse_restart(&[in_pit]).is_ok());
        let watching = Player {
            may_watch: true,
            ..in_pit
        };
        let spectator = Player {
            is_spectator: true,
            ..watching
        };
        assert_eq!(
            refuse_restart(&[max, in_pit, watching, spectator]).unwrap_err(),
            "Max (#7) is on the track, Max (#7) may be watching live, Max is a spectator and may \
             be watching live: a restart would crash the game there"
        );
    }

    /// A stall from the runtime check, on `genk`: turned by about 41°.
    fn stall() -> Stall {
        Stall {
            middle: Vec3::new(-174.679, 0.03, 45.013),
            ahead: Vec3::new(0.657, 0.0, 0.754),
        }
    }

    fn client(state: i32, camera: [f32; 3]) -> Vec<u8> {
        let mut client = vec![0; CLIENT_SIZE];
        client[0x30..0x34].copy_from_slice(&state.to_le_bytes());
        for (index, value) in camera.iter().enumerate() {
            let offset = 0xB2C + 4 * index;
            client[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        client
    }

    #[test]
    fn only_votes_of_who_is_there_and_may_vote_count() {
        let voter = |state, may_vote: i32, vote: i32| {
            let mut client = client(state, [0.0; 3]);
            client[MAY_VOTE..MAY_VOTE + 4].copy_from_slice(&may_vote.to_le_bytes());
            client[VOTE..VOTE + 4].copy_from_slice(&vote.to_le_bytes());
            client
        };
        let voters = [
            voter(IN_SESSION, 1, YES),
            voter(IN_SESSION, 1, YES),
            voter(IN_SESSION, 1, NO),
            voter(IN_SESSION, 1, 0),
            voter(IN_SESSION, 0, YES),
            voter(3, 1, YES),
        ];
        let clients = voters.iter().map(|client| Client(client));
        assert_eq!(count_votes(clients), (2, 1));
    }

    #[test]
    fn who_looks_from_elsewhere_than_the_pit_screen_may_watch() {
        let driver = Player {
            on_track: false,
            ..Entry(&entry()).player()
        };
        let may_watch = |state, camera, player: &Player| {
            Client(&client(state, camera)).may_watch(player, Some(&stall()))
        };
        let pit = [-172.634, 1.428, 49.203];
        let trackside = [104.25, 4.29, -129.93];
        assert!(!may_watch(IN_SESSION, pit, &driver));
        assert!(may_watch(IN_SESSION, trackside, &driver));
        // Not known yet, right after joining
        assert!(may_watch(IN_SESSION, [0.0; 3], &driver));
        // Still loading, and on the track, which counts by itself
        assert!(!may_watch(3, [0.0; 3], &driver));
        let driving = Player {
            on_track: true,
            ..driver
        };
        assert!(!may_watch(IN_SESSION, trackside, &driving));
        let spectator = Player {
            is_spectator: true,
            ..driver
        };
        assert!(may_watch(IN_SESSION, pit, &spectator));
        assert!(Client(&client(IN_SESSION, pit)).may_watch(&driver, None));
    }
}
