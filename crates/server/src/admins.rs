//! Who is an admin, and what admins order from their games; see "Orders of admins" in
//! `docs/research/network.md`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::c_int;

use krp_script_hook_host::bytes::int;
use krp_script_hook_host::{game, scripts};
use krp_script_hook_sdk::server::{Event, Order, PlayerId};

use crate::{orders, players};

/// Engine call: gives a player the right, and sends him the lists for the admin's screens
const MAKE_ADMIN: i32 = 810;
/// Puts a client message for one player into the line of those that must arrive.
const SEND: usize = 0x2FA800;
/// The client message with the player's level
const LEVEL: i32 = 0x0E;

/// Client messages with an order
const REMOVE: i32 = 0x30;
const RESTART: i32 = 0x32;
const NUMBERED: i32 = 0x34;
/// The level of an admin
const FULL: i32 = 2;

/// An order as it comes from a client.
#[derive(Debug, PartialEq)]
enum Sent {
    Removal { player: i32, bans: bool },
    Order(Order),
}

/// None for another client message, and for an order that the game ignores.
fn decode(message: &[u8]) -> Option<Sent> {
    if message.len() < 4 {
        return None;
    }
    match int(message, 0) {
        REMOVE if message.len() >= 12 => Some(Sent::Removal {
            player: int(message, 4),
            bans: int(message, 8) != 0,
        }),
        RESTART => Some(Sent::Order(Order::RestartEvent)),
        NUMBERED if message.len() >= 8 => {
            orders::numbered(int(message, 4), &message[8..]).map(Sent::Order)
        }
        _ => None,
    }
}

/// Looks at a client message before the game does, for the scripts to be told of an order.
pub fn hear(player: PlayerId, message: &[u8]) {
    let Some(sent) = decode(message) else {
        return;
    };
    // The game ignores the others
    if !is_admin(player) {
        return;
    }
    let order = match sent {
        Sent::Removal { player, bans } => orders::removal(player, bans, players::find_returning),
        Sent::Order(order) => Some(order),
    };
    // Also one who still loads, such as right after a restart: the game does what he orders
    if let (Some(player), Some(order)) = (players::find_returning(player), order) {
        scripts::event_later(Event::AdminOrder { player, order });
    }
}

thread_local! {
    /// Whose game has the lists for admins, as far as the hook knows. He may be none any more. The game adds each list to those
    /// that it has, so he must not get them again.
    static HAVE_LISTS: RefCell<BTreeSet<PlayerId>> = RefCell::default();
}

/// A player isn't there any more, or loads the event again: his game has forgotten the lists.
pub fn leave(player: PlayerId) {
    HAVE_LISTS.with_borrow_mut(|players| players.remove(&player));
}

pub fn is_admin(player: PlayerId) -> bool {
    players::level(player) >= FULL
}

pub fn set(player: PlayerId, is_wanted: bool) -> Result<(), String> {
    players::check_joined(player)?;
    if is_admin(player) == is_wanted {
        return Ok(());
    }
    let has_lists = HAVE_LISTS.with_borrow(|players| players.contains(&player));
    if is_wanted && !has_lists {
        // SAFETY: the player is there, so the server is hooked.
        if unsafe { game::engine()(MAKE_ADMIN, player.0) } != 0 {
            return Err("the game didn't make this player an admin".into());
        }
        return Ok(());
    }
    let level = if is_wanted { FULL } else { 0 };
    let delivery = players::set_level(player, level).ok_or("the player has just left")?;
    let message = [LEVEL, level];
    // SAFETY: the function has this signature and copies the message, and the delivery is that of a
    // player who is there. This is the main thread.
    unsafe {
        let send: unsafe extern "C" fn(*mut u8, *const i32, c_int) -> i64 =
            std::mem::transmute(game::base() + SEND);
        send(delivery, message.as_ptr(), size_of_val(&message) as c_int);
    }
    HAVE_LISTS.with_borrow_mut(|players| players.insert(player));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(parts: &[i32]) -> Vec<u8> {
        parts.iter().flat_map(|part| part.to_le_bytes()).collect()
    }

    #[test]
    fn reads_the_orders_of_an_admin() {
        let sent = |parts: &[i32]| decode(&message(parts));
        let removal = |bans| Some(Sent::Removal { player: 11, bans });
        assert_eq!(sent(&[0x30, 11, 0]), removal(false));
        assert_eq!(sent(&[0x30, 11, 1]), removal(true));
        assert_eq!(
            sent(&[0x34, 3, 7]),
            Some(Sent::Order(Order::Disqualify { number: 7 }))
        );
        assert_eq!(
            sent(&[0x34, 4]),
            Some(Sent::Order(Order::ResetTrackSurface))
        );
        assert_eq!(
            sent(&[0x32, 536, 0]),
            Some(Sent::Order(Order::RestartEvent))
        );
    }

    #[test]
    fn a_message_that_ends_too_early_is_no_order() {
        for parts in [
            &[][..],
            &[0x30],
            &[0x30, 11],
            &[0x34],
            &[0x34, 3],
            &[0x1D, 1],
        ] {
            assert_eq!(decode(&message(parts)), None, "{parts:?}");
        }
        assert_eq!(decode(&[0x32]), None);
    }
}
