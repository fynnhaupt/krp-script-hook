//! The server hook: the DLL that the launcher loads into the game's dedicated server. It loads the
//! server scripts and calls them.
//!
//! When it is loaded, the server has not run yet and its code is still encrypted. So the start has
//! three steps, each of which sets up the next:
//!
//! 1. The launcher calls [`krp_server_init`], which replaces only an import.
//! 2. The server's first call of that import comes with the code readable. That is the time to
//!    hook the [entry of the game events](GAME_EVENT).
//! 3. The game events are the server's start, each turn of its main loop, and its end.
//!
//! How this was found: `docs/research/dedicated-server.md`.

mod acts;
mod admins;
mod bans;
pub mod button;
mod chat;
pub mod commands;
mod event;
mod events;
mod game_polls;
mod grid;
pub mod host;
pub mod joining;
pub mod messages;
mod mutes;
mod orders;
mod packets;
mod penalties;
mod players;
pub mod polls;
mod programme;
mod server;
mod sessions;
mod setups;
pub mod start;
mod state;
mod track;
mod weather;

use std::cell::Cell;
use std::ffi::{c_int, c_void};
use std::fs::File;
use std::io::Write;
use std::os::windows::io::FromRawHandle;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use krp_script_hook_host::channel::{self, Permission};
use krp_script_hook_host::game::{self, EngineCall, Replaced};
use krp_script_hook_host::{log, protect};
use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE, SetStdHandle};

use start::Report;

/// Passes everything that happens from the engine to the game module.
const GAME_EVENT: usize = 0x3BEB0;
const GAME_EVENT_START: [u8; 17] = [
    0x44, 0x89, 0x44, 0x24, 0x18, 0x89, 0x54, 0x24, 0x10, 0x89, 0x4C, 0x24, 0x08, 0x48, 0x83, 0xEC,
    0x38,
];
/// The game events of a dedicated server
const SERVER_START: c_int = 45;
const SERVER_FRAME: c_int = 46;
const SERVER_END: c_int = 48;
/// A player wants in, as a client that the server knows since a moment. The first argument is the
/// client; anything but 0 refuses him.
const PLAYER_CONNECTS: c_int = 8;
/// A player starts to load, for the first time or as the event has started again. From then on the
/// server's messages reach him. The first argument is the client.
const PLAYER_LOADS: c_int = 11;
/// A client has sent data. The first argument is the client.
const DATA: c_int = 20;

/// The engine call that makes the server announce itself to the master server from then on
const ANNOUNCE: u32 = 811;
/// Whether it does
const IS_ANNOUNCED: usize = 0x9A14D0;
/// The engine call that sends a session message to all clients
const MESSAGE: u32 = 790;
/// The one that sends it to a single client. The game uses it only to repeat what was before
const MESSAGE_TO_ONE: c_int = 791;

type TimeGetTime = unsafe extern "system" fn() -> u32;
type GameEvent = unsafe extern "C" fn(c_int, c_int, c_int) -> c_int;

struct Settings {
    folder: PathBuf,
    is_private: bool,
    player_scripts: Permission,
}

static SETTINGS: OnceLock<Settings> = OnceLock::new();
/// The way to the launcher, until the report is sent
static LAUNCHER: Mutex<Option<File>> = Mutex::new(None);
/// The import that calls [`first_time`], and what it held
static TIME: Mutex<Option<(Replaced, usize)>> = Mutex::new(None);
static GAME_EVENT_BEFORE: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static LAST_FRAME: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn is_private() -> bool {
    SETTINGS.get().is_some_and(|settings| settings.is_private)
}

fn allows_player_scripts() -> bool {
    let settings = SETTINGS.get();
    settings.is_some_and(|settings| settings.player_scripts == Permission::Allowed)
}

/// Tells the launcher how the start went. Only the first report counts.
fn report(report: &Report) {
    let launcher = LAUNCHER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(mut launcher) = launcher {
        // The launcher may be gone
        let _ = launcher.write_all(report.to_text().as_bytes());
    }
}

/// Decides what happens when the hook can't work: the server runs without scripts. A private one
/// must not run then, as it would be public. Returns whether it may.
fn go_without_scripts(reason: &str) -> bool {
    if is_private() {
        let text =
            format!("{reason} It can't be kept out of the public list, so it doesn't start.");
        log::error(&text);
        report(&Report::Failed(text));
        return false;
    }
    let text = format!("{reason} The server runs without scripts.");
    log::error(&text);
    report(&Report::WithoutScripts(text));
    true
}

