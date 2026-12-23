//! The DLL that Kart Racing Pro loads: it hooks into the game and loads the scripts.

mod acts;
mod anchors;
mod bindings;
mod camera;
mod chat;
mod contacts;
mod controllers;
mod effects;
mod entrants;
pub mod events;
mod flags;
mod fonts;
mod force_feedback;
mod forces;
mod garage;
mod hidden;
pub mod host;
mod input;
mod insets;
mod installed;
mod karts;
mod lamps;
mod looks;
pub mod messages;
mod models;
mod mounts;
mod objects;
mod overlay;
mod paint;
mod particles;
mod parts;
mod permission;
mod pit;
mod places;
mod race;
mod replay;
mod scene;
mod screen;
mod screenshot;
mod session_message;
mod settings;
mod setup;
mod setup_files;
mod sounds;
mod state;
mod swap;
mod time;
mod timing;
mod track_objects;
mod trails;
mod vehicle;
mod view;
mod viewpoint;
mod watch;
mod wave;
mod weather;
mod window;

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char, c_int};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{HDC, WindowFromDC};
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

use game::EngineCall;
use krp_script_hook_host::{ansi, game, protect};
use paint::{Canvas, Painter};

pub use krp_script_hook_host::log;

/// Comes once per frame on every screen, before the screen's own function.
const FRAME: u32 = 868;
/// Draws the world.
const WORLD: u32 = 66;
/// Reads a session message, once for each that comes.
const READ_MESSAGE: u32 = 853;

const NOTICE_TIME: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Hook {
    painter: Painter,
    last_frame: Option<Instant>,
}

/// A message to the player that shows for a while.
struct Notice {
    text: String,
    until: Option<Instant>,
}

thread_local! {
    static HOOK: RefCell<Hook> = RefCell::default();
    /// Whether the engine has just drawn the world, and nothing else since.
    static IS_WORLD_DRAWN: Cell<bool> = const { Cell::new(false) };
    static NOTICE: RefCell<Option<Notice>> = const { RefCell::new(None) };
}

fn on_engine_call(call: &mut EngineCall) -> bool {
    if IS_WORLD_DRAWN.take() {
        protect("drawing in the world", draw_in_world);
    }
    match call.id() {
        FRAME => protect("the frame", frame),
        weather::BAKE => {
            protect("the light of the track", weather::bake);
            call.answer = 0;
            return true;
        }
        READ_MESSAGE => protect("a session message", session_message::receive),
        WORLD => {
            protect("the karts", karts::pose);
            // First, as it looks at what the game itself hides
            protect("objects on karts", objects::follow);
            protect("particles", particles::draw);
            protect("trails", trails::draw);
            protect("hidden parts", hidden::hide);
            protect("the camera", camera::follow);
            protect("second pictures", insets::show);
            IS_WORLD_DRAWN.set(true);
        }
        _ => {}
    }
    insets::change(call.id());
    vehicle::change(call);
    contacts::change(call);
    camera::change(call);
    time::change(call);
    looks::change(call);
    force_feedback::change(call);
    watch::change(call);
    if view::change(call) {
        return true;
    }
    if sounds::change(call) || weather::change(call) || replay::change(call) {
        return true;
    }
    // SAFETY: the call is on its way to the engine.
    unsafe { input::answer(call) }
}

/// The engine is back from drawing the world, and the game hasn't drawn anything over it yet.
fn draw_in_world() {
    if !insets::has_painted() {
        paint_in_world(scene::paint);
    }
    // Or a second picture of the world in the same frame would show it too
    scene::clear();
}

/// The engine has just drawn the world into one viewport of several.
///
/// # Safety
/// The address must be that of a viewport or of a copy of one.
unsafe fn draw_into_view(viewport: usize) {
    // SAFETY: guaranteed by the caller.
    paint_in_world(|canvas| unsafe { scene::paint_into(canvas, viewport) });
}

fn paint_in_world(paint: impl FnOnce(&Canvas)) {
    if !scene::has_items() {
        return;
    }
    if let Some((width, height)) = scene::target_size() {
        HOOK.with_borrow_mut(|hook| {
            // SAFETY: the engine has drawn with the game's context on this thread.
            unsafe { hook.painter.paint_on(width, height, paint) };
        });
    }
}

