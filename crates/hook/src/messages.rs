//! Messages between a script and the server script of the same name, its counterpart. How they
//! travel: `docs/research/network.md`, "Data of a script".
//!
//! Once the player is in the session, the hook tells the server which scripts run here. The server
//! hook answers for those that run there too, and only then can messages go either way.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::c_int;
use std::time::Instant;

use krp_script_hook_host::channel::{self, Packet};
use krp_script_hook_host::limit::Limit;
use krp_script_hook_host::scripts;
use krp_script_hook_sdk::abi::{Bytes, Call, Message, ScriptId, Str};

use crate::state::{self, Connection};
use crate::vehicle::Refusal;
use crate::{game, log};

/// Engine call: sends data to the server or to another client
const SEND: c_int = 840;
/// The target of that call
const SERVER: c_int = 0;

/// What the two hooks know of each other's scripts, during one stay in a session.
struct Link {
    /// The scripts that the server has been told of, and those that it can't be told of
    told: BTreeSet<String>,
    /// Those of them that run there too
    counterparts: BTreeSet<String>,
    sending: Limit,
    /// The game has refused to tell the server something, which is logged once
    is_refused: bool,
}

impl Default for Link {
    fn default() -> Self {
        Self {
            told: BTreeSet::new(),
            counterparts: BTreeSet::new(),
            sending: Limit::sending(),
            is_refused: false,
        }
    }
}

impl Link {
    /// What the server has to be told about the scripts that run now. Comes again until it
    /// [is told](Self::note_told).
    fn changes(&mut self, running: Vec<String>) -> Vec<Packet> {
        let running = BTreeSet::from_iter(running);
        let stopped = self.told.difference(&running).cloned();
        let stopped = stopped.map(|script| Packet::Stopped { script });
        let started = running.difference(&self.told).cloned();
        let changes = stopped
            .chain(started.map(|script| Packet::Runs { script }))
            .collect();
        self.counterparts.retain(|script| running.contains(script));
        changes
    }

    fn note_told(&mut self, change: Packet) {
        match change {
            Packet::Runs { script } => {
                self.told.insert(script);
            }
            Packet::Stopped { script } => {
                self.told.remove(&script);
            }
            Packet::Message { .. } => {}
        }
    }

    /// Takes what the server has sent, and returns it if it is a message for a script.
    fn receive(&mut self, number: i32, content: &[u8]) -> Option<Packet> {
        let packet = Packet::decode(number, content)?;
        match &packet {
            // Only what runs here, so a changed server can't fill the memory
            Packet::Runs { script } => {
                if self.told.contains(script) {
                    self.counterparts.insert(script.clone());
                }
                None
            }
            Packet::Stopped { script } => {
                self.counterparts.remove(script);
                None
            }
            Packet::Message { script, .. } => self.told.contains(script).then_some(packet),
        }
    }

    /// Counts a packet of this size from a script, if it can go.
    fn send(&mut self, now: Instant, script: &str, size: usize) -> Result<(), String> {
        if !self.counterparts.contains(script) {
            return Err(format!("the server doesn't run {script}"));
        }
        if !self.sending.take(now, size) {
            return Err("the scripts have sent too much to the server: try again later".into());
        }
        Ok(())
    }
}

thread_local! {
    static LINK: RefCell<Link> = RefCell::default();
}

/// Takes what the server hook has sent. The scripts get it in the next frame.
pub fn receive(number: i32, content: &[u8]) {
    let packet = LINK.with_borrow_mut(|link| link.receive(number, content));
    if let Some(Packet::Message { script, name, data }) = packet {
        tell_later(script, name, data);
    }
}

/// Gives a script a message in the next frame.
pub fn tell_later(script: String, name: String, data: Vec<u8>) {
    scripts::tell_later(script, move |id| {
        let message = Message {
            name: Str::new(&name),
            data: Bytes::new(&data),
        };
        scripts::call(id, Call::Message, &message);
    });
}

/// Tells the server which scripts have started or stopped. Before the scripts get their frame.
pub fn frame(are_running: bool) {
    // From then on the server takes messages: it has let the player into the session
    if !are_running || state::connection() != Connection::Joined {
        LINK.take();
        return;
    }
    let changes = LINK.with_borrow_mut(|link| link.changes(scripts::running()));
    for change in changes {
        match change.to_server() {
            Ok(data) if !transmit(&data) => {
                // The next frame tries it again
                if !LINK.with_borrow_mut(|link| std::mem::replace(&mut link.is_refused, true)) {
                    log::warning("the game didn't tell the server yet which scripts run here");
                }
                return;
            }
            Ok(_) => {}
            Err(reason) => log::warning(format!("a script can't have messages: {reason}")),
        }
        LINK.with_borrow_mut(|link| link.note_told(change));
    }
}

