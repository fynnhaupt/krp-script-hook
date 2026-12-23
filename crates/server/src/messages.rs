//! Messages between a server script and the script of the same name in a player's game, its
//! counterpart. How they travel: `docs/research/network.md`, "Data of a script".
//!
//! A player's hook says which scripts run there, and the server hook answers if it runs a script of
//! that name. It keeps only those names, so a changed hook can't fill its memory.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_int;
use std::rc::Rc;
use std::time::Instant;

use krp_script_hook_host::channel::{self, Kind, Packet};
use krp_script_hook_host::inbox::Inbox;
use krp_script_hook_host::limit::Limit;
use krp_script_hook_host::outbox::{Outbox, Sending};
use krp_script_hook_host::weather::Record;
use krp_script_hook_host::{game, log, scripts};
use krp_script_hook_sdk::server::abi::{Bytes, Call, Message, ScriptId, Str};
use krp_script_hook_sdk::server::{Event, HookVersion, Player, PlayerId, Tone};

use crate::acts::{self, Told};
use crate::{packets, players, state, weather};

/// Engine call: reads what a client has sent
const READ: c_int = 800;

/// A player whose hook has said something.
struct Guest {
    /// The scripts that run there and here
    runs: BTreeSet<String>,
    /// The version of the hook and of its channel, which an older hook doesn't say
    hook: Option<HookVersion>,
    channel: i32,
    outbox: Outbox,
    inbox: Inbox,
    receiving: Limit,
    /// The scripts among them that have just begun, whose shared state still has to be sent
    fresh: BTreeSet<String>,
    /// The scripts that have stopped here, which the player's hook still has to be told
    stopped: Vec<String>,
    /// Has sent too much, which is logged once
    is_flooding: bool,
    /// The log says that the hook is older
    is_known_as_old: bool,
    /// The weather that the hook was told last
    weather: Option<Record>,
    /// What the hook knows of what scripts hold there
    told: Told,
}

impl Default for Guest {
    fn default() -> Self {
        Self {
            runs: BTreeSet::new(),
            hook: None,
            channel: channel::FIRST_VERSION,
            outbox: Outbox::default(),
            inbox: Inbox::default(),
            receiving: Limit::receiving(),
            fresh: BTreeSet::new(),
            stopped: vec![],
            is_flooding: false,
            is_known_as_old: false,
            weather: None,
            told: Told::default(),
        }
    }
}

/// A message of a script, before it is known who gets it.
struct Outgoing<'a> {
    script: &'a str,
    name: &'a str,
    data: &'a Rc<[u8]>,
    /// Its packet, if it fits into one
    packet: Option<(i32, Vec<u8>)>,
}

/// Whom a message is for. Each stands for himself, or one player could keep a message from all others.
#[derive(Debug, Default, PartialEq, Eq)]
struct Receivers {
    ready: Vec<PlayerId>,
    /// The scripts have sent too much to them
    full: Vec<PlayerId>,
    /// Their hooks don't know messages of this size
    old: Vec<PlayerId>,
    /// It goes to these later by itself
    later: Vec<PlayerId>,
}

impl Receivers {
    /// Sends to those who are ready, and fails if somebody doesn't get it.
    fn send(self, mut send: impl FnMut(PlayerId) -> bool) -> Result<(), String> {
        let mut refused = self.ready;
        refused.retain(|player| !send(*player));
        let reasons: Vec<_> = [
            (
                self.full,
                "the scripts have sent too much to them, try again later",
            ),
            (refused, "the game didn't send it"),
            (
                self.old,
                "their krp-script-hook is too old for a message of this size",
            ),
        ]
        .into_iter()
        .filter(|(players, _)| !players.is_empty())
        .map(|(players, reason)| {
            let numbers: Vec<_> = players.iter().map(|player| player.0.to_string()).collect();
            format!(
                "it didn't go to the players with these numbers: {} ({reason})",
                numbers.join(", ")
            )
        })
        .collect();
        if reasons.is_empty() {
            return Ok(());
        }
        Err(reasons.join("; "))
    }
}

/// Those who have joined.
#[derive(Default)]
struct Guests(BTreeMap<PlayerId, Guest>);

