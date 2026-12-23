//! What a script has to do with the others in the same game.

use crate::abi::{Bytes, Str};
use crate::{Context, Result};

/// # Other scripts
///
/// Those in the same game, not those of the server or of other players; see
/// [Messages between scripts](crate#messages-between-scripts).
impl Context {
    /// Whether a script with this name runs in the player's game. Upper and lower case count.
    pub fn runs_script(&self, script: &str) -> bool {
        // SAFETY: on the main thread, and the name lives until the call returns.
        unsafe { (self.api.runs_script)(self.script, Str::new(script)) }
    }

    /// Sends a message to all other scripts in the player's game, which get it with
    /// [`Script::script_message`](crate::Script::script_message). Isn't an error if there are none.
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

    /// Sends a message to the script with this name in the player's game.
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
