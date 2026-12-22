//! A test plugin that drives Kart Racing Pro without a player, for runtime checks.
//!
//! It takes commands from `krpprobe\commands.txt` in the user data folder and writes what
//! happens to `krpprobe\log.txt`. `probe.ps1` builds, installs and talks to it. Several games can
//! run at once, each with a folder of its own such as `krpprobe-a`.
//! How it works inside the game: `docs/research/launch.md`.

mod command;
mod game;
mod memory;

use std::arch::naked_asm;
use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use command::{Argument, CONTROLS, Command, TUCK};
use memory::Type;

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
    samples: vec![],
    queue: VecDeque::new(),
    busy: false,
    resume: Duration::ZERO,
    holds: vec![],
});
/// Set while a command from `after` runs again, which would fill the log every frame.
static QUIET: AtomicBool = AtomicBool::new(false);
/// Arguments to replace, by engine call and position; see [`Command::Set`].
static SETS: Mutex<Vec<(usize, usize, u64)>> = Mutex::new(vec![]);
static ANY_SETS: AtomicBool = AtomicBool::new(false);
struct After {
    id: usize,
    command: String,
    ran: bool,
    due: bool,
}
static AFTERS: Mutex<Vec<After>> = Mutex::new(vec![]);
static ANY_AFTERS: AtomicBool = AtomicBool::new(false);
const ENGINE_CALLS: usize = 953;
/// How often each engine call came since `counts` last logged them.
static COUNTS: [AtomicU32; ENGINE_CALLS] = [const { AtomicU32::new(0) }; ENGINE_CALLS];
/// How many more calls of each engine call to log.
static TRACES: [AtomicU32; ENGINE_CALLS] = [const { AtomicU32::new(0) }; ENGINE_CALLS];
/// The plugin callback whose data to log; see [`Command::Callbacks`].
static CALLBACKS: Mutex<String> = Mutex::new(String::new());
static LOG_CALLBACKS: AtomicBool = AtomicBool::new(false);

fn log(line: &str) {
    if QUIET.load(Relaxed) {
        return;
    }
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

struct Sample {
    interval: Duration,
    last: Duration,
    address: String,
    kind: Type,
    count: usize,
}

/// # Safety
/// Must run on the main thread of the hooked game.
unsafe fn address(expression: &str) -> Option<usize> {
    // SAFETY: guaranteed by the caller.
    memory::address(expression, &unsafe { game::origins() })
}

/// # Safety
/// Must run on the main thread of the hooked game.
unsafe fn log_values(expression: &str, kind: Type, count: usize) -> bool {
    // SAFETY: guaranteed by the caller.
    let values = unsafe { address(expression) }.and_then(|address| kind.peek(address, count));
    if let Some(values) = &values {
        log(&format!("VALUE {expression} = {values}"));
    }
    values.is_some()
}

/// Calls a function, after the raw arguments in `first`, and logs what came back.
///
/// # Safety
/// As for [`game::call`].
unsafe fn call(function: usize, first: &[u64], arguments: &[Argument]) -> bool {
    if first.len() + arguments.len() > game::MAX_ARGUMENTS {
        return false;
    }
    // Aligned for any field, and alive until the results are logged
    let mut buffers: Vec<(usize, Vec<u128>)> = vec![];
    let mut raw = first.to_vec();
    for argument in arguments {
        raw.push(match argument {
            Argument::Value(value) => *value,
            Argument::Address(expression) => {
                // SAFETY: on the main thread, by the caller's guarantee.
                let Some(address) = (unsafe { address(expression) }) else {
                    return false;
                };
                address as u64
            }
            Argument::Read(expression) => {
                // SAFETY: as above.
                let value = unsafe { address(expression) }
                    .and_then(|address| memory::read(address, 4)?.try_into().ok())
                    .map(i32::from_le_bytes);
                let Some(value) = value else { return false };
                value as u64
            }
            Argument::Floats(floats) => {
                let mut buffer = vec![0_u128; floats.len().div_ceil(4)];
                // SAFETY: the buffer has room for all floats.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        floats.as_ptr(),
                        buffer.as_mut_ptr().cast(),
                        floats.len(),
                    );
                }
                let pointer = buffer.as_mut_ptr() as u64;
                buffers.push((0, buffer));
                pointer
            }
            Argument::Text(text) => {
                let mut buffer = vec![0_u128; text.len() / 16 + 1];
                // SAFETY: the buffer is longer than the text, which leaves the final zero.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        text.as_ptr(),
                        buffer.as_mut_ptr().cast(),
                        text.len(),
                    );
                }
                let pointer = buffer.as_mut_ptr() as u64;
                buffers.push((0, buffer));
                pointer
            }
            Argument::Out(size) => {
                let mut buffer = vec![0_u128; size.div_ceil(16)];
                let pointer = buffer.as_mut_ptr() as u64;
                buffers.push((*size, buffer));
                pointer
            }
        });
    }
    // SAFETY: guaranteed by the caller.
    let result = unsafe { game::call(function, &raw) };
    log(&format!("RESULT {result:#x} ({})", result as i32));
    for (size, buffer) in buffers.iter().filter(|(size, _)| *size != 0) {
        // SAFETY: the buffer holds at least `size` bytes.
        let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast(), *size) };
        log(&format!("OUT {}", memory::hex(bytes)));
    }
    true
}

