//! How the game's own particles look. It loads each kind from a file into a pool of its own and a
//! simulation of the engine, whose values this changes: `docs/research/effects-and-weather.md`.

use std::cell::RefCell;
use std::ffi::c_int;
use std::mem::transmute;

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{EffectLook, GameEffect};

use crate::objects::read;
use crate::particles::check_color;
use crate::vehicle::{self, Refusal};
use crate::{game, state};

/// The pools, in the order of the SDK's numbers.
const POOLS: [usize; 6] = [0x69EE00, 0x67BA60, 0x696120, 0x6A7AE0, 0x684740, 0x68D440];
/// In a pool: how many come per second, times something of the kind.
const FREQUENCY: usize = 0x8CC4;

const SIMULATIONS: usize = 0x6219E8;
const FIND: usize = 0x1C0910;

// In a simulation
const LIFE: usize = 24;
const SIZES: [usize; 2] = [28, 32];
/// Pairs of a time and an opacity, after their number
const OPACITY_COUNT: usize = 160;
const OPACITIES: usize = 168;
const MOST_OPACITIES: usize = 5;
/// Factors for red, green and blue, which the game leaves at 1
const TINTS: [usize; 3] = [204, 208, 212];

/// A value of the game's with what it was before.
type Original = (usize, f32);

/// The changed values of a kind.
#[derive(Clone, Debug, Default, PartialEq)]
struct Values {
    amount: Vec<Original>,
    life: Vec<Original>,
    sizes: Vec<Original>,
    tints: Vec<Original>,
    opacities: Vec<Original>,
}

impl Values {
    fn with(&self, look: &EffectLook) -> Vec<Original> {
        let color = look.color;
        let scaled = |values: &[Original], factor: f32| {
            let scaled = values.iter().map(|(place, value)| (*place, value * factor));
            scaled.collect::<Vec<_>>()
        };
        let tints = self.tints.iter().zip([color.red, color.green, color.blue]);
        [
            scaled(&self.amount, look.amount),
            scaled(&self.life, look.life),
            scaled(&self.sizes, look.size),
            tints
                .map(|((place, value), part)| (*place, value * part))
                .collect(),
            scaled(&self.opacities, color.alpha),
        ]
        .concat()
    }
}

thread_local! {
    static HELD: RefCell<Vec<(ScriptId, GameEffect, EffectLook)>> = const { RefCell::new(vec![]) };
    static CHANGED: RefCell<Vec<(GameEffect, Values)>> = const { RefCell::new(vec![]) };
}

/// Where the values of a kind are, while the game has loaded it.
fn find(effect: GameEffect) -> Option<Values> {
    let pool = *POOLS.get(usize::try_from(effect.0).ok()?)?;
    // SAFETY: the pools are static data. The function looks the handle up in the engine's list and
    // answers null if it isn't there; a simulation has these fields.
    unsafe {
        let simulations: usize = game::read(SIMULATIONS);
        if simulations == 0 {
            return None;
        }
        let find: unsafe extern "C" fn(usize, c_int) -> usize = transmute(game::base() + FIND);
        let simulation = find(simulations, game::read(pool));
        if simulation == 0 {
            return None;
        }
        let value = |offset: usize| (simulation + offset, read::<f32>(simulation + offset));
        let opacities = read::<c_int>(simulation + OPACITY_COUNT).clamp(0, MOST_OPACITIES as c_int);
        let frequency = game::base() + pool + FREQUENCY;
        Some(Values {
            amount: vec![(frequency, read(frequency))],
            life: vec![value(LIFE)],
            sizes: SIZES.map(value).to_vec(),
            tints: TINTS.map(value).to_vec(),
            opacities: (0..opacities as usize)
                .map(|index| value(OPACITIES + 8 * index))
                .collect(),
        })
    }
}

fn write(effect: GameEffect, values: &Values, look: &EffectLook) {
    // The game may have loaded the kind anew
    let is_there = find(effect).is_some_and(|now| now.life[0].0 == values.life[0].0);
    if !is_there {
        return;
    }
    for (place, value) in values.with(look) {
        // SAFETY: the places are from `find`, which has just found them again. The game reads them
        // on this thread.
        unsafe { (place as *mut f32).write_unaligned(value) };
    }
}