impl Guests {
    /// Takes what a player has sent, and returns it if it is news for the script it names.
    fn receive(
        &mut self,
        now: Instant,
        from: PlayerId,
        data: &[u8],
        is_running: impl Fn(&str) -> bool,
    ) -> Option<Packet> {
        let guest = self.0.entry(from).or_default();
        if !guest.receiving.take(now, data.len()) {
            if !std::mem::replace(&mut guest.is_flooding, true) {
                log::warning(format!(
                    "the scripts of the player with the number {} send too much, and what is too \
                     much is dropped",
                    from.0
                ));
            }
            // Something of it may be missing now
            guest.inbox.clear();
            return None;
        }
        let packet = match Packet::from_player(data)? {
            Packet::Part { data } => guest.inbox.part(now, &data)?,
            packet => packet,
        };
        let is_news = match &packet {
            Packet::Runs { script } => {
                let is_new = is_running(script) && guest.runs.insert(script.clone());
                if is_new {
                    guest.fresh.insert(script.clone());
                }
                is_new
            }
            Packet::Stopped { script } => {
                guest.outbox.forget(script);
                guest.inbox.forget(script);
                guest.fresh.remove(script);
                guest.runs.remove(script)
            }
            Packet::Message { script, .. } => guest.runs.contains(script),
            Packet::Hello { channel, hook } => {
                guest.channel = *channel;
                let is_first = guest.hook.replace(*hook).is_none();
                is_first && channel::knows_acts(*channel)
            }
            Packet::Start {
                kind,
                script,
                name,
                size,
            } => {
                guest.inbox.clear();
                if *kind == Kind::Message && guest.runs.contains(script) {
                    let (script, name) = (script.clone(), name.clone());
                    guest.inbox.start(now, *kind, script, name, *size);
                }
                false
            }
            // Only the server has state and weather, and only it acts on others
            Packet::State { .. }
            | Packet::Cleared { .. }
            | Packet::Part { .. }
            | Packet::Weather(_)
            | Packet::Hold(_)
            | Packet::Release(_)
            | Packet::Tone(..)
            | Packet::Silence(_) => false,
        };
        is_news.then_some(packet)
    }

    fn runs(&self, player: PlayerId, script: &str) -> bool {
        let guest = self.0.get(&player);
        guest.is_some_and(|guest| guest.runs.contains(script))
    }

    /// Who gets a message: one player, or all who run the counterpart. Counts it for each of them.
    fn send(
        &mut self,
        now: Instant,
        to: Option<PlayerId>,
        message: &Outgoing,
    ) -> Result<Receivers, String> {
        let Outgoing {
            script,
            name,
            data,
            packet,
        } = message;
        let size = packet.as_ref();
        let size = size.map(|(number, content)| size_of_val(number) + content.len());
        let mut receivers = Receivers::default();
        for (id, guest) in &mut self.0 {
            if to.is_some_and(|player| player != *id) || !guest.runs.contains(*script) {
                continue;
            }
            if packet.is_none() && !channel::knows_state_and_parts(guest.channel) {
                receivers.old.push(*id);
                continue;
            }
            let list = match guest.outbox.message(now, script, name, data, size) {
                Sending::Now => &mut receivers.ready,
                Sending::Waits => &mut receivers.later,
                Sending::Refused => &mut receivers.full,
            };
            list.push(*id);
        }
        if receivers == Receivers::default() {
            return Err(match to {
                Some(player) => {
                    format!(
                        "the player with the number {} doesn't run {script}",
                        player.0
                    )
                }
                None => format!("no player runs {script}"),
            });
        }
        Ok(receivers)
    }

    /// Takes out the scripts that don't run here any more, and returns whose hooks have to be told.
    fn take_stopped(&mut self, is_running: impl Fn(&str) -> bool) -> Vec<(PlayerId, String)> {
        let mut stopped = vec![];
        for (id, guest) in &mut self.0 {
            let gone = guest.runs.extract_if(.., |script| !is_running(script));
            for script in gone {
                guest.outbox.forget(&script);
                guest.inbox.forget(&script);
                guest.fresh.remove(&script);
                guest.stopped.push(script);
            }
            stopped.extend(guest.stopped.drain(..).map(|script| (*id, script)));
        }
        stopped
    }

