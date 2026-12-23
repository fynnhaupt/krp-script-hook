//! Changes the player's kart for the scripts. Offsets and what a write does are from
//! `docs/research/vehicle.md`, `engine-and-drivetrain.md` and `physics.md`.
//!
//! - **Controls and aids:** the game sends them to the engine every frame, and the hook changes
//!   the numbers on their way.
//! - **State** is written once into the engine's vehicle object.
//! - **Held values** are fields that the game leaves alone. The hook keeps what they were, checks
//!   them in every frame, and puts them back.

use std::cell::{Cell, RefCell};
use std::ffi::c_int;

pub use krp_script_hook_host::scripts::Refusal;
use krp_script_hook_host::{kart, weather};
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{
    Aid, Control, KartValue, Pose, SetupItem, TorquePoint, Vec3, WorldValue,
};

use crate::acts::SERVER;
use crate::game::{self, EngineCall};
use crate::{forces, karts, setup, state};

/// The server's rule against aids. The game doesn't send them then.
const NO_AIDS: usize = 0x67BA38;
/// The ODE world of the player's kart, as a pointer.
const WORLD: usize = 0x95A0E0;
/// In that world, in kg/m³.
const AIR_DENSITY: usize = 0x95D444;
const FIND_VEHICLE: usize = 0x1E90B0;
const SET_POSITION: usize = 0x30DAE0;
const SET_ROTATION: usize = 0x30DB30;

/// The engine calls that carry controls and aids.
const DRIVE_CALLS: std::ops::RangeInclusive<u32> = 494..=523;
/// Those of them that take any number between their limits.
const ANALOG_CALLS: std::ops::RangeInclusive<u32> = 494..=498;
const PLACE: c_int = 481;
const RESET: c_int = 482;
const HOLD: c_int = 483;
const STARTER_CALL: u32 = 507;
/// The driver's arm and head: `(handle, part, action, amount)`.
const GESTURE: u32 = 511;
const ARM: i32 = 0;
const SHIFT_UP: c_int = 499;
const SHIFT_DOWN: c_int = 500;
const BRAKE_BIAS: c_int = 502;
const RADIATOR_COVER: c_int = 503;

// Offsets in the vehicle object
/// Whether karts behind it get less air.
pub const SLIPSTREAM: usize = 0x22F90;
/// The stiffness of the left front corner and then the right one.
const FRONT_STIFFNESS: usize = 0x23328;
const BALLAST: usize = 0x23920;
const TANK: usize = 0x23940;
const FUEL: usize = 0x23958;
const RPS: usize = 0x23BE0;
const LIMITER_COUNT: usize = 0x23C1C;
const LIMITER: usize = 0x23C20;
const TORQUE_POINTS: usize = 0x23C40;
const TORQUE_CURVE: usize = 0x23C48;
const HAS_CLUTCH: usize = 0x23C8C;
const CLUTCH_TORQUE: usize = 0x23C90;
const MOST_TORQUE_POINTS: i32 = 1000;
const ENGINE_TEMPERATURE: usize = 0x23CF8;
const WATER_TEMPERATURE: usize = 0x23D20;
const CYLINDER_TEMPERATURE: usize = 0x23D40;
const HAS_RADIATOR: usize = 0x23D70;
const RADIATOR: usize = 0x23D7C;
const ENGINE_DAMAGE: usize = 0x23DC8;
const ENGINE_BROKEN: usize = 0x23DD0;
const STARTER: usize = 0x23DE0;
const BIAS: usize = 0x23A0C;
const BRAKING_SYSTEM: usize = 0x23A08;
const GEAR_COUNT: usize = 0x2413C;
const GEAR: usize = 0x24234;
/// A `double`: teeth of the front sprocket for each of the rear one.
const FINAL_DRIVE: usize = 0x24690;
const AXLE_SPEED: usize = 0x246B0;
const DRAG: usize = 0x249C4;
const LIFT: usize = 0x249C8;
pub const COLLISION_SPACE: usize = 0x24B38;
const BODIES: [usize; 4] = [0x24B40, 0x24B48, 0x24B50, 0x24AB8];
const MATRIX: usize = 0x24CC0;
const WHEELS: usize = 0x25510;
const WHEEL_SIZE: usize = 0x868;
const IS_SIMULATED: usize = 0x37F90;
/// The velocity of the kart, taken from its bodies in each step, as [`MATRIX`] is.
const VELOCITY: usize = 0x37B60;
/// How fast it turns, about the axes of the world.
const SPIN: usize = 0x37B70;
pub const IS_FROZEN: usize = 0x37FA0;
const FROZEN_AT: usize = 0x37FA4;

// In a wheel
const COLD_PRESSURE: usize = 0x18;
const BEARING_FRICTION: usize = 0x20;
const RADIUS: usize = 0x24;
/// Where it touched the ground in the step before the last, and in the last one.
const CONTACTS: [usize; 2] = [0x68C, 0x698];
const WHEEL_SPEED: usize = 0x780;
/// A pointer to six `double`: temperature and wear of three zones each.
const TREAD: usize = 0x7A0;

/// In a tyre: 32 bytes for each surface, first the grip when dry and when wet.
const GRIPS: usize = 0x234;
const SURFACES: usize = 14;

/// In a collision space: what it is, and what it touches.
pub const CATEGORY_BITS: usize = 0x78;
const COLLIDE_BITS: usize = 0x7C;
const GROUND_AND_WALLS: u32 = 0x3;
/// The karts that are simulated here, and those of other players.
const OWN_KARTS: u32 = 0x300;
const ALL_KARTS: u32 = 0xF00;

// In a body
const BODY_MASS: usize = 0x48;
const BODY_POSITION: usize = 0xC0;
const BODY_ROTATION: usize = 0xD0;
const BODY_VELOCITY: usize = 0x110;
const BODY_SPIN: usize = 0x120;

/// Faster than any kart; more makes the simulation fail.
pub const TOP_SPEED: f32 = 300.0;
pub const TOP_SPIN: f32 = 50.0;
pub const FAR: f32 = 100_000.0;

type Result<T = ()> = std::result::Result<T, Refusal>;

/// A vehicle of the engine, which stays where it is until the event closes or the player changes
/// the kart.
#[derive(Clone, Copy, PartialEq)]
pub struct Vehicle {
    pub handle: i32,
    object: usize,
}

impl Vehicle {
    fn from_handle(handle: i32) -> Option<Self> {
        // SAFETY: a handle is only there in a known game. The function looks it up in a list and
        // answers null if it isn't there.
        let object = unsafe {
            let find: unsafe extern "C" fn(c_int) -> usize =
                std::mem::transmute(game::base() + FIND_VEHICLE);
            find(handle)
        };
        (object != 0).then_some(Self { handle, object })
    }

    /// The description that the game keeps of a kart, which has the same layout, but no bodies.
    pub fn from_description(handle: i32) -> Option<Self> {
        const FIND: usize = 0x1C0910;
        const LIST: usize = 0x96C4C0;
        // SAFETY: as above; the list is made with the first kart.
        let object = unsafe {
            let find: unsafe extern "C" fn(usize, c_int) -> usize =
                std::mem::transmute(game::base() + FIND);
            find(game::read(LIST), handle)
        };
        (object != 0).then_some(Self { handle, object })
    }

    /// How many points there are in the curve at this place.
    fn torque_points(self, curve: usize) -> usize {
        let count = self.read::<i32>(TORQUE_POINTS).clamp(0, MOST_TORQUE_POINTS) as usize;
        if curve == 0 { 0 } else { count }
    }

