//! Wheels, pads, joysticks and pedals for the scripts, read from the engine's own records. There
//! are two kinds: DirectInput devices, here joysticks, and the controllers of the game's input
//! plugins. The layouts are in `docs/research/input.md` and `plugin-interface.md`.

use std::cell::{Cell, RefCell};

use krp_script_hook_host::bytes::{int, text};
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Button, Controller, ControllerInput, InputKind, Text};

use crate::bindings::HATS;
use crate::{ansi, game, input, window};

const JOYSTICK_COUNT: usize = 0x654B70;
const JOYSTICKS: usize = 0x654B80;
const JOYSTICK_SIZE: usize = 1920;
const PLUGGED_COUNT: usize = 0x654B68;
const PLUGGED: usize = 0x65C4F0;
const PLUGGED_SIZE: usize = 1592;
/// The engine has room for this many of each kind.
const MOST: i32 = 16;

/// In a joystick's record.
mod joystick {
    pub const GUID: usize = 0x8;
    /// With a number behind it if there are several of the same name
    pub const NAME: usize = 0x9C;
    /// From a controller profile of the game; empty without one
    pub const PROFILE_NAME: usize = 0xDC;
    /// X, Y, Z and the turns about them
    pub const AXES: usize = 0x120;
    pub const SLIDERS: usize = 0x308;
    pub const AXIS_COUNT: usize = 0x3A8;
    /// For each axis its place among the eight above
    pub const AXIS_TYPES: usize = 0x3AC;
    pub const HAS_MOTOR: usize = 0x3CC;
    /// A `DIJOYSTATE`: eight axes, four hats, 32 buttons
    pub const STATE: usize = 0x3D8;
    pub const STATE_SIZE: usize = 80;
    pub const HATS: usize = STATE + 0x20;
    pub const HAT_COUNT: i32 = 4;
    pub const BUTTONS: usize = STATE + 0x30;
    pub const BUTTON_COUNT: i32 = 32;
    pub const HAT_NAMES: usize = 0x478;
    pub const BUTTON_NAMES: usize = 0x4CC;

    // For an axis
    pub const AXIS_SIZE: usize = 80;
    pub const CALIBRATION: usize = 0x8;
    pub const EFFECT: usize = 0x30;
    pub const AXIS_NAME: usize = 0x38;
}

/// In the record of a plugin's controller.
mod plugged {
    pub const TYPE_NAME: usize = 0x8;
    pub const ID: usize = TYPE_NAME + 0x64;
    pub const AXIS_COUNT: usize = TYPE_NAME + 0x90;
    /// Smallest, largest and middle of each
    pub const AXIS_RANGES: usize = TYPE_NAME + 0x92;
    pub const SLIDER_COUNT: usize = TYPE_NAME + 0xB6;
    pub const SLIDER_ENDS: usize = TYPE_NAME + 0xB8;
    pub const BUTTON_COUNT: usize = TYPE_NAME + 0xC4;
    pub const HAT_COUNT: usize = TYPE_NAME + 0xC5;
    pub const DIAL_COUNT: usize = TYPE_NAME + 0xC6;
    pub const DIAL_ENDS: usize = TYPE_NAME + 0xC7;

    pub const AXES: usize = 0xD8;
    pub const SLIDERS: usize = AXES + 0xC;
    pub const BUTTONS: usize = AXES + 0x18;
    pub const HATS: usize = AXES + 0x38;
    pub const DIALS: usize = AXES + 0x3C;

    pub const PROFILE_NAME: usize = 0x19A;
    pub const AXIS_NAMES: usize = 0x1FE;
    pub const SLIDER_NAMES: usize = 0x276;
    pub const BUTTON_NAMES: usize = 0x2EE;
    pub const HAT_NAMES: usize = 0x56E;
    pub const DIAL_NAMES: usize = 0x598;
}

/// The size of a name in the lists of either kind.
const NAME_SIZE: usize = 20;

/// The first frame with the focus may come after the engine has read, in the second it only gets
/// the joysticks back, and in the third it has their state.
const FRAMES_UNTIL_READ: u32 = 3;

