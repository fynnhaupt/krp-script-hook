//! Wheels, pads, joysticks and pedals, and the force feedback of a wheel.

use std::fmt;
use std::str::FromStr;

use crate::context::{ask, fill};
use crate::data::codes;
use crate::{Button, Context, Control, Error, Key, Result, Text};

codes! {
    /// A kind of input on a controller.
    InputKind {
        /// An axis, towards its larger end: `1` there, `0` in the middle and `-1` at the other end.
        AXIS = 0,
        /// The same axis, towards its smaller end: `1` there and `-1` at the larger one.
        AXIS_NEGATIVE = 1,
        /// Something that goes from `0` at rest to `1`, such as a trigger. Most pedals are an
        /// axis.
        SLIDER = 2,
        /// A button: `0` or `1`.
        BUTTON = 3,
        /// A hat pressed up, also diagonally: `0` or `1`.
        HAT_UP = 4,
        /// As above, to the right.
        HAT_RIGHT = 5,
        /// As above, down.
        HAT_DOWN = 6,
        /// As above, to the left.
        HAT_LEFT = 7,
        /// A dial, from `0` to `1`.
        DIAL = 8,
    }
}

/// An input of a controller, such as its third button. It can be written to and read from a text,
/// for settings of the player: `81CA5840-F8CA-11F1-8003-444553540000 BUTTON 3`.
///
/// To let the player pick one, wait for [`Context::pressed_inputs`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ControllerInput {
    /// The [`Controller::id`].
    pub controller: Text<40>,
    /// What it is.
    pub kind: InputKind,
    /// Which one of its kind, from 1. The two directions of an axis have the same number, and so do
    /// the four of a hat.
    pub number: i32,
}

impl fmt::Display for ControllerInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {:?} {}", self.controller, self.kind, self.number)
    }
}

impl FromStr for ControllerInput {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let mut words = text.split_whitespace().rev();
        let mut word = || words.next().unwrap_or_default();
        let (number, kind, controller) = (word(), word(), word());
        let kind = InputKind::ALL
            .iter()
            .find(|known| format!("{known:?}").eq_ignore_ascii_case(kind));
        match (kind, number.parse()) {
            (Some(kind), Ok(number @ 1..)) if !controller.is_empty() => Ok(Self {
                controller: controller.into(),
                kind: *kind,
                number,
            }),
            _ => Err(Error::new(format!(
                "{text:?} is not a controller, a kind of input and its number"
            ))),
        }
    }
}

/// A wheel, pad, joystick or set of pedals that the game reads. It has inputs of each kind from 1
/// to the numbers here.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controller {
    /// Tells it from all others, and stays the same when the game is started again. No spaces.
    pub id: Text<40>,
    /// The name that the game shows.
    pub name: Text<112>,
    /// How many axes it has.
    pub axes: i32,
    /// How many sliders it has.
    pub sliders: i32,
    /// How many buttons it has at most: the game doesn't know the number of each controller.
    pub buttons: i32,
    /// How many hats it has at most, as above.
    pub hats: i32,
    /// How many dials it has.
    pub dials: i32,
    /// It has a motor for force feedback.
    pub has_force_feedback: bool,
}

/// What a driving control is bound to.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoundInput {
    /// A key.
    Key(Key),
    /// An input of a controller, which may not be connected.
    Controller(ControllerInput),
}

impl Default for BoundInput {
    fn default() -> Self {
        Self::Key(Key::default())
    }
}

/// The force on the player's wheel.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForceFeedback {
    /// The game's own force and what scripts added, in the units and the direction of
    /// [`Context::add_force_feedback`].
    pub force: f32,
    /// The force at which the motor gives all it can, from the strength that the player has set:
    /// `30` at 100 %. The game cuts off what is above.
    pub limit: f32,
}

impl Context {
    /// The controllers that the game reads, whether driving controls are bound to them or not.
    ///
    /// The game looks for wheels and joysticks only when it starts, and doesn't tell when one is
    /// pulled out. Pads that a plugin of the game reads, such as those of XInput, come and go.
    pub fn controllers(&self) -> Vec<Controller> {
        self.list(self.api.controllers)
    }

    /// The value of an input, before the deadzone and the other settings of the player, which
    /// belong to the [driving controls](Self::control). `0` if there is no such input, and while
    /// another script has all input.
    ///
    /// Wheels and joysticks rest at `0` too while the game's window doesn't have the focus.
    pub fn controller_value(&self, input: &ControllerInput) -> f32 {
        // SAFETY: on the main thread.
        unsafe { (self.api.controller_value)(self.script, input) }
    }

    /// An input as a button, which is down when the input is more than half way. As with
    /// [`key`](Self::key), what lasts as long as it is held should end when it isn't down.
    pub fn controller_button(&self, input: &ControllerInput) -> Button {
        // SAFETY: as above.
        unsafe { (self.api.controller_button)(self.script, input) }
    }

