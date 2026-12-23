//! What server scripts do in the games of players without a script there: texts, tones, values of
//! the kart and hidden parts of the HUD. This is what they hold; [`messages`] tells the players'
//! hooks. Why, and where the limits are: `docs/decisions/0008-let-the-server-act-on-players.md`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use krp_script_hook_host::acts::{self, Act, Line, MOST_TEXTS, MOST_TONES, Thing};
use krp_script_hook_host::channel::{self, Packet};
use krp_script_hook_host::limit::Limit;
use krp_script_hook_host::scripts::Refusal;
use krp_script_hook_host::weather::check_range;
use krp_script_hook_sdk::server::abi::{ScreenText, ScriptId};
use krp_script_hook_sdk::server::{PlayerId, Tone};
use krp_script_hook_sdk::{HudPart, KartValue};

use crate::{messages, players};

const LONGEST_TIME: f32 = 86_400.0;
/// More than any packet takes, and enough for two of the largest
const ROOM_FOR_OTHERS: usize = 1024;

/// What a script calls something that it holds. A text has a name of the script's own.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Name {
    Text(String),
    KartValue(KartValue),
    HudPart(HudPart),
}

struct Held {
    script: ScriptId,
    /// One player, or all
    to: Option<PlayerId>,
    name: Name,
    act: Act,
    until: Option<Instant>,
}

impl Held {
    fn is(&self, script: ScriptId, to: Option<PlayerId>, name: &Name) -> bool {
        (self.script, self.to) == (script, to) && self.name == *name
    }

    /// Whether another script can't hold the same for these players.
    fn keeps(&self, script: ScriptId, to: Option<PlayerId>, name: &Name) -> bool {
        self.script != script
            && self.name == *name
            && !matches!(name, Name::Text(_))
            && (self.to.is_none() || to.is_none() || self.to == to)
    }

    fn is_text(&self) -> bool {
        matches!(self.name, Name::Text(_))
    }
}

#[derive(Default)]
struct Acts {
    held: Vec<Held>,
    /// Goes up with each change
    revision: u64,
    last_text: u32,
    /// The scripts that have stopped, whose tones end. Their numbers don't come again
    stopped: BTreeSet<ScriptId>,
}

impl Acts {
    fn hold(
        &mut self,
        script: ScriptId,
        to: Option<PlayerId>,
        name: Name,
        act: Act,
    ) -> Result<(), Refusal> {
        if let Some(other) = self.held.iter().find(|held| held.keeps(script, to, &name)) {
            return Err(Refusal::Taken(other.script));
        }
        match self.held.iter_mut().find(|held| held.is(script, to, &name)) {
            Some(held) if held.act == act => return Ok(()),
            Some(held) => held.act = act,
            None => self.held.push(Held {
                script,
                to,
                name,
                act,
                until: None,
            }),
        }
        self.revision += 1;
        Ok(())
    }

    /// Shows a text, or changes the one that has this name.
    fn show(
        &mut self,
        script: ScriptId,
        to: Option<PlayerId>,
        name: Name,
        line: Line,
        until: Option<Instant>,
    ) -> Result<(), Refusal> {
        let known = self.held.iter().find(|held| held.is(script, to, &name));
        let number = match known.map(|held| &held.act) {
            Some(Act::Text(number, _)) => *number,
            _ if self.has_all_texts(to) => {
                return Err(Refusal::Failed(format!(
                    "a player can have {MOST_TEXTS} texts at a time"
                )));
            }
            _ => {
                self.last_text = self.last_text.wrapping_add(1);
                self.last_text
            }
        };
        self.hold(script, to, name.clone(), Act::Text(number, line))?;
        if let Some(held) = self.held.iter_mut().find(|held| held.is(script, to, &name)) {
            held.until = until;
        }
        Ok(())
    }

    /// Whether this player, or any player, can't have another text.
    fn has_all_texts(&self, to: Option<PlayerId>) -> bool {
        let count = |to: Option<PlayerId>| {
            let texts = self.held.iter().filter(|held| held.is_text());
            texts.filter(|held| held.to == to).count()
        };
        let most = match to {
            Some(_) => count(to),
            None => {
                let players: BTreeSet<_> = self.held.iter().filter_map(|held| held.to).collect();
                let counts = players.into_iter().map(|player| count(Some(player)));
                counts.max().unwrap_or(0)
            }
        };
        count(None) + most >= MOST_TEXTS
    }

