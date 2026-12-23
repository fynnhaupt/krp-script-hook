//! The speed of time, and the pause. Both only while the player is alone.
//!
//! Server and client run in one function, once per frame. Nothing but its start can be changed to
//! scale the time of both, so this is the one place where the hook changes the game's code, and
//! only while a script holds the time. Details: `docs/research/live-conditions.md`.

use std::cell::Cell;
use std::ffi::{c_int, c_void};

use krp_script_hook_sdk::abi::ScriptId;
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use crate::game::{self, EngineCall};
use crate::vehicle::{self, Refusal};
use crate::{replay, state};

const TICK: usize = 0x2FB2B0;
/// `mov rax, address` and `jmp rax`. The function's first call comes after them, so when a script
/// changes the time from within it, it still returns into its own code.
const PATCH_SIZE: usize = 12;
/// How the function begins.
const ORIGINAL: [u8; PATCH_SIZE] = [
    0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x83, 0x3D, 0x1F, 0x89, 0x36, 0x00,
];
/// What the function calls: network, server list and master server, then server and client.
const REAL_TIME: [usize; 3] = [0x2E6490, 0x2FDBC0, 0x2FC6E0];
const SCALED_TIME: [usize; 2] = [0x30C700, 0x302450];

const PAUSE: c_int = 834;

#[derive(Clone, Copy)]
struct Time {
    script: ScriptId,
    speed: f32,
}

thread_local! {
    static TIME: Cell<Option<Time>> = const { Cell::new(None) };
    /// Parts of a millisecond that are still to come.
    static REST: Cell<f64> = const { Cell::new(0.0) };
    static PAUSED_BY: Cell<Option<ScriptId>> = const { Cell::new(None) };
    /// The game's own wish: its pause menu is open.
    static GAME_PAUSES: Cell<bool> = const { Cell::new(false) };
}

/// Whole milliseconds at another speed, and what remains.
fn scale(milliseconds: u32, speed: f32, rest: f64) -> (u32, f64) {
    let sum = f64::from(milliseconds) * f64::from(speed) + rest;
    (sum as u32, sum.fract())
}

/// How fast time goes, `1` being the game's own.
pub fn speed() -> f32 {
    TIME.get().map_or(1.0, |time| time.speed)
}

/// How much further the world is after so many seconds.
pub fn of_world(elapsed: f32) -> f32 {
    let speed = if let Some(replay) = replay::replay() {
        // What scripts move, such as particles, can't go backwards
        replay.speed.max(0.0)
    } else if state::is_paused() {
        0.0
    } else {
        speed()
    };
    elapsed * speed
}

unsafe extern "C" fn tick(milliseconds: u32) -> i64 {
    if state::is_paused() {
        return 0;
    }
    let (scaled, rest) = scale(milliseconds, speed(), REST.get());
    REST.set(rest);
    let run = |function: usize, milliseconds: u32| {
        // SAFETY: the game's function that this one stands in for calls these in the same way.
        unsafe {
            let function: unsafe extern "C" fn(u32) -> i64 =
                std::mem::transmute(game::base() + function);
            function(milliseconds);
        }
    };
    for function in REAL_TIME {
        run(function, milliseconds);
    }
    for function in SCALED_TIME {
        run(function, scaled);
    }
    0
}

/// Writes the start of the game's function if it is what it should be.
fn write_code(expected: &[u8; PATCH_SIZE], new: &[u8; PATCH_SIZE]) -> bool {
    // SAFETY: only for a known game, which has the function there. The game's main thread, on
    // which this runs, is the only one that calls it.
    unsafe {
        let place = (game::base() + TICK) as *mut [u8; PATCH_SIZE];
        if place.read_unaligned() != *expected {
            return false;
        }
        let mut protection = 0;
        if VirtualProtect(
            place as *const c_void,
            PATCH_SIZE,
            PAGE_EXECUTE_READWRITE,
            &mut protection,
        ) == 0
        {
            return false;
        }
        place.write_unaligned(*new);
        VirtualProtect(
            place as *const c_void,
            PATCH_SIZE,
            protection,
            &mut protection,
        );
        FlushInstructionCache(GetCurrentProcess(), place as *const c_void, PATCH_SIZE);
    }
    true
}

fn patch() -> [u8; PATCH_SIZE] {
    let mut code = [0x48, 0xB8, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xE0];
    code[2..10].copy_from_slice(&(tick as *const () as usize).to_le_bytes());
    code
}

fn check_alone() -> Result<(), Refusal> {
    if state::is_alone() {
        Ok(())
    } else {
        Err("works only in a session alone".into())
    }
}

pub fn hold(script: ScriptId, speed: f32) -> Result<(), Refusal> {
    vehicle::check_range(speed, 0.0..=2.0)?;
    check_alone()?;
    match TIME.get() {
        Some(time) if time.script != script => return Err(Refusal::Taken(time.script)),
        Some(_) => {}
        None => {
            if !write_code(&ORIGINAL, &patch()) {
                return Err("another plugin has changed the game's time".into());
            }
            REST.set(0.0);
        }
    }
    TIME.set(Some(Time { script, speed }));
    Ok(())
}

pub fn release(script: ScriptId) {
    if TIME.get().is_some_and(|time| time.script == script) {
        end();
    }
}

fn end() {
    if TIME.take().is_some() {
        write_code(&patch(), &ORIGINAL);
    }
}

/// Follows the game's own pause, and keeps it from ending a script's.
pub fn change(call: &mut EngineCall) {
    if call.id() as c_int == PAUSE {
        GAME_PAUSES.set(call.argument(0) as c_int != 0);
        if PAUSED_BY.get().is_some() {
            call.set_int(0, 1);
        }
    }
}

fn pause(on: bool) {
    // SAFETY: the engine call takes a number, and does nothing if the player isn't alone.
    unsafe { game::engine()(PAUSE, c_int::from(on)) };
}

/// Pauses as the game does when it opens its pause menu, with which the player goes on.
pub fn pause_for_game() {
    GAME_PAUSES.set(true);
    pause(true);
}

pub fn hold_pause(script: ScriptId) -> Result<(), Refusal> {
    check_alone()?;
    // Client and server stand still in a pause, and could never finish
    if state::screen().contains("connection") {
        return Err("the session is still loading".into());
    }
    if let Some(owner) = PAUSED_BY.get().filter(|owner| *owner != script) {
        return Err(Refusal::Taken(owner));
    }
    PAUSED_BY.set(Some(script));
    pause(true);
    Ok(())
}

pub fn release_pause(script: ScriptId) {
    if PAUSED_BY.get() == Some(script) {
        end_pause();
    }
}

fn end_pause() {
    if PAUSED_BY.take().is_some() && !GAME_PAUSES.get() {
        pause(false);
    }
}

/// The event closes.
pub fn close() {
    end();
    end_pause();
    GAME_PAUSES.set(false);
}

pub fn remove(script: ScriptId) {
    release(script);
    release_pause(script);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_time_loses_nothing() {
        let run = |speed| {
            let (mut sum, mut rest) = (0, 0.0);
            for _ in 0..1000 {
                let (part, left) = scale(7, speed, rest);
                sum += part;
                rest = left;
            }
            sum
        };
        assert_eq!([0.0, 0.5, 1.0, 2.0].map(run), [0, 3500, 7000, 14000]);
        assert!((run(0.1) as i32 - 700).abs() <= 1);
    }

    #[test]
    fn only_a_session_alone_has_its_time_changed() {
        assert!(hold(1, 0.5).is_err() && hold_pause(1).is_err());
        close();
    }
}