    /// The torque curve as the hook finds it: with a changed power if a script holds it.
    pub fn torque_curve(self) -> Vec<TorquePoint> {
        let curve: usize = self.read(TORQUE_CURVE);
        (0..self.torque_points(curve))
            .map(|point| {
                // SAFETY: the list has this many points of an engine speed and a torque.
                let [speed, torque]: [f32; 2] = unsafe { read(curve + 8 * point) };
                TorquePoint {
                    rpm: speed * 60.0,
                    torque,
                }
            })
            .collect()
    }

    pub fn read<T: Copy>(self, offset: usize) -> T {
        // SAFETY: the object exists, and the offsets of this module lie in it.
        unsafe { read(self.object + offset) }
    }

    pub fn write<T: Copy>(self, offset: usize, value: T) {
        // SAFETY: as above.
        unsafe { write(self.object + offset, value) };
    }

    /// Where it is in memory.
    pub fn address(self) -> usize {
        self.object
    }

    fn is_simulated(self) -> bool {
        self.read::<i32>(IS_SIMULATED) != 0
    }

    fn has_radiator(self) -> bool {
        self.read::<i32>(HAS_RADIATOR) != 0
    }

    pub fn has_gears(self) -> bool {
        self.read::<i32>(GEAR_COUNT) > 0
    }

    fn capacity(self) -> f32 {
        let [least, step]: [f32; 2] = self.read(TANK);
        least + step * self.read::<i32>(TANK + 8) as f32
    }
}

/// # Safety
/// The place must hold a `T`.
unsafe fn read<T: Copy>(place: usize) -> T {
    // SAFETY: guaranteed by the caller.
    unsafe { (place as *const T).read_unaligned() }
}

/// # Safety
/// The place must hold a `T`, and the game must cope with the new one.
unsafe fn write<T: Copy>(place: usize, value: T) {
    // SAFETY: guaranteed by the caller.
    unsafe { (place as *mut T).write_unaligned(value) };
}

/// Finds a kart that is simulated here.
pub fn find(kart: i32) -> Result<Vehicle> {
    if !game::is_hooked() {
        return Err("the game isn't running".into());
    }
    let handle = if kart < 0 {
        karts::handle(kart)
    } else {
        state::player_vehicle()
            .filter(|(number, _)| *number == kart)
            .map(|(_, handle)| handle)
    };
    handle
        .and_then(Vehicle::from_handle)
        .ok_or_else(|| Refusal::Failed(format!("kart {kart} is not simulated on this computer")))
}

pub fn on_track(kart: i32) -> Result<Vehicle> {
    let vehicle = find(kart)?;
    if vehicle.is_simulated() {
        Ok(vehicle)
    } else {
        Err(Refusal::Failed(format!("kart {kart} is not on the track")))
    }
}

pub fn check_range(value: f32, range: std::ops::RangeInclusive<f32>) -> Result {
    Ok(weather::check_range(value, range)?)
}

/// For what only has steps, such as on and off.
pub fn check_whole(value: f32) -> Result {
    Ok(kart::check_whole(value)?)
}

pub fn check_vector(vector: Vec3, most: f32) -> Result {
    for part in [vector.x, vector.y, vector.z] {
        check_range(part, -most..=most)?;
    }
    Ok(())
}

// ---- Controls and aids ----

#[derive(Default)]
struct Drive {
    controls: Vec<(ScriptId, Control, f32)>,
    aids: Vec<(ScriptId, Aid, bool)>,
}

thread_local! {
    static DRIVE: RefCell<Drive> = RefCell::default();
    /// Whether anything is held, for the many engine calls that come when nothing is.
    static IS_DRIVING: Cell<bool> = const { Cell::new(false) };
    /// Whether the engine of the player's kart is held off.
    static IS_OFF: Cell<bool> = const { Cell::new(false) };
    static HELD: RefCell<Vec<Held>> = const { RefCell::new(vec![]) };
}

fn with_drive<R>(run: impl FnOnce(&mut Drive) -> R) -> R {
    DRIVE.with_borrow_mut(|drive| {
        let result = run(drive);
        IS_DRIVING.set(!drive.controls.is_empty() || !drive.aids.is_empty());
        result
    })
}

/// The engine call that carries a control, and the least and most it takes.
fn control_call(control: Control) -> Option<(u32, f32, f32)> {
    Some(match control {
        Control::STEER => (494, -1.0, 1.0),
        Control::THROTTLE => (495, 0.0, 1.0),
        Control::BRAKE => (496, 0.0, 1.0),
        Control::FRONT_BRAKES => (497, 0.0, 1.0),
        Control::CLUTCH => (498, 0.0, 1.0),
        Control::PUSH => (506, 0.0, 1.0),
        Control::STARTER => (507, -1.0, 1.0),
        Control::TUCK => (508, 0.0, 1.0),
        Control::AIR_CHOKE => (509, 0.0, 1.0),
        Control::RADIATOR_ARM_COVER => (510, 0.0, 1.0),
        _ => (arm_action(control).map(|_| GESTURE)?, 0.0, 1.0),
    })
}

/// What the driver's arm does for a control.
fn arm_action(control: Control) -> Option<i32> {
    Some(match control {
        Control::RAISE_ARM => 3,
        Control::COMPLAIN => 4,
        Control::WIN_GESTURE => 5,
        Control::ANGRY_GESTURE => 6,
        Control::THUMBS_UP => 7,
        Control::VISOR_WIPE => 8,
        _ => return None,
    })
}

/// What the arm does with these gestures held, of which the first one that is on wins. One that is
/// held off doesn't count from the player either.
fn arm_of(wanted: i32, held: impl Iterator<Item = (i32, bool)>) -> i32 {
    let mut wanted = wanted;
    for (action, is_on) in held {
        if is_on {
            return action;
        }
        if wanted == action {
            wanted = 0;
        }
    }
    wanted
}

fn aid_call(aid: Aid) -> Option<u32> {
    Some(match aid {
        Aid::AUTO_SHIFT => 516,
        Aid::BRAKE_HELP => 517,
        Aid::TRACTION_HELP => 518,
        Aid::AUTO_CLUTCH => 520,
        Aid::SHIFT_HELP => 521,
        Aid::AUTO_IDLE => 522,
        Aid::AUTO_TYRE_CHANGE => 523,
        _ => return None,
    })
}

/// Whether this script keeps something from another one. The server gives way to scripts.
fn keeps(owner: ScriptId, script: ScriptId) -> bool {
    owner != script && owner != SERVER
}

/// Sets what a script holds, unless another one holds it.
pub fn hold<K: PartialEq, V>(
    list: &mut Vec<(ScriptId, K, V)>,
    script: ScriptId,
    what: K,
    value: V,
) -> Result {
    match list.iter_mut().find(|(_, held, _)| *held == what) {
        Some((owner, ..)) if keeps(*owner, script) => return Err(Refusal::Taken(*owner)),
        Some(held) => (held.0, held.2) = (script, value),
        None => list.push((script, what, value)),
    }
    Ok(())
}

pub fn hold_control(script: ScriptId, control: Control, value: f32) -> Result {
    let Some((id, least, most)) = control_call(control) else {
        return Err(Refusal::Failed(format!("{control:?} can't be held")));
    };
    check_range(value, least..=most)?;
    if !ANALOG_CALLS.contains(&id) {
        check_whole(value)?;
    }
    with_drive(|drive| hold(&mut drive.controls, script, control, value))
}

