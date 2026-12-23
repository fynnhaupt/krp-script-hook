//! Pushes karts for the scripts, in every step of the physics.
//!
//! A force counts for one step of 2 ms, and several steps run in a frame, so the hook leads the
//! engine's function for a step to its own as soon as a script holds a force. How it was tried:
//! `docs/research/physics.md`.

use std::cell::RefCell;
use std::ffi::c_int;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use krp_script_hook_host::protect;
use krp_script_hook_sdk::Vec3;
use krp_script_hook_sdk::abi::ScriptId;

use crate::game;
use crate::vehicle::{self, Refusal, Vehicle};

/// One step of a world: `(world, seconds)`.
const STEP: usize = 0x1E8530;
/// How it begins, in whole instructions that work anywhere.
const START: [u8; 16] = [
    0x40, 0x55, 0x48, 0x83, 0xEC, 0x50, 0xFF, 0xC9, 0x0F, 0x29, 0x74, 0x24, 0x30, 0x0F, 0x28, 0xF1,
];
/// The world of the player's kart.
const WORLD: c_int = 1;

// In a body, all added up until the next step
const FORCE: usize = 0x130;
const TORQUE: usize = 0x140;

/// About twelve times the weight of a kart with its driver.
const MOST_FORCE: f32 = 20_000.0;
const MOST_TORQUE: f32 = 5_000.0;

type Step = unsafe extern "C" fn(c_int, f32) -> i64;

/// What a script holds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Push {
    script: ScriptId,
    kart: i32,
    /// In newtons along the axes of the world
    force: Vec3,
    /// In newton metres about the kart's axes
    torque: Vec3,
}

/// The engine's function, once the hook has led it to its own.
static STEP_BEFORE: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static PUSHES: RefCell<Vec<Push>> = const { RefCell::new(vec![]) };
}

fn hook() -> Result<(), Refusal> {
    if STEP_BEFORE.load(Relaxed) != 0 {
        return Ok(());
    }
    // SAFETY: the callers have found a kart, so this is a known game on its main thread. `step`
    // fits the function, and scripts never run in the middle of one.
    let before = unsafe { game::detour(game::base() + STEP, &START, step as *const () as usize) }
        .map_err(|error| {
        Refusal::Failed(format!("the game's physics can't be hooked: {error}"))
    })?;
    STEP_BEFORE.store(before, Relaxed);
    Ok(())
}

unsafe extern "C" fn step(world: c_int, seconds: f32) -> i64 {
    if world == WORLD {
        protect("the forces", push_all);
    }
    // SAFETY: nothing can call this before `hook` has stored the original, as it runs on the same
    // thread.
    unsafe {
        let before: Step = std::mem::transmute(STEP_BEFORE.load(Relaxed));
        before(world, seconds)
    }
}

fn push_all() {
    PUSHES.with_borrow(|pushes| {
        for push in pushes {
            // The engine doesn't move other karts, and would keep the force for later
            if let Ok(vehicle) = vehicle::on_track(push.kart) {
                // The game holds a frozen kart with a spring, which a force would stretch
                if vehicle.read::<i32>(vehicle::IS_FROZEN) != 0 {
                    continue;
                }
                apply(vehicle, push.force, push.torque);
            }
        }
    });
}

/// Whether a push would make something faster that is already as fast as the simulation can take.
fn is_too_fast(speed: Vec3, push: Vec3, most: f32) -> bool {
    vehicle::dot(speed, speed) > most * most && vehicle::dot(speed, push) > 0.0
}

/// Every part gets its share, so that a force neither turns nor bends the kart.
fn apply(vehicle: Vehicle, force: Vec3, torque: Vec3) {
    let parts: Vec<(usize, f32)> = vehicle::bodies(vehicle)
        .map(|body| (body, vehicle::mass(body)))
        .collect();
    if force != Vec3::default()
        && !is_too_fast(vehicle::velocity(vehicle), force, vehicle::TOP_SPEED)
    {
        add(&parts, FORCE, force);
    }
    let pose = vehicle::pose(vehicle);
    let torque = pose.point(torque) - pose.position;
    if torque != Vec3::default() && !is_too_fast(vehicle::spin(vehicle), torque, vehicle::TOP_SPIN)
    {
        // The driver sits loosely and is taken along
        add(&parts[..parts.len().min(3)], TORQUE, torque);
    }
}

