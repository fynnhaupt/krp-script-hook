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
//! # Asking, listening and acting
//!
//! A [`Context`] answers questions about the server as it is right now, such as
//! [`Context::standings`], and acts on it, such as with [`Context::kick`]. [`Script::event`] tells
//! what happens. Drivers go by their race number, and players, who may only watch, by their
//! [`PlayerId`].
//!
//! This one greets everybody:
//!
//! ```
//! # use krp_script_hook_sdk::Result;
//! use krp_script_hook_sdk::server::{Context, Event, Script};
//! # struct Greeter;
//!
//! impl Script for Greeter {
//! #   fn load(_context: &mut Context) -> Result<Self> { Ok(Self) }
//!     fn event(&mut self, context: &mut Context, event: &Event) {
//!         if let Event::PlayerJoined(player) = event
//!             && let Err(error) = context.send_chat_to(player.id, "Welcome!")
//!         {
//!             context.log().warning(error.to_string());
//!         }
//!     }
//! }
//! ```
//!
//! What the crate says about [the C runtime](crate), [threads](crate#threads) and
//! [crashes](crate#crashes) holds here as well: while a callback runs, the server stands still for
//! everybody on it.

pub mod abi;
mod data;
#[doc(hidden)]
pub mod runtime;

use std::marker::PhantomData;
use std::path::PathBuf;

use crate::context::{ask, check, fill, text};
use crate::{Lap, Log, Result, Session, SessionKind, Standing, TrackInfo};
use abi::{Api, ScriptId, Status, Str};

pub use data::*;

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

    /// Something happened on the server. Runs before the next [`frame`](Self::frame), also for what
    /// this script has done itself in a frame. What a script does in here is told one frame later:
    /// after a [`Context::restart_event`] in here, a frame comes with the new event before
    /// [`Event::EventStarted`] does.
    fn event(&mut self, context: &mut Context, event: &Event) {
        let _ = (context, event);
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

    fn list<T: Clone + Default>(&self, list: abi::List<T>) -> Vec<T> {
        // SAFETY: on the main thread, with room for as many as it says.
        fill(|out, room| unsafe { list(self.script, out, room) })
    }

    fn ask<T: Default>(&self, question: abi::Ask<T>) -> Option<T> {
        // SAFETY: on the main thread, with a place for the answer.
        ask(|out| unsafe { question(self.script, out) })
    }

    fn check(&self, status: Status) -> Result<()> {
        check(self.script, self.api.last_error, status)
    }
}

/// # Players
impl Context {
    /// Everybody who has joined and not left, spectators too. Who is still loading isn't in it.
    pub fn players(&self) -> Vec<Player> {
        self.list(self.api.players)
    }

    /// The player with this number, if still there.
    pub fn player(&self, id: PlayerId) -> Option<Player> {
        self.players().into_iter().find(|player| player.id == id)
    }

    /// The player who drives with this race number.
    pub fn player_with_number(&self, number: i32) -> Option<Player> {
        self.players()
            .into_iter()
            .find(|player| !player.is_spectator && player.number == number)
    }

    /// The karts on the track. They move about 33 times per second, less often than the frames
    /// come.
    pub fn karts(&self) -> Vec<Kart> {
        self.list(self.api.karts)
    }

    /// Writes to everybody, as the server. A text has no line breaks and at most 99 bytes in the
    /// code page of the server's Windows: one per character in most languages, two in Japanese,
    /// Chinese and Korean. A character that the code page doesn't have arrives as a question mark.
    pub fn send_chat(&mut self, text: &str) -> Result<()> {
        // SAFETY: on the main thread, and the text lives until the call returns.
        self.check(unsafe { (self.api.send_chat)(self.script, Str::new(text)) })
    }

    /// Writes to one player, which nobody else sees. As for [`send_chat`](Self::send_chat).
    pub fn send_chat_to(&mut self, player: PlayerId, text: &str) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.send_chat_to)(self.script, player, Str::new(text)) })
    }

    /// Removes a player from the server, who may come back.
    pub fn kick(&mut self, player: PlayerId) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.kick)(self.script, player) })
    }
}

