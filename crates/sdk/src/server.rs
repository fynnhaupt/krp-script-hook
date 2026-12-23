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
//! # Commands
//!
//! A script registers a command with [`Context::register_command`], and a player writes it into the
//! chat, with `/` in front:
//!
//! ```
//! # use krp_script_hook_sdk::{Error, Offence, Result};
//! use krp_script_hook_sdk::server::{Argument, Command, CommandCall, Context, Script};
//! # struct Judge;
//!
//! impl Script for Judge {
//!     fn load(context: &mut Context) -> Result<Self> {
//!         let penalty = Command::new("penalty", "Gives a driver a time penalty")
//!             .with(Argument::number("driver"))
//!             .with(Argument::number("seconds"));
//!         context.register_command(&penalty)?;
//!         Ok(Self)
//!     }
//!
//!     fn command(&mut self, context: &mut Context, call: &CommandCall) -> Result<()> {
//!         if call.player.guid != "0123456789ABCDEF" {
//!             return Err(Error::new("only for marshals"));
//!         }
//!         let seconds = call.number("seconds")?.unsigned_abs();
//!         context.give_penalty(call.number("driver")?, Offence::CUTTING, seconds)?;
//!         context.send_chat_to(call.player.id, "Done.")
//!     }
//! }
//! ```
//!
//! - Nobody else sees a command, no script gets it as an [`Event::Chat`], and it isn't in the
//!   server's chat log. The player reads the own line as always.
//! - The server checks the arguments. If one is missing, too many or not a number, the script isn't
//!   called, and the player reads `Write /penalty <driver> <seconds>`. The error that
//!   [`Script::command`] returns goes to the player too.
//! - `/help` lists the commands of all scripts, and `/help penalty` tells how one is used.
//! - As long as any script has a command, all other text that starts with `/` is answered with "There is no
//!   command" and not shown to the others. So a command with a typing error stays secret too. While no
//!   script has one, and none has held a [poll](self#polls), it is chat like all else.
//! - Everybody can write every command and sees it in the list. Who may use it is up to the script:
//!   check [`Player::guid`], not the name, which a player chooses.
//! - The arguments come from a player, so a changed game can send any text in them. The server keeps to
//!   what fits in a line of the chat, and takes out control characters.
//! - Each player can write five commands at once, and then one per second. What is more is dropped, and
//!   the player is told so.
//! - A server with `disable` in the section `[chat]` of its `server.ini` gets no commands: the players'
//!   games don't send them.
//!
//! # Polls
//!
//! A script asks all players with [`Context::start_poll`]:
//!
//! ```
//! # use krp_script_hook_sdk::{Result, SessionKind};
//! use krp_script_hook_sdk::server::{CommandCall, Context, Event, Poll, Script};
//! # struct Again;
//!
//! impl Script for Again {
//! #   fn load(_context: &mut Context) -> Result<Self> { Ok(Self) }
//!     fn command(&mut self, context: &mut Context, _call: &CommandCall) -> Result<()> {
//!         let poll = Poll::new("Qualify once more?", 30).with("Yes").with("No");
//!         context.start_poll(&poll)
//!     }
//!
//!     fn event(&mut self, context: &mut Context, event: &Event) {
//!         if let Event::PollEnded(result) = event
//!             && result.winner() == Some(0)
//!             && let Err(error) = context.start_session(SessionKind::QUALIFYING)
//!         {
//!             context.log().warning(error.to_string());
//!         }
//!     }
//! }
//! ```
//!
//! - The players read the question and the answers in the chat, and vote with `/vote 1`. That is a
//!   [command](self#commands): nobody else sees it. `/vote` alone tells how the poll stands.
//! - When the time is up, the players read the result, and the script gets
//!   [`Event::PollEnded`].
//! - Everybody who is there has one vote, spectators and [muted](Context::mute) players too. Who votes
//!   again changes the vote.
//! - Only the votes of those who are still there at the end count. Who leaves takes the vote along, and
//!   can vote again after coming back. A [restart of the event](Context::restart_event) counts as
//!   leaving, so all votes are gone then, but the poll goes on.
//! - Who joins during a poll is asked too.
//! - It goes by connection and not by licence, so a player with two licences and two games has two
//!   votes.
//! - There is one poll at a time on the server, of whichever script.
//! - Once any script has held a poll, text that starts with `/` is no longer chat, as described for
//!   commands.
//!
//! **The game's own polls** are something else: a player starts one with `!kick`, `!eject`, `!black`,
//! `!start` or `!track reset` and has no rights for it. They can only ask what the game knows.
//! [`Event::GamePollStarted`] and [`Event::GamePollEnded`] tell of them, also of one from a player who
//! still loads, so before his [`Event::PlayerJoined`], and
//! [`Context::stop_game_poll`] stops one. With `polls_disable` in the section `[connection]` of the
//! server's `server.ini` there are none at all, and polls of scripts still work.
//!
//! # Admins
//!
//! An admin is a player who joined with the server's `admin_password`, or to whom the operator
//! (`!admin` in the server's window) or a script ([`Context::set_admin`]) gave the right.
//! [`Context::is_admin`] tells who is one.
//!
//! <div class="warning">
//!
//! **An admin can crash the games of all players.** He can start the event again from his game at any
//! time. The game does that at once: the checks of [`Context::restart_event`] don't apply, and no
//! script can prevent it. Whoever is on the track or watches live loses his game then, and a wrong track can end
//! the server. An admin can also kick and ban everybody, other admins and script authors included. So
//! give the right only to people you would hand the server itself. For all else, let a
//! [command](self#commands) of a script do just the one thing, for the licences on a list, as the
//! example `server_marshal` does.
//!
//! </div>
//!
//! [`Event::AdminOrder`] tells what an admin orders from his game. It comes after the fact, and also from
//! one who still loads, so before his [`Event::PlayerJoined`].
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
//! - Only what is still waiting or on its way is lost without an error for the sender, when the player
//!   leaves, loses the connection or loads again for a
//!   [restart of the event](Context::restart_event), or when one of the two scripts stops. If
//!   something must not get lost, let the counterpart answer it.
//! - A name has at most 64 bytes and the data 256 KiB. Turning values into bytes is up to the
//!   scripts. The name of the scripts themselves may have at most 100 bytes.
//! - A message of up to 800 bytes goes at once. A larger one goes bit by bit, 256 KiB in about 17
//!   seconds, or in some minutes while other scripts send as much as they can. What the script sends
//!   after it waits behind it, and also behind [shared state](#shared-state) that is not sent yet.
//!   Other scripts can still send, but only one large message at a time goes to each player.
//! - All scripts together can send 16 KiB at once to each player, and then 16 KiB per second,
//!   because the connection is shared with laps and session states. A message counts with its data,
//!   both names and about 40 bytes more. A player's scripts have the same to the server. Large
//!   messages keep to that by themselves: each script can have two of the largest waiting for each
//!   player.
//! - What can't be sent gives an error. A message to all goes to everybody who can get it, and gives an
//!   error if somebody can't.
//! - Don't trust what comes from a player: the player's hook or script can be a changed one. Only
//!   whom it is from is certain. So check it, and don't log or answer all of it.
//! - Where [the scripts of players are off](crate#on-a-server), nobody runs a counterpart.
//!
//! Server scripts can send script messages to each other as well, see
//! [Script messages](crate#script-messages).
//!
//! # Shared state
//!
//! For what holds until it changes, such as the score of a match, a server script sets a value under
//! a key with [`Context::set_state`]. Its counterparts read it with
//! [`Context::state`](crate::Context::state) and hear of each change with
//! [`Event::StateChanged`](crate::Event::StateChanged). Who joins later gets all of it by itself.
//!
//! ```
//! # use krp_script_hook_sdk::Result;
//! use krp_script_hook_sdk::server::{Context, Event, Script};
//! # struct Laps { count: u32 }
//!
//! impl Script for Laps {
//! #   fn load(_context: &mut Context) -> Result<Self> { Ok(Self { count: 0 }) }
//!     fn event(&mut self, context: &mut Context, event: &Event) {
//!         if let Event::Lap(_) = event {
//!             self.count += 1;
//!             if let Err(error) = context.set_state("laps", &self.count.to_le_bytes()) {
//!                 context.log().warning(error.to_string());
//!             }
//!         }
//!     }
//! }
//! ```
//!
//! - [`Context::set_player_state`] sets a value for one player, which goes before the one for all.
//! - Only the newest value counts: if one changes faster than it can be sent, the player never sees
//!   those in between. Use messages for what has to arrive each time.
//! - When a message arrives, all values are at least as new as when it was sent. That includes the
//!   first message after [`Event::CounterpartStarted`].
//! - A key has at most 64 bytes. All values of a script for all players may have 64 KiB together,
//!   and so may those for each player. Each counts with its key and 64 bytes more.
//! - Values share the limit of the messages, but wait instead of giving an error: 64 KiB take about
//!   4 seconds if nothing else is sent.
//! - The values for all stay until the script changes them or stops, also when
//!   [the event starts again](Context::restart_event). Those for a player end when the player
//!   leaves, and a restart of the event counts as that too.
//! - Players can't change the state. Let them send a message instead.
//!
//! # Acting on a player's game
//!
//! A server script can also do some things in the game of a player who has krp-script-hook, without a
//! counterpart there, for one player or for all: show a text with [`Context::show_text`], play a tone
//! with [`Context::play_tone`], hold a value of the player's own kart with
//! [`Context::hold_kart_value`], and hide a part of the game's HUD with [`Context::hide_hud`].
//!
//! ```
//! # use krp_script_hook_sdk::Result;
//! use krp_script_hook_sdk::KartValue;
//! use krp_script_hook_sdk::server::{Context, Event, ScreenText, Script};
//! # struct Handicap;
//!
//! impl Script for Handicap {
//!     fn load(context: &mut Context) -> Result<Self> {
//!         // For all, also for those who join later
//!         context.show_text(None, "title", &ScreenText::new("Handicap race"))?;
//! #       Ok(Self)
//!     }
//!
//!     fn event(&mut self, context: &mut Context, event: &Event) {
//!         if let Event::HookReady(player) = event
//!             && player.name == *"Max"
//!             && let Err(error) = context.hold_kart_value(Some(player.id), KartValue::POWER, 0.9)
//!         {
//!             context.log().warning(error.to_string());
//!         }
//!     }
//! }
//! ```
//!
//! - It works also where [the scripts of players are off](crate#on-a-server).
//! - [`Event::HookReady`] tells that a player can be reached, a moment after
//!   [`Event::PlayerJoined`], and [`Context::can_act_on`] asks for it. Without krp-script-hook, or
//!   with a version from before this, a player never can. For a fair race, look at who can't before
//!   changing the karts of the others.
//! - What is held for all stays until the script releases it or stops, also when
//!   [the event starts again](Context::restart_event). What is held for one player ends too when the
//!   player leaves, and a restart of the event counts as that. The player's own settings are back
//!   then, and when the connection ends. If the server is killed or its network fails, the player's
//!   game doesn't notice, and all of it stays until the player leaves.
//! - **The player's own scripts go first.** A kart value or a part of the HUD that one of them holds
//!   stays with it, and this script isn't told. As soon as that one lets go, the server's counts. So
//!   where it matters, [forbid scripts of players](crate#on-a-server), and even then a changed
//!   hook can leave out everything: it is no protection against cheating.
//! - Only the newest state counts: if something changes faster than it can be sent, at most 4 KiB per
//!   second to each player, the player doesn't see all steps.
//! - The player's hook checks everything again, and the player's log says what the server does.
//!
//! # Players with other versions
//!
//! A player's krp-script-hook can be older or newer than the server's krp-server. What both know goes
//! on working. With one from before there were shared state and large messages, sending more than 800
//! bytes gives an error, the counterpart has no state, and the server's log has a warning for each
//! such player. [`Context::hook_version`] tells a script which version a player has.
//!
//! What the crate says about [the C runtime](crate), [threads](crate#threads) and
//! [crashes](crate#crashes) holds here as well: while a callback runs, the server stands still for
//! everybody on it.

