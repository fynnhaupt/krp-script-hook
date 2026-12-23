//! Changing the player's kart and the world it drives in.

use crate::context::{Context, fill};
use crate::data::codes;
use crate::{Control, Error, Pose, Result, Vec3};

codes! {
    /// A driving aid. The player chooses them in the game's settings.
    Aid {
        /// Shifts by itself.
        AUTO_SHIFT = 0,
        /// Keeps the wheels from locking.
        BRAKE_HELP = 1,
        /// Keeps the rear wheels from spinning.
        TRACTION_HELP = 2,
        /// Handles throttle and clutch while shifting.
        SHIFT_HELP = 3,
        /// Handles the clutch when the engine is slow.
        AUTO_CLUTCH = 4,
        /// Keeps the engine running without throttle.
        AUTO_IDLE = 5,
        /// Fresh tyres when the kart leaves the pit.
        AUTO_TYRE_CHANGE = 6,
    }
}

codes! {
    /// Something about a kart that a script can change.
    ///
    /// The first group is the kart's **state**: [`Context::set_kart_value`] sets it once, and the
    /// simulation goes on from there. The second group is **held**: it stays as set until the
    /// script calls [`Context::release_kart_value`] or stops, and then goes back.
    KartValue {
        /// Fuel in litres, at most what fits into the tank. An engine that ran dry doesn't start
        /// again by itself: set its [`RPM`](Self::RPM) too.
        FUEL = 0,
        /// Engine speed in revolutions per minute. Below the speed where it stalls the engine
        /// dies, and above it a dead one runs again.
        RPM = 1,
        /// The gear, `0` for neutral. Only for karts with a gearbox. The driving aids shift on.
        GEAR = 2,
        /// Engine temperature in °C. The three temperatures pull each other.
        ENGINE_TEMPERATURE = 3,
        /// Water temperature in °C.
        WATER_TEMPERATURE = 4,
        /// Cylinder temperature in °C.
        CYLINDER_TEMPERATURE = 5,
        /// Engine damage in percent. `100` breaks the engine; less repairs a broken one, which then
        /// needs an [`RPM`](Self::RPM) to run.
        ENGINE_DAMAGE = 6,
        /// Brake bias from 0 to 1, for karts that have one. The setup's value comes back when the
        /// kart is next placed.
        BRAKE_BIAS = 7,
        /// How far the radiator is covered, from 0 to 1, within the kart's limits. The setup's
        /// value comes back when the kart is next placed.
        RADIATOR_COVER = 8,
        /// Pressure of the cold tyre in kPa, front left.
        PRESSURE_FRONT_LEFT = 10,
        /// Pressure of the cold tyre in kPa, front right.
        PRESSURE_FRONT_RIGHT = 11,
        /// Pressure of the cold tyre in kPa, rear left.
        PRESSURE_REAR_LEFT = 12,
        /// Pressure of the cold tyre in kPa, rear right.
        PRESSURE_REAR_RIGHT = 13,
        /// Temperature of the tread in °C, front left.
        TYRE_TEMPERATURE_FRONT_LEFT = 14,
        /// Temperature of the tread in °C, front right.
        TYRE_TEMPERATURE_FRONT_RIGHT = 15,
        /// Temperature of the tread in °C, rear left.
        TYRE_TEMPERATURE_REAR_LEFT = 16,
        /// Temperature of the tread in °C, rear right.
        TYRE_TEMPERATURE_REAR_RIGHT = 17,
        /// Wear of the tread from 0 (new) to 1, front left.
        TYRE_WEAR_FRONT_LEFT = 18,
        /// Wear of the tread from 0 (new) to 1, front right.
        TYRE_WEAR_FRONT_RIGHT = 19,
        /// Wear of the tread from 0 (new) to 1, rear left.
        TYRE_WEAR_REAR_LEFT = 20,
        /// Wear of the tread from 0 (new) to 1, rear right.
        TYRE_WEAR_REAR_RIGHT = 21,

        /// Held: the drag coefficient, about 0.8.
        DRAG = 100,
        /// Held: the lift coefficient. Less than zero presses the kart down.
        LIFT = 101,
        /// Held: the engine's torque as a multiple of its own, so `1` changes nothing.
        POWER = 102,
        /// Held: the engine speed in revolutions per minute where the limiter cuts in.
        REV_LIMIT = 103,
        /// Held: the grip of the front tyres on every ground, as a multiple of their own.
        FRONT_GRIP = 104,
        /// Held: the grip of the rear tyres on every ground, as a multiple of their own.
        REAR_GRIP = 105,
        /// Held: `0` lets the kart drive through walls and objects.
        WALLS = 106,
        /// Held: `0` stops the engine and keeps it off. After it is `1` again, the engine needs an
        /// [`RPM`](Self::RPM) or its starter.
        IGNITION = 107,
        /// Held: `1` keeps the kart where it is.
        FROZEN = 108,
        /// Held: `0` lets the kart drive through all other karts, known as ghost mode.
        ///
        /// **It acts only in the player's own game.** In everybody else's game the kart is as solid
        /// as before: if it drives through another player's kart, that one is pushed away there, and
        /// the server records the hit. For nobody to be pushed, a script has to switch it on in the
        /// games of both, which a server script can [do for all](crate::server::Context::hold_kart_value). The
        /// server and the games of everybody else still record a hit then.
        KARTS = 109,
        /// Held: extra weight in kg, 0 to 500. Most karts have a little of their own.
        BALLAST = 110,
        /// Held: how often the front sprocket turns for one turn of the rear axle, which is the
        /// teeth of the rear sprocket for each of the front one, 1 to 50. More makes the kart
        /// quicker and lowers its top speed.
        FINAL_DRIVE = 111,
        /// Held: the most torque that the clutch carries, in Nm, 0 to 1000. `0` lets the engine turn
        /// freely. Only for karts with a clutch.
        CLUTCH_TORQUE = 112,
        /// Held: the stiffness of the chassis at both front wheels as a multiple of its own, 0.1 to
        /// 5.
        FRONT_STIFFNESS = 113,
        /// Held: the friction of the wheel bearings, about 0.5, up to 100. More brakes the kart.
        WHEEL_DRAG = 114,
        /// Held: `1` gives karts behind this one a slipstream. The game leaves it off for the
        /// player's kart, and [spawned karts](Context::spawn_kart) have it. Only the karts that are
        /// simulated on this computer get it.
        SLIPSTREAM = 115,
    }
}

