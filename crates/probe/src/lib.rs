//! A test plugin that drives Kart Racing Pro without a player, for runtime checks.
//!
//! It takes commands from `krpprobe\commands.txt` in the user data folder and writes what
//! happens to `krpprobe\log.txt`. `probe.ps1` builds, installs and talks to it. Several games can
//! run at once, each with a folder of its own such as `krpprobe-a`.
//! How it works inside the game: `docs/research/launch.md`.

mod command;
mod game;

use std::arch::naked_asm;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use command::{CONTROLS, Command, TUCK};

/// The folder for this game: named like the parameter file `probe.ps1` starts it with, which is
/// `krpprobe.ini` or `krpprobe-<name>.ini`. Without one on the command line, the player started
/// the game, and the probe stays out.
fn folder_name(mut args: impl Iterator<Item = String>) -> Option<String> {
    args.find_map(|arg| {
        let stem = arg.strip_suffix(".ini")?;
        let name = stem.strip_prefix("krpprobe")?;
        let named = name.strip_prefix('-').is_some_and(|name| {
            !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
        });
        (name.is_empty() || named).then(|| stem.to_owned())
    })
}

const POLL_INTERVAL: Duration = Duration::from_millis(50);

struct Session {
    folder: PathBuf,
    started: Instant,
}

static SESSION: OnceLock<Session> = OnceLock::new();
/// One value per control, as `f64` bits; `NaN` leaves the control to the player.
///
/// Tucking is off from the start: it limits the steering to ±0.1, and an axis of the player's
/// wheel may rest where it counts as tucking.
static OVERRIDES: [AtomicU64; CONTROLS.len()] = {
    let mut overrides = [const { AtomicU64::new(f64::NAN.to_bits()) }; CONTROLS.len()];
    overrides[TUCK] = AtomicU64::new(0);
    overrides
};
/// The material under each wheel, from the last telemetry; `0` for none.
static MATERIALS: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];
static PROBE: Mutex<Probe> = Mutex::new(Probe {
    screen: String::new(),
    watch: Duration::ZERO,
    last_watch: Duration::ZERO,
    last_poll: Duration::ZERO,
});

fn log(line: &str) {
    let Some(session) = SESSION.get() else { return };
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(session.folder.join("log.txt"));
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{:>7} {line}", session.started.elapsed().as_millis());
    }
}

/// # Safety
/// Must run on the main thread of the hooked game.
unsafe fn log_state() {
    // SAFETY: guaranteed by the caller.
    let kart = unsafe { game::kart() };
    let materials = MATERIALS.each_ref().map(|material| material.load(Relaxed));
    log(&format!("STATE {kart} materials={materials:?}"));
}

struct Probe {
    screen: String,
    watch: Duration,
    last_watch: Duration,
    last_poll: Duration,
}

impl Probe {
    /// # Safety
    /// Must run on the main thread of the hooked game, with no screen function on the stack.
    unsafe fn frame(&mut self) {
        let Some(session) = SESSION.get() else { return };
        let now = session.started.elapsed();
        // SAFETY: on the main thread, by the caller's guarantee.
        let screen = unsafe { game::screen() };
        if screen != self.screen {
            log(&format!("SCREEN {screen}"));
            self.screen = screen;
        }
        if !self.watch.is_zero() && now - self.last_watch >= self.watch {
            self.last_watch = now;
            // SAFETY: as above.
            unsafe { log_state() };
        }
        if now - self.last_poll < POLL_INTERVAL {
            return;
        }
        self.last_poll = now;
        let path = session.folder.join("commands.txt");
        let Ok(commands) = fs::read_to_string(&path) else {
            return;
        };
        if fs::remove_file(&path).is_err() {
            return;
        }
        for line in commands.lines().filter(|line| !line.trim().is_empty()) {
            // SAFETY: as above.
            let done = unsafe { self.run(line) };
            log(&format!("{} {line}", if done { "OK" } else { "REFUSED" }));
        }
        log("DONE");
    }

    /// Runs one command; `false` if it is malformed or does not fit the current screen.
    ///
    /// # Safety
    /// As for [`Probe::frame`].
    unsafe fn run(&mut self, line: &str) -> bool {
        // An earlier command of the same batch may have switched the screen.
        // SAFETY: on the main thread, by the caller's guarantee.
        let screen = unsafe { game::screen() };
        let in_pit = screen == "pit/time_trial";
        // SAFETY: as above; the screen each function needs is checked by its guard.
        unsafe {
            match Command::parse(line) {
                Some(Command::Start) if in_pit => game::start(),
                Some(Command::ToPit) if screen == "mtrack" => game::to_pit(),
                Some(Command::Leave) if in_pit => game::leave(),
                Some(Command::Quit) => game::quit(),
                Some(Command::Shot(folder)) => match CString::new(folder) {
                    Ok(folder) => game::screenshot(&folder),
                    Err(_) => return false,
                },
                Some(Command::State) => log_state(),
                Some(Command::Watch(ms)) => self.watch = Duration::from_millis(ms),
                Some(Command::Control(index, value)) => {
                    OVERRIDES[index].store(value.unwrap_or(f64::NAN).to_bits(), Relaxed);
                }
                _ => return false,
            }
        }
        true
    }
}

