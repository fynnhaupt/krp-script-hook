//! Takes the player's kart between the pit and the track, as the game's own buttons do; see
//! `docs/research/ui.md`. Addresses are RVAs for `release14`.

use std::cell::Cell;
use std::ffi::{c_char, c_int};

use crate::vehicle::Refusal;
use crate::{game, race, state};

/// Opens a screen by its name.
const OPEN_SCREEN: usize = 0x11A5D0;
/// What happens on the track's screen when the player leaves it.
const LEAVE_TRACK: usize = 0x11FCD0;

#[derive(Clone, Copy)]
enum Way {
    Out,
    Back,
}

thread_local! {
    static NEXT: Cell<Option<Way>> = const { Cell::new(None) };
}

fn check(way: Way) -> Result<(), Refusal> {
    if !race::is_test() {
        return Err("works only in a test session alone".into());
    }
    if state::is_paused() {
        return Err("the game is paused".into());
    }
    let screen = state::screen();
    match way {
        Way::Out if screen != "pit/time_trial" => Err("the player isn't in the pit".into()),
        Way::Back if screen != "mtrack" => Err("the player isn't on the track".into()),
        _ => Ok(()),
    }
}

fn plan(way: Way) -> Result<(), Refusal> {
    check(way)?;
    NEXT.set(Some(way));
    Ok(())
}

pub fn drive_out() -> Result<(), Refusal> {
    plan(Way::Out)
}

pub fn go_to_pit() -> Result<(), Refusal> {
    plan(Way::Back)
}

/// Switches the screen as a script wished. No function of a screen may be running.
pub fn frame() {
    // The game may have gone on since the script asked
    let Some(way) = NEXT.take().filter(|way| check(*way).is_ok()) else {
        return;
    };
    // SAFETY: the functions at these addresses have these signatures, and the screens are those on
    // which the game calls them.
    unsafe {
        match way {
            Way::Out => {
                let open: unsafe extern "C" fn(*const c_char, c_int) -> c_int =
                    std::mem::transmute(game::base() + OPEN_SCREEN);
                open(c"mtrack".as_ptr(), 1);
            }
            Way::Back => {
                const LEAVE: c_int = 7;
                let leave: unsafe extern "C" fn(c_int, c_int, c_int, *const c_char) -> c_int =
                    std::mem::transmute(game::base() + LEAVE_TRACK);
                leave(0, LEAVE, 0, std::ptr::null());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_test_session_there_is_no_way() {
        assert!(drive_out().is_err() && go_to_pit().is_err());
        assert!(NEXT.get().is_none());
    }
}
