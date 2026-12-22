//! The chat. The game keeps its last lines in a ring; see `docs/research/engine-calls.md`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::{CString, c_char, c_int};

use krp_script_hook_sdk::{ChatLine, Color, Text};

use crate::vehicle::Refusal;
use crate::{ansi, game, state};

const LINES: usize = 0x6745A0;
const LINE_SIZE: usize = 264;
const LINE_COUNT: usize = 100;
/// The number that the newest line got.
const LAST_NUMBER: usize = 0x67B8E8;
const NAME_SIZE: usize = 100;
const TEXT_SIZE: usize = 152;

const ADD: usize = 0x7E880;
/// What the game does with a line that the player has typed.
const SEND: usize = 0x7DBF0;

#[derive(Default)]
struct Seen {
    /// The newest line that the scripts know
    last: u32,
    /// Lines that scripts have written since
    own: BTreeSet<u32>,
}

thread_local! {
    static SEEN: RefCell<Seen> = RefCell::default();
}

impl Seen {
    /// The numbers of the lines to tell, when `last` is the newest one.
    fn take_new(&mut self, last: u32) -> Vec<u32> {
        // The game may count anew
        let known = if last < self.last { 0 } else { self.last };
        let first = known.max(last.saturating_sub(LINE_COUNT as u32)) + 1;
        self.last = last;
        let own = std::mem::take(&mut self.own);
        (first..=last).filter(|line| !own.contains(line)).collect()
    }
}

fn last_number() -> u32 {
    // SAFETY: static data; the callers know that the game runs.
    unsafe { game::read(LAST_NUMBER) }
}

/// The lines in the ring with their numbers, the oldest first.
fn numbered() -> Vec<(u32, ChatLine)> {
    let mut lines: Vec<_> = (0..LINE_COUNT)
        .filter_map(|index| {
            // SAFETY: static data.
            let line: [u8; LINE_SIZE] = unsafe { game::read(LINES + LINE_SIZE * index) };
            let number = |offset: usize| {
                u32::from_le_bytes([0, 1, 2, 3].map(|byte: usize| line[offset + byte]))
            };
            let [red, green, blue, _] = number(0xFC)
                .to_le_bytes()
                .map(|part| f32::from(part) / 255.0);
            (number(0x104) != 0).then(|| {
                let text = ChatLine {
                    name: Text::from(ansi::text(&line[..NAME_SIZE]).as_str()),
                    text: Text::from(ansi::text(&line[NAME_SIZE..NAME_SIZE + TEXT_SIZE]).as_str()),
                    color: Color::rgb(red, green, blue),
                };
                (number(0x104), text)
            })
        })
        .collect();
    lines.sort_unstable_by_key(|(number, _)| *number);
    lines
}

/// The lines since the last time that no script has written.
pub fn watch() -> Vec<ChatLine> {
    if !game::is_hooked() {
        return vec![];
    }
    let last = last_number();
    let new = SEEN.with_borrow_mut(|seen| {
        if last == seen.last {
            vec![]
        } else {
            seen.take_new(last)
        }
    });
    if new.is_empty() {
        return vec![];
    }
    numbered()
        .into_iter()
        .filter(|(number, _)| new.contains(number))
        .map(|(_, line)| line)
        .collect()
}

pub fn lines() -> Vec<ChatLine> {
    if !state::has_sessions() {
        return vec![];
    }
    // SAFETY: static data.
    let count = unsafe { game::read::<i32>(0x67ACCC) }.max(0) as usize;
    let mut lines = numbered();
    // Those of an earlier session are still there, but don't count
    lines.drain(..lines.len().saturating_sub(count));
    lines.into_iter().map(|(_, line)| line).collect()
}

/// Notes what a function adds to the chat as the scripts' own.
fn as_own<R>(write: impl FnOnce() -> R) -> R {
    let before = last_number();
    let result = write();
    SEEN.with_borrow_mut(|seen| seen.own.extend(before + 1..=last_number()));
    result
}

/// A text for one of the game's fields.
fn encode(text: &str, size: usize) -> Result<CString, Refusal> {
    if text.chars().any(char::is_control) {
        return Err("a line of the chat can't have line breaks".into());
    }
    let encoded = ansi::encode(text);
    if encoded.as_bytes_with_nul().len() > size {
        return Err(Refusal::Failed(format!(
            "{text:?} is longer than {} characters",
            size - 1
        )));
    }
    Ok(encoded)
}

fn check_open() -> Result<(), Refusal> {
    if state::has_sessions() {
        Ok(())
    } else {
        Err("there is no session".into())
    }
}

pub fn show(name: &str, text: &str, color: Color) -> Result<(), Refusal> {
    let (name, text) = (encode(name, NAME_SIZE)?, encode(text, TEXT_SIZE)?);
    check_open()?;
    let part = |part: f32| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
    let color = u32::from_le_bytes([part(color.red), part(color.green), part(color.blue), 255]);
    as_own(|| {
        // SAFETY: the function copies two texts that fit its fields.
        unsafe {
            let add: unsafe extern "C" fn(*const c_char, *const c_char, u32) -> c_int =
                std::mem::transmute(game::base() + ADD);
            add(name.as_ptr(), text.as_ptr(), color);
        }
    });
    Ok(())
}

pub fn send(text: &str) -> Result<(), Refusal> {
    let text = encode(text, TEXT_SIZE)?;
    check_open()?;
    if text.is_empty() {
        return Err("there is nothing to send".into());
    }
    let failed = as_own(|| {
        // SAFETY: the function copies the text, which is as long as one that the player can type.
        unsafe {
            let send: unsafe extern "C" fn(*const c_char) -> c_int =
                std::mem::transmute(game::base() + SEND);
            send(text.as_ptr()) != 0
        }
    });
    if failed {
        return Err("the game didn't send this; its chat may say why".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_comes_once_and_own_ones_never() {
        let mut seen = Seen::default();
        assert_eq!(seen.take_new(3), [1, 2, 3]);
        assert!(seen.take_new(3).is_empty());
        seen.own.insert(5);
        assert_eq!(seen.take_new(6), [4, 6]);
        // More than the game keeps
        assert_eq!(seen.take_new(250).len(), 100);
        // A new count
        assert_eq!(seen.take_new(2), [1, 2]);
    }

    #[test]
    fn a_line_must_fit() {
        assert!(encode(&"x".repeat(151), TEXT_SIZE).is_ok());
        assert!(encode(&"x".repeat(152), TEXT_SIZE).is_err());
        assert!(encode("two\nlines", TEXT_SIZE).is_err());
        assert!(send("hello").is_err() && show("", "hello", Color::RED).is_err());
    }
}
