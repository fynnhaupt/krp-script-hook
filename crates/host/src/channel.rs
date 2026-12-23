//! What the server hook and the hook of a player tell each other over the game's own connection,
//! as data of a kind that the game doesn't use and so ignores. How it travels:
//! `docs/research/network.md`, "Data of a script".
//!
//! Each packet has a number that says what it is. To the player it goes as the session message's
//! sub kind, to the server in front of the content. What the other side sends can be anything, as a
//! hook can be changed.
//!
//! The two hooks can be of different versions. So a packet never changes, only new numbers come, and
//! each side drops numbers that it doesn't know. Each says the [version](VERSION) of its channel, the
//! server with the [`Permission`] and the player's hook with [`Packet::Hello`], and nobody sends what
//! the other side can't know. The first version had only the packets up to [`Packet::Message`], and
//! a player's hook with it doesn't say so.

use krp_script_hook_sdk::server::{HookVersion, Tone};

use crate::acts::{self, Act, Thing};
use crate::bytes;
use crate::weather::Record;

/// The kind of all data between the hooks. The game's own go from 1 to 20 to a player, and from 0 to
/// 3 to the server.
pub const KIND: i32 = 0x4B52;

/// The version of the channel, which goes up when a packet is added.
pub const VERSION: i32 = 4;
/// That of a hook that says nothing about it.
pub const FIRST_VERSION: i32 = 1;

/// Whether the other side takes shared state and what goes in [parts](Packet::Part).
pub fn knows_state_and_parts(version: i32) -> bool {
    version >= 2
}

/// Whether the other side knows the [weather](Packet::Weather) of a server.
pub fn knows_weather(version: i32) -> bool {
    version >= 3
}

/// Whether the other side knows what a server [holds](Packet::Hold) and [plays](Packet::Tone) in a
/// player's game.
pub fn knows_acts(version: i32) -> bool {
    version >= 4
}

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

    /// The version of the server's channel, from the same packet.
    pub fn version(data: &[u8]) -> i32 {
        if data.len() < 4 {
            return FIRST_VERSION;
        }
        bytes::int(data, 0)
    }
}

/// The most bytes that a message's name may have, or the key of a value.
pub const MOST_NAME: usize = 64;
/// The most bytes of data that go in one packet. Together with what stands around them they fit the
/// smaller of the two directions: 1,000 bytes to the server.
pub const MOST_DATA: usize = 800;
/// The most bytes of data that a message may have.
pub const MOST_MESSAGE: usize = 256 * 1024;
/// All parts of something large but the last one have this size.
pub const PART: usize = 960;
/// The most that a packet to the server has.
pub const MOST_PACKET: usize = 1000;
const MOST_SCRIPT_NAME: usize = 100;

/// What a script gives its counterpart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Message,
    /// A value of the shared state. Its name is the key
    State,
}

impl Kind {
    const MESSAGE: u8 = 0;
    const STATE: u8 = 1;
}

/// What both sides send each other, mostly about a script, which goes by its name.
#[derive(Clone, Debug, PartialEq)]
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
    /// The first packet of a player's hook: who it is.
    Hello { channel: i32, hook: HookVersion },
    /// The script's shared state has this value now. Only from the server.
    State {
        script: String,
        key: String,
        value: Vec<u8>,
    },
    /// The script's shared state doesn't have this key any more. Only from the server.
    Cleared { script: String, key: String },
    /// Something is too large for one packet and comes in parts: the next [`Part`](Self::Part)s,
    /// until there are this many bytes. Only one thing at a time does.
    Start {
        kind: Kind,
        script: String,
        name: String,
        size: usize,
    },
    /// The next [`PART`] bytes, or what is left.
    Part { data: Vec<u8> },
    /// The weather of the running session is this from now on. Only from the server, and whether or not
    /// it lets its players run scripts.
    Weather(Record),
    /// The server holds this in the player's game from now on, or in another way than before. Only
    /// from the server, and whether or not it lets its players run scripts.
    Hold(Act),
    /// It doesn't hold this any more. As above.
    Release(Thing),
    /// The player hears this, from the script with this number. As above.
    Tone(u32, Tone),
    /// The tones of this script end, as it doesn't run any more. As above.
    Silence(u32),
}

impl Packet {
    const RUNS: i32 = 2;
    const STOPPED: i32 = 3;
    const MESSAGE: i32 = 4;
    const HELLO: i32 = 5;
    const STATE: i32 = 6;
    const CLEARED: i32 = 7;
    const START: i32 = 8;
    const PART: i32 = 9;
    const WEATHER: i32 = 10;
    const HOLD: i32 = 11;
    const RELEASE: i32 = 12;
    const TONE: i32 = 13;
    const SILENCE: i32 = 14;