pub fn release_control(script: ScriptId, control: Control) {
    with_drive(|drive| {
        drive
            .controls
            .retain(|(owner, held, _)| (*owner, *held) != (script, control));
    });
}

pub fn hold_aid(script: ScriptId, aid: Aid, is_on: bool) -> Result {
    let Some(id) = aid_call(aid) else {
        return Err(Refusal::Failed(format!("there is no {aid:?}")));
    };
    // SAFETY: static data.
    let are_forbidden = game::is_hooked() && unsafe { game::read::<i32>(NO_AIDS) } != 0;
    if are_forbidden && matches!(id, 516..=518 | 521) {
        return Err("the server doesn't allow driving aids".into());
    }
    with_drive(|drive| hold(&mut drive.aids, script, aid, is_on))
}

pub fn release_aid(script: ScriptId, aid: Aid) {
    with_drive(|drive| {
        drive
            .aids
            .retain(|(owner, held, _)| (*owner, *held) != (script, aid));
    });
}

/// Sets a control of a spawned kart, for which the game sends none.
pub fn set_control(handle: i32, control: Control, value: f32) -> Result {
    let arm = arm_action(control);
    let call = match control {
        Control::STARTER | Control::TUCK => control_call(control),
        _ if arm.is_some() => control_call(control),
        _ => None,
    };
    let Some((id, least, most)) = call else {
        return Err(Refusal::Failed(format!("{control:?} can't be set")));
    };
    check_range(value, least..=most)?;
    check_whole(value)?;
    // SAFETY: the vehicle exists, and the calls take these numbers.
    unsafe {
        match arm {
            Some(action) => {
                let action = if value == 0.0 { 0 } else { action };
                game::engine()(id as c_int, handle, ARM, action, 1.0_f64);
            }
            None => {
                game::engine()(id as c_int, handle, value as c_int);
            }
        }
    }
    Ok(())
}

/// Switches an aid of a spawned kart, for which the game sends none.
pub fn set_aid(handle: i32, aid: Aid, is_on: bool) -> Result {
    let Some(id) = aid_call(aid).filter(|_| aid != Aid::AUTO_TYRE_CHANGE) else {
        return Err(Refusal::Failed(format!("{aid:?} can't be set")));
    };
    // SAFETY: the vehicle exists, and the calls take one more number.
    unsafe { game::engine()(id as c_int, handle, c_int::from(is_on)) };
    Ok(())
}

/// Puts what the scripts hold into a call of the game that carries a control or an aid.
pub fn change(call: &mut EngineCall) {
    let is_off = IS_OFF.get() && call.id() == STARTER_CALL;
    if !(IS_DRIVING.get() || is_off) || !DRIVE_CALLS.contains(&call.id()) {
        return;
    }
    let vehicle = state::player_vehicle().map(|(_, handle)| handle);
    if vehicle != Some(call.argument(0) as i32) {
        return;
    }
    with_drive(|drive| {
        if call.id() == GESTURE {
            if call.argument(1) as i32 == ARM {
                let held = drive
                    .controls
                    .iter()
                    .filter_map(|(_, control, value)| Some((arm_action(*control)?, *value != 0.0)));
                call.set_int(2, arm_of(call.argument(2) as i32, held));
            }
            return;
        }
        for (_, control, value) in &drive.controls {
            if control_call(*control).is_some_and(|(id, ..)| id == call.id()) {
                if ANALOG_CALLS.contains(&call.id()) {
                    call.set_double(1, f64::from(*value));
                } else {
                    call.set_int(1, value.round() as i32);
                }
            }
        }
        for (_, aid, is_on) in &drive.aids {
            if aid_call(*aid) == Some(call.id()) {
                call.set_int(1, i32::from(*is_on));
            }
        }
    });
    if is_off {
        // Or the player's starter would win
        call.set_int(1, -1);
    }
}

pub fn shift(kart: i32, up: bool) -> Result {
    let vehicle = on_track(kart)?;
    if !vehicle.has_gears() {
        return Err("the kart has no gearbox".into());
    }
    // SAFETY: the vehicle exists, and the calls take nothing else.
    unsafe { game::engine()(if up { SHIFT_UP } else { SHIFT_DOWN }, vehicle.handle) };
    Ok(())
}

// ---- Place and motion ----

pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

fn unit(vector: Vec3) -> Option<Vec3> {
    let length = dot(vector, vector).sqrt();
    (length.is_finite() && length > 1e-3).then(|| vector * (1.0 / length))
}

/// Makes the axes of a pose exactly right-angled, or finds that it has none.
fn straighten(pose: &Pose) -> Option<Pose> {
    let forward = unit(pose.forward)?;
    let right = unit(cross(pose.up, forward))?;
    Some(Pose {
        right,
        up: cross(forward, right),
        forward,
        position: pose.position,
    })
}

/// A pose with exact axes that a thing can have.
pub fn check_pose(pose: &Pose) -> Result<Pose> {
    check_vector(pose.position, FAR)?;
    straighten(pose).ok_or_else(|| "the pose has no direction".into())
}

/// The turn from one pose to another.
#[derive(Clone, Copy)]
struct Turn {
    from: Pose,
    to: Pose,
}

impl Turn {
    fn direction(self, vector: Vec3) -> Vec3 {
        self.to.right * dot(self.from.right, vector)
            + self.to.up * dot(self.from.up, vector)
            + self.to.forward * dot(self.from.forward, vector)
    }

    fn point(self, point: Vec3) -> Vec3 {
        self.to.position + self.direction(point - self.from.position)
    }
}

/// Three rows with a fourth number each, as ODE and the game store rotations and places.
type Matrix = [[f32; 4]; 3];

fn column(matrix: &Matrix, index: usize) -> Vec3 {
    let [x, y, z] = matrix.map(|row| row[index]);
    Vec3::new(x, y, z)
}

/// What the hook has done to a kart since the last step of the simulation. The vehicle's own pose
/// and velocity are results of a step, and writing them makes the kart jump.
#[derive(Clone, Copy)]
struct Moved {
    vehicle: Vehicle,
    /// The result that is out of date
    matrix: Matrix,
    pose: Pose,
    velocity: Vec3,
}

thread_local! {
    static MOVED: RefCell<Vec<Moved>> = const { RefCell::new(vec![]) };
}

fn moved(vehicle: Vehicle) -> Option<Moved> {
    let last = |all: &Vec<Moved>| all.iter().find(|moved| moved.vehicle == vehicle).copied();
    MOVED
        .with_borrow(last)
        .filter(|moved| moved.matrix == vehicle.read::<Matrix>(MATRIX))
}

fn remember(moved: Moved) {
    MOVED.with_borrow_mut(|all| {
        all.retain(|other| other.vehicle != moved.vehicle);
        all.push(moved);
    });
}

fn forget_moves(handle: i32) {
    MOVED.with_borrow_mut(|all| all.retain(|moved| moved.vehicle.handle != handle));
}

/// Forgets a kart that is about to go for good, with what scripts hold of it.
pub fn forget(kart: i32, handle: i32) {
    forget_moves(handle);
    forces::forget(kart);
    HELD.with_borrow_mut(|held| {
        held.retain(|held| !matches!(held.what, What::Kart(own, _) if own == kart))
    });
}

pub fn velocity(vehicle: Vehicle) -> Vec3 {
    moved(vehicle).map_or_else(|| vehicle.read(VELOCITY), |moved| moved.velocity)
}

/// How fast it turns, about the axes of the world.
pub fn spin(vehicle: Vehicle) -> Vec3 {
    vehicle.read(SPIN)
}

