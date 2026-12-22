//! Keys, mouse and driving controls for the scripts, and keeping them from the game.
//!
//! The game asks the engine for its input. While a script has the input, the hook answers in the
//! engine's place, so that the engine goes on reading the devices and scripts can use them. Mouse
//! clicks and typed characters come as messages of the window. Details:
//! `docs/research/script-camera-and-panels.md`.

use std::cell::RefCell;

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Button, Control, Focus, Hotkey, Key, Mouse, SCREEN_HEIGHT};
use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_VSC, MapVirtualKeyW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::game::{self, EngineCall};
use crate::{ansi, keyboard, screen, window};

const KEYS_DOWN: usize = 0x663620;
const KEYS_PRESSED: usize = 0x663820;
const KEYS_RELEASED: usize = 0x663920;
const CONTROLS: usize = 0x6F7AA0;
const CONTROL_COUNT: i32 = 32;
/// The engine's records of what the controls are bound to.
const BINDINGS: usize = 0x9797C0;
const BINDING_SIZE: usize = 336;
/// As many as were in use, and some more; unused ones are marked.
const BINDING_COUNT: usize = 64;

const KEY_PRESSED: u32 = 703;
const KEY_DOWN: u32 = 704;
const MOUSE_STICK: u32 = 705;
const MOUSE_MOVEMENT: u32 = 712;
const CONTROL_VALUE: u32 = 724;

/// Keys that the game uses on every screen and that can't be bound; see
/// `docs/research/script-camera-and-panels.md`.
const FIXED_KEYS: [(Hotkey, &str); 6] = [
    (Hotkey::new(Key::ESCAPE), "back and pause"),
    (Hotkey::new(Key::F9), "the next song"),
    (Hotkey::new(Key::F10), "a large screenshot"),
    (Hotkey::new(Key::F11), "a screenshot"),
    (ctrl(Key::F), "the frame rate"),
    (ctrl(Key::V), "the game's version"),
];

const fn ctrl(key: Key) -> Hotkey {
    Hotkey {
        ctrl: true,
        ..Hotkey::new(key)
    }
}

#[derive(Default)]
struct Input {
    hotkeys: Vec<(ScriptId, Hotkey)>,
    focus: Option<(ScriptId, Focus)>,
    /// What came since the last frame, and what this frame's scripts see
    next: Collected,
    now: Collected,
}

#[derive(Clone, Default)]
struct Collected {
    mouse: Mouse,
    typed: String,
}

thread_local! {
    static INPUT: RefCell<Input> = RefCell::default();
}

fn with<R>(run: impl FnOnce(&mut Input) -> R) -> R {
    INPUT.with_borrow_mut(run)
}

/// Which of the hotkeys a pressed key means: of those whose other keys are held, the one with the
/// most.
fn choose(
    hotkeys: &[(ScriptId, Hotkey)],
    pressed: Key,
    held: impl Fn([Key; 2]) -> bool,
) -> Option<(ScriptId, Hotkey)> {
    let ctrl = held([Key::LEFT_CTRL, Key::RIGHT_CTRL]);
    let shift = held([Key::LEFT_SHIFT, Key::RIGHT_SHIFT]);
    let alt = held([Key::LEFT_ALT, Key::RIGHT_ALT]);
    hotkeys
        .iter()
        .filter(|(_, hotkey)| {
            hotkey.key == pressed
                && (ctrl || !hotkey.ctrl)
                && (shift || !hotkey.shift)
                && (alt || !hotkey.alt)
        })
        .max_by_key(|(_, hotkey)| {
            u32::from(hotkey.ctrl) + u32::from(hotkey.shift) + u32::from(hotkey.alt)
        })
        .copied()
}

/// Whether the player types into the console or a text field of the game.
fn is_typing() -> bool {
    // SAFETY: the callers are on the main thread, and `is_hooked` stands for a known game.
    window::is_open() || (game::is_hooked() && unsafe { keyboard::is_text_focused() })
}

