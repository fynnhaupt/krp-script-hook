//! Adds to the force that the game puts on the player's wheel. How it gets there is in
//! `docs/research/input.md`, "Force feedback".
//!
//! A wheel can hurt somebody. So a force lasts for one frame, and rides on the engine call with
//! which the game sends its own: where the game sends none, no script can either.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use krp_script_hook_host::bytes::{float, int};
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Control, ForceFeedback};

use crate::game::{self, EngineCall};
use crate::vehicle::{self, Refusal};
use crate::{bindings, controllers, state, window};

/// Carries a control and two numbers of which the game uses the first.
const SET_FORCE: u32 = 730;

// In the record of a control
const IS_ON: usize = 0x94;
/// The force at which the motor gives all it can; below zero to turn it around.
const LIMIT: usize = 0x9C;
/// The motor gives its share to the power of one more than this.
const LINEARITY: usize = 0xA4;
const STATE: usize = 0xA8;
const RUNNING: i32 = 2;
/// To the left if positive, unlike the steering and what scripts see.
const FORCE: usize = 0xB0;

/// A third of what a motor can do at the usual strength.
const MOST: f32 = 10.0;
/// Of what the motor can do, whatever the player has set.
const MOST_SHARE: f32 = 0.5;
/// By how much it may change in a second, …
const MOST_CHANGE: f32 = 200.0;
/// … of which no more than this counts at a time, however long the frame was.
const MOST_SECONDS: f32 = 0.02;

#[derive(Default)]
struct Wheel {
    /// What each script has added in this frame
    wanted: Vec<(ScriptId, f32)>,
    /// What the wheel gets of it
    force: f32,
    last: Option<Instant>,
}

thread_local! {
    static WHEEL: RefCell<Wheel> = RefCell::default();
    /// The game has sent a force since the last frame.
    static WAS_SENT: Cell<bool> = const { Cell::new(false) };
    /// The wheel may still have a force.
    static HAS_FORCE: Cell<bool> = const { Cell::new(false) };
    /// The engine reads the force while the call runs.
    static SENT: Cell<[f32; 2]> = const { Cell::new([0.0; 2]) };
}

impl Wheel {
    fn end(&mut self) {
        self.force = 0.0;
    }

    /// The force for now, on a motor with this limit and linearity.
    fn step(&mut self, (limit, linearity): (f32, f32), now: Instant) -> f32 {
        // Counts on after an end, or asking in every other frame would double the change
        let since = |last| now.duration_since(last).as_secs_f32();
        let seconds = self.last.map_or(MOST_SECONDS, since).min(MOST_SECONDS);
        self.last = Some(now);
        let wanted: f32 = self.wanted.iter().map(|(_, force)| force).sum();
        let share = limit.abs() * MOST_SHARE.powf(1.0 / (1.0 + linearity.clamp(-1.0, 0.0)));
        let most = MOST.min(share);
        // Nobody asks, the wheel must not have any, or the limit is no number, which `min` would
        // pass over
        if self.wanted.is_empty() || !share.is_finite() || most <= 0.0 {
            self.end();
            return 0.0;
        }
        let change = MOST_CHANGE * seconds;
        let wanted = wanted.clamp(-most, most);
        let step = (wanted - self.force).clamp(-change, change);
        self.force = (self.force + step).clamp(-most, most);
        self.force
    }
}

/// Starts a frame: the scripts have to ask anew.
pub fn frame() {
    WHEEL.with_borrow_mut(|wheel| wheel.wanted.clear());
    if WAS_SENT.replace(false) {
        HAS_FORCE.set(true);
    } else if HAS_FORCE.replace(false) {
        // The engine would keep the last force up, such as during a pause by a script
        WHEEL.with_borrow_mut(Wheel::end);
        if let Some(handle) = bindings::handle(Control::STEER) {
            let nothing = [0.0_f32; 2];
            // SAFETY: the engine call takes a control and two numbers, which it copies.
            unsafe { game::engine()(SET_FORCE as i32, handle, nothing.as_ptr()) };
        }
    }
}

pub fn add(script: ScriptId, force: f32) -> Result<(), Refusal> {
    vehicle::check_range(force, -MOST..=MOST)?;
    WHEEL.with_borrow_mut(|wheel| wheel.wanted.push((script, force)));
    Ok(())
}

/// Adds the scripts' force to the one that the game sends.
pub fn change(call: &mut EngineCall) {
    if call.id() != SET_FORCE || bindings::handle(Control::STEER) != Some(call.argument(0) as i32) {
        return;
    }
    WAS_SENT.set(true);
    let motor = bindings::record(Control::STEER)
        .filter(|_| window::has_focus() && state::is_player_on_track() && !state::is_paused())
        .map_or((0.0, 0.0), |record| {
            (float(&record, LIMIT), float(&record, LINEARITY))
        });
    let force = WHEEL.with_borrow_mut(|wheel| wheel.step(motor, Instant::now()));
    let game = call.argument(1) as *const [f32; 2];
    if force == 0.0 || game.is_null() {
        return;
    }
    // SAFETY: the game passes two numbers.
    let [first, second] = unsafe { game.read_unaligned() };
    // The game's force points to the left if positive
    SENT.set([first - force, second]);
    call.set_pointer(1, SENT.with(Cell::as_ptr) as usize);
}