fn add(parts: &[(usize, f32)], offset: usize, sum: Vec3) {
    let mass: f32 = parts.iter().map(|(_, mass)| mass).sum();
    if mass <= 0.0 {
        return;
    }
    for (body, own) in parts {
        // SAFETY: the bodies live as long as their vehicle, which exists.
        unsafe { vehicle::add(body + offset, sum * (own / mass)) };
    }
}

/// Changes what a script holds of a kart, and forgets it if nothing is left.
fn set(script: ScriptId, kart: i32, change: impl FnOnce(&mut Push)) {
    PUSHES.with_borrow_mut(|pushes| {
        let is_own = |push: &Push| (push.script, push.kart) == (script, kart);
        let index = pushes.iter().position(is_own).unwrap_or_else(|| {
            pushes.push(Push {
                script,
                kart,
                force: Vec3::default(),
                torque: Vec3::default(),
            });
            pushes.len() - 1
        });
        change(&mut pushes[index]);
        pushes.retain(|push| (push.force, push.torque) != (Vec3::default(), Vec3::default()));
    });
}

pub fn hold_force(script: ScriptId, kart: i32, force: Vec3) -> Result<(), Refusal> {
    vehicle::check_vector(force, MOST_FORCE)?;
    vehicle::find(kart)?;
    hook()?;
    set(script, kart, |push| push.force = force);
    Ok(())
}

pub fn hold_torque(script: ScriptId, kart: i32, torque: Vec3) -> Result<(), Refusal> {
    vehicle::check_vector(torque, MOST_TORQUE)?;
    vehicle::find(kart)?;
    hook()?;
    set(script, kart, |push| push.torque = torque);
    Ok(())
}

pub fn release_force(script: ScriptId, kart: i32) {
    set(script, kart, |push| push.force = Vec3::default());
}

pub fn release_torque(script: ScriptId, kart: i32) {
    set(script, kart, |push| push.torque = Vec3::default());
}

/// Forgets a kart that is about to go for good.
pub fn forget(kart: i32) {
    PUSHES.with_borrow_mut(|pushes| pushes.retain(|push| push.kart != kart));
}

/// Forgets what a stopped script held.
pub fn remove(script: ScriptId) {
    PUSHES.with_borrow_mut(|pushes| pushes.retain(|push| push.script != script));
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);

    fn held() -> Vec<Push> {
        PUSHES.with_borrow(Clone::clone)
    }

    #[test]
    fn every_script_has_a_force_and_a_torque_for_each_kart() {
        set(1, 7, |push| push.force = UP);
        set(1, 7, |push| push.torque = UP);
        set(2, 7, |push| push.force = UP);
        set(1, -3, |push| push.force = UP);
        assert_eq!(held().len(), 3);
        release_force(1, 7);
        assert_eq!(held()[0].torque, UP);
        release_torque(1, 7);
        assert_eq!(held().len(), 2);
        forget(-3);
        assert_eq!(held().len(), 1);
        remove(2);
        assert!(held().is_empty());
        // Nothing to give back
        release_force(1, 7);
        assert!(held().is_empty());
    }

    #[test]
    fn a_kart_that_is_too_fast_is_only_braked() {
        let fast = UP * 301.0;
        assert!(is_too_fast(fast, UP, 300.0));
        assert!(!is_too_fast(fast, UP * -1.0, 300.0));
        assert!(!is_too_fast(UP * 299.0, UP, 300.0));
    }

    #[test]
    fn a_force_is_shared_by_mass() {
        let mut bodies = [[0.0_f32; 4]; 2];
        let parts = [
            (&raw mut bodies[0] as usize, 1.0),
            (&raw mut bodies[1] as usize, 3.0),
        ];
        add(&parts, 0, UP * 8.0);
        add(&parts, 0, UP * 4.0);
        assert_eq!(bodies.map(|body| body[1]), [3.0, 9.0]);
    }

    #[test]
    fn refuses_what_would_end_the_game() {
        for wrong in [f32::NAN, f32::INFINITY, 20_001.0] {
            assert!(matches!(
                hold_force(1, 7, Vec3::new(wrong, 0.0, 0.0)),
                Err(Refusal::Failed(_))
            ));
        }
        assert!(hold_torque(1, 7, UP).is_err(), "there is no kart");
        assert!(held().is_empty());
    }
}