/// Sends to the server. Returns whether the game took it.
fn transmit(data: &[u8]) -> bool {
    // SAFETY: the callers know that the player is in a session, on the main thread. The game copies
    // this many bytes from the data, which are far fewer than fit into a packet.
    let result = unsafe {
        game::engine()(
            SEND,
            channel::KIND,
            data.as_ptr(),
            data.len() as c_int,
            SERVER,
        )
    };
    result == 0
}

/// Sends a message of a script to the server script of the same name.
pub fn send(id: ScriptId, name: String, data: Vec<u8>) -> Result<(), Refusal> {
    let script = scripts::name(id);
    let packet = Packet::Message {
        script: script.clone(),
        name,
        data,
    };
    let data = packet.to_server().map_err(Refusal::Failed)?;
    if state::connection() != Connection::Joined {
        return Err("the player is not on a server".into());
    }
    LINK.with_borrow_mut(|link| link.send(Instant::now(), &script, data.len()))
        .map_err(Refusal::Failed)?;
    if !transmit(&data) {
        return Err("the game didn't send this".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(script: &str) -> Packet {
        Packet::Runs {
            script: script.into(),
        }
    }

    fn stopped(script: &str) -> Packet {
        Packet::Stopped {
            script: script.into(),
        }
    }

    fn message(script: &str) -> Packet {
        Packet::Message {
            script: script.into(),
            name: "text".into(),
            data: vec![0; 800],
        }
    }

    /// Tells the server which scripts run now, and returns what it was told.
    fn tell(link: &mut Link, running: &[&str]) -> Vec<Packet> {
        let changes = link.changes(running.iter().map(|script| (*script).to_owned()).collect());
        for change in &changes {
            link.note_told(change.clone());
        }
        changes
    }

    fn receive(link: &mut Link, packet: &Packet) -> Option<Packet> {
        let (number, content) = packet.encode().unwrap();
        link.receive(number, &content)
    }

    #[test]
    fn the_server_is_told_of_every_change_once() {
        let mut link = Link::default();
        let both = ["horn", "radio"];
        assert_eq!(tell(&mut link, &both), [runs("horn"), runs("radio")]);
        assert!(tell(&mut link, &both).is_empty());
        assert_eq!(tell(&mut link, &["radio"]), [stopped("horn")]);
        assert!(tell(&mut link, &["radio"]).is_empty());
    }

    #[test]
    fn what_the_game_refuses_to_send_is_tried_again() {
        let mut link = Link::default();
        let running = || vec!["horn".to_owned(), "radio".to_owned()];
        assert_eq!(link.changes(running()), [runs("horn"), runs("radio")]);
        link.note_told(runs("horn"));
        assert_eq!(link.changes(running()), [runs("radio")]);
    }

    #[test]
    fn a_script_can_send_while_its_counterpart_runs() {
        let mut link = Link::default();
        let now = Instant::now();
        tell(&mut link, &["radio"]);
        let nobody = Err("the server doesn't run radio".to_owned());
        assert_eq!(link.send(now, "radio", 10), nobody);
        receive(&mut link, &runs("radio"));
        assert_eq!(link.send(now, "radio", 10), Ok(()));
        receive(&mut link, &stopped("radio"));
        assert_eq!(link.send(now, "radio", 10), nobody);
    }

    #[test]
    fn a_script_that_has_crashed_has_no_counterpart_left() {
        let mut link = Link::default();
        tell(&mut link, &["radio"]);
        receive(&mut link, &runs("radio"));
        tell(&mut link, &[]);
        assert!(link.send(Instant::now(), "radio", 10).is_err());
        assert_eq!(receive(&mut link, &message("radio")), None);
    }

    #[test]
    fn only_what_runs_here_is_taken() {
        let mut link = Link::default();
        tell(&mut link, &["radio"]);
        for packet in [runs("horn"), message("horn")] {
            assert_eq!(receive(&mut link, &packet), None);
        }
        assert!(link.counterparts.is_empty());
        let packet = message("radio");
        assert_eq!(receive(&mut link, &packet), Some(packet));
    }

    #[test]
    fn too_much_in_a_short_time_is_refused() {
        let mut link = Link::default();
        let now = Instant::now();
        tell(&mut link, &["radio"]);
        receive(&mut link, &runs("radio"));
        let sent = (0..100).take_while(|_| link.send(now, "radio", 900).is_ok());
        assert_eq!(sent.count(), 17);
        let error = link.send(now, "radio", 900).unwrap_err();
        assert!(error.contains("too much"), "{error}");
    }

    #[test]
    fn everything_from_the_server_is_taken() {
        let mut link = Link::default();
        tell(&mut link, &["radio"]);
        assert!((0..5000).all(|_| receive(&mut link, &message("radio")).is_some()));
    }
}
