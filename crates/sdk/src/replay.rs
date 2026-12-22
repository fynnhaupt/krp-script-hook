use std::path::Path;

use crate::abi::Str;
use crate::context::Context;
use crate::data::{Text, codes};
use crate::error::Result;
use crate::world::KartLook;

/// A part of a recording, in seconds since the player joined the session.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TimeSpan {
    /// Where it begins.
    pub start: f32,
    /// Where it ends.
    pub end: f32,
}

codes! {
    /// What an open replay shows.
    ReplaySource {
        /// The running session, opened from the pit.
        SESSION = 0,
        /// A file.
        FILE = 1,
        /// The running session, live: spectating.
        LIVE = 3,
        /// The game's intro.
        INTRO = 4,
        /// The running session, opened from the track. It closes by itself at the end of the
        /// recording.
        INSTANT = 5,
    }
}

/// The open replay, from [`Context::replay`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Replay {
    /// What it shows.
    pub source: ReplaySource,
    /// What there is to show.
    pub span: TimeSpan,
    /// The moment it shows now, in seconds.
    pub position: f32,
    /// How fast it goes: `1` is normal, `0` stands still, and below zero it goes backwards.
    pub speed: f32,
    /// It follows the running session, whose end is always now.
    pub is_live: bool,
    /// The number of the watched kart, or `-1`.
    pub kart: i32,
    /// The camera, as a place in [`Context::replay_cameras`].
    pub camera: i32,
}

/// # Replays
///
/// The game records every session in memory, up to a size the player sets. In a replay, karts are
/// where they were then: [`karts`](Self::karts) and [`kart_state`](Self::kart_state) tell about
/// them, and [`hold_camera`](Self::hold_camera) films them.
impl Context {
    /// What the game has recorded of the running session, or what an open file has. The oldest
    /// part goes when the memory is full.
    pub fn recording(&self) -> Option<TimeSpan> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.recording)(self.script, out) })
    }

    /// Saves the recording, or a part of it, as a replay file. An existing file is replaced.
    ///
    /// A relative path starts at the game's folder for replays, where the player finds them in the
    /// menu if they end in `.rpy`.
    pub fn save_replay(&self, path: impl AsRef<Path>, part: Option<TimeSpan>) -> Result<()> {
        let path = path.as_ref().to_string_lossy();
        let part = part.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
        // SAFETY: on the main thread, and the path and the part live until the call returns.
        self.check(unsafe { (self.api.save_replay)(self.script, Str::new(&path), part) })
    }

    /// The open replay.
    pub fn replay(&self) -> Option<Replay> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.replay)(self.script, out) })
    }

    /// Opens the replay of the running session after this frame's scripts, 10 seconds before its
    /// end.
    ///
    /// Works in the pit, and on the track while the player [is alone](Self::is_alone). From the
    /// track the game is paused meanwhile, and afterwards its pause menu is open, as with the
    /// player's own key for it.
    pub fn open_replay(&mut self) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.open_replay)(self.script) })
    }

    /// Opens a replay file after this frame's scripts, standing still at its beginning. A relative
    /// path is as for [`save_replay`](Self::save_replay).
    ///
    /// Works only in the menu, not in an event, and only if the file's track is installed.
    pub fn open_replay_file(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref().to_string_lossy();
        // SAFETY: on the main thread, and the path lives until the call returns.
        self.check(unsafe { (self.api.open_replay_file)(self.script, Str::new(&path)) })
    }

    /// Closes the open replay after this frame's scripts, and goes back to where it was opened.
    pub fn close_replay(&mut self) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.close_replay)(self.script) })
    }

    /// Shows another moment of the open replay, in seconds as in [`Replay::span`].
    pub fn seek_replay(&mut self, position: f32) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.seek_replay)(self.script, position) })
    }

    /// Sets how fast the open replay goes, from `-16` to `16`; `0` stops it.
    ///
    /// The game knows whole speeds, and slow ones that are a half, a third and so on down to a
    /// sixteenth. Others are rounded to one of these.
    pub fn set_replay_speed(&mut self, speed: f32) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.set_replay_speed)(self.script, speed) })
    }

    /// Watches another kart in the open replay, by its number.
    pub fn watch_kart(&mut self, kart: i32) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.watch_kart)(self.script, kart) })
    }

    /// The names of the open replay's cameras, in the player's language: first the automatic one,
    /// then those on the watched kart, then those the player steers.
    pub fn replay_cameras(&self) -> Vec<String> {
        let names: Vec<Text<128>> = self.list(self.api.replay_cameras);
        names.iter().map(ToString::to_string).collect()
    }

    /// Chooses one of the [replay's cameras](Self::replay_cameras) by its place in the list. For a
    /// camera of the script's own, use [`hold_camera`](Self::hold_camera).
    pub fn set_replay_camera(&mut self, index: usize) -> Result<()> {
        let index = i32::try_from(index).unwrap_or(i32::MAX);
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.set_replay_camera)(self.script, index) })
    }
}

/// # Looks
///
/// How a kart of the game looks on this computer. What it drives like and what other players see
/// stays as it is.
impl Context {
    /// Gives a kart other parts and paints until [`release_look`](Self::release_look), even those
    /// of another kart. Start from its own with [`kart_look`](Self::kart_look), which goes on
    /// telling that one.
    ///
    /// The kart is loaded anew after this frame's scripts, for which the game stands still for
    /// about a second. If it is only about paint, [`hold_paints`](Self::hold_paints) is quicker.
    ///
    /// The first script that holds a kart's look or paints keeps both. When the driver leaves or
    /// the event closes, they are gone. A [`SpawnedKart`](crate::SpawnedKart) and a
    /// [`Ghost`](crate::Ghost) get their look when they are made.
    pub fn hold_look(&mut self, kart: i32, look: &KartLook) -> Result<()> {
        // SAFETY: on the main thread, and the look lives until the call returns.
        self.check(unsafe { (self.api.hold_look)(self.script, kart, look) })
    }

    /// Gives a kart its own parts and paints back, if this script holds them. That loads it anew
    /// too. Paints from [`hold_paints`](Self::hold_paints) stay.
    pub fn release_look(&mut self, kart: i32) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_look)(self.script, kart) };
    }

    /// Puts up to 10 paint files (`.pnt`) on a kart and its driver, over their own paints. They
    /// replace the ones this script put on before. A relative path starts at the script's folder.
    ///
    /// Each texture in a file goes wherever the kart has one with its name, so one file can paint
    /// the bodywork and another one the helmet. The game takes textures with the same name, size
    /// and key for the same, so new pixels need a new key.
    ///
    /// This takes some milliseconds for each part, unless a texture that was painted before isn't
    /// any more: then the kart is loaded anew, as with [`hold_look`](Self::hold_look).
    pub fn hold_paints<P: AsRef<Path>>(&mut self, kart: i32, files: &[P]) -> Result<()> {
        let files: Vec<_> = files
            .iter()
            .map(|file| file.as_ref().to_string_lossy())
            .collect();
        let files: Vec<_> = files.iter().map(|file| Str::new(file)).collect();
        // SAFETY: on the main thread, and the paths live until the call returns.
        self.check(unsafe {
            (self.api.hold_paints)(self.script, kart, files.as_ptr(), files.len())
        })
    }

    /// Takes the paint files off a kart again, if this script put some on. That loads it anew.
    pub fn release_paints(&mut self, kart: i32) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_paints)(self.script, kart) };
    }
}
