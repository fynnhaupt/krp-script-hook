//! What the server does in this game without a script here: texts, tones, values of the player's
//! kart and hidden parts of the HUD. Why, and where the limits are:
//! `docs/decisions/0008-let-the-server-act-on-players.md`.
//!
//! What a server sends can be anything. The [channel](krp_script_hook_host::channel) has checked
//! each value; here is how many there can be, and how often they can change.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use krp_script_hook_host::acts::{Act, Line, MOST_TEXTS, MOST_TONES, Thing};
use krp_script_hook_host::channel::Packet;
use krp_script_hook_host::limit::Limit;
use krp_script_hook_sdk::abi::{ScriptId, Str};
use krp_script_hook_sdk::server::Tone;
use krp_script_hook_sdk::{Playback, Point, SCREEN_HEIGHT, Shape};

use crate::{log, screen, sounds, state, vehicle, view};

/// The owner of what the server holds, among the scripts. It gives way to them, and no script has
/// this number.
pub const SERVER: ScriptId = 0;

/// The player reads in the log what the server does, but it can't fill the disk. So many lines are
/// for texts and tones, and as many for the kart and the HUD, so that the first can't hide those.
const MOST_LINES: u32 = 200;
/// After this time a change of what is held already is worth another line.
const LINE_PAUSE: Duration = Duration::from_secs(10);

/// The sound of all tones: a sine, which plays faster or slower and in a loop.
const PITCH: f32 = 440.0;
/// A whole number of samples for each wave, so that the ends fit together
const RATE: u32 = 44_000;
/// Several tones and the game's own sounds together shouldn't be too loud
const LOUDNESS: f32 = 0.25;
/// A tone that stops at once clicks.
const FADE: f32 = 0.05;

struct Playing {
    /// Which of the server's scripts plays it
    script: u32,
    number: u32,
    tone: Tone,
    until: Instant,
}

struct Acts {
    held: BTreeMap<Thing, Act>,
    limit: Limit,
    /// How many lines the log has of texts and tones, and of the rest
    lines: [u32; 2],
    /// When the last line of each thing came
    logged: BTreeMap<Thing, Instant>,
    has_played: bool,
    tones: Vec<(u32, Tone)>,
    /// The scripts whose tones end
    silenced: BTreeSet<u32>,
}

impl Default for Acts {
    fn default() -> Self {
        Self {
            held: BTreeMap::new(),
            limit: Limit::receiving_acts(),
            lines: [0; 2],
            logged: BTreeMap::new(),
            has_played: false,
            tones: vec![],
            silenced: BTreeSet::new(),
        }
    }
}

fn is_text(thing: &Thing) -> bool {
    matches!(thing, Thing::Text(_))
}

fn describe(act: &Act) -> String {
    match act {
        Act::Text(_, line) => format!("shows the text \"{}\"", line.text),
        Act::KartValue(value, amount) => format!("holds {value:?} of your kart at {amount}"),
        Act::HideHud(part) => format!("hides {part:?} of the HUD"),
    }
}

impl Acts {
    /// Takes what the server has sent. `size` is that of the packet.
    fn receive(&mut self, now: Instant, packet: Packet, size: usize) {
        if !self.limit.take(now, size) {
            return;
        }
        match packet {
            Packet::Hold(act) => self.hold(now, act),
            Packet::Release(thing) => {
                if let Some(act) = self.held.remove(&thing) {
                    self.logged.remove(&thing);
                    self.log(is_text(&thing), &format!("no longer {}", describe(&act)));
                }
            }
            Packet::Tone(script, tone) => {
                if !std::mem::replace(&mut self.has_played, true) {
                    self.log(true, "plays tones");
                }
                if self.tones.len() < MOST_TONES {
                    self.tones.push((script, tone));
                }
            }
            // Only those that play can end, so more numbers than that don't count
            Packet::Silence(script) if self.silenced.len() < MOST_TONES => {
                self.tones.retain(|(owner, _)| *owner != script);
                self.silenced.insert(script);
            }
            _ => {}
        }
    }

    fn hold(&mut self, now: Instant, act: Act) {
        let thing = act.thing();
        if is_text(&thing)
            && !self.held.contains_key(&thing)
            && self.held.keys().filter(|thing| is_text(thing)).count() >= MOST_TEXTS
        {
            return;
        }
        let logged = self.logged.get(&thing);
        if logged.is_none_or(|last| now >= *last + LINE_PAUSE) {
            self.logged.insert(thing, now);
            self.log(is_text(&thing), &describe(&act));
        }
        self.held.insert(thing, act);
    }

    /// Ends everything but the limits, as a changed server can bring this about in every frame.
    fn close(&mut self) {
        if !self.held.is_empty() {
            self.log(false, "no longer holds anything in this game");
        }
        *self = Self {
            limit: std::mem::replace(&mut self.limit, Limit::receiving_acts()),
            lines: self.lines,
            ..Self::default()
        };
    }