    /// Fails if a script can't act on this player's game.
    fn check_acts(&self, player: PlayerId) -> Result<(), String> {
        let hook = self.0.get(&player).and_then(|guest| guest.hook);
        let is_reached = |guest: &Guest| channel::knows_acts(guest.channel);
        match hook {
            Some(_) if self.0.get(&player).is_some_and(is_reached) => Ok(()),
            Some(hook) => Err(format!(
                "the krp-script-hook {hook} of the player with the number {} is too old for this",
                player.0
            )),
            None => Err(format!(
                "the player with the number {} has no krp-script-hook that knows this, or it hasn't \
                 said so yet",
                player.0
            )),
        }
    }

    /// Whose hooks have to be told this weather.
    fn without_weather(&self, weather: Record) -> Vec<PlayerId> {
        let guests = self.0.iter();
        guests
            .filter(|(_, guest)| {
                channel::knows_weather(guest.channel) && guest.weather != Some(weather)
            })
            .map(|(id, _)| *id)
            .collect()
    }

    /// A value of a script has changed for one player, or for all. `is_there` tells whether a
    /// player has one now.
    fn change_state(
        &mut self,
        now: Instant,
        to: Option<PlayerId>,
        script: &str,
        key: &str,
        is_there: impl Fn(PlayerId) -> bool,
    ) {
        for (id, guest) in &mut self.0 {
            if to.is_none_or(|player| player == *id)
                && guest.runs.contains(script)
                && channel::knows_state_and_parts(guest.channel)
            {
                guest.outbox.state(now, script, key, is_there(*id));
            }
        }
    }
}

thread_local! {
    static GUESTS: RefCell<Guests> = RefCell::default();
}

/// Takes what a client has sent, if it comes from a hook. Returns whether it does: the game must
/// not handle it then.
pub fn receive(client: c_int) -> bool {
    let (mut kind, mut size) = (0_i32, 0_i32);
    let mut data = [0_u8; packets::MOST_DATA];
    // SAFETY: the server handles the event on its main thread, so it is hooked. The data has room,
    // as larger data has been refused.
    let failed = unsafe {
        let data = data.as_mut_ptr();
        game::engine()(READ, client, &raw mut kind, &raw mut size, data)
    };
    if failed != 0 || kind != channel::KIND {
        return false;
    }
    let player = PlayerId(client);
    // Who hasn't joined can't be told to a script
    if !players::is_joined(player) {
        return true;
    }
    // A hook says who it is also where scripts are off, as it still gets the weather
    let is_running = |script: &str| crate::allows_player_scripts() && scripts::is_running(script);
    let data = &data[..(size.max(0) as usize).min(packets::MOST_DATA)];
    let packet =
        GUESTS.with_borrow_mut(|guests| guests.receive(Instant::now(), player, data, is_running));
    if let Some(packet) = packet
        && let Some(player) = players::joined(player)
    {
        handle(player, packet);
    }
    true
}

/// Tells the script what its counterpart has sent, or that it runs or has stopped.
fn handle(player: Player, packet: Packet) {
    match packet {
        Packet::Runs { script } => {
            let answer = Packet::Runs {
                script: script.clone(),
            };
            if !transmit(player.id, &answer) {
                log::error(format!(
                    "the player with the number {} can't be told that {script} runs here",
                    player.id.0
                ));
            }
            tell(script, Event::CounterpartStarted(player));
        }
        Packet::Stopped { script } => tell(script, Event::CounterpartStopped(player)),
        Packet::Message { script, name, data } => tell_later(script, player, name, data),
        // Of one that can be acted on
        Packet::Hello { .. } => scripts::event_later(Event::HookReady(player)),
        // The others are only between the hooks
        _ => {}
    }
}

/// Lets a player who has just begun to run scripts have their shared state. This comes before the
/// scripts know of him, so it goes before all that they send him then. Once per frame, as a changed
/// hook can say that a script runs as often as it likes.
fn send_state(player: PlayerId) {
    let fresh = GUESTS.with_borrow_mut(|guests| {
        let guest = guests.0.get_mut(&player)?;
        let fresh = std::mem::take(&mut guest.fresh);
        if channel::knows_state_and_parts(guest.channel) || fresh.is_empty() {
            return Some(fresh);
        }
        if !std::mem::replace(&mut guest.is_known_as_old, true) {
            log::warning(format!(
                "the player with the number {} has an older version of krp-script-hook: scripts get \
                 no shared state there, and no messages of more than {} bytes",
                player.0,
                channel::MOST_DATA
            ));
        }
        None
    });
    for script in fresh.unwrap_or_default() {
        for key in state::keys(&script, player) {
            tell_state(&script, Some(player), &key);
        }
    }
}

