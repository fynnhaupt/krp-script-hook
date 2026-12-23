//! Messages between a script and the server script of the same name, its counterpart, and the shared
//! state of that one. How they travel: `docs/research/network.md`, "Data of a script".
//!
//! Once the player is in the session, the hook tells the server which scripts run here. The server
//! hook answers for those that run there too, and only then can messages go either way.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_int;
use std::rc::Rc;
use std::time::Instant;

use krp_script_hook_host::channel::{self, Packet, Permission};
use krp_script_hook_host::inbox::Inbox;
use krp_script_hook_host::outbox::{Outbox, Sending};
use krp_script_hook_host::scripts;
use krp_script_hook_host::values::Values;
use krp_script_hook_host::weather::Record;
use krp_script_hook_sdk::Event;
use krp_script_hook_sdk::abi::{Bytes, Call, Message, ScriptId, Str};
use krp_script_hook_sdk::server::HookVersion;

use crate::state::{self, Connection};
use crate::vehicle::Refusal;
use crate::{acts, game, log, weather};

/// Engine call: sends data to the server or to another client
const SEND: c_int = 840;
/// The target of that call
const SERVER: c_int = 0;

/// The most bytes that the values of one script may have. Far more than the server hook allows its
/// scripts, so only a changed server gets here.
const MOST_STATE: usize = 1024 * 1024;

/// What the two hooks know of each other's scripts, during one stay in a session.
#[derive(Default)]
struct Link {
    /// The server knows this hook's version
    has_said_hello: bool,
    /// The scripts that the server has been told of, and those that it can't be told of
    told: BTreeSet<String>,
    /// Those of them that run there too
    counterparts: BTreeSet<String>,
    /// The shared state of the server scripts, by the name of the script
    states: BTreeMap<String, Values>,
    outbox: Outbox,
    inbox: Inbox,
    /// The game has refused to tell the server something, which is logged once
    is_refused: bool,
}

/// What the server has sent: for a script, or for the hook.
#[derive(Debug, PartialEq)]
enum News {
    Message {
        script: String,
        name: String,
        data: Vec<u8>,
    },
    /// The values under these keys have changed
    State {
        script: String,
        keys: Vec<String>,
    },
    Weather(Record),
    /// The server does something in this game
    Act(Packet),
}

impl Link {
    /// What the server has to be told about the scripts that run now. Comes again until it
    /// [is told](Self::note_told).
    fn changes(&mut self, running: Vec<String>) -> Vec<Packet> {
        if !self.has_said_hello {
            return vec![Packet::Hello {
                channel: channel::VERSION,
                hook: HOOK,
            }];
        }
        let running = BTreeSet::from_iter(running);
        for script in self.told.difference(&running) {
            self.outbox.forget(script);
            self.inbox.forget(script);
            self.states.remove(script);
        }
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
            Packet::Hello { .. } => self.has_said_hello = true,
            _ => {}
        }
    }

    /// Takes what the server has sent, and returns what a script has to know of it.
    fn receive(&mut self, now: Instant, number: i32, content: &[u8]) -> Option<News> {
        let packet = match Packet::decode(number, content)? {
            Packet::Part { data } => self.inbox.part(now, &data)?,
            packet => packet,
        };
        // Only what runs here, so a changed server can't fill the memory
        let runs = |script: &String| self.told.contains(script);
        match packet {
            Packet::Runs { script } if runs(&script) => {
                self.counterparts.insert(script);
                None
            }
            Packet::Stopped { script } => {
                self.counterparts.remove(&script);
                self.outbox.forget(&script);
                self.inbox.forget(&script);
                let state = self.states.remove(&script)?;
                let keys = state.keys().cloned().collect();
                Some(News::State { script, keys })
            }
            Packet::Message { script, name, data } if runs(&script) => {
                Some(News::Message { script, name, data })
            }
            Packet::State { script, key, value } if runs(&script) => {
                let values = self.states.entry(script.clone()).or_default();
                let is_new = values.set(&key, &value, MOST_STATE).unwrap_or(false);
                let keys = vec![key];
                is_new.then_some(News::State { script, keys })
            }
            Packet::Cleared { script, key } => {
                let was_there = self.states.get_mut(&script)?.remove(&key);
                let keys = vec![key];
                was_there.then_some(News::State { script, keys })
            }
            Packet::Start {
                kind,
                script,
                name,
                size,
            } => {
                self.inbox.clear();
                if runs(&script) {
                    self.inbox.start(now, kind, script, name, size);
                }
                None
            }
            Packet::Weather(record) => Some(News::Weather(record)),
            Packet::Hold(_) | Packet::Release(_) | Packet::Tone(..) | Packet::Silence(_) => {
                Some(News::Act(packet))
            }
            _ => None,
        }
    }

    /// Takes a message of a script to the server. `packet` is the size of its packet if it fits into
    /// one, and `server` the version of the server's channel. Returns whether it goes now.
    fn send(
        &mut self,
        now: Instant,
        server: i32,
        script: &str,
        name: &str,
        data: Vec<u8>,
        packet: Option<usize>,
    ) -> Result<bool, String> {
        if !self.counterparts.contains(script) {
            return Err(format!("the server doesn't run {script}"));
        }
        if packet.is_none() && !channel::knows_state_and_parts(server) {
            return Err(format!(
                "the server's krp-server is too old for a message of more than {} bytes",
                channel::MOST_DATA
            ));
        }
        match self.outbox.message(now, script, name, &data.into(), packet) {
            Sending::Now => Ok(true),
            Sending::Waits => Ok(false),
            Sending::Refused => {
                Err("the scripts have sent too much to the server: try again later".into())
            }
        }
    }
}

