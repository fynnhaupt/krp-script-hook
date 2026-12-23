//! The game's own polls, which players without rights start instead of an order. The engine keeps one
//! at a time; see "Polls" in `docs/research/network.md`.

use std::cell::Cell;

use krp_script_hook_host::{game, scripts};
use krp_script_hook_sdk::server::{Event, Order, PlayerId};

use crate::{orders, players};

/// The poll that runs, or the last one
const IS_RUNNING: usize = 0xE062AC;
const NUMBER: usize = 0xE062B0;
/// When it began, in the engine's time
const START: usize = 0xE062B4;
/// Who began it
const STARTER: usize = 0xE062B8;
/// What it is about, and for a removal the player, else the number of the order
const KIND: usize = 0xE062BC;
const SUBJECT: usize = 0xE062C0;
/// More than this part of the votes must be for it, in percent
const NEEDED: usize = 0xE062C4;
/// The data of the order. More of it doesn't matter here
const DATA: usize = 0xE062CC;
const DATA_SIZE: usize = 4;
/// The engine's time in milliseconds
const TIME: usize = 0x9A14BC;
/// How long a poll runs
const LENGTH: i32 = 15_000;

/// The kinds
const BAN: i32 = 1;
const KICK: i32 = 2;
const NUMBERED: i32 = 10;

#[derive(Clone, Copy)]
struct Known {
    number: i32,
    order: Order,
}

thread_local! {
    /// The poll whose start the scripts have been told
    static KNOWN: Cell<Option<Known>> = const { Cell::new(None) };
    /// A script has stopped it, so it can't be approved
    static IS_STOPPED: Cell<bool> = const { Cell::new(false) };
}

fn read(place: usize) -> i32 {
    // SAFETY: static data; everything here runs only in a hooked server.
    unsafe { game::read(place) }
}

fn is_running() -> bool {
    game::is_hooked() && read(IS_RUNNING) != 0
}

fn order() -> Option<Order> {
    let subject = read(SUBJECT);
    match read(KIND) {
        NUMBERED => {
            // SAFETY: as above.
            let data: [u8; DATA_SIZE] = unsafe { game::read(DATA) };
            orders::numbered(subject, &data)
        }
        kind @ (BAN | KICK) => orders::removal(subject, kind == BAN, players::find_returning),
        _ => None,
    }
}

/// The game has allowed a poll and starts it right after this.
pub fn begin() {
    // Also one who still loads, such as right after a restart: the game lets him
    let player = players::find_returning(PlayerId(read(STARTER)));
    if let (Some(player), Some(order)) = (player, order()) {
        KNOWN.set(Some(Known {
            number: read(NUMBER).wrapping_add(1),
            order,
        }));
        IS_STOPPED.set(false);
        scripts::event_later(Event::GamePollStarted { player, order });
    }
}

/// Whether the engine approves a poll with these votes.
fn is_enough(yes: u32, no: u32, needed: i32) -> bool {
    i64::from(yes) > i64::from(needed) * i64::from(yes + no) / 100
}

/// Tells the end of the poll that the scripts know. Must come before the game does what the poll has
/// decided: a player whom it removes has voted too.
pub fn check(is_restart: bool) {
    let Some(known) = KNOWN.get() else {
        return;
    };
    if !is_restart && is_running() && read(NUMBER) == known.number {
        return;
    }
    KNOWN.set(None);
    let (yes, no) = players::votes();
    let is_approved = !is_restart && !IS_STOPPED.get() && is_enough(yes, no, read(NEEDED));
    scripts::event_later(Event::GamePollEnded {
        order: known.order,
        yes,
        no,
        is_approved,
    });
}

/// Lets the time of the poll run out now, and none of its votes be enough. So the engine ends it by
/// itself and tells all players.
pub fn stop() -> Result<(), String> {
    if !is_running() {
        return Err("none of the game's own polls runs".into());
    }
    IS_STOPPED.set(true);
    // SAFETY: static data of the engine, which reads it on this thread once per turn.
    unsafe {
        game::write(NEEDED, 100);
        game::write(START, read(TIME).wrapping_sub(LENGTH));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_poll_needs_more_than_its_part_of_the_votes() {
        assert!(is_enough(1, 0, 50) && is_enough(2, 1, 50));
        assert!(!is_enough(1, 1, 50) && !is_enough(0, 0, 50));
        assert!(is_enough(2, 1, 60) && !is_enough(3, 2, 60));
        // Stopped
        assert!(!is_enough(5, 0, 100) && !is_enough(0, 0, 100));
    }
}
