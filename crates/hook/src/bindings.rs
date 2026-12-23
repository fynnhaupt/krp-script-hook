//! What the player has bound the game's controls to, from the engine's records of them. The layout
//! is in `docs/research/input.md`.

use krp_script_hook_host::bytes::{int, text};
use krp_script_hook_sdk::{BoundInput, Control, ControllerInput, InputKind, Key};

use crate::{ansi, game};

/// The engine's handles of the driving controls, one `int` each. A handle is the place of the
/// record, from 1.
const HANDLES: usize = 0x66DBC0;
const HANDLE_COUNT: i32 = 32;
const RECORDS: usize = 0x9797C0;
const RECORD_SIZE: usize = 336;
const RECORD_COUNT: usize = 200;
/// As many as were in use, and some more; unused ones are marked.
const SEARCHED: usize = 64;

// In a record
const NAME: usize = 0xC;
const TYPE: usize = 0x2C;
const COUNT: usize = 0x30;
const DEVICE: usize = 0x34;
const DEVICE_ID: usize = 0x38;
/// The device's place in the engine's list, or below zero.
const DEVICE_INDEX: usize = 0x60;
const KIND: usize = 0x64;
const INVERTED: usize = 0x68;
const INPUTS: usize = 0x6C;

/// The type of a control with two directions.
const TWO_WAY: i32 = 2;
const KEYBOARD: i32 = 1;
const JOYSTICK: i32 = 2;
const PLUGIN: i32 = 3;

/// Clockwise, as the engine counts them.
pub const HATS: [InputKind; 4] = [
    InputKind::HAT_UP,
    InputKind::HAT_RIGHT,
    InputKind::HAT_DOWN,
    InputKind::HAT_LEFT,
];

pub type Record = [u8; RECORD_SIZE];

/// The engine's handle of a driving control.
pub fn handle(control: Control) -> Option<i32> {
    (game::is_hooked() && (0..HANDLE_COUNT).contains(&control.0))
        // SAFETY: static data; the index is checked.
        .then(|| unsafe { game::read(HANDLES + 4 * control.0 as usize) })
}

/// The record of a driving control.
pub fn record(control: Control) -> Option<Record> {
    let index = usize::try_from(handle(control)? - 1).ok()?;
    // SAFETY: static data; the index is checked.
    (index < RECORD_COUNT)
        .then(|| unsafe { game::read(RECORDS + RECORD_SIZE * index) })
        .filter(is_used)
}

/// The place of a joystick in the engine's list and the number of its axis from 0, if the control
/// is bound to one.
pub fn joystick_axis(record: &Record) -> Option<(i32, i32)> {
    let number = |place| int(record, place);
    ((number(DEVICE), number(KIND)) == (JOYSTICK, 0))
        .then(|| (number(DEVICE_INDEX), number(INPUTS)))
}

fn is_used(record: &Record) -> bool {
    int(record, 0) != 0
}

/// What a control is bound to. For one with two directions first the input towards `-1`.
fn bound(record: &Record) -> Vec<BoundInput> {
    let is_two_way = int(record, TYPE) == TWO_WAY;
    let first = int(record, INPUTS);
    let count = int(record, COUNT).clamp(0, 2) as usize;
    let numbers = (0..count).map(|index| int(record, INPUTS + 4 * index));
    let controller = text(&record[DEVICE_ID..DEVICE_INDEX]);
    let input = |kind, index| {
        BoundInput::Controller(ControllerInput {
            controller,
            kind,
            number: index + 1,
        })
    };
    if count == 0 {
        return vec![];
    }
    // Joysticks and the controllers of plugins have the same inputs, but count them differently
    let kind = match (int(record, DEVICE), int(record, KIND)) {
        (KEYBOARD, _) => return numbers.map(|key| BoundInput::Key(Key(key))).collect(),
        (JOYSTICK | PLUGIN, 0) => InputKind::AXIS,
        (JOYSTICK, 1) | (PLUGIN, 2) => InputKind::BUTTON,
        (JOYSTICK, 2) | (PLUGIN, 3) => InputKind::HAT_UP,
        (PLUGIN, 1) => InputKind::SLIDER,
        (PLUGIN, 4) => InputKind::DIAL,
        _ => return vec![],
    };
    match kind {
        InputKind::AXIS => {
            let [mut towards, mut away] = [InputKind::AXIS, InputKind::AXIS_NEGATIVE];
            // "Inverted" means the opposite for a control with two directions
            if (int(record, INVERTED) != 0) != is_two_way {
                std::mem::swap(&mut towards, &mut away);
            }
            if is_two_way {
                vec![input(away, first), input(towards, first)]
            } else {
                vec![input(towards, first)]
            }
        }
        InputKind::HAT_UP => {
            let hat = |direction: i32| input(HATS[(direction & 3) as usize], first >> 2);
            if is_two_way {
                vec![hat(first), hat(first + 2)]
            } else {
                vec![hat(first)]
            }
        }
        _ => numbers.map(|index| input(kind, index)).collect(),
    }
}