/// Counts as pressed above this…
const PRESSED: f32 = 0.5;
/// … until it is below this, so that an axis that trembles presses once.
const RELEASED: f32 = 0.4;

struct Input {
    kind: InputKind,
    number: i32,
    value: f32,
    /// What the game calls it, or nothing
    name: String,
    button: Button,
}

/// A controller as it is in this frame.
struct Reading {
    info: Controller,
    /// The engine gets its state right now
    is_read: bool,
    inputs: Vec<Input>,
}

#[derive(Default)]
struct Controllers {
    readings: Vec<Reading>,
    hotkeys: Vec<(ScriptId, ControllerInput)>,
}

thread_local! {
    static CONTROLLERS: RefCell<Controllers> = RefCell::default();
    /// For how many frames the window has had the focus.
    static FOCUSED: Cell<u32> = const { Cell::new(0) };
}

fn with<R>(run: impl FnOnce(&mut Controllers) -> R) -> R {
    CONTROLLERS.with_borrow_mut(run)
}

impl Reading {
    fn new(id: Text<40>, name: Text<112>) -> Self {
        Self {
            info: Controller {
                id,
                name,
                ..Controller::default()
            },
            is_read: true,
            inputs: vec![],
        }
    }

    /// `index` counts from 0.
    fn add(&mut self, kind: InputKind, index: i32, value: f32, name: &str) {
        self.inputs.push(Input {
            kind,
            number: index + 1,
            value,
            name: name.to_owned(),
            button: Button::default(),
        });
    }

    fn add_axis(&mut self, index: i32, value: f32, name: &str) {
        self.add(InputKind::AXIS, index, value, name);
        self.add(InputKind::AXIS_NEGATIVE, index, -value, name);
        self.info.axes = index + 1;
    }

    fn add_button(&mut self, index: i32, is_down: bool, name: &str) {
        self.add(InputKind::BUTTON, index, f32::from(is_down), name);
        self.info.buttons = index + 1;
    }

    /// Takes the direction in hundredths of a degree, clockwise from the top.
    fn add_hat(&mut self, index: i32, direction: Option<u16>, name: &str) {
        let (right, up) = direction.map_or((0.0, 0.0), |direction| {
            (f32::from(direction) / 100.0).to_radians().sin_cos()
        });
        for (kind, part) in HATS.into_iter().zip([up, right, -up, -right]) {
            self.add(kind, index, f32::from(part > 0.5), name);
        }
        self.info.hats = index + 1;
    }

    /// Tells what went down and up since the last frame. What a controller that wasn't read then
    /// holds down was not pressed now: it may be a pedal at rest.
    fn press(&mut self, before: Option<&Self>) {
        let before = before.filter(|before| {
            before.is_read && self.is_read && before.inputs.len() == self.inputs.len()
        });
        for (index, input) in self.inputs.iter_mut().enumerate() {
            if !self.is_read {
                input.value = 0.0;
                continue;
            }
            let was_down = before.map(|before| before.inputs[index].button.is_down);
            let threshold = if was_down == Some(true) {
                RELEASED
            } else {
                PRESSED
            };
            let is_down = input.value > threshold;
            input.button = Button {
                is_down,
                was_pressed: is_down && was_down == Some(false),
                was_released: !is_down && was_down == Some(true),
            };
        }
    }

    fn input(&self, wanted: &ControllerInput) -> Option<&Input> {
        self.inputs.iter().find(|input| {
            *self.info.id == *wanted.controller
                && (input.kind, input.number) == (wanted.kind, wanted.number)
        })
    }
}

fn short(record: &[u8], offset: usize) -> i16 {
    i16::from_le_bytes([record[offset], record[offset + 1]])
}

fn name_at(record: &[u8], list: usize, index: i32) -> String {
    ansi::text(&record[list + NAME_SIZE * index as usize..][..NAME_SIZE])
}

/// The first text, unless it is empty.
fn text_or<const N: usize>(first: &[u8], other: &[u8]) -> Text<N> {
    let first: Text<N> = text(first);
    if first.is_empty() { text(other) } else { first }
}

