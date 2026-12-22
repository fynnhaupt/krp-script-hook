//! Sounds of the scripts, and what the scripts do to the game's. Addresses and formulas are from
//! `docs/research/game-sound.md`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::c_int;
use std::path::{Path, PathBuf};

use krp_script_hook_sdk::abi::{Level, NO_KART, ScriptId};
use krp_script_hook_sdk::{GameSound, Playback, SoundGroup, Vec3};

use crate::game::{self, EngineCall};
use crate::objects::next_number;
use crate::vehicle::{self, FAR, Refusal};
use crate::wave::Wave;
use crate::{ansi, karts, log, state};

const INTERFACE_VOLUME: c_int = 252;
const MASTER_VOLUME: c_int = 651;
const PLAY: c_int = 653;
const VOLUME: c_int = 654;
const LOOP: c_int = 655;
const REACH: c_int = 656;
const SET_BUFFER: c_int = 658;
const PITCH: c_int = 659;
const POSITION: c_int = 660;
const VELOCITY: c_int = 661;
const IS_PLAYING: c_int = 662;
const STOP: c_int = 663;
const CREATE_SOURCES: c_int = 664;
const DELETE_SOURCES: c_int = 665;
const CREATE_BUFFERS: c_int = 666;
const DELETE_BUFFERS: c_int = 667;
const LOAD_FILE: c_int = 668;
const OPEN_MUSIC: c_int = 681;
const PLAY_MUSIC: c_int = 682;
const MUSIC_VOLUME: c_int = 684;
const IS_MUSIC_PLAYING: c_int = 685;
const CLOSE_MUSIC: c_int = 686;

/// The player's volumes.
const MASTER_SETTING: usize = 0x66DE48;
const INTERFACE_SETTING: usize = 0x66DE4C;
const MUSIC_SETTING: usize = 0x66DE50;
/// The wind's two layers: number of samples and their sources.
const WIND: [(usize, usize); 2] = [(0x4088A8, 0x4088A8 + 244), (0x4088A8 + 256, 0x4088A8 + 500)];
const SIGNAL: usize = 0x410190;
/// What a collision sounds like, for seven kinds.
const IMPACT_SETS: usize = 0x6B07C0;
const IMPACT_SET_SIZE: usize = 52;
const IMPACT_SOURCES: usize = 0x6B0B6C;
/// The engine's objects behind the handles of sources.
const SOURCES: usize = 0x6257C8;
const FIND_OBJECT: usize = 0x1C0910;
/// OpenAL's device. The game opens it after it has loaded the plugins, and with them the scripts.
const DEVICE: usize = 0x625808;

const NO_DEVICE: &str = "the game has no sound yet";

const MAXIMUM_PLAYING: usize = 256;
/// Below this the engine keeps a sound waiting, which would never end.
const SILENT: f64 = 0.001;

/// A sound of a script, ready for the engine.
struct Loaded {
    script: ScriptId,
    /// What goes into the buffers, as long as the game has no device and they are 0
    waiting: Option<Wave>,
    /// Buffer for both ears
    flat: c_int,
    /// Buffer for a place in the world
    placed: c_int,
}

struct Playing {
    script: ScriptId,
    sound: u32,
    source: c_int,
    is_looped: bool,
    is_placed: bool,
}

struct Volume {
    script: ScriptId,
    kart: i32,
    group: SoundGroup,
    amount: f32,
}

struct Replacement {
    script: ScriptId,
    kart: i32,
    what: GameSound,
    /// -1 for all
    sample: i32,
    sound: u32,
}

impl Replacement {
    fn covers(&self, kart: i32, what: GameSound, sample: i32) -> bool {
        let fits = |own: i32, other: i32, any: i32| own == other || own == any || other == any;
        self.what == what && fits(self.kart, kart, NO_KART) && fits(self.sample, sample, -1)
    }
}

/// One of the game's sources.
struct Source {
    handle: c_int,
    kart: i32,
    group: SoundGroup,
    /// Which sound it plays, which sample of it, and the game's buffer for it
    plays: Option<(GameSound, i32, c_int)>,
}

thread_local! {
    static LOADED: RefCell<BTreeMap<u32, Loaded>> = RefCell::default();
    static PLAYING: RefCell<BTreeMap<u32, Playing>> = RefCell::default();
    /// The script that plays music, and the engine's handle.
    static MUSIC: Cell<Option<(ScriptId, c_int)>> = const { Cell::new(None) };
    /// The volume that the script wants, and the one the engine got.
    static MUSIC_VOLUMES: Cell<(f32, f32)> = const { Cell::new((1.0, 1.0)) };
    static VOLUMES: RefCell<Vec<Volume>> = const { RefCell::new(vec![]) };
    static REPLACEMENTS: RefCell<Vec<Replacement>> = const { RefCell::new(vec![]) };
    /// The group and the kart of the game's sources, while a script holds a volume.
    static GROUPS: RefCell<HashMap<c_int, (SoundGroup, i32)>> = RefCell::default();
    /// Sources that got no volume last time.
    static MUTED: RefCell<HashSet<c_int>> = RefCell::default();
    /// The scripts' buffers that sources of the game have.
    static GIVEN: RefCell<HashMap<c_int, c_int>> = RefCell::default();
    /// The entries of the impact sets that are changed: the game's buffer and the script's.
    static CHANGED_SETS: RefCell<HashMap<usize, (c_int, c_int)>> = RefCell::default();
    /// The source of the start signal exists.
    static HAS_SIGNAL: Cell<bool> = const { Cell::new(false) };
    /// The game has made or removed sources, or a script has changed what it wants.
    static IS_STALE: Cell<bool> = const { Cell::new(false) };
}