    /// The packet with a small message, or a small value under its key.
    pub fn small(kind: Kind, script: String, name: String, data: Vec<u8>) -> Self {
        match kind {
            Kind::Message => Self::Message { script, name, data },
            Kind::State => Self::State {
                script,
                key: name,
                value: data,
            },
        }
    }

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
                put_small(&mut content, script, "message's name", name, data)?;
                Self::MESSAGE
            }
            Self::Hello { channel, hook } => {
                content.extend(channel.to_le_bytes());
                for number in [hook.major, hook.minor, hook.patch] {
                    content.extend(number.to_le_bytes());
                }
                Self::HELLO
            }
            Self::State { script, key, value } => {
                put_small(&mut content, script, "key", key, value)?;
                Self::STATE
            }
            Self::Cleared { script, key } => {
                put_script(&mut content, script)?;
                put_name(&mut content, "key", key)?;
                Self::CLEARED
            }
            Self::Start {
                kind,
                script,
                name,
                size,
            } => {
                content.push(match kind {
                    Kind::Message => Kind::MESSAGE,
                    Kind::State => Kind::STATE,
                });
                put_script(&mut content, script)?;
                put_name(&mut content, "message's name", name)?;
                check_size(*size, MOST_MESSAGE)?;
                content.extend((*size as u32).to_le_bytes());
                Self::START
            }
            Self::Part { data } => {
                check_size(data.len(), PART)?;
                content.extend(data);
                Self::PART
            }
            Self::Weather(record) => {
                content.extend(record.encode());
                Self::WEATHER
            }
            Self::Hold(act) => {
                act.encode(&mut content)?;
                Self::HOLD
            }
            Self::Release(thing) => {
                thing.encode(&mut content);
                Self::RELEASE
            }
            Self::Tone(script, tone) => {
                content.extend(script.to_le_bytes());
                acts::encode_tone(tone, &mut content)?;
                Self::TONE
            }
            Self::Silence(script) => {
                content.extend(script.to_le_bytes());
                Self::SILENCE
            }
        };
        Ok((number, content))
    }

    /// `None` if it isn't exactly what [`encode`](Self::encode) makes. Only [`Packet::Hello`] may
    /// be longer: it comes before anybody knows the other's version, so a later one may say more.
    pub fn decode(number: i32, content: &[u8]) -> Option<Self> {
        let rest = &mut &content[..];
        let packet = match number {
            Self::RUNS => Self::Runs {
                script: take_text(rest, MOST_SCRIPT_NAME)?,
            },
            Self::STOPPED => Self::Stopped {
                script: take_text(rest, MOST_SCRIPT_NAME)?,
            },
            Self::MESSAGE => take_small(rest, Kind::Message)?,
            Self::STATE => take_small(rest, Kind::State)?,
            Self::HELLO => {
                let mut number = || Some(u32::from_le_bytes(*rest.split_off(..4)?.as_array()?));
                return Some(Self::Hello {
                    channel: number()? as i32,
                    hook: HookVersion {
                        major: number()?,
                        minor: number()?,
                        patch: number()?,
                    },
                });
            }
            Self::CLEARED => Self::Cleared {
                script: take_text(rest, MOST_SCRIPT_NAME)?,
                key: take_text(rest, MOST_NAME)?,
            },
            Self::START => {
                let kind = match *rest.split_off_first()? {
                    Kind::MESSAGE => Kind::Message,
                    Kind::STATE => Kind::State,
                    _ => return None,
                };
                let script = take_text(rest, MOST_SCRIPT_NAME)?;
                let name = take_text(rest, MOST_NAME)?;
                let size = u32::from_le_bytes(*rest.split_off(..4)?.as_array()?) as usize;
                // What fits into one packet never comes in parts
                (MOST_DATA + 1..=MOST_MESSAGE)
                    .contains(&size)
                    .then_some(Self::Start {
                        kind,
                        script,
                        name,
                        size,
                    })?
            }
            Self::PART => {
                let data = std::mem::take(rest);
                (1..=PART)
                    .contains(&data.len())
                    .then(|| Self::Part { data: data.into() })?
            }
            Self::WEATHER => {
                Self::Weather(Record::decode(rest.split_off(..Record::SIZE)?.as_array()?)?)
            }
            Self::HOLD => Self::Hold(Act::decode(rest)?),
            Self::RELEASE => Self::Release(Thing::decode(rest)?),
            Self::TONE => {
                let script = u32::from_le_bytes(*rest.split_off(..4)?.as_array()?);
                Self::Tone(script, acts::decode_tone(rest)?)
            }
            Self::SILENCE => Self::Silence(u32::from_le_bytes(*rest.split_off(..4)?.as_array()?)),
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

/// The packet of a message, or `None` if it has to go in parts. Fails if a script can't send it.
pub fn message(script: &str, name: &str, data: &[u8]) -> Result<Option<Packet>, String> {
    put_script(&mut vec![], script)?;
    check_message(name, data.len())?;
    let is_small = data.len() <= MOST_DATA;
    Ok(is_small.then(|| Packet::small(Kind::Message, script.into(), name.into(), data.into())))
}

/// Fails if no script may send a message with this name and so many bytes.
pub fn check_message(name: &str, size: usize) -> Result<(), String> {
    put_name(&mut vec![], "message's name", name)?;
    check_size(size, MOST_MESSAGE)
}

/// Fails if a script can't have a value under this key.
pub fn check_key(script: &str, key: &str) -> Result<(), String> {
    // A text of the interface ends at a zero
    if key.contains('\0') {
        return Err("the key has a zero in it".into());
    }
    put_script(&mut vec![], script)?;
    put_name(&mut vec![], "key", key)
}

/// Fails if a script can't give a text on the screen this name.
pub fn check_text_name(name: &str) -> Result<(), String> {
    put_name(&mut vec![], "text's name", name)
}

fn check_size(size: usize, most: usize) -> Result<(), String> {
    if size > most {
        return Err(format!("the message has {size} bytes, more than {most}"));
    }
    Ok(())
}

fn put_small(
    content: &mut Vec<u8>,
    script: &str,
    what: &str,
    name: &str,
    data: &[u8],
) -> Result<(), String> {
    put_script(content, script)?;
    put_name(content, what, name)?;
    check_size(data.len(), MOST_DATA)?;
    content.extend((data.len() as u16).to_le_bytes());
    content.extend(data);
    Ok(())
}

fn take_small(rest: &mut &[u8], kind: Kind) -> Option<Packet> {
    let script = take_text(rest, MOST_SCRIPT_NAME)?;
    let name = take_text(rest, MOST_NAME)?;
    let size = u16::from_le_bytes(*rest.split_off(..2)?.as_array()?);
    let data = rest.split_off(..usize::from(size))?;
    (data.len() <= MOST_DATA).then(|| Packet::small(kind, script, name, data.to_vec()))
}

/// The name of a message or the key of a value; `what` says which.
fn put_name(content: &mut Vec<u8>, what: &str, name: &str) -> Result<(), String> {
    if name.len() > MOST_NAME {
        return Err(format!(
            "the {what} has {} bytes, more than {MOST_NAME}",
            name.len()
        ));
    }
    put_text(content, name);
    Ok(())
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
pub(crate) fn put_text(content: &mut Vec<u8>, text: &str) {
    content.push(text.len() as u8);
    content.extend(text.as_bytes());
}

pub(crate) fn take_text(rest: &mut &[u8], most: usize) -> Option<String> {
    let size = usize::from(*rest.split_off_first()?);
    let text = rest.split_off(..size).filter(|_| size <= most)?;
    String::from_utf8(text.to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use krp_script_hook_sdk::{Conditions, HudPart, KartValue, Weather};

    use super::*;

    const TONE: Tone = Tone {
        frequency: 256.0,
        seconds: 0.5,
        volume: 1.0,
    };

    fn message(name: &str, data: &[u8]) -> Packet {
        Packet::Message {
            script: "radio".into(),
            name: name.into(),
            data: data.into(),
        }
    }

    fn start(kind: Kind, size: usize) -> Packet {
        Packet::Start {
            kind,
            script: "radio".into(),
            name: "map".into(),
            size,
        }
    }

    #[test]
    fn what_newer_hooks_say_has_its_place_in_the_packet() {
        let hook = HookVersion {
            major: 1,
            minor: 20,
            patch: 3,
        };
        let hello = Packet::Hello { channel: 2, hook }.to_server().unwrap();
        assert_eq!(hello, b"\x05\0\0\0\x02\0\0\0\x01\0\0\0\x14\0\0\0\x03\0\0\0");
        let large = start(Kind::Message, 1000).to_server().unwrap();
        assert_eq!(large, b"\x08\0\0\0\0\x05radio\x03map\xe8\x03\0\0");
        let part = Packet::Part { data: vec![7, 8] }.to_server().unwrap();
        assert_eq!(part, b"\x09\0\0\0\x07\x08");
        let record = Record::from(&Weather::new(Conditions::RAIN));
        let weather = Packet::Weather(record).to_server().unwrap();
        assert_eq!(weather, [&[10, 0, 0, 0][..], &record.encode()].concat());
        let hold = Packet::Hold(Act::HideHud(HudPart::NAMES));
        assert_eq!(hold.to_server().unwrap(), [11, 0, 0, 0, 2, 1, 0, 0, 0]);
        let release = Packet::Release(Thing::KartValue(KartValue::POWER));
        assert_eq!(release.to_server().unwrap(), [12, 0, 0, 0, 1, 102, 0, 0, 0]);
        let tone = Packet::Tone(3, TONE).to_server().unwrap();
        assert_eq!(
            tone,
            b"\x0D\0\0\0\x03\0\0\0\0\0\x80\x43\0\0\0\x3F\0\0\x80\x3F"
        );
    }

    #[test]
    fn who_a_newer_hook_is_can_be_read() {
        let hello = [&[5, 0, 0, 0, 9, 0, 0, 0][..], &[1; 12], b"and more"].concat();
        let Some(Packet::Hello { channel, .. }) = Packet::from_player(&hello) else {
            panic!("not understood");
        };
        assert_eq!(channel, 9);
        assert_eq!(Packet::from_player(&hello[..19]), None);
    }

    #[test]
    fn the_version_of_the_server_comes_with_the_permission() {
        assert_eq!(Permission::version(&Permission::Allowed.encode()), 4);
        assert_eq!(Permission::version(&[1, 0, 0, 0, 1, 0, 0, 0]), 1);
        assert_eq!(Permission::version(&[9, 0]), 1);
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
            Packet::Hello {
                channel: 2,
                hook: HookVersion {
                    major: 1,
                    minor: 20,
                    patch: 3,
                },
            },
            Packet::State {
                script: "radio".into(),
                key: "volume".into(),
                value: vec![0; 800],
            },
            Packet::Cleared {
                script: "radio".into(),
                key: "volume".into(),
            },
            start(Kind::State, 801),
            start(Kind::Message, 262_144),
            Packet::Part { data: vec![7; 960] },
            Packet::Part { data: vec![7] },
            Packet::Weather(Record::from(&Weather::new(Conditions::RAIN))),
            Packet::Hold(Act::KartValue(KartValue::POWER, 0.5)),
            Packet::Release(Thing::Text(7)),
            Packet::Tone(3, TONE),
            Packet::Silence(3),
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
        let part = Packet::Part { data: vec![1; 960] };
        assert!(part.to_server().unwrap().len() <= 1000);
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
        let rain = Record::from(&Weather::new(Conditions::RAIN)).encode();
        for wrong in [
            &longer[..],
            &too_long_name,
            &too_much_data,
            &too_long_script,
            // A beginning of an unknown kind, of nothing, of what fits into one packet, of too much,
            // and one with something behind it
            &[8, 0, 0, 0, 2, 1, b's', 0, 0, 4, 0, 0],
            &[8, 0, 0, 0, 0, 1, b's', 0, 0, 0, 0, 0],
            &[8, 0, 0, 0, 0, 1, b's', 0, 0x20, 3, 0, 0],
            &[8, 0, 0, 0, 0, 1, b's', 0, 1, 0, 4, 0],
            &[8, 0, 0, 0, 0, 1, b's', 0, 0xFF, 0xFF, 0xFF, 0xFF],
            &[8, 0, 0, 0, 0, 1, b's', 0, 0, 4, 0, 0, 0],
            // Parts with nothing and with too much
            &[9, 0, 0, 0],
            &[&[9, 0, 0, 0][..], &[1; 961]].concat(),
            // Weather that is cut short, that has something behind it, and with a density of 0
            &[&[10, 0, 0, 0][..], &rain[..23]].concat(),
            &[&[10, 0, 0, 0][..], &rain, &[0]].concat(),
            &[&[10, 0, 0, 0][..], &rain[..12], &[0; 4], &rain[16..]].concat(),
            // Something held with more behind it, and a tone of no length
            &[11, 0, 0, 0, 2, 1, 0, 0, 0, 0],
            &[&[13, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0x80, 0x43][..], &[0; 8]].concat(),
            // A number that doesn't exist, one that is negative, and a text that isn't UTF-8
            &[15, 0, 0, 0, 1, b's'],
            &[0xFF, 0xFF, 0xFF, 0xFF, 1, b's'],
            &[2, 0, 0, 0, 2, 0xC3, 0x28],
            &[0xFF; 1000],
        ] {
            assert_eq!(Packet::from_player(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn a_permission_has_its_place_in_the_packet() {
        assert_eq!(Permission::Allowed.encode(), [4, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(Permission::Forbidden.encode(), [4, 0, 0, 0, 0, 0, 0, 0]);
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