struct Probe {
    /// The commands of the last batch that are still to run
    queue: VecDeque<String>,
    /// Until the last batch is done, so that a `wait` at its end counts too
    busy: bool,
    resume: Duration,
    holds: Vec<(String, Vec<u8>)>,
    samples: Vec<Sample>,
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
        for sample in &mut self.samples {
            if now - sample.last >= sample.interval {
                sample.last = now;
                // SAFETY: as above.
                unsafe { log_values(&sample.address, sample.kind, sample.count) };
            }
        }
        for (expression, bytes) in &self.holds {
            // SAFETY: as above.
            if let Some(address) = unsafe { address(expression) } {
                // SAFETY: whoever sent the command answers for the value.
                unsafe { memory::write(address, bytes) };
            }
        }
        if self.busy {
            // SAFETY: as above.
            unsafe { self.run_queue(now) };
            return;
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
        let lines = commands.lines().filter(|line| !line.trim().is_empty());
        self.busy = true;
        self.queue.extend(lines.map(str::to_owned));
        // SAFETY: as above.
        unsafe { self.run_queue(now) };
    }

    /// Runs the waiting commands up to the next `wait`.
    ///
    /// # Safety
    /// As for [`Probe::frame`].
    unsafe fn run_queue(&mut self, now: Duration) {
        if now < self.resume {
            return;
        }
        while let Some(line) = self.queue.pop_front() {
            if let Some(Command::Wait(ms)) = Command::parse(&line) {
                self.resume = now + Duration::from_millis(ms);
                return;
            }
            if line.starts_with("engine") || line.starts_with("call ") {
                // The last line in the log if the call crashes the game
                log(&format!("RUN {line}"));
            }
            // SAFETY: guaranteed by the caller.
            let done = unsafe { self.run(&line) };
            log(&format!("{} {line}", if done { "OK" } else { "REFUSED" }));
        }
        self.busy = false;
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
                    Ok(folder) => return game::screenshot(&folder),
                    Err(_) => return false,
                },
                Some(Command::Picture(file)) => {
                    let Some(session) = SESSION.get() else {
                        return false;
                    };
                    return game::picture()
                        .is_some_and(|bmp| fs::write(session.folder.join(file), bmp).is_ok());
                }
                Some(Command::Key(code)) => return game::press_key(code),
                Some(Command::Type(text)) => return game::type_text(&text),
                Some(Command::State) => log_state(),
                Some(Command::Watch(ms)) => self.watch = Duration::from_millis(ms),
                Some(Command::Control(index, value)) => {
                    OVERRIDES[index].store(value.unwrap_or(f64::NAN).to_bits(), Relaxed);
                }
                Some(Command::Peek(expression, kind, count)) => {
                    return log_values(&expression, kind, count);
                }
                Some(Command::Poke(expression, bytes)) => {
                    return address(&expression)
                        .is_some_and(|address| memory::write(address, &bytes));
                }
                Some(Command::Dump(expression, size, file)) => {
                    let bytes =
                        address(&expression).and_then(|address| memory::read(address, size));
                    let folder = SESSION.get().map(|session| &session.folder);
                    let (Some(bytes), Some(folder)) = (bytes, folder) else {
                        return false;
                    };
                    return fs::write(folder.join(file), bytes).is_ok();
                }
                Some(Command::Sample(None)) => self.samples.clear(),
                Some(Command::Sample(Some((ms, address, kind, count)))) => {
                    self.samples.push(Sample {
                        interval: Duration::from_millis(ms),
                        last: Duration::ZERO,
                        address,
                        kind,
                        count,
                    });
                }
                Some(Command::Engine(id, arguments)) => {
                    return call(game::ORIGINAL.load(Relaxed), &[id as u64], &arguments);
                }
                Some(Command::Call(expression, arguments)) => {
                    return address(&expression)
                        .is_some_and(|function| call(function, &[], &arguments));
                }
                Some(Command::Trace(id, count)) if id < ENGINE_CALLS => {
                    TRACES[id].store(count, Relaxed);
                }
                Some(Command::Counts) => {
                    let counts: Vec<_> = COUNTS
                        .iter()
                        .enumerate()
                        .map(|(id, count)| (id, count.swap(0, Relaxed)))
                        .filter(|(_, count)| *count != 0)
                        .map(|(id, count)| format!("{id}:{count}"))
                        .collect();
                    log(&format!("COUNTS {}", counts.join(" ")));
                }
                Some(Command::Hold(None)) => self.holds.clear(),
                Some(Command::Hold(Some(hold))) => self.holds.push(hold),
                Some(Command::Set(set)) => {
                    let Ok(mut sets) = SETS.lock() else {
                        return false;
                    };
                    match set {
                        None => sets.clear(),
                        Some((id, number @ 1..=9, argument)) => {
                            let value = match argument {
                                Argument::Value(value) => value,
                                Argument::Address(expression) => match address(&expression) {
                                    Some(address) => address as u64,
                                    None => return false,
                                },
                                _ => return false,
                            };
                            sets.retain(|(i, n, _)| (*i, *n) != (id, number));
                            sets.push((id, number, value));
                        }
                        Some(_) => return false,
                    }
                    ANY_SETS.store(!sets.is_empty(), Relaxed);
                }
                Some(Command::After(after)) => {
                    let Ok(mut afters) = AFTERS.lock() else {
                        return false;
                    };
                    match after {
                        None => afters.clear(),
                        Some((id, command)) => afters.push(After {
                            id,
                            command,
                            ran: false,
                            due: false,
                        }),
                    }
                    ANY_AFTERS.store(!afters.is_empty(), Relaxed);
                }
                Some(Command::Callbacks(name)) => {
                    let Ok(mut callbacks) = CALLBACKS.lock() else {
                        return false;
                    };
                    LOG_CALLBACKS.store(name != "off", Relaxed);
                    *callbacks = name;
                }
                _ => return false,
            }
        }
        true
    }
}

