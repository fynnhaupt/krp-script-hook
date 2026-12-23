//! What the player has chosen in the game's options.

use crate::Context;
use crate::data::{Text, codes};

codes! {
    /// The units in which the player wants to read values. The interface always has metric ones.
    Units {
        /// km/h, kPa, °C, millimetres, litres, kilograms.
        METRIC = 0,
        /// mph, psi, °F, inches, gallons, pounds.
        US = 1,
        /// mph, psi and bhp, the rest metric.
        UK = 2,
    }
}

/// The driving aids that the player has switched on. An event can
/// [forbid](crate::Rules::no_aids) them, and a script can [hold](Context::hold_aid) them: neither
/// changes what is here.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Aids {
    /// [`Aid::AUTO_SHIFT`](crate::Aid::AUTO_SHIFT)
    pub auto_shift: bool,
    /// [`Aid::BRAKE_HELP`](crate::Aid::BRAKE_HELP)
    pub brake_help: bool,
    /// [`Aid::TRACTION_HELP`](crate::Aid::TRACTION_HELP)
    pub traction_help: bool,
    /// [`Aid::SHIFT_HELP`](crate::Aid::SHIFT_HELP)
    pub shift_help: bool,
    /// [`Aid::AUTO_CLUTCH`](crate::Aid::AUTO_CLUTCH)
    pub auto_clutch: bool,
    /// [`Aid::AUTO_IDLE`](crate::Aid::AUTO_IDLE)
    pub auto_idle: bool,
    /// [`Aid::AUTO_TYRE_CHANGE`](crate::Aid::AUTO_TYRE_CHANGE)
    pub auto_tyre_change: bool,
    /// Brakes a kart that stands on a slope before the start.
    pub auto_brake: bool,
    /// Shows the [racing line](Context::racing_line).
    pub racing_line: bool,
}

/// The volumes that the player has set, from 0 to 1.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Volumes {
    /// Everything.
    pub master: f32,
    /// The user interface.
    pub ui: f32,
    /// The music in the menus.
    pub music: f32,
    /// The brakes.
    pub brakes: f32,
    /// The wind.
    pub aero: f32,
    /// The karts of others.
    pub other_karts: f32,
}

/// What the player has chosen in the game's options; see [`Context::settings`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Settings {
    /// The units in which the player wants to read values.
    pub units: Units,
    /// The game's name of its language, such as `english`.
    pub language: Text<100>,
    /// The race number that the player wants. A server may give another one.
    pub race_number: i32,
    /// The driving aids.
    pub aids: Aids,
    /// The volumes.
    pub volumes: Volumes,
}

/// # The player's settings
impl Context {
    /// What the player has chosen in the game's options, also in the menus. The player can change
    /// it at any time.
    pub fn settings(&self) -> Settings {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.settings)(self.script, out) })
            .unwrap_or_default()
    }
}
