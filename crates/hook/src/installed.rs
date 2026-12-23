//! The karts, tracks, gear and paints that the game has found. The lists are from
//! `docs/research/content-files.md`, "Lists in memory"; addresses are RVAs for `release14`.

use krp_script_hook_host::bytes::{float, int, text};
use krp_script_hook_sdk::{
    InstalledBodywork, InstalledHelmet, InstalledKart, InstalledPaint, InstalledTrack, PaintKind,
    Text,
};

use crate::game;

/// A list of the game: where its pointer and its count are, and the size of an entry.
struct List<const SIZE: usize> {
    first: usize,
    count: usize,
}

const KARTS: List<7508> = List {
    first: 0x6F7B98,
    count: 0x8F6468,
};
const BODYWORKS: List<756> = List {
    first: 0x8F1580,
    count: 0x8E8B80,
};
const HELMETS: List<612> = List {
    first: 0x8E8B90,
    count: 0x8E8B8C,
};
const TRACKS: List<1204> = List {
    first: 0x950158,
    count: 0x8F1554,
};
/// Those of karts and bodyworks together
const KART_PAINTS: List<396> = List {
    first: 0x8F1578,
    count: 0x950148,
};
const HELMET_PAINTS: List<396> = List {
    first: 0x951078,
    count: 0x8F6874,
};
const SUIT_PAINTS: List<396> = List {
    first: 0x8E8BB8,
    count: 0x6F7B88,
};

impl<const SIZE: usize> List<SIZE> {
    fn entries(&self) -> &'static [[u8; SIZE]] {
        if !game::is_hooked() {
            return &[];
        }
        // SAFETY: static data. The game builds the list before its first frame.
        let (first, count) = unsafe {
            let first = game::read::<*const [u8; SIZE]>(self.first);
            (first, game::read::<i32>(self.count))
        };
        match usize::try_from(count) {
            // SAFETY: the list has this many entries, and nothing changes them while a script
            // asks.
            Ok(count) if !first.is_null() => unsafe { std::slice::from_raw_parts(first, count) },
            _ => &[],
        }
    }

    fn decode<T>(&self, decode: impl Fn(&[u8; SIZE]) -> T) -> Vec<T> {
        self.entries().iter().map(decode).collect()
    }
}

/// The folder of a mod; empty for what comes with the game.
fn is_mod(entry: &[u8], folder: usize) -> bool {
    entry[folder] != 0
}

fn kart(entry: &[u8; 7508]) -> InstalledKart {
    let mut categories = [Text::default(); 3];
    let count = int(entry, 0x20).clamp(0, 3) as usize;
    for (index, category) in categories[..count].iter_mut().enumerate() {
        *category = text(&entry[0x24 + 32 * index..][..32]);
    }
    InstalledKart {
        id: text(&entry[..32]),
        name: text(&entry[0x88..0xC8]),
        short_name: text(&entry[0xC8..0xE8]),
        categories,
        bodywork: text(&entry[0x374..0x3D8]),
        driver: text(&entry[0x43C..0x4A0]),
        is_mod: is_mod(entry, 0x59C),
    }
}

pub fn karts() -> Vec<InstalledKart> {
    KARTS.decode(kart)
}

fn track(entry: &[u8; 1204]) -> InstalledTrack {
    InstalledTrack {
        id: text(&entry[..32]),
        layout: text(&entry[816..848]),
        name: text(&entry[32..96]),
        short_name: text(&entry[96..128]),
        location: text(&entry[752..816]),
        length: float(entry, 160),
        is_mod: is_mod(entry, 880),
    }
}

pub fn tracks() -> Vec<InstalledTrack> {
    TRACKS.decode(track)
}

fn bodywork(entry: &[u8; 756]) -> InstalledBodywork {
    InstalledBodywork {
        id: text(&entry[..32]),
        name: text(&entry[232..296]),
        kind: text(&entry[32..132]),
        is_mod: is_mod(entry, 356),
    }
}

pub fn bodyworks() -> Vec<InstalledBodywork> {
    BODYWORKS.decode(bodywork)
}

fn helmet(entry: &[u8; 612]) -> InstalledHelmet {
    InstalledHelmet {
        id: text(&entry[..32]),
        name: text(&entry[132..196]),
        driver: text(&entry[32..132]),
        is_mod: is_mod(entry, 232),
    }
}

pub fn helmets() -> Vec<InstalledHelmet> {
    HELMETS.decode(helmet)
}

/// A paint, whose kind has a list of owners.
fn paint(entry: &[u8; 396], kind: PaintKind, owners: &[Text<32>]) -> InstalledPaint {
    let owner = usize::try_from(int(entry, 0x0)).ok();
    InstalledPaint {
        kind,
        owner: owner
            .and_then(|index| owners.get(index))
            .copied()
            .unwrap_or_default(),
        id: text(&entry[0x4..0x24]),
        name: text(&entry[0x24..0x64]),
        is_mod: is_mod(entry, 0x88),
    }
}

pub fn paints() -> Vec<InstalledPaint> {
    let karts = KARTS.decode(|entry| text(&entry[..32]));
    let bodyworks = BODYWORKS.decode(|entry| text(&entry[..32]));
    let helmets = HELMETS.decode(|entry| text(&entry[..32]));
    let mut paints = KART_PAINTS.decode(|entry| {
        if entry[0x4] == b'*' {
            paint(entry, PaintKind::BODYWORK, &bodyworks)
        } else {
            paint(entry, PaintKind::KART, &karts)
        }
    });
    paints.extend(HELMET_PAINTS.decode(|entry| paint(entry, PaintKind::HELMET, &helmets)));
    paints.extend(SUIT_PAINTS.decode(|entry| paint(entry, PaintKind::SUIT, &[])));
    paints
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(entry: &mut [u8], offset: usize, text: &str) {
        entry[offset..offset + text.len()].copy_from_slice(text.as_bytes());
    }

    #[test]
    fn a_kart_has_only_the_categories_it_counts() {
        let mut entry = [0; 7508];
        entry[0x20] = 2;
        for (offset, text) in [
            (0x0, "my_kart"),
            (0x24, "KF1"),
            (0x44, "Mine"),
            (0x64, "old"),
            (0x59C, "mods"),
        ] {
            put(&mut entry, offset, text);
        }
        let kart = kart(&entry);
        assert!(kart.id == "my_kart" && kart.is_mod);
        assert_eq!(kart.categories, ["KF1", "Mine", ""].map(Text::from));
    }

    #[test]
    fn a_paint_names_its_owner_if_it_has_one() {
        let mut entry = [0; 396];
        entry[0] = 1;
        put(&mut entry, 0x4, "red");
        let owners = ["first", "second"].map(Text::from);
        let helmet = paint(&entry, PaintKind::HELMET, &owners);
        assert!(helmet.owner == "second" && helmet.id == "red" && !helmet.is_mod);
        assert!(paint(&entry, PaintKind::SUIT, &[]).owner.is_empty());
    }

    #[test]
    fn without_the_game_nothing_is_installed() {
        assert!(karts().is_empty() && tracks().is_empty() && paints().is_empty());
        assert!(bodyworks().is_empty() && helmets().is_empty());
    }
}
