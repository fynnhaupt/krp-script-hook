//! Things that scripts put into the world: shapes and models of the engine, and solid boxes in its
//! physics. Also asks the physics what a ray hits. From `docs/research/model-files.md` and
//! `physics-worlds.md`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{CString, c_int};
use std::mem::transmute;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Color, HitKind, Mount, ObjectShape, Pose, RayHit, Vec3};

use crate::camera::{matrix, pose as pose_of};
use crate::vehicle::{self, CATEGORY_BITS, COLLISION_SPACE, FAR, Refusal};
use crate::{ansi, game, karts, mounts, state};

const LOAD: c_int = 81;
const BALL: c_int = 86;
const CYLINDER: c_int = 87;
const BOX: c_int = 89;
const PLACE: c_int = 90;
const FREE: c_int = 92;
const HIDE: c_int = 93;
/// Doesn't show a model in one view.
const HIDE_IN_VIEW: c_int = 94;
const FADE: c_int = 96;
/// How round a ball or a cylinder is.
const SEGMENTS: c_int = 24;

/// The physics world of the player's kart, and in it the spaces.
pub const WORLD: usize = 0x95A0A0;
const EVERYTHING: usize = 0x48;
const STATIC: usize = 0x32E0;
const GROUND: usize = 0x32E8;
const WALLS: usize = 0x3348;
const OBJECTS: usize = 0x3378;

// Functions of the physics engine
const CREATE_SPACE: usize = 0x312130;
const CREATE_BOX: usize = 0x314B10;
const CREATE_RAY: usize = 0x33A050;
const ALLOCATE: usize = 0x31EBC0;
const DESTROY: usize = 0x311C30;
const SET_POSITION: usize = 0x30F530;
const SET_ROTATION: usize = 0x30FD70;
const SET_CATEGORY: usize = 0x30F690;
const SET_COLLIDES: usize = 0x30F6A0;
const COLLIDE: usize = 0x30F6F0;
const FIND_REMOTE: usize = 0x1E91D0;
/// Decides what happens where two things touch: `(world, geom, other geom, contact, out surface)`.
const TOUCH: usize = 0x1E79D0;
/// How it begins, in whole instructions that work anywhere.
const TOUCH_START: [u8; 15] = [
    0x4C, 0x89, 0x44, 0x24, 0x18, 0x48, 0x89, 0x54, 0x24, 0x10, 0x53, 0x55, 0x56, 0x41, 0x54,
];
/// In a geom: the space it is in.
const PARENT: usize = 0x58;
/// In another player's kart: its space.
const REMOTE_SPACE: usize = 0x24E08;

/// The bits that make karts run into something.
const SOLID: u32 = 2;

const LONGEST_RAY: f32 = 10_000.0;
const MAXIMUM_OBJECTS: usize = 5_000;

#[derive(Clone, Copy)]
enum Kind {
    /// The engine's handle
    Model(c_int),
    /// A geom of the physics; null after its track has closed
    Solid(usize),
}

/// A place on a kart that an object is fixed to.
#[derive(Clone, Copy)]
struct Attachment {
    kart: i32,
    mount: Mount,
    /// Seen from the mount
    pose: Pose,
}

pub struct Object {
    script: ScriptId,
    kind: Kind,
    /// The engine's number for the animation that shows, or `0`
    pub clip: c_int,
    opacity: f32,
    attachment: Option<Attachment>,
    /// Its place on the kart is unknown yet, or its kart doesn't show or is gone
    is_lost: bool,
    /// The view that doesn't show it, or `0`
    hidden_view: c_int,
}

thread_local! {
    static OBJECTS_MADE: RefCell<BTreeMap<u32, Object>> = RefCell::default();
    static LAST_NUMBER: Cell<u32> = const { Cell::new(0) };
    /// The space of all solid boxes, while there are any.
    static SPACE: Cell<usize> = const { Cell::new(0) };
    /// The surfaces of the solid boxes whose friction a script has set, by their geoms.
    static SURFACES: RefCell<BTreeMap<usize, Surface>> = const { RefCell::new(BTreeMap::new()) };
    /// The ray that all questions use.
    static RAY: Cell<usize> = const { Cell::new(0) };
}