    /// Lets all go that doesn't stay.
    fn retain(&mut self, stays: impl Fn(&Held) -> bool) {
        let before = self.held.len();
        self.held.retain(stays);
        if self.held.len() != before {
            self.revision += 1;
        }
    }

    /// What a player's hook has to hold. What is for one player goes before what is for all.
    fn of(&self, player: PlayerId) -> BTreeMap<Thing, Act> {
        let own = |held: &&Held| held.to == Some(player);
        let for_all = self.held.iter().filter(|held| {
            let mut all = self.held.iter();
            held.to.is_none() && !all.any(|other| other.is(held.script, Some(player), &held.name))
        });
        let all = for_all.chain(self.held.iter().filter(own));
        all.map(|held| (held.act.thing(), held.act.clone()))
            .collect()
    }
}

/// What a player's hook has been told.
#[derive(Debug)]
pub struct Told {
    acts: BTreeMap<Thing, Act>,
    /// The revision of what is held that it knows all of
    revision: Option<u64>,
    /// So that something that always changes doesn't keep the others waiting
    last: Option<Thing>,
    limit: Limit,
    /// The tones that play now: whose, and when each ends
    tones: Vec<(ScriptId, Instant)>,
}

impl Default for Told {
    fn default() -> Self {
        Self {
            acts: BTreeMap::new(),
            revision: None,
            last: None,
            limit: Limit::sending_acts(),
            tones: vec![],
        }
    }
}

impl Told {
    /// The packets that are missing until the hook holds what it should. First what ends, as a hook
    /// takes only so many texts.
    fn missing(&self, wanted: &BTreeMap<Thing, Act>) -> Vec<Packet> {
        let ended = self.acts.keys().filter(|thing| !wanted.contains_key(thing));
        let changed = wanted
            .iter()
            .filter(|(thing, act)| self.acts.get(thing) != Some(act));
        let (before, after): (Vec<_>, Vec<_>) =
            changed.partition(|(thing, _)| Some(**thing) <= self.last);
        ended
            .map(|thing| Packet::Release(*thing))
            .chain(
                after
                    .into_iter()
                    .chain(before)
                    .map(|(_, act)| Packet::Hold(act.clone())),
            )
            .collect()
    }

    /// Whether the player's connection has room for this packet. Counts it if it goes.
    fn send(
        &mut self,
        now: Instant,
        packet: &Packet,
        transmit: &mut impl FnMut(&Packet) -> bool,
    ) -> bool {
        let size = packet.to_server().map_or(0, |data| data.len());
        self.limit.has_room(now, size) && transmit(packet) && self.limit.take(now, size)
    }

    /// Tells the hook what has changed, as much as may go now. Returns whether it knows all.
    fn update(
        &mut self,
        now: Instant,
        wanted: &BTreeMap<Thing, Act>,
        mut transmit: impl FnMut(&Packet) -> bool,
    ) -> bool {
        for packet in self.missing(wanted) {
            if !self.send(now, &packet, &mut transmit) {
                return false;
            }
            match packet {
                Packet::Release(thing) => {
                    self.acts.remove(&thing);
                }
                Packet::Hold(act) => {
                    self.last = Some(act.thing());
                    self.acts.insert(act.thing(), act);
                }
                _ => {}
            }
        }
        true
    }

    /// Plays a tone, or says why not.
    pub fn play(
        &mut self,
        now: Instant,
        script: ScriptId,
        tone: &Tone,
        mut transmit: impl FnMut(&Packet) -> bool,
    ) -> Result<(), String> {
        self.tones.retain(|(_, end)| *end > now);
        if self.tones.len() >= MOST_TONES {
            return Err(format!("{MOST_TONES} tones play already"));
        }
        // Room for the longest text stays free, so that endless tones don't keep it waiting
        if !self.limit.has_room(now, ROOM_FOR_OTHERS) {
            return Err("the scripts have sent too much".into());
        }
        if !self.send(now, &Packet::Tone(script, *tone), &mut transmit) {
            return Err("the game can't send it".into());
        }
        let end = now + Duration::from_secs_f32(tone.seconds);
        self.tones.push((script, end));
        Ok(())
    }