/// Both halves of an axis are stretched to `1` on their own, as the engine does it.
fn axis(value: i32, [least, most, middle]: [i32; 3]) -> f32 {
    let half = if value > middle {
        most - middle
    } else {
        middle - least
    };
    if half < 1 {
        0.0
    } else {
        // The controller may go further than when it was calibrated
        ((value - middle) as f32 / half as f32).clamp(-1.0, 1.0)
    }
}

/// As the game writes it into its files.
fn guid(bytes: &[u8]) -> String {
    let first = int(bytes, 0) as u32;
    let [second, third] = [4, 6].map(|place| short(bytes, place) as u16);
    let rest: Vec<_> = bytes[8..16]
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    let (fourth, fifth) = (rest[..2].concat(), rest[2..].concat());
    format!("{first:08X}-{second:04X}-{third:04X}-{fourth}-{fifth}")
}

/// Where an axis of a joystick is in its record, by its number from 0, and its place in the state.
fn joystick_axis(record: &[u8], index: i32) -> Option<(usize, usize)> {
    use joystick::*;
    if !(0..int(record, AXIS_COUNT).min(8)).contains(&index) {
        return None;
    }
    let place = int(record, AXIS_TYPES + 4 * index as usize);
    match usize::try_from(place).ok()? {
        place @ 0..6 => Some((AXES + AXIS_SIZE * place, place)),
        place @ 6..8 => Some((SLIDERS + AXIS_SIZE * (place - 6), place)),
        _ => None,
    }
}

/// `calibration` reads the least, the largest and the middle value from an address.
fn read_joystick(record: &[u8], calibration: impl Fn(usize) -> [i32; 3]) -> Reading {
    use joystick::*;
    let id = Text::from(guid(&record[GUID..]).as_str());
    let name = text_or(&record[PROFILE_NAME..AXES], &record[NAME..PROFILE_NAME]);
    let mut controller = Reading::new(id, name);
    // Before the first state came: a hat at rest has another number
    controller.is_read = record[STATE..][..STATE_SIZE].iter().any(|byte| *byte != 0);
    controller.info.has_force_feedback = int(record, HAS_MOTOR) != 0;
    for index in 0..int(record, AXIS_COUNT).min(8) {
        let Some((block, place)) = joystick_axis(record, index) else {
            break;
        };
        let bytes = record[block + CALIBRATION..][..8].try_into();
        let address = usize::from_le_bytes(bytes.unwrap_or_default());
        let value = axis(int(record, STATE + 4 * place), calibration(address));
        let name = ansi::text(&record[block + AXIS_NAME..block + AXIS_SIZE]);
        controller.add_axis(index, value, &name);
    }
    for index in 0..BUTTON_COUNT {
        let is_down = record[BUTTONS + index as usize] & 0x80 != 0;
        controller.add_button(index, is_down, &name_at(record, BUTTON_NAMES, index));
    }
    for index in 0..HAT_COUNT {
        let direction = short(record, HATS + 4 * index as usize) as u16;
        let direction = (direction != u16::MAX).then_some(direction);
        controller.add_hat(index, direction, &name_at(record, HAT_NAMES, index));
    }
    controller
}

