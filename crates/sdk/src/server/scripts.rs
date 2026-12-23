//! What a script has to do with the others on the same server.

use super::Context;
use super::abi::{Bytes, Str};
use crate::Result;

/// # Other scripts
///
/// Those on the same server, not those in the games of players; see
/// [Messages between scripts](crate#messages-between-scripts).
impl Context {
    /// Whether a script with this name runs on this server. Upper and lower case count.
    pub fn runs_script(&self, script: &str) -> bool {
        // SAFETY: on the main thread, and the name lives until the call returns.
        unsafe { (self.api.runs_script)(self.script, Str::new(script)) }
    }

    /// Sends a message to all other scripts on this server, which get it with
    /// [`Script::script_message`](super::Script::script_message). Isn't an error if there are none.
    ///
    /// # Errors
    ///
    /// If the name has more than 64 bytes or the data more than 256 KiB, or if the script has sent
    /// [too much](crate#messages-between-scripts) in this frame. Nothing is sent then.
    pub fn send_script_message(&mut self, name: &str, data: &[u8]) -> Result<()> {
        // SAFETY: on the main thread, and name and data live until the call returns.
        self.check(unsafe {
            (self.api.send_script_message)(self.script, Str::new(name), Bytes::new(data))
        })
    }

    /// Sends a message to the script with this name on this server.
    ///
    /// # Errors
    ///
    /// If no such script runs, if it is this script itself, and as for
    /// [`send_script_message`](Self::send_script_message).
    pub fn send_script_message_to(&mut self, script: &str, name: &str, data: &[u8]) -> Result<()> {
        let (to, name, data) = (Str::new(script), Str::new(name), Bytes::new(data));
        // SAFETY: as above.
        self.check(unsafe { (self.api.send_script_message_to)(self.script, to, name, data) })
    }
}