/// # Safety
/// The call must exist and take a source and, if there is one, this number.
unsafe fn tell(call: c_int, source: c_int, number: Option<f32>) -> c_int {
    // SAFETY: guaranteed by the caller.
    let answer = unsafe {
        match number {
            Some(number) => game::engine()(call, source, f64::from(number)),
            None => game::engine()(call, source),
        }
    };
    answer as c_int
}

/// # Safety
/// The place must hold a `T`.
unsafe fn read<T: Copy>(place: usize) -> T {
    // SAFETY: guaranteed by the caller.
    unsafe { (place as *const T).read_unaligned() }
}

// Sounds of the scripts

fn has_device() -> bool {
    // SAFETY: static data of a known game.
    game::is_hooked() && unsafe { game::read::<usize>(DEVICE) } != 0
}

fn make_buffer(wave: &Wave, flags: c_int) -> Result<c_int, Refusal> {
    let name = format!(
        "krp-script-hook-{}-{}.wav",
        std::process::id(),
        next_number()
    );
    // The game can't read from a folder whose name its code page doesn't have
    let folders = [
        Some(std::env::temp_dir()),
        std::env::var_os("PUBLIC").map(PathBuf::from),
    ];
    let path = |folder: &PathBuf| ansi::path(folder).is_some();
    let folder = folders.into_iter().flatten().find(path);
    let path = folder.unwrap_or_default().join(name);
    std::fs::write(&path, wave.write())
        .map_err(|error| Refusal::Failed(format!("can't write {}: {error}", path.display())))?;
    let file = ansi::path(&path).unwrap_or_default();
    let mut buffer: c_int = 0;
    // SAFETY: the engine writes one handle and reads the file, whose name lives until it returns.
    let failed = unsafe {
        game::engine()(CREATE_BUFFERS, 1, &raw mut buffer);
        game::engine()(LOAD_FILE, file.as_ptr(), buffer, flags) != 0
    };
    let _ = std::fs::remove_file(&path);
    if failed {
        delete_buffer(buffer);
        return Err("the game can't load the sound".into());
    }
    Ok(buffer)
}

/// The buffers for both ears and for a place.
fn make_buffers(wave: &Wave) -> Result<(c_int, c_int), Refusal> {
    let flat = make_buffer(wave, 1)?;
    match make_buffer(&wave.mono(), 0) {
        Ok(placed) => Ok((flat, placed)),
        Err(error) => {
            delete_buffer(flat);
            Err(error)
        }
    }
}

/// Makes the buffers of the sounds that were loaded before there was a device.
fn make_waiting() {
    let waiting: Vec<_> = LOADED.with_borrow_mut(|sounds| {
        sounds
            .iter_mut()
            .filter_map(|(number, sound)| Some((*number, sound.script, sound.waiting.take()?)))
            .collect()
    });
    for (number, script, wave) in waiting {
        match make_buffers(&wave) {
            Ok((flat, placed)) => LOADED.with_borrow_mut(|sounds| {
                if let Some(sound) = sounds.get_mut(&number) {
                    (sound.flat, sound.placed) = (flat, placed);
                }
            }),
            Err(error) => {
                let text = match error {
                    Refusal::Failed(text) => text,
                    Refusal::Taken(_) => unreachable!("buffers belong to nobody"),
                };
                log::write_as(script, Level::Error, &text);
            }
        }
    }
    IS_STALE.set(true);
}

fn delete_buffer(buffer: c_int) {
    // SAFETY: the engine reads one handle.
    unsafe { game::engine()(DELETE_BUFFERS, 1, &raw const buffer) };
}

fn keep(script: ScriptId, wave: Wave) -> Result<u32, Refusal> {
    if !game::is_hooked() {
        return Err("the game isn't running".into());
    }
    let (waiting, (flat, placed)) = if has_device() {
        (None, make_buffers(&wave)?)
    } else {
        (Some(wave), (0, 0))
    };
    let number = next_number();
    let loaded = Loaded {
        script,
        waiting,
        flat,
        placed,
    };
    LOADED.with_borrow_mut(|sounds| sounds.insert(number, loaded));
    Ok(number)
}

pub fn load(script: ScriptId, path: &Path) -> Result<u32, Refusal> {
    let named = |error: String| Refusal::Failed(format!("{}: {error}", path.display()));
    let file = std::fs::read(path).map_err(|error| named(error.to_string()))?;
    keep(script, Wave::read(&file).map_err(named)?)
}

pub fn create(script: ScriptId, samples: &[f32], rate: u32, channels: u32) -> Result<u32, Refusal> {
    let wave = Wave::new(rate, channels, samples.to_vec()).map_err(Refusal::Failed)?;
    keep(script, wave)
}