/// `None` if its plugin doesn't tell of it any more: the engine keeps its last state for ever.
fn read_plugged(record: &[u8]) -> Option<Reading> {
    use plugged::*;
    if int(record, 0) == 0 {
        return None;
    }
    let count = |place: usize, most: i32| i32::from(record[place] as i8).clamp(0, most);
    let name = text_or(&record[PROFILE_NAME..AXIS_NAMES], &record[TYPE_NAME..ID]);
    let mut controller = Reading::new(text(&record[ID..ID + 0x28]), name);
    for index in 0..count(AXIS_COUNT, 6) {
        let place = index as usize;
        let value = short(record, AXES + 2 * place).into();
        let range = [0, 2, 4].map(|part| short(record, AXIS_RANGES + 6 * place + part).into());
        let name = name_at(record, AXIS_NAMES, index);
        controller.add_axis(index, axis(value, range), &name);
    }
    let part = |value: i32, end: i32| axis(value, [0, end, 0]);
    for index in 0..count(SLIDER_COUNT, 6) {
        let place = 2 * index as usize;
        let [value, end] = [SLIDERS, SLIDER_ENDS].map(|list| short(record, list + place).into());
        let name = name_at(record, SLIDER_NAMES, index);
        controller.add(InputKind::SLIDER, index, part(value, end), &name);
        controller.info.sliders = index + 1;
    }
    for index in 0..count(BUTTON_COUNT, 32) {
        let is_down = record[BUTTONS + index as usize] != 0;
        controller.add_button(index, is_down, &name_at(record, BUTTON_NAMES, index));
    }
    for index in 0..count(HAT_COUNT, 2) {
        let direction = short(record, HATS + 2 * index as usize) as u16;
        controller.add_hat(
            index,
            direction.checked_sub(1),
            &name_at(record, HAT_NAMES, index),
        );
    }
    for index in 0..count(DIAL_COUNT, 8) {
        let place = index as usize;
        let [value, end] = [DIALS, DIAL_ENDS].map(|list| i32::from(record[list + place] as i8));
        let name = name_at(record, DIAL_NAMES, index);
        controller.add(InputKind::DIAL, index, part(value, end), &name);
        controller.info.dials = index + 1;
    }
    Some(controller)
}

/// The record of a joystick, by its place in the engine's list.
fn joystick(index: i32) -> Option<[u8; JOYSTICK_SIZE]> {
    // SAFETY: static data; the index is checked.
    unsafe {
        let count = game::read::<i32>(JOYSTICK_COUNT).min(MOST);
        (0..count)
            .contains(&index)
            .then(|| game::read(JOYSTICKS + JOYSTICK_SIZE * index as usize))
    }
}

fn read_all() -> Vec<Reading> {
    if !game::is_hooked() {
        return vec![];
    }
    let focused = if window::has_focus() {
        FOCUSED.get().saturating_add(1)
    } else {
        0
    };
    FOCUSED.set(focused);
    let joysticks = (0..MOST).map_while(joystick).map(|record| {
        let mut controller = read_joystick(&record, |address| {
            if address == 0 {
                return [0; 3];
            }
            // SAFETY: the engine keeps the calibration there as long as the joystick.
            unsafe { (address as *const [i32; 3]).read_unaligned() }
        });
        // In the background Windows gives no state, and the engine keeps the last one
        controller.is_read &= focused >= FRAMES_UNTIL_READ;
        controller
    });
    // SAFETY: static data.
    let count = unsafe { game::read::<i32>(PLUGGED_COUNT) }.clamp(0, MOST) as usize;
    let plugged = (0..count).filter_map(|index| {
        // SAFETY: static data; there are as many as the engine says.
        let record: [u8; PLUGGED_SIZE] = unsafe { game::read(PLUGGED + PLUGGED_SIZE * index) };
        read_plugged(&record)
    });
    joysticks.chain(plugged).collect()
}

/// Whether the engine has a force feedback effect on an axis of a joystick.
pub fn has_effect(joystick_index: i32, axis: i32) -> bool {
    joystick(joystick_index)
        .and_then(|record| {
            let (block, _) = joystick_axis(&record, axis)?;
            let effect = &record[block + joystick::EFFECT..][..8];
            Some(effect.iter().any(|byte| *byte != 0))
        })
        .unwrap_or_default()
}

/// Starts a frame, and returns the hotkeys that were pressed.
pub fn frame() -> Vec<(ScriptId, ControllerInput)> {
    let new = read_all();
    let mut pressed = with(|controllers| {
        controllers.update(new);
        controllers.pressed_hotkeys()
    });
    // While a script has everything, the others get nothing
    pressed.retain(|(script, _)| !input::is_all_taken_from(*script));
    pressed
}

impl Controllers {
    fn update(&mut self, mut readings: Vec<Reading>) {
        for controller in &mut readings {
            let is_same = |before: &&Reading| *before.info.id == *controller.info.id;
            let before = self.readings.iter().find(is_same);
            controller.press(before);
        }
        self.readings = readings;
    }