/// The registers that can hold the engine dispatcher's first four arguments, as the trampoline
/// lays them out on the stack, and what the caller left above them.
#[repr(C)]
struct Registers {
    xmm: [[u64; 2]; 4],
    padding: u64,
    rcx: u64,
    rdx: u64,
    r8: u64,
    r9: u64,
    return_address: u64,
    shadow_space: [u64; 4],
    stack: [u64; 6],
}

impl Registers {
    /// Replaces an argument, counted from 1 after the id. A variadic `double` comes in both
    /// kinds of register.
    fn set(&mut self, number: usize, value: u64) {
        match number {
            1 => self.rdx = value,
            2 => self.r8 = value,
            3 => self.r9 = value,
            _ => self.stack[number - 4] = value,
        }
        if number <= 3 {
            self.xmm[number][0] = value;
        }
    }

    /// The arguments after the id, each as the bits it came in. A `float` arrives as a `double`,
    /// so both readings are logged. Those beyond the call's own arguments are leftovers.
    fn log(&self) {
        let arguments: Vec<_> = [self.rdx, self.r8, self.r9]
            .iter()
            .chain(&self.stack)
            .map(|bits| match memory::text(*bits as usize) {
                Some(text) => format!("{bits:#x}={text:?}"),
                None => match f64::from_bits(*bits) {
                    value if (1e-6..1e9).contains(&value.abs()) => format!("{bits:#x}={value}"),
                    _ => format!("{bits:#x}"),
                },
            })
            .collect();
        log(&format!(
            "ENGINE {} from {:#x}: {}",
            self.rcx as u32,
            self.return_address,
            arguments.join(" ")
        ));
    }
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

/// Runs the commands that wait for the engine call before this one, and notes those that wait for
/// this one.
///
/// # Safety
/// Must run on the main thread of the hooked game.
unsafe fn run_afters(id: usize) {
    // Both are taken while a command runs, whose own calls into the game may lead here again
    let (Ok(mut afters), Ok(mut probe)) = (AFTERS.try_lock(), PROBE.try_lock()) else {
        return;
    };
    for after in afters.iter_mut() {
        if std::mem::take(&mut after.due) {
            QUIET.store(after.ran, Relaxed);
            // SAFETY: guaranteed by the caller.
            let done = unsafe { probe.run(&after.command) };
            if !after.ran {
                let result = if done { "OK" } else { "REFUSED" };
                log(&format!("{result} after {} {}", after.id, after.command));
            }
            QUIET.store(false, Relaxed);
            after.ran = true;
        }
        after.due = after.id == id;
    }
}

/// # Safety
/// Only the trampoline may call this, with the registers it saved.
unsafe extern "C" fn on_engine_call(registers: *mut Registers) {
    // SAFETY: the trampoline passes its own stack frame.
    let registers = unsafe { &mut *registers };
    let id = registers.rcx as u32 as usize;
    if ANY_AFTERS.load(Relaxed) {
        // SAFETY: the game makes engine calls on its main thread only.
        unsafe { run_afters(id) };
    }
    if id < ENGINE_CALLS {
        COUNTS[id].fetch_add(1, Relaxed);
        let left = TRACES[id].load(Relaxed);
        if left != 0 {
            TRACES[id].store(left - 1, Relaxed);
            registers.log();
        }
    }
    if ANY_SETS.load(Relaxed)
        && let Ok(sets) = SETS.try_lock()
    {
        for (_, number, value) in sets.iter().filter(|(set, ..)| *set == id) {
            registers.set(*number, *value);
        }
    }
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
            log(&format!("UNKNOWN GAME VERSION: time stamp {found:#x}"));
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

/// Sent every frame or more, so `callbacks all` leaves them out.
const FREQUENT: [&str; 4] = [
    "RaceClassification",
    "RunTelemetry",
    "RaceTrackPosition",
    "RaceVehicleData",
];

/// Logs a callback's data if `callbacks` asked for it.
///
/// # Safety
/// Each pointer must be null or lead to as many bytes as given.
unsafe fn log_data(name: &str, parts: &[(*const c_void, usize)]) {
    if !LOG_CALLBACKS.load(Relaxed) {
        return;
    }
    let wanted = CALLBACKS.lock().is_ok_and(|callbacks| {
        *callbacks == name || (*callbacks == "all" && !FREQUENT.contains(&name))
    });
    if !wanted {
        return;
    }
    let parts: Vec<_> = parts
        .iter()
        .filter(|(data, _)| !data.is_null())
        // SAFETY: guaranteed by the caller.
        .map(|(data, size)| unsafe { std::slice::from_raw_parts(data.cast(), *size) })
        .map(memory::hex)
        .collect();
    log(&format!("DATA {name} {}", parts.join(" | ")));
}

macro_rules! data_callbacks {
    ($($name:ident)*) => {
        $(
            /// # Safety
            /// The game calls this with its data.
            #[unsafe(no_mangle)]
            pub unsafe extern "C" fn $name(data: *const c_void, size: c_int) {
                if !FREQUENT.contains(&stringify!($name)) {
                    log(concat!("CALLBACK ", stringify!($name)));
                }
                // SAFETY: the game passes `size` bytes.
                unsafe { log_data(stringify!($name), &[(data, size as usize)]) };
            }
        )*
    };
}

macro_rules! plain_callbacks {
    ($($name:ident)*) => {
        $(
            #[unsafe(no_mangle)]
            pub extern "C" fn $name() {
                log(concat!("CALLBACK ", stringify!($name)));
            }
        )*
    };
}

data_callbacks!(
    EventInit RunInit RunLap RunSplit RaceEvent RaceAddEntry RaceRemoveEntry RaceSession
    RaceSessionState RaceLap RaceSplit RaceSpeed RaceCommunication RaceVehicleData
);
plain_callbacks!(EventDeinit RunDeinit RunStart RunStop RaceDeinit);

/// # Safety
/// The game calls this with its data.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RaceClassification(
    data: *const c_void,
    size: c_int,
    entries: *const c_void,
    entry_size: c_int,
) {
    const COUNT_OFFSET: usize = 0x10;
    if data.is_null() || (size as usize) < COUNT_OFFSET + 4 {
        return;
    }
    // SAFETY: the count lies inside the `size` bytes, and that many entries follow.
    unsafe {
        let count = data.byte_add(COUNT_OFFSET).cast::<i32>().read_unaligned();
        let entries = (entries, count.max(0) as usize * entry_size as usize);
        log_data("RaceClassification", &[(data, size as usize), entries]);
    }
}

/// # Safety
/// The game calls this with its data.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RaceTrackPosition(
    count: c_int,
    entries: *const c_void,
    entry_size: c_int,
) {
    let size = count.max(0) as usize * entry_size as usize;
    // SAFETY: the game passes `count` entries.
    unsafe { log_data("RaceTrackPosition", &[(entries, size)]) };
}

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
    // SAFETY: the game passes `size` bytes.
    unsafe { log_data("RunTelemetry", &[(data, size as usize)]) };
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