/// The buffers of a sound of this script.
fn buffers(script: ScriptId, sound: u32) -> Option<(c_int, c_int)> {
    LOADED.with_borrow(|sounds| {
        let sound = sounds.get(&sound)?;
        (sound.script == script).then_some((sound.flat, sound.placed))
    })
}

fn check(playback: &Playback) -> Result<(), Refusal> {
    vehicle::check_range(playback.volume, 0.0..=1.0)?;
    vehicle::check_range(playback.pitch, 0.01..=100.0)?;
    if playback.is_placed {
        vehicle::check_vector(playback.position, FAR)?;
        vehicle::check_vector(playback.velocity, 1_000.0)?;
        vehicle::check_range(playback.reach, 0.01..=10_000.0)?;
    }
    Ok(())
}

fn set(source: c_int, playback: &Playback, is_placed: bool) {
    let place = |call: c_int, vector: Vec3| {
        let [x, y, z] = [vector.x, vector.y, vector.z].map(f64::from);
        // SAFETY: these calls take a source and three numbers.
        unsafe { game::engine()(call, source, x, y, z) };
    };
    if is_placed {
        place(POSITION, playback.position);
        place(VELOCITY, playback.velocity);
    }
    // SAFETY: these calls take a source and a number.
    unsafe {
        if is_placed {
            tell(REACH, source, Some(playback.reach));
        }
        tell(VOLUME, source, Some(playback.volume));
        tell(PITCH, source, Some(playback.pitch));
    }
}

pub fn play(script: ScriptId, sound: u32, playback: &Playback) -> Result<u32, Refusal> {
    check(playback)?;
    let (flat, placed) = buffers(script, sound).ok_or("there is no such sound")?;
    if flat == 0 {
        return Err(NO_DEVICE.into());
    }
    if PLAYING.with_borrow(BTreeMap::len) >= MAXIMUM_PLAYING {
        return Err(Refusal::Failed(format!(
            "{MAXIMUM_PLAYING} sounds are playing already"
        )));
    }
    let Playback {
        is_looped,
        is_placed,
        ..
    } = *playback;
    let mut source: c_int = 0;
    // SAFETY: the engine writes one handle, and the calls take the source and a number.
    unsafe {
        game::engine()(CREATE_SOURCES, 1, &raw mut source);
        if source == 0 {
            return Err("the game can't play another sound".into());
        }
        game::engine()(SET_BUFFER, source, if is_placed { placed } else { flat });
        game::engine()(LOOP, source, c_int::from(is_looped));
    }
    set(source, playback, is_placed);
    // SAFETY: the call takes a source.
    unsafe { tell(PLAY, source, None) };
    let number = next_number();
    let playing = Playing {
        script,
        sound,
        source,
        is_looped,
        is_placed,
    };
    PLAYING.with_borrow_mut(|all| all.insert(number, playing));
    Ok(number)
}

/// The source of a sound that a script plays, and whether it is at a place.
fn own_source(script: ScriptId, number: u32) -> Option<(c_int, bool)> {
    PLAYING.with_borrow(|all| {
        let playing = all.get(&number)?;
        (playing.script == script).then_some((playing.source, playing.is_placed))
    })
}

pub fn is_playing(script: ScriptId, number: u32) -> bool {
    // SAFETY: the call takes a source.
    own_source(script, number)
        .is_some_and(|(source, _)| unsafe { tell(IS_PLAYING, source, None) } != 0)
}

pub fn change_playing(script: ScriptId, number: u32, playback: &Playback) {
    if let Some((source, is_placed)) = own_source(script, number) {
        let playback = Playback {
            is_placed,
            ..*playback
        };
        if check(&playback).is_ok() {
            set(source, &playback, is_placed);
        }
    }
}

/// Stops and forgets the playing sounds that fit.
fn end(fits: impl Fn(u32, &Playing) -> bool) {
    let sources: Vec<_> = PLAYING.with_borrow_mut(|all| {
        all.extract_if(.., |number, playing| fits(*number, playing))
            .map(|(_, playing)| playing.source)
            .collect()
    });
    for source in sources {
        // SAFETY: the calls take a source, and a number of sources with a pointer to them.
        unsafe {
            tell(STOP, source, None);
            game::engine()(DELETE_SOURCES, 1, &raw const source);
        }
    }
}

pub fn stop(script: ScriptId, number: u32) {
    end(|own, playing| own == number && playing.script == script);
}

/// Frees a sound, with all that uses it.
pub fn free(script: ScriptId, number: u32) {
    let Some((flat, placed)) = buffers(script, number) else {
        return;
    };
    end(|_, playing| playing.sound == number);
    let count = REPLACEMENTS.with_borrow_mut(|all| {
        let before = all.len();
        all.retain(|replacement| replacement.sound != number);
        before - all.len()
    });
    if count > 0 {
        give_buffers();
    }
    LOADED.with_borrow_mut(|sounds| sounds.remove(&number));
    if flat != 0 {
        delete_buffer(flat);
        delete_buffer(placed);
    }
}

// Music

