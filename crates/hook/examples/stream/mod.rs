//! Many large messages from one test script to its counterpart, which checks them. The test script for
//! servers uses this file too, so that both sides agree.

use krp_script_hook_sdk::{Log, Result};

/// The name of the messages: as long as a name may be.
fn name() -> String {
    format!("{:x<64}", "stream")
}

/// The largest data that a message can have, different for each number.
fn data(index: u32) -> Vec<u8> {
    let rest = (4..800).map(|place| (index * 31 + place * 7) as u8);
    index.to_le_bytes().into_iter().chain(rest).collect()
}

/// What is sent, as fast as the hook allows.
pub struct Stream {
    next: u32,
    count: u32,
    has_waited: bool,
}

impl Stream {
    pub fn new(count: u32) -> Self {
        Self {
            next: 0,
            count,
            has_waited: false,
        }
    }

    /// Sends what can go now. Returns whether all of it is sent.
    pub fn send(&mut self, log: Log, mut send: impl FnMut(&str, &[u8]) -> Result<()>) -> bool {
        while self.next < self.count {
            if let Err(error) = send(&name(), &data(self.next)) {
                if !std::mem::replace(&mut self.has_waited, true) {
                    log.info(format!("stream waits: {error}"));
                }
                return false;
            }
            self.next += 1;
        }
        log.info(format!("stream of {} sent", self.count));
        true
    }
}

/// What comes from the other side.
#[derive(Default)]
pub struct Check {
    received: u32,
}

impl Check {
    /// Returns whether the message belongs to a stream.
    pub fn takes(&mut self, log: Log, message: &str, content: &[u8]) -> bool {
        if message != name() {
            return false;
        }
        if content.starts_with(&[0; 4]) {
            self.received = 0;
        }
        if content == data(self.received) {
            self.received += 1;
            if self.received.is_multiple_of(100) {
                log.info(format!("{} of a stream", self.received));
            }
        } else {
            log.error(format!("message {} of the stream is wrong", self.received));
        }
        true
    }
}
