//! The objects that belong to the track.

use crate::{Context, Pose, Result, Text};

/// A cone, a barrier, a marshal or another object of the track, from [`Context::track_objects`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrackObject {
    /// Its place in the list, which stays the same as long as the event is open. A
    /// [`Contact`](crate::Contact) with an object has it as [`other`](crate::Contact::other).
    pub index: i32,
    /// What it is, such as `cone`, `haybale red` or `tyre stack`; a track can bring its own.
    pub name: Text<128>,
    /// Where it is now.
    pub pose: Pose,
    /// Karts run into it.
    pub is_solid: bool,
    /// Karts drive through it, and it slows them down. A cone is so.
    pub is_soft: bool,
    /// A script has hidden it.
    pub is_hidden: bool,
}

impl Context {
    /// The objects of the open track, in its own order. Buildings, fences and trees are part of the
    /// track itself and aren't in the list.
    pub fn track_objects(&self) -> Vec<TrackObject> {
        self.list(self.api.track_objects)
    }

    /// Moves an object of the track, given by its place in [`track_objects`](Self::track_objects),
    /// until [`release_track_object`](Self::release_track_object), the script stops or the event
    /// closes. Call it in every frame to keep it moving.
    ///
    /// Karts that are simulated on this computer run into it where it is now: the player's and
    /// [spawned ones](Self::spawn_kart). It doesn't push them when it moves into them.
    ///
    /// **Only this computer knows of it.** Other players see the object where it was, and their karts
    /// run into it there.
    ///
    /// One script has an object at a time; for others this fails with
    /// [`Error::Taken`](crate::Error::Taken).
    pub fn hold_track_object(&mut self, index: i32, pose: &Pose) -> Result<()> {
        // SAFETY: on the main thread, and the pose lives until the call returns.
        self.check(unsafe { (self.api.hold_track_object)(self.script, index, pose) })
    }

    /// Takes an object off the track in the same way: nobody sees it here, and the karts simulated
    /// on this computer drive through its place.
    pub fn hide_track_object(&mut self, index: i32) -> Result<()> {
        let hidden = std::ptr::null();
        // SAFETY: on the main thread; no pose hides it.
        self.check(unsafe { (self.api.hold_track_object)(self.script, index, hidden) })
    }

    /// Puts an object of the track back to where it belongs, if this script has it.
    pub fn release_track_object(&mut self, index: i32) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_track_object)(self.script, index) }
    }
}
