//! Hides the driver or the helmet of a kart. The models are from
//! `docs/research/script-camera-and-panels.md`.

use std::cell::RefCell;

use krp_script_hook_sdk::KartPart;
use krp_script_hook_sdk::abi::ScriptId;

use crate::game;
use crate::vehicle::Refusal;
use crate::{looks, state};

/// Hides a model until the game shows it again, which it does in every frame.
const HIDE: i32 = 93;
/// In the block of a kart's models.
const DRIVER: usize = 0x870;
const HELMET: usize = 0x874;

thread_local! {
    static HIDDEN: RefCell<Vec<(ScriptId, i32, KartPart)>> = const { RefCell::new(vec![]) };
}

fn place(part: KartPart) -> Option<usize> {
    match part {
        KartPart::DRIVER => Some(DRIVER),
        KartPart::HELMET => Some(HELMET),
        _ => None,
    }
}

pub fn hold(script: ScriptId, kart: i32, part: KartPart) -> Result<(), Refusal> {
    if place(part).is_none() {
        return Err(Refusal::Failed(format!("there is no {part:?}")));
    }
    if !state::slot(kart).is_some_and(|slot| !state::has_left(slot)) {
        return Err(Refusal::Failed(format!("there is no kart {kart}")));
    }
    HIDDEN.with_borrow_mut(|hidden| {
        let owner = hidden
            .iter()
            .find(|(_, other, held)| (*other, *held) == (kart, part));
        match owner {
            Some((owner, ..)) if *owner != script => return Err(Refusal::Taken(*owner)),
            Some(_) => {}
            None => hidden.push((script, kart, part)),
        }
        Ok(())
    })
}

pub fn release(script: ScriptId, kart: i32, part: KartPart) {
    HIDDEN.with_borrow_mut(|hidden| hidden.retain(|held| *held != (script, kart, part)));
}

pub fn remove(script: ScriptId) {
    HIDDEN.with_borrow_mut(|hidden| hidden.retain(|(owner, ..)| *owner != script));
}

/// The event closes.
pub fn close() {
    HIDDEN.take();
}

/// Forgets the karts whose driver has left: another driver can get the number.
pub fn frame() {
    HIDDEN.with_borrow_mut(|hidden| {
        hidden.retain(|(_, kart, _)| state::slot(*kart).is_some_and(|slot| !state::has_left(slot)));
    });
}

/// After the game has posed its karts and before the engine draws them.
pub fn hide() {
    HIDDEN.with_borrow(|hidden| {
        for (_, kart, part) in hidden {
            for model in place(*part)
                .into_iter()
                .flat_map(|place| looks::part(*kart, place))
            {
                // SAFETY: the model exists.
                unsafe { game::engine()(HIDE, model, 1) };
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_game_there_is_no_kart_to_hide() {
        assert!(hold(1, 7, KartPart::DRIVER).is_err());
        release(1, 7, KartPart::DRIVER);
        frame();
        hide();
    }
}
