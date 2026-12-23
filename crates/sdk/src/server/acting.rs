//! Acting on a player's game.

use super::{Context, PlayerId, abi};
use crate::abi::Str;
use crate::{Align, Color, Font, HudPart, KartValue, Point, Result};

/// A line of text on the screens of players, for [`Context::show_text`].
///
/// ```
/// use krp_script_hook_sdk::Color;
/// use krp_script_hook_sdk::server::ScreenText;
///
/// let text = ScreenText {
///     color: Color::YELLOW,
///     seconds: Some(5.0),
///     ..ScreenText::new("Slow down")
/// };
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenText<'a> {
    /// The text: one line, with at most 200 bytes.
    pub text: &'a str,
    /// Where it is, from `(0, 0)` at the top left to `(1, 1)` at the bottom right, as screens
    /// differ in width.
    pub at: Point,
    /// The height of the line, from 10 to 200. The screen is
    /// [`SCREEN_HEIGHT`](crate::SCREEN_HEIGHT) high.
    pub size: f32,
    /// The font.
    pub font: Font,
    /// Which part of the text is at the place.
    pub align: Align,
    /// The colour.
    pub color: Color,
    /// After how many seconds it goes, up to a day. With `None` it stays until
    /// [`Context::hide_text`].
    pub seconds: Option<f32>,
}

impl<'a> ScreenText<'a> {
    /// White and bold in the middle of the upper half, until it is taken away.
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            at: Point { x: 0.5, y: 0.2 },
            size: 48.0,
            font: Font::BOLD,
            align: Align::CENTER,
            color: Color::WHITE,
            seconds: None,
        }
    }
}

/// A tone that players hear, for [`Context::play_tone`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    /// How high it is, from 50 to 5000 Hz.
    pub frequency: f32,
    /// How long it is, from 0.02 to 5 seconds.
    pub seconds: f32,
    /// From 0 to 1. The player's own volume applies to it too.
    pub volume: f32,
}

impl Tone {
    /// A tone at full volume.
    pub fn new(frequency: f32, seconds: f32) -> Self {
        Self {
            frequency,
            seconds,
            volume: 1.0,
        }
    }
}

/// `None` is null: everybody.
fn target(to: &Option<PlayerId>) -> *const PlayerId {
    to.as_ref().map_or(std::ptr::null(), std::ptr::from_ref)
}

/// # In the players' games
///
/// Without a script there; see [Acting on a player's game](crate::server#acting-on-a-players-game). `to` is
/// one player, or `None` for all, also those who join later.
///
/// What these functions return for one player:
///
/// - An error if nobody with this number is here, or if the player's game
///   [can't be reached](Self::can_act_on).
/// - [`Error::Taken`](crate::Error::Taken) if another server script holds the same for this player
///   or for all.
///
/// With `None` they work also while nobody can be reached, except for
/// [`play_tone`](Self::play_tone).
impl Context {
    /// Whether the functions below reach this player's game. They do if the player has
    /// krp-script-hook in a version that knows them, from [`Event::HookReady`](super::Event::HookReady)
    /// on.
    pub fn can_act_on(&self, player: PlayerId) -> bool {
        // SAFETY: on the main thread.
        unsafe { (self.api.can_act_on)(self.script, player) }
    }

    /// Shows a line of text on the screen, until its time is over or
    /// [`hide_text`](Self::hide_text) takes it away. The name is only for this script: the same one
    /// again changes the text, its place or its time. A text for one player goes before the one of
    /// the same name for all.
    ///
    /// A player can have 16 texts at a time from all server scripts together; more give an error.
    /// They lie below what the player's own scripts draw. Not visible in a headset.
    pub fn show_text(&mut self, to: Option<PlayerId>, name: &str, text: &ScreenText) -> Result<()> {
        let text = abi::ScreenText {
            text: Str::new(text.text),
            at: text.at,
            size: text.size,
            font: text.font,
            align: text.align,
            color: text.color,
            seconds: text.seconds.unwrap_or(f32::INFINITY),
        };
        // SAFETY: on the main thread, and all of it lives until the call returns.
        self.check(unsafe {
            (self.api.show_text)(self.script, target(&to), Str::new(name), &raw const text)
        })
    }

    /// Takes a text away that this script shows this player, or all.
    pub fn hide_text(&mut self, to: Option<PlayerId>, name: &str) {
        // SAFETY: as above.
        unsafe { (self.api.hide_text)(self.script, target(&to), Str::new(name)) };
    }

    /// Plays a tone. Up to 8 play at a time for each player. How soon it is heard depends on the
    /// connection, so tones one after the other can come closer together or further apart. A tone
    /// ends early if the script stops.
    ///
    /// # Errors
    ///
    /// Also if too much plays or was sent already, or, for all, if nobody can be reached. For all it
    /// still goes to everybody else, and the error names who doesn't hear it. Players whose games
    /// [can't be reached](Self::can_act_on) don't count.
    pub fn play_tone(&mut self, to: Option<PlayerId>, tone: &Tone) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.play_tone)(self.script, target(&to), tone) })
    }

    /// Holds a value of the player's own kart until
    /// [`release_kart_value`](Self::release_kart_value), also when the kart is back in the pit or
    /// another one. Only the values whose description says "Held" can be, with the same limits as in
    /// a [script there](crate::Context::set_kart_value). A value that the player's kart doesn't have,
    /// such as the clutch of one without, changes nothing.
    ///
    /// A value for one player goes before the one for all. The server's own fixed setup doesn't
    /// limit this.
    ///
    /// - Everybody drives with this in his own game. So [`KARTS`](KartValue::KARTS), the ghost mode,
    ///   is for all: a player for whom it isn't held can still be pushed, and the server still
    ///   records the hits.
    /// - Values far from the usual ones can damage the kart: much [`BALLAST`](KartValue::BALLAST), for
    ///   example, can tear its bumpers off, and those don't come back with the release.
    /// - After [`IGNITION`](KartValue::IGNITION) or no [`POWER`](KartValue::POWER) the engine may
    ///   stand still, and the player has to start it.
    pub fn hold_kart_value(
        &mut self,
        to: Option<PlayerId>,
        value: KartValue,
        amount: f32,
    ) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.hold_kart_value)(self.script, target(&to), value, amount) })
    }

    /// Lets a value go that this script holds for this player, or for all.
    pub fn release_kart_value(&mut self, to: Option<PlayerId>, value: KartValue) {
        // SAFETY: as above.
        unsafe { (self.api.release_kart_value)(self.script, target(&to), value) };
    }

    /// Hides a part of the game's HUD, whatever the player has chosen, until
    /// [`release_hud`](Self::release_hud). His choice comes back unchanged.
    ///
    /// Who hides the [flags](HudPart::FLAGS) should tell the drivers in another way what they say.
    pub fn hide_hud(&mut self, to: Option<PlayerId>, part: HudPart) -> Result<()> {
        // SAFETY: as above.
        self.check(unsafe { (self.api.hide_hud)(self.script, target(&to), part) })
    }

    /// Leaves a part of the HUD to the player's choice again, if this script hides it for this
    /// player, or for all.
    pub fn release_hud(&mut self, to: Option<PlayerId>, part: HudPart) {
        // SAFETY: as above.
        unsafe { (self.api.release_hud)(self.script, target(&to), part) };
    }
}