pub fn play_music(script: ScriptId, path: &Path, volume: f32) -> Result<(), Refusal> {
    vehicle::check_range(volume, 0.0..=1.0)?;
    if let Some((owner, _)) = MUSIC.get()
        && owner != script
    {
        return Err(Refusal::Taken(owner));
    }
    if !path.is_file() {
        return Err(Refusal::Failed(format!("there is no {}", path.display())));
    }
    if !has_device() {
        return Err(NO_DEVICE.into());
    }
    stop_music(script);
    let Some(file) = ansi::path(path) else {
        return Err(Refusal::Failed(format!(
            "the game can't read the name {}",
            path.display()
        )));
    };
    let mut handle: c_int = 0;
    // SAFETY: the engine writes a handle and reads the file, whose name lives until it returns.
    let failed = unsafe { game::engine()(OPEN_MUSIC, &raw mut handle, file.as_ptr()) != 0 };
    if failed {
        return Err(
            "the game can't play this file, or its own music is playing in the menu".into(),
        );
    }
    MUSIC.set(Some((script, handle)));
    send_music_volume(handle, volume);
    // SAFETY: the call takes a handle.
    unsafe { tell(PLAY_MUSIC, handle, None) };
    Ok(())
}

fn own_music(script: ScriptId) -> Option<c_int> {
    MUSIC
        .get()
        .filter(|(owner, _)| *owner == script)
        .map(|(_, handle)| handle)
}

pub fn is_music_playing(script: ScriptId) -> bool {
    // SAFETY: the call takes a handle.
    own_music(script).is_some_and(|handle| unsafe { tell(IS_MUSIC_PLAYING, handle, None) } != 0)
}

pub fn set_music_volume(script: ScriptId, volume: f32) {
    if let Some(handle) = own_music(script)
        && vehicle::check_range(volume, 0.0..=1.0).is_ok()
    {
        send_music_volume(handle, volume);
    }
}

/// The player's setting applies to a script's music as well.
fn send_music_volume(handle: c_int, volume: f32) {
    // SAFETY: static data, and the call takes a handle and a number.
    unsafe {
        let sent = volume * game::read::<f32>(MUSIC_SETTING);
        MUSIC_VOLUMES.set((volume, sent));
        tell(MUSIC_VOLUME, handle, Some(sent));
    }
}

pub fn stop_music(script: ScriptId) {
    if let Some(handle) = own_music(script) {
        MUSIC.set(None);
        // SAFETY: the call takes a handle.
        unsafe { tell(CLOSE_MUSIC, handle, None) };
    }
}

// The game's sounds

/// The sources in what the game keeps for a kart's sounds.
///
/// # Safety
/// The address must lead to that struct.
unsafe fn kart_sources(kart: i32, sounds: usize) -> Vec<Source> {
    const HAS_BRAKES_AND_TYRES: usize = 0x0;
    const HAS_ENGINE: usize = 0x10;
    const ENGINE: usize = 0x14;
    const TRANSMISSION: usize = 0x6D0;
    /// The number of samples, the samples and their sources
    const LAYERS: [(usize, usize, usize); 2] = [(0x10, 0x14, 0x334), (0x35C, 0x360, 0x680)];
    const LIMITER: usize = 0x6B0;
    const SHIFT: usize = 0xD90;
    const MISSED_SHIFT: usize = 0xD98;
    const STARTER: usize = 0xDAC;
    const BRAKES: usize = 0xDC0;
    const BRAKE_SAMPLES: usize = 0xDC4;
    /// Two for each of the front wheels, then two for the rear axle
    const BRAKE_SOURCES: [usize; 3] = [0xE68, 0xE70, 0xE78];
    const TYRES: usize = 0xE90;
    const TYRE_GROUP_SIZE: usize = 0x288;
    const TYRE_BLOCKS: [(usize, GameSound); 2] = [
        (0x10, GameSound::TYRES_ROLLING),
        (0x14C, GameSound::TYRES_SLIDING),
    ];
    const SAMPLE_SIZE: usize = 80;

    // SAFETY: guaranteed by the caller; all offsets lie in the struct.
    let int = |offset: usize| unsafe { read::<c_int>(sounds + offset) };
    let count = |offset: usize, most: c_int| int(offset).clamp(0, most);
    let mut sources = vec![];
    let mut add = |offset: usize, group: SoundGroup, plays: Option<(GameSound, i32, usize)>| {
        sources.push(Source {
            handle: int(offset),
            kart,
            group,
            plays: plays.map(|(what, sample, buffer)| (what, sample, int(buffer))),
        });
    };
    if int(HAS_ENGINE) != 0 {
        for (layer, what) in LAYERS
            .into_iter()
            .zip([GameSound::ENGINE, GameSound::ENGINE_OFF_THROTTLE])
        {
            let (number, samples, layer) = layer;
            for sample in 0..count(ENGINE + number, 10) {
                let index = sample as usize;
                let buffer = ENGINE + samples + SAMPLE_SIZE * index;
                add(
                    ENGINE + layer + 4 * index,
                    SoundGroup::ENGINE,
                    Some((what, sample, buffer)),
                );
            }
            for sample in 0..count(TRANSMISSION + number, 10) as usize {
                add(TRANSMISSION + layer + 4 * sample, SoundGroup::ENGINE, None);
            }
        }
        for (source, group, what) in [
            (ENGINE + LIMITER, SoundGroup::ENGINE, GameSound::LIMITER),
            (SHIFT, SoundGroup::GEARS, GameSound::SHIFT),
            (MISSED_SHIFT, SoundGroup::GEARS, GameSound::MISSED_SHIFT),
            (STARTER, SoundGroup::STARTER, GameSound::STARTER),
        ] {
            add(source, group, Some((what, 0, source + 4)));
        }
    }
    if int(HAS_BRAKES_AND_TYRES) != 0 {
        for sample in 0..count(BRAKES, 2) {
            let index = sample as usize;
            let buffer = BRAKE_SAMPLES + SAMPLE_SIZE * index;
            for wheel in BRAKE_SOURCES {
                add(
                    wheel + 4 * index,
                    SoundGroup::BRAKES,
                    Some((GameSound::BRAKES, sample, buffer)),
                );
            }
        }
        for ground in 0..8 {
            for (block, what) in TYRE_BLOCKS {
                let block = TYRES + TYRE_GROUP_SIZE * ground + block;
                for sample in 0..count(block + 0x4, 3) {
                    let index = sample as usize;
                    let buffer = block + 0x8 + SAMPLE_SIZE * index;
                    for wheel in 0..4 {
                        add(
                            block + 0xF8 + 4 * (3 * wheel + index),
                            SoundGroup::TYRES,
                            Some((what, sample, buffer)),
                        );
                    }
                }
            }
        }
    }
    sources.retain(|source| source.handle != 0);
    sources
}