pub fn read() -> Option<ForceFeedback> {
    let record = bindings::record(Control::STEER)?;
    let number = |place| int(&record, place);
    let has_wheel = number(IS_ON) != 0
        && number(STATE) == RUNNING
        && bindings::joystick_axis(&record)
            .is_some_and(|(joystick, axis)| controllers::has_effect(joystick, axis));
    // In the background the game goes on, but Windows lets nothing through to the wheel
    (has_wheel && window::has_focus() && HAS_FORCE.get()).then(|| ForceFeedback {
        force: -float(&record, FORCE),
        limit: float(&record, LIMIT).abs(),
    })
}

/// Forgets a script that was stopped or has crashed. Its force must not fade out, so that of the
/// others has to build up again too.
pub fn remove(script: ScriptId) {
    WHEEL.with_borrow_mut(|wheel| {
        wheel.wanted.retain(|(owner, _)| *owner != script);
        wheel.end();
    });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const USUAL: (f32, f32) = (30.0, 0.0);

    fn wheel(wanted: &[(ScriptId, f32)]) -> Wheel {
        Wheel {
            wanted: wanted.to_vec(),
            ..Wheel::default()
        }
    }

    /// The forces of so many steps, 10 ms apart.
    fn steps(wheel: &mut Wheel, motor: (f32, f32), count: u64) -> Vec<f32> {
        let start = wheel.last.unwrap_or_else(Instant::now);
        (1..=count)
            .map(|step| {
                let force = wheel.step(motor, start + Duration::from_millis(10 * step));
                force.round()
            })
            .collect()
    }

    #[test]
    fn a_force_builds_up_and_ends_at_once() {
        let mut wheel = wheel(&[(1, 7.0)]);
        assert_eq!(steps(&mut wheel, USUAL, 4), [4.0, 6.0, 7.0, 7.0]);
        wheel.wanted = vec![(1, -7.0)];
        assert_eq!(steps(&mut wheel, USUAL, 3), [5.0, 3.0, 1.0]);
        wheel.wanted.clear();
        assert_eq!(steps(&mut wheel, USUAL, 1), [0.0]);
    }

    #[test]
    fn a_long_frame_allows_no_jolt() {
        let mut wheel = wheel(&[(1, 10.0)]);
        let now = Instant::now();
        wheel.step(USUAL, now);
        assert!(wheel.step(USUAL, now + Duration::from_secs(5)) <= 8.001);
    }

    #[test]
    fn no_way_round_the_limit_of_change() {
        // Asking for nothing, or for the opposite of another script, is no end
        let mut wheel = wheel(&[(1, 10.0)]);
        steps(&mut wheel, USUAL, 9);
        wheel.wanted = vec![(1, 5.0), (2, -5.0)];
        assert_eq!(steps(&mut wheel, USUAL, 2), [8.0, 6.0]);
        // Nor does asking in every other frame give more
        wheel.wanted.clear();
        steps(&mut wheel, USUAL, 1);
        wheel.wanted = vec![(1, 10.0)];
        assert_eq!(steps(&mut wheel, USUAL, 1), [2.0]);
    }

    #[test]
    fn a_stopped_script_leaves_nothing_even_if_another_goes_on() {
        WHEEL.with_borrow_mut(|wheel| {
            wheel.wanted = vec![(1, 10.0), (2, 0.0)];
            steps(wheel, USUAL, 9);
        });
        remove(1);
        WHEEL.with_borrow_mut(|wheel| assert_eq!(steps(wheel, USUAL, 1), [0.0]));
    }

    #[test]
    fn half_the_motor_is_left_if_small_forces_are_raised() {
        let mut wheel = wheel(&[(1, 10.0)]);
        let motor = (20.0, -0.4);
        steps(&mut wheel, motor, 9);
        assert!(((wheel.force / 20.0).powf(0.6) - 0.5).abs() < 0.001);
    }

    #[test]
    fn all_scripts_together_stay_below_the_limit() {
        let mut wheel = wheel(&[(1, 10.0), (2, 10.0), (1, 10.0)]);
        assert_eq!(steps(&mut wheel, USUAL, 9)[8], 10.0);
        // A weak motor, turned around, and settings that are nonsense
        assert_eq!(steps(&mut wheel, (-8.0, 0.0), 9)[8], 4.0);
        assert_eq!(steps(&mut wheel, (f32::NAN, 0.0), 1), [0.0]);
        assert_eq!(steps(&mut wheel, (30.0, f32::NAN), 1), [0.0]);
        assert_eq!(steps(&mut wheel, (30.0, -2.0), 1), [0.0]);
        assert_eq!(steps(&mut wheel, (0.0, 0.0), 1), [0.0]);
    }

    #[test]
    fn refuses_what_is_no_force() {
        for wrong in [f32::NAN, f32::INFINITY, 10.1, -10.1] {
            assert!(add(1, wrong).is_err());
        }
        assert!(add(1, -10.0).is_ok());
        remove(1);
        WHEEL.with_borrow(|wheel| assert!(wheel.wanted.is_empty()));
        assert_eq!(add(2, 1.0), Ok(()));
        frame();
        WHEEL.with_borrow(|wheel| assert!(wheel.wanted.is_empty()));
    }
}
