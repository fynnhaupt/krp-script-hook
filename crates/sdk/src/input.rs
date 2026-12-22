//! Keys, hotkeys, the mouse and the driving controls. As in `data`, the types are part of the C
//! interface.

use std::fmt;
use std::str::FromStr;

use crate::Error;
use crate::data::codes;

codes! {
    /// A place on the keyboard, by the number DirectInput gives it. The names are those of a US
    /// keyboard: on a German one, [`Y`](Self::Y) is the key labelled Z.
    Key {
        /// Escape, which the game uses on every screen.
        ESCAPE = 1,
        /// The digit above the letters.
        DIGIT_1 = 2,
        /// As above.
        DIGIT_2 = 3,
        /// As above.
        DIGIT_3 = 4,
        /// As above.
        DIGIT_4 = 5,
        /// As above.
        DIGIT_5 = 6,
        /// As above.
        DIGIT_6 = 7,
        /// As above.
        DIGIT_7 = 8,
        /// As above.
        DIGIT_8 = 9,
        /// As above.
        DIGIT_9 = 10,
        /// As above.
        DIGIT_0 = 11,
        /// `-`
        MINUS = 12,
        /// `=`
        EQUALS = 13,
        /// Backspace.
        BACKSPACE = 14,
        /// Tab.
        TAB = 15,
        /// Q
        Q = 16,
        /// W
        W = 17,
        /// E
        E = 18,
        /// R
        R = 19,
        /// T
        T = 20,
        /// Y
        Y = 21,
        /// U
        U = 22,
        /// I
        I = 23,
        /// O
        O = 24,
        /// P
        P = 25,
        /// `[`
        LEFT_BRACKET = 26,
        /// `]`
        RIGHT_BRACKET = 27,
        /// The large Enter.
        ENTER = 28,
        /// The left Ctrl.
        LEFT_CTRL = 29,
        /// A
        A = 30,
        /// S
        S = 31,
        /// D
        D = 32,
        /// F
        F = 33,
        /// G
        G = 34,
        /// H
        H = 35,
        /// J
        J = 36,
        /// K
        K = 37,
        /// L
        L = 38,
        /// `;`
        SEMICOLON = 39,
        /// `'`
        APOSTROPHE = 40,
        /// The key below Escape.
        GRAVE = 41,
        /// The left Shift.
        LEFT_SHIFT = 42,
        /// `\`
        BACKSLASH = 43,
        /// Z
        Z = 44,
        /// X
        X = 45,
        /// C
        C = 46,
        /// V
        V = 47,
        /// B
        B = 48,
        /// N
        N = 49,
        /// M
        M = 50,
        /// `,`
        COMMA = 51,
        /// `.`
        PERIOD = 52,
        /// `/`
        SLASH = 53,
        /// The right Shift.
        RIGHT_SHIFT = 54,
        /// `*` on the number pad.
        NUMPAD_MULTIPLY = 55,
        /// The left Alt.
        LEFT_ALT = 56,
        /// The space bar.
        SPACE = 57,
        /// Caps Lock.
        CAPS_LOCK = 58,
        /// F1
        F1 = 59,
        /// F2
        F2 = 60,
        /// F3
        F3 = 61,
        /// F4
        F4 = 62,
        /// F5
        F5 = 63,
        /// F6
        F6 = 64,
        /// F7
        F7 = 65,
        /// F8, which opens the console unless the player has changed that.
        F8 = 66,
        /// F9
        F9 = 67,
        /// F10
        F10 = 68,
        /// Num Lock.
        NUM_LOCK = 69,
        /// Scroll Lock.
        SCROLL_LOCK = 70,
        /// 7 on the number pad.
        NUMPAD_7 = 71,
        /// 8 on the number pad.
        NUMPAD_8 = 72,
        /// 9 on the number pad.
        NUMPAD_9 = 73,
        /// `-` on the number pad.
        NUMPAD_MINUS = 74,
        /// 4 on the number pad.
        NUMPAD_4 = 75,
        /// 5 on the number pad.
        NUMPAD_5 = 76,
        /// 6 on the number pad.
        NUMPAD_6 = 77,
        /// `+` on the number pad.
        NUMPAD_PLUS = 78,
        /// 1 on the number pad.
        NUMPAD_1 = 79,
        /// 2 on the number pad.
        NUMPAD_2 = 80,
        /// 3 on the number pad.
        NUMPAD_3 = 81,
        /// 0 on the number pad.
        NUMPAD_0 = 82,
        /// `.` on the number pad.
        NUMPAD_PERIOD = 83,
        /// The key right of the left Shift, which a US keyboard doesn't have.
        ANGLE_BRACKET = 86,
        /// F11
        F11 = 87,
        /// F12
        F12 = 88,
        /// Enter on the number pad.
        NUMPAD_ENTER = 156,
        /// The right Ctrl.
        RIGHT_CTRL = 157,
        /// `/` on the number pad.
        NUMPAD_DIVIDE = 181,
        /// The right Alt.
        RIGHT_ALT = 184,
        /// Pause.
        PAUSE = 197,
        /// Home.
        HOME = 199,
        /// The arrow up.
        UP = 200,
        /// Page Up.
        PAGE_UP = 201,
        /// The arrow left.
        LEFT = 203,
        /// The arrow right.
        RIGHT = 205,
        /// End.
        END = 207,
        /// The arrow down.
        DOWN = 208,
        /// Page Down.
        PAGE_DOWN = 209,
        /// Insert.
        INSERT = 210,
        /// Delete.
        DELETE = 211,
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = format!("{self:?}");
        f.write_str(name.strip_prefix("DIGIT_").unwrap_or(&name))
    }
}

