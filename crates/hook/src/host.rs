//! Loads the scripts, calls them, and knows what each one owns.
//!
//! The state belongs to the main thread. It is never borrowed while a script runs: a script calls
//! back into it, and a crash inside would leave it borrowed for good.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{c_char, c_void};
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use krp_script_hook_sdk::abi::{self, Api, Call, Descriptor, Entry, Level, ScriptId, Status, Str};
use krp_script_hook_sdk::{
    Aid, Button, Camera, ChatLine, Color, Control, Driver, Event, Focus, Font, GameSound,
    GhostPose, Ground, Hotkey, ImageInfo, Kart, KartControls, KartLook, KartState, KartValue, Key,
    Lap, Light, Mouse, ObjectShape, Playback, Player, Pose, RayHit, Replay, Segment, Session,
    SessionPlan, SetupChange, SetupChoices, SetupItem, Shape, SoundGroup, Standing, Telemetry,
    Text, TimeSpan, TrackInfo, TrackPosition, Vec3, Weather, WorldShape, WorldValue,
};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::LibraryLoader::{
    AddDllDirectory, GetProcAddress, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LoadLibraryExW,
};

use crate::vehicle::{self, Refusal};
use crate::{
    camera, chat, guard, input, karts, log, looks, objects, race, replay, scene, screen, setup,
    sounds, state, time, weather,
};

struct Script {
    name: String,
    folder: PathBuf,
    descriptor: Descriptor,
    state: *mut c_void,
    last_error: String,
}

struct Command {
    script: ScriptId,
    help: String,
}

#[derive(Default)]
struct Host {
    scripts_folder: PathBuf,
    copies_folder: PathBuf,
    scripts: BTreeMap<ScriptId, Script>,
    commands: BTreeMap<String, Command>,
    /// How many calls into scripts are on the stack
    calls: u32,
    /// What happened while a script was called
    events: Vec<Event>,
}

thread_local! {
    static HOST: RefCell<Host> = RefCell::default();
}

/// Unique over all starts, so nothing of a stopped script is taken for one of its successor
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

static API: Api = Api {
    version: abi::VERSION,
    log: api_log,
    last_error: api_last_error,
    name: api_name,
    folder: api_folder,
    register_command: api_register_command,
    screen: api_screen,
    is_paused: api_is_paused,
    is_alone: api_is_alone,
    karts: api_karts,
    kart_state: api_kart_state,
    session: api_session,
    standings: api_standings,
    drivers: api_drivers,
    laps: api_laps,
    players: api_players,
    track: api_track,
    centre_line: api_centre_line,
    ground: api_ground,
    track_position: api_track_position,
    track_pose: api_track_pose,
    register_hotkey: api_register_hotkey,
    release_hotkey: api_release_hotkey,
    key: api_key,
    control: api_control,
    take_input: api_take_input,
    release_input: api_release_input,
    mouse: api_mouse,
    typed_text: api_typed_text,
    draw: api_draw,
    screen_width: api_screen_width,
    text_width: api_text_width,
    load_image: api_load_image,
    create_image: api_create_image,
    free_image: api_free_image,
    hold_control: api_hold_control,
    release_control: api_release_control,
    hold_aid: api_hold_aid,
    release_aid: api_release_aid,
    shift: api_shift,
    place_kart: api_place_kart,
    move_kart: api_move_kart,
    set_velocity: api_set_velocity,
    set_angular_velocity: api_set_angular_velocity,
    kart_value: api_kart_value,
    set_kart_value: api_set_kart_value,
    release_kart_value: api_release_kart_value,
    world_value: api_world_value,
    hold_world_value: api_hold_world_value,
    release_world_value: api_release_world_value,
    setup_item: api_setup_item,
    setup_choice: api_setup_choice,
    change_setup: api_change_setup,
    camera: api_camera,
    hold_camera: api_hold_camera,
    release_camera: api_release_camera,
    game_camera_name: api_game_camera_name,
    game_camera: api_game_camera,
    draw_in_world: api_draw_in_world,
    create_object: api_create_object,
    place_object: api_place_object,
    fade_object: api_fade_object,
    free_object: api_free_object,
    cast_ray: api_cast_ray,
    kart_look: api_kart_look,
    spawn_kart: api_spawn_kart,
    drive_kart: api_drive_kart,
    create_ghost: api_create_ghost,
    place_ghost: api_place_ghost,
    load_sound: api_load_sound,
    create_sound: api_create_sound,
    play_sound: api_play_sound,
    is_sound_playing: api_is_sound_playing,
    change_sound: api_change_sound,
    stop_sound: api_stop_sound,
    play_music: api_play_music,
    is_music_playing: api_is_music_playing,
    set_music_volume: api_set_music_volume,
    stop_music: api_stop_music,
    hold_volume: api_hold_volume,
    release_volume: api_release_volume,
    replace_sound: api_replace_sound,
    restore_sound: api_restore_sound,
    weather: api_weather,
    hold_weather: api_hold_weather,
    release_weather: api_release_weather,
    light: api_light,
    hold_light: api_hold_light,
    release_light: api_release_light,
    hold_time: api_hold_time,
    release_time: api_release_time,
    hold_pause: api_hold_pause,
    release_pause: api_release_pause,
    start_session: api_start_session,
    end_session: api_end_session,
    grid: api_grid,
    chat: api_chat,
    show_chat: api_show_chat,
    send_chat: api_send_chat,
    recording: api_recording,
    save_replay: api_save_replay,
    replay: api_replay,
    open_replay: api_open_replay,
    open_replay_file: api_open_replay_file,
    close_replay: api_close_replay,
    seek_replay: api_seek_replay,
    set_replay_speed: api_set_replay_speed,
    watch_kart: api_watch_kart,
    replay_cameras: api_replay_cameras,
    set_replay_camera: api_set_replay_camera,
    hold_look: api_hold_look,
    release_look: api_release_look,
    hold_paints: api_hold_paints,
    release_paints: api_release_paints,
};

