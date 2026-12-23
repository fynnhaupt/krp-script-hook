//! Weather and light. Addresses and recipes are from `docs/research/live-conditions.md`.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_int};

use krp_script_hook_host::weather::{CLIENT, Record, SERVER, check};
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Color, Conditions, Light, Vec3, Weather};

use crate::game::{self, EngineCall};
use crate::lamps;
use crate::state::{self, Connection};
use crate::vehicle::{self, Refusal};

const SERVER_STATE: usize = 0x9954A4;

/// How wet the whole track is in the player's world, as the game last read it for a frame.
const WETNESS: usize = 0x95AEBC;
const TRACK_ID: usize = 0x67B900;
const TRACK_LAYOUT: usize = 0x67B920;

const AMBIENT: c_int = 71;
const FOG: c_int = 72;
/// Works out the light on things that don't move.
pub const BAKE: u32 = 73;
const SUN_DIRECTION: c_int = 180;
const SUN_COLOR: c_int = 181;
const SUN: usize = 0x8F15A8;
const FIND_OBJECT: usize = 0x1C0910;
const MODELS: usize = 0x975990;
const SKY: usize = 0x977144;
/// In a model: in which pass it is drawn, and its first level of detail.
const PASS: usize = 272;
const LEVEL: usize = 496;
/// The sky's own pass ignores the materials, the one of the background doesn't.
const SKY_PASS: i32 = 0x20;
const BACKGROUND_PASS: i32 = 0x40;
const MATERIAL_SIZE: usize = 56;
/// In a material: ambient and direct light.
const MATERIAL_LIGHT: usize = 4;

/// So long the light has to stand still, or has to be moving, until walls and trees get it.
const SETTLED: f32 = 0.25;
const LONGEST: f32 = 3.0;

struct HeldWeather {
    script: ScriptId,
    record: Record,
    wetness: f32,
    /// What the game had in each of the records that have `record` now
    before: Vec<(*mut Record, Record)>,
    wetness_before: f32,
}

impl HeldWeather {
    fn before(&self, place: *mut Record) -> Option<Record> {
        let mut all = self.before.iter();
        all.find(|(other, _)| *other == place)
            .map(|(_, record)| *record)
    }

    /// Notes what the game wants in a record.
    fn note(&mut self, place: *mut Record, record: Record) {
        self.before.retain(|(other, _)| *other != place);
        self.before.push((place, record));
    }

    /// Notes how wet somebody else's server has made the track, which nothing else changes in the
    /// player's world. Returns true if it did.
    fn note_wetness(&mut self, now: f32) -> bool {
        /// Far more than a wetness changes on its way through the engine
        const TOLERANCE: f32 = 1e-6;
        let is_other = (now - marked(self.wetness)).abs() > TOLERANCE;
        if is_other {
            self.wetness_before = now;
        }
        is_other
    }

    /// Notes what the records of the current session have, unless it is the script's.
    fn note_current(&mut self) {
        for place in current_records() {
            // SAFETY: the records are static data.
            let record = unsafe { place.read() };
            if record != self.record || self.before(place).is_none() {
                self.note(place, record);
            }
        }
    }
}

struct HeldLight {
    script: ScriptId,
    light: Light,
    /// What walls and trees have, and since when the light is another one or stands still
    baked: Option<Light>,
    since_baked: f32,
    since_changed: f32,
}

/// The sky's model while it is tinted, with what it had before.
struct Tinted {
    handle: c_int,
    materials: Vec<[f32; 6]>,
}

thread_local! {
    static WEATHER: RefCell<Option<HeldWeather>> = const { RefCell::new(None) };
    /// What the server has changed its weather to, until the player has it
    static FROM_SERVER: Cell<Option<Record>> = const { Cell::new(None) };
    static LIGHT: RefCell<Option<HeldLight>> = const { RefCell::new(None) };
    /// The light that the game wants, from the engine calls it makes.
    static GAME_LIGHT: Cell<Option<Light>> = const { Cell::new(None) };
    static TINTED: RefCell<Option<Tinted>> = const { RefCell::new(None) };
}

/// A function of a known game, which must have this type.
macro_rules! function {
    ($rva:literal, fn($($argument:ty),*) $(-> $result:ty)?) => {
        std::mem::transmute::<usize, unsafe extern "C" fn($($argument),*) $(-> $result)?>(
            game::base() + $rva,
        )
    };
}