/// A number for an object, a kart or a ghost, never used twice.
pub fn next_number() -> u32 {
    LAST_NUMBER.set(LAST_NUMBER.get() + 1);
    LAST_NUMBER.get()
}

/// # Safety
/// The place must hold a `T`.
pub unsafe fn read<T: Copy>(place: usize) -> T {
    // SAFETY: guaranteed by the caller.
    unsafe { (place as *const T).read_unaligned() }
}

/// The address of something in the world of the player's kart.
pub fn in_world<T: Copy>(offset: usize) -> T {
    // SAFETY: the worlds are static data.
    unsafe { game::read(WORLD + offset) }
}

fn color_code(color: Color) -> c_int {
    let part = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as c_int;
    part(color.red) << 16 | part(color.green) << 8 | part(color.blue)
}

fn check_size(length: f32) -> Result<f64, Refusal> {
    vehicle::check_range(length, 0.001..=10_000.0)?;
    Ok(f64::from(length))
}

/// A file of the script's or one of the game's, which may be in an archive.
pub fn find_file(path: &str, folder: &Path) -> Result<CString, Refusal> {
    let own = folder.join(path);
    if !own.is_file() {
        return Ok(ansi::encode(path));
    }
    ansi::path(&own)
        .ok_or_else(|| Refusal::Failed(format!("the game can't use the path {}", own.display())))
}

/// Makes a model, and gives its opacity too.
fn make_model(shape: &ObjectShape, folder: &Path) -> Result<(c_int, f32), Refusal> {
    let mut handle: c_int = 0;
    let out = &raw mut handle;
    // SAFETY: the engine is there whenever scripts run. All calls get the arguments they take, and
    // the matrix, which says where the shape is in the model, lives until they return.
    let (failed, opacity) = unsafe {
        let call = game::engine();
        let middle = matrix(&Pose::default());
        let middle = middle.as_ptr();
        match *shape {
            ObjectShape::Box { size, color } => {
                let [x, y, z] = [
                    check_size(size.x)?,
                    check_size(size.y)?,
                    check_size(size.z)?,
                ];
                let failed = call(BOX, out, x, y, z, color_code(color), middle);
                (failed, color.alpha)
            }
            ObjectShape::Ball { radius, color } => {
                let failed = call(BALL, out, check_size(radius)?, SEGMENTS, color_code(color));
                (failed, color.alpha)
            }
            ObjectShape::Cylinder {
                radius,
                height,
                color,
            } => {
                let (radius, height) = (check_size(radius)?, check_size(height)?);
                let failed = call(
                    CYLINDER,
                    out,
                    radius,
                    height,
                    SEGMENTS,
                    color_code(color),
                    middle,
                );
                (failed, color.alpha)
            }
            ObjectShape::Model { path } => {
                let path = path.read();
                let file = find_file(&path, folder)?;
                let no_paint: *const u8 = std::ptr::null();
                let failed = call(LOAD, out, file.as_ptr(), no_paint, 0);
                if failed != 0 || handle == 0 {
                    return Err(Refusal::Failed(format!("the game can't load {path}")));
                }
                (failed, 1.0)
            }
            ObjectShape::SolidBox { .. } => return Err("a solid box is no model".into()),
        }
    };
    if failed != 0 || handle == 0 {
        return Err("the game can't make this".into());
    }
    if opacity < 1.0 {
        fade_parts(handle, opacity);
        hide(handle, opacity <= 0.0);
    }
    Ok((handle, opacity))
}

pub fn hide(handle: c_int, is_hidden: bool) {
    // SAFETY: the model exists, and the call takes one more number.
    unsafe { game::engine()(HIDE, handle, c_int::from(is_hidden)) };
}

