//! What a server may do in a player's game without a script there. Why, and where the limits are:
//! `docs/decisions/0008-let-the-server-act-on-players.md`.
//!
//! The server hook checks it for its scripts, and the player's hook checks the same again, as what
//! a server sends can be anything.

use krp_script_hook_sdk::server::Tone;
use krp_script_hook_sdk::{Align, Color, Font, HudPart, KartValue, Point};

use crate::channel::{put_text, take_text};
use crate::kart;
use crate::weather::check_range;

/// The most texts that a player has on the screen at a time, of all scripts together.
pub const MOST_TEXTS: usize = 16;
/// The most tones that play at a time.
pub const MOST_TONES: usize = 8;
/// The most bytes that a text may have.
pub const MOST_TEXT: usize = 200;

/// Something that a server can hold in a player's game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Thing {
    /// A text, by the number that the server hook gave it
    Text(u32),
    KartValue(KartValue),
    /// Held means hidden
    HudPart(HudPart),
}

/// A text on the screen. Its place goes from 0 to 1, as the server doesn't know the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: Point,
    pub size: f32,
    pub font: Font,
    pub align: Align,
    pub color: Color,
    pub text: String,
}

/// What a server holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Text(u32, Line),
    KartValue(KartValue, f32),
    HideHud(HudPart),
}

impl Line {
    pub fn check(&self) -> Result<(), String> {
        let size = self.text.len();
        if size > MOST_TEXT {
            return Err(format!("the text has {size} bytes, more than {MOST_TEXT}"));
        }
        if self.text.trim().is_empty() {
            return Err("the text is empty".into());
        }
        if self.text.contains(char::is_control) {
            return Err("the text has line breaks or other control characters in it".into());
        }
        if !Font::ALL.contains(&self.font) {
            return Err(format!("there is no {:?}", self.font));
        }
        if !Align::ALL.contains(&self.align) {
            return Err(format!("there is no {:?}", self.align));
        }
        check_range(self.size, 10.0..=200.0)?;
        let Color {
            red,
            green,
            blue,
            alpha,
        } = self.color;
        for part in [self.at.x, self.at.y, red, green, blue, alpha] {
            check_range(part, 0.0..=1.0)?;
        }
        Ok(())
    }
}

/// Fails if the player's hook can't play this tone.
pub fn check_tone(tone: &Tone) -> Result<(), String> {
    check_range(tone.frequency, 50.0..=5000.0)?;
    check_range(tone.seconds, 0.02..=5.0)?;
    check_range(tone.volume, 0.0..=1.0)
}

fn check_hud(part: HudPart) -> Result<(), String> {
    if HudPart::ALL.contains(&part) {
        return Ok(());
    }
    Err(format!("there is no {part:?}"))
}

impl Act {
    const TEXT: u8 = 0;
    const KART_VALUE: u8 = 1;
    const HUD_PART: u8 = 2;

    pub fn thing(&self) -> Thing {
        match self {
            Self::Text(number, _) => Thing::Text(*number),
            Self::KartValue(value, _) => Thing::KartValue(*value),
            Self::HideHud(part) => Thing::HudPart(*part),
        }
    }

    /// Fails if a server can't hold this.
    pub fn check(&self) -> Result<(), String> {
        match self {
            Self::Text(_, line) => line.check(),
            Self::KartValue(value, amount) => kart::check_held(*value, *amount),
            Self::HideHud(part) => check_hud(*part),
        }
    }

    /// The thing, and then how it is held.
    pub(crate) fn encode(&self, content: &mut Vec<u8>) -> Result<(), String> {
        self.check()?;
        self.thing().encode(content);
        match self {
            Self::Text(_, line) => {
                let Line {
                    at,
                    size,
                    font,
                    align,
                    color,
                    text,
                } = line;
                put_numbers(content, &[at.x, at.y, *size]);
                content.extend(font.0.to_le_bytes());
                content.extend(align.0.to_le_bytes());
                put_numbers(content, &[color.red, color.green, color.blue, color.alpha]);
                put_text(content, text);
            }
            Self::KartValue(_, amount) => put_numbers(content, &[*amount]),
            Self::HideHud(_) => {}
        }
        Ok(())
    }

    /// `None` if a server can't hold this.
    pub(crate) fn decode(rest: &mut &[u8]) -> Option<Self> {
        let act = match Thing::decode(rest)? {
            Thing::Text(number) => {
                let [x, y, size] = take_numbers(rest)?;
                let (font, align) = (Font(take_int(rest)?), Align(take_int(rest)?));
                let [red, green, blue, alpha] = take_numbers(rest)?;
                let line = Line {
                    at: Point { x, y },
                    size,
                    font,
                    align,
                    color: Color::rgb(red, green, blue).alpha(alpha),
                    text: take_text(rest, MOST_TEXT)?,
                };
                Self::Text(number, line)
            }
            Thing::KartValue(value) => {
                let [amount] = take_numbers(rest)?;
                Self::KartValue(value, amount)
            }
            Thing::HudPart(part) => Self::HideHud(part),
        };
        act.check().ok()?;
        Some(act)
    }
}

impl Thing {
    pub(crate) fn encode(self, content: &mut Vec<u8>) {
        let (kind, number) = match self {
            Self::Text(number) => (Act::TEXT, number as i32),
            Self::KartValue(value) => (Act::KART_VALUE, value.0),
            Self::HudPart(part) => (Act::HUD_PART, part.0),
        };
        content.push(kind);
        content.extend(number.to_le_bytes());
    }