// ---- Weather ----

/// Whether the server runs in this game.
fn has_server() -> bool {
    // SAFETY: static data; the callers have an open event.
    unsafe { game::read::<i32>(SERVER_STATE) != 0 }
}

fn session_number() -> i32 {
    let mut values = [0_i32; 8];
    // SAFETY: the function writes five numbers.
    unsafe { function!(0x144370, fn(*mut i32) -> c_int)(values.as_mut_ptr()) };
    values[0]
}

/// The client's record for the current session.
fn record() -> Option<*mut Record> {
    const CURRENT: i32 = -1;
    if !state::has_sessions() {
        return None;
    }
    // SAFETY: an event is open.
    unsafe { CLIENT.record(CURRENT) }
}

/// The records of the current session, of the client and of the server.
fn current_records() -> impl Iterator<Item = *mut Record> {
    let own = record();
    let server = if own.is_some() && has_server() {
        // SAFETY: the server has the event that is open.
        unsafe { SERVER.record(session_number()) }
    } else {
        None
    };
    own.into_iter().chain(server)
}

fn wetness() -> f32 {
    // SAFETY: static data.
    unsafe { game::read(WETNESS) }
}

/// The same as it is right now, which can be newer.
fn exact_wetness() -> f32 {
    // SAFETY: static data.
    unsafe { CLIENT.wetness() }
}

/// What a script's wetness becomes in the player's world on somebody else's server: too little off to
/// matter, but the server's own wetness can be told from it, also a full or a dry one.
fn marked(wetness: f32) -> f32 {
    const MARK: f32 = 1e-5;
    if wetness < 0.5 {
        wetness + MARK
    } else {
        wetness - MARK
    }
}

/// Copies the weather of now to the sessions that come next.
///
/// # Safety
/// As for [`game::write`], with places for records.
pub unsafe fn copy_to(places: &[usize]) {
    let Some(current) = record() else { return };
    WEATHER.with_borrow_mut(|held| {
        for place in places {
            let place = (game::base() + place) as *mut Record;
            if let Some(held) = held
                && let Some(before) = held.before(current)
            {
                held.note(place, before);
            }
            // SAFETY: guaranteed by the caller; the record is static data.
            unsafe { place.write(current.read()) };
        }
    });
}

/// Switches everything to other weather. Both worlds, both sessions and the picture each have
/// their own.
fn switch(to: Record, wetness: Option<f32>) {
    let Some(own) = record() else { return };
    let session = session_number();
    let has_server = has_server();
    // SAFETY: an event is open, on both sides if the server runs here, and the records are static
    // data.
    unsafe {
        own.write(to);
        CLIENT.set(session, &to);
        if has_server {
            if let Some(record) = SERVER.record(session) {
                record.write(to);
            }
            SERVER.set(session, &to);
        }
    }
    let mut track: c_int = 0;
    // SAFETY: the functions read the names of the open track and its files.
    unsafe {
        let id = (game::base() + TRACK_ID) as *const std::ffi::c_char;
        let layout = (game::base() + TRACK_LAYOUT) as *const std::ffi::c_char;
        let find = function!(
            0x13AA0,
            fn(*mut c_int, *const std::ffi::c_char, *const std::ffi::c_char) -> c_int
        );
        if !CStr::from_ptr(id).is_empty() && find(&raw mut track, id, layout) == 0 {
            // Does nothing if the sky is the same
            function!(0x1A1B0, fn(c_int, c_int) -> c_int)(track, to.conditions);
        }
        function!(0x19CB0, fn(f32, f32) -> c_int)(to.wind_speed, to.wind_direction);
    }
    if let Some(wetness) = wetness {
        let side = if has_server { SERVER } else { CLIENT };
        // SAFETY: as above.
        unsafe { side.set_wetness(wetness) };
    }
}

/// Switches to what a script holds.
fn switch_to_held(to: Record, wetness: Option<f32>) {
    let mark = |wetness| {
        if has_server() {
            wetness
        } else {
            marked(wetness)
        }
    };
    switch(to, wetness.map(mark));
}

pub fn weather() -> Option<Weather> {
    let record = record()?;
    // SAFETY: static data.
    let record = unsafe { record.read() };
    Some(Weather {
        conditions: Conditions(record.conditions),
        air_temperature: record.air_temperature,
        track_temperature: record.track_temperature,
        wind_speed: record.wind_speed,
        wind_direction: record.wind_direction,
        wetness: wetness(),
    })
}