/// A value of a script's shared state has changed for a player, or for all. It goes in the next
/// frame.
pub fn tell_state(script: &str, to: Option<PlayerId>, key: &str) {
    GUESTS.with_borrow_mut(|guests| {
        guests.change_state(Instant::now(), to, script, key, |player| {
            state::value(script, player, key).is_some()
        });
    });
}

/// Gives a script a message in the next frame.
pub fn tell_later(script: String, player: Player, name: String, data: Vec<u8>) {
    scripts::tell_later(script, move |id| {
        let message = Message {
            player,
            name: Str::new(&name),
            data: Bytes::new(&data),
        };
        scripts::call(id, Call::Message, &message);
    });
}

fn tell(script: String, event: Event) {
    scripts::tell_later(script, move |id| {
        scripts::call(id, Call::Event, &event);
    });
}

/// Sends a packet to a player's hook. Returns whether the game took it.
fn transmit(player: PlayerId, packet: &Packet) -> bool {
    packet
        .encode()
        .is_ok_and(|(number, content)| crate::send_data(player.0, number, &content))
}

/// A player isn't there any more.
pub fn leave(player: &Player) {
    let guest = GUESTS.with_borrow_mut(|guests| guests.0.remove(&player.id));
    for script in guest.unwrap_or_default().runs {
        tell(script, Event::CounterpartStopped(*player));
    }
    state::leave(player.id);
    acts::leave(player.id);
}

/// Tells the players of server scripts that have crashed, and sends what waits.
pub fn frame() {
    state::frame();
    let stopped = GUESTS.with_borrow_mut(|guests| guests.take_stopped(scripts::is_running));
    for (player, script) in stopped {
        // The script's state would stay there, so the next frame tries it again if the game refuses
        if !transmit(
            player,
            &Packet::Stopped {
                script: script.clone(),
            },
        ) {
            GUESTS.with_borrow_mut(|guests| {
                if let Some(guest) = guests.0.get_mut(&player) {
                    guest.stopped.push(script);
                }
            });
        }
    }
    let now = Instant::now();
    let players: Vec<_> = GUESTS.with_borrow_mut(|guests| {
        for guest in guests.0.values_mut() {
            guest.inbox.expire(now);
        }
        guests.0.keys().copied().collect()
    });
    acts::frame(now);
    for player in players {
        send_state(player);
        send_waiting(now, player);
        send_acts(now, player);
    }
    weather::frame(now);
    if let Some(weather) = weather::for_players() {
        send_weather(weather);
    }
}

/// Tells the hooks of the players the weather of now. The game itself uses a new one only from the
/// next session on.
fn send_weather(weather: Record) {
    for player in GUESTS.with_borrow(|guests| guests.without_weather(weather)) {
        if transmit(player, &Packet::Weather(weather)) {
            GUESTS.with_borrow_mut(|guests| {
                if let Some(guest) = guests.0.get_mut(&player) {
                    guest.weather = Some(weather);
                }
            });
        }
    }
}

/// Sends a player what waits. The list isn't borrowed while the game sends, as that may crash.
fn send_waiting(now: Instant, player: PlayerId) {
    let outbox = |guests: &mut Guests| Some(std::mem::take(&mut guests.0.get_mut(&player)?.outbox));
    let Some(mut outbox) = GUESTS.with_borrow_mut(outbox) else {
        return;
    };
    outbox.send(
        now,
        |script, key| state::value(script, player, key),
        |packet| transmit(player, packet),
    );
    GUESTS.with_borrow_mut(|guests| {
        if let Some(guest) = guests.0.get_mut(&player) {
            guest.outbox = outbox;
        }
    });
}