fn end_process() -> ! {
    std::process::exit(1)
}

/// The launcher calls this in a thread of its own while the server is suspended.
#[unsafe(no_mangle)]
pub extern "system" fn krp_server_init(_: *mut c_void) -> u32 {
    let mut may_run = false;
    protect("the preparation", || may_run = prepare());
    if may_run { start::GO } else { 0 }
}

/// Returns whether the server may run.
fn prepare() -> bool {
    // SAFETY: the launcher starts the server with a pipe as its output. It is taken away here, so
    // nothing else writes to it and it closes with the report.
    let launcher = unsafe {
        let pipe = GetStdHandle(STD_OUTPUT_HANDLE);
        SetStdHandle(STD_OUTPUT_HANDLE, std::ptr::null_mut());
        File::from_raw_handle(pipe)
    };
    *LAUNCHER.lock().unwrap_or_else(PoisonError::into_inner) = Some(launcher);

    if let Err(error) = open_log() {
        report(&Report::Failed(error));
        return false;
    }
    game::stay_loaded();
    if !game::has_known_header() {
        return go_without_scripts(&unknown_version());
    }
    let Some(place) = game::import("WINMM.dll", "timeGetTime") else {
        return go_without_scripts(&unknown_version());
    };
    // SAFETY: the server has not run yet, and `first_time` stands in for `timeGetTime`.
    let replaced = unsafe { Replaced::new(place, first_time as *const () as usize) };
    *TIME.lock().unwrap_or_else(PoisonError::into_inner) = Some(replaced);
    true
}

fn open_log() -> Result<(), String> {
    let version = env!("CARGO_PKG_VERSION");
    if std::env::var(start::VERSION).as_deref() != Ok(version) {
        return Err(format!(
            "krp-server.exe and krp_server_hook.dll are from different releases; the DLL is {version}."
        ));
    }
    let folder = PathBuf::from(std::env::var_os(start::FOLDER).unwrap_or_default());
    let file = folder.join(start::LOG_FILE);
    log::open_alone(&file).map_err(|error| {
        if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) {
            format!("Another server runs from {}.", folder.display())
        } else {
            format!("{} can't be written: {error}.", file.display())
        }
    })?;
    log::info(format!("krp-server {version}"));
    let is_private = std::env::var_os(start::PRIVATE).is_some();
    let player_scripts = if std::env::var_os(start::NO_PLAYER_SCRIPTS).is_some() {
        log::info("players can't run scripts on this server");
        Permission::Forbidden
    } else {
        Permission::Allowed
    };
    let _ = SETTINGS.set(Settings {
        folder,
        is_private,
        player_scripts,
    });
    Ok(())
}

fn unknown_version() -> String {
    format!(
        "krp-server {} works only with {} of Kart Racing Pro, and this is another version: look for \
         a new krp-server.",
        env!("CARGO_PKG_VERSION"),
        game::VERSION
    )
}

/// The server's first question for the time: its code is readable now, and nothing of the game has
/// started.
unsafe extern "system" fn first_time() -> u32 {
    let time = TIME.lock().unwrap_or_else(PoisonError::into_inner).take();
    let Some((replaced, before)) = time else {
        return 0;
    };
    // SAFETY: the main thread runs this, and `before` is `timeGetTime`.
    let time_get_time: TimeGetTime = unsafe {
        replaced.restore(before);
        std::mem::transmute(before)
    };
    let mut may_run = !is_private();
    protect("the start", || may_run = hook_game_events());
    if !may_run {
        end_process();
    }
    // SAFETY: as above.
    unsafe { time_get_time() }
}

/// Returns whether the server may run.
fn hook_game_events() -> bool {
    if !game::is_known() {
        return go_without_scripts(&unknown_version());
    }
    // SAFETY: the version is known, so the functions are there, and this is the main thread.
    let original = unsafe {
        packets::hook().and_then(|()| {
            game::detour(
                game::base() + GAME_EVENT,
                &GAME_EVENT_START,
                on_game_event as *const () as usize,
            )
        })
    };
    match original {
        Ok(original) => {
            GAME_EVENT_BEFORE.store(original, Relaxed);
            true
        }
        Err(error) => go_without_scripts(&format!("The server can't be hooked: {error}.")),
    }
}

