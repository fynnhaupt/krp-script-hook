//! Scripts for a dedicated server.
//!
//! They run inside the game's own dedicated server, which `krp-server.exe` starts, and not in the
//! game of a player. A server script is a type that implements [`Script`], registered with
//! [`server_script!`](crate::server_script) in a crate of type `cdylib`:
//!
//! ```
//! use krp_script_hook_sdk::Result;
//! use krp_script_hook_sdk::server::{Context, Script};
//! use krp_script_hook_sdk::server_script;
//!
//! struct Hello;
//!
//! impl Script for Hello {
//!     fn load(context: &mut Context) -> Result<Self> {
//!         context.log().info("Hello from the server!");
//!         Ok(Self)
//!     }
//! }
//!
//! server_script!(Hello);
//! ```
//!
//! Put the DLL into the server's folder, next to its `server.ini`, as
//! `scripts\hello\hello.dll`: the folder and the DLL have the same name, which is the script's
//! name. All scripts start with the server, so a new build needs a new start of it. What goes
//! wrong is in the server's folder too, in `krp-server.log`.
//!
//! What the crate says about [the C runtime](crate), [threads](crate#threads) and
//! [crashes](crate#crashes) holds here as well: while a callback runs, the server stands still for
//! everybody on it.

pub mod abi;
#[doc(hidden)]
pub mod runtime;

use std::marker::PhantomData;
use std::path::PathBuf;

use crate::context::text;
use crate::{Log, Result};
use abi::{Api, ScriptId};

/// A script for a dedicated server. Register it with [`server_script!`](crate::server_script).
///
/// All functions run on the server's main thread; see [Threads](crate#threads).
pub trait Script: Sized + 'static {
    /// Starts the script, once the server is ready. With an error it isn't started, and the error
    /// is logged.
    fn load(context: &mut Context) -> Result<Self>;

    /// Runs once per turn of the server's main loop, also while nobody is on the server. That is
    /// 60 to 180 times per second, depending on the PC: go by [`Context::elapsed`], don't count
    /// the calls.
    fn frame(&mut self, context: &mut Context) {
        let _ = context;
    }

    /// The script ends, as the server closes. Isn't called after a crash.
    fn unload(&mut self, context: &mut Context) {
        let _ = context;
    }
}

/// The way to the server, passed to every function of a [`Script`].
pub struct Context {
    api: &'static Api,
    script: ScriptId,
    elapsed: f32,
    /// The server can only be called on its main thread
    main_thread: PhantomData<*const ()>,
}

impl Context {
    /// The log, which can be kept and used in other threads.
    pub fn log(&self) -> Log {
        Log {
            write: self.api.log,
            script: self.script,
        }
    }

    /// The script's name, which is that of its folder.
    pub fn name(&self) -> String {
        text(self.script, self.api.name)
    }

    /// The script's folder, for files of its own.
    pub fn folder(&self) -> PathBuf {
        text(self.script, self.api.folder).into()
    }

    /// The time since the last frame, in seconds; `0` outside [`Script::frame`].
    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }
}

/// Makes a type that implements [`server::Script`](crate::server::Script) the server script of
/// this crate. Use it once per crate.
#[macro_export]
macro_rules! server_script {
    ($script:ty) => {
        #[doc(hidden)]
        #[unsafe(no_mangle)]
        pub extern "C" fn krp_script_hook_server_script() -> *const $crate::server::abi::Descriptor
        {
            const { &$crate::server::runtime::descriptor::<$script>() }
        }
    };
}
