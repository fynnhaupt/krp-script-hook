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
//! # Messages
//!
//! A server script and the script of the same name in a player's game are counterparts, and can send
//! each other messages: a name, and bytes that mean what the two agree on. Both get them in their
//! `message` function. Scripts with other names never see them.
//!
//! The name of a script is that of its folder, so put both DLLs into a folder of the same name, one
//! in the server's `scripts` folder and one in the game's. Upper and lower case count.
//!
//! The server script goes first: [`Event::CounterpartStarted`] tells it that a player runs the
//! counterpart, and [`Context::runs_counterpart`] asks for it. This one shows a text to everybody who
//! joins with it, and hears when it was read:
//!
//! ```
//! # use krp_script_hook_sdk::Result;
//! use krp_script_hook_sdk::server::{Context, Event, Player, Script};
//! # struct Notices;
//!
//! impl Script for Notices {
//! #   fn load(_context: &mut Context) -> Result<Self> { Ok(Self) }
//!     fn event(&mut self, context: &mut Context, event: &Event) {
//!         if let Event::CounterpartStarted(player) = event
//!             && let Err(error) = context.send_message_to(player.id, "show", b"Drive fair!")
//!         {
//!             context.log().warning(error.to_string());
//!         }
//!     }
//!
//!     fn message(&mut self, context: &mut Context, player: &Player, name: &str, _data: &[u8]) {
//!         if name == "read" {
//!             context.log().info(format!("{} has read it", player.name));
//!         }
//!     }
//! }
//! ```
//!
//! - Messages arrive complete, once each, and in the order they were sent, also on a bad
//!   connection. They wait for the next frame on the other side.
//! - Only what is still on its way when the player leaves, loses the connection or loads again for a
//!   [restart of the event](Context::restart_event) is lost, without an error for the sender. If
//!   something must not get lost, let the counterpart answer it.
//! - A name has at most 64 bytes and the data 800. Turning values into bytes is up to the scripts.
//!   The name of the scripts themselves may have at most 100 bytes.
//! - All scripts together can send 16 KiB at once to each player, and then 16 KiB per second,
//!   because the connection is shared with laps and session states. A message counts with its data,
//!   both names and about 40 bytes more. A player's scripts have the same to the server.
//! - What can't be sent gives an error. A message to all goes to everybody who can get it, and gives an
//!   error if somebody can't.
//! - Don't trust what comes from a player: the player's hook or script can be a changed one. Only
//!   whom it is from is certain. So check it, and don't log or answer all of it.
//! - Where [the scripts of players are off](crate#on-a-server), nobody runs a counterpart.
//!
//! What the crate says about [the C runtime](crate), [threads](crate#threads) and
//! [crashes](crate#crashes) holds here as well: while a callback runs, the server stands still for
//! everybody on it.

pub mod abi;
mod data;
mod programme;
#[doc(hidden)]
pub mod runtime;

use std::marker::PhantomData;
use std::path::PathBuf;

use crate::context::{ask, check, fill, text};
use crate::{Lap, Log, Offence, Result, Session, SessionKind, Standing, TrackInfo};
use abi::{Api, Bytes, ScriptId, Status, Str};

pub use data::*;
pub use programme::*;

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

    /// The [counterpart](self#messages) of this script in a player's game has sent a message. Runs
    /// before the next [`frame`](Self::frame), in order with the [events](Self::event).
    ///
    /// The data can be anything, as a player's hook can be changed: check it.
    fn message(&mut self, context: &mut Context, player: &Player, name: &str, data: &[u8]) {
        let _ = (context, player, name, data);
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

    /// Removes a player from the server, who can't come back until the server has ended. A restart
    /// of the event doesn't end the ban, and nothing else lifts it.
    ///
    /// For a ban that lasts, keep the [`guid`](Player::guid) in a file in the
    /// [script's folder](Self::folder), and ban whom [`Event::PlayerJoined`] tells of with one from
    /// it.
    pub fn ban(&mut self, player: PlayerId) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.ban)(self.script, player) })
    }

    /// Whether a player is away, as the game counts it: no input for 300 seconds. A race doesn't
    /// wait for such a driver.
    pub fn is_away(&self, player: PlayerId) -> bool {
        // SAFETY: on the main thread.
        unsafe { (self.api.is_away)(self.script, player) }
    }
}

/// # The server
impl Context {
    /// The server itself: its name and places.
    pub fn server(&self) -> Option<ServerInfo> {
        self.ask(self.api.server)
    }

    /// Ends the server, as its button "Quit" does: a moment later all players are disconnected, and
    /// every script gets [`Script::unload`]. Nothing starts it again by itself.
    pub fn close_server(&mut self) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.close_server)(self.script) })
    }
}

/// # Messages
///
/// To the script of the same name in a player's game; see [Messages](self#messages).
impl Context {
    /// Whether this player runs the counterpart of this script, so that messages reach it.
    pub fn runs_counterpart(&self, player: PlayerId) -> bool {
        // SAFETY: on the main thread.
        unsafe { (self.api.runs_counterpart)(self.script, player) }
    }

    /// Sends a message to everybody who runs the counterpart.
    ///
    /// # Errors
    ///
    /// If nobody runs the counterpart, or if the name or the data is too long. Also if one of the
    /// players can't get it, mostly because the scripts have sent too much to this player in a short
    /// time: the error names those, and all others get the message. So don't send it to all again. If
    /// you have to know who gets it, use [`send_message_to`](Self::send_message_to) for each.
    pub fn send_message(&mut self, name: &str, data: &[u8]) -> Result<()> {
        // SAFETY: on the main thread, and name and data live until the call returns.
        self.check(unsafe {
            (self.api.send_message)(self.script, Str::new(name), Bytes::new(data))
        })
    }

