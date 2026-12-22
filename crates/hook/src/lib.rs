//! The DLL that Kart Racing Pro loads: it hooks into the game and loads the scripts.

mod ansi;
mod camera;
mod chat;
pub mod config;
pub mod console;
pub mod events;
mod fonts;
mod game;
pub mod guard;
pub mod host;
mod input;
mod karts;
mod keyboard;
pub mod log;
mod looks;
mod objects;
mod overlay;
mod paint;
mod race;
mod replay;
mod scene;
mod screen;
mod setup;
mod sounds;
mod state;
mod time;
mod vehicle;
mod wave;
mod weather;
mod window;

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char, c_int};
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{HDC, WindowFromDC};
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

use config::Config;
use console::Console;
use game::EngineCall;
use paint::Painter;

/// Comes once per frame on every screen, before the screen's own function.
const FRAME: u32 = 868;
/// Draws the world.
const WORLD: u32 = 66;
const NOTICE_TIME: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Hook {
    console: Console,
    painter: Painter,
    /// How many lines of the log the console has
    seen: usize,
    last_frame: Option<Instant>,
}

/// A message for the first seconds, when the hook can't do its work.
struct Notice {
    painter: Painter,
    text: String,
    until: Option<Instant>,
}

thread_local! {
    static HOOK: RefCell<Hook> = RefCell::default();
    /// Whether the engine has just drawn the world, and nothing else since.
    static IS_WORLD_DRAWN: Cell<bool> = const { Cell::new(false) };
    static NOTICE: RefCell<Option<Notice>> = const { RefCell::new(None) };
}

/// Runs a part of the hook. A panic must not get into the game, which it would end.
fn protect(part: &str, run: impl FnOnce()) {
    if let Err(panic) = catch_unwind(AssertUnwindSafe(run)) {
        let text = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("unknown");
        log::error(format!("{part} failed, this is a bug in the hook: {text}"));
    }
}

fn on_engine_call(call: &mut EngineCall) -> bool {
    if IS_WORLD_DRAWN.take() {
        protect("drawing in the world", draw_in_world);
    }
    match call.id() {
        FRAME => protect("the frame", frame),
        WORLD => {
            protect("the karts", karts::pose);
            IS_WORLD_DRAWN.set(true);
        }
        _ => {}
    }
    vehicle::change(call);
    camera::change(call);
    time::change(call);
    looks::change(call);
    if sounds::change(call) || weather::change(call) || replay::change(call) {
        return true;
    }
    // SAFETY: the call is on its way to the engine.
    unsafe { input::answer(call) }
}

/// The engine is back from drawing the world, and the game hasn't drawn anything over it yet.
fn draw_in_world() {
    if !scene::has_items() {
        return;
    }
    if let Some((width, height)) = scene::target_size() {
        HOOK.with_borrow_mut(|hook| {
            // SAFETY: the engine has drawn with the game's context on this thread.
            unsafe { hook.painter.paint_on(width, height, scene::paint) };
        });
    }
    // Or a second picture of the world in the same frame would show it too
    scene::clear();
}

fn frame() {
    // SAFETY: the game makes engine calls on its main thread, and only a known version gets here.
    unsafe { keyboard::update() };
    let now = Instant::now();
    let (elapsed, lines) = HOOK.with_borrow_mut(|hook| {
        let last = hook.last_frame.replace(now).unwrap_or(now);
        let lines: Vec<_> = window::take_keys()
            .into_iter()
            .filter_map(|key| hook.console.key(key, host::completions))
            .collect();
        ((now - last).as_secs_f32(), lines)
    });
    for line in lines {
        log::info(format!("> {line}"));
        if host::run(&line) == host::Outcome::Clear {
            HOOK.with_borrow_mut(|hook| {
                hook.seen = log::since(usize::MAX).1;
                hook.console.clear();
            });
        }
    }
    // Nothing was shown since the last frame if the window is minimized
    screen::clear();
    scene::clear();
    for (script, hotkey) in input::frame() {
        host::hotkey(script, hotkey);
    }
    events::watch();
    vehicle::frame();
    karts::frame();
    host::frame(elapsed);
    camera::frame(elapsed);
    looks::frame();
    sounds::frame();
    race::frame(elapsed);
    weather::frame(elapsed);
    // Last, as another screen may have no kart and no weather
    replay::frame();
}