impl FromStr for Key {
    type Err = Error;

    /// Takes the name of a constant in any case, with or without `_`, and a digit alone.
    fn from_str(text: &str) -> Result<Self, Error> {
        let plain = |text: &str| text.replace(['_', ' '], "").to_ascii_uppercase();
        let wanted = plain(text);
        Self::ALL
            .iter()
            .copied()
            .find(|key| plain(&key.to_string()) == wanted || plain(&format!("{key:?}")) == wanted)
            .ok_or_else(|| Error::new(format!("there is no key {text:?}")))
    }
}

/// A key that calls a script, with the keys to hold down meanwhile. It can be read from a text
/// such as `F6` or `Ctrl+Shift+K`, for settings of the player.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hotkey {
    /// The key to press.
    pub key: Key,
    /// With Ctrl held down, the left or the right one.
    pub ctrl: bool,
    /// With Shift held down.
    pub shift: bool,
    /// With Alt held down.
    pub alt: bool,
}

impl Hotkey {
    /// A key alone.
    pub const fn new(key: Key) -> Self {
        Self {
            key,
            ctrl: false,
            shift: false,
            alt: false,
        }
    }
}

impl From<Key> for Hotkey {
    fn from(key: Key) -> Self {
        Self::new(key)
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.ctrl, "Ctrl+"),
            (self.shift, "Shift+"),
            (self.alt, "Alt+"),
        ] {
            if held {
                f.write_str(name)?;
            }
        }
        self.key.fmt(f)
    }
}

impl FromStr for Hotkey {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let mut parts = text.split('+').map(str::trim).rev();
        let mut hotkey = Self::new(parts.next().unwrap_or_default().parse()?);
        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" => hotkey.ctrl = true,
                "shift" => hotkey.shift = true,
                "alt" => hotkey.alt = true,
                _ => return Err(Error::new(format!("{part:?} is not Ctrl, Shift or Alt"))),
            }
        }
        Ok(hotkey)
    }
}

/// A key or a button of the mouse, in this frame.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Button {
    /// It is down.
    pub is_down: bool,
    /// It went down since the last frame.
    pub was_pressed: bool,
    /// It went up since the last frame.
    pub was_released: bool,
}

/// The mouse, while a script [has it](crate::Context::take_input). The place is in the units of
/// [`Draw`](crate::Draw).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mouse {
    /// From the left.
    pub x: f32,
    /// From the top.
    pub y: f32,
    /// How far the wheel turned since the last frame, in notches; positive away from the player.
    pub wheel: f32,
    /// The left button.
    pub left: Button,
    /// The right button.
    pub right: Button,
    /// The wheel's button.
    pub middle: Button,
}

codes! {
    /// What a script takes from the game with [`Context::take_input`](crate::Context::take_input).
    Focus {
        /// The mouse. Driving goes on.
        MOUSE = 1,
        /// The mouse, the keyboard and all controls: the kart rolls without anybody driving it.
        EVERYTHING = 2,
    }
}

codes! {
    /// A driving control as the player has bound it, before the driving aids. All go from 0 to 1,
    /// or from -1 to 1 where two directions are named.
    Control {
        /// Left and right.
        STEER = 0,
        /// The throttle.
        THROTTLE = 1,
        /// The brake.
        BRAKE = 2,
        /// The front brakes' own lever.
        FRONT_BRAKES = 3,
        /// Shift up.
        SHIFT_UP = 4,
        /// Shift down.
        SHIFT_DOWN = 5,
        /// The clutch.
        CLUTCH = 8,
        /// Brake bias to the rear and the front.
        BRAKE_BIAS = 9,
        /// The radiator cover, open and closed.
        RADIATOR_COVER = 11,
        /// Cover the radiator with an arm.
        RADIATOR_ARM_COVER = 13,
        /// Change the view.
        CHANGE_VIEW = 14,
        /// Look back.
        LOOK_BACK = 15,
        /// Look left.
        LOOK_LEFT = 16,
        /// Look right.
        LOOK_RIGHT = 17,
        /// Wipe the visor.
        VISOR_WIPE = 18,
        /// Raise an arm.
        RAISE_ARM = 19,
        /// Complain.
        COMPLAIN = 20,
        /// Cheer.
        WIN_GESTURE = 21,
        /// Be angry.
        ANGRY_GESTURE = 22,
        /// Thumbs up.
        THUMBS_UP = 23,
        /// Open the chat.
        CHAT = 24,
        /// The dash's next page.
        CHANGE_DASH = 25,
        /// The carburettor's low speed screw, in and out.
        LOW_SPEED = 26,
        /// Push the kart.
        PUSH = 27,
        /// Stop and start the engine.
        STARTER = 28,
        /// Tuck in.
        TUCK = 29,
        /// Cover the air intake.
        AIR_CHOKE = 30,
        /// The wing's slider.
        WING_SLIDER = 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_survive_a_trip_through_text() {
        for text in ["F6", "Ctrl+Shift+K", "Alt+5", "Ctrl+PAGE_UP"] {
            assert_eq!(text.parse::<Hotkey>().unwrap().to_string(), text);
        }
        let hotkey: Hotkey = "shift + page up".parse().unwrap();
        assert_eq!((hotkey.key, hotkey.shift), (Key::PAGE_UP, true));
    }

    #[test]
    fn a_wrong_hotkey_says_what_is_wrong() {
        let error = |text: &str| text.parse::<Hotkey>().unwrap_err().to_string();
        assert_eq!(error("Ctrl+Foo"), "there is no key \"Foo\"");
        assert_eq!(error("Win+K"), "\"Win\" is not Ctrl, Shift or Alt");
        assert!(error("").contains("no key"));
    }
}