    /// The inputs that went down since the last frame, of all controllers. With this a script can
    /// let the player pick one: a pedal counts when it is half way down, a wheel when it is turned
    /// half as far as it goes.
    pub fn pressed_inputs(&self) -> Vec<ControllerInput> {
        self.list(self.api.pressed_inputs)
    }

    /// The name of an input for the player, such as `L Trigger` or `Button 3`. The game knows real
    /// names for the controllers it has a profile of; for others the hook makes one up.
    pub fn input_name(&self, input: &ControllerInput) -> String {
        // SAFETY: on the main thread, with room for as many bytes as it says.
        let name: Vec<u8> = fill(|out: *mut u8, room| unsafe {
            (self.api.input_name)(self.script, input, out.cast(), room)
        });
        String::from_utf8_lossy(&name).into_owned()
    }

    /// What the player has bound a driving control to: nothing, one input, or two for a control with
    /// two directions, the one towards `-1` first.
    pub fn control_inputs(&self, control: Control) -> Vec<BoundInput> {
        // SAFETY: on the main thread, with room for as many as it says.
        fill(|out, room| unsafe { (self.api.control_inputs)(self.script, control, out, room) })
    }

    /// Asks to be called when an input of a controller goes down, through
    /// [`Script::controller_hotkey`](crate::Script::controller_hotkey). The controller doesn't have
    /// to be connected.
    ///
    /// The first script keeps it; for the others this fails with [`Error::Taken`]. The player may
    /// have bound a control of the game to it, which then happens as well: the log says so.
    pub fn register_controller_hotkey(&mut self, input: &ControllerInput) -> Result<()> {
        // SAFETY: on the main thread.
        let status = unsafe { (self.api.register_controller_hotkey)(self.script, input) };
        self.check(status)
    }

    /// Gives an input back, so that other scripts can have it.
    pub fn release_controller_hotkey(&mut self, input: &ControllerInput) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_controller_hotkey)(self.script, input) };
    }

    /// Adds to the force that the game puts on the player's wheel, **in this frame only**. To keep
    /// it up, call this in every [`Script::frame`](crate::Script::frame); what other functions of a
    /// script add may be lost.
    ///
    /// Positive turns the wheel to the right, negative to the left. The game's own force is the
    /// torque of the steered wheels in Nm, up to about 30 in a tight corner; how strong that feels
    /// is up to the wheel and the player's settings.
    ///
    /// A wheel can hurt somebody, so the hook keeps this in bounds:
    ///
    /// - What all scripts add together is at most 10, and at most half of what the motor can do.
    ///   What is above that is cut off without an error. Only more than 10 in one call fails.
    /// - It changes by at most 200 per second, so a jolt needs a few frames to build up. It ends at
    ///   once when no script asks for one any more, or when one stops or crashes.
    /// - It ends when the game pauses, its window loses the focus, or the kart leaves the track.
    ///
    /// The menu of a session with other players doesn't pause the game, so there it goes on. And as
    /// with the game's own force, the wheel keeps the last one while a script holds up the game, so
    /// don't wait for anything in a script.
    ///
    /// Without a wheel, or if the player has switched force feedback off, nothing happens. For a
    /// vibration change the sign every few frames; there is no other way to shake a wheel.
    pub fn add_force_feedback(&mut self, force: f32) -> Result<()> {
        // SAFETY: on the main thread.
        let status = unsafe { (self.api.add_force_feedback)(self.script, force) };
        self.check(status)
    }

    /// The force that the player's wheel got last. `None` if it gets none: off the track, during
    /// a pause and in the background, or because the player steers without force feedback.
    pub fn force_feedback(&self) -> Option<ForceFeedback> {
        // SAFETY: on the main thread, with a place for the answer.
        ask(|out| unsafe { (self.api.force_feedback)(self.script, out) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_survive_a_trip_through_text() {
        for text in [
            "81CA5840-F8CA-11F1-8003-444553540000 BUTTON 3",
            "pad AXIS_NEGATIVE 1",
            "pad HAT_LEFT 2",
        ] {
            assert_eq!(text.parse::<ControllerInput>().unwrap().to_string(), text);
        }
        let input: ControllerInput = " pad  slider 2 ".parse().unwrap();
        assert_eq!((input.kind, input.number), (InputKind::SLIDER, 2));
        assert_eq!(input.controller, "pad");
    }

    #[test]
    fn what_is_no_input_is_refused() {
        for text in ["", "BUTTON 3", "pad KNOB 3", "pad BUTTON 0", "pad BUTTON x"] {
            assert!(text.parse::<ControllerInput>().is_err(), "{text}");
        }
    }
}