    /// Ends the tones of scripts that have stopped.
    fn silence(
        &mut self,
        now: Instant,
        stopped: &BTreeSet<ScriptId>,
        mut transmit: impl FnMut(&Packet) -> bool,
    ) {
        let playing = self.tones.iter().filter(|(_, end)| *end > now);
        let scripts: BTreeSet<_> = playing.map(|(script, _)| *script).collect();
        for script in scripts.intersection(stopped) {
            if self.send(now, &Packet::Silence(*script), &mut transmit) {
                self.tones.retain(|(owner, _)| owner != script);
            }
        }
    }
}

thread_local! {
    static ACTS: RefCell<Acts> = RefCell::default();
}

fn change<R>(change: impl FnOnce(&mut Acts) -> R) -> R {
    ACTS.with_borrow_mut(change)
}

/// Fails if something can't be for this player now.
fn check_target(to: Option<PlayerId>) -> Result<(), String> {
    match to {
        Some(player) => {
            players::check_joined(player)?;
            messages::check_acts(player)
        }
        None => Ok(()),
    }
}

/// # Safety
///
/// The text must be valid during the call.
pub unsafe fn show_text(
    script: ScriptId,
    to: Option<PlayerId>,
    name: String,
    text: &ScreenText,
) -> Result<(), Refusal> {
    channel::check_text_name(&name)?;
    let line = Line {
        at: text.at,
        size: text.size,
        font: text.font,
        align: text.align,
        color: text.color,
        // SAFETY: as the caller says.
        text: unsafe { text.text.read() },
    };
    line.check()?;
    let until = if text.seconds == f32::INFINITY {
        None
    } else {
        check_range(text.seconds, 0.0..=LONGEST_TIME)?;
        Some(Instant::now() + Duration::from_secs_f32(text.seconds))
    };
    check_target(to)?;
    change(|acts| acts.show(script, to, Name::Text(name), line, until))
}

pub fn hold_kart_value(
    script: ScriptId,
    to: Option<PlayerId>,
    value: KartValue,
    amount: f32,
) -> Result<(), Refusal> {
    hold(
        script,
        to,
        Name::KartValue(value),
        Act::KartValue(value, amount),
    )
}

pub fn hide_hud(script: ScriptId, to: Option<PlayerId>, part: HudPart) -> Result<(), Refusal> {
    hold(script, to, Name::HudPart(part), Act::HideHud(part))
}

fn hold(script: ScriptId, to: Option<PlayerId>, name: Name, act: Act) -> Result<(), Refusal> {
    act.check()?;
    check_target(to)?;
    change(|acts| acts.hold(script, to, name, act))
}

pub fn release(script: ScriptId, to: Option<PlayerId>, name: &Name) {
    change(|acts| acts.retain(|held| !held.is(script, to, name)));
}

pub fn play_tone(script: ScriptId, to: Option<PlayerId>, tone: &Tone) -> Result<(), Refusal> {
    acts::check_tone(tone)?;
    check_target(to)?;
    Ok(messages::play_tone(script, to, tone)?)
}

/// A script doesn't run any more.
pub fn forget(script: ScriptId) {
    change(|acts| {
        acts.stopped.insert(script);
        acts.retain(|held| held.script != script);
    });
}

/// A player isn't there any more.
pub fn leave(player: PlayerId) {
    change(|acts| acts.retain(|held| held.to != Some(player)));
}

/// Takes away the texts whose time is over.
pub fn frame(now: Instant) {
    change(|acts| acts.retain(|held| held.until.is_none_or(|until| now < until)));
}

/// Tells a player's hook what has changed since the last time.
pub fn tell(
    now: Instant,
    player: PlayerId,
    told: &mut Told,
    mut transmit: impl FnMut(&Packet) -> bool,
) {
    if !told.tones.is_empty() {
        let stopped = ACTS.with_borrow(|acts| acts.stopped.clone());
        told.silence(now, &stopped, &mut transmit);
    }
    // The list isn't borrowed while the game sends, as that may crash
    let changed = ACTS.with_borrow(|acts| {
        (told.revision != Some(acts.revision)).then(|| (acts.revision, acts.of(player)))
    });
    if let Some((revision, wanted)) = changed
        && told.update(now, &wanted, transmit)
    {
        told.revision = Some(revision);
    }
}