codes! {
    /// Something about the world that a script can hold at a value of its own until it calls
    /// [`Context::release_world_value`] or stops. It changes only in the player's
    /// own game, but the player's kart drives with it: online, the others see the result and it
    /// counts.
    WorldValue {
        /// The acceleration of gravity in m/s², 9.81 on earth. Less than zero lifts the karts up.
        GRAVITY = 0,
        /// The density of the air in kg/m³, about 1.2, from 0.5 to 2.5. Thin air brakes less, but
        /// also takes power: far from the usual the engine gets the wrong mixture and may stop.
        /// It wins over the density that comes with the [weather](Context::hold_weather).
        AIR_DENSITY = 1,
    }
}

codes! {
    /// An item of a kart's setup, as in the garage. A choice is an index into what the kart offers;
    /// see [`Context::setup_item`].
    SetupItem {
        /// Fuel in litres.
        FUEL = 0,
        /// Brake bias.
        BRAKE_BIAS = 1,
        /// Brake leverage.
        BRAKE_LEVERAGE = 2,
        /// Steer ratio.
        STEER_RATIO = 3,
        /// Ackermann.
        ACKERMANN = 4,
        /// Caster left, in degrees.
        CASTER_LEFT = 5,
        /// Caster right, in degrees.
        CASTER_RIGHT = 6,
        /// Toe.
        TOE = 7,
        /// Camber left, in degrees.
        CAMBER_LEFT = 8,
        /// Camber right, in degrees.
        CAMBER_RIGHT = 9,
        /// Front ride height in metres.
        FRONT_RIDE_HEIGHT = 10,
        /// Rear ride height in metres.
        REAR_RIDE_HEIGHT = 11,
        /// Front track width spacers in metres.
        FRONT_SPACERS = 12,
        /// Rear track width spacers in metres.
        REAR_SPACERS = 13,
        /// The ratio of first gear. Gears count when the kart is next placed.
        GEAR_1 = 14,
        /// The ratio of second gear.
        GEAR_2 = 15,
        /// The ratio of third gear.
        GEAR_3 = 16,
        /// The ratio of fourth gear.
        GEAR_4 = 17,
        /// The ratio of fifth gear.
        GEAR_5 = 18,
        /// The ratio of sixth gear.
        GEAR_6 = 19,
        /// The ratio of seventh gear.
        GEAR_7 = 20,
        /// The ratio of eighth gear.
        GEAR_8 = 21,
        /// The ratio of ninth gear.
        GEAR_9 = 22,
        /// The ratio of tenth gear.
        GEAR_10 = 23,
        /// Teeth of the front sprocket.
        FRONT_SPROCKET = 24,
        /// Teeth of the rear sprocket.
        REAR_SPROCKET = 25,
        /// Tyre type.
        TYRE_TYPE = 26,
        /// Tyre set, which must be of the chosen type.
        TYRE_SET = 27,
        /// Pressure front left, in kPa.
        PRESSURE_FRONT_LEFT = 29,
        /// Pressure front right, in kPa.
        PRESSURE_FRONT_RIGHT = 30,
        /// Pressure rear left, in kPa.
        PRESSURE_REAR_LEFT = 31,
        /// Pressure rear right, in kPa.
        PRESSURE_REAR_RIGHT = 32,
        /// Front hubs.
        FRONT_HUBS = 33,
        /// Rear hubs.
        REAR_HUBS = 34,
        /// Rear axle.
        AXLE = 35,
        /// Front bar.
        FRONT_BAR = 36,
        /// Middle bar.
        MIDDLE_BAR = 37,
        /// Rear bar.
        REAR_BAR = 38,
        /// Front crash bar, tight or loose.
        FRONT_CRASH_BAR = 39,
        /// Sidepod bars, tight or loose.
        SIDEPOD_BARS = 40,
        /// Rear crash bar, tight or loose.
        REAR_CRASH_BAR = 41,
        /// Floor pan, tight or loose.
        FLOOR_PAN = 42,
        /// Seat mount, tight or loose.
        SEAT_MOUNT = 43,
        /// Seat position to the front, in metres.
        SEAT_HORIZONTAL = 44,
        /// Seat height in metres.
        SEAT_VERTICAL = 45,
        /// Seat stays.
        SEAT_STAYS = 46,
        /// Idle screw.
        IDLE = 47,
        /// Carburettor.
        CARBURETTOR = 48,
        /// Radiator cover.
        RADIATOR_COVER = 49,
    }
}