fn state(key: Key) -> Button {
    let Ok(index @ 0..256) = usize::try_from(key.0) else {
        return Button::default();
    };
    if !game::is_hooked() {
        return Button::default();
    }
    // SAFETY: static data, one byte per key.
    let is_set = |table: usize| unsafe { game::read::<u8>(table + index) } != 0;
    Button {
        is_down: is_set(KEYS_DOWN),
        was_pressed: is_set(KEYS_PRESSED),
        was_released: is_set(KEYS_RELEASED),
    }
}

/// Starts a frame, and returns the hotkeys that were pressed.
pub fn frame() -> Vec<(ScriptId, Hotkey)> {
    let is_typing = is_typing();
    with(|input| {
        input.now = input.next.clone();
        let mouse = &mut input.next.mouse;
        mouse.wheel = 0.0;
        for button in [&mut mouse.left, &mut mouse.right, &mut mouse.middle] {
            button.was_pressed = false;
            button.was_released = false;
        }
        input.next.typed.clear();
        // Typing into a script's text field must not press the hotkeys of others
        let has_everything = matches!(input.focus, Some((_, Focus::EVERYTHING)));
        if is_typing || input.hotkeys.is_empty() {
            return vec![];
        }
        let mut keys: Vec<_> = input.hotkeys.iter().map(|(_, hotkey)| hotkey.key).collect();
        keys.sort_unstable();
        keys.dedup();
        keys.into_iter()
            .filter(|key| state(*key).was_pressed)
            .filter_map(|key| {
                choose(&input.hotkeys, key, |keys| {
                    keys.iter().any(|key| state(*key).is_down)
                })
            })
            .filter(|(script, _)| {
                !has_everything || input.focus.is_some_and(|(owner, _)| owner == *script)
            })
            .collect()
    })
}

/// Registers a hotkey, or returns the script that has it.
pub fn register_hotkey(script: ScriptId, hotkey: Hotkey) -> Result<(), ScriptId> {
    with(|input| {
        match input.hotkeys.iter().find(|(_, taken)| *taken == hotkey) {
            Some((owner, _)) if *owner != script => return Err(*owner),
            Some(_) => {}
            None => input.hotkeys.push((script, hotkey)),
        }
        Ok(())
    })
}

pub fn release_hotkey(script: ScriptId, hotkey: Hotkey) {
    with(|input| input.hotkeys.retain(|taken| *taken != (script, hotkey)));
}

/// What the game or the console does with a hotkey, if anything.
pub fn used_by_game(hotkey: Hotkey) -> Option<String> {
    if let Some((_, use_)) = FIXED_KEYS.iter().find(|(fixed, _)| *fixed == hotkey) {
        return Some((*use_).to_owned());
    }
    if !game::is_hooked() {
        return None;
    }
    // SAFETY: only looks up the key.
    let console = unsafe { MapVirtualKeyW(window::console_key().into(), MAPVK_VK_TO_VSC) };
    if hotkey.key.0 == console as i32 {
        return Some("the console".to_owned());
    }
    (0..BINDING_COUNT)
        .map(|index| BINDINGS + BINDING_SIZE * index)
        .find_map(|binding| {
            const KEYBOARD: i32 = 1;
            // SAFETY: static data.
            unsafe {
                let int = |offset: usize| game::read::<i32>(binding + offset);
                let count = int(0x30).clamp(0, 2) as usize;
                let is_bound = int(0) != 0
                    && int(0x34) == KEYBOARD
                    && [0x6C, 0x70][..count]
                        .iter()
                        .any(|key| int(*key) == hotkey.key.0);
                is_bound.then(|| {
                    let name: [u8; 32] = game::read(binding + 0xC);
                    let end = name.iter().position(|byte| *byte == 0).unwrap_or(32);
                    format!("the control {}", ansi::decode(&name[..end]))
                })
            }
        })
}

pub fn key(script: ScriptId, key: Key) -> Button {
    let belongs_to_other =
        with(|input| matches!(input.focus, Some((owner, Focus::EVERYTHING)) if owner != script));
    if belongs_to_other || is_typing() {
        Button::default()
    } else {
        state(key)
    }
}