pub mod abi;
mod acting;
mod command;
mod data;
mod poll;
mod programme;
#[doc(hidden)]
pub mod runtime;
mod scripts;

use std::marker::PhantomData;
use std::path::PathBuf;

use crate::context::{ask, check, fill, text};
use crate::{
    Ground, KartState, Lap, Log, Offence, Pose, Result, Segment, Session, SessionKind, Standing,
    TrackInfo, TrackPosition, Vec3, Weather,
};
use abi::{Api, Bytes, ScriptId, Status, Str};

pub use crate::Checkpoint;
pub use acting::{ScreenText, Tone};
pub use command::*;
pub use data::*;
pub use poll::*;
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

    /// Somebody wants to join: whether this script refuses that, and why. Without this function it
    /// refuses nobody.
    ///
    /// ```
    /// # use krp_script_hook_sdk::Result;
    /// use krp_script_hook_sdk::server::{Applicant, Context, Refusal, Script};
    /// # struct Guests { list: Vec<String> }
    ///
    /// impl Script for Guests {
    /// #   fn load(_context: &mut Context) -> Result<Self> { Ok(Self { list: vec![] }) }
    ///     fn refuses(&mut self, _context: &Context, applicant: &Applicant) -> Option<Refusal> {
    ///         let is_guest = self.list.iter().any(|guid| applicant.guid == guid.as_str());
    ///         (!is_guest).then_some(Refusal::NOT_LISTED)
    ///     }
    /// }
    /// ```
    ///
    /// Runs before the player loads anything, and at once: the player's game waits for the answer. So
    /// be quick, and do nothing here but answer, which is why the context can only be asked. The first
    /// script that refuses decides, and the others aren't asked. If one crashes here, it is switched
    /// off and refuses nobody any more.
    ///
    /// Who isn't refused can still fail at the game's own checks, so the player is only there with
    /// [`Event::PlayerJoined`]. After a [restart of the event](Context::restart_event) all players
    /// join again, and are asked about again.
    ///
    /// A spectator who [becomes a driver](Event::BecameDriver) later isn't asked about again.
    ///
    /// Go by the [`guid`](Applicant::guid) where you can: the game checks the licence, but a name is
    /// free to choose.
    fn refuses(&mut self, context: &Context, applicant: &Applicant) -> Option<Refusal> {
        let _ = (context, applicant);
        None
    }

    /// The [counterpart](self#messages) of this script in a player's game has sent a message. Runs
    /// before the next [`frame`](Self::frame), in order with the [events](Self::event).
    ///
    /// The data can be anything, as a player's hook can be changed: check it.
    fn message(&mut self, context: &mut Context, player: &Player, name: &str, data: &[u8]) {
        let _ = (context, player, name, data);
    }

    /// A player has written a [command](self#commands) of this script, with arguments that fit it.
    /// Runs before the next [`frame`](Self::frame), in order with the [events](Self::event).
    ///
    /// The player reads the error, cut to a line of the chat, and nobody else does. After a success the
    /// player reads nothing but what the script writes itself.
    fn command(&mut self, context: &mut Context, call: &CommandCall) -> Result<()> {
        let _ = (context, call);
        Ok(())
    }

    /// Another script on this server has sent a message; `script` is its name. See
    /// [Script messages](crate#script-messages). Runs before the next
    /// [`frame`](Self::frame), after the [events](Self::event).
    fn script_message(&mut self, context: &mut Context, script: &str, name: &str, data: &[u8]) {
        let _ = (context, script, name, data);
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

    /// The full state of a kart by its race number, if it is on the track. As new as
    /// [`karts`](Self::karts).
    ///
    /// **Don't trust it.** It is what the player's own game says about the kart, and a changed game
    /// can say anything. The server doesn't check it, so take it for a display or a hint to a
    /// marshal, not as a proof. Only what the ground is like under the wheels is the server's own
    /// answer, for the place where the player's game says the kart is.
    ///
    /// Players' games don't send everything. Here these are always `0`: the acceleration, the fuel,
    /// the temperatures, the engine's damage, the distance, the time and the ride height, and of a
    /// [`Wheel`](crate::Wheel) the load, the wear, the temperatures, the pressure, the camber and
    /// the dirt. Its radius is the one without load. Of what is sent, much is rounded, such as the
    /// throttle to 0.01 and the engine speed to 45 revolutions per minute, and the slip of a tyre
    /// ends at 10.
    pub fn kart_state(&self, number: i32) -> Option<KartState> {
        // SAFETY: on the main thread, with a place for the answer.
        ask(|out| unsafe { (self.api.kart_state)(self.script, number, out) })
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

    /// Lets players write a [command](self#commands), which [`Script::command`] then gets. Upper and lower
    /// case don't count in its name. If this script has registered the name before, the new command
    /// takes the place of the old one. All commands of a script go when it stops.
    ///
    /// # Errors
    ///
    /// The first script that registers a name keeps it; for others this fails with
    /// [`Error::Taken`](crate::Error::Taken). The scripts start in the order of their names. `help` and
    /// `vote` belong to krp-server itself.
    ///
    /// It also fails for what players can't write or read:
    ///
    /// - The names of the command and its arguments have 1 to 20 characters: letters from `a` to `z`
    ///   in either case, digits, `-` and `_`. The arguments have different names, and there are at most 8 of them.
    /// - Nothing can follow a [text](Argument::text), and only optional arguments can follow an
    ///   [optional](Argument::optional) one.
    /// - The line that tells how to write the command and the help text must each fit into a line, as
    ///   for [`send_chat`](Self::send_chat).
    pub fn register_command(&mut self, command: &Command) -> Result<()> {
        let arguments: Vec<_> = command
            .arguments
            .iter()
            .map(|argument| abi::Argument {
                name: Str::new(&argument.name),
                kind: argument.kind,
                is_optional: argument.is_optional,
            })
            .collect();
        let command = abi::Command {
            name: Str::new(&command.name),
            help: Str::new(&command.help),
            arguments: arguments.as_ptr(),
            argument_count: arguments.len(),
        };
        // SAFETY: on the main thread, and the command lives until the call returns.
        self.check(unsafe { (self.api.register_command)(self.script, &raw const command) })
    }

    /// Keeps a player quiet: nobody gets what he writes, neither to all nor to one player, and scripts
    /// get no [`Event::Chat`] for it. He is told that he is muted when he tries. His
    /// [commands](self#commands) still work.
    ///
    /// It goes by the licence, so it holds when he leaves and comes back: a script can end it only while
    /// he is there. It ends with [`unmute`](Self::unmute), or
    /// when this script or the server stops. If several scripts have muted him, each has to end it.
    pub fn mute(&mut self, player: PlayerId) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.mute)(self.script, player) })
    }

    /// Lets a player write again whom this script has [muted](Self::mute). Does nothing if it
    /// hasn't, and fails if the player isn't there.
    pub fn unmute(&mut self, player: PlayerId) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.unmute)(self.script, player) })
    }

    /// Whether any script has [muted](Self::mute) a player.
    pub fn is_muted(&self, player: PlayerId) -> bool {
        // SAFETY: on the main thread.
        unsafe { (self.api.is_muted)(self.script, player) }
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
    /// [script's folder](Self::folder), and [refuse](Script::refuses) whoever comes with one from it.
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

/// # Polls
///
/// See [Polls](self#polls).
impl Context {
    /// Asks all players a question, and lets them vote until its time is up. The players read it in the
    /// chat, and the result as well.
    ///
    /// # Errors
    ///
    /// Only one poll runs at a time: while another script has one, this fails with
    /// [`Error::Taken`](crate::Error::Taken). It also fails while this script has one itself, and for a
    /// poll that players couldn't read or answer:
    ///
    /// - It has 2 to [`MOST_ANSWERS`](Poll::MOST_ANSWERS) answers, all different, and takes 5 to 3,600
    ///   seconds.
    /// - The question and each answer must fit into a line, as for [`send_chat`](Self::send_chat). There
    ///   the server adds up to 20 bytes to each of them.
    pub fn start_poll(&mut self, poll: &Poll) -> Result<()> {
        let answers: Vec<_> = poll.answers.iter().map(|answer| Str::new(answer)).collect();
        let poll = abi::Poll {
            question: Str::new(&poll.question),
            seconds: poll.seconds,
            answers: answers.as_ptr(),
            answer_count: answers.len(),
        };
        // SAFETY: on the main thread, and the poll lives until the call returns.
        self.check(unsafe { (self.api.start_poll)(self.script, &raw const poll) })
    }

    /// How the poll of this script stands. None if it has none.
    pub fn poll(&self) -> Option<PollState> {
        self.ask(self.api.poll)
    }

    /// Ends the poll of this script now, before its time is up. The votes so far count, and the result
    /// comes with [`Event::PollEnded`] as always. Does nothing if this script has none.
    pub fn end_poll(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.api.end_poll)(self.script) };
    }

    /// Ends the poll of this script without a result, which the players are told. Does nothing if this
    /// script has none. A script that stops cancels its poll too.
    pub fn cancel_poll(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.api.cancel_poll)(self.script) };
    }

    /// Stops the [game's own poll](self#polls) that runs. The players read that it was rejected, and
    /// [`Event::GamePollEnded`] comes with the votes so far. The game allows the next one 60
    /// seconds after the start of this one.
    ///
    /// # Errors
    ///
    /// If none runs.
    pub fn stop_game_poll(&mut self) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.stop_game_poll)(self.script) })
    }
}