pub fn pose(vehicle: Vehicle) -> Pose {
    let matrix: Matrix = vehicle.read(MATRIX);
    if let Some(moved) = moved(vehicle) {
        return moved.pose;
    }
    Pose {
        right: column(&matrix, 0),
        up: column(&matrix, 1),
        forward: column(&matrix, 2),
        position: column(&matrix, 3),
    }
}

/// The parts that the kart is made of, each a body of the physics.
pub fn bodies(vehicle: Vehicle) -> impl Iterator<Item = usize> {
    BODIES
        .into_iter()
        .map(move |offset| vehicle.read::<usize>(offset))
        .filter(|body| *body != 0)
}

pub fn mass(body: usize) -> f32 {
    // SAFETY: the callers got the body from its vehicle.
    unsafe { read(body + BODY_MASS) }
}

/// # Safety
/// The place must hold a `Vec3`, and the game must cope with the new one.
pub unsafe fn add(place: usize, more: Vec3) {
    // SAFETY: guaranteed by the caller.
    unsafe { write(place, read::<Vec3>(place) + more) };
}

pub fn place(kart: i32, position: Vec3, heading: f32, reset: bool) -> Result {
    let vehicle = find(kart)?;
    check_vector(position, FAR)?;
    check_range(heading, -FAR..=FAR)?;
    let to = Pose::upright(position, heading);
    // The engine puts the middle of the front axle at the place it gets
    let front_axle = state::kart_state(kart).map_or(0.517, |state| {
        let [left, right, ..] = state.wheels.map(|wheel| wheel.pose.position);
        dot(
            (left + right) * 0.5 - state.pose.position,
            state.pose.forward,
        )
    });
    let at = position + to.forward * front_axle;
    // The game ends if there is none
    for place in [position, at, position - to.forward] {
        if state::ground(place).is_none() {
            return Err("there is no ground at that place".into());
        }
    }
    let [x, y, z, yaw] = [at.x, at.y, at.z, heading].map(f64::from);
    // SAFETY: the vehicle exists, and there is ground under it.
    let failed = unsafe {
        let call = if reset || !vehicle.is_simulated() {
            RESET
        } else {
            PLACE
        };
        game::engine()(call, vehicle.handle, x, z, yaw, y)
    };
    if failed == 0 {
        // The same place gives the same matrix, for which what was done before would still count
        forget_moves(vehicle.handle);
        Ok(())
    } else {
        Err("the game can't place the kart there".into())
    }
}

pub fn move_to(kart: i32, to: &Pose) -> Result {
    let vehicle = on_track(kart)?;
    let to = check_pose(to)?;
    // Under both axles and a bit further
    for beside in [-0.8, 0.0, 0.8] {
        let place = to.position + to.forward * beside + Vec3::new(0.0, 1.0, 0.0);
        if state::ground(place).is_none() {
            return Err("there is no ground below that place".into());
        }
    }
    let turn = Turn {
        from: pose(vehicle),
        to,
    };
    for body in bodies(vehicle) {
        // SAFETY: the vehicle's bodies live as long as it does. The functions belong to the
        // physics engine and take these arguments.
        unsafe {
            let set_position: unsafe extern "C" fn(usize, f32, f32, f32) =
                std::mem::transmute(game::base() + SET_POSITION);
            let set_rotation: unsafe extern "C" fn(usize, *const Matrix) =
                std::mem::transmute(game::base() + SET_ROTATION);
            let at = turn.point(read(body + BODY_POSITION));
            let before: Matrix = read(body + BODY_ROTATION);
            let axes = [0, 1, 2].map(|axis| turn.direction(column(&before, axis)));
            let row = |part: fn(Vec3) -> f32| [part(axes[0]), part(axes[1]), part(axes[2]), 0.0];
            let rotation = [row(|axis| axis.x), row(|axis| axis.y), row(|axis| axis.z)];
            set_position(body, at.x, at.y, at.z);
            set_rotation(body, &rotation);
            for motion in [BODY_VELOCITY, BODY_SPIN] {
                write(body + motion, turn.direction(read(body + motion)));
            }
        }
    }
    // The tyres take their slip from these. Left behind, they would have slipped all the way, so
    // fast that the game looks for ground outside its map and ends
    for wheel in 0..4 {
        for contact in CONTACTS.map(|offset| WHEELS + WHEEL_SIZE * wheel + offset) {
            vehicle.write(contact, turn.point(vehicle.read(contact)));
        }
    }
    let velocity = turn.direction(velocity(vehicle));
    remember(Moved {
        vehicle,
        matrix: vehicle.read(MATRIX),
        pose: to,
        velocity,
    });
    if vehicle.read::<i32>(IS_FROZEN) != 0 {
        vehicle.write(FROZEN_AT, to.position);
    }
    Ok(())
}

pub fn set_velocity(kart: i32, velocity: Vec3) -> Result {
    let vehicle = on_track(kart)?;
    check_vector(velocity, TOP_SPEED)?;
    for body in bodies(vehicle) {
        // SAFETY: as above.
        unsafe { write(body + BODY_VELOCITY, velocity) };
    }
    // Or the wheels would brake the kart until they turn along
    let speed = dot(velocity, pose(vehicle).forward);
    let turning = |wheel: usize| {
        let radius: f32 = vehicle.read(WHEELS + WHEEL_SIZE * wheel + RADIUS);
        if radius > 0.01 { speed / radius } else { 0.0 }
    };
    for wheel in 0..2 {
        vehicle.write(WHEELS + WHEEL_SIZE * wheel + WHEEL_SPEED, turning(wheel));
    }
    vehicle.write(AXLE_SPEED, turning(2));
    remember(Moved {
        vehicle,
        matrix: vehicle.read(MATRIX),
        pose: pose(vehicle),
        velocity,
    });
    Ok(())
}

pub fn set_angular_velocity(kart: i32, spin: Vec3) -> Result {
    let vehicle = on_track(kart)?;
    check_vector(spin, TOP_SPIN)?;
    let pose = pose(vehicle);
    let in_world = pose.point(spin) - pose.position;
    let middle = pose.position;
    for body in bodies(vehicle) {
        // SAFETY: as above. The parts go around the kart's middle, or the hinges would stop them.
        unsafe {
            let away = read::<Vec3>(body + BODY_POSITION) - middle;
            let center = velocity(vehicle);
            write(body + BODY_SPIN, in_world);
            write(body + BODY_VELOCITY, center + cross(in_world, away));
        }
    }
    Ok(())
}

// ---- State ----

/// The wheel that a value belongs to, if it is the value of one.
fn wheel_of(value: KartValue, first: KartValue) -> Option<usize> {
    usize::try_from(value.0 - first.0)
        .ok()
        .filter(|wheel| *wheel < 4)
}