/// The address of one of the engine's models.
pub fn find_model(handle: c_int) -> Option<usize> {
    const MODELS: usize = 0x975990;
    const FIND_MODEL: usize = 0x1C0910;
    // SAFETY: the function looks the handle up in the engine's list and answers null if it isn't
    // there.
    let model = unsafe {
        let find: unsafe extern "C" fn(usize, c_int) -> usize =
            transmute(game::base() + FIND_MODEL);
        find(game::read(MODELS), handle)
    };
    (model != 0).then_some(model)
}

/// In a model: how many levels of detail it has. The model of a track has none.
const LEVELS: usize = 492;

/// Whether a model has named parts, which the engine expects without looking.
pub fn has_parts(handle: c_int) -> bool {
    // SAFETY: the model exists.
    find_model(handle).is_some_and(|model| unsafe { read::<c_int>(model + LEVELS) } > 0)
}

/// Fades a model. The engine draws faded parts with a texture among the solid ones, in the order
/// of their distance, so they would hide what comes after them. This moves them behind all other
/// solid parts.
pub fn fade_parts(handle: c_int, opacity: f32) {
    const LEVEL: usize = 496;
    const NODES: usize = 16;
    const NODE: usize = 24;
    const NODE_SIZE: usize = 1016;
    const PARTS: usize = 672;
    const PART: usize = 680;
    const PART_SIZE: usize = 128;
    const FLAGS: usize = 8;
    /// The height of its middle, which the engine only uses for the distance
    const MIDDLE: usize = 60;
    const IS_LAST: u32 = 0x10;
    /// Parts with the same texture are drawn together, the closest first. This much further, a
    /// faded one doesn't pull the others to the end or gets pulled to the front by them.
    const FURTHER: f32 = 10_000.0;

    let Some(model) = find_model(handle) else {
        return;
    };
    // SAFETY: the model exists, and its lists have the lengths they say.
    unsafe {
        // The last number keeps the model's far side from showing through
        game::engine()(FADE, handle, f64::from(opacity.clamp(0.0, 1.0)), 1);
        for level in 0..read::<c_int>(model + LEVELS).max(0) as usize {
            let level: usize = read(model + LEVEL + 8 * level);
            for node in 0..read::<c_int>(level + NODES).max(0) as usize {
                let node = read::<usize>(level + NODE) + NODE_SIZE * node;
                for part in 0..read::<c_int>(node + PARTS).max(0) as usize {
                    let part = read::<usize>(node + PART) + PART_SIZE * part;
                    let (flags, middle) = ((part + FLAGS) as *mut u32, (part + MIDDLE) as *mut f32);
                    let is_last = flags.read() & IS_LAST != 0;
                    if is_last != (opacity < 1.0) {
                        flags.write(flags.read() ^ IS_LAST);
                        middle.write(middle.read() + if is_last { -FURTHER } else { FURTHER });
                    }
                }
            }
        }
    }
}

pub fn place_solid(geom: usize, pose: &Pose) {
    let matrix = matrix(pose);
    let rows = [0, 1, 2].map(|row| [matrix[row][0], matrix[row][1], matrix[row][2], 0.0]);
    let Vec3 { x, y, z } = pose.position;
    // SAFETY: the geom exists, and the functions take these arguments.
    unsafe {
        let set_rotation: unsafe extern "C" fn(usize, *const [[f32; 4]; 3]) =
            transmute(game::base() + SET_ROTATION);
        let set_position: unsafe extern "C" fn(usize, f32, f32, f32) =
            transmute(game::base() + SET_POSITION);
        set_rotation(geom, &rows);
        set_position(geom, x, y, z);
    }
}

fn make_solid(size: Vec3) -> Result<usize, Refusal> {
    for length in [size.x, size.y, size.z] {
        check_size(length)?;
    }
    let world: usize = in_world(STATIC);
    if !state::is_open() || world == 0 {
        return Err("there is no track to put a solid box on".into());
    }
    // SAFETY: the world's space exists as long as the track, which is open, and the functions take
    // these arguments.
    unsafe {
        let space = match SPACE.get() {
            0 => {
                let create: unsafe extern "C" fn(usize) -> usize =
                    transmute(game::base() + CREATE_SPACE);
                let space = create(world);
                for (function, bits) in [(SET_CATEGORY, SOLID), (SET_COLLIDES, 0)] {
                    let set: unsafe extern "C" fn(usize, u32) = transmute(game::base() + function);
                    set(space, bits);
                }
                SPACE.set(space);
                space
            }
            space => space,
        };
        let create: unsafe extern "C" fn(usize, f32, f32, f32) -> usize =
            transmute(game::base() + CREATE_BOX);
        match create(space, size.x, size.y, size.z) {
            0 => Err("the game can't make this".into()),
            geom => Ok(geom),
        }
    }
}