/// # Admins
///
/// See [Admins](self#admins).
impl Context {
    /// Whether a player is an admin.
    pub fn is_admin(&self, player: PlayerId) -> bool {
        // SAFETY: on the main thread.
        unsafe { (self.api.is_admin)(self.script, player) }
    }

    /// Makes a player an admin, or takes the right away, also from somebody who came with the
    /// password. Nobody tells the player. It holds until the player leaves, also when the event starts again or this
    /// script stops. Does nothing if it is so already.
    ///
    /// **An admin can crash the games of all players and ban them.** Read the
    /// [warning](self#admins) before you use this.
    ///
    /// Who knows the password is an admin again after coming back. To keep somebody out, use
    /// [`ban`](Self::ban).
    pub fn set_admin(&mut self, player: PlayerId, is_admin: bool) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.set_admin)(self.script, player, is_admin) })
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

    /// Sends a [message](self#messages) to everybody who runs the counterpart.
    ///
    /// # Errors
    ///
    /// If nobody runs the counterpart, or if the name or the data is too long. Also if one of the
    /// players can't get it, mostly because the scripts have sent too much to this player in a short
    /// time, or because the player's krp-script-hook is too old for more than 800 bytes. The error
    /// names those, and all others get the message, so don't send it to all again. If you have to
    /// know who gets it, use [`send_message_to`](Self::send_message_to) for each.
    pub fn send_message(&mut self, name: &str, data: &[u8]) -> Result<()> {
        // SAFETY: on the main thread, and name and data live until the call returns.
        self.check(unsafe {
            (self.api.send_message)(self.script, Str::new(name), Bytes::new(data))
        })
    }

    /// Sends a [message](self#messages) to the counterpart of one player.
    ///
    /// # Errors
    ///
    /// If the player isn't there or doesn't run the counterpart, if the name or the data is too long,
    /// if the scripts have sent too much to this player in a short time, or if the player's
    /// krp-script-hook is too old for more than 800 bytes. Nothing is sent then.
    pub fn send_message_to(&mut self, player: PlayerId, name: &str, data: &[u8]) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe {
            (self.api.send_message_to)(self.script, player, Str::new(name), Bytes::new(data))
        })
    }

    /// The version of krp-script-hook that this player has, whether or not a counterpart runs there.
    ///
    /// The player's hook tells it a moment after [`Event::PlayerJoined`]. If there is still none after
    /// a second or two, the player has no hook, or one from before it told its version. The first
    /// versions that told it did so only where [scripts of players are allowed](crate#on-a-server).
    /// Like all that comes from a player, it can be made up.
    pub fn hook_version(&self, player: PlayerId) -> Option<HookVersion> {
        // SAFETY: on the main thread, with a place for the answer.
        ask(|out| unsafe { (self.api.hook_version)(self.script, player, out) })
    }
}