    fn log(&mut self, is_text_or_tone: bool, text: &str) {
        let lines = &mut self.lines[usize::from(is_text_or_tone)];
        *lines += 1;
        if *lines <= MOST_LINES {
            log::info(format!("the server {text}"));
        } else if *lines == MOST_LINES + 1 {
            let what = if is_text_or_tone {
                "texts and tones"
            } else {
                "changes to the kart and the HUD"
            };
            log::warning(format!("more {what} of the server are not in this log"));
        }
    }
}

/// What the server has in this game now.
#[derive(Default)]
struct Applied {
    things: BTreeSet<Thing>,
    /// The sound that all tones play, once there was one
    sound: Option<u32>,
    playing: Vec<Playing>,
}

thread_local! {
    static ACTS: RefCell<Acts> = RefCell::default();
    static APPLIED: RefCell<Applied> = RefCell::default();
}

/// Takes what the server has sent. It counts from the next frame on.
pub fn receive(packet: Packet, size: usize) {
    ACTS.with_borrow_mut(|acts| acts.receive(Instant::now(), packet, size));
}

/// The player isn't in the session any more, or the server can't act on his game.
pub fn close() {
    ACTS.with_borrow_mut(Acts::close);
}

/// The player isn't on the server any more. The next one begins with all its limits.
pub fn leave() {
    close();
    ACTS.take();
}

/// After the scripts, which go first: whatever one of them has let go is the server's again.
pub fn frame() {
    let (held, tones, silenced) = ACTS.with_borrow_mut(|acts| {
        let held: Vec<_> = acts.held.values().cloned().collect();
        let tones = std::mem::take(&mut acts.tones);
        (held, tones, std::mem::take(&mut acts.silenced))
    });
    let mut applied = APPLIED.take();
    let now_held = held.iter().map(Act::thing).collect();
    for thing in applied.things.difference(&now_held) {
        release(*thing);
    }
    applied.things = now_held;
    for act in &held {
        hold(act);
    }
    let is_over = state::connection() != state::Connection::Joined;
    applied.end_tones(|playing| silenced.contains(&playing.script));
    if is_over {
        applied.end_tones(|_| true);
    } else {
        applied.play(Instant::now(), &tones);
    }
    APPLIED.set(applied);
}

/// Fails while a script has it, and while the player has no kart that can have it. The next frame
/// tries it again.
fn hold(act: &Act) {
    match act {
        Act::Text(_, line) => draw(line),
        Act::KartValue(value, amount) => {
            if let Some((kart, _)) = state::player_vehicle() {
                let _ = vehicle::set_value(SERVER, kart, *value, *amount);
            }
        }
        Act::HideHud(part) => {
            let _ = view::hold_hud(SERVER, *part, false);
        }
    }
}

fn release(thing: Thing) {
    match thing {
        // Is there only for one frame
        Thing::Text(_) => {}
        Thing::KartValue(value) => vehicle::release_everywhere(SERVER, value),
        Thing::HudPart(part) => view::release_hud(SERVER, part),
    }
}

fn draw(line: &Line) {
    let shape = Shape::Text {
        at: Point {
            x: line.at.x * screen::width(),
            y: line.at.y * SCREEN_HEIGHT,
        },
        size: line.size,
        font: line.font,
        align: line.align,
        color: line.color,
        text: Str::new(&line.text),
    };
    // SAFETY: the text lives until the call returns.
    unsafe { screen::draw(SERVER, &shape) };
}

/// How a tone sounds with this much time left.
fn playback(tone: &Tone, left: Duration) -> Playback {
    Playback {
        volume: tone.volume * (left.as_secs_f32() / FADE).min(1.0),
        pitch: tone.frequency / PITCH,
        ..Playback::default()
    }
    .looped()
}

fn sine() -> Vec<f32> {
    let wave = |sample: u32| {
        let turns = sample as f32 * PITCH / RATE as f32;
        LOUDNESS * (turns.fract() * std::f32::consts::TAU).sin()
    };
    (0..RATE).map(wave).collect()
}

impl Applied {
    fn end_tones(&mut self, fits: impl Fn(&Playing) -> bool) {
        for playing in self.playing.extract_if(.., |playing| fits(playing)) {
            sounds::stop(SERVER, playing.number);
        }
    }