/// # Event and sessions
impl Context {
    /// The session that runs. While the server waits for players, its kind is
    /// [`WAITING`](SessionKind::WAITING).
    pub fn session(&self) -> Option<Session> {
        self.ask(self.api.session)
    }

    /// The standings of the session, the leader first. Drivers who left with a lap stay in them.
    /// A disqualified driver can keep the place for a while: go by [`Standing::state`].
    pub fn standings(&self) -> Vec<Standing> {
        self.list(self.api.standings)
    }

    /// The drivers in the results: who belongs to the race numbers in the
    /// [standings](Self::standings).
    pub fn drivers(&self) -> Vec<Driver> {
        self.list(self.api.drivers)
    }

    /// The laps that a driver has completed in the session, by race number.
    pub fn laps(&self, number: i32) -> Vec<Lap> {
        // SAFETY: on the main thread, with room for as many as it says.
        fill(|out, room| unsafe { (self.api.laps)(self.script, number, out, room) })
    }

    /// The track of the event.
    pub fn track(&self) -> Option<TrackInfo> {
        self.ask(self.api.track)
    }

    /// The tracks that the server has, each layout for itself. Not every change to one of them is
    /// possible, see [`restart_event`](Self::restart_event).
    pub fn tracks(&self) -> Vec<Track> {
        self.list(self.api.tracks)
    }

    /// Disqualifies a driver by race number: the kart is off the track at once. Can't be undone.
    ///
    /// Works only in a race; from other sessions a player can only be [kicked](Self::kick).
    pub fn disqualify(&mut self, number: i32) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.disqualify)(self.script, number) })
    }

    /// Ends the session that runs, and starts this one 5 seconds later: practice, qualifying,
    /// warmup, prefinal or final. Its length is that of the server's settings.
    ///
    /// Needs a race event, not a testing day, and at least one driver. With `pause_session` in the
    /// server's settings, later sessions than that can't be started. Drivers on the track are
    /// back in the pit at once, and have to drive out again. If this is called again before the new
    /// session has begun, the last call counts.
    pub fn start_session(&mut self, kind: SessionKind) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.start_session)(self.script, kind) })
    }

    /// Starts the event again, on another track or in other weather if the plan says so. The
    /// results are gone, and all players choose their kart again and have to press "Start"; see
    /// [`LeaveReason::RESTART`]. What the plan changes stays for later restarts.
    ///
    /// The server stands still for up to 0.4 seconds.
    ///
    /// # Errors
    ///
    /// A restart can crash the games of the players, so it is refused in these cases, and the error
    /// says why:
    ///
    /// - Somebody is [on the track](Player::on_track) or [may be watching](Player::may_watch).
    ///   Announce the restart and wait. [`start_session`](Self::start_session) brings the drivers
    ///   into the pit, except on a testing day; then restart about 2 seconds later, before the new
    ///   session begins. In a race, [`disqualify`](Self::disqualify) does that for one driver. Who
    ///   watches can only be asked or [kicked](Self::kick), and a spectator always counts as
    ///   watching.
    /// - The new track has no file `line.tga` and the current one has. Of the game's own tracks,
    ///   only `ring_kartbahn` has none. This never passes, also with nobody connected: whoever was
    ///   on the current track would crash when he joins again. Choose another track, or start the
    ///   server on this one.
    ///
    /// Also refused are a track that the server doesn't have, and one with a licence (a file
    /// `<id>.key`), unless it is the current one: with a licence for another server, the server
    /// would end.
    ///
    /// Some things the server can't know. Who drives out or begins to watch in the very same moment
    /// still crashes, so don't restart as soon as nobody does. So does a driver who watches with
    /// the free camera right where the pit screen looks from. And on a track without `line.tga`,
    /// a player crashes who joins after he was on a track with one elsewhere, such as on another
    /// server, and hasn't closed his game since.
    pub fn restart_event(&mut self, plan: &EventPlan) -> Result<()> {
        fn pointer<T>(part: &Option<T>) -> *const T {
            part.as_ref().map_or(std::ptr::null(), std::ptr::from_ref)
        }
        // SAFETY: on the main thread, and the plan lives until the call returns.
        self.check(unsafe {
            (self.api.restart_event)(self.script, pointer(&plan.track), pointer(&plan.weather))
        })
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
