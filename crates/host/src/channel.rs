//! What the server hook and the hook of a player tell each other over the game's own connection,
//! as data of a kind that the game doesn't use and so ignores. How it travels:
//! `docs/research/network.md`, "Data of a script".
//!
//! Each packet has a number that says what it is. To the player it goes as the session message's
//! sub kind, to the server in front of the content. What the other side sends can be anything, as a
//! hook can be changed.

use crate::bytes;

/// The kind of all data between the hooks. The game's own go from 1 to 20 to a player, and from 0 to
/// 3 to the server.
pub const KIND: i32 = 0x4B52;

/// The version of the channel, which goes up when a packet changes. The permission stays as it is
/// in every version, so that hooks of all versions understand it.
const VERSION: i32 = 1;

/// Whether the server lets its players run scripts. Sent to each of them before they have loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Allowed,
    Forbidden,
}

impl Permission {
    /// The number of the packet.
    pub const NUMBER: i32 = 1;

    const ALLOWED: i32 = 1;

    /// The version of the channel, then `1` if scripts are allowed.
    pub fn encode(self) -> [u8; 8] {
        let is_allowed = i32::from(self == Self::Allowed);
        let mut data = [0; 8];
        data[..4].copy_from_slice(&VERSION.to_le_bytes());
        data[4..].copy_from_slice(&is_allowed.to_le_bytes());
        data
    }

    /// `None` if the packet is cut short. A later version may send more, which is left out.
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

/// The most bytes that a message's name and data may have, and the name of a script that sends or
/// gets messages. Together with what stands around them they fit the smaller of the two
/// directions: 1,000 bytes to the server.
pub const MOST_NAME: usize = 64;
pub const MOST_DATA: usize = 800;
const MOST_SCRIPT_NAME: usize = 100;

/// What both sides send each other about a script, which goes by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Packet {
    /// The script runs on the sender's side. The server says it only in answer to a player.
    Runs { script: String },
    /// It doesn't run there any more.
    Stopped { script: String },
    /// The script has sent a message to its counterpart.
    Message {
        script: String,
        name: String,
        data: Vec<u8>,
    },
}

impl Packet {
    const RUNS: i32 = 2;
    const STOPPED: i32 = 3;
    const MESSAGE: i32 = 4;

    /// The number and the content. Fails if something is too long.
    pub fn encode(&self) -> Result<(i32, Vec<u8>), String> {
        let mut content = vec![];
        let number = match self {
            Self::Runs { script } => {
                put_script(&mut content, script)?;
                Self::RUNS
            }
            Self::Stopped { script } => {
                put_script(&mut content, script)?;
                Self::STOPPED
            }
            Self::Message { script, name, data } => {
                put_script(&mut content, script)?;
                if name.len() > MOST_NAME {
                    return Err(format!(
                        "the message's name has {} bytes, more than {MOST_NAME}",
                        name.len()
                    ));
                }
                put_text(&mut content, name);
                if data.len() > MOST_DATA {
                    return Err(format!(
                        "the message has {} bytes, more than {MOST_DATA}",
                        data.len()
                    ));
                }
                content.extend((data.len() as u16).to_le_bytes());
                content.extend(data);
                Self::MESSAGE
            }
        };
        Ok((number, content))
    }

    /// `None` if it isn't exactly what [`encode`](Self::encode) makes.
    pub fn decode(number: i32, content: &[u8]) -> Option<Self> {
        let mut rest = content;
        let script = take_text(&mut rest, MOST_SCRIPT_NAME)?;
        let packet = match number {
            Self::RUNS => Self::Runs { script },
            Self::STOPPED => Self::Stopped { script },
            Self::MESSAGE => {
                let name = take_text(&mut rest, MOST_NAME)?;
                let size = u16::from_le_bytes(*rest.split_off(..2)?.as_array()?);
                let data = rest.split_off(..usize::from(size))?;
                Self::Message {
                    script,
                    name,
                    data: (data.len() <= MOST_DATA).then(|| data.to_vec())?,
                }
            }
            _ => return None,
        };
        rest.is_empty().then_some(packet)
    }

    /// The packet as it goes to the server, which gets no sub kind.
    pub fn to_server(&self) -> Result<Vec<u8>, String> {
        let (number, content) = self.encode()?;
        Ok([&number.to_le_bytes()[..], &content].concat())
    }

