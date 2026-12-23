//! What an event consists of, and what a script can see of its results.

use crate::data::codes;
use crate::{EventKind, Offence, SetupItem, Text};

codes! {
    /// How the races of an event start.
    StartKind {
        /// As the category of the karts says, or standing if that says nothing.
        BY_CATEGORY = 0,
        /// From the grid.
        STANDING = 1,
        /// Behind the leader, from the last lap before the race.
        ROLLING = 2,
    }
}

/// What players may not do on the server. The players' own games keep to it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// Only the view from the seat, `force_cockpit` in the server's settings.
    pub cockpit_only: bool,
    /// No driving aids, `no_aids`.
    pub no_aids: bool,
    /// No tucking in on the straight, `no_tucking`.
    pub no_tucking: bool,
    /// Worn tyres can't be exchanged for fresh ones, `limited_tyre_sets`.
    pub limited_tyre_sets: bool,
}

/// What the event consists of; see [`Context::event_settings`](super::Context::event_settings). A
/// testing day has no lengths and no start.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EventSettings {
    /// The event's name.
    pub name: Text<300>,
    /// Its kind.
    pub kind: EventKind,
    /// Has only a qualifying and a final, `quick_race` in the server's settings.
    pub is_quick_race: bool,
    /// Length of the practice in minutes. Here and below, `0` stands for a session that the event
    /// doesn't have.
    pub practice: i32,
    /// Length of the qualifying in minutes.
    pub qualifying: i32,
    /// Length of the warmup in minutes.
    pub warmup: i32,
    /// Length of the prefinal in laps.
    pub prefinal: i32,
    /// Length of the final in laps, also if the server's settings give it as a share of the usual
    /// distance.
    pub race: i32,
    /// A lap to warm up comes before each race.
    pub has_warmup_lap: bool,
    /// How the races start, [`STANDING`](StartKind::STANDING) or [`ROLLING`](StartKind::ROLLING).
    pub start: StartKind,
    /// What players may not do.
    pub rules: Rules,
}

/// A penalty that a driver has got in a race.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Penalty {
    /// What for.
    pub offence: Offence,
    /// In which lap, from 1.
    pub lap: i32,
    /// Added to the race time, in milliseconds; `0` if the driver was put to the last place instead.
    pub time: i32,
}

/// The setup of a driver's kart; see [`Context::setup`](super::Context::setup).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KartSetup {
    /// For each item its index, at the place that is the item's number
    pub(crate) choices: [i32; Self::ITEMS],
}

impl KartSetup {
    /// How many items a setup has.
    pub const ITEMS: usize = 51;

    /// For the server hook: the choices, each at the place that is the number of its item.
    #[doc(hidden)]
    pub fn new(choices: [i32; Self::ITEMS]) -> Self {
        Self { choices }
    }

    /// The index of what is chosen for an item, from `0`: the same that
    /// [`SetupChoices::index`](crate::SetupChoices::index) has in the player's game. What it stands
    /// for depends on the kart, which only the player's game knows: a script there can ask for it
    /// with [`Context::setup_choice`](crate::Context::setup_choice).
    ///
    /// It comes from the player's game, so it can be forged and be any number.
    pub fn index(&self, item: SetupItem) -> Option<i32> {
        let place = usize::try_from(item.0).ok()?;
        self.choices.get(place).copied()
    }
}

impl Default for KartSetup {
    fn default() -> Self {
        Self {
            choices: [0; Self::ITEMS],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setup_has_an_index_for_each_item_and_none_for_others() {
        let mut choices = [0; KartSetup::ITEMS];
        choices[26] = 1;
        choices[49] = 7;
        let setup = KartSetup::new(choices);
        assert_eq!(setup.index(SetupItem::TYRE_TYPE), Some(1));
        assert_eq!(setup.index(SetupItem::RADIATOR_COVER), Some(7));
        for item in SetupItem::ALL {
            assert!(setup.index(*item).is_some(), "{item:?}");
        }
        assert_eq!(setup.index(SetupItem(-1)), None);
        assert_eq!(setup.index(SetupItem(51)), None);
    }
}
