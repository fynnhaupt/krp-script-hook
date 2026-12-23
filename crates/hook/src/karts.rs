//! Karts that scripts make: simulated ones and ghosts, which are only a picture. The recipes are
//! from `docs/research/spawning-karts.md` and `kart-models.md`.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_char, c_int};
use std::time::Instant;

use krp_script_hook_host::kart::{BLOCK_SIZE, Block};
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{
    Aid, Control, DriverPose, Gesture, GhostPose, KartControls, KartLook, Pose, Vec3,
};

use crate::vehicle::{self, Refusal};
use crate::{ansi, game, objects, state};

const CREATE_VEHICLE: c_int = 479;
const FREE_VEHICLE: c_int = 480;
/// Steering, throttle, brake, front brakes and clutch.
const CONTROLS: [c_int; 5] = [494, 495, 496, 497, 498];
const READ_VEHICLE: c_int = 512;
const READ_PARTS: c_int = 514;
const AUTO_SHIFT: c_int = 516;
const AUTO_CLUTCH: c_int = 520;
const SHIFT_HELP: c_int = 521;
const AUTO_IDLE: c_int = 522;
const CREATE_DESCRIPTION: c_int = 524;
const DEFAULT_SETUP: c_int = 525;
const POSE_PARTS: c_int = 526;
const FREE_DESCRIPTION: c_int = 528;

/// The physics world of the player's kart.
const WORLD: c_int = 1;

// Functions of the game
const LOAD_MODEL: usize = 0x64380;
const FREE_MODEL: usize = 0x737F0;
const POSE_MODEL: usize = 0x7C8A0;
const HIDE_MODEL: usize = 0x73570;
const SHOW_MODEL: usize = 0x735E0;
const SOUNDS_ON: usize = 0x74430;
const SOUNDS_OFF: usize = 0x744B0;
const LOAD_PARTICLES: usize = 0x74730;
const MOVE_PARTICLES: usize = 0x75BA0;
const FREE_PARTICLES: usize = 0x74C70;
const FIT_HELMET: usize = 0x2D210;
const FIT_BODYWORK: usize = 0x2AC70;

pub const MODEL_SIZE: usize = 0x80F8;
const PARTICLES_SIZE: usize = 756;
/// What the game knows of a vehicle at a moment, and poses a model with.
const STATE_SIZE: usize = BLOCK_SIZE;
const SETUP_SIZE: usize = 204;

pub const NO_SOUNDS: c_int = 1;
/// The inside, which only the player's own kart needs.
pub const NO_COCKPIT: c_int = 4;

/// One of the game's lists of what is installed.
struct List {
    pointer: usize,
    entry_size: usize,
    /// In an entry: the folder that it was found in; the id is at its start
    folder: usize,
    find: usize,
}

const KARTS: List = List {
    pointer: 0x6F7B98,
    entry_size: 7508,
    folder: 1436,
    find: 0x15220,
};
const BODYWORKS: List = List {
    pointer: 0x8F1580,
    entry_size: 756,
    folder: 356,
    find: 0x2ABF0,
};

const fn part_list(pointer: usize, entry_size: usize, find: usize) -> List {
    List {
        pointer,
        entry_size,
        folder: 32,
        find,
    }
}

const CHASSIS: List = part_list(0x8F6460, 4032, 0x2F6C0);
const ENGINES: List = part_list(0x8FD0E0, 4372, 0x303E0);
const TYRES: List = part_list(0x8F6868, 1500, 0x30730);
const FRONT_BUMPERS: List = part_list(0x8F1570, 5356, 0x30AE0);
const SIDEPODS: List = part_list(0x8F6450, 5356, 0x30E90);
const REAR_BUMPERS: List = part_list(0x8FD030, 5356, 0x31240);

/// # Safety
/// The game must have a function of this type at the address.
unsafe fn function<T: Copy>(rva: usize) -> T {
    let address = game::base() + rva;
    // SAFETY: guaranteed by the caller; a function pointer is as long as an address.
    unsafe { std::mem::transmute_copy(&address) }
}

impl List {
    /// The place of an entry in the list.
    fn index(&self, id: &CStr) -> Option<c_int> {
        let mut index = 0;
        // SAFETY: all lists have a function like this, which answers 0 if it finds the id.
        let failed = unsafe {
            let find: unsafe extern "C" fn(*mut c_int, *const c_char) -> c_int =
                function(self.find);
            find(&mut index, id.as_ptr())
        };
        (failed == 0).then_some(index)
    }