    /// Reads what [`to_server`](Self::to_server) made.
    pub fn from_player(mut data: &[u8]) -> Option<Self> {
        let number = i32::from_le_bytes(*data.split_off(..4)?.as_array()?);
        Self::decode(number, data)
    }
}

/// The name of a script, which is that of its folder and so never empty.
fn put_script(content: &mut Vec<u8>, script: &str) -> Result<(), String> {
    if script.len() > MOST_SCRIPT_NAME {
        return Err(format!(
            "the script's name has {} bytes, more than the {MOST_SCRIPT_NAME} that messages allow",
            script.len()
        ));
    }
    put_text(content, script);
    Ok(())
}

/// A text of less than 256 bytes, with its size in front.
fn put_text(content: &mut Vec<u8>, text: &str) {
    content.push(text.len() as u8);
    content.extend(text.as_bytes());
}

fn take_text(rest: &mut &[u8], most: usize) -> Option<String> {
    let size = usize::from(*rest.split_off_first()?);
    let text = rest.split_off(..size).filter(|_| size <= most)?;
    String::from_utf8(text.to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(name: &str, data: &[u8]) -> Packet {
        Packet::Message {
            script: "radio".into(),
            name: name.into(),
            data: data.into(),
        }
    }

    #[test]
    fn a_message_has_its_place_in_the_packet() {
        let packet = message("hi", &[7, 0, 9]).to_server().unwrap();
        assert_eq!(packet, b"\x04\0\0\0\x05radio\x02hi\x03\0\x07\0\x09");
        let script = "radio".to_owned();
        let runs = Packet::Runs { script }.to_server().unwrap();
        assert_eq!(runs, b"\x02\0\0\0\x05radio");
    }

    #[test]
    fn a_packet_arrives_as_it_was() {
        for packet in [
            message("", &[]),
            message("über", &[0; 800]),
            Packet::Runs {
                script: "ein Skript".into(),
            },
            Packet::Stopped { script: "x".into() },
        ] {
            let sent = packet.to_server().unwrap();
            assert_eq!(Packet::from_player(&sent), Some(packet));
        }
    }

    #[test]
    fn the_largest_message_fits_what_the_server_takes() {
        let packet = Packet::Message {
            script: "s".repeat(100),
            name: "n".repeat(64),
            data: vec![1; 800],
        };
        assert!(packet.to_server().unwrap().len() <= 1000);
    }

    #[test]
    fn what_is_too_long_is_not_sent() {
        for (packet, reason) in [
            (message(&"n".repeat(65), &[]), "name has 65 bytes"),
            (message("n", &[0; 801]), "message has 801 bytes"),
            (
                Packet::Runs {
                    script: "s".repeat(101),
                },
                "script's name has 101 bytes",
            ),
        ] {
            let error = packet.encode().unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn a_wrong_or_short_packet_is_dropped() {
        let whole = message("name", &[1, 2, 3]).to_server().unwrap();
        for size in 0..whole.len() {
            assert_eq!(Packet::from_player(&whole[..size]), None, "{size} bytes");
        }
        let longer = [&whole[..], &[0]].concat();
        let too_long_name = [&[4, 0, 0, 0, 1, b's', 65][..], &[b'n'; 65], &[0, 0]].concat();
        let too_much_data = [&[4, 0, 0, 0, 1, b's', 0, 0x21, 3][..], &[0; 801]].concat();
        let too_long_script = [&[2, 0, 0, 0, 101][..], &[b's'; 101]].concat();
        for wrong in [
            &longer[..],
            &too_long_name,
            &too_much_data,
            &too_long_script,
            // A number that doesn't exist, one that is negative, and a text that isn't UTF-8
            &[5, 0, 0, 0, 1, b's'],
            &[0xFF, 0xFF, 0xFF, 0xFF, 1, b's'],
            &[2, 0, 0, 0, 2, 0xC3, 0x28],
            &[0xFF; 1000],
        ] {
            assert_eq!(Packet::from_player(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn a_permission_has_its_place_in_the_packet() {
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
    fn a_permission_that_is_cut_short_says_nothing() {
        assert_eq!(Permission::decode(&[]), None);
        assert_eq!(Permission::decode(&[1, 0, 0, 0, 1, 0, 0]), None);
    }
}
