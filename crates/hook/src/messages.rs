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
    /// The scripts that the server knows to run here
    told: BTreeSet<String>,
    /// Those of them that run there too
    counterparts: BTreeSet<String>,
    sending: Limit,
    receiving: Limit,
}

impl Default for Link {
    fn default() -> Self {
        Self {
            told: BTreeSet::new(),
            counterparts: BTreeSet::new(),
            sending: Limit::sending(),
            receiving: Limit::receiving(),
        }
    }
}

impl Link {
    /// What the server has to be told about the scripts that run now.
    fn changes(&mut self, running: Vec<String>) -> Vec<Packet> {
        let running = BTreeSet::from_iter(running);
        let stopped = self.told.difference(&running).cloned();
        let stopped = stopped.map(|script| Packet::Stopped { script });
        let started = running.difference(&self.told).cloned();
        let changes = stopped
            .chain(started.map(|script| Packet::Runs { script }))
            .collect();
        self.counterparts.retain(|script| running.contains(script));
        self.told = running;
        changes
    }

    /// Takes what the server has sent, and returns it if it is a message for a script.
    fn receive(&mut self, now: Instant, number: i32, content: &[u8]) -> Option<Packet> {
        if !self.receiving.take(now, content.len()) {
            return None;
        }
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
    let packet = LINK.with_borrow_mut(|link| link.receive(Instant::now(), number, content));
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
    for packet in changes {
        match packet.to_server() {
            Ok(data) => {
                transmit(&data);
            }
            Err(reason) => log::warning(format!("a script can't have messages: {reason}")),
        }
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

    fn receive(link: &mut Link, packet: &Packet) -> Option<Packet> {
        let (number, content) = packet.encode().unwrap();
        link.receive(Instant::now(), number, &content)
    }

    #[test]
    fn the_server_is_told_of_every_change_once() {
        let mut link = Link::default();
        let both = || vec!["horn".to_owned(), "radio".to_owned()];
        assert_eq!(link.changes(both()), [runs("horn"), runs("radio")]);
        assert!(link.changes(both()).is_empty());
        assert_eq!(link.changes(vec!["radio".into()]), [stopped("horn")]);
    }

    #[test]
    fn a_script_can_send_while_its_counterpart_runs() {
        let mut link = Link::default();
        let now = Instant::now();
        link.changes(vec!["radio".into()]);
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
        link.changes(vec!["radio".into()]);
        receive(&mut link, &runs("radio"));
        link.changes(vec![]);
        assert!(link.send(Instant::now(), "radio", 10).is_err());
        assert_eq!(receive(&mut link, &message("radio")), None);
    }

    #[test]
    fn only_what_runs_here_is_taken() {
        let mut link = Link::default();
        link.changes(vec!["radio".into()]);
        for packet in [runs("horn"), message("horn")] {
            assert_eq!(receive(&mut link, &packet), None);
        }
        assert!(link.counterparts.is_empty());
        let packet = message("radio");
        assert_eq!(receive(&mut link, &packet), Some(packet));
    }

    #[test]
    fn too_much_in_a_short_time_is_refused_in_both_directions() {
        let mut link = Link::default();
        let now = Instant::now();
        link.changes(vec!["radio".into()]);
        receive(&mut link, &runs("radio"));
        let sent = (0..100).take_while(|_| link.send(now, "radio", 900).is_ok());
        assert_eq!(sent.count(), 17);
        let error = link.send(now, "radio", 900).unwrap_err();
        assert!(error.contains("too much"), "{error}");
        let taken = (0..1000).filter(|_| receive(&mut link, &message("radio")).is_some());
        assert!((150..160).contains(&taken.count()));
    }
}