    /// The path of an entry's own folder, starting with the part of the content it belongs to.
    fn path(&self, kind: &str, id: &CStr) -> Result<(String, String), Refusal> {
        let index = self.index(id).ok_or_else(|| {
            Refusal::Failed(format!("{kind} {} is not installed", id.to_string_lossy()))
        })?;
        // SAFETY: the list has an entry with this index, with two texts in it.
        let (base, id) = unsafe {
            let list: usize = game::read(self.pointer);
            let entry = list + self.entry_size * index as usize;
            let text = |offset: usize| {
                let text = CStr::from_ptr((entry + offset) as *const c_char);
                ansi::decode(text.to_bytes())
            };
            (text(self.folder), text(0))
        };
        Ok((format!("{base}{kind}\\{id}"), id))
    }

    fn file(&self, kind: &str, id: &CStr) -> Result<CString, Refusal> {
        let (path, id) = self.path(kind, id)?;
        Ok(ansi::encode(&format!("{path}\\{id}.cfg")))
    }
}

/// The nine files that describe a kart to the engine.
fn files(look: &KartLook) -> Result<[CString; 9], Refusal> {
    check_texts(look)?;
    let id = ansi::encode(&look.kart);
    let missing = || Refusal::Failed(format!("kart {} is not installed", look.kart));
    let index = KARTS.index(&id).ok_or_else(missing)?;
    let kart = KARTS.file("karts", &id)?;
    let bodywork = BODYWORKS.file("bodyworks/kits", &fitting_bodywork(index, look)?)?;
    let mut ids = [[0_u8; 128]; 7];
    let [chassis, engine, tyres, driver, front, sides, rear] = &mut ids;
    // SAFETY: the engine reads two files and writes seven texts, which have ample room.
    let failed = unsafe {
        game::engine()(
            READ_PARTS,
            kart.as_ptr(),
            bodywork.as_ptr(),
            chassis.as_mut_ptr(),
            engine.as_mut_ptr(),
            tyres.as_mut_ptr(),
            driver.as_mut_ptr(),
            front.as_mut_ptr(),
            sides.as_mut_ptr(),
            rear.as_mut_ptr(),
        )
    };
    if failed != 0 {
        return Err("the game can't read the kart's files".into());
    }
    let [chassis, engine, tyres, driver, front, sides, rear] =
        ids.map(|id| ansi::encode(&ansi::text(&id)));
    let driver = format!("driver\\{}.cfg", driver.to_string_lossy());
    Ok([
        kart,
        bodywork,
        CHASSIS.file("chassis", &chassis)?,
        ENGINES.file("engines", &engine)?,
        TYRES.file("tyres", &tyres)?,
        ansi::encode(&driver),
        FRONT_BUMPERS.file("bodyworks/frontbumpers", &front)?,
        SIDEPODS.file("bodyworks/sidepods", &sides)?,
        REAR_BUMPERS.file("bodyworks/rearbumpers", &rear)?,
    ])
}

/// What the game's structs are made of.
trait Number {
    fn bytes(self) -> [u8; 4];
}

impl Number for f32 {
    fn bytes(self) -> [u8; 4] {
        self.to_le_bytes()
    }
}

impl Number for i32 {
    fn bytes(self) -> [u8; 4] {
        self.to_le_bytes()
    }
}

/// Memory for one of the game's structs, all zeros at first.
struct Memory(Box<[u64]>);

impl Memory {
    fn new(size: usize) -> Self {
        Self(vec![0; size.div_ceil(8)].into_boxed_slice())
    }

    fn pointer(&mut self) -> *mut u8 {
        self.0.as_mut_ptr().cast()
    }

    fn set(&mut self, offset: usize, value: impl Number) {
        // SAFETY: the callers' offsets lie in the struct.
        unsafe {
            self.pointer()
                .add(offset)
                .cast::<[u8; 4]>()
                .write(value.bytes());
        }
    }
}

/// The game has room for 32 bytes, with the zero.
fn check_texts(look: &KartLook) -> Result<(), Refusal> {
    let texts = [
        &look.kart,
        &look.bodywork,
        &look.paint,
        &look.intake,
        &look.intake_paint,
        &look.helmet,
        &look.helmet_paint,
        &look.suit_paint,
        &look.suit_font,
        &look.dash,
        &look.dash_paint,
        &look.name,
    ];
    match texts
        .into_iter()
        .find(|text| ansi::encode(text).as_bytes().len() > 31)
    {
        Some(text) => Err(Refusal::Failed(format!(
            "{text} is longer than 31 characters"
        ))),
        None => Ok(()),
    }
}

/// The places of a look's kart and bodywork in the game's lists, if they are installed.
pub fn check(look: &KartLook) -> Result<(c_int, c_int), Refusal> {
    check_texts(look)?;
    let missing = |what: &str, id: &str| Refusal::Failed(format!("{what} {id} is not installed"));
    let index = KARTS
        .index(&ansi::encode(&look.kart))
        .ok_or_else(|| missing("kart", &look.kart))?;
    let bodywork = BODYWORKS
        .index(&fitting_bodywork(index, look)?)
        .ok_or_else(|| missing("bodywork", &look.bodywork))?;
    Ok((index, bodywork))
}