    fn input(&self, wanted: &ControllerInput) -> Option<&Input> {
        self.readings
            .iter()
            .find_map(|controller| controller.input(wanted))
    }

    fn pressed_hotkeys(&self) -> Vec<(ScriptId, ControllerInput)> {
        let was_pressed = |input: &ControllerInput| {
            self.input(input)
                .is_some_and(|input| input.button.was_pressed)
        };
        self.hotkeys
            .iter()
            .filter(|(_, input)| was_pressed(input))
            .copied()
            .collect()
    }

    fn pressed(&self) -> Vec<ControllerInput> {
        let of_one = |controller: &'_ Reading| {
            let id = controller.info.id;
            let pressed = controller
                .inputs
                .iter()
                .filter(|input| input.button.was_pressed);
            pressed
                .map(|input| ControllerInput {
                    controller: id,
                    kind: input.kind,
                    number: input.number,
                })
                .collect::<Vec<_>>()
        };
        self.readings.iter().flat_map(of_one).collect()
    }
}

pub fn list() -> Vec<Controller> {
    with(|controllers| {
        controllers
            .readings
            .iter()
            .map(|controller| controller.info)
            .collect()
    })
}

pub fn value(script: ScriptId, input: &ControllerInput) -> f32 {
    if input::is_all_taken_from(script) {
        return 0.0;
    }
    with(|controllers| controllers.input(input).map_or(0.0, |input| input.value))
}

pub fn button(script: ScriptId, input: &ControllerInput) -> Button {
    if input::is_all_taken_from(script) {
        return Button::default();
    }
    with(|controllers| controllers.input(input).map(|input| input.button)).unwrap_or_default()
}

pub fn pressed(script: ScriptId) -> Vec<ControllerInput> {
    if input::is_all_taken_from(script) {
        return vec![];
    }
    with(|controllers| controllers.pressed())
}

/// The name for the player: the game's, or one of the hook's own.
pub fn name(input: &ControllerInput) -> String {
    let own = with(|controllers| controllers.input(input).map(|input| input.name.clone()));
    label(input, own.as_deref().unwrap_or_default())
}

fn label(input: &ControllerInput, own: &str) -> String {
    let (kind, direction) = match input.kind {
        InputKind::AXIS => ("Axis", " +"),
        InputKind::AXIS_NEGATIVE => ("Axis", " -"),
        InputKind::SLIDER => ("Slider", ""),
        InputKind::BUTTON => ("Button", ""),
        InputKind::HAT_UP => ("Hat", " up"),
        InputKind::HAT_RIGHT => ("Hat", " right"),
        InputKind::HAT_DOWN => ("Hat", " down"),
        InputKind::HAT_LEFT => ("Hat", " left"),
        InputKind::DIAL => ("Dial", ""),
        _ => return String::new(),
    };
    if own.is_empty() {
        format!("{kind} {}{direction}", input.number)
    } else {
        format!("{own}{direction}")
    }
}

/// Registers a hotkey, or returns the script that has it.
pub fn register_hotkey(script: ScriptId, input: ControllerInput) -> Result<(), ScriptId> {
    with(|controllers| {
        let taken = controllers
            .hotkeys
            .iter()
            .find(|(_, taken)| *taken == input);
        match taken {
            Some((owner, _)) if *owner != script => return Err(*owner),
            Some(_) => {}
            None => controllers.hotkeys.push((script, input)),
        }
        Ok(())
    })
}

pub fn release_hotkey(script: ScriptId, input: ControllerInput) {
    with(|controllers| {
        controllers
            .hotkeys
            .retain(|taken| *taken != (script, input))
    });
}