    fn play(&mut self, now: Instant, new: &[(u32, Tone)]) {
        self.end_tones(|playing| playing.until <= now);
        for playing in &self.playing {
            let left = playing.until.saturating_duration_since(now);
            if left.as_secs_f32() < FADE {
                let playback = playback(&playing.tone, left);
                sounds::change_playing(SERVER, playing.number, &playback);
            }
        }
        for (script, tone) in new {
            if self.playing.len() >= MOST_TONES {
                return;
            }
            if self.sound.is_none() {
                self.sound = sounds::create(SERVER, &sine(), RATE, 1).ok();
            }
            let length = Duration::from_secs_f32(tone.seconds);
            if let Some(sound) = self.sound
                && let Ok(number) = sounds::play(SERVER, sound, &playback(tone, length))
            {
                self.playing.push(Playing {
                    script: *script,
                    number,
                    tone: *tone,
                    until: now + length,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use krp_script_hook_sdk::{Align, Color, Font, HudPart, KartValue};

    use super::*;

    fn text(number: u32) -> Act {
        let line = Line {
            at: Point::default(),
            size: 48.0,
            font: Font::NORMAL,
            align: Align::LEFT,
            color: Color::WHITE,
            text: "hi".into(),
        };
        Act::Text(number, line)
    }

    #[test]
    fn a_changed_server_can_not_show_endless_texts() {
        let (mut acts, now) = (Acts::default(), Instant::now());
        for number in 0..1000 {
            acts.receive(now, Packet::Hold(text(number)), 60);
        }
        assert_eq!(acts.held.len(), 16);
        // Other things still have room, and so has a text for one that goes
        acts.receive(now, Packet::Hold(Act::HideHud(HudPart::NAMES)), 9);
        acts.receive(now, Packet::Release(Thing::Text(3)), 9);
        acts.receive(now, Packet::Hold(text(5000)), 60);
        assert_eq!(acts.held.len(), 17);
        assert!(acts.held.contains_key(&Thing::Text(5000)));
    }

    #[test]
    fn a_changed_server_can_not_send_endlessly() {
        let (mut acts, now) = (Acts::default(), Instant::now());
        for amount in 0..100_000_u32 {
            let act = Act::KartValue(KartValue::BALLAST, amount as f32);
            acts.receive(now, Packet::Hold(act), 100);
        }
        let ballast = &acts.held[&Thing::KartValue(KartValue::BALLAST)];
        // 440 KiB of 132 bytes each
        let last = Act::KartValue(KartValue::BALLAST, 3412.0);
        assert_eq!(*ballast, last);
        let tone = Tone::new(440.0, 1.0);
        let later = now + Duration::from_secs(60);
        for _ in 0..100 {
            acts.receive(later, Packet::Tone(1, tone), 20);
        }
        assert_eq!(acts.tones.len(), 8);
        for script in 0..100 {
            acts.receive(later, Packet::Silence(script), 8);
        }
        assert_eq!((acts.tones.len(), acts.silenced.len()), (0, 8));
    }

    #[test]
    fn the_log_does_not_grow_without_end() {
        let (mut acts, start) = (Acts::default(), Instant::now());
        let hold = |acts: &mut Acts, seconds, amount| {
            let act = Act::KartValue(KartValue::POWER, amount);
            acts.receive(start + Duration::from_secs(seconds), Packet::Hold(act), 13);
        };
        hold(&mut acts, 0, 0.5);
        hold(&mut acts, 1, 0.6);
        assert_eq!(acts.lines, [1, 0]);
        hold(&mut acts, 11, 0.7);
        assert_eq!(acts.lines, [2, 0]);
        // What ends and begins again is always worth a line
        acts.receive(
            start,
            Packet::Release(Thing::KartValue(KartValue::POWER)),
            9,
        );
        hold(&mut acts, 12, 0.7);
        assert_eq!(acts.lines, [4, 0]);
    }

    #[test]
    fn a_changed_server_can_not_end_the_limits() {
        let (mut acts, now) = (Acts::default(), Instant::now());
        for _ in 0..100_000 {
            acts.receive(now, Packet::Hold(Act::HideHud(HudPart::DASH)), 100);
            acts.close();
            assert!(acts.held.is_empty() && acts.logged.is_empty());
        }
        // 440 KiB of 132 bytes each, with a line for the beginning and one for the end
        assert_eq!(acts.lines, [2 * 3413, 0]);
    }

    #[test]
    fn a_tone_fades_out() {
        let tone = Tone::new(880.0, 1.0);
        let volume = |millis| playback(&tone, Duration::from_millis(millis)).volume;
        assert_eq!([volume(1000), volume(50)], [1.0, 1.0]);
        assert!((volume(25) - 0.5).abs() < 1e-3);
        assert_eq!(playback(&tone, Duration::ZERO).pitch, 2.0);
    }

    #[test]
    fn what_the_server_hides_a_script_can_still_have() {
        receive(Packet::Hold(Act::HideHud(HudPart::DASH)), 9);
        frame();
        assert_eq!(view::hold_hud(1, HudPart::DASH, true), Ok(()));
        frame();
        let taken = Err(vehicle::Refusal::Taken(1));
        assert_eq!(view::hold_hud(SERVER, HudPart::DASH, false), taken);
        assert_eq!(view::hold_hud(2, HudPart::DASH, false), taken);
        view::release_hud(1, HudPart::DASH);
        frame();
        // The server has it again, until the player leaves
        assert!(view::is_held_by(SERVER, HudPart::DASH));
        close();
        frame();
        assert!(!view::is_held_by(SERVER, HudPart::DASH));
    }
}