/// Lets something go to a player's hook, if it can be acted on. It isn't borrowed while the game
/// sends, as that may crash.
fn with_told<R>(player: PlayerId, run: impl FnOnce(&mut Told) -> R) -> Option<R> {
    let mut told = GUESTS.with_borrow_mut(|guests| {
        guests.check_acts(player).ok()?;
        Some(std::mem::take(&mut guests.0.get_mut(&player)?.told))
    })?;
    let result = run(&mut told);
    GUESTS.with_borrow_mut(|guests| {
        if let Some(guest) = guests.0.get_mut(&player) {
            guest.told = told;
        }
    });
    Some(result)
}

/// Tells a player's hook what scripts hold there now.
fn send_acts(now: Instant, player: PlayerId) {
    with_told(player, |told| {
        acts::tell(now, player, told, |packet| transmit(player, packet));
    });
}

/// Fails if a script can't act on this player's game.
pub fn check_acts(player: PlayerId) -> Result<(), String> {
    GUESTS.with_borrow(|guests| guests.check_acts(player))
}

/// Plays a tone for one player, or for all who can hear it.
pub fn play_tone(script: ScriptId, to: Option<PlayerId>, tone: &Tone) -> Result<(), String> {
    let players: Vec<_> = match to {
        Some(player) => vec![player],
        None => GUESTS.with_borrow(|guests| guests.0.keys().copied().collect()),
    };
    let now = Instant::now();
    let tried: Vec<_> = players
        .into_iter()
        .filter_map(|player| {
            let plays = with_told(player, |told| {
                told.play(now, script, tone, |packet| transmit(player, packet))
            })?;
            Some(plays.map_err(|error| format!("player {} doesn't hear it: {error}", player.0)))
        })
        .collect();
    if tried.is_empty() {
        return Err("no player has a krp-script-hook that knows this".into());
    }
    let errors: Vec<_> = tried.into_iter().filter_map(Result::err).collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(", "))
    }
}

pub fn runs_counterpart(id: ScriptId, player: PlayerId) -> bool {
    let script = scripts::name(id);
    GUESTS.with_borrow(|guests| guests.runs(player, &script))
}

/// The version of a player's hook, if it has said it.
pub fn hook_version(player: PlayerId) -> Option<HookVersion> {
    GUESTS.with_borrow(|guests| guests.0.get(&player)?.hook)
}

