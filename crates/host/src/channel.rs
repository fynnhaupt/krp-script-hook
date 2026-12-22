//! What the server hook and the hook of a player tell each other over the game's own connection,
//! as session messages of a kind that the game doesn't use and so ignores. How they travel:
//! `docs/research/network.md`, "Data of a script".

use crate::bytes;

/// The kind of all session messages between the hooks. The game's own go from 1 to 20.
pub const KIND: i32 = 0x4B52;

/// The version of the channel, which goes up when a message changes. The permission stays as it is
/// in every version, so that hooks of all versions understand it.
const VERSION: i32 = 1;

/// Whether the server lets its players run scripts. Sent to each of them before they have loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Allowed,
    Forbidden,
}

impl Permission {
    /// The number of the message, which goes as the session message's sub kind.
    pub const SUB: i32 = 1;

    const ALLOWED: i32 = 1;

    /// The version of the channel, then `1` if scripts are allowed.
    pub fn encode(self) -> [u8; 8] {
        let is_allowed = i32::from(self == Self::Allowed);
        let mut data = [0; 8];
        data[..4].copy_from_slice(&VERSION.to_le_bytes());
        data[4..].copy_from_slice(&is_allowed.to_le_bytes());
        data
    }

    /// `None` if the message is cut short. A later version may send more, which is left out.
    pub fn decode(data: &[u8]) -> Option<Self> {
        if data.len() < 8 {
            return None;
        }
        Some(if bytes::int(data, 4) == Self::ALLOWED {
            Self::Allowed
        } else {
            Self::Forbidden
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_permission_has_its_place_in_the_message() {
        assert_eq!(Permission::Allowed.encode(), [1, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(Permission::Forbidden.encode(), [1, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_permission_arrives_as_it_was() {
        for permission in [Permission::Allowed, Permission::Forbidden] {
            assert_eq!(Permission::decode(&permission.encode()), Some(permission));
        }
    }

    #[test]
    fn a_newer_version_is_understood() {
        let allowed = [9, 0, 0, 0, 1, 0, 0, 0, 77, 77, 77];
        assert_eq!(Permission::decode(&allowed), Some(Permission::Allowed));
        let forbidden = [9, 0, 0, 0, 0, 0, 0, 0, 77, 77, 77];
        assert_eq!(Permission::decode(&forbidden), Some(Permission::Forbidden));
    }

    #[test]
    fn a_message_that_is_cut_short_says_nothing() {
        assert_eq!(Permission::decode(&[]), None);
        assert_eq!(Permission::decode(&[1, 0, 0, 0, 1, 0, 0]), None);
    }
}