pub fn hold_weather(script: ScriptId, weather: &Weather) -> Result<(), Refusal> {
    check(weather)?;
    let Some(now) = record() else {
        return Err("there is no session".into());
    };
    // SAFETY: static data.
    let now = unsafe { now.read() };
    let record = Record::from(weather);
    let wetness = WEATHER.with_borrow_mut(|held| match held {
        Some(held) if held.script != script => Err(Refusal::Taken(held.script)),
        Some(held) => {
            held.record = record;
            // The track goes on drying in the meantime, and keeps its dry line
            let is_other = held.wetness != weather.wetness;
            if is_other && !has_server() {
                held.note_wetness(exact_wetness());
            }
            held.wetness = weather.wetness;
            Ok(is_other.then_some(weather.wetness))
        }
        None => {
            let mut new = HeldWeather {
                script,
                record: now,
                wetness: weather.wetness,
                before: vec![],
                wetness_before: exact_wetness(),
            };
            new.note_current();
            new.record = record;
            *held = Some(new);
            Ok(Some(weather.wetness))
        }
    })?;
    if now != record || wetness.is_some() {
        switch_to_held(record, wetness);
    }
    Ok(())
}

pub fn release_weather(script: ScriptId) {
    let held = WEATHER.with_borrow_mut(|held| held.take_if(|held| held.script == script));
    let Some(held) = held else { return };
    // Also those of other sessions, which may come back
    for (place, record) in &held.before {
        // SAFETY: the records are static data.
        unsafe { place.write(*record) };
    }
    if let Some(before) = record().and_then(|place| held.before(place)) {
        switch(before, Some(held.wetness_before));
    }
}

/// The server has other weather from now on. Its own message only changes the record, which the game
/// reads when a session starts.
pub fn take_servers(weather: Record) {
    FROM_SERVER.set(Some(weather));
}

/// Changes to the weather of the server, or keeps it for later while a script holds another.
fn follow_server() {
    // While the player loads, the game makes the weather itself
    if state::connection() != Connection::Joined || record().is_none() {
        return;
    }
    let Some(weather) = FROM_SERVER.take() else {
        return;
    };
    let is_held = WEATHER.with_borrow_mut(|held| {
        let Some(held) = held else { return false };
        // The server has changed the records of all sessions
        held.before.clear();
        for place in current_records() {
            held.note(place, weather);
        }
        true
    });
    if !is_held {
        switch(weather, None);
    }
}

// ---- Light ----

/// Notes the light that the game wants. Returns true if it must not get to the engine, because a
/// script holds the light.
pub fn change(call: &mut EngineCall) -> bool {
    let id = call.id() as c_int;
    if !matches!(id, AMBIENT | FOG | SUN_DIRECTION | SUN_COLOR) {
        return false;
    }
    let number = |index| f64::from_bits(call.argument(index)) as f32;
    let color = |first| Color::rgb(number(first), number(first + 1), number(first + 2));
    let mut light = GAME_LIGHT.get().unwrap_or(Light {
        sky: Color::WHITE,
        ..Light::default()
    });
    match id {
        AMBIENT => light.ambient = color(0),
        FOG => {
            light.fog_density = number(0);
            light.fog = color(1);
        }
        // SAFETY: static data of a known game.
        _ if call.argument(0) as c_int != unsafe { game::read::<c_int>(SUN) } => return false,
        SUN_DIRECTION => {
            light.sun = Vec3::new(number(1), number(2), number(3));
            // Only a track that was just loaded gets it, and that has no light yet
            LIGHT.with_borrow_mut(|held| {
                if let Some(held) = held {
                    held.baked = None;
                }
            });
        }
        _ => light.sun_color = color(1),
    }
    GAME_LIGHT.set(Some(light));
    let is_held = LIGHT.with_borrow(Option::is_some);
    if is_held {
        call.answer = 0;
    }
    is_held
}

