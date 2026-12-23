//! What karts touch, what a crash breaks, and what a kart is built for.

use crate::context::fill;
use crate::{Context, HitKind, Pose, Text, Vec3};

/// A kart touches something.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contact {
    /// The kart's race number.
    pub number: i32,
    /// What it touches: [`WALL`](HitKind::WALL), [`OBJECT`](HitKind::OBJECT) or
    /// [`KART`](HitKind::KART).
    pub kind: HitKind,
    /// Which one: the number of the other kart, or the place of the object in the track's list,
    /// from 0. `0` for a wall.
    pub other: i32,
    /// Where they touch.
    pub point: Vec3,
    /// The direction in which the kart is pushed away.
    pub normal: Vec3,
    /// How fast they moved towards each other along `normal`, in metres per second. Negative while
    /// they part.
    pub closing_speed: f32,
}

/// A part of a kart's bodywork that can be damaged.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyworkPart {
    /// Its name in the bodywork's files, such as `fbumper`, `nassau`, `sidepodleft` or `rbumper`.
    pub name: Text<96>,
    /// How badly it is damaged: from 0 up to at most 3.
    pub damage: i32,
    /// It has come off the kart.
    pub came_off: bool,
    /// Where it is: on the kart, or where it flies or lies after it came off.
    pub pose: Pose,
}

/// What a kart is built for, whatever its setup. Engine speeds are in revolutions per minute.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KartInfo {
    /// It has an electric motor.
    pub is_electric: bool,
    /// It has a clutch, which can also work on its own.
    pub has_clutch: bool,
    /// How many gears it has, `0` without a gearbox.
    pub gears: i32,
    /// The engine speed at idle.
    pub idle_rpm: f32,
    /// The engine speed at which the driver should shift.
    pub shift_rpm: f32,
    /// The highest engine speed.
    pub max_rpm: f32,
    /// The engine speed at which the rev limiter cuts in, `0` without one.
    pub limiter_rpm: f32,
    /// The engine temperature with the most power, in °C.
    pub best_temperature: f32,
    /// Below the first and above the second the dash warns, in °C.
    pub alarm_temperatures: [f32; 2],
    /// How much fuel fits into the tank, in litres. `0` for an electric kart.
    pub tank: f32,
}

/// A point of an engine's torque curve.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TorquePoint {
    /// Engine speed in revolutions per minute.
    pub rpm: f32,
    /// Torque at full throttle, in Nm.
    pub torque: f32,
}

/// # Contacts, parts and data of karts
impl Context {
    /// What a kart touches right now, by its race number. A wall, an object or another kart comes
    /// several times if several parts of the kart touch it, such as the body and a wheel.
    ///
    /// A part that has come off no longer belongs to the kart. The ground and cones don't count,
    /// nor do the [solid boxes](Self::create_solid_box) of scripts: the game doesn't keep contacts
    /// with them. It keeps at most 20 contacts of all karts together. Empty while the player
    /// watches a replay.
    ///
    /// **Karts of other players** are where the network says, so what they touch here can differ
    /// from what happens in their own game. Between two of them the game notes only when they first
    /// hit and how fast: `point` is then the middle between the two, `closing_speed` stays that of
    /// the hit, and the contact ends one second after they last touched.
    pub fn contacts(&self, number: i32) -> Vec<Contact> {
        // SAFETY: on the main thread, with room for as many as it says.
        fill(|out, room| unsafe { (self.api.contacts)(self.script, number, out, room) })
    }

    /// The parts of a kart's bodywork that can be damaged, by its race number. Empty if the kart
    /// isn't on the track.
    pub fn bodywork_parts(&self, number: i32) -> Vec<BodyworkPart> {
        // SAFETY: as above.
        fill(|out, room| unsafe { (self.api.bodywork_parts)(self.script, number, out, room) })
    }

    /// What a kart is built for, by its race number. A spawned kart has the limiter that a
    /// [script sets](Self::set_kart_value).
    pub fn kart_info(&self, number: i32) -> Option<KartInfo> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.kart_info)(self.script, number, out) })
    }

    /// The torque of a kart's engine over its speed, by the kart's race number, the lowest speed
    /// first. A spawned kart has it with the power that a [script sets](Self::set_kart_value).
    pub fn torque_curve(&self, number: i32) -> Vec<TorquePoint> {
        // SAFETY: on the main thread, with room for as many as it says.
        fill(|out, room| unsafe { (self.api.torque_curve)(self.script, number, out, room) })
    }
}
