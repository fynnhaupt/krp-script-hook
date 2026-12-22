//! The commands the probe takes, one per line. Quotes keep words with spaces together.

use crate::memory::{Type, number};

/// The controls the probe can override: engine calls 494–498 in their order, then 508.
pub const CONTROLS: [&str; 6] = [
    "steer",
    "throttle",
    "brake",
    "front-brake",
    "clutch",
    "tuck",
];
pub const TUCK: usize = 5;

#[derive(Debug, PartialEq)]
pub enum Command {
    /// Drive out of the pit.
    Start,
    /// Back to the pit.
    ToPit,
    /// Leave the session from the pit, which closes the game.
    Leave,
    /// Close the game from anywhere.
    Quit,
    /// Save a screenshot into a folder. Refused if the game started minimized.
    Shot(String),
    /// Save the picture as last shown, with what plugins drew over it, as a BMP file in the
    /// probe's folder: `picture <file>`.
    Picture(String),
    /// Press and release a key in the game's window, by its virtual-key code: `key 0x77` for F8.
    /// Only the window's messages get it, not DirectInput.
    Key(u16),
    /// Type text into the game's window: `type some text`.
    Type(String),
    /// Log the state once.
    State,
    /// Log the state every so many milliseconds; `0` stops.
    Watch(u64),
    /// Override a control (index into [`CONTROLS`]), or hand it back with `None`.
    Control(usize, Option<f64>),
    /// Log values: `peek <address> <type> [count]`. For addresses see [`crate::memory::address`],
    /// for types [`Type::parse`].
    Peek(String, Type, usize),
    /// Write a value: `poke <address> <type> <value>`.
    Poke(String, Vec<u8>),
    /// Save raw memory into a file in the probe's folder: `dump <address> <size> <file>`.
    Dump(String, usize, String),
    /// Log values again and again: `sample <ms> <address> <type> [count]`, `0` ms for every
    /// frame. Several can run; `sample off` stops them all.
    Sample(Option<(u64, String, Type, usize)>),
    /// Make an engine call and log its result: `engine <id> [argument]…`, see [`Argument`]. Wrong
    /// arguments crash the game: many calls write their result through a pointer.
    Engine(i32, Vec<Argument>),
    /// Call a function and log its result: `call <address> [argument]…`.
    Call(String, Vec<Argument>),
    /// Log the next calls of an engine call with their arguments, as the game sent them before
    /// any override: `trace <id> <count>`.
    Trace(usize, u32),
    /// Log how often each engine call came since the last time.
    Counts,
    /// Go on with the rest of the commands after so many milliseconds.
    Wait(u64),
    /// Write a value before every frame: `hold <address> <type> <value>`; `hold off` ends all.
    Hold(Option<(String, Vec<u8>)>),
    /// Replace an argument each time the game makes an engine call: `set <id> <number>
    /// <argument>`, counted from 1 after the id; `set off` ends all.
    Set(Option<(usize, usize, Argument)>),
    /// Run a command after each time the game makes an engine call, and before its next one:
    /// `after <id> <command>`; `after off` ends all. Only the first run is logged.
    After(Option<(usize, String)>),
    /// Log the data of a plugin callback, by name, or of `all` but the ones sent every frame.
    /// `off` stops.
    Callbacks(String),
}

/// An argument for a call. The callee gets it both as an integer and as a float register.
#[derive(Debug, PartialEq)]
pub enum Argument {
    /// `5`, `i:0x10`: an integer. `f:1.5`: a `double`, which is what engine calls take.
    /// `f32:1.5`: a `float`, for functions.
    Value(u64),
    /// `s:text`
    Text(String),
    /// `p:<address>`
    Address(String),
    /// `v:<address>`: the `i32` found there, such as a handle
    Read(String),
    /// `floats:1,0,0`: a buffer with these `float`s
    Floats(Vec<f32>),
    /// `out:64`: a zeroed buffer of that size, logged after the call.
    Out(usize),
}

impl Argument {
    fn parse(text: &str) -> Option<Self> {
        let Some((kind, value)) = text.split_once(':') else {
            return Some(Self::Value(number(text)? as u64));
        };
        Some(match kind {
            "i" => Self::Value(number(value)? as u64),
            "f" => Self::Value(value.parse::<f64>().ok()?.to_bits()),
            "f32" => Self::Value(value.parse::<f32>().ok()?.to_bits().into()),
            "s" => Self::Text(value.to_owned()),
            "p" => Self::Address(value.to_owned()),
            "v" => Self::Read(value.to_owned()),
            "floats" => Self::Floats(
                value
                    .split(',')
                    .map(|float| float.parse().ok())
                    .collect::<Option<_>>()?,
            ),
            "out" => Self::Out(size(value)?),
            _ => return None,
        })
    }
}

/// More than any struct in the game; keeps a typo from filling the memory.
const MAX_SIZE: usize = 0x100_0000;

fn size(text: &str) -> Option<usize> {
    let size = usize::try_from(number(text)?).ok()?;
    (1..=MAX_SIZE).contains(&size).then_some(size)
}

fn words(line: &str) -> Option<Vec<String>> {
    let mut words = vec![];
    let mut word = None::<String>;
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            ' ' if !quoted => words.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    (!quoted).then_some(words)
}

