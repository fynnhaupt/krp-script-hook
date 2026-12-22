//! The players. The server has an entry for each, which it fills when the player connects and
//! keeps when the player leaves; see `docs/research/server-scripting.md`.

use std::cell::RefCell;
use std::collections::BTreeMap;

use krp_script_hook_host::bytes::{float, int, pose, text, vector};
use krp_script_hook_host::game;
use krp_script_hook_sdk::Text;
use krp_script_hook_sdk::server::{Kart, Player, PlayerId};

const ENTRIES: usize = 0x4104C0;
const ENTRY_SIZE: usize = 13_872;
const ENTRY_COUNT: usize = 100;
pub const GUID_SIZE: usize = 9;

/// Engine call: removes a client, and bans it if wanted
const REMOVE: i32 = 808;

thread_local! {
    /// Who has finished loading, as last seen: whom the scripts know
    static JOINED: RefCell<BTreeMap<PlayerId, Player>> = RefCell::default();
}

/// An entry as it lies in the server's memory.
struct Entry<'a>(&'a [u8]);

impl Entry<'_> {
    /// The other fields stay as they were when the player leaves.
    fn is_connected(&self) -> bool {
        int(self.0, 0x0) != 0 && int(self.0, 0x4) == 0
    }

    fn player(&self) -> Player {
        let on_track = int(self.0, 0x3114) != 0;
        Player {
            id: PlayerId(int(self.0, 0x1BC)),
            name: text(&self.0[0x10..0x50]),
            guid: guid(&self.0[0x1C0..0x1C0 + GUID_SIZE]),
            number: int(self.0, 0x208),
            is_spectator: int(self.0, 0xC) != 0,
            on_track,
        }
    }

    /// None while the server doesn't know where it is, such as right after driving out.
    fn kart(&self) -> Option<Kart> {
        let is_known = int(self.0, 0x224) != 0;
        let player = self.player();
        (is_known && player.on_track && !player.is_spectator).then(|| Kart {
            number: player.number,
            pose: pose(self.0, 0x228),
            velocity: vector(self.0, 0x274),
            speed: float(self.0, 0x280),
        })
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
fn connected() -> impl Iterator<Item = Entry<'static>> {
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

fn find(id: PlayerId) -> Option<Player> {
    connected()
        .map(|entry| entry.player())
        .find(|player| player.id == id)
}

/// Whom the scripts know, as they are now.
pub fn all() -> Vec<Player> {
    JOINED.with_borrow(|joined| {
        connected()
            .map(|entry| entry.player())
            .filter(|player| joined.contains_key(&player.id))
            .collect()
    })
}

pub fn karts() -> Vec<Kart> {
    connected().filter_map(|entry| entry.kart()).collect()
}

/// Notes that a player has finished loading.
pub fn join(id: PlayerId) -> Option<Player> {
    let player = find(id)?;
    JOINED.with_borrow_mut(|joined| joined.insert(id, player));
    Some(player)
}

/// Forgets a player whom the scripts know. Must come before the game clears the entry.
pub fn leave(id: PlayerId) -> Option<Player> {
    let before = JOINED.with_borrow_mut(|joined| joined.remove(&id))?;
    Some(find(id).unwrap_or(before))
}

/// Forgets all; as for [`leave`].
pub fn leave_all() -> Vec<Player> {
    let ids: Vec<_> = JOINED.with_borrow(|joined| joined.keys().copied().collect());
    ids.into_iter().filter_map(leave).collect()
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
    // SAFETY: a player is there only in a hooked game.
    if unsafe { game::engine()(REMOVE, id.0, 0) } != 0 {
        return Err("the game didn't remove this player".into());
    }
    Ok(())
}

/// Fails while anybody has a kart on the track, also somebody whom the scripts don't know.
pub fn check_track_is_empty() -> Result<(), String> {
    let drivers = connected()
        .map(|entry| entry.player())
        .filter(|player| player.on_track);
    refuse_on_track(&drivers.collect::<Vec<_>>())
}

fn refuse_on_track(drivers: &[Player]) -> Result<(), String> {
    if drivers.is_empty() {
        return Ok(());
    }
    let names: Vec<_> = drivers
        .iter()
        .map(|player| format!("{} (#{})", player.name, player.number))
        .collect();
    let are = if names.len() == 1 { "is" } else { "are" };
    Err(format!(
        "{} {are} on the track, and a restart would crash the game there",
        names.join(", ")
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
        // Without a place yet, but the restart must know
        let unknown = with(&[(0x224, 0)]);
        assert!(Entry(&unknown).kart().is_none() && Entry(&unknown).player().on_track);
        let spectator = with(&[(0xC, 1), (0x208, 0)]);
        assert!(Entry(&spectator).player().is_spectator);
        assert!(Entry(&spectator).kart().is_none());
    }

    #[test]
    fn a_restart_is_refused_with_the_names_of_who_drives() {
        assert!(refuse_on_track(&[]).is_ok());
        let max = Entry(&entry()).player();
        let error = refuse_on_track(&[max]).unwrap_err();
        assert!(error.starts_with("Max (#7) is on the track"), "{error}");
        let error = refuse_on_track(&[max, max]).unwrap_err();
        assert!(error.starts_with("Max (#7), Max (#7) are on"), "{error}");
    }
}