/// The hook's own commands, with their help.
const COMMANDS: [(&str, &str); 6] = [
    ("clear", "Empties the console"),
    ("help", "Lists all commands"),
    ("restart", "[script]: loads a script anew, or all"),
    ("scripts", "Lists the scripts"),
    ("start", "<script>: starts a script from the scripts folder"),
    ("stop", "<script>: stops a script"),
];

fn with<R>(run: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with_borrow_mut(run)
}

/// Sets where the scripts are and where the hook puts the copies it loads.
pub fn init(scripts_folder: &Path, copies_folder: &Path) {
    with(|host| {
        host.scripts_folder = scripts_folder.to_owned();
        host.copies_folder = copies_folder.to_owned();
    });
}

/// The names of the scripts in the scripts folder. A name is one word, as the console's commands
/// take it.
pub fn installed() -> Vec<String> {
    let folder = with(|host| host.scripts_folder.clone());
    let Ok(entries) = fs::read_dir(&folder) else {
        return vec![];
    };
    let mut names: Vec<_> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_word(name) && dll(&folder, name).is_file())
        .collect();
    names.sort_unstable();
    names
}

fn is_word(name: &str) -> bool {
    !name.is_empty() && !name.contains(|c: char| c.is_whitespace() || c == '"')
}

fn dll(scripts_folder: &Path, name: &str) -> PathBuf {
    scripts_folder.join(name).join(format!("{name}.dll"))
}

/// The names of the scripts that run.
pub fn running() -> Vec<String> {
    with(|host| {
        host.scripts
            .values()
            .map(|script| script.name.clone())
            .collect()
    })
}

fn find(name: &str) -> Option<ScriptId> {
    with(|host| {
        host.scripts
            .iter()
            .find(|(_, script)| script.name.eq_ignore_ascii_case(name))
            .map(|(id, _)| *id)
    })
}

pub fn start_all() {
    for name in installed() {
        if let Err(error) = start(&name) {
            log::error(error);
        }
    }
}

/// Starts a script from the scripts folder.
pub fn start(name: &str) -> Result<(), String> {
    if !is_word(name) {
        return Err(format!(
            "{name:?} can't be a script: its name must be one word"
        ));
    }
    // Also turns a name in another case into that of the folder
    let Some(name) = installed()
        .into_iter()
        .find(|installed| installed.eq_ignore_ascii_case(name))
    else {
        return Err(format!(
            "there is no script {name}: scripts\\{name}\\{name}.dll is missing"
        ));
    };
    if find(&name).is_some() {
        return Err(format!("{name} is already running"));
    }
    let id = NEXT_ID.fetch_add(1, Relaxed);
    log::set_name(id, &name);
    let (folder, descriptor) = load(&name, id)?;
    with(|host| {
        host.scripts.insert(
            id,
            Script {
                name: name.clone(),
                folder,
                descriptor,
                state: std::ptr::null_mut(),
                last_error: String::new(),
            },
        );
    });
    let mut state = std::ptr::null_mut();
    // SAFETY: the script gets the hook's own functions and a place for its state.
    let result = counted(|| guard::call(|| unsafe { (descriptor.load)(&API, id, &mut state) }));
    if result == Ok(abi::OK) {
        with(|host| {
            if let Some(script) = host.scripts.get_mut(&id) {
                script.state = state;
            }
        });
        log::info(format!("started {name}"));
        return Ok(());
    }
    remove(id);
    // The script has logged the reason, unless it is a fault
    let reason = match result {
        Err(fault) => format!(": {fault}"),
        Ok(_) => String::new(),
    };
    Err(format!("{name} did not start{reason}"))
}