/// Loads the models of a kart into one of the game's structs for it.
///
/// # Safety
/// The memory must be such a struct, with nothing in it that has to be freed.
pub unsafe fn load(model: *mut u8, look: &KartLook, flags: c_int) -> Result<(), Refusal> {
    type Load = unsafe extern "C" fn(
        *mut u8,
        c_int,
        c_int,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        c_int,
        *const c_char,
        *const c_char,
        *const c_char,
        c_int,
    ) -> c_int;
    let kart = ansi::encode(&look.kart);
    let (index, bodywork) = check(look)?;
    let (helmet, helmet_paint) = fitting_helmet(&kart, look);
    let [
        paint,
        intake,
        intake_paint,
        suit_paint,
        suit_font,
        name,
        dash,
        dash_paint,
    ] = [
        &look.paint,
        &look.intake,
        &look.intake_paint,
        &look.suit_paint,
        &look.suit_font,
        &look.name,
        &look.dash,
        &look.dash_paint,
    ]
    .map(|text| ansi::encode(text));
    let number = ansi::encode(&look.plate_number.to_string());
    // SAFETY: the function takes these arguments; the memory is guaranteed by the caller.
    unsafe {
        let load: Load = function(LOAD_MODEL);
        load(
            model,
            index,
            bodywork,
            paint.as_ptr(),
            intake.as_ptr(),
            intake_paint.as_ptr(),
            helmet.as_ptr(),
            helmet_paint.as_ptr(),
            suit_paint.as_ptr(),
            suit_font.as_ptr(),
            number.as_ptr(),
            c_int::from(look.has_colored_plates),
            name.as_ptr(),
            dash.as_ptr(),
            dash_paint.as_ptr(),
            flags,
        );
    }
    Ok(())
}

/// A function of the game that only takes one of its structs.
type Simple = unsafe extern "C" fn(*mut u8) -> c_int;

/// The models of a kart and its driver.
struct Model {
    model: Memory,
    /// How it is posed
    state: Memory,
}

impl Model {
    fn load(look: &KartLook, flags: c_int) -> Result<Self, Refusal> {
        let mut model = Memory::new(MODEL_SIZE);
        // SAFETY: the memory has the size of the struct and nothing in it.
        unsafe { load(model.pointer(), look, flags)? };
        let mut model = Self {
            model,
            state: Memory::new(STATE_SIZE),
        };
        // Or it would stand in the middle of the world until it is posed
        model.call(HIDE_MODEL);
        Ok(model)
    }

    fn call(&mut self, rva: usize) {
        // SAFETY: the callers pass functions that take a model.
        unsafe { function::<Simple>(rva)(self.model.pointer()) };
    }

    /// Fades all its parts, as the game's function `0x73790` does.
    fn fade(&mut self, opacity: f32) {
        /// In the struct: whether a second kart follows, and that one
        const HAS_SECOND: usize = 12_040;
        const SECOND: usize = 12_048;
        let models = [0, 57, 102, 540, 541, 586]
            .into_iter()
            .chain(4..16)
            .chain(218..223);
        let kart = self.model.pointer();
        // SAFETY: the offsets lie in the struct.
        let read = |offset: usize| unsafe { kart.add(offset).cast::<c_int>().read_unaligned() };
        for index in models {
            objects::fade_parts(read(4 * index), opacity);
            if read(HAS_SECOND) != 0 {
                objects::fade_parts(read(SECOND + 4 * index), opacity);
            }
        }
    }

    /// Shows it as its state says.
    fn pose(&mut self) {
        type PoseModel =
            unsafe extern "C" fn(*mut u8, *mut u8, c_int, *const u8, c_int, c_int) -> c_int;
        // SAFETY: the function takes these arguments; it needs no data for a dash.
        unsafe {
            let pose: PoseModel = function(POSE_MODEL);
            let no_dash = std::ptr::null();
            pose(self.model.pointer(), self.state.pointer(), 0, no_dash, 0, 0);
        }
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        self.call(FREE_MODEL);
    }
}

/// The bodywork, or the first one that fits the kart.
fn fitting_bodywork(kart: c_int, look: &KartLook) -> Result<CString, Refusal> {
    let bodywork = ansi::encode(&look.bodywork);
    if !bodywork.is_empty() && BODYWORKS.index(&bodywork).is_none() {
        return Err(Refusal::Failed(format!(
            "bodywork {} is not installed",
            look.bodywork
        )));
    }
    let mut fitting = [0_u8; 128];
    // SAFETY: the kart is in the list, and the function writes an id of at most 32 bytes or none.
    unsafe {
        let fit: unsafe extern "C" fn(c_int, *const c_char, *mut u8) -> c_int =
            function(FIT_BODYWORK);
        fit(kart, bodywork.as_ptr(), fitting.as_mut_ptr());
    }
    if fitting[0] == 0 {
        return Err(Refusal::Failed(format!("no bodywork fits {}", look.kart)));
    }
    Ok(ansi::encode(&ansi::text(&fitting)))
}