pub fn value(kart: i32, value: KartValue) -> Option<f32> {
    let vehicle = find(kart).ok()?;
    let float = |offset: usize| vehicle.read::<f32>(offset);
    let double = |offset: usize| vehicle.read::<f64>(offset) as f32;
    if let Some(wheel) = wheel_of(value, KartValue::PRESSURE_FRONT_LEFT) {
        return Some(float(WHEELS + WHEEL_SIZE * wheel + COLD_PRESSURE));
    }
    for (first, zone) in [
        (KartValue::TYRE_TEMPERATURE_FRONT_LEFT, 0),
        (KartValue::TYRE_WEAR_FRONT_LEFT, 3),
    ] {
        if let Some(wheel) = wheel_of(value, first) {
            let tread: usize = vehicle.read(WHEELS + WHEEL_SIZE * wheel + TREAD);
            // SAFETY: the pointer is null or leads to six numbers.
            let zones: [f64; 6] = (tread != 0).then(|| unsafe { read(tread) })?;
            return Some((zones[zone..zone + 3].iter().sum::<f64>() / 3.0) as f32);
        }
    }
    let held = || {
        HELD.with_borrow(|held| {
            held.iter()
                .find(|held| held.what == What::Kart(kart, value))
                .map(|held| held.amount)
        })
    };
    Some(match value {
        KartValue::FUEL => double(FUEL),
        KartValue::RPM => float(RPS) * 60.0,
        KartValue::GEAR if vehicle.has_gears() => vehicle.read::<i32>(GEAR) as f32,
        KartValue::ENGINE_TEMPERATURE => double(ENGINE_TEMPERATURE),
        KartValue::WATER_TEMPERATURE => double(WATER_TEMPERATURE),
        KartValue::CYLINDER_TEMPERATURE => double(CYLINDER_TEMPERATURE),
        KartValue::ENGINE_DAMAGE if vehicle.read::<i32>(ENGINE_BROKEN) != 0 => 100.0,
        KartValue::ENGINE_DAMAGE => double(ENGINE_DAMAGE),
        KartValue::BRAKE_BIAS if vehicle.read::<i32>(BRAKING_SYSTEM) == 2 => float(BIAS),
        KartValue::RADIATOR_COVER if vehicle.has_radiator() => float(RADIATOR),
        KartValue::DRAG => float(DRAG),
        KartValue::LIFT => float(LIFT),
        KartValue::BALLAST => float(BALLAST),
        KartValue::FINAL_DRIVE => {
            let ratio: f64 = vehicle.read(FINAL_DRIVE);
            (ratio > 0.0).then(|| (1.0 / ratio) as f32)?
        }
        KartValue::CLUTCH_TORQUE if vehicle.read::<i32>(HAS_CLUTCH) != 0 => float(CLUTCH_TORQUE),
        KartValue::WHEEL_DRAG => float(WHEELS + BEARING_FRICTION),
        KartValue::SLIPSTREAM => vehicle.read::<i32>(SLIPSTREAM) as f32,
        KartValue::REV_LIMIT if vehicle.read::<i32>(LIMITER_COUNT) > 0 => float(LIMITER) * 60.0,
        KartValue::POWER
        | KartValue::FRONT_GRIP
        | KartValue::REAR_GRIP
        | KartValue::FRONT_STIFFNESS
        | KartValue::WALLS
        | KartValue::KARTS
        | KartValue::IGNITION => held().unwrap_or(1.0),
        KartValue::FROZEN => held().unwrap_or(0.0),
        _ => return None,
    })
}

/// The item of the setup that a value stands for. Brake bias and radiator cover aren't among them:
/// the player's keys change those with a fixed setup too.
fn setup_item(value: KartValue) -> Option<SetupItem> {
    Some(match value {
        KartValue::FUEL => SetupItem::FUEL,
        KartValue::PRESSURE_FRONT_LEFT => SetupItem::PRESSURE_FRONT_LEFT,
        KartValue::PRESSURE_FRONT_RIGHT => SetupItem::PRESSURE_FRONT_RIGHT,
        KartValue::PRESSURE_REAR_LEFT => SetupItem::PRESSURE_REAR_LEFT,
        KartValue::PRESSURE_REAR_RIGHT => SetupItem::PRESSURE_REAR_RIGHT,
        KartValue::FINAL_DRIVE => SetupItem::REAR_SPROCKET,
        _ => return None,
    })
}

/// Whether the event's fixed setup lets a script change a value. The server makes that rule, so it
/// doesn't bind the server.
fn is_free(script: ScriptId, kart: i32, value: KartValue) -> bool {
    script == SERVER || setup_item(value).is_none_or(|item| setup::leaves_free(kart, item))
}

pub fn set_value(script: ScriptId, kart: i32, value: KartValue, amount: f32) -> Result {
    if !is_free(script, kart, value) {
        return Err(Refusal::Failed(format!(
            "the event has a fixed setup with its own {value:?}"
        )));
    }
    if value >= KartValue::DRAG {
        return hold_value(script, kart, value, amount);
    }
    let vehicle = on_track(kart)?;
    let number = f64::from(amount);
    if let Some(wheel) = wheel_of(value, KartValue::PRESSURE_FRONT_LEFT) {
        check_range(amount, 10.0..=400.0)?;
        vehicle.write(WHEELS + WHEEL_SIZE * wheel + COLD_PRESSURE, amount);
        return Ok(());
    }
    for (first, zone, range) in [
        (KartValue::TYRE_TEMPERATURE_FRONT_LEFT, 0, -50.0..=300.0),
        (KartValue::TYRE_WEAR_FRONT_LEFT, 3, 0.0..=1.0),
    ] {
        if let Some(wheel) = wheel_of(value, first) {
            check_range(amount, range)?;
            let tread: usize = vehicle.read(WHEELS + WHEEL_SIZE * wheel + TREAD);
            if tread == 0 {
                return Err("the kart has no tyres yet".into());
            }
            // SAFETY: the pointer leads to six numbers.
            unsafe { write(tread + 8 * zone, [number; 3]) };
            return Ok(());
        }
    }
    let temperature = |offset: usize| -> Result {
        check_range(amount, -50.0..=500.0)?;
        vehicle.write(offset, number);
        Ok(())
    };
    match value {
        KartValue::FUEL => {
            check_range(amount, 0.0..=vehicle.capacity())?;
            vehicle.write(FUEL, number);
        }
        KartValue::RPM => {
            check_range(amount, 0.0..=30_000.0)?;
            vehicle.write(RPS, amount / 60.0);
        }
        KartValue::GEAR => {
            if !vehicle.has_gears() {
                return Err("the kart has no gearbox".into());
            }
            check_range(amount, 0.0..=vehicle.read::<i32>(GEAR_COUNT) as f32)?;
            check_whole(amount)?;
            vehicle.write(GEAR, amount as i32);
        }
        KartValue::ENGINE_TEMPERATURE => temperature(ENGINE_TEMPERATURE)?,
        KartValue::WATER_TEMPERATURE => temperature(WATER_TEMPERATURE)?,
        KartValue::CYLINDER_TEMPERATURE => temperature(CYLINDER_TEMPERATURE)?,
        KartValue::ENGINE_DAMAGE => {
            check_range(amount, 0.0..=100.0)?;
            vehicle.write(ENGINE_DAMAGE, number);
            vehicle.write(ENGINE_BROKEN, i32::from(amount >= 100.0));
        }
        KartValue::BRAKE_BIAS | KartValue::RADIATOR_COVER => {
            check_range(amount, 0.0..=1.0)?;
            let call = if value == KartValue::RADIATOR_COVER {
                if !vehicle.has_radiator() {
                    return Err("the kart has no radiator".into());
                }
                RADIATOR_COVER
            } else if vehicle.read::<i32>(BRAKING_SYSTEM) == 2 {
                BRAKE_BIAS
            } else {
                return Err("the kart has no brake bias".into());
            };
            // SAFETY: the vehicle exists, and both calls take one number.
            unsafe { game::engine()(call, vehicle.handle, number) };
        }
        _ => return Err(Refusal::Failed(format!("there is no {value:?}"))),
    }
    Ok(())
}

// ---- Held values ----

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Kart(i32, KartValue),
    World(WorldValue),
}

