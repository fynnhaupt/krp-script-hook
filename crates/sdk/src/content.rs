//! The karts, tracks, gear and paints that are installed: the game's own and mods.

use crate::Context;
use crate::data::{Text, codes};

/// A kart that is installed.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InstalledKart {
    /// Its id, the name of its folder, as in [`KartLook::kart`](crate::KartLook::kart).
    pub id: Text<32>,
    /// Its name for players.
    pub name: Text<64>,
    /// A shorter name.
    pub short_name: Text<32>,
    /// The categories it belongs to. The unused ones are empty.
    pub categories: [Text<32>; 3],
    /// The type of the [bodyworks](InstalledBodywork::kind) that fit it.
    pub bodywork: Text<100>,
    /// The type of the [helmets](InstalledHelmet::driver) of its driver, such as `senior`.
    pub driver: Text<100>,
    /// It doesn't come with the game.
    pub is_mod: bool,
}

/// A track that is installed. Each layout is one of its own.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InstalledTrack {
    /// Its id, the name of its folder, as in [`TrackInfo::id`](crate::TrackInfo::id).
    pub id: Text<32>,
    /// The layout, empty if the track has only one.
    pub layout: Text<32>,
    /// Its name for players.
    pub name: Text<64>,
    /// A shorter name.
    pub short_name: Text<32>,
    /// Where it is.
    pub location: Text<64>,
    /// The length of a lap in metres, as its maker has given it.
    pub length: f32,
    /// It doesn't come with the game.
    pub is_mod: bool,
}

/// A bodywork that is installed.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InstalledBodywork {
    /// Its id, the name of its folder, as in [`KartLook::bodywork`](crate::KartLook::bodywork).
    pub id: Text<32>,
    /// Its name for players.
    pub name: Text<64>,
    /// Its type. It fits the karts with [the same one](InstalledKart::bodywork).
    pub kind: Text<100>,
    /// It doesn't come with the game.
    pub is_mod: bool,
}

/// A helmet that is installed.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InstalledHelmet {
    /// Its id, the name of its folder, as in [`KartLook::helmet`](crate::KartLook::helmet).
    pub id: Text<32>,
    /// Its name for players.
    pub name: Text<64>,
    /// The type of driver it is for. It fits the karts with [the same one](InstalledKart::driver).
    pub driver: Text<100>,
    /// It doesn't come with the game.
    pub is_mod: bool,
}

codes! {
    /// What a paint is for.
    PaintKind {
        /// A kart: [`KartLook::paint`](crate::KartLook::paint).
        KART = 0,
        /// A bodywork, whatever kart it is on: also [`KartLook::paint`](crate::KartLook::paint).
        BODYWORK = 1,
        /// A helmet: [`KartLook::helmet_paint`](crate::KartLook::helmet_paint).
        HELMET = 2,
        /// The driver's suit: [`KartLook::suit_paint`](crate::KartLook::suit_paint).
        SUIT = 3,
    }
}

/// A paint that is installed.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InstalledPaint {
    /// What it is for.
    pub kind: PaintKind,
    /// The id of the kart, bodywork or helmet it is for. Empty for a suit, as all drivers can wear
    /// it.
    pub owner: Text<32>,
    /// Its id as [`KartLook`](crate::KartLook) has it: the name of its file, with a `*` in front if
    /// it is for a bodywork.
    pub id: Text<32>,
    /// Its name for players.
    pub name: Text<64>,
    /// It doesn't come with the game.
    pub is_mod: bool,
}

/// # Installed content
///
/// What the game has found when it started, in its own order. Also in the menus.
impl Context {
    /// The karts.
    pub fn installed_karts(&self) -> Vec<InstalledKart> {
        self.list(self.api.installed_karts)
    }

    /// The tracks.
    pub fn installed_tracks(&self) -> Vec<InstalledTrack> {
        self.list(self.api.installed_tracks)
    }

    /// The bodyworks.
    pub fn installed_bodyworks(&self) -> Vec<InstalledBodywork> {
        self.list(self.api.installed_bodyworks)
    }

    /// The helmets.
    pub fn installed_helmets(&self) -> Vec<InstalledHelmet> {
        self.list(self.api.installed_helmets)
    }

    /// The paints of karts, bodyworks, helmets and suits. The game knows a suit only by its paint.
    pub fn installed_paints(&self) -> Vec<InstalledPaint> {
        self.list(self.api.installed_paints)
    }
}
