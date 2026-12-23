//! Messages between a server script and the script of the same name in a player's game, its
//! counterpart. How they travel: `docs/research/network.md`, "Data of a script".
//!
//! A player's hook says which scripts run there, and the server hook answers if it runs a script of
//! that name. It keeps only those names, so a changed hook can't fill its memory.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_int;
use std::time::Instant;

use krp_script_hook_host::channel::{self, Packet};
use krp_script_hook_host::limit::Limit;
use krp_script_hook_host::{game, log, scripts};
use krp_script_hook_sdk::server::abi::{Bytes, Call, Message, ScriptId, Str};
use krp_script_hook_sdk::server::{Event, Player, PlayerId};

use crate::{packets, players};

/// Engine call: reads what a client has sent
const READ: c_int = 800;

/// A player whose hook has said something.
struct Guest {
    /// The scripts that run there and here
    runs: BTreeSet<String>,
    sending: Limit,
    receiving: Limit,
    /// Has sent too much, which is logged once
    is_flooding: bool,
}

impl Default for Guest {
    fn default() -> Self {
        Self {
            runs: BTreeSet::new(),
            sending: Limit::sending(),
            receiving: Limit::receiving(),
            is_flooding: false,
        }
    }
}

/// Whom a message is for. Each stands for himself, or one player could keep a message from all others.
#[derive(Debug, Default, PartialEq, Eq)]
struct Receivers {
    ready: Vec<PlayerId>,
    /// The scripts have sent too much to them
    full: Vec<PlayerId>,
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
            return None;
        }
        let packet = Packet::from_player(data)?;
        let is_news = match &packet {
            Packet::Runs { script } => is_running(script) && guest.runs.insert(script.clone()),
            Packet::Stopped { script } => guest.runs.remove(script),
            Packet::Message { script, .. } => guest.runs.contains(script),
        };
        is_news.then_some(packet)
    }

    fn runs(&self, player: PlayerId, script: &str) -> bool {
        let guest = self.0.get(&player);
        guest.is_some_and(|guest| guest.runs.contains(script))
    }

    /// Who gets a packet of this size from a script: one player, or all who run the counterpart.
    /// Counts it for each of them.
    fn send(
        &mut self,
        now: Instant,
        to: Option<PlayerId>,
        script: &str,
        size: usize,
    ) -> Result<Receivers, String> {
        let mut receivers = Receivers::default();
        for (id, guest) in &mut self.0 {
            if to.is_some_and(|player| player != *id) || !guest.runs.contains(script) {
                continue;
            }
            if guest.sending.take(now, size) {
                receivers.ready.push(*id);
            } else {
                receivers.full.push(*id);
            }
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

    /// Takes out the scripts that don't run here any more, and returns who runs them.
    fn take_stopped(&mut self, is_running: impl Fn(&str) -> bool) -> Vec<(PlayerId, String)> {
        let mut stopped = vec![];
        for (id, guest) in &mut self.0 {
            let gone = guest.runs.extract_if(.., |script| !is_running(script));
            stopped.extend(gone.map(|script| (*id, script)));
        }
        stopped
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
    if !crate::allows_player_scripts() || !players::is_joined(player) {
        return true;
    }
    let data = &data[..(size.max(0) as usize).min(packets::MOST_DATA)];
    let packet = GUESTS.with_borrow_mut(|guests| {
        guests.receive(Instant::now(), player, data, scripts::is_running)
    });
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
            transmit(player.id, &answer);
            tell(script, Event::CounterpartStarted(player));
        }
        Packet::Stopped { script } => tell(script, Event::CounterpartStopped(player)),
        Packet::Message { script, name, data } => tell_later(script, player, name, data),
    }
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
    scripts::tell_later(script, move |id| scripts::call(id, Call::Event, &event));
}

/// Tells a player's hook whether a script runs here.
fn transmit(player: PlayerId, packet: &Packet) {
    let is_sent = packet
        .encode()
        .is_ok_and(|(number, content)| crate::send_data(player.0, number, &content));
    if !is_sent {
        log::error(format!(
            "the player with the number {} can't be told which scripts run here",
            player.0
        ));
    }
}

/// A player isn't there any more.
pub fn leave(player: &Player) {
    let guest = GUESTS.with_borrow_mut(|guests| guests.0.remove(&player.id));
    for script in guest.unwrap_or_default().runs {
        tell(script, Event::CounterpartStopped(*player));
    }
}

/// Tells the players of server scripts that have crashed.
pub fn frame() {
    let stopped = GUESTS.with_borrow_mut(|guests| guests.take_stopped(scripts::is_running));
    for (player, script) in stopped {
        transmit(player, &Packet::Stopped { script });
    }
}

pub fn runs_counterpart(id: ScriptId, player: PlayerId) -> bool {
    let script = scripts::name(id);
    GUESTS.with_borrow(|guests| guests.runs(player, &script))
}

/// Sends a message of a script to its counterpart in one player's game, or in all of them.
pub fn send(id: ScriptId, to: Option<PlayerId>, name: String, data: Vec<u8>) -> Result<(), String> {
    let script = scripts::name(id);
    let packet = Packet::Message {
        script: script.clone(),
        name,
        data,
    };
    let (number, content) = packet.encode()?;
    if let Some(player) = to {
        players::check_joined(player)?;
    }
    let receivers = GUESTS.with_borrow_mut(|guests| {
        guests.send(
            Instant::now(),
            to,
            &script,
            size_of_val(&number) + content.len(),
        )
    })?;
    receivers.send(|player| crate::send_data(player.0, number, &content))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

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
            full: vec![],
        }
    }

    /// Lets a player's hook send to a server that runs the script `radio`.
    fn receive(guests: &mut Guests, from: PlayerId, packet: &Packet) -> Option<Packet> {
        let data = packet.to_server().unwrap();
        guests.receive(Instant::now(), from, &data, |script| script == "radio")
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
        let now = Instant::now();
        let error = guests.send(now, None, "radio", 10).unwrap_err();
        assert_eq!(error, "no player runs radio");
        for player in [MAX, ZOE] {
            receive(&mut guests, player, &runs("radio"));
        }
        receive(&mut guests, PlayerId(13), &runs("horn"));
        assert_eq!(guests.send(now, None, "radio", 10), Ok(ready(&[MAX, ZOE])));
        assert_eq!(guests.send(now, Some(ZOE), "radio", 10), Ok(ready(&[ZOE])));
        let error = guests.send(now, Some(PlayerId(13)), "radio", 10);
        assert_eq!(
            error.unwrap_err(),
            "the player with the number 13 doesn't run radio"
        );
    }

    #[test]
    fn a_player_who_can_not_get_a_message_does_not_keep_it_from_the_others() {
        let mut guests = Guests::default();
        let now = Instant::now();
        for player in [MAX, ZOE] {
            receive(&mut guests, player, &runs("radio"));
        }
        while guests.send(now, Some(ZOE), "radio", 900) == Ok(ready(&[ZOE])) {}
        let receivers = guests.send(now, None, "radio", 900).unwrap();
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
    fn players_are_told_of_a_server_script_that_has_stopped() {
        let mut guests = Guests::default();
        receive(&mut guests, MAX, &runs("radio"));
        assert!(guests.take_stopped(|_| true).is_empty());
        assert_eq!(guests.take_stopped(|_| false), [(MAX, "radio".to_owned())]);
        assert!(!guests.runs(MAX, "radio"));
    }
}