/// What happens to a field, of 8 bytes for a `Double` and of 4 for the others.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    Float(f32),
    Double(f64),
    Int(i32),
    Times(f32),
    AtLeast(i32),
    /// Takes these bits away. Several held values can do that to one field
    Without(u32),
}

impl Change {
    fn apply(self, before: u64) -> u64 {
        let low = before as u32;
        u64::from(match self {
            Self::Double(value) => return value.to_bits(),
            Self::Float(value) => value.to_bits(),
            Self::Int(value) => value as u32,
            Self::Times(factor) => (f32::from_bits(low) * factor).to_bits(),
            Self::AtLeast(least) => (low as i32).max(least) as u32,
            Self::Without(bits) => low & !bits,
        })
    }

    /// # Safety
    /// The place must hold a field of the change's size.
    unsafe fn read(self, place: usize) -> u64 {
        // SAFETY: guaranteed by the caller.
        unsafe {
            match self {
                Self::Double(_) => read(place),
                _ => u64::from(read::<u32>(place)),
            }
        }
    }

    /// # Safety
    /// As for [`read`](Self::read), and the game must cope with the new value.
    unsafe fn write(self, place: usize, value: u64) {
        // SAFETY: guaranteed by the caller.
        unsafe {
            match self {
                Self::Double(_) => write(place, value),
                _ => write(place, value as u32),
            }
        }
    }
}

/// A changed field and what it was.
#[derive(Debug)]
struct Field {
    place: usize,
    change: Change,
    /// For [`Change::Without`] the bits that were there
    before: u64,
}

/// A value that a script holds.
struct Held {
    script: ScriptId,
    what: What,
    amount: f32,
    /// What the places below belong to. Another vehicle has other places
    target: Option<Target>,
    fields: Vec<Field>,
}

#[derive(Clone, Copy, PartialEq)]
struct Target {
    vehicle: Option<Vehicle>,
    /// The engine's data, which is new in every vehicle, even if that is at an old place
    curve: usize,
}

impl Target {
    fn find(what: What) -> Option<Self> {
        match what {
            What::Kart(kart, _) => find(kart).ok().map(|vehicle| Self {
                vehicle: Some(vehicle),
                curve: vehicle.read(TORQUE_CURVE),
            }),
            What::World(_) => game::is_hooked().then_some(Self {
                vehicle: None,
                // SAFETY: static data.
                curve: unsafe { game::read(WORLD) },
            }),
        }
        .filter(|target| target.vehicle.is_some() || target.curve != 0)
    }
}

/// The fields behind a held value, and what to do with them.
fn changes(what: What, target: Target, amount: f32) -> Vec<(usize, Change)> {
    let value = match what {
        // Down is less than zero
        What::World(WorldValue::GRAVITY) => {
            return vec![(target.curve + 0x3C, Change::Float(-amount))];
        }
        What::World(_) => return vec![(game::base() + AIR_DENSITY, Change::Float(amount))],
        What::Kart(_, value) => value,
    };
    let Some(vehicle) = target.vehicle else {
        return vec![];
    };
    let at = |offset: usize| vehicle.object + offset;
    let grip = |wheel: usize| {
        let tyre: usize = vehicle.read(WHEELS + WHEEL_SIZE * wheel);
        let surfaces = if tyre == 0 { 0 } else { SURFACES };
        (0..surfaces)
            .flat_map(|surface| [0, 4].map(|field| tyre + GRIPS + 32 * surface + field))
            .map(|place| (place, Change::Times(amount)))
            .collect()
    };
    let collisions = |changes: &[(usize, Change)]| {
        let space: usize = vehicle.read(COLLISION_SPACE);
        let changes = if space == 0 { &[] } else { changes };
        let in_space = |(offset, change): &(usize, Change)| (space + offset, *change);
        changes.iter().map(in_space).collect()
    };
    match value {
        KartValue::DRAG => vec![(at(DRAG), Change::Float(amount))],
        KartValue::LIFT => vec![(at(LIFT), Change::Float(amount))],
        KartValue::REV_LIMIT => vec![
            (at(LIMITER), Change::Float(amount / 60.0)),
            (at(LIMITER_COUNT), Change::AtLeast(1)),
        ],
        KartValue::POWER => {
            // Each point is an engine speed and a torque
            (0..vehicle.torque_points(target.curve))
                .map(|point| (target.curve + 8 * point + 4, Change::Times(amount)))
                .collect()
        }
        // The front wheels share one tyre, and so do the rear ones
        KartValue::FRONT_GRIP => grip(0),
        KartValue::REAR_GRIP => grip(2),
        // The wheels find the ground another way
        KartValue::WALLS if amount == 0.0 => {
            collisions(&[(COLLIDE_BITS, Change::Without(GROUND_AND_WALLS))])
        }
        // Two things touch if one of them wants to, so the others must not find this one either
        KartValue::KARTS if amount == 0.0 => collisions(&[
            (COLLIDE_BITS, Change::Without(ALL_KARTS)),
            (CATEGORY_BITS, Change::Without(OWN_KARTS)),
        ]),
        KartValue::BALLAST => vec![(at(BALLAST), Change::Float(amount))],
        KartValue::FINAL_DRIVE => {
            vec![(at(FINAL_DRIVE), Change::Double(1.0 / f64::from(amount)))]
        }
        KartValue::CLUTCH_TORQUE => vec![(at(CLUTCH_TORQUE), Change::Float(amount))],
        KartValue::FRONT_STIFFNESS => [0, 4]
            .map(|side| (at(FRONT_STIFFNESS + side), Change::Times(amount)))
            .to_vec(),
        KartValue::WHEEL_DRAG => [0, 1, 2, 3]
            .map(|wheel| {
                let friction = at(WHEELS + WHEEL_SIZE * wheel + BEARING_FRICTION);
                (friction, Change::Float(amount))
            })
            .to_vec(),
        KartValue::SLIPSTREAM => vec![(at(SLIPSTREAM), Change::Int(amount as i32))],
        KartValue::IGNITION if amount == 0.0 => vec![(at(STARTER), Change::Int(-1))],
        _ => vec![],
    }
}

impl Held {
    fn apply(&mut self) {
        let target = Target::find(self.what);
        if target != self.target {
            // The old vehicle is gone, and its fields with it
            self.fields.clear();
            self.target = target;
        }
        let Some(target) = target else { return };
        // The rules can be others than when the script began to hold it
        let is_free = match self.what {
            What::Kart(kart, value) => is_free(self.script, kart, value),
            What::World(_) => true,
        };
        let changes = if is_free {
            changes(self.what, target, self.amount)
        } else {
            vec![]
        };
        // SAFETY: `changes` gives fields of the target, which exists.
        unsafe { self.change(&changes) };
        self.freeze(target, self.amount != 0.0);
    }

    /// Changes these fields, and gives back those that aren't changed any more.
    ///
    /// # Safety
    /// The places must be fields of their change's size, as must those of the call before.
    unsafe fn change(&mut self, changes: &[(usize, Change)]) {
        let is_grip = self.is_grip();
        // Those that the new amount leaves alone
        self.fields.retain(|field| {
            let stays = changes.iter().any(|(place, _)| *place == field.place) || is_grip;
            if !stays {
                field.restore();
            }
            stays
        });
        for (place, change) in changes.iter().copied() {
            // SAFETY: guaranteed by the caller.
            unsafe {
                let found = change.read(place);
                let is_without = matches!(change, Change::Without(_));
                match self.fields.iter_mut().find(|field| field.place == place) {
                    // Another held value may have put its own bits back meanwhile
                    Some(field) if is_without => field.before |= found,
                    Some(field) => {
                        // Something else is there: the game has a new value, such as for new weather
                        if found != field.change.apply(field.before) {
                            field.before = found;
                        }
                        field.change = change;
                    }
                    None => self.fields.push(Field {
                        place,
                        change,
                        before: found,
                    }),
                }
                let before = self.fields.iter().find(|field| field.place == place);
                let before = before.map_or(found, |field| field.before);
                let now = change.apply(if is_without { found } else { before });
                if found != now {
                    change.write(place, now);
                }
            }
        }
    }