#[cfg(test)]
mod tests {
    use krp_script_hook_sdk::{Align, Color, Font, Point};

    use super::*;

    const MAX: PlayerId = PlayerId(11);
    const ZOE: PlayerId = PlayerId(12);
    const POWER: Name = Name::KartValue(KartValue::POWER);

    fn power(amount: f32) -> Act {
        Act::KartValue(KartValue::POWER, amount)
    }

    fn line(text: &str) -> Line {
        Line {
            at: Point::default(),
            size: 48.0,
            font: Font::NORMAL,
            align: Align::LEFT,
            color: Color::WHITE,
            text: text.into(),
        }
    }

    fn show(acts: &mut Acts, to: Option<PlayerId>, name: &str, text: &str) -> Result<(), Refusal> {
        acts.show(1, to, Name::Text(name.into()), line(text), None)
    }

    fn texts(acts: &Acts, player: PlayerId) -> Vec<String> {
        let texts = acts.of(player).into_values().filter_map(|act| match act {
            Act::Text(_, line) => Some(line.text),
            _ => None,
        });
        texts.collect()
    }

    #[test]
    fn what_is_for_one_player_goes_before_what_is_for_all() {
        let mut acts = Acts::default();
        acts.hold(1, None, POWER, power(0.5)).unwrap();
        acts.hold(1, Some(MAX), POWER, power(0.9)).unwrap();
        show(&mut acts, None, "title", "all").unwrap();
        show(&mut acts, Some(MAX), "title", "Max").unwrap();
        let of = |acts: &Acts, player| {
            let power = acts.of(player).remove(&Thing::KartValue(KartValue::POWER));
            (power, texts(acts, player))
        };
        assert_eq!(of(&acts, MAX), (Some(power(0.9)), vec!["Max".into()]));
        assert_eq!(of(&acts, ZOE), (Some(power(0.5)), vec!["all".into()]));
        acts.retain(|held| held.to != Some(MAX));
        assert_eq!(of(&acts, MAX), (Some(power(0.5)), vec!["all".into()]));
    }

    #[test]
    fn the_first_script_keeps_a_value_for_all_whom_it_is_for() {
        let mut acts = Acts::default();
        acts.hold(1, Some(MAX), POWER, power(0.5)).unwrap();
        let taken = Err(Refusal::Taken(1));
        assert_eq!(acts.hold(2, Some(MAX), POWER, power(1.0)), taken);
        assert_eq!(acts.hold(2, None, POWER, power(1.0)), taken);
        assert_eq!(acts.hold(2, Some(ZOE), POWER, power(1.0)), Ok(()));
        assert_eq!(
            acts.hold(1, None, POWER, power(1.0)),
            Err(Refusal::Taken(2))
        );
        acts.retain(|held| held.script != 1);
        assert_eq!(acts.hold(2, None, POWER, power(1.0)), Ok(()));
    }

    #[test]
    fn texts_of_two_scripts_may_have_the_same_name() {
        let mut acts = Acts::default();
        show(&mut acts, None, "title", "one").unwrap();
        let name = Name::Text("title".into());
        acts.show(2, None, name, line("two"), None).unwrap();
        assert_eq!(texts(&acts, MAX), ["one", "two"]);
    }

    #[test]
    fn a_player_has_at_most_16_texts() {
        let mut acts = Acts::default();
        for index in 0..10 {
            show(&mut acts, None, &index.to_string(), "all").unwrap();
        }
        for index in 0..6 {
            show(&mut acts, Some(MAX), &format!("own {index}"), "Max").unwrap();
        }
        assert!(show(&mut acts, Some(MAX), "one more", "Max").is_err());
        assert!(show(&mut acts, None, "one more", "all").is_err());
        // One that is there can still change
        assert_eq!(show(&mut acts, None, "3", "changed"), Ok(()));
        assert_eq!(show(&mut acts, Some(ZOE), "one more", "Zoë"), Ok(()));
        assert_eq!(texts(&acts, MAX).len(), 16);
    }