    pub(crate) fn decode(rest: &mut &[u8]) -> Option<Self> {
        let kind = *rest.split_off_first()?;
        let number = take_int(rest)?;
        Some(match kind {
            Act::TEXT => Self::Text(number as u32),
            Act::KART_VALUE => Self::KartValue(KartValue(number)),
            Act::HUD_PART => Self::HudPart(HudPart(number)),
            _ => return None,
        })
    }
}

pub(crate) fn encode_tone(tone: &Tone, content: &mut Vec<u8>) -> Result<(), String> {
    check_tone(tone)?;
    put_numbers(content, &[tone.frequency, tone.seconds, tone.volume]);
    Ok(())
}

pub(crate) fn decode_tone(rest: &mut &[u8]) -> Option<Tone> {
    let [frequency, seconds, volume] = take_numbers(rest)?;
    let tone = Tone {
        frequency,
        seconds,
        volume,
    };
    check_tone(&tone).ok()?;
    Some(tone)
}

fn put_numbers(content: &mut Vec<u8>, numbers: &[f32]) {
    for number in numbers {
        content.extend(number.to_le_bytes());
    }
}

fn take_int(rest: &mut &[u8]) -> Option<i32> {
    Some(i32::from_le_bytes(*rest.split_off(..4)?.as_array()?))
}

fn take_numbers<const N: usize>(rest: &mut &[u8]) -> Option<[f32; N]> {
    let mut numbers = [0.0; N];
    for number in &mut numbers {
        *number = f32::from_bits(take_int(rest)? as u32);
    }
    Some(numbers)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Line {
        Line {
            at: Point { x: 0.5, y: 0.25 },
            size: 48.0,
            font: Font::BOLD,
            align: Align::CENTER,
            color: Color::WHITE,
            text: text.into(),
        }
    }

    fn arrives(act: &Act) -> Option<Act> {
        let mut content = vec![];
        act.encode(&mut content).unwrap();
        let rest = &mut &content[..];
        let act = Act::decode(rest);
        assert!(rest.is_empty());
        act
    }

    #[test]
    fn what_a_server_holds_arrives_as_it_was() {
        for act in [
            Act::Text(u32::MAX, line("Grün!")),
            Act::Text(1, line(&"x".repeat(200))),
            Act::KartValue(KartValue::POWER, 0.5),
            Act::HideHud(HudPart::NAMES),
        ] {
            assert_eq!(arrives(&act), Some(act));
        }
    }

    #[test]
    fn a_held_value_has_its_place_in_the_packet() {
        let mut content = vec![];
        let act = Act::KartValue(KartValue::POWER, 0.5);
        act.encode(&mut content).unwrap();
        assert_eq!(content, [1, 102, 0, 0, 0, 0, 0, 0, 0x3F]);
    }

    #[test]
    fn what_a_server_can_not_hold_is_dropped() {
        let changed = |change: fn(&mut Line)| {
            let mut line = line("hi");
            change(&mut line);
            Act::Text(1, line)
        };
        for wrong in [
            changed(|line| line.text.clear()),
            changed(|line| line.text = " ".into()),
            changed(|line| line.text = "two\nlines".into()),
            changed(|line| line.text = "x".repeat(201)),
            changed(|line| line.size = 5000.0),
            changed(|line| line.size = f32::NAN),
            changed(|line| line.at.x = 1.5),
            changed(|line| line.at.y = f32::NEG_INFINITY),
            changed(|line| line.color.alpha = f32::NAN),
            changed(|line| line.font = Font(9)),
            changed(|line| line.align = Align(-1)),
            // Nothing would bring the fuel back
            Act::KartValue(KartValue::FUEL, 1.0),
            Act::KartValue(KartValue(999), 1.0),
            Act::KartValue(KartValue::POWER, f32::NAN),
            Act::KartValue(KartValue::POWER, -1.0),
            Act::KartValue(KartValue::KARTS, 0.5),
            Act::HideHud(HudPart(9)),
        ] {
            assert!(wrong.check().is_err(), "{wrong:?}");
            assert!(wrong.encode(&mut vec![]).is_err(), "{wrong:?}");
        }
        // As a changed server sends them
        let nan = f32::NAN.to_le_bytes();
        for wrong in [
            &[&[1, 102, 0, 0, 0][..], &nan].concat()[..],
            &[1, 0, 0, 0, 0, 0, 0, 0, 0x3F],
            &[2, 9, 0, 0, 0],
            &[3, 0, 0, 0, 0],
            &[1, 102, 0, 0, 0, 0, 0],
            &[],
        ] {
            assert_eq!(Act::decode(&mut &wrong[..]), None, "{wrong:?}");
        }
    }

    #[test]
    fn a_tone_has_limits() {
        let tone = |frequency, seconds, volume| Tone {
            frequency,
            seconds,
            volume,
        };
        assert_eq!(check_tone(&tone(440.0, 0.5, 1.0)), Ok(()));
        for wrong in [
            tone(20_000.0, 0.5, 1.0),
            tone(440.0, 60.0, 1.0),
            tone(440.0, 0.0, 1.0),
            tone(440.0, 0.5, 2.0),
            tone(f32::NAN, 0.5, 1.0),
        ] {
            assert!(check_tone(&wrong).is_err(), "{wrong:?}");
        }
    }
}