/// All of the game's sources that a script can change.
fn sources() -> Vec<Source> {
    let mut sources = vec![];
    let blocks = state::kart_sounds().into_iter().chain(karts::sounds());
    for (kart, sounds) in blocks {
        // SAFETY: the addresses lead to a kart's sounds.
        sources.extend(unsafe { kart_sources(kart, sounds) });
    }
    let mut add = |handle: c_int, group: SoundGroup| {
        if handle != 0 {
            sources.push(Source {
                handle,
                kart: NO_KART,
                group,
                plays: None,
            });
        }
    };
    // SAFETY: static data.
    unsafe {
        for index in 0..20 {
            add(game::read(IMPACT_SOURCES + 20 * index), SoundGroup::IMPACTS);
        }
        for (count, list) in WIND {
            for sample in 0..game::read::<c_int>(count).clamp(0, 3) as usize {
                add(game::read(list + 4 * sample), SoundGroup::WIND);
            }
        }
        // The game deletes the source, but keeps its number
        let signal: c_int = game::read(SIGNAL);
        if signal != 0 && HAS_SIGNAL.get() {
            sources.push(Source {
                handle: signal,
                kart: NO_KART,
                group: SoundGroup::SIGNAL,
                plays: Some((GameSound::SIGNAL, 0, buffer_of(signal))),
            });
        }
    }
    sources
}

/// The buffer that a source has, by what the engine knows.
fn buffer_of(source: c_int) -> c_int {
    const BUFFER: usize = 0x50;
    // SAFETY: the engine answers 0 for an unknown source, and its objects have this field.
    unsafe {
        let find: unsafe extern "C" fn(usize, c_int) -> usize =
            std::mem::transmute(game::base() + FIND_OBJECT);
        match find(game::read(SOURCES), source) {
            0 => 0,
            object => read(object + BUFFER),
        }
    }
}

/// How much louder a sound of the game is than it would be.
fn amount(volumes: &[Volume], group: SoundGroup, kart: i32) -> f32 {
    volumes
        .iter()
        .filter(|held| match (held.kart, held.group) {
            // That is the master volume
            (NO_KART, SoundGroup::EVERYTHING) => false,
            (NO_KART, own) => own == group,
            (own, SoundGroup::EVERYTHING) => own == kart,
            (own, held) => own == kart && held == group,
        })
        .map(|held| held.amount)
        .product()
}

/// The master volume and the interface's, which the game only sends when the player changes them.
fn send_settings() {
    for (group, call, setting) in [
        (SoundGroup::EVERYTHING, MASTER_VOLUME, MASTER_SETTING),
        (SoundGroup::INTERFACE, INTERFACE_VOLUME, INTERFACE_SETTING),
    ] {
        // SAFETY: static data, and the calls take a number.
        unsafe {
            let volume = game::read::<f32>(setting) * setting_amount(group);
            game::engine()(call, f64::from(volume));
        }
    }
}

fn setting_amount(group: SoundGroup) -> f32 {
    VOLUMES.with_borrow(|volumes| {
        volumes
            .iter()
            .filter(|held| (held.kart, held.group) == (NO_KART, group))
            .map(|held| held.amount)
            .product()
    })
}

