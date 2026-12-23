//! What the scripts of one process tell each other: messages, and who has started or stopped.
//!
//! All of it waits in one queue for the next frame, so a script is never called while another one
//! or itself is being called, and everybody hears it in the same order.

use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};

use krp_script_hook_sdk::abi::{Bytes, Call, ScriptId, ScriptMessage, Status, Str};

use crate::{channel, scripts};

/// The most messages of one script that can wait for the next frame.
const MOST_MESSAGES: usize = 256;
/// The most bytes of data that these may have together.
const MOST_BYTES: usize = 4 * 1024 * 1024;

/// What a script hears of another one, besides its messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Started,
    Stopped,
}

enum News {
    Presence(Presence),
    Message {
        /// To all others if there is none
        to: Option<ScriptId>,
        name: String,
        data: Vec<u8>,
    },
}

/// What a script tells others.
struct Item {
    from: ScriptId,
    /// The name of that script, which may be gone when the others hear of it
    script: String,
    news: News,
}

#[derive(Default)]
struct Talk {
    /// For the next frame
    waiting: VecDeque<Item>,
    /// What is left for this frame
    current: VecDeque<Item>,
    /// The scripts whose start the others have heard of
    known: BTreeSet<ScriptId>,
}

impl Talk {
    fn tell(&mut self, from: ScriptId, script: String, news: News) {
        self.waiting.push_back(Item { from, script, news });
    }

    fn next(&mut self) -> Option<Item> {
        let item = self.current.pop_front()?;
        if matches!(item.news, News::Presence(Presence::Started)) {
            self.known.insert(item.from);
        }
        Some(item)
    }

    /// Whether a script can send another message with so many bytes in this frame.
    fn check_room(&self, from: ScriptId, size: usize) -> Result<(), String> {
        let sizes = self.waiting.iter().filter_map(|item| match &item.news {
            News::Message { data, .. } if item.from == from => Some(data.len()),
            _ => None,
        });
        let (count, bytes) = sizes.fold((1, size), |(count, sum), size| (count + 1, sum + size));
        if count > MOST_MESSAGES {
            return Err(format!(
                "the script has sent {MOST_MESSAGES} messages to other scripts in this frame, \
                 which is the most: go on in the next one"
            ));
        }
        if bytes > MOST_BYTES {
            return Err(format!(
                "the script's messages to other scripts in this frame would have {bytes} bytes, \
                 more than {MOST_BYTES}: go on in the next one"
            ));
        }
        Ok(())
    }
}

thread_local! {
    static TALK: RefCell<Talk> = RefCell::default();
}

/// A script is about to start. Before that, as it can send messages while it does.
pub fn started(id: ScriptId, script: &str) {
    let news = News::Presence(Presence::Started);
    TALK.with_borrow_mut(|talk| talk.tell(id, script.to_owned(), news));
}

/// A script is gone. If nobody has heard of its start yet, nobody hears anything of it.
pub fn stopped(id: ScriptId, script: &str) {
    TALK.with_borrow_mut(|talk| {
        if talk.known.remove(&id) {
            let news = News::Presence(Presence::Stopped);
            talk.tell(id, script.to_owned(), news);
        } else {
            talk.waiting.retain(|item| item.from != id);
            talk.current.retain(|item| item.from != id);
        }
    });
}

/// All scripts have stopped.
pub fn clear() {
    TALK.take();
}

/// A frame begins: what has waited is for this one, and what the scripts send from now on is for
/// the next one.
pub fn begin_frame() {
    TALK.with_borrow_mut(|talk| {
        let Talk {
            waiting, current, ..
        } = talk;
        current.append(waiting);
    });
}

/// Tells the scripts what has waited for this frame. If a script is being called, it goes on
/// waiting.
pub fn deliver(tell_presence: fn(ScriptId, &str, Presence)) {
    if scripts::is_calling() {
        return;
    }
    // Nothing is borrowed while a script runs, and one that crashes takes its own items along
    while let Some(Item { from, script, news }) = TALK.with_borrow_mut(Talk::next) {
        match news {
            News::Presence(presence) => {
                for id in others(from) {
                    tell_presence(id, &script, presence);
                }
            }
            News::Message { to, name, data } => {
                let message = ScriptMessage {
                    script: Str::new(&script),
                    name: Str::new(&name),
                    data: Bytes::new(&data),
                };
                let receivers = to.map_or_else(|| others(from), |id| vec![id]);
                for id in receivers {
                    scripts::call(id, Call::ScriptMessage, &message);
                }
            }
        }
    }
}

fn others(from: ScriptId) -> Vec<ScriptId> {
    let mut ids = scripts::ids();
    ids.retain(|id| *id != from);
    ids
}

/// Takes a message of a script to the one with this name, or to all others.
fn send(from: ScriptId, to: Option<&str>, name: String, data: Vec<u8>) -> Result<(), String> {
    channel::check_message(&name, data.len())?;
    let to = match to {
        Some(script) => {
            let id = scripts::find(script).ok_or_else(|| format!("no script {script} runs"))?;
            if id == from {
                return Err(format!(
                    "{script} is this script itself: to reach the script of the same name on the \
                     other side of the connection, use the messages between server and players"
                ));
            }
            Some(id)
        }
        None => None,
    };
    let script = scripts::name(from);
    TALK.with_borrow_mut(|talk| {
        talk.check_room(from, data.len())?;
        talk.tell(from, script, News::Message { to, name, data });
        Ok(())
    })
}

/// # Safety
/// A script must pass a valid text and valid bytes.
pub unsafe extern "C" fn api_send_script_message(id: ScriptId, name: Str, data: Bytes) -> Status {
    // SAFETY: guaranteed by the caller.
    scripts::attempt(id, || unsafe { send(id, None, name.read(), data.read()) })
}

/// # Safety
/// A script must pass valid texts and valid bytes.
pub unsafe extern "C" fn api_send_script_message_to(
    id: ScriptId,
    script: Str,
    name: Str,
    data: Bytes,
) -> Status {
    // SAFETY: guaranteed by the caller.
    scripts::attempt(id, || unsafe {
        send(id, Some(&script.read()), name.read(), data.read())
    })
}

/// # Safety
/// A script must pass a valid text.
pub unsafe extern "C" fn api_runs_script(_id: ScriptId, script: Str) -> bool {
    // SAFETY: guaranteed by the caller.
    scripts::ask(false, || scripts::is_running(&unsafe { script.read() }))
}
