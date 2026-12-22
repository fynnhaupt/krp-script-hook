use std::ffi::c_char;
use std::marker::PhantomData;
use std::path::PathBuf;

use crate::abi::{self, Api, ScriptId, Status, Str};
use crate::data::{
    Driver, Ground, Kart, KartState, Lap, Player, Pose, Segment, Session, Standing, TrackInfo,
    TrackPosition, Vec3,
};
use crate::{Button, Control, Error, Focus, Hotkey, Key, Log, Mouse, Result};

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

    /// Asks to be called when a key is pressed, through
    /// [`Script::hotkey`](crate::Script::hotkey).
    ///
    /// The first script keeps a hotkey; for the others this fails with [`Error::Taken`]. The
    /// player may have bound the same key to a control of the game, which then happens as well:
    /// the log says so. It doesn't know the keys that count only on some of the game's screens, such
    /// as the number keys in the replay. F1 and F6 are free by default.
    ///
    /// Hotkeys rest while the player types into the console or a text field of the game. While the
    /// script itself asks for [typed text](Self::typed_text), so do those that would write
    /// something, such as K, but not F6 or Ctrl+K.
    ///
    /// If several fit, such as F6 and Ctrl+F6, only the one with the most keys counts.
    pub fn register_hotkey(&mut self, hotkey: impl Into<Hotkey>) -> Result<()> {
        // SAFETY: on the main thread.
        let status = unsafe { (self.api.register_hotkey)(self.script, hotkey.into()) };
        self.check(status)
    }

    /// Gives a hotkey back, so that other scripts can have it.
    pub fn release_hotkey(&mut self, hotkey: impl Into<Hotkey>) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_hotkey)(self.script, hotkey.into()) };
    }

    /// The state of a key. All keys are up while the player types into the console or a text field
    /// of the game, and while another script has all input. A key let go meanwhile never tells
    /// `was_released`, so what lasts as long as a key is held should end when it isn't down.
    pub fn key(&self, key: Key) -> Button {
        // SAFETY: on the main thread.
        unsafe { (self.api.key)(self.script, key) }
    }

    /// What the player does on a driving control, whatever device it is bound to. On the track
    /// only.
    pub fn control(&self, control: Control) -> f32 {
        // SAFETY: on the main thread.
        unsafe { (self.api.control)(self.script, control) }
    }

    /// Takes the mouse or all input from the game until [`release_input`](Self::release_input),
    /// and shows a pointer. A script that has it already can change how much it takes.
    ///
    /// One script has the input at a time; for others this fails with [`Error::Taken`]. The
    /// console goes first: while it is open, nothing arrives here.
    pub fn take_input(&mut self, focus: Focus) -> Result<()> {
        // SAFETY: on the main thread.
        let status = unsafe { (self.api.take_input)(self.script, focus) };
        self.check(status)
    }

    /// Gives the input back to the game, if this script has it.
    pub fn release_input(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_input)(self.script) };
    }

    /// The mouse, if this script has the input.
    pub fn mouse(&self) -> Option<Mouse> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.mouse)(self.script, out) })
    }

    /// The text typed since the last frame, if this script has [everything](Focus::EVERYTHING). Enter is
    /// `\r`, Backspace `\u{8}` and Tab `\t`.
    pub fn typed_text(&self) -> String {
        self.text(self.api.typed_text)
    }

    /// The path of the open screen, such as `pit/time_trial`; `mtrack` and `mtrackm` are the track,
    /// `replay` is a replay.
    pub fn screen(&self) -> String {
        self.text(self.api.screen)
    }

    /// Whether the game is paused. It can only be while the player [is alone](Self::is_alone).
    pub fn is_paused(&self) -> bool {
        // SAFETY: on the main thread.
        unsafe { (self.api.is_paused)(self.script) }
    }

    /// Whether the player is in a session that nobody else can join, such as testing.
    pub fn is_alone(&self) -> bool {
        // SAFETY: on the main thread.
        unsafe { (self.api.is_alone)(self.script) }
    }

    /// All karts, also those in the pit and, in a replay, those in the replay.
    pub fn karts(&self) -> Vec<Kart> {
        self.list(self.api.karts)
    }

    /// The player's kart, unless the player only watches.
    pub fn player_kart(&self) -> Option<Kart> {
        self.karts().into_iter().find(|kart| kart.is_player)
    }

    /// The state of a kart by its race number, if it is on the track.
    pub fn kart_state(&self, number: i32) -> Option<KartState> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.kart_state)(self.script, number, out) })
    }

    /// The session that runs. There is none in the menus and in a replay file.
    pub fn session(&self) -> Option<Session> {
        // SAFETY: as above.
        self.ask(|out| unsafe { (self.api.session)(self.script, out) })
    }

    /// The standings of the session, the leader first. Drivers who left stay in them.
    pub fn standings(&self) -> Vec<Standing> {
        self.list(self.api.standings)
    }

    /// The drivers in the event.
    pub fn drivers(&self) -> Vec<Driver> {
        self.list(self.api.drivers)
    }

    /// The laps that a driver has completed in the session, by race number.
    pub fn laps(&self, number: i32) -> Vec<Lap> {
        // SAFETY: on the main thread, with room for as many as it says.
        fill(|out, room| unsafe { (self.api.laps)(self.script, number, out, room) })
    }

    /// Everybody on the server, spectators and the player too.
    pub fn players(&self) -> Vec<Player> {
        self.list(self.api.players)
    }

    /// The track, while an event or a replay file is open.
    pub fn track(&self) -> Option<TrackInfo> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.track)(self.script, out) })
    }

    /// The pieces of the track's centre line, in driving direction.
    pub fn centre_line(&self) -> Vec<Segment> {
        self.list(self.api.centre_line)
    }

    /// The highest ground below a point, or up to half a metre above it. Walls and objects don't
    /// count.
    pub fn ground(&self, below: Vec3) -> Option<Ground> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.ground)(self.script, below, out) })
    }

    /// Where a point is along the track, if there is ground.
    pub fn track_position(&self, point: Vec3) -> Option<TrackPosition> {
        // SAFETY: as above.
        self.ask(|out| unsafe { (self.api.track_position)(self.script, point, out) })
    }

    /// The place on the ground of a position along the track, facing in driving direction.
    pub fn track_pose(&self, position: TrackPosition) -> Option<Pose> {
        // SAFETY: as above.
        self.ask(|out| unsafe { (self.api.track_pose)(self.script, position, out) })
    }

    pub(crate) fn ask<T: Default>(&self, ask: impl FnOnce(*mut T) -> Status) -> Option<T> {
        let mut out = T::default();
        (ask(&mut out) == abi::OK).then_some(out)
    }

    pub(crate) fn list<T: Clone + Default>(&self, list: abi::List<T>) -> Vec<T> {
        // SAFETY: on the main thread, with room for as many as it says.
        fill(|out, room| unsafe { list(self.script, out, room) })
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

/// Asks for a list, again with more room if it didn't fit.
pub(crate) fn fill<T: Clone + Default>(list: impl Fn(*mut T, usize) -> usize) -> Vec<T> {
    let mut items = vec![T::default(); 50];
    loop {
        let count = list(items.as_mut_ptr(), items.len());
        let fits = count <= items.len();
        items.resize(count, T::default());
        if fits {
            return items;
        }
    }
}