fn send(light: &Light) {
    let [sun, ambient, fog] = [light.sun_color, light.ambient, light.fog]
        .map(|c| [c.red, c.green, c.blue].map(f64::from));
    let to_sun = [light.sun.x, light.sun.y, light.sun.z].map(f64::from);
    // SAFETY: the calls take these numbers, two of them with the handle of the track's sun.
    unsafe {
        let handle: c_int = game::read(SUN);
        let engine = game::engine();
        engine(SUN_DIRECTION, handle, to_sun[0], to_sun[1], to_sun[2]);
        engine(SUN_COLOR, handle, sun[0], sun[1], sun[2]);
        engine(AMBIENT, ambient[0], ambient[1], ambient[2]);
        engine(FOG, f64::from(light.fog_density), fog[0], fog[1], fog[2]);
    }
}

/// Works out the light on walls, trees and the like again. They would keep that of a lamp after it
/// has moved, so they never get any.
pub fn bake() {
    lamps::darken(|| {
        // SAFETY: the call takes nothing.
        unsafe { game::engine()(BAKE as c_int) };
    });
}

/// The sky's handle and model.
fn sky() -> Option<(c_int, usize)> {
    // SAFETY: static data; the function looks a handle up in the engine's list of models.
    unsafe {
        let handle: c_int = game::read(SKY);
        let models: usize = game::read(MODELS);
        if handle == 0 || models == 0 {
            return None;
        }
        let find: unsafe extern "C" fn(usize, c_int) -> usize =
            std::mem::transmute(game::base() + FIND_OBJECT);
        let model = find(models, handle);
        (model != 0).then_some((handle, model))
    }
}

/// The places in a model's materials that say how light falls on them.
fn materials(model: usize) -> Vec<*mut [f32; 6]> {
    // SAFETY: the model exists, and its levels and materials stay as long.
    unsafe {
        let level = ((model + LEVEL) as *const usize).read_unaligned();
        if level == 0 {
            return vec![];
        }
        let count = ((level + 32) as *const c_int).read_unaligned();
        let first = ((level + 40) as *const usize).read_unaligned();
        (0..count.max(0) as usize)
            .map(|index| (first + MATERIAL_SIZE * index + MATERIAL_LIGHT) as *mut [f32; 6])
            .collect()
    }
}

fn pass(model: usize) -> i32 {
    // SAFETY: the model exists.
    unsafe { ((model + PASS) as *const i32).read_unaligned() }
}

fn set_pass(model: usize, from: i32, to: i32) {
    // SAFETY: as above.
    unsafe { ((model + PASS) as *mut i32).write_unaligned(pass(model) & !from | to) };
}

/// The sky takes no light by itself. Among the background it does, if its materials say so.
fn tint_sky(tint: Color, ambient: Color) {
    let Some((handle, model)) = sky() else { return };
    if tint == Color::WHITE {
        restore_sky();
        return;
    }
    let places = materials(model);
    // Another sky may get the same handle, but it starts in its own pass
    if pass(model) & SKY_PASS != 0 {
        // SAFETY: the places are in the model.
        let materials = places
            .iter()
            .map(|place| unsafe { place.read_unaligned() })
            .collect();
        TINTED.set(Some(Tinted { handle, materials }));
        set_pass(model, SKY_PASS, BACKGROUND_PASS);
    }
    let part = |tint: f32, ambient: f32| tint / ambient.clamp(0.001, 1.0);
    let light = [
        part(tint.red, ambient.red),
        part(tint.green, ambient.green),
        part(tint.blue, ambient.blue),
        0.0,
        0.0,
        0.0,
    ];
    for place in places {
        // SAFETY: as above.
        unsafe { place.write_unaligned(light) };
    }
}

fn restore_sky() {
    let Some(own) = TINTED.take() else { return };
    // The game may have loaded another one, which is as it should be
    let is_tinted = |sky: &(c_int, usize)| sky.0 == own.handle && pass(sky.1) & SKY_PASS == 0;
    if let Some((_, model)) = sky().filter(is_tinted) {
        for (place, material) in materials(model).into_iter().zip(own.materials) {
            // SAFETY: the places are in the model.
            unsafe { place.write_unaligned(material) };
        }
        set_pass(model, BACKGROUND_PASS, SKY_PASS);
    }
}

fn show(light: &Light) {
    send(light);
    tint_sky(light.sky, light.ambient);
}

pub fn light() -> Option<Light> {
    if !state::is_open() {
        return None;
    }
    LIGHT
        .with_borrow(|held| held.as_ref().map(|held| held.light))
        .or(GAME_LIGHT.get())
}