/// How a solid box feels, as the engine takes it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Surface {
    /// The strongest force along the surface, in newtons
    friction: f32,
    /// How much of the speed comes back. Up to 3 it changes nothing clear, and 5 throws a kart back,
    /// so scripts can't set it.
    bounce: f32,
    /// How much of an overlap each step takes away
    correction: f32,
    /// How much a contact gives way
    softness: f32,
}

impl Surface {
    /// With what the engine itself takes for a box
    fn new(friction: f32) -> Self {
        Self {
            friction,
            bounce: 0.0,
            correction: 0.005,
            softness: 0.00005,
        }
    }
}

type Touch = unsafe extern "C" fn(usize, usize, usize, usize, *mut Surface) -> c_int;

/// The engine's function, once the hook has led it to its own.
static TOUCH_BEFORE: AtomicUsize = AtomicUsize::new(0);

fn hook_touch() -> Result<(), Refusal> {
    if TOUCH_BEFORE.load(Relaxed) != 0 {
        return Ok(());
    }
    // SAFETY: a solid box exists, so this is a known game on its main thread. `touch` fits the
    // function, and scripts never run in the middle of a step.
    let before = unsafe {
        game::detour(
            game::base() + TOUCH,
            &TOUCH_START,
            touch as *const () as usize,
        )
    }
    .map_err(|error| Refusal::Failed(format!("the game's physics can't be hooked: {error}")))?;
    TOUCH_BEFORE.store(before, Relaxed);
    Ok(())
}

unsafe extern "C" fn touch(
    world: usize,
    a: usize,
    b: usize,
    contact: usize,
    out: *mut Surface,
) -> c_int {
    /// Take what is in `out`
    const OWN_SURFACE: c_int = 0;
    let own = SPACE.get();
    let surface = [a, b].into_iter().find_map(|geom| {
        // SAFETY: the engine passes two geoms.
        let is_box = own != 0 && unsafe { read::<usize>(geom + PARENT) } == own;
        is_box
            .then(|| SURFACES.with_borrow(|surfaces| surfaces.get(&geom).copied()))
            .flatten()
    });
    // SAFETY: the engine passes room for a surface. Nothing can call this before `hook_touch` has
    // stored the original, as it runs on the same thread.
    unsafe {
        if let Some(surface) = surface {
            out.write(surface);
            return OWN_SURFACE;
        }
        let before: Touch = transmute(TOUCH_BEFORE.load(Relaxed));
        before(world, a, b, contact, out)
    }
}

pub fn set_friction(script: ScriptId, number: u32, friction: f32) -> Result<(), Refusal> {
    const MOST_FRICTION: f32 = 10_000.0;
    vehicle::check_range(friction, 0.0..=MOST_FRICTION)?;
    let geom = match own_object(script, number) {
        Some(Kind::Solid(geom)) if geom != 0 => geom,
        Some(Kind::Model(_)) => return Err("only a solid box has friction".into()),
        _ => return Err("the solid box is gone".into()),
    };
    hook_touch()?;
    SURFACES.with_borrow_mut(|surfaces| surfaces.insert(geom, Surface::new(friction)));
    Ok(())
}

fn destroy(geom: usize) {
    SURFACES.with_borrow_mut(|surfaces| surfaces.remove(&geom));
    if geom != 0 {
        // SAFETY: the geom or space exists. It leaves the space it is in by itself.
        unsafe {
            let destroy: unsafe extern "C" fn(usize) = transmute(game::base() + DESTROY);
            destroy(geom);
        }
    }
}