/// What a kart offers for an item of its setup, and what is chosen.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SetupChoices {
    /// The chosen index.
    pub index: i32,
    /// How many choices there are, from index `0` on.
    pub count: i32,
    /// For items with numbers: the value of index `0`.
    pub minimum: f32,
    /// For items with numbers: how far the choices are apart. `0` for items with names.
    pub step: f32,
}

impl SetupChoices {
    /// The number behind an index, for items with numbers.
    pub fn value(&self, index: i32) -> Option<f32> {
        (self.step != 0.0 && (0..self.count).contains(&index))
            .then_some(self.minimum + self.step * index as f32)
    }

    /// The index whose number is closest, for items with numbers.
    pub fn closest(&self, value: f32) -> Option<i32> {
        (self.step != 0.0 && self.count > 0 && value.is_finite()).then(|| {
            let index = ((value - self.minimum) / self.step).round() as i32;
            index.clamp(0, self.count - 1)
        })
    }
}

/// A choice for an item of the setup.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetupChange {
    /// The item.
    pub item: SetupItem,
    /// The index to choose.
    pub index: i32,
}

/// Changing karts. These functions take the kart's race number and work for karts that are
/// simulated on this computer, which are not the ones of other players or of a replay. They count
/// online too: the other players see what the kart does.
///
/// What a script *holds* belongs to it. Another script gets [`Error::Taken`] until it is released.
impl Context {
    /// Holds a driving control of the player's kart at a value: the player's own input for it no
    /// longer counts. Call it again to change the value.
    ///
    /// Works for [`STEER`](Control::STEER) from -1 to 1; [`THROTTLE`](Control::THROTTLE),
    /// [`BRAKE`](Control::BRAKE), [`FRONT_BRAKES`](Control::FRONT_BRAKES) and
    /// [`CLUTCH`](Control::CLUTCH) from 0 to 1; [`STARTER`](Control::STARTER) with `1` to start and
    /// `-1` to stop; and [`TUCK`](Control::TUCK), [`PUSH`](Control::PUSH),
    /// [`AIR_CHOKE`](Control::AIR_CHOKE) and [`RADIATOR_ARM_COVER`](Control::RADIATOR_ARM_COVER)
    /// with `0` or `1`. To shift, see [`shift`](Self::shift).
    ///
    /// The gestures take `0` or `1` too: [`RAISE_ARM`](Control::RAISE_ARM),
    /// [`COMPLAIN`](Control::COMPLAIN), [`WIN_GESTURE`](Control::WIN_GESTURE),
    /// [`ANGRY_GESTURE`](Control::ANGRY_GESTURE), [`THUMBS_UP`](Control::THUMBS_UP) and
    /// [`VISOR_WIPE`](Control::VISOR_WIPE). A raised arm stays up as long as it is held, and the
    /// others begin again. The driver does one at a time, and none while tucked in or with the hand
    /// somewhere else: of several held gestures the first counts, and the player's own don't count.
    pub fn hold_control(&mut self, control: Control, value: f32) -> Result<()> {
        // SAFETY: on the main thread, because a context exists only in callbacks.
        self.check(unsafe { (self.api.hold_control)(self.script, control, value) })
    }