pub fn hold_light(script: ScriptId, light: &Light) -> Result<(), Refusal> {
    vehicle::check_vector(light.sun, vehicle::FAR)?;
    if light.sun == Vec3::default() {
        return Err("the sun needs a direction".into());
    }
    for color in [light.sun_color, light.ambient, light.fog, light.sky] {
        for part in [color.red, color.green, color.blue] {
            vehicle::check_range(part, 0.0..=10.0)?;
        }
    }
    vehicle::check_range(light.fog_density, 0.0..=1.0)?;
    // The game sends its light when it opens a track
    let Some(before) = GAME_LIGHT.get().filter(|_| state::is_open()) else {
        return Err("there is no track".into());
    };
    LIGHT.with_borrow_mut(|held| match held {
        Some(held) if held.script != script => Err(Refusal::Taken(held.script)),
        Some(held) => {
            if held.light != *light {
                held.light = *light;
                held.since_changed = 0.0;
            }
            Ok(())
        }
        None => {
            *held = Some(HeldLight {
                script,
                light: *light,
                baked: Some(before),
                since_baked: LONGEST,
                since_changed: 0.0,
            });
            Ok(())
        }
    })
}

pub fn release_light(script: ScriptId) {
    let held = LIGHT.with_borrow_mut(|held| held.take_if(|held| held.script == script));
    if held.is_some() {
        end_light();
    }
}

fn end_light() {
    restore_sky();
    if let Some(light) = GAME_LIGHT.get() {
        send(&light);
        bake();
    }
}

/// For every frame, after the scripts.
pub fn frame(elapsed: f32) {
    let light = LIGHT.with_borrow_mut(|held| {
        let held = held.as_mut()?;
        held.since_baked += elapsed;
        held.since_changed += elapsed;
        // Moving light in steps, and then once more when it has settled
        let is_due = held.since_changed > SETTLED || held.since_baked >= LONGEST;
        let bakes = is_due && held.baked != Some(held.light);
        if bakes {
            held.baked = Some(held.light);
            held.since_baked = 0.0;
        }
        Some((held.light, bakes))
    });
    if let Some((light, bakes)) = light {
        show(&light);
        if bakes {
            bake();
        }
    }
    follow_server();
    // The next session of an event starts with weather of its own, and a server may change it. One
    // elsewhere also goes on sending how wet its track is
    let is_other = |held: &mut HeldWeather| {
        // SAFETY: static data.
        let now = unsafe { record()?.read() };
        let is_elsewhere = !has_server();
        let is_wetness_other = is_elsewhere && held.note_wetness(exact_wetness());
        if now == held.record {
            return is_wetness_other.then_some((held.record, held.wetness));
        }
        held.note_current();
        if !is_elsewhere && now.conditions == Conditions::RAIN.0 {
            held.wetness_before = 1.0;
        }
        Some((held.record, held.wetness))
    };
    let wanted = WEATHER.with_borrow_mut(|held| held.as_mut().and_then(is_other));
    if let Some((record, wetness)) = wanted {
        switch_to_held(record, Some(wetness));
    }
}

/// The event closes, and the game makes all of this anew for the next one.
pub fn close() {
    WEATHER.take();
    FROM_SERVER.take();
    if LIGHT.take().is_some() {
        end_light();
    }
    GAME_LIGHT.take();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wetness_of_a_server_comes_back() {
        let mut held = HeldWeather {
            script: 1,
            record: Record::default(),
            wetness: 1.0,
            before: vec![],
            wetness_before: 0.25,
        };
        assert!(!held.note_wetness(marked(1.0)));
        assert_eq!(held.wetness_before, 0.25);
        assert!(held.note_wetness(0.5));
        assert_eq!(held.wetness_before, 0.5);
        // Also if it is what the script holds
        for wetness in [1.0, 0.0] {
            held.wetness = wetness;
            assert!(held.note_wetness(wetness));
            assert_eq!(held.wetness_before, wetness);
        }
    }

    #[test]
    fn nothing_works_without_the_game() {
        assert!(weather().is_none() && light().is_none());
        assert!(hold_weather(1, &Weather::new(Conditions::RAIN)).is_err());
        assert!(hold_light(1, &Light::default()).is_err());
        release_weather(1);
        release_light(1);
        frame(0.01);
    }
}