/// Forgets a script that was stopped.
pub fn remove(script: ScriptId) {
    with(|controllers| controllers.hotkeys.retain(|(owner, _)| *owner != script));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(record: &mut [u8], place: usize, bytes: &[u8]) {
        record[place..][..bytes.len()].copy_from_slice(bytes);
    }

    fn put_int(record: &mut [u8], place: usize, number: i32) {
        put(record, place, &number.to_le_bytes());
    }

    fn put_short(record: &mut [u8], place: usize, number: i16) {
        put(record, place, &number.to_le_bytes());
    }

    fn input(text: &str) -> ControllerInput {
        text.parse().unwrap()
    }

    /// With the axes X and slider 1, and nothing pressed.
    fn wheel() -> Vec<u8> {
        use joystick::*;
        let mut record = vec![0; JOYSTICK_SIZE];
        put_int(&mut record, GUID, 0x81CA_5840_u32 as i32);
        put(
            &mut record,
            GUID + 4,
            &[
                0xCA, 0xF8, 0xF1, 0x11, 0x80, 0x03, 0x44, 0x45, 0x53, 0x54, 0, 0,
            ],
        );
        put(&mut record, NAME, b"Wheel (2)");
        put_int(&mut record, HAS_MOTOR, 1);
        put_int(&mut record, AXIS_COUNT, 2);
        put_int(&mut record, AXIS_TYPES + 4, 6);
        put(&mut record, SLIDERS + AXIS_NAME, b"Throttle");
        put_int(&mut record, STATE, 500);
        for hat in 0..HAT_COUNT as usize {
            put_int(&mut record, HATS + 4 * hat, -1);
        }
        record
    }

    fn read_wheel(record: &[u8]) -> Reading {
        read_joystick(record, |_| [0, 1000, 500])
    }

    fn values(controller: &Reading, inputs: &[&str]) -> Vec<f32> {
        inputs
            .iter()
            .map(|text| controller.input(&input(text)).unwrap().value)
            .collect()
    }

    const WHEEL: &str = "81CA5840-F8CA-11F1-8003-444553540000";

    #[test]
    fn reads_a_joystick() {
        use joystick::*;
        let mut record = wheel();
        put_int(&mut record, STATE, 250);
        put_int(&mut record, STATE + 4 * 6, 1000);
        put_int(&mut record, HATS, 4500);
        record[BUTTONS + 31] = 0x80;
        let controller = read_wheel(&record);
        let info = controller.info;
        assert_eq!((&*info.id, &*info.name), (WHEEL, "Wheel (2)"));
        assert_eq!((info.axes, info.buttons, info.hats), (2, 32, 4));
        assert!(info.has_force_feedback && controller.is_read);
        let read = |kinds: [&str; 4]| {
            let inputs = kinds.map(|kind| format!("{WHEEL} {kind}"));
            values(&controller, &inputs.each_ref().map(String::as_str))
        };
        let axes = ["AXIS 1", "AXIS_NEGATIVE 1", "AXIS 2", "BUTTON 32"];
        assert_eq!(read(axes), [-0.5, 0.5, 1.0, 1.0]);
        let hats = ["HAT_UP 1", "HAT_RIGHT 1", "HAT_LEFT 1", "HAT_UP 2"];
        assert_eq!(read(hats), [1.0, 1.0, 0.0, 0.0]);
    }

    /// With one input of each kind.
    fn pad() -> Vec<u8> {
        use plugged::*;
        let mut record = vec![0; PLUGGED_SIZE];
        put_int(&mut record, 0, 1);
        put(&mut record, TYPE_NAME, b"Pad");
        put(&mut record, ID, b"pad-1");
        for count in [
            AXIS_COUNT,
            SLIDER_COUNT,
            BUTTON_COUNT,
            HAT_COUNT,
            DIAL_COUNT,
        ] {
            record[count] = 1;
        }
        for (part, number) in [-1000, 1000, 0].into_iter().enumerate() {
            put_short(&mut record, AXIS_RANGES + 2 * part, number);
        }
        put_short(&mut record, SLIDER_ENDS, 200);
        record[DIAL_ENDS] = 100;
        record
    }

    #[test]
    fn reads_a_controller_of_a_plugin() {
        use plugged::*;
        let mut record = pad();
        put_short(&mut record, AXES, 200);
        put_short(&mut record, SLIDERS, 100);
        record[BUTTONS] = 1;
        put_short(&mut record, HATS, 27001);
        record[DIALS] = 25;
        let controller = read_plugged(&record).unwrap();
        assert_eq!(&*controller.info.name, "Pad");
        let inputs = [
            "pad-1 AXIS 1",
            "pad-1 SLIDER 1",
            "pad-1 BUTTON 1",
            "pad-1 HAT_LEFT 1",
            "pad-1 HAT_UP 1",
            "pad-1 DIAL 1",
        ];
        assert_eq!(
            values(&controller, &inputs),
            [0.2, 0.5, 1.0, 1.0, 0.0, 0.25]
        );
        put(&mut record, PROFILE_NAME, b"Own pad");
        put_int(&mut record, 0, 1);
        assert_eq!(&*read_plugged(&record).unwrap().info.name, "Own pad");
        // Gone
        put_int(&mut record, 0, 0);
        assert!(read_plugged(&record).is_none());
    }

    #[test]
    fn a_controller_without_a_range_rests() {
        assert_eq!(axis(5, [0, 0, 0]), 0.0);
        assert_eq!(axis(1500, [0, 1000, 500]), 1.0);
    }

    fn move_wheel(controllers: &mut Controllers, position: i32) -> Vec<String> {
        let mut record = wheel();
        put_int(&mut record, joystick::STATE, position);
        controllers.update(vec![read_wheel(&record)]);
        let pressed = controllers.pressed();
        pressed.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn an_axis_presses_once_even_if_it_trembles() {
        let mut controllers = Controllers::default();
        let button = |controllers: &Controllers| {
            let wanted = input(&format!("{WHEEL} AXIS 1"));
            controllers.input(&wanted).unwrap().button
        };
        assert!(move_wheel(&mut controllers, 700).is_empty());
        assert_eq!(
            move_wheel(&mut controllers, 755),
            [format!("{WHEEL} AXIS 1")]
        );
        assert!(move_wheel(&mut controllers, 745).is_empty());
        assert!(button(&controllers).is_down);
        assert!(move_wheel(&mut controllers, 755).is_empty());
        assert!(move_wheel(&mut controllers, 600).is_empty());
        assert!(button(&controllers).was_released);
    }

    #[test]
    fn what_was_down_before_presses_nothing() {
        let mut controllers = Controllers::default();
        // A pedal at rest, right after the start
        assert!(move_wheel(&mut controllers, 0).is_empty());
        // Without the focus everything is up, and tells no release
        let mut away = read_wheel(&wheel());
        away.is_read = false;
        controllers.update(vec![away]);
        let wanted = input(&format!("{WHEEL} AXIS_NEGATIVE 1"));
        let resting = controllers.input(&wanted).unwrap();
        assert_eq!((resting.value, resting.button), (0.0, Button::default()));
        assert!(move_wheel(&mut controllers, 0).is_empty());
        // Before the first state of all
        let mut record = wheel();
        record[joystick::STATE..][..joystick::STATE_SIZE].fill(0);
        assert!(!read_wheel(&record).is_read);
    }

    #[test]
    fn the_first_script_keeps_a_hotkey() {
        let input = input("pad-1 BUTTON 1");
        assert_eq!(register_hotkey(1, input), Ok(()));
        assert_eq!(register_hotkey(1, input), Ok(()));
        assert_eq!(register_hotkey(2, input), Err(1));
        release_hotkey(2, input);
        assert_eq!(register_hotkey(2, input), Err(1));
        with(|controllers| {
            controllers.update(vec![read_plugged(&pad()).unwrap()]);
            let mut record = pad();
            record[plugged::BUTTONS] = 1;
            controllers.update(vec![read_plugged(&record).unwrap()]);
            assert_eq!(controllers.pressed_hotkeys(), [(1, input)]);
        });
        remove(1);
        assert_eq!(register_hotkey(2, input), Ok(()));
    }

    #[test]
    fn an_input_has_a_name_in_any_case() {
        assert_eq!(label(&input("x AXIS_NEGATIVE 2"), ""), "Axis 2 -");
        assert_eq!(label(&input("x AXIS 2"), "L Stick X"), "L Stick X +");
        assert_eq!(label(&input("x HAT_LEFT 1"), "D-Pad"), "D-Pad left");
        assert_eq!(name(&input("gone BUTTON 3")), "Button 3");
    }
}
