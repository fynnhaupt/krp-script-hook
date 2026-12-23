//! The library that scripts for krp-script-hook build against: a safe Rust API over the
//! hook's C interface.
//!
//! A script is a type that implements [`Script`], registered with [`script!`] in a crate of type
//! `cdylib`:
//!
//! ```
//! use krp_script_hook_sdk::{Color, Context, Result, Script, script};
//!
//! struct Hello;
//!
//! impl Script for Hello {
//!     fn load(_context: &mut Context) -> Result<Self> {
//!         Ok(Self)
//!     }
//!
//!     fn frame(&mut self, context: &mut Context) {
//!         context.draw().text((40.0, 40.0), 60.0, Color::WHITE, "Hello!");
//!     }
//! }
//!
//! script!(Hello);
//! ```
//!
//! Put the DLL into the game's folder as `scripts\hello\hello.dll`: the folder and the DLL have
//! the same name, which is the script's name. All scripts start with the game, so a new build
//! needs a new start of the game. What goes wrong is in the log:
//! `Documents\PiBoSo\Kart Racing Pro\krp-script-hook\log.txt`.
//!
//! For players' PCs that lack the Visual C++ runtime, link it into the DLL with this in
//! `.cargo/config.toml`:
//!
//! ```toml
//! [target.x86_64-pc-windows-msvc]
//! rustflags = ["-C", "target-feature=+crt-static"]
//! ```
//!
//! Scripts for a dedicated server are a kind of their own, see [`server`].
//!
//! # On a server
//!
//! The server decides whether scripts of players run. They stop when the player joins one, and start
//! anew once it has allowed them, usually before the player has loaded. Only a server that was
//! started with `krp-server.exe` can allow them, and it can forbid them too. On all others they stay
//! off, also in a session that a player hosts for others. If they were off there, they start
//! anew after the player has left; if they ran, they go on.
//! Alone, as in a test session, and in the menus they always run.
//!
//! So a script can be loaded and unloaded several times while the game runs. What has to last goes
//! into a file in [`Context::folder`]. The DLL stays in memory, so a `static` still has its old value
//! when the script starts anew: set it again in [`Script::load`].
//!
//! A script that starts during an event gets [`Event::Opened`] first, then the session and the
//! drivers, as if it had been there from the beginning.
//!
//! Without any script of the player, a server script can hold values of the player's kart and parts of
//! the HUD too; see [there](server#acting-on-a-players-game). Scripts here go first: they get what the
//! server holds, and the server has it again after their release.
//!
//! # Messages to and from the server
//!
//! If the server runs a script of the same name, the two are counterparts and can send each other
//! messages: [`Context::send_message`] sends one, and [`Script::message`] gets one. What they are and
//! how much goes through is described [for the server](server#messages).
//!
//! The server script goes first, as it is told when this one runs. Until the server has answered that,
//! which takes a moment after the player has joined, sending gives an error.
//!
//! The server script can also [share values](server#shared-state) that hold until it changes them:
//! [`Context::state`] reads one, and [`Event::StateChanged`] tells of a change.
//!
//! # Script messages
//!
//! Scripts that run side by side, in one player's game or on one server, can send each other script
//! messages. That works the same for both kinds of script, and needs no connection:
//!
//! ```
//! use krp_script_hook_sdk::{Context, Event, Result, Script};
//!
//! # struct Lights { are_on: bool }
//! impl Script for Lights {
//! #   fn load(_context: &mut Context) -> Result<Self> { Ok(Self { are_on: false }) }
//!     fn event(&mut self, context: &mut Context, event: &Event) {
//!         if let Event::ScriptStarted { name } = event
//!             && *name == "dashboard"
//!             && let Err(error) = context.send_script_message_to("dashboard", "lights", b"off")
//!         {
//!             context.log().warning(error.to_string());
//!         }
//!     }
//!
//!     fn script_message(&mut self, _context: &mut Context, script: &str, name: &str, data: &[u8]) {
//!         if script == "dashboard" && name == "switch" {
//!             self.are_on = data == b"on";
//!         }
//!     }
//! }
//! ```
//!
//! - [`Context::send_script_message_to`] sends a message to the script with a name, and
//!   [`Context::send_script_message`] to all others. [`Script::script_message`] gets them, with the
//!   sender's name. `send_message` and `message` have nothing to do with it: those are for the
//!   counterpart, which has the same name on the other side of the connection.
//! - They arrive with the next frame, before [`Script::frame`], once each and in the order they were
//!   sent. Hotkeys come before their frame, so what a script sends in [`Script::hotkey`] arrives with
//!   that one. The answer to a message arrives one frame after it at the earliest.
//! - [`Event::ScriptStarted`] and [`Event::ScriptStopped`] tell of the other scripts, and
//!   [`Context::runs_script`] asks for one. All scripts start one after another, so in
//!   [`Script::load`] some of the others don't run yet: wait for the event before sending to one.
//! - Messages that still wait are lost when all scripts stop, or when the one they are for crashes.
//! - A name has at most 64 bytes and the data 256 KiB. A script can send 256 messages and 4 MiB in
//!   each frame, counting a message to all once. More gives an error, and nothing is sent.
//! - Turning values into bytes is up to the scripts. Another script can be newer or older than
//!   expected, so check what comes.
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
mod content;
mod context;
mod controller;
mod data;
mod draw;
mod effects;
mod error;
mod event;
mod garage;
mod input;
mod kart;
mod log;
mod object;
mod panel;
mod replay;
#[doc(hidden)]
pub mod runtime;
mod scripts;
pub mod server;
mod session;
mod settings;
mod sound;
mod track_object;
mod view;
mod viewpoint;
#[cfg(doctest)]
mod wiki;
mod world;

