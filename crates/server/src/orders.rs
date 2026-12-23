//! What admins order and what the game's own polls are about: the game has the same numbers and data
//! for both. See "Orders of admins" in `docs/research/network.md`.

use krp_script_hook_host::bytes::int;
use krp_script_hook_sdk::SessionKind;
use krp_script_hook_sdk::server::{Order, Player, PlayerId};

/// The orders that the game's server module takes, by its numbers
const START_SESSION: i32 = 1;
const CHANGE_GRID: i32 = 2;
const DISQUALIFY: i32 = 3;
const RESET_TRACK: i32 = 4;

/// The sessions that somebody can start, as the order numbers them: from practice to final
const SESSIONS: std::ops::RangeInclusive<i32> = 1..=7;

/// An order for the game's server module, with its data. None for one that the game ignores.
pub fn numbered(number: i32, data: &[u8]) -> Option<Order> {
    let first = || (data.len() >= 4).then(|| int(data, 0));
    match number {
        START_SESSION => {
            let session = first().filter(|session| SESSIONS.contains(session))?;
            Some(Order::StartSession(SessionKind(session + 1)))
        }
        CHANGE_GRID => Some(Order::ChangeGrid),
        DISQUALIFY => Some(Order::Disqualify { number: first()? }),
        RESET_TRACK => Some(Order::ResetTrackSurface),
        _ => None,
    }
}

/// The removal of a player, whom `find` finds. None if nobody has this number.
pub fn removal(
    player: i32,
    bans: bool,
    find: impl Fn(PlayerId) -> Option<Player>,
) -> Option<Order> {
    let player = find(PlayerId(player))?;
    Some(if bans {
        Order::Ban(player)
    } else {
        Order::Kick(player)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_is_what_the_game_does_with_its_number() {
        let data = |value: i32| value.to_le_bytes();
        assert_eq!(
            numbered(1, &data(2)),
            Some(Order::StartSession(SessionKind::QUALIFYING))
        );
        assert_eq!(
            numbered(1, &data(7)),
            Some(Order::StartSession(SessionKind::FINAL))
        );
        assert_eq!(numbered(2, &[]), Some(Order::ChangeGrid));
        assert_eq!(
            numbered(3, &data(44)),
            Some(Order::Disqualify { number: 44 })
        );
        assert_eq!(numbered(4, &[]), Some(Order::ResetTrackSurface));
        // Only a changed game sends these
        assert_eq!(numbered(1, &data(0)), None);
        assert_eq!(numbered(1, &data(8)), None);
        assert_eq!((numbered(1, &[2]), numbered(3, &[])), (None, None));
        assert_eq!((numbered(0, &data(1)), numbered(5, &data(1))), (None, None));
    }

    #[test]
    fn a_removal_needs_somebody_to_remove() {
        let max = Player {
            id: PlayerId(11),
            ..Player::default()
        };
        let find = |id| (id == max.id).then_some(max);
        assert_eq!(removal(11, false, find), Some(Order::Kick(max)));
        assert_eq!(removal(11, true, find), Some(Order::Ban(max)));
        assert_eq!(removal(12, true, find), None);
    }
}
