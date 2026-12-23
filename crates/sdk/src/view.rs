//! The game's own HUD, the player's view, and pictures of the screen.

use std::path::Path;

use crate::abi::Str;
use crate::data::codes;
use crate::{Context, Result, Vec3};

codes! {
    /// A part of what the game itself shows over the world while the player is on the track. It
    /// has nothing to do with what scripts and other plugins draw.
    HudPart {
        /// The dash in the corner. The game shows it behind the kart, and in the cockpit only if
        /// the player has chosen so. The dash on the steering wheel isn't part of it.
        DASH = 0,
        /// Place and name above the other karts, in a session with others.
        NAMES = 1,
        /// The flags, in a session with others. Shown, they always are on the HUD, and not in the
        /// hands of the marshals. Hidden, they are only with the marshals: a script that hides them
        /// should show the player some other way what they say. [`Context::flags`](crate::Context::flags)
        /// tells all but the blue flag.
        FLAGS = 2,
        /// The frame rate, on every screen.
        FRAME_RATE = 3,
    }
}

codes! {
    /// Something about how the player sees the world while driving.
    ViewValue {
        /// `0` for the cockpit, `1` for the view from behind the kart. On a server that allows
        /// only the cockpit it stays that. A [held camera](Context::hold_camera) goes before it.
        VIEW = 0,
        /// The field of view in the cockpit in degrees, as [`Camera::field_of_view`]. Behind the
        /// kart it can't be changed.
        ///
        /// [`Camera::field_of_view`]: crate::Camera::field_of_view
        FIELD_OF_VIEW = 1,
        /// How much the head moves in the cockpit when the kart speeds up, brakes and turns: `1` is
        /// normal, `0` keeps it still, and at most `10`. The game limits the way it moves.
        HEAD_MOVEMENT = 2,
        /// Where the player looks in corners in the cockpit: `0` straight ahead, `1` along the
        /// track, `2` where the kart steers.
        CORNER_LOOK = 3,
        /// `0` hides the driver's body in the cockpit. `1` shows it, but only with the steering wheel.
        DRIVER = 4,
        /// `0` hides the steering wheel in the cockpit, and with it the driver.
        STEERING_WHEEL = 5,
    }
}

codes! {
    /// A part of a kart that can be hidden.
    KartPart {
        /// The driver's body, without the helmet.
        DRIVER = 0,
        /// The helmet.
        HELMET = 1,
    }
}

impl Context {
    /// Shows or hides a part of the game's HUD, whatever the player has chosen, until
    /// [`release_hud`](Self::release_hud). It stays so on every track, and the player's own choice
    /// comes back unchanged.
    ///
    /// One script has a part at a time; for others this fails with
    /// [`Error::Taken`](crate::Error::Taken).
    pub fn hold_hud(&mut self, part: HudPart, is_shown: bool) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.hold_hud)(self.script, part, is_shown) })
    }

    /// Leaves a part of the HUD to the player's choice, if this script has it.
    pub fn release_hud(&mut self, part: HudPart) {
        // SAFETY: as above.
        unsafe { (self.api.release_hud)(self.script, part) }
    }

    /// Holds a value of the player's view, whatever the player has chosen, until
    /// [`release_view_value`](Self::release_view_value). It stays so on every track, and the
    /// player's own value comes back unchanged.
    ///
    /// One script has a value at a time; for others this fails with
    /// [`Error::Taken`](crate::Error::Taken).
    pub fn hold_view_value(&mut self, value: ViewValue, amount: f32) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.hold_view_value)(self.script, value, amount) })
    }

    /// Leaves a value of the view to the player's choice, if this script has it.
    pub fn release_view_value(&mut self, value: ViewValue) {
        // SAFETY: as above.
        unsafe { (self.api.release_view_value)(self.script, value) }
    }

    /// Hides a part of one of the game's karts, in every view, until
    /// [`release_hidden`](Self::release_hidden), the driver leaves or the event ends. Only this
    /// game shows it so. Not for spawned karts.
    ///
    /// One script has a part of a kart at a time; for others this fails with
    /// [`Error::Taken`](crate::Error::Taken).
    pub fn hold_hidden(&mut self, kart: i32, part: KartPart) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.hold_hidden)(self.script, kart, part) })
    }

    /// Shows a part of a kart again, if this script has hidden it.
    pub fn release_hidden(&mut self, kart: i32, part: KartPart) {
        // SAFETY: as above.
        unsafe { (self.api.release_hidden)(self.script, kart, part) }
    }

    /// Saves a picture of the screen into a folder at the end of this frame. A relative path starts
    /// at the script's folder, and a missing folder is made. The game names the files
    /// `screen000.jpg` and on; a player can set it to `.tga`.
    ///
    /// The game's HUD is in the picture, and so is what scripts draw into the world, but not what
    /// they draw over it. It is black while the window is minimized.
    ///
    /// Fails if the game was started minimized, as it has no picture then, if a picture is already
    /// saved in this frame, and if the folder has 1000 of them.
    pub fn take_screenshot(&mut self, folder: impl AsRef<Path>) -> Result<()> {
        let folder = folder.as_ref().to_string_lossy();
        // SAFETY: as above, and the text lives until the call returns.
        self.check(unsafe { (self.api.take_screenshot)(self.script, Str::new(&folder)) })
    }

    /// Asks the server for the karts around a point, such as that of a
    /// [held camera](Self::hold_camera), until [`release_watch_point`](Self::release_watch_point).
    /// Without it, the ones far from what the game itself shows can be missing on a full server.
    /// Call it in every frame to move the point.
    ///
    /// Only while the player's own kart is off the track: it ends when the kart drives out. The
    /// server takes the player for one who watches the race, see
    /// [`Player::may_watch`](crate::server::Player::may_watch).
    ///
    /// One script has the point at a time; for others this fails with
    /// [`Error::Taken`](crate::Error::Taken).
    pub fn hold_watch_point(&mut self, point: Vec3) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.hold_watch_point)(self.script, point) })
    }

    /// Asks the server for the karts around the game's own camera again, if this script has the
    /// point.
    pub fn release_watch_point(&mut self) {
        // SAFETY: as above.
        unsafe { (self.api.release_watch_point)(self.script) }
    }
}