pub fn create(
    script: ScriptId,
    shape: &ObjectShape,
    folder: &Path,
    pose: &Pose,
) -> Result<u32, Refusal> {
    let pose = vehicle::check_pose(pose)?;
    if !game::is_hooked() {
        return Err("the game isn't running".into());
    }
    if OBJECTS_MADE.with_borrow(|objects| objects.len()) >= MAXIMUM_OBJECTS {
        return Err(Refusal::Failed(format!(
            "there are {MAXIMUM_OBJECTS} objects already"
        )));
    }
    let (kind, opacity) = match shape {
        ObjectShape::SolidBox { size } => (Kind::Solid(make_solid(*size)?), 1.0),
        _ => {
            let (handle, opacity) = make_model(shape, folder)?;
            (Kind::Model(handle), opacity)
        }
    };
    place_kind(&kind, &pose);
    let number = next_number();
    let object = Object {
        script,
        kind,
        clip: 0,
        opacity,
        attachment: None,
        is_lost: false,
        hidden_view: 0,
    };
    OBJECTS_MADE.with_borrow_mut(|objects| objects.insert(number, object));
    Ok(number)
}

pub fn place_model(handle: c_int, pose: &Pose) {
    let matrix = matrix(pose);
    // SAFETY: the model exists, and the engine copies the matrix.
    unsafe { game::engine()(PLACE, handle, matrix.as_ptr()) };
}

fn place_kind(kind: &Kind, pose: &Pose) {
    match kind {
        Kind::Model(handle) => place_model(*handle, pose),
        Kind::Solid(0) => {}
        Kind::Solid(geom) => place_solid(*geom, pose),
    }
}

fn own_object(script: ScriptId, number: u32) -> Option<Kind> {
    OBJECTS_MADE.with_borrow(|objects| {
        let object = objects.get(&number)?;
        (object.script == script).then_some(object.kind)
    })
}

/// The engine's handle for the model of an object.
pub fn model(script: ScriptId, number: u32) -> Result<c_int, Refusal> {
    match own_object(script, number) {
        Some(Kind::Model(handle)) => Ok(handle),
        Some(Kind::Solid(_)) => Err("a solid box is no model".into()),
        None => Err("the object is gone".into()),
    }
}

/// Where an object is, unless its kart doesn't show or it is gone.
pub fn pose(script: ScriptId, number: u32) -> Option<Pose> {
    let model = find_model(model(script, number).ok()?)?;
    let is_lost = change(number, |object| object.is_lost)?;
    // SAFETY: the model exists and has its place in it.
    (!is_lost).then(|| pose_of(&unsafe { read(model + mounts::MATRIX) }))
}

/// Changes what the hook knows of an object. The engine must not be called meanwhile: a crash there
/// would leave the objects borrowed.
pub fn change<R>(number: u32, change: impl FnOnce(&mut Object) -> R) -> Option<R> {
    OBJECTS_MADE.with_borrow_mut(|objects| objects.get_mut(&number).map(change))
}

/// Shows or hides an object, if that changes.
fn set_lost(number: u32, handle: c_int, is_lost: bool) {
    let is_hidden = change(number, |object| {
        let was_lost = std::mem::replace(&mut object.is_lost, is_lost);
        (was_lost != is_lost).then_some(is_lost || object.opacity <= 0.0)
    });
    if let Some(is_hidden) = is_hidden.flatten() {
        hide(handle, is_hidden);
    }
}

fn set_hidden_view(number: u32, handle: c_int, view: c_int) {
    let before = change(number, |object| {
        std::mem::replace(&mut object.hidden_view, view)
    });
    if before != Some(view) {
        // SAFETY: the model exists, and the call takes one more number.
        unsafe { game::engine()(HIDE_IN_VIEW, handle, view) };
    }
}