pub fn control(control: Control) -> f32 {
    if game::is_hooked() && (0..CONTROL_COUNT).contains(&control.0) {
        // SAFETY: static data; the index is checked.
        unsafe { game::read(CONTROLS + 4 * control.0 as usize) }
    } else {
        0.0
    }
}

/// Takes the input, or returns the script that has it.
pub fn take(script: ScriptId, focus: Focus) -> Result<(), ScriptId> {
    with(|input| match input.focus {
        Some((owner, _)) if owner != script => Err(owner),
        before => {
            if before.is_none() {
                input.next = Collected {
                    mouse: Mouse {
                        x: input.next.mouse.x,
                        y: input.next.mouse.y,
                        ..Mouse::default()
                    },
                    typed: String::new(),
                };
                input.now = input.next.clone();
            }
            input.focus = Some((script, focus));
            Ok(())
        }
    })
}

pub fn release(script: ScriptId) {
    with(|input| {
        if input.focus.is_some_and(|(owner, _)| owner == script) {
            input.focus = None;
        }
    });
}

fn is_owner(script: ScriptId) -> bool {
    with(|input| input.focus.is_some_and(|(owner, _)| owner == script)) && !window::is_open()
}

pub fn mouse(script: ScriptId) -> Option<Mouse> {
    is_owner(script).then(|| with(|input| input.now.mouse))
}

pub fn typed(script: ScriptId) -> String {
    if is_owner(script) {
        with(|input| input.now.typed.clone())
    } else {
        String::new()
    }
}

/// Where to draw the pointer, in the scripts' units.
pub fn pointer() -> Option<(f32, f32)> {
    with(|input| {
        input
            .focus
            .map(|_| (input.next.mouse.x, input.next.mouse.y))
    })
}

/// Forgets a script that was stopped.
pub fn remove(script: ScriptId) {
    release(script);
    with(|input| input.hotkeys.retain(|(owner, _)| *owner != script));
}

/// Answers the game's questions for its input while a script has it. `true` if the call is
/// answered.
///
/// # Safety
/// Only for engine calls on their way to the engine.
pub unsafe fn answer(call: &mut EngineCall) -> bool {
    let id = call.id();
    if !matches!(
        id,
        KEY_PRESSED | KEY_DOWN | MOUSE_STICK | MOUSE_MOVEMENT | CONTROL_VALUE
    ) {
        return false;
    }
    let Some((_, focus)) = with(|input| input.focus) else {
        return false;
    };
    let zero = |argument: usize, count: usize| {
        let place = call.argument(argument) as *mut u32;
        if !place.is_null() {
            // SAFETY: the game passes a place for this many numbers of 4 bytes.
            unsafe { place.write_bytes(0, count) };
        }
    };
    match id {
        MOUSE_STICK => {
            zero(0, 1);
            zero(1, 1);
            zero(2, 3);
        }
        MOUSE_MOVEMENT => {
            zero(0, 1);
            zero(1, 1);
        }
        _ if focus != Focus::EVERYTHING => return false,
        CONTROL_VALUE => zero(1, 1),
        _ => {}
    }
    call.answer = 0;
    true
}