    /// Sends a message to one player.
    ///
    /// # Errors
    ///
    /// If the player isn't there or doesn't run the counterpart, if the name or the data is too long,
    /// or if the scripts have sent too much to this player in a short time. Nothing is sent then.
    pub fn send_message_to(&mut self, player: PlayerId, name: &str, data: &[u8]) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe {
            (self.api.send_message_to)(self.script, player, Str::new(name), Bytes::new(data))
        })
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

    /// As [`standings`](Self::standings), of a session of this event by its kind and group, also of
    /// one that is over. Most sessions have only the group `0`: practice, qualifying and warmup get
    /// a second one when there are more drivers than fit on the track.
    ///
    /// Empty if the event doesn't have the session or it hasn't begun yet. When a session begins,
    /// its earlier results are gone, and so are those of all sessions that come after it in the
    /// event. A restart of the event clears everything. So for the results of a whole evening, keep
    /// them when a session reaches [`SessionState::OVER`](crate::SessionState::OVER) or
    /// [`SessionState::COMPLETED`](crate::SessionState::COMPLETED).
    ///
    /// [`Standing::in_pit`] is always `false` for a session that doesn't run.
    pub fn standings_of(&self, kind: SessionKind, group: i32) -> Vec<Standing> {
        // SAFETY: on the main thread, with room for as many as it says.
        fill(|out, room| unsafe { (self.api.standings_of)(self.script, kind, group, out, room) })
    }

    /// As [`laps`](Self::laps), of a session of this event as for
    /// [`standings_of`](Self::standings_of).
    pub fn laps_of(&self, kind: SessionKind, group: i32, number: i32) -> Vec<Lap> {
        // SAFETY: as above.
        fill(|out, room| unsafe { (self.api.laps_of)(self.script, kind, group, number, out, room) })
    }

    /// The starting grid of the race that runs, as race numbers: the first one starts from the first
    /// place. Who had left before the race isn't in it. Empty in other sessions.
    pub fn starting_grid(&self) -> Vec<i32> {
        self.list(self.api.starting_grid)
    }

    /// The penalties that a driver has got in the race that runs, by race number, the oldest first.
    /// Empty in other sessions.
    pub fn penalties(&self, number: i32) -> Vec<Penalty> {
        // SAFETY: as above.
        fill(|out, room| unsafe { (self.api.penalties)(self.script, number, out, room) })
    }

    /// The setup of a driver's kart by race number, from
    /// [`Event::SetupChanged`] on until the driver leaves. It has no notes: those are the
    /// driver's own.
    pub fn setup(&self, number: i32) -> Option<KartSetup> {
        // SAFETY: on the main thread, with a place for the answer.
        ask(|out| unsafe { (self.api.setup)(self.script, number, out) })
    }

    /// The name, programme and rules that the event has now. [`restart_event`](Self::restart_event)
    /// changes them.
    pub fn event_settings(&self) -> Option<EventSettings> {
        self.ask(self.api.event_settings)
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

    /// Gives a driver a time penalty by race number: whole seconds, from 1 to 86,400, that count
    /// into the race time, [`Standing::penalty`]. The players read it with the offence, and
    /// [`Event::Penalty`] tells of it. Can't be taken back.
    ///
    /// # Errors
    ///
    /// Outside a race, for a driver who is out of it, and for one with five penalties already: the
    /// game would disqualify for the sixth, which [`disqualify`](Self::disqualify) does openly.
    pub fn give_penalty(&mut self, number: i32, offence: Offence, seconds: u32) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.give_penalty)(self.script, number, offence, seconds) })
    }

    /// Puts a driver to the last place by race number, as the game does for being too slow in the
    /// rolling start. It counts only among drivers without a completed lap; from then on the game
    /// goes by laps and times. So it is for offences at the start: later, use
    /// [`give_penalty`](Self::give_penalty). Of several such drivers, the one dropped later is
    /// behind. Can't be taken back.
    ///
    /// # Errors
    ///
    /// As for [`give_penalty`](Self::give_penalty), and for a driver who has completed a lap.
    pub fn drop_to_last(&mut self, number: i32, offence: Offence) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.drop_to_last)(self.script, number, offence) })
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

    /// Starts the event again: on another track, in other weather, with another name, programme or
    /// rules, as the plan says. The results are gone, and all players choose their kart again and have to press "Start"; see
    /// [`LeaveReason::RESTART`]. What the plan changes stays for later restarts.
    ///
    /// The practice, qualifying or warmup, whichever is first, starts by itself as soon as a driver
    /// is there. If the event has only races, it waits for [`start_session`](Self::start_session).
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
    /// would end. So is what the event can't have: a value outside the range that the
    /// [plan's function](EventPlan) gives, an event without any session, lengths or a kind of start
    /// on a testing day, and other sessions than qualifying and final in a quick race.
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
        let plan = abi::Plan {
            track: pointer(&plan.track),
            weather: pointer(&plan.weather),
            name: pointer(&plan.name),
            practice: pointer(&plan.practice),
            qualifying: pointer(&plan.qualifying),
            warmup: pointer(&plan.warmup),
            prefinal: pointer(&plan.prefinal),
            race: pointer(&plan.race),
            warmup_lap: pointer(&plan.warmup_lap),
            start: pointer(&plan.start),
            rules: pointer(&plan.rules),
        };
        // SAFETY: on the main thread, and the plan lives until the call returns.
        self.check(unsafe { (self.api.restart_event)(self.script, &raw const plan) })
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