pub fn hold_volume(
    script: ScriptId,
    kart: i32,
    group: SoundGroup,
    amount: f32,
) -> Result<(), Refusal> {
    vehicle::check_range(amount, 0.0..=4.0)?;
    let of_a_kart = SoundGroup::EVERYTHING.0..=SoundGroup::TYRES.0;
    if !(SoundGroup::EVERYTHING.0..=SoundGroup::INTERFACE.0).contains(&group.0) {
        return Err("there is no such group of sounds".into());
    }
    if kart != NO_KART && !of_a_kart.contains(&group.0) {
        return Err(Refusal::Failed(format!("{group:?} belongs to no kart")));
    }
    if !game::is_hooked() {
        return Err("the game isn't running".into());
    }
    VOLUMES.with_borrow_mut(|volumes| {
        let same = |held: &&mut Volume| (held.kart, held.group) == (kart, group);
        match volumes.iter_mut().find(same) {
            Some(held) if held.script != script => return Err(Refusal::Taken(held.script)),
            Some(held) => held.amount = amount,
            None => volumes.push(Volume {
                script,
                kart,
                group,
                amount,
            }),
        }
        Ok(())
    })?;
    IS_STALE.set(true);
    send_settings();
    Ok(())
}

/// Lets the volumes go back that fit.
fn release_volumes(fits: impl Fn(&Volume) -> bool) {
    let count = VOLUMES.with_borrow_mut(|volumes| {
        let before = volumes.len();
        volumes.retain(|held| !fits(held));
        before - volumes.len()
    });
    if count > 0 {
        send_settings();
    }
}

pub fn release_volume(script: ScriptId, kart: i32, group: SoundGroup) {
    release_volumes(|held| (held.script, held.kart, held.group) == (script, kart, group));
}

pub fn replace(
    script: ScriptId,
    kart: i32,
    what: GameSound,
    sample: i32,
    sound: u32,
) -> Result<(), Refusal> {
    let is_kart_sound = (GameSound::ENGINE.0..=GameSound::TYRES_SLIDING.0).contains(&what.0);
    if !is_kart_sound && impact_entries(what).is_empty() && what != GameSound::SIGNAL {
        return Err("the game has no such sound".into());
    }
    if kart != NO_KART && !is_kart_sound {
        return Err(Refusal::Failed(format!("{what:?} belongs to no kart")));
    }
    let samples = match what {
        GameSound::ENGINE | GameSound::ENGINE_OFF_THROTTLE => 10,
        GameSound::BRAKES => 2,
        GameSound::TYRES_ROLLING | GameSound::TYRES_SLIDING => 3,
        _ => impact_entries(what).len().max(1) as i32,
    };
    if !(-1..samples).contains(&sample) {
        return Err(Refusal::Failed(format!("{what:?} has {samples} samples")));
    }
    if buffers(script, sound).is_none() {
        return Err("there is no such sound".into());
    }
    REPLACEMENTS.with_borrow_mut(|all| {
        if let Some(other) = all
            .iter()
            .find(|other| other.script != script && other.covers(kart, what, sample))
        {
            return Err(Refusal::Taken(other.script));
        }
        all.retain(|own| (own.kart, own.what, own.sample) != (kart, what, sample));
        all.push(Replacement {
            script,
            kart,
            what,
            sample,
            sound,
        });
        Ok(())
    })?;
    give_buffers();
    Ok(())
}

pub fn restore(script: ScriptId, kart: i32, what: GameSound, sample: i32) {
    let count = REPLACEMENTS.with_borrow_mut(|all| {
        let before = all.len();
        all.retain(|own| {
            (own.script, own.kart, own.what, own.sample) != (script, kart, what, sample)
        });
        before - all.len()
    });
    if count > 0 {
        give_buffers();
    }
}

/// Where the impact sets have the buffers of a sound.
fn impact_entries(what: GameSound) -> Vec<usize> {
    const SAMPLES: usize = 0x4;
    const SCRAPE: usize = 0x20;
    let set = |first: GameSound| IMPACT_SETS + IMPACT_SET_SIZE * (what.0 - first.0) as usize;
    if (GameSound::HIT_CONCRETE.0..=GameSound::HIT_KART.0).contains(&what.0) {
        let set = set(GameSound::HIT_CONCRETE);
        (0..4).map(|sample| set + SAMPLES + 4 * sample).collect()
    } else if (GameSound::SCRAPE_CONCRETE.0..=GameSound::SCRAPE_KART.0).contains(&what.0) {
        vec![set(GameSound::SCRAPE_CONCRETE) + SCRAPE]
    } else {
        vec![]
    }
}

/// The buffer that a script wants here. What was asked for last counts.
fn wanted(kart: i32, what: GameSound, sample: i32) -> Option<c_int> {
    let sound = REPLACEMENTS.with_borrow(|all| {
        all.iter()
            .rev()
            .find(|own| own.covers(kart, what, sample))
            .map(|own| own.sound)
    })?;
    LOADED.with_borrow(|sounds| {
        let sound = sounds.get(&sound)?;
        let buffer = if what == GameSound::SIGNAL {
            sound.flat
        } else {
            sound.placed
        };
        // 0 until the game has a device
        (buffer != 0).then_some(buffer)
    })
}

