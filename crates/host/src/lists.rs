//! The lists of what is installed; see `docs/research/content-files.md`, "Lists in memory".
//! Addresses are RVAs for `release14`.

use crate::game;

/// A list of the game: where its pointer and its count are, and the size of an entry.
pub struct List<const SIZE: usize> {
    pub first: usize,
    pub count: usize,
}

/// The tracks, with each layout as one of its own.
pub const TRACKS: List<1204> = List {
    first: 0x950158,
    count: 0x8F1554,
};

impl<const SIZE: usize> List<SIZE> {
    /// Makes something of each entry. Without the game there are none.
    pub fn decode<T>(&self, decode: impl Fn(&[u8; SIZE]) -> T) -> Vec<T> {
        if !game::is_hooked() {
            return vec![];
        }
        // SAFETY: static data. The game builds the list before its first frame, with this many
        // entries, and changes none of them while this runs.
        unsafe {
            let first = game::read::<*const [u8; SIZE]>(self.first);
            let count = usize::try_from(game::read::<i32>(self.count)).unwrap_or(0);
            if first.is_null() {
                return vec![];
            }
            let entries = std::slice::from_raw_parts(first, count);
            entries.iter().map(decode).collect()
        }
    }
}