/// Loads a copy of a script's DLL, so that the file can be replaced while the game runs.
fn load(name: &str, id: ScriptId) -> Result<(PathBuf, Descriptor), String> {
    let (scripts, copies) = with(|host| (host.scripts_folder.clone(), host.copies_folder.clone()));
    let folder = scripts.join(name);
    let copy = copies.join(format!("{name}-{id}.dll"));
    fs::create_dir_all(&copies)
        .and_then(|()| fs::copy(dll(&scripts, name), &copy))
        .map_err(|error| format!("{name} can't be copied: {error}"))?;

    // DLLs that the script brings along
    let wide_folder = wide(&folder);
    let wide_copy = wide(&copy);
    // SAFETY: both paths end with a zero.
    let module = guard::call(|| unsafe {
        AddDllDirectory(wide_folder.as_ptr());
        LoadLibraryExW(
            wide_copy.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        )
    })
    .map_err(|fault| format!("{name} can't be loaded: {fault}"))?;
    if module.is_null() {
        // SAFETY: always safe to call.
        let error = std::io::Error::from_raw_os_error(unsafe { GetLastError() } as i32);
        return Err(format!("{name} can't be loaded: {error}"));
    }
    // SAFETY: the module stays loaded, and the name ends with a zero.
    let Some(entry) = (unsafe { GetProcAddress(module, abi::ENTRY.as_ptr().cast()) }) else {
        return Err(format!(
            "{name} is not a script: it doesn't use script!() of the SDK"
        ));
    };
    // SAFETY: a function of this name has this signature.
    let entry: Entry = unsafe { std::mem::transmute(entry) };
    // SAFETY: the version is the first field in every version of the interface, and the rest is
    // only read if it fits.
    let descriptor = guard::call(|| unsafe {
        let descriptor = entry();
        let version = descriptor.cast::<abi::Version>().read();
        if abi::VERSION.runs(version) {
            Ok(descriptor.read())
        } else {
            Err(version)
        }
    })
    .map_err(|fault| format!("{name} can't be loaded: {fault}"))?;
    match descriptor {
        Ok(descriptor) => Ok((folder, descriptor)),
        Err(version) => {
            let hook = abi::VERSION;
            let advice = if (version.major, version.minor) > (hook.major, hook.minor) {
                "update the hook"
            } else {
                "the script needs a new build"
            };
            Err(format!(
                "{name} was built for version {}.{} of the interface, this hook has {}.{}: {advice}",
                version.major, version.minor, hook.major, hook.minor
            ))
        }
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Stops a script.
pub fn stop(name: &str) -> Result<(), String> {
    let id = find(name).ok_or_else(|| format!("{name} is not running"))?;
    if call(id, Call::Unload, std::ptr::null()) {
        let name = remove(id);
        log::info(format!("stopped {name}"));
    }
    Ok(())
}

pub fn stop_all() {
    for name in running() {
        let _ = stop(&name);
    }
}

/// Stops a script if it runs, and starts it anew.
pub fn restart(name: &str) -> Result<(), String> {
    if find(name).is_some() {
        stop(name)?;
    }
    start(name)
}

/// Forgets a script and frees what it owns. Its DLL stays in memory: a thread it left behind
/// would crash the game otherwise.
fn remove(id: ScriptId) -> String {
    // First of all, so that a crash further down doesn't leave a crashed script running
    let script = with(|host| host.scripts.remove(&id));
    input::remove(id);
    screen::remove(id);
    scene::remove(id);
    camera::release(id);
    karts::remove(id);
    objects::remove(id);
    sounds::remove(id);
    vehicle::remove(id);
    time::remove(id);
    race::end(id);
    looks::remove(id);
    weather::release_light(id);
    weather::release_weather(id);
    with(|host| {
        host.commands.retain(|_, command| command.script != id);
    });
    script.map(|script| script.name).unwrap_or_default()
}

/// Counts a call into a script while it runs. The call must come back even if the script crashes.
fn counted<R>(call: impl FnOnce() -> R) -> R {
    with(|host| host.calls += 1);
    let result = call();
    with(|host| host.calls -= 1);
    result
}

/// Calls a script; `false` if it crashed and is gone.
fn call(id: ScriptId, kind: Call, data: *const c_void) -> bool {
    let Some((call, state)) = with(|host| {
        let script = host.scripts.get(&id)?;
        Some((script.descriptor.call, script.state))
    }) else {
        return false;
    };
    // SAFETY: the state is the script's own, and callers pass the data that fits the kind.
    let result = counted(|| guard::call(|| unsafe { call(state, kind as u32, data) }));
    let reason = match result {
        Ok(abi::PANICKED) => "a panic".to_owned(),
        Err(fault) => fault.to_string(),
        Ok(_) => return true,
    };
    let name = remove(id);
    log::error(format!("{name} is switched off after {reason}"));
    false
}

fn call_all<T>(kind: Call, data: &T) {
    let ids: Vec<_> = with(|host| host.scripts.keys().copied().collect());
    for id in ids {
        call(id, kind, (&raw const *data).cast());
    }
}

/// Calls every script once.
pub fn frame(elapsed: f32) {
    for event in with(|host| std::mem::take(&mut host.events)) {
        call_all(Call::Event, &event);
    }
    call_all(Call::Frame, &abi::Frame { elapsed });
}

pub fn has_scripts() -> bool {
    with(|host| !host.scripts.is_empty())
}

/// Tells every script what happened. If a script made it happen, which it did in a call that is
/// still running, this waits for the next frame: a script can't be called twice at a time.
pub fn event(event: Event) {
    let waits = with(|host| {
        let waits = host.calls > 0 || !host.events.is_empty();
        if waits {
            host.events.push(event);
        }
        waits
    });
    if !waits {
        call_all(Call::Event, &event);
    }
}

/// A hotkey of a script was pressed.
pub fn hotkey(script: ScriptId, hotkey: Hotkey) {
    call(script, Call::Hotkey, (&raw const hotkey).cast());
}

pub fn telemetry(telemetry: &Telemetry) {
    if with(|host| host.calls == 0) {
        call_all(Call::Telemetry, telemetry);
    }
}

/// What the console has to do after a command.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Clear,
}

/// Runs a line from the console.
pub fn run(line: &str) -> Outcome {
    let words = split(line);
    let Some((name, arguments)) = words.split_first() else {
        return Outcome::Done;
    };
    let name = name.to_ascii_lowercase();
    let result = match (name.as_str(), arguments) {
        ("clear", []) => return Outcome::Clear,
        ("help", []) => {
            help();
            Ok(())
        }
        ("scripts", []) => {
            list();
            Ok(())
        }
        ("start", [script]) => start(script),
        ("stop", [script]) => stop(script),
        ("restart", [script]) => restart(script),
        ("restart", []) => {
            stop_all();
            start_all();
            Ok(())
        }
        _ => run_script_command(&name, arguments),
    };
    if let Err(error) = result {
        log::error(error);
    }
    Outcome::Done
}

fn run_script_command(name: &str, arguments: &[String]) -> Result<(), String> {
    if let Some((name, help)) = COMMANDS.iter().find(|(command, _)| *command == name) {
        return Err(format!("usage: {name} {help}"));
    }
    let script = with(|host| host.commands.get(name).map(|command| command.script))
        .ok_or_else(|| format!("there is no command {name}; help lists them"))?;
    let arguments: Vec<_> = arguments.iter().map(|word| Str::new(word)).collect();
    let command = abi::Command {
        name: Str::new(name),
        arguments: arguments.as_ptr(),
        count: arguments.len(),
    };
    call(script, Call::Command, (&raw const command).cast());
    Ok(())
}

fn help() {
    for (name, help) in COMMANDS {
        log::info(format!("{name} {help}"));
    }
    let lines: Vec<_> = with(|host| {
        host.commands
            .iter()
            .filter_map(|(name, command)| {
                let script = &host.scripts.get(&command.script)?.name;
                Some(format!("{name} {} ({script})", command.help))
            })
            .collect()
    });
    for line in lines {
        log::info(line);
    }
}

fn list() {
    let running = running();
    let installed = installed();
    if installed.is_empty() {
        let folder = with(|host| host.scripts_folder.display().to_string());
        log::info(format!("there are no scripts in {folder}"));
    }
    for name in installed {
        let state = if running.contains(&name) {
            "running"
        } else {
            "stopped"
        };
        log::info(format!("{name}: {state}"));
    }
}

/// Splits a line into words. Quotes keep words with spaces together.
fn split(line: &str) -> Vec<String> {
    let mut words = vec![];
    let mut word: Option<String> = None;
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            c if c.is_whitespace() && !quoted => words.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

/// What the last word of a line could become: names of commands, or of scripts after the hook's
/// own commands that take one.
pub fn completions(line: &str) -> Vec<String> {
    let (before, word) = match line.rfind(' ') {
        Some(space) => line.split_at(space + 1),
        None => ("", line),
    };
    let candidates = match before.trim() {
        "" => {
            let mut names: Vec<_> = COMMANDS
                .iter()
                .map(|(name, _)| (*name).to_owned())
                .collect();
            names.extend(with(|host| {
                host.commands.keys().cloned().collect::<Vec<_>>()
            }));
            names.sort_unstable();
            names
        }
        "start" => {
            let running = running();
            let mut names = installed();
            names.retain(|name| !running.contains(name));
            names
        }
        "stop" => running(),
        "restart" => installed(),
        _ => vec![],
    };
    let word = word.to_ascii_lowercase();
    candidates
        .into_iter()
        .filter(|name| name.to_ascii_lowercase().starts_with(&word))
        .collect()
}

/// Runs a function of the interface for a script. A panic must not leave it: it would end the
/// game.
fn answer(id: ScriptId, run: impl FnOnce(&mut Host) -> Result<(), (Status, String)>) -> Status {
    if !guard::has_stack() {
        return abi::FAILED;
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with(|host| {
            let (status, error) = match run(host) {
                Ok(()) => return abi::OK,
                Err(error) => error,
            };
            if let Some(script) = host.scripts.get_mut(&id) {
                script.last_error = error;
            }
            status
        })
    }));
    result.unwrap_or(abi::FAILED)
}

