use crate::abi::{Level, ScriptId, Str};

/// Writes into the hook's log. Can be copied and sent to other threads.
#[derive(Clone, Copy)]
pub struct Log {
    pub(crate) write: unsafe extern "C" fn(ScriptId, level: u32, Str),
    pub(crate) script: ScriptId,
}

impl Log {
    /// Writes a line.
    pub fn info(&self, text: impl AsRef<str>) {
        self.line(Level::Info, text.as_ref());
    }

    /// Writes a line that stands out: something is off, but the script goes on.
    pub fn warning(&self, text: impl AsRef<str>) {
        self.line(Level::Warning, text.as_ref());
    }

    /// Writes a line that stands out: something failed.
    pub fn error(&self, text: impl AsRef<str>) {
        self.line(Level::Error, text.as_ref());
    }

    fn line(&self, level: Level, text: &str) {
        // SAFETY: the text lives until the call returns, and the function works on every thread.
        unsafe { (self.write)(self.script, level as u32, Str::new(text)) };
    }
}