/// The helmet, or another one if it isn't made for the kart's kind of driver, without a paint.
fn fitting_helmet(kart: &CStr, look: &KartLook) -> (CString, CString) {
    let helmet = ansi::encode(&look.helmet);
    let mut fitting = [0_u8; 128];
    // SAFETY: the function writes a text of at most 112 bytes.
    let result = unsafe {
        let fit: unsafe extern "C" fn(*const c_char, *const c_char, *mut u8) -> c_int =
            function(FIT_HELMET);
        fit(kart.as_ptr(), helmet.as_ptr(), fitting.as_mut_ptr())
    };
    match result {
        0 => (helmet, ansi::encode(&look.helmet_paint)),
        1 => (ansi::encode(&ansi::text(&fitting)), CString::default()),
        _ => (CString::default(), CString::default()),
    }
}

/// A simulated kart.
struct Spawned {
    script: ScriptId,
    number: u32,
    vehicle: c_int,
    look: KartLook,
    model: Option<Model>,
    is_shown: bool,
    particles: Option<Memory>,
}

impl Drop for Spawned {
    fn drop(&mut self) {
        // SAFETY: all of it was made by the matching functions.
        unsafe {
            if let Some(model) = &mut self.model {
                model.call(SOUNDS_OFF);
            }
            if let Some(particles) = &mut self.particles {
                function::<Simple>(FREE_PARTICLES)(particles.pointer());
            }
            self.model = None;
            game::engine()(FREE_VEHICLE, self.vehicle);
        }
    }
}

struct Ghost {
    script: ScriptId,
    number: u32,
    /// The engine's description of the kart, with which it places its parts
    description: c_int,
    setup: Memory,
    model: Model,
    pose: Option<GhostPose>,
    opacity: f32,
}

impl Drop for Ghost {
    fn drop(&mut self) {
        // SAFETY: the handle came from the matching call.
        unsafe { game::engine()(FREE_DESCRIPTION, self.description) };
    }
}