pub use change::{Aid, KartValue, SetupChange, SetupChoices, SetupItem, WorldValue};
pub use content::*;
pub use context::Context;
pub use controller::*;
pub use data::*;
pub use draw::*;
pub use effects::*;
pub use error::{Error, Result};
pub use event::*;
pub use garage::*;
pub use input::*;
pub use kart::*;
pub use log::Log;
pub use object::*;
pub use panel::{Panel, Ui};
pub use replay::*;
pub use session::*;
pub use settings::*;
pub use sound::*;
pub use track_object::*;
pub use view::*;
pub use viewpoint::*;
pub use world::*;

/// A script. Register it with [`script!`].
///
/// All functions run on the game's main thread; see [Threads](crate#threads).
pub trait Script: Sized + 'static {
    /// Starts the script: with the game, and anew each time after it was stopped for
    /// [a server](crate#on-a-server). With an error it isn't started, and the error is logged.
    fn load(context: &mut Context) -> Result<Self>;

    /// Runs once per frame, on every screen of the game, also while it is paused or loading.
    fn frame(&mut self, context: &mut Context) {
        let _ = context;
    }

    /// A hotkey from [`Context::register_hotkey`] was pressed.
    fn hotkey(&mut self, context: &mut Context, hotkey: Hotkey) {
        let _ = (context, hotkey);
    }

    /// An input from [`Context::register_controller_hotkey`] was pressed.
    fn controller_hotkey(&mut self, context: &mut Context, input: &ControllerInput) {
        let _ = (context, input);
    }

    /// Something happened in the game. Runs before the [`frame`](Self::frame) that shows it.
    fn event(&mut self, context: &mut Context, event: &Event) {
        let _ = (context, event);
    }

    /// The player's kart was simulated for another 10 ms: 100 times per second while it is on the
    /// track, several times in a frame if the frame is long, and not at all during a pause.
    fn telemetry(&mut self, context: &mut Context, telemetry: &Telemetry) {
        let _ = (context, telemetry);
    }

    /// The [server script of the same name](crate#messages-to-and-from-the-server) has sent a
    /// message. Runs before the next [`frame`](Self::frame).
    fn message(&mut self, context: &mut Context, name: &str, data: &[u8]) {
        let _ = (context, name, data);
    }

    /// Another script in the player's game has sent a message; `script` is its name. See
    /// [Script messages](crate#script-messages). Runs before the next
    /// [`frame`](Self::frame).
    fn script_message(&mut self, context: &mut Context, script: &str, name: &str, data: &[u8]) {
        let _ = (context, script, name, data);
    }

    /// The script ends, as the game closes or the player joins [a server](crate#on-a-server). Isn't
    /// called after a crash, and a crashed script isn't started again. The hook removes what the
    /// script registered by itself, and what it held goes back.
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