/// The registers that can hold the engine dispatcher's first four arguments, as the trampoline
/// lays them out on the stack.
#[repr(C)]
struct Registers {
    xmm: [[u64; 2]; 4],
    padding: u64,
    rcx: u64,
    rdx: u64,
    r8: u64,
    r9: u64,
}

/// Stands in for the engine dispatcher: shows the arguments to [`on_engine_call`], then jumps to
/// the original with registers and stack as they came, so variable arguments pass through.
#[unsafe(naked)]
unsafe extern "C" fn trampoline() {
    naked_asm!(
        "push r9",
        "push r8",
        "push rdx",
        "push rcx",
        "sub rsp, 0x68",
        "movups [rsp + 0x20], xmm0",
        "movups [rsp + 0x30], xmm1",
        "movups [rsp + 0x40], xmm2",
        "movups [rsp + 0x50], xmm3",
        "lea rcx, [rsp + 0x20]",
        "call {on_engine_call}",
        "movups xmm0, [rsp + 0x20]",
        "movups xmm1, [rsp + 0x30]",
        "movups xmm2, [rsp + 0x40]",
        "movups xmm3, [rsp + 0x50]",
        "add rsp, 0x68",
        "pop rcx",
        "pop rdx",
        "pop r8",
        "pop r9",
        "jmp qword ptr [rip + {original}]",
        on_engine_call = sym on_engine_call,
        original = sym game::ORIGINAL,
    )
}

/// # Safety
/// Only the trampoline may call this, with the registers it saved.
unsafe extern "C" fn on_engine_call(registers: *mut Registers) {
    // SAFETY: the trampoline passes its own stack frame.
    let registers = unsafe { &mut *registers };
    match registers.rcx as u32 {
        id @ 494..=498 => {
            let value = OVERRIDES[id as usize - 494].load(Relaxed);
            if !f64::from_bits(value).is_nan() {
                // A variadic `double` comes in both registers
                registers.r8 = value;
                registers.xmm[2][0] = value;
            }
        }
        508 => {
            let value = f64::from_bits(OVERRIDES[TUCK].load(Relaxed));
            if !value.is_nan() {
                registers.r8 = u64::from(value != 0.0);
            }
        }
        // Once per frame, before the current screen's frame function. The lock is taken if a
        // command led here, since the game's functions make engine calls of their own.
        868 => {
            if let Ok(mut probe) = PROBE.try_lock() {
                // SAFETY: the game makes engine calls on its main thread only, and 868 outside
                // any screen function.
                unsafe { probe.frame() };
            }
        }
        _ => {}
    }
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
    const NO_ERROR: c_int = 0;

    let Some(folder) = folder_name(std::env::args()) else {
        return UNLOAD;
    };
    // SAFETY: the game passes a C string.
    let user_data_folder = unsafe { CStr::from_ptr(user_data_folder) };
    let Ok(user_data_folder) = user_data_folder.to_str() else {
        return UNLOAD;
    };
    SESSION.get_or_init(|| Session {
        folder: PathBuf::from(user_data_folder).join(folder),
        started: Instant::now(),
    });
    // SAFETY: the game calls `Startup` on its main thread.
    match unsafe { game::hook(trampoline as *const () as usize) } {
        Ok(()) => {
            log("STARTUP");
            NO_ERROR
        }
        Err(found) => {
            log(&format!(
                "UNKNOWN GAME VERSION: engine dispatcher at {found:#x}"
            ));
            UNLOAD
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Shutdown() {
    // SAFETY: the game calls `Shutdown` on its main thread.
    unsafe { game::unhook() };
    log("SHUTDOWN");
}

macro_rules! log_callbacks {
    ($($name:ident)*) => {
        $(
            #[unsafe(no_mangle)]
            pub extern "C" fn $name(_data: *const c_void, _size: c_int) {
                log(concat!("CALLBACK ", stringify!($name)));
            }
        )*
    };
}

log_callbacks!(EventInit EventDeinit RunInit RunDeinit RunStart RunStop RunLap RunSplit);

/// # Safety
/// The game calls this with its telemetry data.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RunTelemetry(
    data: *const c_void,
    size: c_int,
    _time: f32,
    _position: f32,
) {
    const MATERIALS_OFFSET: usize = 0x9C;
    if data.is_null() || size < 0xAC {
        return;
    }
    // SAFETY: the four values end at 0xAC, which `size` covers.
    let materials = unsafe {
        data.byte_add(MATERIALS_OFFSET)
            .cast::<[i32; 4]>()
            .read_unaligned()
    };
    for (slot, material) in MATERIALS.iter().zip(materials) {
        slot.store(material, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::folder_name;

    fn folder(args: &[&str]) -> Option<String> {
        folder_name(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn each_game_has_its_own_folder() {
        assert_eq!(
            folder(&["kart.exe", "-set", "params", "krpprobe.ini"]).as_deref(),
            Some("krpprobe")
        );
        assert_eq!(
            folder(&["kart.exe", "-set", "params", "krpprobe-a2.ini"]).as_deref(),
            Some("krpprobe-a2")
        );
    }

    #[test]
    fn the_players_own_game_has_none() {
        assert_eq!(folder(&["kart.exe"]), None);
        for file in [
            "testing.ini",
            "krpprobe-.ini",
            r"krpprobe-..\x.ini",
            "krpprobe",
        ] {
            assert_eq!(
                folder(&["kart.exe", "-set", "params", file]),
                None,
                "{file}"
            );
        }
    }
}