unsafe extern "C" fn on_game_event(id: c_int, a: c_int, b: c_int) -> c_int {
    // Set if the game must not handle it
    let mut answer = None;
    match id {
        SERVER_START => protect("watching the engine calls", || {
            // SAFETY: the version is known, and the game module has just got the dispatcher.
            unsafe { game::hook_engine_calls(on_engine_call) };
        }),
        // Before the server closes, so scripts still find it whole
        SERVER_END => protect("the end of the scripts", || {
            host::stop_all();
        }),
        DATA => protect("data of a client", || {
            answer = messages::receive(a).then_some(0);
        }),
        PLAYER_CONNECTS => protect("a new player", || {
            answer = joining::refuses(a);
        }),
        _ => protect("an event", || events::before(id, a, b)),
    }
    if let Some(answer) = answer {
        return answer;
    }
    // SAFETY: the detour stored the original before this could be called.
    let result = unsafe {
        let before: GameEvent = std::mem::transmute(GAME_EVENT_BEFORE.load(Relaxed));
        before(id, a, b)
    };
    match id {
        SERVER_START => check_private(),
        SERVER_FRAME => protect("the frame", frame),
        SERVER_END => log::info("closed"),
        _ => {
            if id == PLAYER_LOADS {
                protect("the permission", || tell_permission(a));
            }
            protect("an event", || events::after(id, a, result));
        }
    }
    result
}

fn on_engine_call(call: &mut EngineCall) -> bool {
    if call.id() == MESSAGE {
        protect("a session message", || message(call));
    }
    let drops = call.id() == ANNOUNCE && is_private();
    if drops {
        call.answer = 0;
        log::info("the server stays out of the public list");
    }
    drops
}

fn message(call: &EngineCall) {
    let [kind, sub, data, size] = [0, 1, 2, 3].map(|index| call.argument(index));
    if kind as i32 == events::NEWS && data != 0 {
        let size = (size as i32).max(0) as usize;
        // SAFETY: the game sends this many bytes from here.
        let data = unsafe { std::slice::from_raw_parts(data as *const u8, size) };
        events::message(sub as i32, data);
    }
}

/// Tells a player's hook whether it may run scripts. A game without the hook ignores it.
fn tell_permission(client: c_int) {
    let Some(settings) = SETTINGS.get() else {
        return;
    };
    let data = settings.player_scripts.encode();
    if !send_data(client, Permission::NUMBER, &data) {
        log::error(format!(
            "the player with the number {client} can't be told whether scripts are allowed"
        ));
    }
}

/// Sends a packet to a player's hook. Returns whether the game took it.
fn send_data(client: c_int, number: i32, content: &[u8]) -> bool {
    // SAFETY: this runs on the main thread of a hooked server: in an event, in a frame, or for a
    // script that knows a player. The server copies this many bytes from the content, which are
    // far fewer than fit into a packet.
    let result = unsafe {
        game::engine()(
            MESSAGE_TO_ONE,
            client,
            channel::KIND,
            number,
            content.as_ptr(),
            content.len() as c_int,
        )
    };
    result == 0
}

/// Makes sure of it: a private server that would announce itself ends. The first announcement
/// comes from the main loop, so none has gone out yet.
fn check_private() {
    // SAFETY: the version is known, and this is the main thread.
    if is_private() && unsafe { game::read::<c_int>(IS_ANNOUNCED) } != 0 {
        let text = "The server can't be kept out of the public list, so it doesn't start.";
        log::error(text);
        report(&Report::Failed(text.to_owned()));
        end_process();
    }
}

fn frame() {
    let now = Instant::now();
    let elapsed = match LAST_FRAME.replace(Some(now)) {
        Some(last) => (now - last).as_secs_f32(),
        None => {
            start_scripts();
            0.0
        }
    };
    messages::frame();
    host::frame(elapsed);
    // After the votes that came until now
    polls::frame();
}

/// Comes with the first turn of the main loop, when the server has its settings and its event.
fn start_scripts() {
    if let Some(settings) = SETTINGS.get() {
        host::init(&settings.folder.join("scripts"));
        events::start();
        host::start_all();
    }
    log::info("the server is ready");
    report(&Report::Runs(host::running()));
}