fn frame() {
    let now = Instant::now();
    let last = HOOK.with_borrow_mut(|hook| hook.last_frame.replace(now));
    let elapsed = (now - last.unwrap_or(now)).as_secs_f32();
    // Nothing was shown since the last frame if the window is minimized
    screen::clear();
    scene::clear();
    force_feedback::frame();
    let are_running = decide_about_scripts();
    messages::frame(are_running);
    for (script, hotkey) in input::frame() {
        host::hotkey(script, hotkey);
    }
    for (script, input) in controllers::frame() {
        host::controller_hotkey(script, &input);
    }
    entrants::tidy();
    events::watch();
    vehicle::frame();
    karts::frame();
    objects::frame();
    lamps::frame();
    let seconds = time::of_world(elapsed);
    particles::frame(seconds);
    trails::frame(seconds);
    effects::frame();
    host::frame(elapsed);
    entrants::frame();
    acts::frame();
    camera::frame(elapsed);
    view::frame();
    looks::frame();
    hidden::frame();
    sounds::frame();
    race::frame(elapsed);
    weather::frame(elapsed);
    // Last, as another screen may have no kart and no weather
    replay::frame();
    pit::frame();
}

/// Before anything else of a frame, so that scripts are gone before the game has a kart for the
/// player. Returns whether they run.
fn decide_about_scripts() -> bool {
    let (are_running, reason) = permission::frame();
    if let Some(reason) = reason {
        notify(reason.to_owned());
    } else if are_running {
        NOTICE.set(None);
    }
    are_running
}

fn notify(text: String) {
    NOTICE.set(Some(Notice { text, until: None }));
}

/// The text of the notice, if it still shows. The time counts from the first picture.
fn notice() -> Option<String> {
    NOTICE.with_borrow_mut(|place| {
        let notice = place.as_mut()?;
        let now = Instant::now();
        if now < *notice.until.get_or_insert(now + NOTICE_TIME) {
            return Some(notice.text.clone());
        }
        *place = None;
        None
    })
}

fn on_swap(dc: HDC) {
    protect("drawing over the picture", || {
        view::end_drawing();
        // SAFETY: the game is about to swap the buffers of its window, on its main thread.
        unsafe {
            let window = WindowFromDC(dc);
            window::hook(window);
            let mut area = RECT::default();
            GetClientRect(window, &mut area);
            screen::set_size(area.right as f32, area.bottom as f32);
            let pointer = input::pointer();
            let notice = notice();
            if screen::has_items() || pointer.is_some() || notice.is_some() {
                HOOK.with_borrow_mut(|hook| {
                    hook.painter.paint(dc, |canvas| {
                        screen::paint(canvas);
                        if let Some(text) = &notice {
                            overlay::notice(canvas, text);
                        }
                        if let Some(place) = pointer {
                            overlay::pointer(canvas, place);
                        }
                    });
                });
                screen::clear();
            }
        }
    });
}

fn on_swap_with_notice(dc: HDC) {
    protect("the notice", || {
        if let Some(text) = notice() {
            HOOK.with_borrow_mut(|hook| {
                // SAFETY: the game is about to swap the buffers of its window.
                unsafe {
                    hook.painter
                        .paint(dc, |canvas| overlay::notice(canvas, &text));
                }
            });
        }
    });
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
        notify(text);
        // SAFETY: the game calls `Startup` on its main thread.
        unsafe { swap::hook(on_swap_with_notice) };
        return Ok(());
    }

    replay::init(user_data_folder);
    trails::init(&folder);

    let game = std::env::current_exe().map_err(|error| error.to_string())?;
    let game_folder = game.parent().unwrap_or(Path::new(""));
    host::init(&game_folder.join("scripts"));
    // SAFETY: the game calls `Startup` on its main thread, and its version is known.
    unsafe {
        game::hook_engine_calls(on_engine_call);
        if !swap::hook(on_swap) {
            log::error(
                "nothing can be drawn over the picture: the game doesn't import SwapBuffers",
            );
        }
    }
    permission::start();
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
        unsafe {
            game::unhook();
            swap::unhook();
        }
    }
    result
}

#[unsafe(no_mangle)]
pub extern "C" fn Shutdown() {
    protect("the shutdown", || {
        view::end_drawing();
        host::stop_all();
        // SAFETY: the game calls `Shutdown` on its main thread.
        unsafe {
            window::unhook();
            game::unhook();
            swap::unhook();
        }
        log::info("closed");
    });
}