/// Copies a text of a script into its buffer.
///
/// # Safety
/// The buffer must have room for `size` bytes.
unsafe fn copy(
    id: ScriptId,
    buffer: *mut c_char,
    size: usize,
    text: impl FnOnce(&Script) -> String,
) -> usize {
    if !guard::has_stack() {
        return 0;
    }
    let text = with(|host| host.scripts.get(&id).map(text)).unwrap_or_default();
    // SAFETY: guaranteed by the caller.
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), buffer.cast(), text.len().min(size));
    }
    text.len()
}

unsafe extern "C" fn api_log(id: ScriptId, level: u32, text: Str) {
    if !guard::has_stack() {
        return;
    }
    let level = match level {
        0 => Level::Info,
        1 => Level::Warning,
        _ => Level::Error,
    };
    // SAFETY: the script passes a valid text. It is copied before the log is locked.
    let text = unsafe { text.read() };
    log::write_as(id, level, &text);
}

unsafe extern "C" fn api_last_error(id: ScriptId, buffer: *mut c_char, size: usize) -> usize {
    // SAFETY: the script passes a buffer of this size.
    unsafe { copy(id, buffer, size, |script| script.last_error.clone()) }
}

unsafe extern "C" fn api_name(id: ScriptId, buffer: *mut c_char, size: usize) -> usize {
    // SAFETY: as above.
    unsafe { copy(id, buffer, size, |script| script.name.clone()) }
}

unsafe extern "C" fn api_folder(id: ScriptId, buffer: *mut c_char, size: usize) -> usize {
    // SAFETY: as above.
    unsafe {
        copy(id, buffer, size, |script| {
            script.folder.display().to_string()
        })
    }
}

unsafe extern "C" fn api_register_command(id: ScriptId, name: Str, help: Str) -> Status {
    // SAFETY: the script passes valid texts.
    let (name, help) = unsafe { (name.read().to_ascii_lowercase(), help.read()) };
    answer(id, |host| {
        if !is_word(&name) {
            return Err((abi::FAILED, format!("{name:?} is not one word")));
        }
        if COMMANDS.iter().any(|(command, _)| *command == name) {
            return Err((abi::FAILED, format!("{name} is a command of the hook")));
        }
        if let Some(owner) = host.commands.get(&name).map(|command| command.script)
            && owner != id
        {
            return Err(taken(host, owner));
        }
        host.commands.insert(name, Command { script: id, help });
        Ok(())
    })
}

/// Answers a question about the game. A panic must not leave it: it would end the game.
fn ask<R>(empty: R, question: impl FnOnce() -> R) -> R {
    if !guard::has_stack() {
        return empty;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(question)).unwrap_or(empty)
}

/// # Safety
/// `out` must be a place for a `T`.
unsafe fn give<T>(out: *mut T, question: impl FnOnce() -> Option<T>) -> Status {
    match ask(None, question) {
        Some(answer) => {
            // SAFETY: guaranteed by the caller.
            unsafe { out.write(answer) };
            abi::OK
        }
        None => abi::NOTHING,
    }
}

/// # Safety
/// `out` must have room for `room` things.
unsafe fn give_list<T>(out: *mut T, room: usize, question: impl FnOnce() -> Vec<T>) -> usize {
    let items = ask(vec![], question);
    let count = items.len();
    for (index, item) in items.into_iter().take(room).enumerate() {
        // SAFETY: guaranteed by the caller.
        unsafe { out.add(index).write(item) };
    }
    count
}

unsafe extern "C" fn api_screen(id: ScriptId, buffer: *mut c_char, size: usize) -> usize {
    // SAFETY: as for the texts above.
    unsafe { copy(id, buffer, size, |_| state::screen()) }
}

