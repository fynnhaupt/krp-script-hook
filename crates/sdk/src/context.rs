use std::ffi::c_char;
use std::marker::PhantomData;
use std::path::PathBuf;

use crate::abi::{self, Api, ScriptId, Status, Str};
use crate::{Error, Log, Result};

/// The way to the hook and the game, passed to every function of a [`Script`](crate::Script).
pub struct Context {
    pub(crate) api: &'static Api,
    pub(crate) script: ScriptId,
    pub(crate) elapsed: f32,
    /// The game can only be called on its main thread
    pub(crate) main_thread: PhantomData<*const ()>,
}

type CopyText = unsafe extern "C" fn(ScriptId, *mut c_char, usize) -> usize;

impl Context {
    /// The log, which can be kept and used in other threads.
    pub fn log(&self) -> Log {
        Log {
            api: self.api,
            script: self.script,
        }
    }

    /// The script's name, which is that of its folder.
    pub fn name(&self) -> String {
        self.text(self.api.name)
    }

    /// The script's folder, for files of its own.
    pub fn folder(&self) -> PathBuf {
        self.text(self.api.folder).into()
    }

    /// The time since the last frame, in seconds; `0` outside [`Script::frame`]. It can be long:
    /// loading a track takes a second or more.
    ///
    /// [`Script::frame`]: crate::Script::frame
    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }

    /// Adds a command to the console, with a line of help. Entering it calls
    /// [`Script::command`](crate::Script::command).
    ///
    /// A name is one word. If another script has it, this fails with [`Error::Taken`].
    pub fn register_command(&mut self, name: &str, help: &str) -> Result<()> {
        // SAFETY: on the main thread, and the texts live until the call returns.
        let status =
            unsafe { (self.api.register_command)(self.script, Str::new(name), Str::new(help)) };
        self.check(status)
    }

    pub(crate) fn check(&self, status: Status) -> Result<()> {
        match status {
            abi::OK => Ok(()),
            abi::TAKEN => Err(Error::Taken {
                by: self.text(self.api.last_error),
            }),
            _ => Err(Error::Failed(self.text(self.api.last_error))),
        }
    }

    fn text(&self, copy: CopyText) -> String {
        let mut buffer = vec![0_u8; 512];
        loop {
            // SAFETY: on the main thread, and the buffer has the size given.
            let size = unsafe { copy(self.script, buffer.as_mut_ptr().cast(), buffer.len()) };
            let fits = size <= buffer.len();
            buffer.resize(size, 0);
            if fits {
                return String::from_utf8_lossy(&buffer).into_owned();
            }
        }
    }
}