    /// After a change of tyres the old ones keep their changed grip until the value is released.
    fn is_grip(&self) -> bool {
        matches!(
            self.what,
            What::Kart(_, KartValue::FRONT_GRIP | KartValue::REAR_GRIP)
        )
    }

    /// Holding a kart in place is the engine's own work; placing a kart ends it.
    fn freeze(&self, target: Target, is_frozen: bool) {
        if let (What::Kart(_, KartValue::FROZEN), Some(vehicle)) = (self.what, target.vehicle)
            && vehicle.is_simulated()
            && (vehicle.read::<i32>(IS_FROZEN) != 0) != is_frozen
        {
            // SAFETY: the vehicle exists, and the call takes 0 or 1.
            unsafe { game::engine()(HOLD, vehicle.handle, c_int::from(is_frozen)) };
        }
    }

    fn restore(&mut self) {
        if let Some(target) = self.target.take()
            && Target::find(self.what) == Some(target)
        {
            for field in &self.fields {
                field.restore();
            }
            self.freeze(target, false);
        }
        self.fields.clear();
    }
}

impl Field {
    /// Unless somebody else has changed it since.
    fn restore(&self) {
        // SAFETY: the callers make sure that the target still exists.
        unsafe {
            let found = self.change.read(self.place);
            if let Change::Without(bits) = self.change {
                let had = self.before & u64::from(bits);
                self.change.write(self.place, found | had);
            } else if found == self.change.apply(self.before) {
                self.change.write(self.place, self.before);
            }
        }
    }
}

fn hold_what(script: ScriptId, what: What, amount: f32) -> Result {
    HELD.with_borrow_mut(|held| {
        let index = match held.iter().position(|held| held.what == what) {
            Some(index) if keeps(held[index].script, script) => {
                return Err(Refusal::Taken(held[index].script));
            }
            Some(index) => index,
            None => {
                held.push(Held {
                    script,
                    what,
                    amount,
                    target: None,
                    fields: vec![],
                });
                held.len() - 1
            }
        };
        held[index].script = script;
        held[index].amount = amount;
        held[index].apply();
        watch_ignition(held);
        Ok(())
    })
}

fn release_all(keep: impl Fn(&Held) -> bool) {
    HELD.with_borrow_mut(|held| {
        held.retain_mut(|held| {
            let stays = keep(held);
            if !stays {
                held.restore();
            }
            stays
        });
        watch_ignition(held);
    });
}

fn hold_value(script: ScriptId, kart: i32, value: KartValue, amount: f32) -> Result {
    let vehicle = find(kart)?;
    kart::check_held(value, amount)?;
    match value {
        KartValue::REV_LIMIT if vehicle.read::<i32>(TORQUE_POINTS) <= 0 => {
            return Err("the kart has no engine to limit".into());
        }
        KartValue::CLUTCH_TORQUE if vehicle.read::<i32>(HAS_CLUTCH) == 0 => {
            return Err("the kart has no clutch".into());
        }
        _ => {}
    }
    hold_what(script, What::Kart(kart, value), amount)
}

pub fn release_value(script: ScriptId, kart: i32, value: KartValue) {
    release_all(|held| (held.script, held.what) != (script, What::Kart(kart, value)));
}

/// The same for all karts, as the player can have had another race number before.
pub fn release_everywhere(script: ScriptId, value: KartValue) {
    let is_own = |held: &Held| {
        held.script == script && matches!(held.what, What::Kart(_, held) if held == value)
    };
    release_all(|held| !is_own(held));
}

pub fn world_value(value: WorldValue) -> Option<f32> {
    let target = Target::find(What::World(value))?;
    // SAFETY: the physics world exists, and static data.
    unsafe {
        match value {
            WorldValue::GRAVITY => Some(-read::<f32>(target.curve + 0x3C)),
            WorldValue::AIR_DENSITY => Some(game::read(AIR_DENSITY)),
            _ => None,
        }
    }
}

pub fn hold_world_value(script: ScriptId, value: WorldValue, amount: f32) -> Result {
    match value {
        WorldValue::GRAVITY => check_range(amount, -100.0..=100.0)?,
        WorldValue::AIR_DENSITY => check_range(amount, 0.5..=2.5)?,
        _ => return Err(Refusal::Failed(format!("there is no {value:?}"))),
    }
    hold_what(script, What::World(value), amount)
}

pub fn release_world_value(script: ScriptId, value: WorldValue) {
    release_all(|held| (held.script, held.what) != (script, What::World(value)));
}

/// Keeps what the scripts hold, for a new vehicle too.
pub fn frame() {
    HELD.with_borrow_mut(|held| {
        if !held.is_empty() {
            held.iter_mut().for_each(Held::apply);
            // The player may have another kart by now
            watch_ignition(held);
        }
    });
}

/// Notes whether the player's starter counts.
fn watch_ignition(held: &[Held]) {
    let player = state::player_vehicle().map(|(kart, _)| kart);
    IS_OFF.set(held.iter().any(|held| {
        matches!(held.what, What::Kart(kart, KartValue::IGNITION) if Some(kart) == player)
            && held.amount == 0.0
    }));
}