    /// Gives a driving control back to the player.
    pub fn release_control(&mut self, control: Control) {
        // SAFETY: as above.
        unsafe { (self.api.release_control)(self.script, control) }
    }

    /// Switches a driving aid of the player's kart on or off, whatever the player has chosen. Fails
    /// for the first four [aids](Aid) on a server that doesn't allow them.
    ///
    /// With automatic shifting the game also switches the [help for shifting](Aid::SHIFT_HELP) on.
    /// Hold both to have one without the other.
    pub fn hold_aid(&mut self, aid: Aid, is_on: bool) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.hold_aid)(self.script, aid, is_on) })
    }

    /// Leaves a driving aid to the player's settings again.
    pub fn release_aid(&mut self, aid: Aid) {
        // SAFETY: as above.
        unsafe { (self.api.release_aid)(self.script, aid) }
    }

    /// Shifts up or down, as the player would. [`KartValue::GEAR`] puts a gear in at once.
    pub fn shift(&mut self, kart: i32, up: bool) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.shift)(self.script, kart, up) })
    }

    /// Puts a kart on the ground at a place, standing, with a heading in degrees as in
    /// [`Pose::upright`]. Its height only says where to look for the ground from, a metre above is
    /// fine. Fails where there is no ground.
    ///
    /// A kart that isn't on the track yet is put there as new.
    pub fn place_kart(&mut self, kart: i32, position: Vec3, heading: f32) -> Result<()> {
        self.place(kart, position, heading, false)
    }

    /// The same, but the kart is as new: fuel, temperatures and tyres as when it leaves the pit,
    /// without damage and with all its parts.
    pub fn reset_kart(&mut self, kart: i32, position: Vec3, heading: f32) -> Result<()> {
        self.place(kart, position, heading, true)
    }

    fn place(&mut self, kart: i32, position: Vec3, heading: f32, reset: bool) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.place_kart)(self.script, kart, position, heading, reset) })
    }

    /// Moves and turns a kart. Its speed stays and turns with it, so this also works while it
    /// drives or flies. Fails where there is no ground below.
    pub fn move_kart(&mut self, kart: i32, pose: &Pose) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.move_kart)(self.script, kart, pose) })
    }

    /// Sets how fast a kart moves, in metres per second in the world. The wheels turn along.
    ///
    /// To hit a kart once, add to the [`velocity`](crate::KartState::velocity) it has: upwards it
    /// jumps. To push it for a while, use [`hold_force`](Self::hold_force).
    pub fn set_velocity(&mut self, kart: i32, velocity: Vec3) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.set_velocity)(self.script, kart, velocity) })
    }

    /// Sets how fast a kart turns about its axes (right, up, forward), in radians per second. Only
    /// lasts in the air; on the ground the tyres stop it.
    pub fn set_angular_velocity(&mut self, kart: i32, velocity: Vec3) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.set_angular_velocity)(self.script, kart, velocity) })
    }

    /// Pushes a kart with a force in newtons along the axes of the world, until the script
    /// [releases](Self::release_force) it or stops. Call it again to change the force; forces of
    /// several scripts add up.
    ///
    /// The force acts in every step of the simulation on the whole kart, driver included, so it
    /// neither turns nor bends it. The kart speeds up by force / mass whatever the frame rate: a kart
    /// with its driver has about 170 kg, so 1700 N push it as strongly as gravity. Each part may be
    /// up to 20,000 N, and beyond 300 m/s nothing pushes any further. A
    /// [frozen](KartValue::FROZEN) kart isn't pushed or turned until it is free again.
    ///
    /// For a push at a point, add the [torque](Self::hold_torque) that it causes.
    pub fn hold_force(&mut self, kart: i32, force: Vec3) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.hold_force)(self.script, kart, force) })
    }

    /// Stops pushing a kart.
    pub fn release_force(&mut self, kart: i32) {
        // SAFETY: as above.
        unsafe { (self.api.release_force)(self.script, kart) }
    }

    /// Turns a kart with a torque in newton metres about its own axes (right, up, forward), as
    /// [`hold_force`](Self::hold_force) pushes it. On the ground the tyres work against it. Each
    /// part may be up to 5,000 Nm, and beyond 50 rad/s nothing turns it any further.
    pub fn hold_torque(&mut self, kart: i32, torque: Vec3) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.hold_torque)(self.script, kart, torque) })
    }

    /// Stops turning a kart.
    pub fn release_torque(&mut self, kart: i32) {
        // SAFETY: as above.
        unsafe { (self.api.release_torque)(self.script, kart) }
    }

    /// Asks for a value of a kart, if it has it.
    pub fn kart_value(&self, kart: i32, value: KartValue) -> Option<f32> {
        // SAFETY: as above.
        self.ask(|out| unsafe { (self.api.kart_value)(self.script, kart, value, out) })
    }

    /// Changes a value of a kart. See [`KartValue`] for what stays and what goes on from there. The
    /// state can only be set while the kart is on the track.
    ///
    /// Where the event has a [fixed setup](crate::EventRules::has_fixed_setup), the player's kart
    /// refuses [fuel](KartValue::FUEL), tyre pressures and the [final drive](KartValue::FINAL_DRIVE),
    /// each unless the server leaves it free. A final drive that is held already has no effect
    /// meanwhile. Karts that a script has spawned take everything.
    pub fn set_kart_value(&mut self, kart: i32, value: KartValue, amount: f32) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.set_kart_value)(self.script, kart, value, amount) })
    }

    /// Lets a held value go back to what it was.
    pub fn release_kart_value(&mut self, kart: i32, value: KartValue) {
        // SAFETY: as above.
        unsafe { (self.api.release_kart_value)(self.script, kart, value) }
    }

    /// Asks for a value of the world the player drives in.
    pub fn world_value(&self, value: WorldValue) -> Option<f32> {
        // SAFETY: as above.
        self.ask(|out| unsafe { (self.api.world_value)(self.script, value, out) })
    }

    /// Holds a value of the world.
    pub fn hold_world_value(&mut self, value: WorldValue, amount: f32) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.hold_world_value)(self.script, value, amount) })
    }

    /// Lets a value of the world go back to what it was.
    pub fn release_world_value(&mut self, value: WorldValue) {
        // SAFETY: as above.
        unsafe { (self.api.release_world_value)(self.script, value) }
    }

    /// What a kart offers for an item of its setup, or nothing if it doesn't have it.
    pub fn setup_item(&self, kart: i32, item: SetupItem) -> Option<SetupChoices> {
        // SAFETY: as above.
        self.ask(|out| unsafe { (self.api.setup_item)(self.script, kart, item, out) })
    }

    /// The name of a choice, such as `Medium`, or its number as text.
    pub fn setup_choice(&self, kart: i32, item: SetupItem, index: i32) -> Option<String> {
        // SAFETY: as above, with room for as many bytes as it says.
        let name: Vec<u8> = fill(|out: *mut u8, room| unsafe {
            (self.api.setup_choice)(self.script, kart, item, index, out.cast(), room)
        });
        (!name.is_empty()).then(|| String::from_utf8_lossy(&name).into_owned())
    }

    /// Changes the setup of a kart, all items or none. The garage shows the change, and other
    /// players' games get it.
    ///
    /// It counts at once, even while driving, but for the gears, part of the
    /// [brake leverage](SetupItem::BRAKE_LEVERAGE) and what a new kart starts with: those wait until the kart is next [placed](Self::place_kart). Another
    /// [tyre type](SetupItem::TYRE_TYPE) without a [set](SetupItem::TYRE_SET) takes its first set.
    ///
    /// Where the event has a [fixed setup](crate::EventRules::has_fixed_setup), the player's kart
    /// takes only what the server leaves free, and another tyre set of the same type: this fails if
    /// the changes have any other item. Karts that a script has spawned take everything.
    pub fn change_setup(&mut self, kart: i32, changes: &[SetupChange]) -> Result<()> {
        if changes.is_empty() {
            return Err(Error::new("no changes given"));
        }
        // SAFETY: as above, with as many changes as it says.
        self.check(unsafe {
            (self.api.change_setup)(self.script, kart, changes.as_ptr(), changes.len())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_closest_choice() {
        let camber = SetupChoices {
            index: 3,
            count: 8,
            minimum: -2.0,
            step: 0.4,
        };
        assert_eq!(camber.closest(-0.7), Some(3));
        assert_eq!(camber.closest(-90.0), Some(0));
        assert_eq!(camber.closest(90.0), Some(7));
        assert!((camber.value(3).unwrap() + 0.8).abs() < 1e-6);
        assert_eq!(camber.value(8), None);
        let hubs = SetupChoices {
            count: 5,
            ..SetupChoices::default()
        };
        assert_eq!((hubs.closest(1.0), hubs.value(1)), (None, None));
    }
}