unsafe extern "C" fn api_is_paused(_id: ScriptId) -> bool {
    ask(false, state::is_paused)
}

unsafe extern "C" fn api_is_alone(_id: ScriptId) -> bool {
    ask(false, state::is_alone)
}

/// The error for what another script has.
fn taken(host: &Host, owner: ScriptId) -> (Status, String) {
    let owner = host.scripts.get(&owner).map(|script| script.name.clone());
    (abi::TAKEN, owner.unwrap_or_default())
}

unsafe extern "C" fn api_register_hotkey(id: ScriptId, hotkey: Hotkey) -> Status {
    let status = answer(id, |host| {
        input::register_hotkey(id, hotkey).map_err(|owner| taken(host, owner))
    });
    if status == abi::OK
        && let Some(purpose) = ask(None, || input::used_by_game(hotkey))
    {
        let text = format!("{hotkey} is also used for {purpose}");
        log::write_as(id, Level::Warning, &text);
    }
    status
}

unsafe extern "C" fn api_release_hotkey(id: ScriptId, hotkey: Hotkey) {
    ask((), || input::release_hotkey(id, hotkey));
}

unsafe extern "C" fn api_key(id: ScriptId, key: Key) -> Button {
    ask(Button::default(), || input::key(id, key))
}

unsafe extern "C" fn api_control(_id: ScriptId, control: Control) -> f32 {
    ask(0.0, || input::control(control))
}

unsafe extern "C" fn api_take_input(id: ScriptId, focus: Focus) -> Status {
    answer(id, |host| {
        if !Focus::ALL.contains(&focus) {
            return Err((abi::FAILED, format!("there is no {focus:?}")));
        }
        input::take(id, focus).map_err(|owner| taken(host, owner))
    })
}

unsafe extern "C" fn api_release_input(id: ScriptId) {
    ask((), || input::release(id));
}

unsafe extern "C" fn api_mouse(id: ScriptId, out: *mut Mouse) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || input::mouse(id)) }
}

unsafe extern "C" fn api_typed_text(id: ScriptId, buffer: *mut c_char, size: usize) -> usize {
    // SAFETY: as for the texts above.
    unsafe { copy(id, buffer, size, |_| input::typed(id)) }
}

unsafe extern "C" fn api_draw(id: ScriptId, shape: *const Shape) {
    // SAFETY: the script passes a shape with a valid text.
    ask((), || unsafe { screen::draw(id, &*shape) });
}

unsafe extern "C" fn api_screen_width(_id: ScriptId) -> f32 {
    ask(0.0, screen::width)
}

unsafe extern "C" fn api_text_width(_id: ScriptId, font: Font, size: f32, text: Str) -> f32 {
    ask(0.0, || {
        // SAFETY: the script passes a valid text.
        let text = unsafe { text.read() };
        screen::text_width(font, size, &text)
    })
}

/// Gives a script its new picture, or the error.
///
/// # Safety
/// `out` must be a place for the answer.
unsafe fn give_image(
    id: ScriptId,
    out: *mut ImageInfo,
    make: impl FnOnce(&Script) -> Result<ImageInfo, String>,
) -> Status {
    let mut made = None;
    let status = answer(id, |host| {
        let script = host.scripts.get(&id).ok_or((abi::FAILED, String::new()))?;
        made = Some(make(script).map_err(|error| (abi::FAILED, error))?);
        Ok(())
    });
    // Not inside `answer`: a fault here would leave the state borrowed
    if let Some(image) = made {
        // SAFETY: guaranteed by the caller.
        unsafe { out.write(image) };
    }
    status
}

unsafe extern "C" fn api_load_image(id: ScriptId, path: Str, out: *mut ImageInfo) -> Status {
    // SAFETY: the script passes a valid text and a place for the answer.
    unsafe {
        let path = path.read();
        give_image(id, out, |script| {
            screen::load_image(id, &script.folder.join(path))
        })
    }
}

unsafe extern "C" fn api_create_image(
    id: ScriptId,
    width: u32,
    height: u32,
    pixels: *const [u8; 4],
    out: *mut ImageInfo,
) -> Status {
    // Copied before the hook's state is borrowed, which a crash here would leave borrowed
    let copied = screen::check_size(width, height).map(|()| {
        // SAFETY: the script passes as many pixels as the size says.
        unsafe { std::slice::from_raw_parts(pixels, width as usize * height as usize) }.to_vec()
    });
    // SAFETY: the script passes a place for the answer.
    unsafe {
        give_image(id, out, |_| {
            copied.and_then(|pixels| screen::add_image(id, width, height, pixels))
        })
    }
}

unsafe extern "C" fn api_free_image(id: ScriptId, image: u32) {
    ask((), || screen::free_image(id, image));
}

/// Changes something about a kart or the world.
fn attempt(id: ScriptId, change: impl FnOnce() -> Result<(), Refusal>) -> Status {
    // Not inside `answer`: a fault in the game or in the script's data would leave the state borrowed
    let result = ask(Err("the hook failed".into()), change);
    answer(id, |host| {
        result.map_err(|refusal| match refusal {
            Refusal::Taken(owner) => taken(host, owner),
            Refusal::Failed(reason) => (abi::FAILED, reason),
        })
    })
}

unsafe extern "C" fn api_hold_control(id: ScriptId, control: Control, value: f32) -> Status {
    attempt(id, || vehicle::hold_control(id, control, value))
}

unsafe extern "C" fn api_release_control(id: ScriptId, control: Control) {
    ask((), || vehicle::release_control(id, control));
}

unsafe extern "C" fn api_hold_aid(id: ScriptId, aid: Aid, is_on: bool) -> Status {
    attempt(id, || vehicle::hold_aid(id, aid, is_on))
}

unsafe extern "C" fn api_release_aid(id: ScriptId, aid: Aid) {
    ask((), || vehicle::release_aid(id, aid));
}

