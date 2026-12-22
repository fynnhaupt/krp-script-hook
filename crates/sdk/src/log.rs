use crate::abi::{Api, Level, ScriptId, Str};

/// Writes into the hook's log and the console. Can be copied and sent to other threads.
#[derive(Clone, Copy)]
pub struct Log {
    pub(crate) api: &'static Api,
    pub(crate) script: ScriptId,
}

impl Log {
    /// Writes a line.
    pub fn info(&self, text: impl AsRef<str>) {
        self.write(Level::Info, text.as_ref());
    }

    /// Writes a line that stands out: something is off, but the script goes on.
    pub fn warning(&self, text: impl AsRef<str>) {
        self.write(Level::Warning, text.as_ref());
    }

    /// Writes a line that stands out: something failed.
    pub fn error(&self, text: impl AsRef<str>) {
        self.write(Level::Error, text.as_ref());
    }

    fn write(&self, level: Level, text: &str) {
        // SAFETY: the text lives until the call returns, and `log` works on every thread.
        unsafe { (self.api.log)(self.script, level as u32, Str::new(text)) };
    }
}