/// The version of this hook.
const HOOK: HookVersion = HookVersion {
    major: number(env!("CARGO_PKG_VERSION_MAJOR")),
    minor: number(env!("CARGO_PKG_VERSION_MINOR")),
    patch: number(env!("CARGO_PKG_VERSION_PATCH")),
};

const fn number(text: &str) -> u32 {
    match u32::from_str_radix(text, 10) {
        Ok(number) => number,
        Err(_) => panic!("Cargo gives numbers"),
    }
}

thread_local! {
    static LINK: RefCell<Link> = RefCell::default();
    /// The version of the server's channel. It comes with the permission, so before all else of a
    /// stay on a server
    static SERVER_CHANNEL: Cell<i32> = const { Cell::new(channel::FIRST_VERSION) };
}

/// Takes the permission of the server hook, which also says how new that one is.
pub fn receive_permission(content: &[u8]) {
    SERVER_CHANNEL.set(Permission::version(content));
}

/// Takes what the server hook has sent. The scripts get it in the next frame.
pub fn receive(number: i32, content: &[u8]) {
    let news = LINK.with_borrow_mut(|link| link.receive(Instant::now(), number, content));
    match news {
        Some(News::Message { script, name, data }) => tell_later(script, name, data),
        Some(News::State { script, keys }) => tell_state_later(&script, &keys),
        Some(News::Weather(record)) => weather::take_servers(record),
        Some(News::Act(packet)) => acts::receive(packet, content.len()),
        None => {}
    }
}