unsafe extern "C" fn api_shift(id: ScriptId, kart: i32, up: bool) -> Status {
    attempt(id, || vehicle::shift(kart, up))
}

unsafe extern "C" fn api_place_kart(
    id: ScriptId,
    kart: i32,
    position: Vec3,
    heading: f32,
    reset: bool,
) -> Status {
    attempt(id, || vehicle::place(kart, position, heading, reset))
}

unsafe extern "C" fn api_move_kart(id: ScriptId, kart: i32, pose: *const Pose) -> Status {
    // SAFETY: the script passes a pose.
    attempt(id, || vehicle::move_to(kart, unsafe { &*pose }))
}

unsafe extern "C" fn api_set_velocity(id: ScriptId, kart: i32, velocity: Vec3) -> Status {
    attempt(id, || vehicle::set_velocity(kart, velocity))
}

unsafe extern "C" fn api_set_angular_velocity(id: ScriptId, kart: i32, velocity: Vec3) -> Status {
    attempt(id, || vehicle::set_angular_velocity(kart, velocity))
}

unsafe extern "C" fn api_kart_value(
    _id: ScriptId,
    kart: i32,
    value: KartValue,
    out: *mut f32,
) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || vehicle::value(kart, value)) }
}

unsafe extern "C" fn api_set_kart_value(
    id: ScriptId,
    kart: i32,
    value: KartValue,
    amount: f32,
) -> Status {
    attempt(id, || vehicle::set_value(id, kart, value, amount))
}

unsafe extern "C" fn api_release_kart_value(id: ScriptId, kart: i32, value: KartValue) {
    ask((), || vehicle::release_value(id, kart, value));
}

unsafe extern "C" fn api_world_value(_id: ScriptId, value: WorldValue, out: *mut f32) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || vehicle::world_value(value)) }
}

unsafe extern "C" fn api_hold_world_value(id: ScriptId, value: WorldValue, amount: f32) -> Status {
    attempt(id, || vehicle::hold_world_value(id, value, amount))
}

unsafe extern "C" fn api_release_world_value(id: ScriptId, value: WorldValue) {
    ask((), || vehicle::release_world_value(id, value));
}

unsafe extern "C" fn api_setup_item(
    _id: ScriptId,
    kart: i32,
    item: SetupItem,
    out: *mut SetupChoices,
) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || setup::item(kart, item)) }
}

unsafe extern "C" fn api_setup_choice(
    id: ScriptId,
    kart: i32,
    item: SetupItem,
    index: i32,
    buffer: *mut c_char,
    size: usize,
) -> usize {
    let name = ask(None, || setup::choice(kart, item, index)).unwrap_or_default();
    // SAFETY: as for the texts above.
    unsafe { copy(id, buffer, size, |_| name) }
}

unsafe extern "C" fn api_change_setup(
    id: ScriptId,
    kart: i32,
    changes: *const SetupChange,
    count: usize,
) -> Status {
    attempt(id, || {
        // SAFETY: the script passes as many changes as it says.
        let changes = unsafe { std::slice::from_raw_parts(changes, count) };
        setup::change(kart, changes)
    })
}

unsafe extern "C" fn api_hold_camera(id: ScriptId, camera: *const Camera) -> Status {
    // SAFETY: the script passes a camera.
    attempt(id, || camera::hold(id, unsafe { &*camera }))
}

unsafe extern "C" fn api_release_camera(id: ScriptId) {
    ask((), || camera::release(id));
}

unsafe extern "C" fn api_game_camera_name(
    id: ScriptId,
    index: i32,
    buffer: *mut c_char,
    size: usize,
) -> usize {
    let name = ask(None, || camera::game_camera_name(index)).unwrap_or_default();
    // SAFETY: as for the texts above.
    unsafe { copy(id, buffer, size, |_| name) }
}

unsafe extern "C" fn api_draw_in_world(
    id: ScriptId,
    shape: *const WorldShape,
    through_walls: bool,
) {
    // SAFETY: the script passes a shape with a valid text.
    ask((), || unsafe { scene::draw(id, &*shape, through_walls) });
}

/// A path from a script, which may start in its folder. Only inside [`ask`], which makes sure that
/// the stack is long enough: the hook's state is borrowed meanwhile.
///
/// # Safety
/// The text must be valid.
unsafe fn in_folder(id: ScriptId, path: Str) -> PathBuf {
    let folder = with(|host| host.scripts.get(&id).map(|script| script.folder.clone()));
    // SAFETY: guaranteed by the caller.
    folder.unwrap_or_default().join(unsafe { path.read() })
}

unsafe extern "C" fn api_load_sound(id: ScriptId, path: Str, out: *mut u32) -> Status {
    // SAFETY: the script passes a valid text and a place for the answer.
    unsafe { create(id, out, || sounds::load(id, &in_folder(id, path))) }
}

unsafe extern "C" fn api_create_sound(
    id: ScriptId,
    samples: *const f32,
    count: usize,
    rate: u32,
    channels: u32,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes as many samples as it says and a place for the answer.
    unsafe {
        create(id, out, || {
            let samples = std::slice::from_raw_parts(samples, count);
            sounds::create(id, samples, rate, channels)
        })
    }
}

unsafe extern "C" fn api_play_sound(
    id: ScriptId,
    sound: u32,
    playback: *const Playback,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes a playback and a place for the answer.
    unsafe { create(id, out, || sounds::play(id, sound, &*playback)) }
}

unsafe extern "C" fn api_is_sound_playing(id: ScriptId, playing: u32) -> bool {
    ask(false, || sounds::is_playing(id, playing))
}

unsafe extern "C" fn api_change_sound(id: ScriptId, playing: u32, playback: *const Playback) {
    // SAFETY: the script passes a playback.
    let playback = unsafe { *playback };
    ask((), || sounds::change_playing(id, playing, &playback));
}