thread_local! {
    static SPAWNED: RefCell<Vec<Spawned>> = const { RefCell::new(vec![]) };
    static GHOSTS: RefCell<Vec<Ghost>> = const { RefCell::new(vec![]) };
    /// Whether the physics is in the middle of its work, which would not survive a kart less.
    static IS_IN_STEP: Cell<bool> = const { Cell::new(false) };
    static LAST_POSE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Runs something in the middle of the physics' work.
pub fn in_step(run: impl FnOnce()) {
    IS_IN_STEP.set(true);
    run();
    IS_IN_STEP.set(false);
}

pub fn kart_number(number: u32) -> i32 {
    -(number as i32)
}

/// The engine's handle for a spawned kart.
pub fn handle(kart: i32) -> Option<c_int> {
    handles()
        .into_iter()
        .find(|(number, _)| *number == kart)
        .map(|(_, vehicle)| vehicle)
}

/// The numbers of all spawned karts, and the engine's handles for them.
pub fn handles() -> Vec<(i32, c_int)> {
    SPAWNED.with_borrow(|karts| {
        let alive = karts.iter().filter(|kart| kart.script != NOBODY);
        alive
            .map(|kart| (kart_number(kart.number), kart.vehicle))
            .collect()
    })
}

/// The owner of a kart that waits to be freed.
const NOBODY: ScriptId = ScriptId::MAX;

pub fn spawn(
    script: ScriptId,
    look: &KartLook,
    position: Vec3,
    heading: f32,
) -> Result<u32, Refusal> {
    if IS_IN_STEP.get() {
        return Err("no kart can be made in Script::telemetry".into());
    }
    if state::player_vehicle().is_none() || !state::has_sessions() {
        return Err("a kart needs an event that the player drives in".into());
    }
    let files = files(look)?;
    let [
        kart,
        bodywork,
        chassis,
        engine,
        tyres,
        driver,
        front,
        sides,
        rear,
    ] = files.each_ref().map(|file| file.as_ptr());
    let mut vehicle: c_int = 0;
    let no_id: *const c_char = std::ptr::null();
    // SAFETY: the engine writes a handle and reads the files, whose names live until it returns.
    // The last two arguments are no limited tyres, and no telemetry for the plugins, who would
    // take it for the player's.
    let failed = unsafe {
        game::engine()(
            CREATE_VEHICLE,
            &raw mut vehicle,
            WORLD,
            kart,
            bodywork,
            chassis,
            engine,
            tyres,
            driver,
            front,
            sides,
            rear,
            no_id,
            0,
            0,
        )
    };
    if failed != 0 || vehicle == 0 {
        return Err("the game can't make a kart of these parts".into());
    }
    let number = objects::next_number();
    SPAWNED.with_borrow_mut(|karts| {
        karts.push(Spawned {
            script,
            number,
            vehicle,
            look: *look,
            model: None,
            is_shown: false,
            particles: None,
        });
    });
    let finished = finish(number, vehicle, look, position, heading);
    if finished.is_err() {
        free(script, number);
    }
    finished.map(|()| number)
}

/// Puts a new vehicle on the track and gives it its looks.
fn finish(
    number: u32,
    handle: c_int,
    look: &KartLook,
    position: Vec3,
    heading: f32,
) -> Result<(), Refusal> {
    let kart = kart_number(number);
    let vehicle = vehicle::find(kart)?;
    vehicle.write(vehicle::SLIPSTREAM, 1_i32);
    // Before it is placed, or its engine doesn't run
    let mut aids = vec![AUTO_IDLE];
    if vehicle.has_gears() {
        aids.extend([AUTO_CLUTCH, SHIFT_HELP, AUTO_SHIFT]);
    }
    for aid in aids {
        // SAFETY: the vehicle exists, and the calls take one more number.
        unsafe { game::engine()(aid, handle, 1) };
    }
    vehicle::place(kart, position, heading, true)?;

    let mut model = Model::load(look, NO_COCKPIT)?;
    let mut particles = Memory::new(PARTICLES_SIZE);
    let (folder, _) = KARTS.path("karts", &ansi::encode(&look.kart))?;
    let folder = ansi::encode(&folder);
    // SAFETY: the functions take these arguments; the volumes count from 1.
    unsafe {
        let sounds: unsafe extern "C" fn(*mut u8, f32, f32) -> c_int = function(SOUNDS_ON);
        sounds(model.model.pointer(), 0.0, 0.0);
        let load: unsafe extern "C" fn(*mut u8, *const c_char) -> c_int = function(LOAD_PARTICLES);
        load(particles.pointer(), folder.as_ptr());
    }
    SPAWNED.with_borrow_mut(|karts| {
        if let Some(kart) = karts.iter_mut().find(|kart| kart.number == number) {
            kart.model = Some(model);
            kart.particles = Some(particles);
        }
    });
    Ok(())
}

/// The numbers of the spawned karts, and the addresses of what the game keeps for their sounds.
pub fn sounds() -> Vec<(i32, usize)> {
    const SOUNDS: usize = 0x5FB8 - 0x198;
    SPAWNED.with_borrow_mut(|karts| {
        karts
            .iter_mut()
            .filter_map(|kart| {
                let model = kart.model.as_mut()?.model.pointer();
                Some((kart_number(kart.number), model as usize + SOUNDS))
            })
            .collect()
    })
}

/// The address of a spawned kart's models.
pub fn block(kart: i32) -> Option<usize> {
    SPAWNED.with_borrow_mut(|karts| {
        let mut alive = karts.iter_mut().filter(|kart| kart.script != NOBODY);
        let own = alive.find(|own| kart_number(own.number) == kart)?;
        Some(own.model.as_mut()?.model.pointer() as usize)
    })
}

/// The state that a spawned kart's models were posed with.
pub fn drawn(kart: i32) -> Option<Block> {
    SPAWNED.with_borrow(|karts| {
        let mut alive = karts.iter().filter(|kart| kart.script != NOBODY);
        let own = alive.find(|own| kart_number(own.number) == kart)?;
        let state = &own.model.as_ref().filter(|_| own.is_shown)?.state;
        // SAFETY: the memory has the size of a block.
        Some(Block(unsafe {
            state.0.as_ptr().cast::<[u8; BLOCK_SIZE]>().read()
        }))
    })
}

pub fn is_own(script: ScriptId, kart: i32) -> bool {
    own(script, kart).is_some()
}

/// What the game calls a kart in the results.
pub struct Texts {
    pub name: CString,
    pub short: CString,
    pub category: CString,
}

pub fn texts(kart: i32) -> Option<Texts> {
    /// In an entry of the list: the names, and the categories with their count
    const NAME: usize = 136;
    const SHORT: usize = 200;
    const CATEGORY_COUNT: usize = 32;
    const CATEGORIES: usize = 36;
    let index = KARTS.index(&ansi::encode(&look(kart)?.kart))?;
    // SAFETY: the list has an entry with this index, with these texts in it. They are cut to the
    // room that the results have.
    unsafe {
        let entry = game::read::<usize>(KARTS.pointer) + KARTS.entry_size * index as usize;
        let text = |offset: usize, room: usize| {
            let text = CStr::from_ptr((entry + offset) as *const c_char).to_bytes();
            CString::new(&text[..text.len().min(room - 1)]).unwrap_or_default()
        };
        let has_category = ((entry + CATEGORY_COUNT) as *const c_int).read_unaligned() > 0;
        Some(Texts {
            name: text(NAME, 64),
            short: text(SHORT, 32),
            category: if has_category {
                text(CATEGORIES, 32)
            } else {
                CString::default()
            },
        })
    }
}

/// The engine's handle for a kart that this script has spawned.
fn own(script: ScriptId, kart: i32) -> Option<c_int> {
    SPAWNED.with_borrow(|karts| {
        let mut own = karts.iter().filter(|kart| kart.script == script);
        own.find(|own| kart_number(own.number) == kart)
            .map(|own| own.vehicle)
    })
}

pub fn set_control(
    script: ScriptId,
    kart: i32,
    control: Control,
    value: f32,
) -> Result<(), Refusal> {
    let vehicle = own(script, kart).ok_or("the kart is gone")?;
    vehicle::set_control(vehicle, control, value)
}

pub fn set_aid(script: ScriptId, kart: i32, aid: Aid, is_on: bool) -> Result<(), Refusal> {
    let vehicle = own(script, kart).ok_or("the kart is gone")?;
    vehicle::set_aid(vehicle, aid, is_on)
}

pub fn drive(script: ScriptId, kart: i32, controls: KartControls) {
    let Some(vehicle) = own(script, kart) else {
        return;
    };
    let KartControls {
        steer,
        throttle,
        brake,
        front_brakes,
        clutch,
    } = controls;
    let values = [
        (steer, -1.0),
        (throttle, 0.0),
        (brake, 0.0),
        (front_brakes, 0.0),
        (clutch, 0.0),
    ];
    for (call, (value, least)) in CONTROLS.into_iter().zip(values) {
        if value.is_finite() {
            // SAFETY: the vehicle exists, and the calls take one number.
            unsafe { game::engine()(call, vehicle, f64::from(value.clamp(least, 1.0))) };
        }
    }
}

pub fn create_ghost(script: ScriptId, look: &KartLook) -> Result<u32, Refusal> {
    if !state::is_open() {
        return Err("a ghost needs an event or a replay".into());
    }
    let files = files(look)?;
    let [
        kart,
        bodywork,
        chassis,
        engine,
        tyres,
        driver,
        front,
        sides,
        rear,
    ] = files.each_ref().map(|file| file.as_ptr());
    let mut description: c_int = 0;
    let mut setup = Memory::new(SETUP_SIZE);
    // SAFETY: as for the vehicle above; the setup has the size that the engine writes.
    let failed = unsafe {
        game::engine()(
            CREATE_DESCRIPTION,
            &raw mut description,
            kart,
            bodywork,
            chassis,
            engine,
            tyres,
            driver,
            front,
            sides,
            rear,
        )
    };
    if failed != 0 || description == 0 {
        return Err("the game can't make a kart of these parts".into());
    }
    // SAFETY: as above.
    unsafe { game::engine()(DEFAULT_SETUP, description, setup.pointer()) };
    let model = match Model::load(look, NO_COCKPIT | NO_SOUNDS) {
        Ok(model) => model,
        Err(refusal) => {
            // SAFETY: the description was just made.
            unsafe { game::engine()(FREE_DESCRIPTION, description) };
            return Err(refusal);
        }
    };
    let number = objects::next_number();
    GHOSTS.with_borrow_mut(|ghosts| {
        ghosts.push(Ghost {
            script,
            number,
            description,
            setup,
            model,
            pose: None,
            opacity: 1.0,
        });
    });
    Ok(number)
}

/// Where a ghost is, as the engine takes it.
#[repr(C)]
struct PartsPose {
    kart: [[f32; 4]; 4],
    flex: [f32; 4],
    front_turned: [f32; 2],
    front_speed: [f32; 2],
    rear_turned: f32,
    rear_speed: f32,
    tilt: [f32; 2],
    extra_steer: [f32; 2],
    steering: f32,
    has_cover: c_int,
    cover: f32,
}

impl PartsPose {
    fn new(ghost: &GhostPose, pose: &Pose) -> Self {
        let row =
            |part: fn(Vec3) -> f32| [pose.right, pose.up, pose.forward, pose.position].map(part);
        let number = |value: f32| if value.is_finite() { value } else { 0.0 };
        let speed = number(ghost.wheel_speed);
        Self {
            kart: [
                row(|axis| axis.x),
                row(|axis| axis.y),
                row(|axis| axis.z),
                [0.0, 0.0, 0.0, 1.0],
            ],
            flex: [0.0; 4],
            front_turned: [number(ghost.front_wheels) % 360.0; 2],
            front_speed: [speed; 2],
            rear_turned: number(ghost.rear_wheels) % 360.0,
            rear_speed: speed,
            tilt: [0.0; 2],
            extra_steer: [0.0; 2],
            steering: number(ghost.steering).clamp(-1.0, 1.0),
            has_cover: 0,
            cover: 0.0,
        }
    }
}

/// Writes what the driver does into the state that his model is posed with.
fn pose_driver(state: &mut Memory, driver: &DriverPose) {
    const IS_ABSENT: usize = 0x12E0;
    const IS_TUCKED: usize = 0x1364;
    const TUCK: usize = 0x1368;
    const RIGHT_HAND: usize = 0x136C;
    const RIGHT_PLACE: usize = 0x1370;
    const RIGHT_REACH: usize = 0x1378;
    const LOOK: usize = 0x138C;
    const LOOK_REACH: usize = 0x1398;
    /// In g, of which the head takes half
    const LEAN: usize = 0x13B4;

    let part = |value: f32, least: f32| {
        if value.is_finite() {
            value.clamp(least, 1.0)
        } else {
            0.0
        }
    };
    state.set(IS_ABSENT, i32::from(driver.is_absent));
    let tuck = part(driver.tuck, 0.0);
    state.set(IS_TUCKED, i32::from(tuck > 0.0));
    state.set(TUCK, tuck);
    let is_known = Gesture::ALL.contains(&driver.gesture);
    let progress = part(driver.gesture_progress, 0.0);
    state.set(RIGHT_HAND, if is_known { driver.gesture.0 } else { 0 });
    state.set(RIGHT_PLACE, progress);
    state.set(RIGHT_REACH, progress);
    let look = part(driver.look, -1.0);
    let side = match look {
        ..0.0 => 1,
        0.0 => 0,
        _ => 2,
    };
    state.set(LOOK, side);
    state.set(LOOK_REACH, look.abs());
    state.set(LEAN, 2.0 * part(driver.lean, -1.0));
}

impl Ghost {
    fn show(&mut self) {
        const THROTTLE: usize = 0x8C;
        const BRAKE: usize = 0x90;
        let Some((ghost, pose)) = self
            .pose
            .and_then(|ghost| Some((ghost, vehicle::check_pose(&ghost.pose).ok()?)))
        else {
            return;
        };
        if self.opacity <= 0.0 {
            self.model.call(HIDE_MODEL);
            return;
        }
        let parts = PartsPose::new(&ghost, &pose);
        // SAFETY: the engine reads the pose and the setup and writes a state of this size.
        unsafe {
            game::engine()(
                POSE_PARTS,
                self.description,
                self.model.state.pointer(),
                &raw const parts,
                self.setup.pointer(),
            );
        }
        for (offset, value) in [(THROTTLE, ghost.throttle), (BRAKE, ghost.brake)] {
            let value = if value.is_finite() { value } else { 0.0 };
            self.model.state.set(offset, value.clamp(0.0, 1.0));
        }
        pose_driver(&mut self.model.state, &ghost.driver);
        self.model.call(SHOW_MODEL);
        self.model.pose();
        self.model.fade(self.opacity);
    }
}

fn with_ghost(script: ScriptId, number: u32, change: impl FnOnce(&mut Ghost)) {
    // Out of the list meanwhile, or it would stay borrowed after a crash in the game's functions
    let ghost = GHOSTS.with_borrow_mut(|ghosts| {
        let own = |ghost: &Ghost| (ghost.script, ghost.number) == (script, number);
        let index = ghosts.iter().position(own)?;
        Some(ghosts.swap_remove(index))
    });
    if let Some(mut ghost) = ghost {
        change(&mut ghost);
        ghost.show();
        GHOSTS.with_borrow_mut(|ghosts| ghosts.push(ghost));
    }
}

pub fn place_ghost(script: ScriptId, number: u32, pose: &GhostPose) {
    let pose = *pose;
    with_ghost(script, number, |ghost| ghost.pose = Some(pose));
}

pub fn fade_ghost(script: ScriptId, number: u32, opacity: f32) {
    with_ghost(script, number, |ghost| {
        ghost.opacity = if opacity.is_finite() { opacity } else { 1.0 };
    });
}

/// Moves the models of the spawned karts to where the simulation has them. Right before the
/// world is drawn.
pub fn pose() {
    let now = Instant::now();
    let last = LAST_POSE.replace(Some(now)).unwrap_or(now);
    if SPAWNED.with_borrow(Vec::is_empty) {
        return;
    }
    let elapsed = if state::is_paused() {
        0.0
    } else {
        (now - last).as_secs_f32().min(0.1)
    };
    SPAWNED.with_borrow_mut(|karts| {
        for kart in karts.iter_mut().filter(|kart| kart.script != NOBODY) {
            let Some(model) = &mut kart.model else {
                continue;
            };
            // SAFETY: the vehicle exists, and the state has the size that the engine writes.
            let is_away = unsafe {
                // Takes nothing away from the game's own readers
                const NO_READER: c_int = -1;
                game::engine()(READ_VEHICLE, kart.vehicle, model.state.pointer(), NO_READER) != 0
            };
            if is_away == kart.is_shown {
                model.call(if is_away { HIDE_MODEL } else { SHOW_MODEL });
                kart.is_shown = !is_away;
            }
            if is_away {
                continue;
            }
            model.pose();
            if let Some(particles) = &mut kart.particles
                && elapsed > 0.0
            {
                // SAFETY: the function takes these arguments.
                unsafe {
                    let update: unsafe extern "C" fn(*mut u8, *mut u8, f32) -> c_int =
                        function(MOVE_PARTICLES);
                    update(particles.pointer(), model.state.pointer(), elapsed);
                }
            }
        }
    });
}

/// Frees the karts and ghosts that fit. In the middle of the physics' work, karts wait.
fn free_all(fits: impl Fn(ScriptId, u32) -> bool) {
    let ghosts: Vec<_> = GHOSTS.with_borrow_mut(|ghosts| {
        ghosts
            .extract_if(.., |ghost| fits(ghost.script, ghost.number))
            .collect()
    });
    drop(ghosts);
    SPAWNED.with_borrow_mut(|karts| {
        for kart in karts.iter_mut() {
            if fits(kart.script, kart.number) {
                kart.script = NOBODY;
            }
        }
    });
    if !IS_IN_STEP.get() {
        frame();
    }
}

/// Frees what waits for it.
pub fn frame() {
    let gone: Vec<_> = SPAWNED
        .with_borrow_mut(|karts| karts.extract_if(.., |kart| kart.script == NOBODY).collect());
    for kart in &gone {
        vehicle::forget(kart_number(kart.number), kart.vehicle);
    }
    drop(gone);
}

/// The parts and paints that a spawned kart was made with.
pub fn look(kart: i32) -> Option<KartLook> {
    SPAWNED.with_borrow(|karts| {
        let own = karts.iter().find(|own| kart_number(own.number) == kart)?;
        Some(own.look)
    })
}

/// Frees a kart or a ghost, if this script has it.
pub fn free(script: ScriptId, number: u32) {
    free_all(|owner, other| (owner, other) == (script, number));
}

/// Frees what a stopped script had.
pub fn remove(script: ScriptId) {
    free_all(|owner, _| owner == script);
}

/// Frees everything before the event closes: the game forgets the track, but not the karts.
pub fn close() {
    free_all(|_, _| true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ghost_has_the_layout_of_the_engine() {
        assert_eq!(size_of::<PartsPose>(), 132);
        assert_eq!(std::mem::offset_of!(PartsPose, rear_turned), 96);
        assert_eq!(std::mem::offset_of!(PartsPose, steering), 120);
        let ghost = GhostPose {
            steering: f32::NAN,
            front_wheels: 725.0,
            ..GhostPose::default()
        };
        let parts = PartsPose::new(&ghost, &ghost.pose);
        assert_eq!((parts.steering, parts.front_turned), (0.0, [5.0; 2]));
    }

    #[test]
    fn a_driver_does_only_what_is_known() {
        let mut state = Memory::new(STATE_SIZE);
        let mut posed = |driver: DriverPose| {
            pose_driver(&mut state, &driver);
            [
                0x12E0, 0x1364, 0x1368, 0x136C, 0x1370, 0x138C, 0x1398, 0x13B4,
            ]
            .map(|offset| {
                // SAFETY: the offsets lie in the state.
                unsafe { state.pointer().add(offset).cast::<u32>().read() }
            })
        };
        let bits = f32::to_bits;
        let cheering = DriverPose {
            gesture: Gesture::CHEER,
            gesture_progress: 0.5,
            look: -0.25,
            lean: 9.0,
            tuck: 0.75,
            is_absent: true,
        };
        let expected = [1, 1, bits(0.75), 5, bits(0.5), 1, bits(0.25), bits(2.0)];
        assert_eq!(posed(cheering), expected);
        let nonsense = DriverPose {
            gesture: Gesture(99),
            gesture_progress: f32::NAN,
            look: f32::NAN,
            lean: f32::INFINITY,
            tuck: -1.0,
            is_absent: false,
        };
        assert_eq!(posed(nonsense), [0; 8]);
    }

    #[test]
    fn without_an_event_there_are_no_karts() {
        let look = KartLook::default();
        assert!(spawn(1, &look, Vec3::default(), 0.0).is_err());
        assert!(create_ghost(1, &look).is_err());
        assert!(handles().is_empty());
        close();
    }
}