/// Tells a script in the next frame that values have changed.
fn tell_state_later<'a>(script: &str, keys: impl IntoIterator<Item = &'a String>) {
    for key in keys {
        let key = key.as_str().into();
        scripts::tell_later(script.to_owned(), move |id| {
            scripts::call(id, Call::Event, &Event::StateChanged { key });
        });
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

/// Tells the server which scripts have started or stopped, and sends what waits. Before the scripts
/// get their frame.
pub fn frame(are_running: bool) {
    let connection = state::connection();
    // The next server may have no hook, and then says nothing
    if matches!(
        connection,
        Connection::None | Connection::Alone | Connection::Joining
    ) {
        SERVER_CHANNEL.set(channel::FIRST_VERSION);
        acts::leave();
    }
    // Where scripts are off, the server still has to know whom it can tell the weather, and on whose
    // game it can act
    let is_known = are_running || channel::knows_weather(SERVER_CHANNEL.get());
    // From then on the server takes messages: it has let the player into the session
    if !is_known || connection != Connection::Joined {
        // The state was that of the server or the event that is over
        for (script, values) in LINK.take().states {
            tell_state_later(&script, values.keys());
        }
        acts::close();
        return;
    }
    if tell_changes() {
        send_waiting();
    }
}

/// Returns whether the server knows it all.
fn tell_changes() -> bool {
    let changes = LINK.with_borrow_mut(|link| link.changes(scripts::running()));
    for change in changes {
        if matches!(change, Packet::Hello { .. })
            && !channel::knows_state_and_parts(SERVER_CHANNEL.get())
            && scripts::has_scripts()
        {
            log::warning(format!(
                "this server has an older version of krp-server: scripts get no shared state here, \
                 and can't send messages of more than {} bytes",
                channel::MOST_DATA
            ));
        }
        match change.to_server() {
            Ok(data) if !transmit(&data) => {
                // The next frame tries it again
                if !LINK.with_borrow_mut(|link| std::mem::replace(&mut link.is_refused, true)) {
                    log::warning("the game didn't tell the server yet which scripts run here");
                }
                return false;
            }
            Ok(_) => {}
            Err(reason) => log::warning(format!("a script can't have messages: {reason}")),
        }
        LINK.with_borrow_mut(|link| link.note_told(change));
    }
    true
}

/// The link isn't borrowed while the game sends, as that may crash.
fn send_waiting() {
    let now = Instant::now();
    let mut outbox = LINK.with_borrow_mut(|link| {
        link.inbox.expire(now);
        std::mem::take(&mut link.outbox)
    });
    // Players have no state of their own
    let value = |_: &str, _: &str| None;
    outbox.send(now, value, |packet| {
        packet.to_server().is_ok_and(|data| transmit(&data))
    });
    LINK.with_borrow_mut(|link| link.outbox = outbox);
}

/// A value of the shared state of the server script of the same name.
pub fn state(id: ScriptId, key: &str) -> Option<Rc<[u8]>> {
    let script = scripts::name(id);
    LINK.with_borrow(|link| link.states.get(&script)?.get(key).cloned())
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
    let packet = channel::message(&script, &name, &data)
        .and_then(|packet| packet.map(|packet| packet.to_server()).transpose())
        .map_err(Refusal::Failed)?;
    if state::connection() != Connection::Joined {
        return Err("the player is not on a server".into());
    }
    let goes_now = LINK
        .with_borrow_mut(|link| {
            let size = packet.as_ref().map(Vec::len);
            let server = SERVER_CHANNEL.get();
            link.send(Instant::now(), server, &script, &name, data, size)
        })
        .map_err(Refusal::Failed)?;
    if goes_now && !packet.is_some_and(|packet| transmit(&packet)) {
        return Err("the game didn't send this".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use krp_script_hook_host::acts::Act;
    use krp_script_hook_host::channel::Kind;
    use krp_script_hook_sdk::{Conditions, HudPart, Weather};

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

    fn receive(link: &mut Link, packet: &Packet) -> Option<News> {
        let (number, content) = packet.encode().unwrap();
        link.receive(Instant::now(), number, &content)
    }

    /// A link to a server that knows this hook.
    fn link() -> Link {
        let mut link = Link::default();
        assert!(matches!(tell(&mut link, &[])[..], [Packet::Hello { .. }]));
        link
    }

    /// Sends a message of the script `radio` with so many bytes.
    fn send(link: &mut Link, server: i32, size: usize) -> Result<bool, String> {
        let packet = (size <= 800).then_some(size + 20);
        let now = Instant::now();
        link.send(now, server, "radio", "text", vec![0; size], packet)
    }

    fn state(key: &str, value: &[u8]) -> Packet {
        Packet::State {
            script: "radio".into(),
            key: key.into(),
            value: value.into(),
        }
    }

    fn changed(keys: &[&str]) -> Option<News> {
        Some(News::State {
            script: "radio".into(),
            keys: keys.iter().map(|key| (*key).to_owned()).collect(),
        })
    }

    #[test]
    fn the_state_changes_when_a_value_does() {
        let mut link = link();
        // The script doesn't run here
        assert_eq!(receive(&mut link, &state("score", b"1")), None);
        tell(&mut link, &["radio"]);
        assert_eq!(
            receive(&mut link, &state("score", b"1")),
            changed(&["score"])
        );
        assert_eq!(receive(&mut link, &state("score", b"1")), None);
        assert_eq!(
            receive(&mut link, &state("score", b"2")),
            changed(&["score"])
        );
        let value = link.states["radio"]
            .get("score")
            .map(|value| value.to_vec());
        assert_eq!(value, Some(b"2".to_vec()));
        let cleared = Packet::Cleared {
            script: "radio".into(),
            key: "score".into(),
        };
        assert_eq!(receive(&mut link, &cleared), changed(&["score"]));
        assert_eq!(receive(&mut link, &cleared), None);
        assert!(link.states["radio"].get("score").is_none());
    }

    #[test]
    fn the_weather_of_the_server_needs_no_script() {
        let record = Record::from(&Weather::new(Conditions::RAIN));
        let news = receive(&mut link(), &Packet::Weather(record));
        assert_eq!(news, Some(News::Weather(record)));
    }

    #[test]
    fn what_the_server_does_here_needs_no_script() {
        let hold = Packet::Hold(Act::HideHud(HudPart::NAMES));
        let news = receive(&mut link(), &hold);
        assert_eq!(news, Some(News::Act(hold)));
    }

    #[test]
    fn the_state_ends_with_either_script() {
        let mut link = link();
        tell(&mut link, &["radio"]);
        receive(&mut link, &state("lap", b"3"));
        receive(&mut link, &state("score", b"1"));
        let news = receive(&mut link, &stopped("radio"));
        assert_eq!(news, changed(&["lap", "score"]));
        receive(&mut link, &state("score", b"1"));
        tell(&mut link, &[]);
        assert!(link.states.is_empty());
    }

    #[test]
    fn a_changed_server_can_not_fill_the_memory_with_state() {
        let mut link = link();
        tell(&mut link, &["radio"]);
        let taken = (0..9999)
            .filter(|index| receive(&mut link, &state(&index.to_string(), &[0; 800])).is_some());
        assert!((1000..1300).contains(&taken.count()));
    }

    #[test]
    fn a_large_message_comes_once_it_is_complete() {
        let mut link = link();
        tell(&mut link, &["radio"]);
        let start = |script: &str| Packet::Start {
            kind: Kind::Message,
            script: script.into(),
            name: "map".into(),
            size: 1000,
        };
        let part = |size| Packet::Part {
            data: vec![0; size],
        };
        // One for somebody else isn't kept
        for (script, is_mine) in [("horn", false), ("radio", true)] {
            assert_eq!(receive(&mut link, &start(script)), None);
            assert_eq!(receive(&mut link, &part(960)), None);
            let news = receive(&mut link, &part(40));
            let is_whole = matches!(news, Some(News::Message { data, .. }) if data.len() == 1000);
            assert_eq!(is_whole, is_mine);
        }
    }

    #[test]
    fn a_large_message_waits_and_an_older_server_gets_none() {
        let mut link = link();
        tell(&mut link, &["radio"]);
        receive(&mut link, &runs("radio"));
        assert_eq!(send(&mut link, 2, 801), Ok(false));
        // Behind the large one
        assert_eq!(send(&mut link, 2, 800), Ok(false));
        let error = send(&mut link, 1, 801).unwrap_err();
        assert!(error.contains("too old"), "{error}");
    }

    #[test]
    fn the_server_is_told_of_every_change_once() {
        let mut link = link();
        let both = ["horn", "radio"];
        assert_eq!(tell(&mut link, &both), [runs("horn"), runs("radio")]);
        assert!(tell(&mut link, &both).is_empty());
        assert_eq!(tell(&mut link, &["radio"]), [stopped("horn")]);
        assert!(tell(&mut link, &["radio"]).is_empty());
    }

    #[test]
    fn what_the_game_refuses_to_send_is_tried_again() {
        let mut link = link();
        let running = || vec!["horn".to_owned(), "radio".to_owned()];
        assert_eq!(link.changes(running()), [runs("horn"), runs("radio")]);
        link.note_told(runs("horn"));
        assert_eq!(link.changes(running()), [runs("radio")]);
    }

    #[test]
    fn a_script_can_send_while_its_counterpart_runs() {
        let mut link = link();
        tell(&mut link, &["radio"]);
        let nobody = Err("the server doesn't run radio".to_owned());
        assert_eq!(send(&mut link, 2, 10), nobody);
        receive(&mut link, &runs("radio"));
        assert_eq!(send(&mut link, 2, 10), Ok(true));
        receive(&mut link, &stopped("radio"));
        assert_eq!(send(&mut link, 2, 10), nobody);
    }

    #[test]
    fn a_script_that_has_crashed_has_no_counterpart_left() {
        let mut link = link();
        tell(&mut link, &["radio"]);
        receive(&mut link, &runs("radio"));
        tell(&mut link, &[]);
        assert!(send(&mut link, 2, 10).is_err());
        assert_eq!(receive(&mut link, &message("radio")), None);
    }

    #[test]
    fn only_what_runs_here_is_taken() {
        let mut link = link();
        tell(&mut link, &["radio"]);
        for packet in [runs("horn"), message("horn")] {
            assert_eq!(receive(&mut link, &packet), None);
        }
        assert!(link.counterparts.is_empty());
        let news = receive(&mut link, &message("radio"));
        assert!(matches!(news, Some(News::Message { .. })));
    }

    #[test]
    fn too_much_in_a_short_time_is_refused() {
        let mut link = link();
        tell(&mut link, &["radio"]);
        receive(&mut link, &runs("radio"));
        let sent = (0..100).take_while(|_| send(&mut link, 2, 800).is_ok());
        // 852 bytes each, of 16 KiB
        assert_eq!(sent.count(), 19);
        let error = send(&mut link, 2, 800).unwrap_err();
        assert!(error.contains("too much"), "{error}");
    }

    #[test]
    fn everything_from_the_server_is_taken() {
        let mut link = link();
        tell(&mut link, &["radio"]);
        assert!((0..5000).all(|_| receive(&mut link, &message("radio")).is_some()));
    }
}