unsafe extern "C" fn api_stop_sound(id: ScriptId, playing: u32) {
    ask((), || sounds::stop(id, playing));
}

unsafe extern "C" fn api_play_music(id: ScriptId, path: Str, volume: f32) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a valid text.
        let path = unsafe { in_folder(id, path) };
        sounds::play_music(id, &path, volume)
    })
}

unsafe extern "C" fn api_is_music_playing(id: ScriptId) -> bool {
    ask(false, || sounds::is_music_playing(id))
}

unsafe extern "C" fn api_set_music_volume(id: ScriptId, volume: f32) {
    ask((), || sounds::set_music_volume(id, volume));
}

unsafe extern "C" fn api_stop_music(id: ScriptId) {
    ask((), || sounds::stop_music(id));
}

unsafe extern "C" fn api_hold_volume(
    id: ScriptId,
    kart: i32,
    group: SoundGroup,
    volume: f32,
) -> Status {
    attempt(id, || sounds::hold_volume(id, kart, group, volume))
}

unsafe extern "C" fn api_release_volume(id: ScriptId, kart: i32, group: SoundGroup) {
    ask((), || sounds::release_volume(id, kart, group));
}

unsafe extern "C" fn api_replace_sound(
    id: ScriptId,
    kart: i32,
    what: GameSound,
    sample: i32,
    sound: u32,
) -> Status {
    attempt(id, || sounds::replace(id, kart, what, sample, sound))
}

unsafe extern "C" fn api_weather(_id: ScriptId, out: *mut Weather) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, weather::weather) }
}

unsafe extern "C" fn api_hold_weather(id: ScriptId, to: *const Weather) -> Status {
    // SAFETY: the script passes weather.
    attempt(id, || weather::hold_weather(id, unsafe { &*to }))
}

unsafe extern "C" fn api_release_weather(id: ScriptId) {
    ask((), || weather::release_weather(id));
}

unsafe extern "C" fn api_light(_id: ScriptId, out: *mut Light) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, weather::light) }
}

unsafe extern "C" fn api_hold_light(id: ScriptId, light: *const Light) -> Status {
    // SAFETY: the script passes a light.
    attempt(id, || weather::hold_light(id, unsafe { &*light }))
}

unsafe extern "C" fn api_release_light(id: ScriptId) {
    ask((), || weather::release_light(id));
}

unsafe extern "C" fn api_hold_time(id: ScriptId, speed: f32) -> Status {
    attempt(id, || time::hold(id, speed))
}

unsafe extern "C" fn api_release_time(id: ScriptId) {
    ask((), || time::release(id));
}

unsafe extern "C" fn api_hold_pause(id: ScriptId) -> Status {
    attempt(id, || time::hold_pause(id))
}

unsafe extern "C" fn api_release_pause(id: ScriptId) {
    ask((), || time::release_pause(id));
}

unsafe extern "C" fn api_start_session(id: ScriptId, plan: *const SessionPlan) -> Status {
    // SAFETY: the script passes a plan.
    attempt(id, || race::start(id, unsafe { &*plan }))
}

unsafe extern "C" fn api_end_session(id: ScriptId) {
    ask((), || race::end(id));
}

unsafe extern "C" fn api_grid(_id: ScriptId, out: *mut Pose, room: usize) -> usize {
    // SAFETY: the script passes room for this many.
    unsafe { give_list(out, room, race::grid) }
}

unsafe extern "C" fn api_chat(_id: ScriptId, out: *mut ChatLine, room: usize) -> usize {
    // SAFETY: as above.
    unsafe { give_list(out, room, chat::lines) }
}

unsafe extern "C" fn api_show_chat(id: ScriptId, name: Str, text: Str, color: Color) -> Status {
    attempt(id, || {
        // SAFETY: the script passes valid texts.
        let (name, text) = unsafe { (name.read(), text.read()) };
        chat::show(&name, &text, color)
    })
}

unsafe extern "C" fn api_send_chat(id: ScriptId, text: Str) -> Status {
    // SAFETY: the script passes a valid text.
    attempt(id, || chat::send(&unsafe { text.read() }))
}

unsafe extern "C" fn api_save_replay(id: ScriptId, path: Str, part: *const TimeSpan) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a valid text, and a part or null.
        let (path, part) = unsafe { (path.read(), part.as_ref()) };
        replay::save(&path, part.copied())
    })
}

unsafe extern "C" fn api_open_replay(id: ScriptId) -> Status {
    attempt(id, replay::open)
}

unsafe extern "C" fn api_open_replay_file(id: ScriptId, path: Str) -> Status {
    // SAFETY: the script passes a valid text.
    attempt(id, || replay::open_file(&unsafe { path.read() }))
}

unsafe extern "C" fn api_close_replay(id: ScriptId) -> Status {
    attempt(id, replay::close)
}

unsafe extern "C" fn api_seek_replay(id: ScriptId, position: f32) -> Status {
    attempt(id, || replay::seek(position))
}

unsafe extern "C" fn api_set_replay_speed(id: ScriptId, speed: f32) -> Status {
    attempt(id, || replay::set_speed(speed))
}

unsafe extern "C" fn api_watch_kart(id: ScriptId, kart: i32) -> Status {
    attempt(id, || replay::watch(kart))
}

unsafe extern "C" fn api_set_replay_camera(id: ScriptId, index: i32) -> Status {
    attempt(id, || replay::set_camera(index))
}

unsafe extern "C" fn api_hold_look(id: ScriptId, kart: i32, look: *const KartLook) -> Status {
    // SAFETY: the script passes a look.
    attempt(id, || looks::hold_look(id, kart, unsafe { &*look }))
}

unsafe extern "C" fn api_release_look(id: ScriptId, kart: i32) {
    ask((), || looks::release_look(id, kart));
}