pub fn hold(script: ScriptId, effect: GameEffect, look: &EffectLook) -> Result<(), Refusal> {
    if !GameEffect::ALL.contains(&effect) {
        return Err(Refusal::Failed(format!("there is no {effect:?}")));
    }
    for part in [look.amount, look.size, look.life] {
        vehicle::check_range(part, 0.0..=10.0)?;
    }
    check_color(look.color)?;
    if !state::is_open() {
        return Err("the game has no particles without an event".into());
    }
    HELD.with_borrow_mut(|held| vehicle::hold(held, script, effect, *look))?;
    apply(effect, look);
    Ok(())
}

fn apply(effect: GameEffect, look: &EffectLook) {
    let known = CHANGED.with_borrow(|changed| {
        let known = changed.iter().find(|(other, _)| *other == effect);
        known.map(|(_, values)| values.clone())
    });
    let Some(values) = known.or_else(|| find(effect)) else {
        return;
    };
    write(effect, &values, look);
    CHANGED.with_borrow_mut(|changed| {
        changed.retain(|(other, _)| *other != effect);
        changed.push((effect, values));
    });
}

fn release_all(fits: impl Fn(ScriptId, GameEffect) -> bool) {
    let gone: Vec<_> = HELD.with_borrow_mut(|held| {
        held.extract_if(.., |(owner, effect, _)| fits(*owner, *effect))
            .collect()
    });
    for (_, effect, _) in gone {
        let changed = CHANGED.with_borrow_mut(|changed| {
            let place = changed.iter().position(|(other, _)| *other == effect)?;
            Some(changed.swap_remove(place).1)
        });
        if let Some(values) = changed {
            write(effect, &values, &EffectLook::default());
        }
    }
}

pub fn release(script: ScriptId, effect: GameEffect) {
    release_all(|owner, other| (owner, other) == (script, effect));
}

/// Gives back what a stopped script held.
pub fn remove(script: ScriptId) {
    release_all(|owner, _| owner == script);
}

/// For every frame: a script may hold a kind before the game has loaded it, which it does some time
/// after the event has opened.
pub fn frame() {
    let waiting: Vec<_> = HELD.with_borrow(|held| {
        CHANGED.with_borrow(|changed| {
            let is_changed = |effect| changed.iter().any(|(other, _)| *other == effect);
            let waiting = held.iter().filter(|(_, effect, _)| !is_changed(*effect));
            waiting.map(|(_, effect, look)| (*effect, *look)).collect()
        })
    });
    for (effect, look) in waiting {
        apply(effect, &look);
    }
}

/// The event closes: the game frees what it has loaded next.
pub fn close() {
    release_all(|_, _| true);
}

#[cfg(test)]
mod tests {
    use krp_script_hook_sdk::Color;

    use super::*;

    #[test]
    fn a_look_changes_the_values_and_the_normal_one_nothing() {
        let values = Values {
            amount: vec![(1, 0.5)],
            life: vec![(2, 9.0)],
            sizes: vec![(3, 0.75), (4, 4.0)],
            tints: vec![(5, 1.0), (6, 1.0), (7, 1.0)],
            opacities: vec![(8, 1.0), (9, 0.0)],
        };
        let all = [
            values.amount.clone(),
            values.life.clone(),
            values.sizes.clone(),
        ];
        let all = [all.concat(), values.tints.clone(), values.opacities.clone()].concat();
        assert_eq!(values.with(&EffectLook::default()), all);
        let look = EffectLook {
            amount: 2.0,
            size: 3.0,
            life: 0.0,
            color: Color::rgb(1.0, 0.5, 0.0).alpha(0.25),
        };
        let changed: Vec<_> = values.with(&look).iter().map(|(_, value)| *value).collect();
        assert_eq!(changed, [1.0, 0.0, 2.25, 12.0, 1.0, 0.5, 0.0, 0.25, 0.0]);
    }

    #[test]
    fn refuses_what_is_no_look() {
        let normal = EffectLook::default();
        for effect in [GameEffect(6), GameEffect::SMOKE] {
            assert!(hold(1, effect, &normal).is_err(), "there is no event");
        }
        let wrong = EffectLook {
            amount: 11.0,
            ..normal
        };
        assert!(hold(1, GameEffect::SMOKE, &wrong).is_err());
        close();
    }
}