/// Takes a message of the window for the script that has the input. `true` if the game must not
/// see it.
pub fn message(message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    // Follows the mouse all the time, so the pointer starts where it is
    if (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&message) && message != WM_MOUSEWHEEL {
        let scale = screen::scale();
        let part = |shift: u32| f32::from((lparam >> shift) as i16) / scale;
        with(|input| {
            input.next.mouse.x = part(0).clamp(0.0, SCREEN_HEIGHT * 10.0);
            input.next.mouse.y = part(16).clamp(0.0, SCREEN_HEIGHT);
        });
    }
    let Some((_, focus)) = with(|input| input.focus) else {
        return false;
    };
    let press = |button: fn(&mut Mouse) -> &mut Button, is_down: bool| {
        with(|input| {
            let button = button(&mut input.next.mouse);
            button.is_down = is_down;
            if is_down {
                button.was_pressed = true;
            } else {
                button.was_released = true;
            }
        });
        true
    };
    match message {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => press(|mouse| &mut mouse.left, true),
        WM_LBUTTONUP => press(|mouse| &mut mouse.left, false),
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => press(|mouse| &mut mouse.right, true),
        WM_RBUTTONUP => press(|mouse| &mut mouse.right, false),
        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => press(|mouse| &mut mouse.middle, true),
        WM_MBUTTONUP => press(|mouse| &mut mouse.middle, false),
        WM_MOUSEWHEEL => {
            let notches = f32::from((wparam >> 16) as i16) / WHEEL_DELTA as f32;
            with(|input| input.next.mouse.wheel += notches);
            true
        }
        WM_MOUSEMOVE => true,
        WM_CHAR if focus == Focus::EVERYTHING => {
            let typed = ansi::decode(&[wparam as u8]);
            with(|input| input.next.typed.push_str(&typed));
            true
        }
        WM_KEYDOWN | WM_KEYUP | WM_DEADCHAR => focus == Focus::EVERYTHING,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hotkey_with_the_most_keys_counts() {
        let plain = Hotkey::new(Key::F6);
        let with_ctrl = ctrl(Key::F6);
        let hotkeys = [(1, plain), (2, with_ctrl)];
        let pick = |pressed: Key, down: &[Key]| {
            choose(&hotkeys, pressed, |keys| {
                keys.iter().any(|key| down.contains(key))
            })
        };
        assert_eq!(pick(Key::F6, &[]), Some((1, plain)));
        assert_eq!(pick(Key::F6, &[Key::RIGHT_CTRL]), Some((2, with_ctrl)));
        // Shift may be a driving control that is held at the same time
        assert_eq!(pick(Key::F6, &[Key::LEFT_SHIFT]), Some((1, plain)));
        assert_eq!(pick(Key::F1, &[]), None);
    }

    #[test]
    fn the_first_script_keeps_a_hotkey_and_the_input() {
        let hotkey = Hotkey::new(Key::F6);
        assert_eq!(register_hotkey(1, hotkey), Ok(()));
        assert_eq!(register_hotkey(1, hotkey), Ok(()));
        assert_eq!(register_hotkey(2, hotkey), Err(1));
        assert_eq!(take(1, Focus::MOUSE), Ok(()));
        assert_eq!(take(2, Focus::MOUSE), Err(1));
        release(2);
        assert_eq!(take(1, Focus::EVERYTHING), Ok(()));
        remove(1);
        assert_eq!(register_hotkey(2, hotkey), Ok(()));
        assert_eq!(take(2, Focus::MOUSE), Ok(()));
    }

    #[test]
    fn a_click_lasts_one_frame() {
        take(1, Focus::EVERYTHING).unwrap();
        let place = (540 << 16) | 960;
        assert!(message(WM_LBUTTONDOWN, 0, place));
        assert!(message(WM_LBUTTONUP, 0, place));
        assert!(message(WM_CHAR, 'x' as usize, 0));
        frame();
        let mouse = mouse(1).unwrap();
        assert_eq!((mouse.x, mouse.y), (960.0, 540.0));
        assert!(mouse.left.was_pressed && mouse.left.was_released && !mouse.left.is_down);
        assert_eq!(typed(1), "x");
        assert_eq!(typed(2), "");
        frame();
        assert!(!super::mouse(1).unwrap().left.was_pressed);
        assert_eq!(typed(1), "");
    }

    #[test]
    fn without_a_script_the_game_gets_everything() {
        assert!(!message(WM_LBUTTONDOWN, 0, 0));
        take(1, Focus::MOUSE).unwrap();
        // Driving with the keyboard goes on
        assert!(!message(WM_KEYDOWN, 0x26, 0));
        assert!(message(WM_LBUTTONDOWN, 0, 0));
    }
}