/// Gives everything back that a stopped script held.
pub fn remove(script: ScriptId) {
    with_drive(|drive| {
        drive.controls.retain(|(owner, ..)| *owner != script);
        drive.aids.retain(|(owner, ..)| *owner != script);
    });
    release_all(|held| held.script != script);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_close(a: Vec3, b: Vec3) -> bool {
        let away = a - b;
        dot(away, away) < 1e-6
    }

    #[test]
    fn a_turn_takes_everything_along() {
        let turn = Turn {
            from: Pose::upright(Vec3::new(1.0, 2.0, 3.0), 0.0),
            to: Pose::upright(Vec3::new(10.0, 0.0, 0.0), 90.0),
        };
        // A metre in front of the kart is still in front of it
        let front = turn.point(Vec3::new(1.0, 2.0, 4.0));
        assert!(is_close(front, Vec3::new(11.0, 0.0, 0.0)), "{front:?}");
        let speed = turn.direction(Vec3::new(0.0, 1.0, 5.0));
        assert!(is_close(speed, Vec3::new(5.0, 1.0, 0.0)), "{speed:?}");
    }

    #[test]
    fn straightens_a_pose() {
        let mut crooked = Pose::upright(Vec3::default(), 30.0);
        crooked.forward = crooked.forward * 3.0 + crooked.up * 0.1;
        let pose = straighten(&crooked).unwrap();
        for (a, b) in [
            (pose.right, pose.up),
            (pose.up, pose.forward),
            (pose.forward, pose.right),
        ] {
            assert!(dot(a, b).abs() < 1e-5);
            assert!((dot(a, a) - 1.0).abs() < 1e-5);
        }
        assert!((pose.heading() - 30.0).abs() < 0.01);
        let nothing = Pose {
            forward: Vec3::default(),
            ..crooked
        };
        assert!(straighten(&nothing).is_none());
    }

    #[test]
    fn the_first_script_holds_a_control() {
        assert_eq!(hold_control(1, Control::THROTTLE, 0.5), Ok(()));
        let taken = Err(Refusal::Taken(1));
        assert_eq!(hold_control(2, Control::THROTTLE, 1.0), taken);
        assert_eq!(hold_control(2, Control::BRAKE, 1.0), Ok(()));
        release_control(2, Control::THROTTLE);
        assert_eq!(hold_control(2, Control::THROTTLE, 1.0), taken);
        remove(1);
        assert_eq!(hold_control(2, Control::THROTTLE, 1.0), Ok(()));
        for wrong in [f32::NAN, 1.1, -0.1] {
            assert!(matches!(
                hold_control(2, Control::THROTTLE, wrong),
                Err(Refusal::Failed(_))
            ));
        }
        assert!(hold_control(1, Control::CHAT, 1.0).is_err());
    }

    #[test]
    fn a_fixed_setup_counts_for_what_the_garage_has() {
        let values: Vec<_> = KartValue::ALL
            .iter()
            .filter(|value| setup_item(**value).is_some())
            .copied()
            .collect();
        let expected = [
            KartValue::FUEL,
            KartValue::PRESSURE_FRONT_LEFT,
            KartValue::PRESSURE_FRONT_RIGHT,
            KartValue::PRESSURE_REAR_LEFT,
            KartValue::PRESSURE_REAR_RIGHT,
            KartValue::FINAL_DRIVE,
        ];
        assert_eq!(values, expected);
    }

    #[test]
    fn the_server_gives_way_to_scripts() {
        let mut held = vec![];
        assert_eq!(hold(&mut held, SERVER, "power", 0.5), Ok(()));
        assert_eq!(hold(&mut held, 1, "power", 1.0), Ok(()));
        assert_eq!(held, [(1, "power", 1.0)]);
        let taken = Err(Refusal::Taken(1));
        assert_eq!(hold(&mut held, SERVER, "power", 0.5), taken);
        assert_eq!(hold(&mut held, 2, "power", 0.5), taken);
    }

    #[test]
    fn a_held_gesture_wins_over_the_players() {
        let arm = |wanted, held: &[(i32, bool)]| arm_of(wanted, held.iter().copied());
        assert_eq!(arm(7, &[]), 7);
        assert_eq!(arm(7, &[(3, true)]), 3);
        assert_eq!(arm(0, &[(4, false), (3, true)]), 3);
        // The player can't do one that is held off, but the others
        assert_eq!([arm(4, &[(4, false)]), arm(7, &[(4, false)])], [0, 7]);
        assert_eq!(hold_control(1, Control::RAISE_ARM, 1.0), Ok(()));
        assert!(hold_control(1, Control::LOOK_LEFT, 1.0).is_err());
    }

    #[test]
    fn a_change_is_always_made_from_the_old_value() {
        let before = u64::from(2.0_f32.to_bits());
        assert_eq!(
            Change::Times(1.5).apply(before),
            u64::from(3.0_f32.to_bits())
        );
        assert_eq!(
            Change::Float(7.0).apply(before),
            u64::from(7.0_f32.to_bits())
        );
        assert_eq!(Change::AtLeast(1).apply(0), 1);
        assert_eq!(Change::AtLeast(1).apply(2), 2);
        assert_eq!(Change::Int(-1).apply(0), u64::from(u32::MAX));
        assert_eq!(Change::Double(0.1).apply(0), 0.1_f64.to_bits());
    }

    #[test]
    fn fields_go_back_to_what_they_were() {
        let mut fields = [10.0_f32, 20.0, 30.0];
        let first = fields.as_mut_ptr() as usize;
        let places = [first, first + 4, first + 8];
        // SAFETY: the places are in the array, which nothing else uses meanwhile.
        let show = || unsafe { places.map(|place| read::<f32>(place)) };
        let mut held = Held {
            script: 1,
            what: What::World(WorldValue::GRAVITY),
            amount: 0.0,
            target: None,
            fields: vec![],
        };
        let times = |factor| [places[0], places[1]].map(|place| (place, Change::Times(factor)));
        // SAFETY: as above.
        unsafe {
            held.change(&times(2.0));
            held.change(&times(2.0));
            assert_eq!(show(), [20.0, 40.0, 30.0]);
            // The game puts one back, and the next frame changes it again
            write(places[0], 10.0_f32);
            held.change(&times(3.0));
            assert_eq!(show(), [30.0, 60.0, 30.0]);
            // One is no longer changed
            held.change(&times(3.0)[..1]);
            assert_eq!(show(), [30.0, 20.0, 30.0]);
            // Somebody else's number stays
            held.change(&times(3.0));
            write(places[1], 7.0_f32);
        }
        held.fields.iter().for_each(Field::restore);
        assert_eq!(show(), [10.0, 7.0, 30.0]);
    }

    fn held(value: KartValue) -> Held {
        Held {
            script: 1,
            what: What::Kart(7, value),
            amount: 0.0,
            target: None,
            fields: vec![],
        }
    }

    #[test]
    fn two_values_can_hold_bits_of_one_field() {
        let mut bits = 0xF03_u32;
        let place = &raw mut bits as usize;
        // SAFETY: the place is the number above, which nothing else uses meanwhile.
        let show = || unsafe { read::<u32>(place) };
        let (mut walls, mut karts) = (held(KartValue::WALLS), held(KartValue::KARTS));
        // SAFETY: as above.
        let frame = |walls: &mut Held, karts: &mut Held| unsafe {
            walls.change(&[(place, Change::Without(0x3))]);
            karts.change(&[(place, Change::Without(0xF00))]);
        };
        frame(&mut walls, &mut karts);
        frame(&mut walls, &mut karts);
        assert_eq!(show(), 0);
        walls.fields.iter().for_each(Field::restore);
        assert_eq!(show(), 0x3);
        frame(&mut walls, &mut karts);
        karts.fields.iter().for_each(Field::restore);
        assert_eq!(show(), 0xF00);
        walls.fields.iter().for_each(Field::restore);
        assert_eq!(show(), 0xF03);
    }

    #[test]
    fn a_new_value_of_the_game_is_what_comes_back() {
        let mut density = 1.2_f32;
        let place = &raw mut density as usize;
        let mut held = held(KartValue::DRAG);
        // SAFETY: as above.
        unsafe {
            held.change(&[(place, Change::Float(2.0))]);
            write(place, 1.1_f32);
            held.change(&[(place, Change::Float(2.0))]);
            assert_eq!(read::<f32>(place), 2.0);
            held.fields.iter().for_each(Field::restore);
            assert_eq!(read::<f32>(place), 1.1);
        }
    }

    #[test]
    fn switches_have_nothing_in_between() {
        assert!(hold_control(1, Control::TUCK, 0.5).is_err());
        assert_eq!(hold_control(1, Control::TUCK, 1.0), Ok(()));
        assert_eq!(hold_control(1, Control::STARTER, -1.0), Ok(()));
    }

    #[test]
    fn without_the_game_nothing_can_be_changed() {
        assert!(set_value(1, 2, KartValue::FUEL, 1.0).is_err());
        assert!(set_value(1, 2, KartValue::DRAG, 1.0).is_err());
        assert!(place(2, Vec3::default(), 0.0, false).is_err());
        assert_eq!(value(2, KartValue::FUEL), None);
    }
}