    /// Tells a hook what it has to hold, and returns the packets.
    fn update(told: &mut Told, now: Instant, acts: &Acts) -> Vec<Packet> {
        let mut sent = vec![];
        told.update(now, &acts.of(MAX), |packet| {
            sent.push(packet.clone());
            true
        });
        sent
    }

    #[test]
    fn a_hook_is_told_each_change_once() {
        let (mut acts, mut told, now) = (Acts::default(), Told::default(), Instant::now());
        acts.hold(1, None, POWER, power(0.5)).unwrap();
        assert_eq!(update(&mut told, now, &acts), [Packet::Hold(power(0.5))]);
        assert_eq!(update(&mut told, now, &acts), []);
        acts.hold(1, None, POWER, power(0.6)).unwrap();
        acts.hold(1, None, POWER, power(0.7)).unwrap();
        assert_eq!(update(&mut told, now, &acts), [Packet::Hold(power(0.7))]);
        acts.retain(|_| false);
        let release = Packet::Release(Thing::KartValue(KartValue::POWER));
        assert_eq!(update(&mut told, now, &acts), [release]);
        assert_eq!(update(&mut told, now, &acts), []);
    }

    #[test]
    fn what_the_game_refuses_to_send_is_tried_again() {
        let (mut acts, mut told, now) = (Acts::default(), Told::default(), Instant::now());
        acts.hold(1, None, POWER, power(0.5)).unwrap();
        assert!(!told.update(now, &acts.of(MAX), |_| false));
        assert_eq!(update(&mut told, now, &acts), [Packet::Hold(power(0.5))]);
    }

    #[test]
    fn something_that_always_changes_does_not_keep_the_rest_waiting() {
        let (mut acts, mut told, start) = (Acts::default(), Told::default(), Instant::now());
        let long = |frame: u64| format!("{frame:0>200}");
        let mut bytes = 0;
        for name in ["a", "b", "c"] {
            show(&mut acts, None, name, &long(0)).unwrap();
        }
        let mut told_of = BTreeSet::new();
        for frame in 0..1000 {
            for name in ["a", "b", "c"] {
                show(&mut acts, None, name, &long(frame)).unwrap();
            }
            for packet in update(&mut told, start + Duration::from_millis(10 * frame), &acts) {
                bytes += packet.to_server().unwrap().len();
                if let Packet::Hold(act) = packet
                    && frame > 500
                {
                    told_of.insert(act.thing());
                }
            }
        }
        assert_eq!(told_of.len(), 3);
        // 4 KiB at once, and 4 KiB per second for 10 seconds
        assert!((35_000..45_056).contains(&bytes), "{bytes}");
    }

    #[test]
    fn eight_tones_play_at_a_time() {
        let (mut told, now) = (Told::default(), Instant::now());
        let tone = Tone::new(440.0, 1.0);
        let mut play = |now| told.play(now, 1, &tone, |_| true).is_ok();
        assert_eq!((0..20).filter(|_| play(now)).count(), 8);
        assert!(play(now + Duration::from_secs(2)));
    }

    #[test]
    fn tones_end_with_their_script() {
        let (mut told, now) = (Told::default(), Instant::now());
        for script in [1, 1, 2] {
            let tone = Tone::new(440.0, 5.0);
            told.play(now, script, &tone, |_| true).unwrap();
        }
        let mut sent = vec![];
        // The game can't send it at first
        for can_send in [false, true, true] {
            told.silence(now, &BTreeSet::from([1, 7]), |packet| {
                sent.push(packet.clone());
                can_send
            });
        }
        assert_eq!(sent, [Packet::Silence(1), Packet::Silence(1)]);
        assert_eq!(told.tones.len(), 1);
    }

    #[test]
    fn endless_tones_do_not_keep_the_rest_waiting() {
        let (mut acts, mut told, start) = (Acts::default(), Told::default(), Instant::now());
        let tone = Tone::new(440.0, 0.02);
        for frame in 0..1000 {
            let now = start + Duration::from_millis(5 * frame);
            let _ = told.play(now, 1, &tone, |_| true);
        }
        show(&mut acts, None, "title", &"a".repeat(200)).unwrap();
        let now = start + Duration::from_secs(5);
        assert_eq!(update(&mut told, now, &acts).len(), 1);
    }
}