unsafe extern "C" fn api_hold_paints(
    id: ScriptId,
    kart: i32,
    files: *const Str,
    count: usize,
) -> Status {
    attempt(id, || {
        let files: Vec<_> = (0..count)
            // SAFETY: the script passes this many valid texts.
            .map(|index| unsafe { in_folder(id, files.add(index).read()) })
            .collect();
        looks::hold_paints(id, kart, &files)
    })
}

unsafe extern "C" fn api_release_paints(id: ScriptId, kart: i32) {
    ask((), || looks::release_paints(id, kart));
}

unsafe extern "C" fn api_restore_sound(id: ScriptId, kart: i32, what: GameSound, sample: i32) {
    ask((), || sounds::restore(id, kart, what, sample));
}

/// Makes something and gives the script its number.
///
/// # Safety
/// `out` must be a place for the answer.
unsafe fn create(
    id: ScriptId,
    out: *mut u32,
    make: impl FnOnce() -> Result<u32, Refusal>,
) -> Status {
    attempt(id, || {
        let number = make()?;
        // SAFETY: guaranteed by the caller.
        unsafe { out.write(number) };
        Ok(())
    })
}

unsafe extern "C" fn api_create_object(
    id: ScriptId,
    shape: *const ObjectShape,
    pose: *const Pose,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes a shape with a valid text, a pose and a place for the answer.
    unsafe {
        create(id, out, || {
            let folder = with(|host| host.scripts.get(&id).map(|script| script.folder.clone()));
            objects::create(id, &*shape, &folder.unwrap_or_default(), &*pose)
        })
    }
}

unsafe extern "C" fn api_place_object(id: ScriptId, object: u32, pose: *const Pose) {
    // SAFETY: the script passes a pose.
    ask((), || objects::place(id, object, unsafe { &*pose }));
}

unsafe extern "C" fn api_fade_object(id: ScriptId, object: u32, opacity: f32) {
    ask((), || {
        objects::fade(id, object, opacity);
        karts::fade_ghost(id, object, opacity);
    });
}

unsafe extern "C" fn api_free_object(id: ScriptId, object: u32) {
    ask((), || {
        objects::free(id, object);
        karts::free(id, object);
        sounds::free(id, object);
    });
}

unsafe extern "C" fn api_spawn_kart(
    id: ScriptId,
    look: *const KartLook,
    position: Vec3,
    heading: f32,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes a look and a place for the answer.
    unsafe { create(id, out, || karts::spawn(id, &*look, position, heading)) }
}

unsafe extern "C" fn api_drive_kart(id: ScriptId, kart: i32, controls: KartControls) {
    ask((), || karts::drive(id, kart, controls));
}

unsafe extern "C" fn api_create_ghost(
    id: ScriptId,
    look: *const KartLook,
    out: *mut u32,
) -> Status {
    // SAFETY: as above.
    unsafe { create(id, out, || karts::create_ghost(id, &*look)) }
}

unsafe extern "C" fn api_place_ghost(id: ScriptId, ghost: u32, pose: *const GhostPose) {
    // SAFETY: the script passes a pose.
    ask((), || karts::place_ghost(id, ghost, unsafe { &*pose }));
}

/// Makes the functions that only pass a question on. In all of them the script passes a place for
/// what it asks for.
macro_rules! questions {
    ($($name:ident($($argument:ident: $kind:ty),*) -> $answer:ty = $question:path;)*) => {
        $(unsafe extern "C" fn $name(
            _id: ScriptId,
            $($argument: $kind,)*
            out: *mut $answer,
        ) -> Status {
            // SAFETY: the script passes a place for the answer.
            unsafe { give(out, || $question($($argument),*)) }
        })*
    };
}

macro_rules! lists {
    ($($name:ident($($argument:ident: $kind:ty),*) -> $item:ty = $question:path;)*) => {
        $(unsafe extern "C" fn $name(
            _id: ScriptId,
            $($argument: $kind,)*
            out: *mut $item,
            room: usize,
        ) -> usize {
            // SAFETY: the script passes a place with this much room.
            unsafe { give_list(out, room, || $question($($argument),*)) }
        })*
    };
}

questions! {
    api_kart_state(number: i32) -> KartState = state::kart_state;
    api_session() -> Session = state::session;
    api_track() -> TrackInfo = state::track;
    api_ground(below: Vec3) -> Ground = state::ground;
    api_track_position(point: Vec3) -> TrackPosition = state::track_position;
    api_track_pose(position: TrackPosition) -> Pose = state::track_pose;
    api_camera() -> Camera = camera::seen;
    api_game_camera(index: i32) -> Camera = camera::game_camera;
    api_kart_look(kart: i32) -> KartLook = state::kart_look;
    api_recording() -> TimeSpan = replay::recording;
    api_replay() -> Replay = replay::replay;
}

lists! {
    api_replay_cameras() -> Text<128> = replay::cameras;
    api_karts() -> Kart = state::karts;
    api_standings() -> Standing = state::standings;
    api_drivers() -> Driver = state::drivers;
    api_laps(number: i32) -> Lap = state::laps;
    api_players() -> Player = state::players;
    api_centre_line() -> Segment = state::centre_line;
    api_cast_ray(from: Vec3, direction: Vec3, length: f32) -> RayHit = objects::cast_ray;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_script_makes_happen_waits_for_the_next_frame() {
        let waiting = || with(|host| host.events.len());
        counted(|| event(Event::Entered));
        // Keeps its place behind the one that waits
        event(Event::Started);
        assert_eq!(waiting(), 2);
        frame(0.01);
        assert_eq!(waiting(), 0);
    }

    #[test]
    fn quotes_keep_words_together() {
        assert_eq!(
            split(r#"say "two words" three"#),
            ["say", "two words", "three"]
        );
        assert_eq!(split(r#"say """#), ["say", ""]);
        assert_eq!(split("  "), Vec::<String>::new());
    }
}