pub fn attach(
    script: ScriptId,
    number: u32,
    kart: i32,
    mount: Mount,
    pose: &Pose,
) -> Result<(), Refusal> {
    let handle = model(script, number)?;
    let pose = vehicle::check_pose(pose)?;
    mounts::check(kart, mount)?;
    change(number, |object| {
        object.attachment = Some(Attachment { kart, mount, pose });
    });
    // Until the next picture has its place
    set_lost(number, handle, true);
    Ok(())
}

pub fn detach(script: ScriptId, number: u32) {
    if let Ok(handle) = model(script, number) {
        end_attachment(number, handle, false);
    }
}

fn end_attachment(number: u32, handle: c_int, is_lost: bool) {
    change(number, |object| object.attachment = None);
    set_hidden_view(number, handle, 0);
    set_lost(number, handle, is_lost);
}

/// The attached objects, with their models.
fn attached() -> Vec<(u32, c_int, Attachment)> {
    OBJECTS_MADE.with_borrow(|objects| {
        let attached = objects.iter().filter_map(|(number, object)| {
            let Kind::Model(handle) = object.kind else {
                return None;
            };
            Some((*number, handle, object.attachment?))
        });
        attached.collect()
    })
}

/// Puts the attached objects where their karts are. After the game has posed the karts, and before
/// the engine draws them.
pub fn follow() {
    for (number, handle, attachment) in attached() {
        let place = mounts::find(attachment.kart, attachment.mount);
        if let Some(place) = place {
            let pose = mounts::on(&place.pose, &attachment.pose);
            place_kind(&Kind::Model(handle), &pose);
            set_hidden_view(number, handle, place.hidden_view);
        }
        set_lost(number, handle, place.is_none());
    }
}

/// Lets go of the karts that are gone: another driver can get the number.
pub fn frame() {
    leave(|kart| !mounts::is_there(kart));
}

fn leave(is_gone: impl Fn(i32) -> bool) {
    for (number, handle, attachment) in attached() {
        if is_gone(attachment.kart) {
            end_attachment(number, handle, true);
        }
    }
}

pub fn place(script: ScriptId, number: u32, pose: &Pose) {
    if let (Ok(pose), Some(kind)) = (vehicle::check_pose(pose), own_object(script, number)) {
        detach(script, number);
        place_kind(&kind, &pose);
    }
}

pub fn fade(script: ScriptId, number: u32, opacity: f32) {
    if let Some(Kind::Model(handle)) = own_object(script, number)
        && opacity.is_finite()
    {
        fade_parts(handle, opacity);
        let is_lost = change(number, |object| {
            object.opacity = opacity;
            object.is_lost
        });
        hide(handle, opacity <= 0.0 || is_lost == Some(true));
    }
}

fn free_kind(kind: &Kind) {
    match kind {
        Kind::Model(handle) => {
            // SAFETY: the model exists.
            unsafe { game::engine()(FREE, *handle) };
        }
        Kind::Solid(geom) => destroy(*geom),
    }
}

/// Frees an object, if this script has it.
pub fn free(script: ScriptId, number: u32) {
    let object = OBJECTS_MADE.with_borrow_mut(|objects| {
        objects
            .get(&number)
            .is_some_and(|object| object.script == script)
            .then(|| objects.remove(&number))
            .flatten()
    });
    if let Some(object) = object {
        free_kind(&object.kind);
    }
}

/// Frees what a stopped script had.
pub fn remove(script: ScriptId) {
    let numbers: Vec<u32> = OBJECTS_MADE.with_borrow(|objects| {
        let own = objects.iter().filter(|(_, object)| object.script == script);
        own.map(|(number, _)| *number).collect()
    });
    for number in numbers {
        free(script, number);
    }
}

/// Takes the solid boxes away before the track closes, which ends the space they are in, and the
/// other objects off their karts.
pub fn close() {
    leave(|_| true);
    OBJECTS_MADE.with_borrow_mut(|objects| {
        for object in objects.values_mut() {
            if let Kind::Solid(geom) = &mut object.kind {
                destroy(std::mem::take(geom));
            }
        }
    });
    destroy(SPACE.take());
}

// ---- Rays ----