/// Gives the game's sources the buffers that the scripts want, and the others their own.
fn give_buffers() {
    for source in sources() {
        let Some((what, sample, original)) = source.plays else {
            continue;
        };
        let given = GIVEN.with_borrow(|given| given.get(&source.handle).copied());
        let wanted = wanted(source.kart, what, sample);
        if wanted == given {
            continue;
        }
        let original = match what {
            GameSound::SIGNAL => signal_buffer(original, given.is_some()),
            _ => original,
        };
        // SAFETY: the call takes a source and a buffer.
        unsafe { game::engine()(SET_BUFFER, source.handle, wanted.unwrap_or(original)) };
        GIVEN.with_borrow_mut(|given| match wanted {
            Some(buffer) => given.insert(source.handle, buffer),
            None => given.remove(&source.handle),
        });
    }
    let hits = GameSound::HIT_CONCRETE.0..=GameSound::HIT_KART.0;
    let scrapes = GameSound::SCRAPE_CONCRETE.0..=GameSound::SCRAPE_KART.0;
    for what in hits.chain(scrapes).map(GameSound) {
        for (sample, entry) in impact_entries(what).into_iter().enumerate() {
            let wanted = wanted(NO_KART, what, sample as i32);
            let changed = CHANGED_SETS.with_borrow(|sets| sets.get(&entry).copied());
            // SAFETY: static data that the game reads when something collides.
            unsafe {
                let now: c_int = game::read(entry);
                match (wanted, changed) {
                    // 0 while the game has none loaded
                    (Some(buffer), changed) if now != buffer && now != 0 => {
                        let original = match changed {
                            Some((original, ours)) if ours == now => original,
                            _ => now,
                        };
                        game::write(entry, buffer);
                        CHANGED_SETS.with_borrow_mut(|sets| sets.insert(entry, (original, buffer)));
                    }
                    (None, Some((original, ours))) => {
                        if now == ours {
                            game::write(entry, original);
                        }
                        CHANGED_SETS.with_borrow_mut(|sets| sets.remove(&entry));
                    }
                    _ => {}
                }
            }
        }
    }
}

/// The game's own buffer of the start signal, which only the source knows.
fn signal_buffer(now: c_int, is_replaced: bool) -> c_int {
    thread_local! {
        static ORIGINAL: Cell<c_int> = const { Cell::new(0) };
    }
    if !is_replaced {
        ORIGINAL.set(now);
    }
    ORIGINAL.get()
}

/// The game deletes the buffers of its impact sets, and must not take a script's.
///
/// # Safety
/// The place must hold a handle that the game is about to delete.
unsafe fn keep_from_deletion(place: *mut c_int) {
    // SAFETY: guaranteed by the caller.
    let buffer = unsafe { place.read_unaligned() };
    let changed = CHANGED_SETS.with_borrow(|sets| {
        let is_here = |entry: usize| game::base() + entry == place as usize;
        sets.iter()
            .find(|(entry, (_, ours))| *ours == buffer && is_here(**entry))
            .or_else(|| sets.iter().find(|(_, (_, ours))| *ours == buffer))
            .map(|(entry, (original, _))| (*entry, *original))
    });
    if let Some((entry, original)) = changed {
        // SAFETY: as above, and the entry is static data.
        unsafe {
            place.write_unaligned(original);
            game::write(entry, original);
        }
        CHANGED_SETS.with_borrow_mut(|sets| sets.remove(&entry));
        IS_STALE.set(true);
    }
}

/// Whether a sound would start without being heard. The game may start it before it sends the
/// volume.
fn is_muted(source: c_int) -> bool {
    let group = GROUPS.with_borrow(|groups| groups.get(&source).copied());
    let Some((group, kart)) = group else {
        return false;
    };
    match VOLUMES.with_borrow(|volumes| amount(volumes, group, kart)) {
        amount if f64::from(amount) < SILENT => true,
        amount if amount < 1.0 => MUTED.with_borrow(|muted| muted.contains(&source)),
        _ => false,
    }
}

/// Changes the game's engine calls about sounds. `true` keeps a call from the engine.
pub fn change(call: &mut EngineCall) -> bool {
    let id = call.id() as c_int;
    if !matches!(id, INTERFACE_VOLUME | MASTER_VOLUME..=DELETE_SOURCES) {
        return false;
    }
    let source = call.argument(0) as c_int;
    match id {
        MASTER_VOLUME | INTERFACE_VOLUME => {
            let group = if id == MASTER_VOLUME {
                SoundGroup::EVERYTHING
            } else {
                SoundGroup::INTERFACE
            };
            let volume = f64::from_bits(call.argument(0));
            call.set_double(0, volume * f64::from(setting_amount(group)));
        }
        VOLUME => {
            let Some((group, kart)) = GROUPS.with_borrow(|groups| groups.get(&source).copied())
            else {
                return false;
            };
            let amount = VOLUMES.with_borrow(|volumes| amount(volumes, group, kart));
            let volume = f64::from_bits(call.argument(1)) * f64::from(amount);
            call.set_double(1, volume);
            MUTED.with_borrow_mut(|muted| {
                if volume < SILENT && amount < 1.0 {
                    muted.insert(source);
                } else {
                    muted.remove(&source);
                }
            });
        }
        // The engine keeps a silent sound waiting until it is louder. A hit would take its place
        // among the impacts for good.
        PLAY if is_muted(source) => {
            call.answer = 0;
            return true;
        }
        SET_BUFFER => {
            let was_ours = GIVEN
                .with_borrow_mut(|given| given.remove(&source))
                .is_some();
            if was_ours {
                IS_STALE.set(true);
            }
        }
        CREATE_SOURCES => {
            IS_STALE.set(true);
            // SAFETY: only compares addresses.
            if call.argument(1) as usize == game::base() + SIGNAL {
                HAS_SIGNAL.set(true);
            }
        }
        DELETE_BUFFERS => {
            let list = call.argument(1) as *mut c_int;
            for index in 0..source.max(0) as usize {
                // SAFETY: the call carries this many handles.
                unsafe { keep_from_deletion(list.add(index)) };
            }
        }
        DELETE_SOURCES => {
            IS_STALE.set(true);
            let list = call.argument(1) as *const c_int;
            // SAFETY: static data.
            let signal: c_int = unsafe { game::read(SIGNAL) };
            for index in 0..source.max(0) as usize {
                // SAFETY: the call carries this many handles.
                let deleted = unsafe { list.add(index).read_unaligned() };
                // The next source gets the same number
                GIVEN.with_borrow_mut(|given| given.remove(&deleted));
                GROUPS.with_borrow_mut(|groups| groups.remove(&deleted));
                MUTED.with_borrow_mut(|muted| muted.remove(&deleted));
                if deleted == signal {
                    HAS_SIGNAL.set(false);
                }
            }
        }
        _ => {}
    }
    false
}