/// # Shared state
///
/// For the scripts of the same name in the players' games; see [Shared state](self#shared-state).
impl Context {
    /// Sets a value for all players, also for those who join later. Nothing happens if it is the one
    /// that is there already.
    ///
    /// # Errors
    ///
    /// If the key has more than 64 bytes or a zero in it, or if all values together would have more
    /// than 64 KiB. The value is as before then.
    pub fn set_state(&mut self, key: &str, value: &[u8]) -> Result<()> {
        // SAFETY: on the main thread, and key and value live until the call returns.
        self.check(unsafe { (self.api.set_state)(self.script, Str::new(key), Bytes::new(value)) })
    }

    /// Takes away the value that [`set_state`](Self::set_state) has set.
    pub fn clear_state(&mut self, key: &str) {
        // SAFETY: on the main thread, and the key lives until the call returns.
        unsafe { (self.api.clear_state)(self.script, Str::new(key)) };
    }

    /// Sets a value for one player, which goes before the one for all. The player doesn't have to run
    /// the counterpart yet. It ends when the player [leaves](Event::PlayerLeft).
    ///
    /// # Errors
    ///
    /// If the player isn't there, and as for [`set_state`](Self::set_state).
    pub fn set_player_state(&mut self, player: PlayerId, key: &str, value: &[u8]) -> Result<()> {
        // SAFETY: as for `set_state`.
        self.check(unsafe {
            (self.api.set_player_state)(self.script, player, Str::new(key), Bytes::new(value))
        })
    }

