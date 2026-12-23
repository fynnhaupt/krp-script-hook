//! What the race control and the server tell the driver, and the ways between track and pit.

use crate::data::{Checkpoint, Pose, Text, TrackPosition, codes};
use crate::{Context, Result};

/// The flags that a driver is shown; see [`Context::flags`]. The blue flag
/// isn't told.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    /// A kart is slower than 10 m/s on the track, at most 200 m ahead. In a race only after its
    /// first 10 seconds.
    pub yellow: bool,
    /// Such a kart is at most 150 m behind, and none ahead. Also in the first 20 seconds of a
    /// warm-up lap.
    pub green: bool,
    /// The last lap is about to start or has just started.
    pub white: bool,
    /// The session is over for the driver, or will be at the finish line.
    pub chequered: bool,
}

/// The lights that start a race; see [`Context::start_lights`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartLights {
    /// How many red lights are on, from 0 to 4. All 4 are on before a warm-up lap too.
    pub red: i32,
    /// The race has been started, in its first 20 seconds.
    pub is_green: bool,
}

codes! {
    /// The light at the exit of the pit.
    PitLight {
        /// No session runs, or the race is over.
        OFF = 0,
        /// Nobody may drive out.
        RED = 1,
        /// The track is open.
        GREEN = 2,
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

/// What an event asks of the players; see [`Context::rules`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EventRules {
    /// What players may not do.
    pub rules: Rules,
    /// Every kart has the setup of the event.
    pub has_fixed_setup: bool,
    /// The fuel can be changed in spite of the fixed setup. Here and below, it says nothing
    /// without a fixed setup.
    pub can_change_fuel: bool,
    /// The tyres can be changed in spite of the fixed setup.
    pub can_change_tyres: bool,
    /// The final ratio can be changed in spite of the fixed setup.
    pub can_change_final_ratio: bool,
    /// The categories of karts that may take part, with `/` between them. All karts may if both
    /// this and `karts` are empty.
    pub categories: Text<100>,
    /// The ids of karts that may take part besides, with `/` between them.
    pub karts: Text<100>,
}

/// # Race control
impl Context {
    /// The flags that a driver is shown, by race number. None in the pit.
    ///
    /// White and chequered show only near the finish line, from 200 m before to 100 m after it.
    pub fn flags(&self, number: i32) -> Flags {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.flags)(self.script, number, out) })
            .unwrap_or_default()
    }

    /// The lights that start a race. All are off outside a race.
    pub fn start_lights(&self) -> StartLights {
        // SAFETY: as above.
        self.ask(|out| unsafe { (self.api.start_lights)(self.script, out) })
            .unwrap_or_default()
    }

    /// The light at the exit of the pit.
    pub fn pit_light(&self) -> PitLight {
        // SAFETY: as above.
        self.ask(|out| unsafe { (self.api.pit_light)(self.script, out) })
            .unwrap_or_default()
    }

    /// How long a driver has been driving the current lap, in milliseconds, by race number.
    ///
    /// In a race the first lap begins with the start. Otherwise there is none before the driver has
    /// crossed the finish line for the first time, nor after a visit to the pit until the next
    /// crossing, nor while no lap counts, such as after the end of a session.
    pub fn lap_time(&self, number: i32) -> Option<i32> {
        // SAFETY: as above.
        self.ask(|out| unsafe { (self.api.lap_time)(self.script, number, out) })
    }

    /// Whether a driver has finished the session, by race number.
    pub fn has_finished(&self, number: i32) -> bool {
        // SAFETY: on the main thread.
        unsafe { (self.api.has_finished)(self.script, number) }
    }

    /// What the running event asks of the players.
    pub fn rules(&self) -> Option<EventRules> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.rules)(self.script, out) })
    }
}

/// # Places on the track
impl Context {
    /// The fastest way around the track, as its maker has recorded it and the game shows with the
    /// driving aid for it. In driving direction, with a point every 4 m on the tracks of
    /// the game. Empty if the track has none.
    pub fn racing_line(&self) -> Vec<TrackPosition> {
        self.list(self.api.racing_line)
    }

    /// The middle of each pit stall, facing as its kart does. The game puts a kart ahead of the
    /// middle, with its front wheels at the front end of the stall.
    pub fn pit_stalls(&self) -> Vec<Pose> {
        self.list(self.api.pit_stalls)
    }

    /// The lines that a kart must cross on every lap. Only while the player
    /// [is alone](Self::is_alone): other servers don't send them.
    pub fn checkpoints(&self) -> Vec<Checkpoint> {
        self.list(self.api.checkpoints)
    }
}

/// # Between track and pit
///
/// Both change the screen at the end of the frame, and work only in a test session while the player
/// [is alone](Self::is_alone) and the game isn't paused.
impl Context {
    /// Drives out of the pit, as the button there does.
    pub fn drive_out(&mut self) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.drive_out)(self.script) })
    }

    /// Takes the player's kart from the track into the pit.
    pub fn go_to_pit(&mut self) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.go_to_pit)(self.script) })
    }
}