/// A place where two things touch, as the physics engine tells it.
#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
struct Contact {
    point: [f32; 4],
    normal: [f32; 4],
    depth: f32,
    unknown: u32,
    geoms: [usize; 2],
    sides: [i32; 2],
}

/// The object of another player's kart in the engine. Only for the hooked game.
pub fn remote_object(body: i32) -> Option<usize> {
    // SAFETY: the function looks the handle up and answers null if it isn't there.
    let object = unsafe {
        let find: unsafe extern "C" fn(c_int) -> usize = transmute(game::base() + FIND_REMOTE);
        find(body)
    };
    (object != 0).then_some(object)
}

/// The spaces that tell what was hit.
struct Spaces {
    kinds: Vec<(usize, HitKind, i32)>,
}

impl Spaces {
    fn new() -> Self {
        let mut kinds = vec![
            (in_world(GROUND), HitKind::GROUND, 0),
            (in_world(WALLS), HitKind::WALL, 0),
            (in_world(OBJECTS), HitKind::OBJECT, 0),
            (SPACE.get(), HitKind::SOLID_BOX, 0),
        ];
        let simulated = state::player_vehicle().into_iter().chain(karts::handles());
        for (number, _) in simulated {
            if let Ok(vehicle) = vehicle::find(number) {
                kinds.push((vehicle.read(COLLISION_SPACE), HitKind::KART, number));
            }
        }
        for (number, body) in state::remote_bodies() {
            if let Some(object) = remote_object(body) {
                // SAFETY: the object has its space at this place.
                kinds.push((
                    unsafe { read(object + REMOTE_SPACE) },
                    HitKind::KART,
                    number,
                ));
            }
        }
        Self { kinds }
    }

    fn find(&self, geom: usize) -> (HitKind, i32) {
        let mut place = geom;
        // The ground is a space in a space in the world's; nothing is much deeper
        for _ in 0..8 {
            if place == 0 {
                break;
            }
            if let Some((_, kind, kart)) = self.kinds.iter().find(|(space, ..)| *space == place) {
                return (*kind, *kart);
            }
            // SAFETY: geoms and spaces have the space they are in at this place, or null.
            place = unsafe { read(place + PARENT) };
        }
        (HitKind::OTHER, 0)
    }
}

/// The nearest first, and of each kart only the nearest.
fn sort(hits: &mut Vec<RayHit>) {
    hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    let mut karts = vec![];
    hits.retain(|hit| {
        if hit.kind != HitKind::KART {
            return true;
        }
        let is_new = !karts.contains(&hit.kart);
        karts.push(hit.kart);
        is_new
    });
}

/// A kart that touches neither walls nor other karts may have no category left, and then a ray
/// doesn't find it either. This gives such karts one that nothing in the game uses, and returns
/// what they had: it must be written back before the next step of the physics.
///
/// # Safety
/// Only on the main thread, in an open event.
unsafe fn show_to_rays() -> Vec<(*mut u32, u32)> {
    const ONLY_FOR_RAYS: u32 = 0x8000_0000;
    let simulated = state::player_vehicle().into_iter().chain(karts::handles());
    simulated
        .filter_map(|(number, _)| {
            let space: usize = vehicle::find(number).ok()?.read(COLLISION_SPACE);
            let place = (space + CATEGORY_BITS) as *mut u32;
            // SAFETY: a space has its bits there.
            unsafe {
                let bits = (space != 0).then(|| place.read())?;
                (bits == 0).then(|| {
                    place.write(ONLY_FOR_RAYS);
                    (place, bits)
                })
            }
        })
        .collect()
}