    /// Takes away the value that [`set_player_state`](Self::set_player_state) has set. The player
    /// has the one for all again, if there is one.
    pub fn clear_player_state(&mut self, player: PlayerId, key: &str) {
        // SAFETY: as for `clear_state`.
        unsafe { (self.api.clear_player_state)(self.script, player, Str::new(key)) };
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
    /// a second one, `1`, when there are more drivers than `series_maxdrivers` in the server's
    /// settings, which is 36 if not set.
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

    /// Changes the starting grid of the race that has begun: the drivers with these race numbers get
    /// the first places, in this order. All others follow in the order they had, so an empty list
    /// changes nothing. The players' games get the new grid at once.
    ///
    /// Call it as soon as the race begins, with its [`PRE_START`](crate::SessionState::PRE_START):
    ///
    /// ```
    /// # use krp_script_hook_sdk::Result;
    /// use krp_script_hook_sdk::SessionState;
    /// use krp_script_hook_sdk::server::{Context, Event, Script};
    /// # struct Reversed;
    ///
    /// impl Script for Reversed {
    /// #   fn load(_context: &mut Context) -> Result<Self> { Ok(Self) }
    ///     fn event(&mut self, context: &mut Context, event: &Event) {
    ///         if let Event::SessionState(SessionState::PRE_START) = event {
    ///             let mut grid = context.starting_grid();
    ///             grid.reverse();
    ///             if let Err(error) = context.set_grid(&grid) {
    ///                 context.log().warning(error.to_string());
    ///             }
    ///         }
    ///     }
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// Outside a race, and once the start has begun. Also as soon as one driver is on the track: the
    /// game disqualifies whoever isn't on his place for 5 seconds. And for a number that isn't on the
    /// [grid](Self::starting_grid) or is there twice. The grid is as before then.
    pub fn set_grid(&mut self, first: &[i32]) -> Result<()> {
        // SAFETY: on the main thread, and the list lives until the call returns.
        self.check(unsafe { (self.api.set_grid)(self.script, first.as_ptr(), first.len()) })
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
    /// warmup, prefinal or final. While the server [waits](SessionKind::WAITING), it starts at once.
    /// Its length is that in [`event_settings`](Self::event_settings).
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
    /// rules, as the plan says. The results are gone, and all players choose their kart again and
    /// have to press "Start"; see [`LeaveReason::RESTART`]. What the plan changes stays for later restarts.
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

/// # The track
///
/// While the server has an event. Points and places are the same as for a script in a player's game.
impl Context {
    /// The pieces of the track's centre line, in driving direction.
    pub fn centre_line(&self) -> Vec<Segment> {
        self.list(self.api.centre_line)
    }

    /// The highest ground below a point, or up to half a metre above it. Walls and objects don't
    /// count.
    pub fn ground(&self, below: Vec3) -> Option<Ground> {
        // SAFETY: on the main thread, with a place for the answer.
        ask(|out| unsafe { (self.api.ground)(self.script, below, out) })
    }

    /// Where a point is along the track, if there is ground.
    pub fn track_position(&self, point: Vec3) -> Option<TrackPosition> {
        // SAFETY: as above.
        ask(|out| unsafe { (self.api.track_position)(self.script, point, out) })
    }

    /// The place on the ground of a position along the track, facing in driving direction.
    pub fn track_pose(&self, position: TrackPosition) -> Option<Pose> {
        // SAFETY: as above.
        ask(|out| unsafe { (self.api.track_pose)(self.script, position, out) })
    }

    /// The lines that a kart must cross on every lap, in the order of the track's file. They are
    /// the game's only track limits: whoever misses one has cut.
    pub fn checkpoints(&self) -> Vec<Checkpoint> {
        self.list(self.api.checkpoints)
    }

    /// The middle of each pit stall, facing as its kart does. The game puts a kart ahead of the
    /// middle, with its front wheels at the front end of the stall.
    pub fn pit_stalls(&self) -> Vec<Pose> {
        self.list(self.api.pit_stalls)
    }

    /// The middle of each place of the starting grid, the pole first, facing as its kart does.
    pub fn grid(&self) -> Vec<Pose> {
        self.list(self.api.grid)
    }
}

/// # Weather and the ground
///
/// All drivers get what is changed here while they drive, without a new start of the event. Each
/// change to the ground reaches a player within seconds; rubber and marbles as soon as he is on the track.
impl Context {
    /// How wet the track is as a whole, from `0` to `1`. [`ground`](Self::ground) tells it for a place,
    /// which karts may have driven dry.
    pub fn track_wetness(&self) -> Option<f32> {
        self.ask(self.api.track_wetness)
    }

    /// Makes the whole track as wet as this, from `0` to `1`. The dry line that the karts have made is
    /// gone with it.
    ///
    /// From then on the game goes on by itself: in rain the track gets wetter, from dry to wet in
    /// about 20 minutes, and otherwise it dries, in some hours. Water changes the grip at once, but not
    /// the tyres, which each driver has to choose in the pit.
    ///
    /// While another script [holds the weather](Self::hold_weather), this fails with
    /// [`Error::Taken`](crate::Error::Taken).
    pub fn set_track_wetness(&mut self, wetness: f32) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.set_track_wetness)(self.script, wetness) })
    }

    /// Puts the ground back to what the track came with: the rubber on the line, and the marbles
    /// beside it go. The track stays as wet as it is, and soft ground as it was driven. A server that has
    /// the dynamic surface switched off has neither rubber nor marbles, so nothing happens there.
    pub fn reset_track_surface(&mut self) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.reset_track_surface)(self.script) })
    }

    /// Changes the weather of the running event until [`release_weather`](Self::release_weather), also
    /// for its next sessions. Every part of it can be changed again at any time.
    ///
    /// The first script that holds the weather keeps it until it releases it or stops, or another event
    /// starts; for others this fails with [`Error::Taken`](crate::Error::Taken). An event that starts
    /// again gets the weather of its settings, so hold it anew at [`Event::EventStarted`] if it should
    /// stay.
    ///
    /// The track is as wet as given here at first, and then goes on as described for
    /// [`set_track_wetness`](Self::set_track_wetness). It is set again only when that number changes.
    ///
    /// What a player gets depends on krp-script-hook in his game:
    ///
    /// - With it he has it all within about two seconds, also where the server
    ///   [forbids scripts of players](crate#on-a-server): sky, light, temperatures, wind and
    ///   the density of the air. Another sky makes his game stand still for about 0.1 seconds.
    /// - Without it, or with a version older than this function, only the wet track is there at once. The
    ///   sky, the wind and the air stay as they were until the next session begins. So for a fair
    ///   race, change them between two sessions, or only the wetness.
    ///
    /// Who joins later has the weather of that moment in both cases. A script in a player's game can hold
    /// a weather of its own there, which goes first.
    pub fn hold_weather(&mut self, weather: &Weather) -> Result<()> {
        // SAFETY: on the main thread, and the weather lives until the call returns.
        self.check(unsafe { (self.api.hold_weather)(self.script, weather) })
    }

    /// Brings the server's own weather back, if this script holds another, and makes the track as wet as
    /// it was before.
    pub fn release_weather(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_weather)(self.script) };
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