impl Command {
    pub fn parse(line: &str) -> Option<Self> {
        let (name, arg) = match line.trim().split_once(' ') {
            Some((name, arg)) => (name, arg.trim()),
            None => (line.trim(), ""),
        };
        if let Some(index) = CONTROLS.iter().position(|control| *control == name) {
            return match arg {
                "off" => Some(Self::Control(index, None)),
                value => {
                    let value: f64 = value.parse().ok()?;
                    value
                        .is_finite()
                        .then_some(Self::Control(index, Some(value)))
                }
            };
        }
        match (name, arg) {
            ("after", "off") => Some(Self::After(None)),
            ("after", rest) => {
                let (id, command) = rest.split_once(' ')?;
                // `after` holds a lock that another `after` would need
                if matches!(Self::parse(command)?, Self::After(_)) {
                    return None;
                }
                Some(Self::After(Some((id.parse().ok()?, command.to_owned()))))
            }
            ("start", "") => Some(Self::Start),
            ("to-pit", "") => Some(Self::ToPit),
            ("leave", "") => Some(Self::Leave),
            ("quit", "") => Some(Self::Quit),
            ("state", "") => Some(Self::State),
            ("shot", folder) if !folder.is_empty() => Some(Self::Shot(folder.to_owned())),
            ("type", text) if !text.is_empty() => Some(Self::Type(text.to_owned())),
            ("watch", ms) => ms.parse().ok().map(Self::Watch),
            _ => Self::parse_words(line),
        }
    }

    fn parse_words(line: &str) -> Option<Self> {
        let words = words(line)?;
        let words: Vec<_> = words.iter().map(String::as_str).collect();
        let arguments = |words: &[&str]| -> Option<Vec<_>> {
            words.iter().map(|word| Argument::parse(word)).collect()
        };
        let count = |rest: &[&str]| match rest {
            [] => Some(1),
            [count] => size(count),
            _ => None,
        };
        Some(match words[..] {
            ["peek", address, kind, ref rest @ ..] => {
                Self::Peek(address.to_owned(), Type::parse(kind)?, count(rest)?)
            }
            ["poke", address, kind, value] => {
                Self::Poke(address.to_owned(), Type::parse(kind)?.encode(value)?)
            }
            ["dump", address, bytes, file] if !file.contains(['/', '\\', ':']) => {
                Self::Dump(address.to_owned(), size(bytes)?, file.to_owned())
            }
            ["picture", file] if !file.contains(['/', '\\', ':']) => Self::Picture(file.to_owned()),
            ["key", code] => Self::Key(u8::try_from(number(code)?).ok()?.into()),
            ["sample", "off"] => Self::Sample(None),
            ["sample", ms, address, kind, ref rest @ ..] => Self::Sample(Some((
                ms.parse().ok()?,
                address.to_owned(),
                Type::parse(kind)?,
                count(rest)?,
            ))),
            ["engine", id, ref rest @ ..] => Self::Engine(id.parse().ok()?, arguments(rest)?),
            ["call", address, ref rest @ ..] => Self::Call(address.to_owned(), arguments(rest)?),
            ["trace", id, count] => Self::Trace(id.parse().ok()?, count.parse().ok()?),
            ["wait", ms] => Self::Wait(ms.parse().ok()?),
            ["hold", "off"] => Self::Hold(None),
            ["hold", address, kind, value] => Self::Hold(Some((
                address.to_owned(),
                Type::parse(kind)?.encode(value)?,
            ))),
            ["set", "off"] => Self::Set(None),
            ["set", id, number, argument] => Self::Set(Some((
                id.parse().ok()?,
                number.parse().ok()?,
                Argument::parse(argument)?,
            ))),
            ["counts"] => Self::Counts,
            ["callbacks", name] => Self::Callbacks(name.to_owned()),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_are_set_and_handed_back() {
        assert_eq!(
            Command::parse("throttle 1.0"),
            Some(Command::Control(1, Some(1.0)))
        );
        assert_eq!(
            Command::parse("steer -0.5"),
            Some(Command::Control(0, Some(-0.5)))
        );
        assert_eq!(Command::parse("steer off"), Some(Command::Control(0, None)));
    }

    #[test]
    fn folders_may_hold_spaces() {
        assert_eq!(
            Command::parse(r"shot C:\a folder\shots"),
            Some(Command::Shot(r"C:\a folder\shots".to_owned()))
        );
    }

    #[test]
    fn calls_take_arguments_of_every_kind() {
        assert_eq!(
            Command::parse(r#"engine 822 -1 f:0.5 "s:two words" p:kart+4 out:0x10"#),
            Some(Command::Engine(
                822,
                vec![
                    Argument::Value(u64::MAX),
                    Argument::Value(0.5_f64.to_bits()),
                    Argument::Text("two words".to_owned()),
                    Argument::Address("kart+4".to_owned()),
                    Argument::Out(16),
                ]
            ))
        );
    }

    #[test]
    fn a_command_can_follow_an_engine_call() {
        assert_eq!(
            Command::parse("after 66 engine 5"),
            Some(Command::After(Some((66, "engine 5".to_owned()))))
        );
        assert_eq!(Command::parse("after 66 fly"), None);
        assert_eq!(Command::parse("after 66 after off"), None);
    }

    #[test]
    fn a_count_may_be_left_out() {
        assert_eq!(
            Command::parse("peek slot+4 i32"),
            Some(Command::Peek("slot+4".to_owned(), Type::I32, 1))
        );
    }

    #[test]
    fn malformed_commands_are_refused() {
        for line in [
            "",
            "fly",
            "throttle",
            "throttle full",
            "steer NaN",
            "shot",
            "watch",
            "start now",
            "peek 0x10",
            "peek 0x10 u128",
            "peek 0x10 i32 0",
            r"dump 0x10 4 ..\file",
            r"picture ..\file",
            "key F8",
            "key 0x100",
            "type",
            "engine x",
            "engine 5 x:1",
            "engine 5 floats:1,x",
            "wait",
            "set 176 1",
            r#"engine 5 "s:open"#,
        ] {
            assert_eq!(Command::parse(line), None, "{line:?}");
        }
    }
}