fn on_swap(dc: HDC) {
    protect("the console", || {
        // SAFETY: the game is about to swap the buffers of its window, on its main thread.
        unsafe {
            let window = WindowFromDC(dc);
            window::hook(window);
            let mut area = RECT::default();
            GetClientRect(window, &mut area);
            screen::set_size(area.right as f32, area.bottom as f32);
            let pointer = input::pointer().filter(|_| !window::is_open());
            if screen::has_items() || pointer.is_some() {
                HOOK.with_borrow_mut(|hook| {
                    hook.painter.paint(dc, |canvas| {
                        screen::paint(canvas);
                        if let Some(place) = pointer {
                            overlay::pointer(canvas, place);
                        }
                    });
                });
                screen::clear();
            }
            if window::is_open() {
                HOOK.with_borrow_mut(|hook| {
                    let (lines, seen) = log::since(hook.seen);
                    hook.seen = seen;
                    hook.console.push(lines);
                    let suggestions = host::completions(&hook.console.input());
                    let Hook {
                        console, painter, ..
                    } = hook;
                    painter.paint(dc, |canvas| overlay::console(canvas, console, &suggestions));
                });
            }
        }
    });
}

fn on_swap_with_notice(dc: HDC) {
    protect("the notice", || {
        NOTICE.with_borrow_mut(|notice| {
            let Some(notice) = notice else { return };
            let now = Instant::now();
            if now < *notice.until.get_or_insert(now + NOTICE_TIME) {
                let text = &notice.text;
                // SAFETY: the game is about to swap the buffers of its window.
                unsafe {
                    notice
                        .painter
                        .paint(dc, |canvas| overlay::notice(canvas, text));
                }
            }
        });
    });
}

fn on_toggle(open: bool) {
    // SAFETY: the window's messages come on the main thread, and only a known version gets here.
    unsafe { keyboard::block(open) };
}

/// The folder for the copies of the scripts' DLLs that this game loads.
fn copies_folder() -> PathBuf {
    let folder = std::env::temp_dir().join("krp-script-hook");
    // Those of earlier games. A DLL that another game still uses can't be deleted
    if let Ok(entries) = fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    folder.join(std::process::id().to_string())
}

fn start(user_data_folder: &Path) -> Result<(), String> {
    let folder = user_data_folder.join("krp-script-hook");
    fs::create_dir_all(&folder)
        .and_then(|()| log::open(&folder.join("log.txt")))
        .map_err(|error| format!("{}: {error}", folder.display()))?;
    log::info(concat!("krp-script-hook ", env!("CARGO_PKG_VERSION")));

    if !game::is_known() {
        let text = format!(
            "krp-script-hook {} works only with {} of Kart Racing Pro. \
             No scripts are loaded: look for a new version of the hook.",
            env!("CARGO_PKG_VERSION"),
            game::VERSION
        );
        log::error(&text);
        NOTICE.set(Some(Notice {
            painter: Painter::default(),
            text,
            until: None,
        }));
        // SAFETY: the game calls `Startup` on its main thread.
        unsafe { game::hook_swap(on_swap_with_notice) };
        return Ok(());
    }

    let config = Config::load(&folder.join("config.toml")).unwrap_or_else(|error| {
        log::error(format!("config.toml is not used: {error}"));
        Config::default()
    });
    replay::init(user_data_folder);
    window::init(config.console_key()?, on_toggle);

    let game = std::env::current_exe().map_err(|error| error.to_string())?;
    let game_folder = game.parent().unwrap_or(Path::new(""));
    host::init(&game_folder.join("scripts"), &copies_folder());
    // SAFETY: the game calls `Startup` on its main thread, and its version is known.
    unsafe {
        game::hook_engine_calls(on_engine_call);
        if !game::hook_swap(on_swap) {
            log::error("the console can't be shown: the game doesn't import SwapBuffers");
        }
    }
    host::start_all();
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn GetModID() -> *const c_char {
    c"krp".as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn GetModDataVersion() -> c_int {
    6
}

#[unsafe(no_mangle)]
pub extern "C" fn GetInterfaceVersion() -> c_int {
    9
}

/// # Safety
/// The game calls this with its user data folder.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Startup(user_data_folder: *const c_char) -> c_int {
    const UNLOAD: c_int = -1;
    /// 100 Hz telemetry
    const NO_ERROR: c_int = 0;

    // SAFETY: the game passes a C string.
    let user_data_folder = unsafe { CStr::from_ptr(user_data_folder) };
    let user_data_folder = ansi::decode(user_data_folder.to_bytes());
    game::stay_loaded();
    let mut result = UNLOAD;
    protect("the start", || match start(Path::new(&user_data_folder)) {
        Ok(()) => result = NO_ERROR,
        Err(error) => log::error(error),
    });
    if result == UNLOAD {
        // SAFETY: the game calls `Startup` on its main thread.
        unsafe { game::unhook() };
    }
    result
}

#[unsafe(no_mangle)]
pub extern "C" fn Shutdown() {
    protect("the shutdown", || {
        host::stop_all();
        // SAFETY: the game calls `Shutdown` on its main thread.
        unsafe {
            window::unhook();
            game::unhook();
        }
        log::info("closed");
    });
}
