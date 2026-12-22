//! The library that scripts for krp-script-hook build against: a safe Rust API over the
//! hook's C interface.
//!
//! A script is a type that implements [`Script`], registered with [`script!`] in a crate of type
//! `cdylib`:
//!
//! ```
//! use krp_script_hook_sdk::{Context, Result, Script, script};
//!
//! struct Hello;
//!
//! impl Script for Hello {
//!     fn load(context: &mut Context) -> Result<Self> {
//!         context.register_command("hello", "Says hello")?;
//!         Ok(Self)
//!     }
//!
//!     fn command(&mut self, context: &mut Context, _name: &str, arguments: &[String]) {
//!         context.log().info(format!("Hello {}!", arguments.join(" ")));
//!     }
//! }
//!
//! script!(Hello);
//! ```
//!
//! Put the DLL into the game's folder as `scripts\hello\hello.dll`: the folder and the DLL have
//! the same name, which is the script's name. In the game, F8 opens the console. `restart hello`
//! loads a new build without restarting the game.
//!
//! For players' PCs that lack the Visual C++ runtime, link it into the DLL with this in
//! `.cargo/config.toml`:
//!
//! ```toml
//! [target.x86_64-pc-windows-msvc]
//! rustflags = ["-C", "target-feature=+crt-static"]
//! ```
//!
//! # Threads
//!
//! The hook calls a script on the game's main thread, and only there can the game be called. That
//! is why [`Context`] exists only inside a callback and can't go to another thread. The game stands
//! still while a callback runs, so do slow work in a thread of your own, hand the result over, and
//! end the thread in [`Script::unload`]. [`Log`] works in every thread.
//!
//! # Crashes
//!
//! If a script panics or accesses memory it must not, the hook switches it off and removes what it
//! registered, and the game goes on. That needs the default `panic = "unwind"`, and it covers only
//! what the hook calls: a bad memory access in a thread of your own still ends the game.
//!
//! # Asking and listening
//!
//! A [`Context`] answers questions about the game as it is right now, such as
//! [`Context::kart_state`]. Outside a session the answers are empty. [`Script::event`] tells what
//! happens. Karts and drivers go by their race number, which can change when a driver leaves and
//! comes back.

#![warn(missing_docs)]

pub mod abi;
mod change;
mod context;
mod data;
mod draw;
mod error;
mod input;
mod log;
mod panel;
mod replay;
#[doc(hidden)]
pub mod runtime;
mod session;
mod sound;
mod world;

pub use change::{Aid, KartValue, SetupChange, SetupChoices, SetupItem, WorldValue};
pub use context::Context;
pub use data::*;
pub use draw::*;
pub use error::{Error, Result};
pub use input::*;
pub use log::Log;
pub use panel::{Panel, Ui};
pub use replay::*;
pub use session::*;
pub use sound::*;
pub use world::*;

/// A script. Register it with [`script!`].
///
/// All functions run on the game's main thread; see [Threads](crate#threads).
pub trait Script: Sized + 'static {
    /// Starts the script. With an error it isn't started, and the error is logged.
    fn load(context: &mut Context) -> Result<Self>;

    /// Runs once per frame, on every screen of the game, also while it is paused or loading.
    fn frame(&mut self, context: &mut Context) {
        let _ = context;
    }

    /// A command from [`Context::register_command`] was entered in the console.
    fn command(&mut self, context: &mut Context, name: &str, arguments: &[String]) {
        let _ = (context, name, arguments);
    }

    /// A hotkey from [`Context::register_hotkey`] was pressed.
    fn hotkey(&mut self, context: &mut Context, hotkey: Hotkey) {
        let _ = (context, hotkey);
    }

    /// Something happened in the game. Runs before the [`frame`](Self::frame) that shows it.
    ///
    /// A script that starts later doesn't hear what happened before; ask the [`Context`] in
    /// [`load`](Self::load).
    fn event(&mut self, context: &mut Context, event: &Event) {
        let _ = (context, event);
    }

    /// The player's kart was simulated for another 10 ms: 100 times per second while it is on the
    /// track, several times in a frame if the frame is long, and not at all during a pause.
    fn telemetry(&mut self, context: &mut Context, telemetry: &Telemetry) {
        let _ = (context, telemetry);
    }

    /// The script is stopped, or the game closes. Isn't called after a crash. The hook removes
    /// what the script registered by itself.
    fn unload(&mut self, context: &mut Context) {
        let _ = context;
    }
}

/// Makes a type that implements [`Script`] the script of this crate. Use it once per crate.
#[macro_export]
macro_rules! script {
    ($script:ty) => {
        #[doc(hidden)]
        #[unsafe(no_mangle)]
        pub extern "C" fn krp_script_hook_script() -> *const $crate::abi::Descriptor {
            const { &$crate::runtime::descriptor::<$script>() }
        }
    };
}