pub fn cast_ray(from: Vec3, direction: Vec3, length: f32) -> Vec<RayHit> {
    /// Of a mesh only the closest triangle
    const CLOSEST: u32 = 0x40000;
    const ROOM: usize = 128;

    let is_far = vehicle::check_vector(from, FAR).is_err();
    let long = direction.length();
    if is_far || !state::is_open() || !(long > 1e-6 && long.is_finite() && length > 0.0) {
        return vec![];
    }
    let target: usize = in_world(EVERYTHING);
    if target == 0 || in_world::<usize>(STATIC) == 0 {
        return vec![];
    }
    let direction = direction * (1.0 / long);
    let mut contacts = [Contact::default(); ROOM];
    // SAFETY: the world is there. The functions take these arguments, and the ray is one of the
    // physics engine's own that is in no space.
    let count = unsafe {
        let ray = match RAY.get() {
            0 => {
                let allocate: unsafe extern "C" fn(usize) -> usize =
                    transmute(game::base() + ALLOCATE);
                let create: unsafe extern "C" fn(usize, usize, f32) -> usize =
                    transmute(game::base() + CREATE_RAY);
                let ray = create(allocate(144), 0, 1.0);
                let flags = (ray + 0xC) as *mut u32;
                flags.write(flags.read() | CLOSEST);
                RAY.set(ray);
                ray
            }
            ray => ray,
        };
        ((ray + 0x80) as *mut f32).write(length.min(LONGEST_RAY));
        let axes: usize = read(ray + 0x28);
        for (offset, part) in [
            (0x18, direction.x),
            (0x28, direction.y),
            (0x38, direction.z),
        ] {
            ((axes + offset) as *mut f32).write(part);
        }
        let set_position: unsafe extern "C" fn(usize, f32, f32, f32) =
            transmute(game::base() + SET_POSITION);
        set_position(ray, from.x, from.y, from.z);
        let collide: unsafe extern "C" fn(usize, usize, c_int, *mut Contact, c_int) -> c_int =
            transmute(game::base() + COLLIDE);
        let hidden = show_to_rays();
        let count = collide(
            ray,
            target,
            ROOM as c_int,
            contacts.as_mut_ptr(),
            size_of::<Contact>() as c_int,
        );
        for (place, bits) in hidden {
            place.write(bits);
        }
        count
    };
    let spaces = Spaces::new();
    let vector = |[x, y, z, _]: [f32; 4]| Vec3::new(x, y, z);
    let ray = RAY.get();
    let mut hits: Vec<_> = contacts
        .iter()
        .take(count.max(0) as usize)
        .map(|contact| {
            let [a, b] = contact.geoms;
            let (kind, kart) = spaces.find(if a == ray { b } else { a });
            RayHit {
                distance: contact.depth,
                point: vector(contact.point),
                normal: vector(contact.normal),
                kind,
                kart,
            }
        })
        .collect();
    sort(&mut hits);
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_have_a_code() {
        assert_eq!(color_code(Color::rgb(1.0, 0.5, 0.0)), 0xFF_80_00);
        assert_eq!(color_code(Color::rgb(9.0, -1.0, 0.0)), 0xFF_00_00);
    }

    #[test]
    fn hits_are_sorted_and_have_each_kart_once() {
        let hit = |distance, kind, kart| RayHit {
            distance,
            kind,
            kart,
            ..RayHit::default()
        };
        let mut hits = vec![
            hit(9.0, HitKind::GROUND, 0),
            hit(4.0, HitKind::KART, 7),
            hit(3.0, HitKind::KART, 7),
            hit(5.0, HitKind::KART, -1),
            hit(2.0, HitKind::WALL, 0),
            hit(6.0, HitKind::KART, 0),
        ];
        sort(&mut hits);
        let order: Vec<_> = hits.iter().map(|hit| hit.distance).collect();
        assert_eq!(order, [2.0, 3.0, 5.0, 6.0, 9.0]);
    }

    #[test]
    fn without_the_game_there_is_nothing_to_make_or_hit() {
        let ball = ObjectShape::Ball {
            radius: 1.0,
            color: Color::RED,
        };
        assert!(create(1, &ball, Path::new(""), &Pose::default()).is_err());
        assert!(cast_ray(Vec3::default(), Vec3::new(0.0, 0.0, 1.0), 10.0).is_empty());
        assert_eq!(size_of::<Contact>(), 64);
        assert!(set_friction(1, 7, 300.0).is_err());
        assert!(set_friction(1, 7, -1.0).is_err());
        assert!(set_friction(1, 7, f32::NAN).is_err());
    }
}