/// Sends a message of a script to its counterpart in one player's game, or in all of them.
pub fn send(id: ScriptId, to: Option<PlayerId>, name: String, data: Vec<u8>) -> Result<(), String> {
    let script = scripts::name(id);
    let packet = channel::message(&script, &name, &data)?;
    let packet = packet.map(|packet| packet.encode()).transpose()?;
    let shared = data.into();
    if let Some(player) = to {
        players::check_joined(player)?;
    }
    let message = Outgoing {
        script: &script,
        name: &name,
        data: &shared,
        packet,
    };
    let receivers = GUESTS.with_borrow_mut(|guests| guests.send(Instant::now(), to, &message))?;
    receivers.send(|player| {
        let packet = message.packet.as_ref();
        packet.is_some_and(|(number, content)| crate::send_data(player.0, *number, content))
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use krp_script_hook_sdk::{Conditions, Weather};

    use super::*;

    const MAX: PlayerId = PlayerId(11);
    const ZOE: PlayerId = PlayerId(12);

    fn runs(script: &str) -> Packet {
        Packet::Runs {
            script: script.into(),
        }
    }

    fn message(script: &str, data: &[u8]) -> Packet {
        Packet::Message {
            script: script.into(),
            name: "text".into(),
            data: data.into(),
        }
    }

    fn ready(players: &[PlayerId]) -> Receivers {
        Receivers {
            ready: players.to_vec(),
            ..Receivers::default()
        }
    }

    /// Lets a player's hook send to a server that runs the script `radio`.
    fn receive(guests: &mut Guests, from: PlayerId, packet: &Packet) -> Option<Packet> {
        let data = packet.to_server().unwrap();
        guests.receive(Instant::now(), from, &data, |script| script == "radio")
    }

    /// A message of the script `radio` with so many bytes.
    fn send(guests: &mut Guests, to: Option<PlayerId>, size: usize) -> Result<Receivers, String> {
        let data: Rc<[u8]> = vec![0; size].into();
        let packet = message("radio", &data);
        let message = Outgoing {
            script: "radio",
            name: "text",
            data: &data,
            packet: packet.encode().ok(),
        };
        guests.send(Instant::now(), to, &message)
    }

    fn hello(channel: i32) -> Packet {
        let hook = HookVersion {
            major: 1,
            minor: 2,
            patch: 3,
        };
        Packet::Hello { channel, hook }
    }

    fn start(kind: Kind, script: &str) -> Packet {
        Packet::Start {
            kind,
            script: script.into(),
            name: "text".into(),
            size: 1000,
        }
    }

    fn part(size: usize) -> Packet {
        Packet::Part {
            data: vec![0; size],
        }
    }

    #[test]
    fn a_large_message_of_a_player_arrives_once_it_is_complete() {
        let mut guests = Guests::default();
        receive(&mut guests, MAX, &runs("radio"));
        assert_eq!(
            receive(&mut guests, MAX, &start(Kind::Message, "radio")),
            None
        );
        assert_eq!(receive(&mut guests, MAX, &part(960)), None);
        // Another player's parts don't get in between
        assert_eq!(receive(&mut guests, ZOE, &part(40)), None);
        let whole = receive(&mut guests, MAX, &part(40));
        assert_eq!(whole, Some(message("radio", &[0; 1000])));
    }

    #[test]
    fn a_player_can_not_begin_what_nobody_wants() {
        let mut guests = Guests::default();
        receive(&mut guests, MAX, &runs("radio"));
        for wrong in [start(Kind::State, "radio"), start(Kind::Message, "horn")] {
            // Nor go on with what was before it
            receive(&mut guests, MAX, &start(Kind::Message, "radio"));
            receive(&mut guests, MAX, &wrong);
            receive(&mut guests, MAX, &part(960));
            assert_eq!(receive(&mut guests, MAX, &part(40)), None);
        }
        for state in [
            Packet::State {
                script: "radio".into(),
                key: "score".into(),
                value: vec![],
            },
            Packet::Cleared {
                script: "radio".into(),
                key: "score".into(),
            },
        ] {
            assert_eq!(receive(&mut guests, MAX, &state), None);
        }
    }

    #[test]
    fn a_message_with_dropped_parts_never_arrives() {
        let mut guests = Guests::default();
        receive(&mut guests, MAX, &runs("radio"));
        receive(&mut guests, MAX, &start(Kind::Message, "radio"));
        receive(&mut guests, MAX, &part(960));
        while receive(&mut guests, MAX, &message("radio", &[0; 800])).is_some() {}
        let later = Instant::now() + Duration::from_secs(60);
        let last = part(40).to_server().unwrap();
        assert_eq!(guests.receive(later, MAX, &last, |_| true), None);
    }

    #[test]
    fn a_script_that_begins_again_and_again_gets_the_state_once_per_frame() {
        let mut guests = Guests::default();
        for _ in 0..100 {
            receive(&mut guests, MAX, &runs("radio"));
            let stopped = Packet::Stopped {
                script: "radio".into(),
            };
            receive(&mut guests, MAX, &stopped);
        }
        assert!(guests.0[&MAX].fresh.is_empty());
        for _ in 0..100 {
            receive(&mut guests, MAX, &runs("radio"));
        }
        assert_eq!(guests.0[&MAX].fresh.len(), 1);
    }

    #[test]
    fn a_player_with_an_older_hook_gets_only_small_messages() {
        let mut guests = Guests::default();
        receive(&mut guests, MAX, &runs("radio"));
        receive(&mut guests, ZOE, &hello(2));
        receive(&mut guests, ZOE, &runs("radio"));
        assert_eq!(guests.0[&MAX].hook, None);
        let version = guests.0[&ZOE].hook.map(|hook| hook.to_string());
        assert_eq!(version.as_deref(), Some("1.2.3"));
        assert_eq!(send(&mut guests, None, 800), Ok(ready(&[MAX, ZOE])));
        let receivers = send(&mut guests, None, 801).unwrap();
        assert_eq!((&receivers.later, &receivers.old), (&vec![ZOE], &vec![MAX]));
        let error = receivers.send(|_| panic!("nothing goes now")).unwrap_err();
        assert!(
            error.contains("numbers: 11 (their krp-script-hook is too old"),
            "{error}"
        );
        let mut sent = vec![];
        guests.change_state(Instant::now(), None, "radio", "score", |_| true);
        for player in [MAX, ZOE] {
            let outbox = &mut guests.0.get_mut(&player).unwrap().outbox;
            let value = |_: &str, _: &str| Some(Rc::from([1]));
            outbox.send(Instant::now(), value, |_| {
                sent.push(player);
                true
            });
        }
        assert!(!sent.is_empty() && !sent.contains(&MAX), "{sent:?}");
    }

    #[test]
    fn a_script_and_its_counterpart_hear_only_each_other() {
        let mut guests = Guests::default();
        let hello = message("radio", b"hello");
        // Not before the player's hook has said that the script runs
        assert_eq!(receive(&mut guests, MAX, &hello), None);
        assert!(receive(&mut guests, MAX, &runs("radio")).is_some());
        assert_eq!(receive(&mut guests, MAX, &hello), Some(hello.clone()));
        assert_eq!(receive(&mut guests, MAX, &message("horn", b"")), None);
        assert_eq!(receive(&mut guests, ZOE, &hello), None);
        assert!(guests.runs(MAX, "radio") && !guests.runs(ZOE, "radio"));
    }

    #[test]
    fn begin_and_end_come_once() {
        let mut guests = Guests::default();
        let stopped = Packet::Stopped {
            script: "radio".into(),
        };
        assert_eq!(receive(&mut guests, MAX, &stopped), None);
        assert!(receive(&mut guests, MAX, &runs("radio")).is_some());
        assert_eq!(receive(&mut guests, MAX, &runs("radio")), None);
        assert!(receive(&mut guests, MAX, &stopped).is_some());
        assert_eq!(receive(&mut guests, MAX, &stopped), None);
        assert!(!guests.runs(MAX, "radio"));
    }

    #[test]
    fn names_that_the_server_does_not_run_are_not_kept() {
        let mut guests = Guests::default();
        for index in 0..100 {
            let packet = runs(&format!("made up {index}"));
            assert_eq!(receive(&mut guests, MAX, &packet), None);
        }
        assert!(guests.0[&MAX].runs.is_empty());
    }

    #[test]
    fn too_much_from_a_player_is_dropped_until_there_is_room_again() {
        let mut guests = Guests::default();
        let start = Instant::now();
        let mut send = |now, packet: Packet| {
            let data = packet.to_server().unwrap();
            guests
                .receive(now, MAX, &data, |script| script == "radio")
                .is_some()
        };
        assert!(send(start, runs("radio")));
        let large = || message("radio", &[0; 800]);
        let taken = (0..9999).filter(|_| send(start, large())).count();
        assert!((2100..2200).contains(&taken), "{taken}");
        assert!(send(start + Duration::from_secs(1), large()));
    }

    #[test]
    fn a_message_goes_to_one_or_to_all_who_run_the_counterpart() {
        let mut guests = Guests::default();
        let error = send(&mut guests, None, 10).unwrap_err();
        assert_eq!(error, "no player runs radio");
        for player in [MAX, ZOE] {
            receive(&mut guests, player, &runs("radio"));
        }
        receive(&mut guests, PlayerId(13), &runs("horn"));
        assert_eq!(send(&mut guests, None, 10), Ok(ready(&[MAX, ZOE])));
        assert_eq!(send(&mut guests, Some(ZOE), 10), Ok(ready(&[ZOE])));
        let error = send(&mut guests, Some(PlayerId(13)), 10);
        assert_eq!(
            error.unwrap_err(),
            "the player with the number 13 doesn't run radio"
        );
    }

    #[test]
    fn a_player_who_can_not_get_a_message_does_not_keep_it_from_the_others() {
        let mut guests = Guests::default();
        for player in [MAX, ZOE] {
            receive(&mut guests, player, &runs("radio"));
        }
        while send(&mut guests, Some(ZOE), 800) == Ok(ready(&[ZOE])) {}
        let receivers = send(&mut guests, None, 800).unwrap();
        assert_eq!(
            (&receivers.ready, &receivers.full),
            (&vec![MAX], &vec![ZOE])
        );
        let mut sent = vec![];
        let result = receivers.send(|player| {
            sent.push(player);
            true
        });
        assert_eq!(sent, [MAX]);
        assert_eq!(
            result.unwrap_err(),
            "it didn't go to the players with these numbers: 12 (the scripts have sent too much to \
             them, try again later)"
        );
    }

    #[test]
    fn whom_the_game_refuses_is_named_and_the_others_get_the_message() {
        let mut asked = vec![];
        let result = ready(&[MAX, ZOE, PlayerId(13)]).send(|player| {
            asked.push(player);
            player == ZOE
        });
        assert_eq!(asked, [MAX, ZOE, PlayerId(13)]);
        assert_eq!(
            result.unwrap_err(),
            "it didn't go to the players with these numbers: 11, 13 (the game didn't send it)"
        );
        assert_eq!(ready(&[MAX]).send(|_| true), Ok(()));
    }

    #[test]
    fn only_hooks_that_know_the_weather_get_it_and_only_once() {
        let mut guests = Guests::default();
        let old = PlayerId(13);
        for (player, channel) in [(MAX, 3), (ZOE, 9), (old, 2)] {
            receive(&mut guests, player, &hello(channel));
        }
        // One that hasn't said who it is
        receive(&mut guests, PlayerId(14), &runs("radio"));
        let [sun, rain] = [Conditions::CLEAR, Conditions::RAIN]
            .map(|conditions| Record::from(&Weather::new(conditions)));
        assert_eq!(guests.without_weather(rain), [MAX, ZOE]);
        guests.0.get_mut(&MAX).unwrap().weather = Some(rain);
        assert_eq!(guests.without_weather(rain), [ZOE]);
        assert_eq!(guests.without_weather(sun), [MAX, ZOE]);
        // The server takes none from a player
        assert_eq!(receive(&mut guests, MAX, &Packet::Weather(sun)), None);
        assert_eq!(guests.without_weather(rain), [ZOE]);
    }

    #[test]
    fn where_scripts_are_off_a_hook_still_says_who_it_is() {
        let mut guests = Guests::default();
        for packet in [runs("radio"), message("radio", &[1])] {
            let data = packet.to_server().unwrap();
            let news = guests.receive(Instant::now(), MAX, &data, |_| false);
            assert_eq!(news, None);
        }
        let data = hello(3).to_server().unwrap();
        guests.receive(Instant::now(), MAX, &data, |_| false);
        assert!(guests.0[&MAX].hook.is_some() && !guests.runs(MAX, "radio"));
    }

    #[test]
    fn a_player_can_be_acted_on_once_a_new_hook_has_said_who_it_is() {
        let mut guests = Guests::default();
        receive(&mut guests, MAX, &runs("radio"));
        let error = guests.check_acts(MAX).unwrap_err();
        assert!(
            error.contains("number 11 has no krp-script-hook"),
            "{error}"
        );
        assert!(receive(&mut guests, MAX, &hello(4)).is_some());
        assert_eq!(guests.check_acts(MAX), Ok(()));
        // Again and again is no news
        assert_eq!(receive(&mut guests, MAX, &hello(4)), None);
        assert_eq!(receive(&mut guests, ZOE, &hello(3)), None);
        let error = guests.check_acts(ZOE).unwrap_err();
        assert!(
            error.contains("1.2.3 of the player with the number 12 is too old"),
            "{error}"
        );
    }

    #[test]
    fn players_are_told_of_a_server_script_that_has_stopped() {
        let mut guests = Guests::default();
        receive(&mut guests, MAX, &runs("radio"));
        assert!(guests.take_stopped(|_| true).is_empty());
        assert_eq!(guests.take_stopped(|_| false), [(MAX, "radio".to_owned())]);
        assert!(!guests.runs(MAX, "radio"));
        // Once, unless the game has refused to send it
        assert!(guests.take_stopped(|_| false).is_empty());
        let guest = guests.0.get_mut(&MAX).unwrap();
        guest.stopped.push("radio".into());
        assert_eq!(guests.take_stopped(|_| false), [(MAX, "radio".to_owned())]);
        assert!(guests.take_stopped(|_| false).is_empty());
    }
}
