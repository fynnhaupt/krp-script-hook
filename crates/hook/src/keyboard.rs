//! Keeps the keyboard from the game while the player types into the console.
//!
//! The engine has a switch for this, which its own text fields use: it stops reading the
//! keyboard. The keys that were down then stay down, so they are released first. Wheels and other
//! controllers go on. Details: `docs/research/input.md`.

use std::cell::Cell;

use crate::game;

/// Not `0` while a text field has the focus.
const TEXT_FOCUS: usize = 0x663610;
/// Not `0` either, but unlike what the game writes, so its changes can be told apart.
const OWN_FOCUS: i32 = 2;
/// DirectInput's buffer, which the game's controls read.
const RAW_KEYS: usize = 0x979528;
/// The tables of keys that are down, were down, went down and went up.
const KEY_TABLES: usize = 0x663620;

thread_local! {
    /// While blocked, what the game itself wants in the switch
    static WANTED: Cell<Option<i32>> = const { Cell::new(None) };
}

/// Blocks the keyboard or gives it back.
///
/// # Safety
/// Must run on the main thread of a known game.
pub unsafe fn block(on: bool) {
    // SAFETY: guaranteed by the caller.
    unsafe {
        match (WANTED.get(), on) {
            (None, true) => {
                WANTED.set(Some(game::read(TEXT_FOCUS)));
                take();
            }
            (Some(wanted), false) => {
                game::write(TEXT_FOCUS, wanted);
                WANTED.set(None);
            }
            _ => {}
        }
    }
}

/// Whether a text field of the game has the focus.
///
/// # Safety
/// As for [`block`].
pub unsafe fn is_text_focused() -> bool {
    // SAFETY: guaranteed by the caller.
    !matches!(unsafe { game::read(TEXT_FOCUS) }, 0 | OWN_FOCUS)
}

/// Lets go of all keys and takes the switch.
///
/// # Safety
/// As for [`block`].
unsafe fn take() {
    // SAFETY: guaranteed by the caller.
    unsafe {
        game::write(RAW_KEYS, [0_u8; 256]);
        game::write(KEY_TABLES, [0_u8; 4 * 256]);
        game::write(TEXT_FOCUS, OWN_FOCUS);
    }
}

/// Holds the block when the game changes the switch, because the player clicked into a text field
/// or out of one. For every frame.
///
/// # Safety
/// As for [`block`].
pub unsafe fn update() {
    // SAFETY: guaranteed by the caller.
    unsafe {
        let focus = game::read(TEXT_FOCUS);
        if WANTED.get().is_some() && focus != OWN_FOCUS {
            WANTED.set(Some(focus));
            take();
        }
    }
}