pub fn inputs(control: Control) -> Vec<BoundInput> {
    record(control).as_ref().map(bound).unwrap_or_default()
}

/// The name of the control of the game that the player has bound this to, if any.
pub fn user(input: BoundInput) -> Option<String> {
    if !game::is_hooked() {
        return None;
    }
    (0..SEARCHED)
        // SAFETY: static data.
        .map(|index| unsafe { game::read::<Record>(RECORDS + RECORD_SIZE * index) })
        .filter(is_used)
        .find(|record| bound(record).contains(&input))
        .map(|record| ansi::text(&record[NAME..TYPE]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(numbers: &[(usize, i32)]) -> Record {
        let mut record = [0; RECORD_SIZE];
        record[DEVICE_ID..][..3].copy_from_slice(b"pad");
        for (place, number) in numbers {
            record[*place..][..4].copy_from_slice(&number.to_le_bytes());
        }
        record
    }

    /// As a player would read them.
    fn show(numbers: &[(usize, i32)]) -> Vec<String> {
        bound(&record(numbers))
            .iter()
            .map(|input| match input {
                BoundInput::Key(key) => key.to_string(),
                BoundInput::Controller(input) => input.to_string(),
            })
            .collect()
    }

    #[test]
    fn keys_are_told_in_their_order() {
        let keys = [
            (TYPE, TWO_WAY),
            (COUNT, 2),
            (DEVICE, KEYBOARD),
            (INPUTS, 203),
            (INPUTS + 4, 205),
        ];
        assert_eq!(show(&keys), ["LEFT", "RIGHT"]);
        assert!(show(&[(DEVICE, KEYBOARD), (INPUTS, 203)]).is_empty());
    }

    #[test]
    fn an_axis_goes_the_way_the_engine_reads_it() {
        let axis = |kind, inverted| {
            show(&[
                (TYPE, kind),
                (COUNT, 1),
                (DEVICE, JOYSTICK),
                (INVERTED, inverted),
                (INPUTS, 2),
            ])
        };
        assert_eq!(axis(2, 1), ["pad AXIS_NEGATIVE 3", "pad AXIS 3"]);
        assert_eq!(axis(2, 0), ["pad AXIS 3", "pad AXIS_NEGATIVE 3"]);
        assert_eq!(axis(1, 0), ["pad AXIS 3"]);
        assert_eq!(axis(1, 1), ["pad AXIS_NEGATIVE 3"]);
    }

    #[test]
    fn both_kinds_of_controller_have_the_same_inputs() {
        let one = |device, kind, input| {
            show(&[
                (TYPE, 1),
                (COUNT, 1),
                (DEVICE, device),
                (KIND, kind),
                (INPUTS, input),
            ])
        };
        assert_eq!(one(JOYSTICK, 1, 4), ["pad BUTTON 5"]);
        assert_eq!(one(PLUGIN, 2, 4), ["pad BUTTON 5"]);
        assert_eq!(one(JOYSTICK, 2, 7), ["pad HAT_LEFT 2"]);
        assert_eq!(one(PLUGIN, 3, 1), ["pad HAT_RIGHT 1"]);
        assert_eq!(one(PLUGIN, 1, 0), ["pad SLIDER 1"]);
        assert_eq!(one(PLUGIN, 4, 0), ["pad DIAL 1"]);
        assert!(one(PLUGIN, 9, 0).is_empty());
    }

    #[test]
    fn a_hat_goes_to_both_sides() {
        let hat = [
            (TYPE, TWO_WAY),
            (COUNT, 1),
            (DEVICE, JOYSTICK),
            (KIND, 2),
            (INPUTS, 3),
        ];
        assert_eq!(show(&hat), ["pad HAT_LEFT 1", "pad HAT_RIGHT 1"]);
    }
}