/// Once per frame: tidies up what has ended, and catches up with karts that came or went.
pub fn frame() {
    let is_waiting =
        LOADED.with_borrow(|sounds| sounds.values().any(|sound| sound.waiting.is_some()));
    if is_waiting && has_device() {
        make_waiting();
    }
    let once: Vec<_> = PLAYING.with_borrow(|all| {
        all.iter()
            .filter(|(_, playing)| !playing.is_looped)
            .map(|(number, playing)| (*number, playing.source))
            .collect()
    });
    for (number, source) in once {
        // SAFETY: the call takes a source.
        if unsafe { tell(IS_PLAYING, source, None) } == 0 {
            end(|own, _| own == number);
        }
    }
    if let Some((script, handle)) = MUSIC.get() {
        let (volume, sent) = MUSIC_VOLUMES.get();
        if !is_music_playing(script) {
            stop_music(script);
        // SAFETY: static data.
        } else if sent != volume * unsafe { game::read::<f32>(MUSIC_SETTING) } {
            send_music_volume(handle, volume);
        }
    }
    let has_volumes = VOLUMES.with_borrow(|volumes| !volumes.is_empty());
    if !has_volumes && GROUPS.with_borrow(|groups| !groups.is_empty()) {
        GROUPS.take();
        MUTED.take();
    }
    if !IS_STALE.replace(false) {
        return;
    }
    if has_volumes {
        let groups = sources()
            .into_iter()
            .map(|source| (source.handle, (source.group, source.kart)))
            .collect();
        GROUPS.set(groups);
    }
    if REPLACEMENTS.with_borrow(|all| !all.is_empty()) {
        give_buffers();
    }
}

/// Everything of a script goes.
pub fn remove(script: ScriptId) {
    stop_music(script);
    end(|_, playing| playing.script == script);
    release_volumes(|held| held.script == script);
    let own = |(number, sound): (&u32, &Loaded)| (sound.script == script).then_some(*number);
    let sounds: Vec<_> = LOADED.with_borrow(|sounds| sounds.iter().filter_map(own).collect());
    for sound in sounds {
        free(script, sound);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: ScriptId = 1;

    fn volume(kart: i32, group: SoundGroup, amount: f32) -> Volume {
        Volume {
            script: SCRIPT,
            kart,
            group,
            amount,
        }
    }

    #[test]
    fn volumes_of_a_kart_and_of_all_multiply() {
        let held = [
            volume(NO_KART, SoundGroup::ENGINE, 0.5),
            volume(7, SoundGroup::ENGINE, 0.5),
            volume(7, SoundGroup::EVERYTHING, 2.0),
            volume(NO_KART, SoundGroup::EVERYTHING, 0.0),
        ];
        assert_eq!(amount(&held, SoundGroup::ENGINE, 7), 0.5);
        assert_eq!(amount(&held, SoundGroup::ENGINE, 8), 0.5);
        assert_eq!(amount(&held, SoundGroup::TYRES, 7), 2.0);
        assert_eq!(amount(&held, SoundGroup::WIND, NO_KART), 1.0);
    }

    #[test]
    fn a_replacement_covers_its_kart_and_sample() {
        let own = |kart, sample| Replacement {
            script: SCRIPT,
            kart,
            what: GameSound::ENGINE,
            sample,
            sound: 1,
        };
        assert!(own(NO_KART, -1).covers(7, GameSound::ENGINE, 3));
        assert!(own(7, 3).covers(NO_KART, GameSound::ENGINE, -1));
        assert!(!own(7, 3).covers(7, GameSound::ENGINE, 4));
        assert!(!own(7, 3).covers(8, GameSound::ENGINE, 3));
        assert!(!own(7, 3).covers(7, GameSound::LIMITER, 3));
    }
}
