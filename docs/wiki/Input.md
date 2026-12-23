A script can react to keys, the mouse, wheels, pads and pedals, read text that the player types, and add to the force on the player's wheel.

To press the throttle or turn the wheel for the player instead, see [Changing karts](Changing-Karts). For a window with buttons, use a [panel](Panels): it handles the mouse for you.

## React to a hotkey

A hotkey calls the script once each time it is pressed. Register it with `register_hotkey`, best in `load`, and implement `Script::hotkey`:

```rust
use krp_script_hook_sdk::{Color, Context, Hotkey, Key, Result, Script, script};

const RESET: Hotkey = Hotkey {
    ctrl: true,
    ..Hotkey::new(Key::F6)
};

struct Counter {
    count: u32,
}

impl Script for Counter {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F6)?;
        context.register_hotkey(RESET)?;
        Ok(Self { count: 0 })
    }

    fn hotkey(&mut self, _context: &mut Context, hotkey: Hotkey) {
        if hotkey == RESET {
            self.count = 0;
        } else {
            self.count += 1;
        }
    }

    fn frame(&mut self, context: &mut Context) {
        let text = format!("F6 pressed {} times", self.count);
        context.draw().text((40.0, 40.0), 40.0, Color::WHITE, &text);
    }
}

script!(Counter);
```

- **One script has a hotkey.** The first one keeps it. For others `register_hotkey` fails with `Error::Taken`, which names the script that has it. With `?` in `load`, as above, the script then doesn't start.
- `release_hotkey` gives a hotkey back, so that other scripts can have it. This also happens when the script stops.
- F6 and Ctrl+F6 are two hotkeys. If several fit, only the one with the most keys counts. F6 alone also fits while Ctrl is held, unless a script has registered Ctrl+F6.
- Hotkeys rest while the player types into a text field of the game.
- While another script has [all input](#take-the-mouse-or-all-input), hotkeys of the others rest.

### Avoid keys of the game

The player may have bound the same key to a control of the game. Both then happen, and the log says so. F1 and F6 are free by default.

The game uses these keys on every screen, and the player can't bind them to something else: Escape, F9 (the next song), F10 and F11 (screenshots), Ctrl+F (the frame rate) and Ctrl+V (the game's version). The log warns of them too. It doesn't know the keys that count only on some of the game's screens, such as the number keys in the replay.

### Let the player choose the hotkey

A `Hotkey` can be read from a text such as `F6` or `Ctrl+Shift+K`, and printed as one. So it can stand in a file in the [script's folder](How-Scripts-Work):

```rust
use krp_script_hook_sdk::{Context, Hotkey, Key, Result};

/// Reads `hotkey.txt`, or takes F6 if there is none.
fn register(context: &mut Context) -> Result<Hotkey> {
    let file = context.folder().join("hotkey.txt");
    let hotkey = if file.is_file() {
        std::fs::read_to_string(file)?.trim().parse()?
    } else {
        Hotkey::new(Key::F6)
    };
    context.register_hotkey(hotkey)?;
    context.log().info(format!("press {hotkey}"));
    Ok(hotkey)
}
```

The name of a key is that of its [constant](#names-of-the-keys), in any case, with or without `_`. A digit can stand alone. So `page up`, `PAGE_UP` and `5` all work. Another text gives an error that says what is wrong.

The fields of `Hotkey`:

| Field | Meaning |
| --- | --- |
| `key` | The key to press. |
| `ctrl` | With Ctrl held down, the left or the right one. |
| `shift` | With Shift held down. |
| `alt` | With Alt held down. |

`Hotkey::new(key)` is a key alone. Where a `Hotkey` is wanted, a `Key` works too.

## Read keys that are held

`context.key(key)` gives the state of a key in this frame as a `Button`:

| Field | Meaning |
| --- | --- |
| `is_down` | It is down. |
| `was_pressed` | It went down since the last frame. |
| `was_released` | It went up since the last frame. |

```rust
use krp_script_hook_sdk::{Context, Key};

/// Call this in `frame`. Gives a new value while an arrow key is held.
fn change(context: &Context, value: f32) -> f32 {
    let step = 0.5 * context.elapsed();
    if context.key(Key::UP).is_down {
        value + step
    } else if context.key(Key::DOWN).is_down {
        value - step
    } else {
        value
    }
}
```

All keys are up while the player types into a text field of the game, and while another script has all input. A key let go meanwhile never tells `was_released`. So what lasts as long as a key is held should end when `is_down` is false, not on `was_released`.

Reading a key doesn't take it from the game or from other scripts.

### Names of the keys

A `Key` is a place on the keyboard. The names are those of a US keyboard: on a German one, `Key::Y` is the key labelled Z.

<details>
<summary>All keys</summary>

| `Key` | Key |
| --- | --- |
| `ESCAPE` | Escape, which the game uses on every screen. |
| `DIGIT_1` | The digit 1 above the letters. |
| `DIGIT_2` | The digit 2 above the letters. |
| `DIGIT_3` | The digit 3 above the letters. |
| `DIGIT_4` | The digit 4 above the letters. |
| `DIGIT_5` | The digit 5 above the letters. |
| `DIGIT_6` | The digit 6 above the letters. |
| `DIGIT_7` | The digit 7 above the letters. |
| `DIGIT_8` | The digit 8 above the letters. |
| `DIGIT_9` | The digit 9 above the letters. |
| `DIGIT_0` | The digit 0 above the letters. |
| `MINUS` | `-` |
| `EQUALS` | `=` |
| `BACKSPACE` | Backspace. |
| `TAB` | Tab. |
| `Q` | Q. |
| `W` | W. |
| `E` | E. |
| `R` | R. |
| `T` | T. |
| `Y` | Y. |
| `U` | U. |
| `I` | I. |
| `O` | O. |
| `P` | P. |
| `LEFT_BRACKET` | `[` |
| `RIGHT_BRACKET` | `]` |
| `ENTER` | The large Enter. |
| `LEFT_CTRL` | The left Ctrl. |
| `A` | A. |
| `S` | S. |
| `D` | D. |
| `F` | F. |
| `G` | G. |
| `H` | H. |
| `J` | J. |
| `K` | K. |
| `L` | L. |
| `SEMICOLON` | `;` |
| `APOSTROPHE` | `'` |
| `GRAVE` | The key below Escape. |
| `LEFT_SHIFT` | The left Shift. |
| `BACKSLASH` | `\` |
| `Z` | Z. |
| `X` | X. |
| `C` | C. |
| `V` | V. |
| `B` | B. |
| `N` | N. |
| `M` | M. |
| `COMMA` | `,` |
| `PERIOD` | `.` |
| `SLASH` | `/` |
| `RIGHT_SHIFT` | The right Shift. |
| `NUMPAD_MULTIPLY` | `*` on the number pad. |
| `LEFT_ALT` | The left Alt. |
| `SPACE` | The space bar. |
| `CAPS_LOCK` | Caps Lock. |
| `F1` | F1. |
| `F2` | F2. |
| `F3` | F3. |
| `F4` | F4. |
| `F5` | F5. |
| `F6` | F6. |
| `F7` | F7. |
| `F8` | F8. |
| `F9` | F9. |
| `F10` | F10. |
| `NUM_LOCK` | Num Lock. |
| `SCROLL_LOCK` | Scroll Lock. |
| `NUMPAD_7` | 7 on the number pad. |
| `NUMPAD_8` | 8 on the number pad. |
| `NUMPAD_9` | 9 on the number pad. |
| `NUMPAD_MINUS` | `-` on the number pad. |
| `NUMPAD_4` | 4 on the number pad. |
| `NUMPAD_5` | 5 on the number pad. |
| `NUMPAD_6` | 6 on the number pad. |
| `NUMPAD_PLUS` | `+` on the number pad. |
| `NUMPAD_1` | 1 on the number pad. |
| `NUMPAD_2` | 2 on the number pad. |
| `NUMPAD_3` | 3 on the number pad. |
| `NUMPAD_0` | 0 on the number pad. |
| `NUMPAD_PERIOD` | `.` on the number pad. |
| `ANGLE_BRACKET` | The key right of the left Shift, which a US keyboard doesn't have. |
| `F11` | F11. |
| `F12` | F12. |
| `NUMPAD_ENTER` | Enter on the number pad. |
| `RIGHT_CTRL` | The right Ctrl. |
| `NUMPAD_DIVIDE` | `/` on the number pad. |
| `RIGHT_ALT` | The right Alt. |
| `PAUSE` | Pause. |
| `HOME` | Home. |
| `UP` | The arrow up. |
| `PAGE_UP` | Page Up. |
| `LEFT` | The arrow left. |
| `RIGHT` | The arrow right. |
| `END` | End. |
| `DOWN` | The arrow down. |
| `PAGE_DOWN` | Page Down. |
| `INSERT` | Insert. |
| `DELETE` | Delete. |

</details>

## Take the mouse or all input

`context.take_input(focus)` takes input from the game and shows a pointer, until `context.release_input()`.

| `Focus` | What the script takes |
| --- | --- |
| `MOUSE` | The mouse. Driving goes on. |
| `EVERYTHING` | The mouse, the keyboard and all controls: the kart rolls without anybody driving it. |

```rust
use krp_script_hook_sdk::{Color, Context, Focus, Result};

/// For a hotkey: shows the pointer or hides it.
fn toggle(context: &mut Context) -> Result<()> {
    if context.mouse().is_some() {
        context.release_input();
        Ok(())
    } else {
        context.take_input(Focus::MOUSE)
    }
}

/// Call this in `frame`.
fn mark_click(context: &mut Context) {
    let Some(mouse) = context.mouse() else {
        return;
    };
    let color = if mouse.left.is_down { Color::GREEN } else { Color::WHITE };
    context.draw().circle((mouse.x, mouse.y), 20.0, color.alpha(0.5));
}
```

- One script has the input at a time. For others `take_input` fails with `Error::Taken`.
- A script that has it already can call `take_input` again to change how much it takes.
- When the script stops, the game gets its input back.

`context.mouse()` gives the mouse, or `None` if this script doesn't have the input. The fields of `Mouse`:

| Field | Meaning |
| --- | --- |
| `x`, `y` | The place from the left and from the top, in the units of the [overlay](Drawing-on-the-Screen#know-the-units). |
| `wheel` | How far the wheel turned since the last frame, in notches; positive away from the player. |
| `left`, `right`, `middle` | The buttons, each a `Button` as above. `middle` is the wheel's button. |

## Read typed text

While the script has `Focus::EVERYTHING`, `context.typed_text()` gives the text typed since the last frame. Enter is `\r`, Backspace `\u{8}` and Tab `\t`.

```rust
use krp_script_hook_sdk::Context;

/// Call this in every frame while the field is open. True once the player presses Enter.
fn edit(context: &Context, text: &mut String) -> bool {
    for character in context.typed_text().chars() {
        match character {
            '\r' => return true,
            '\u{8}' => _ = text.pop(),
            character if !character.is_control() => text.push(character),
            _ => {}
        }
    }
    false
}
```

While the script asks for typed text, those of its hotkeys that would write something rest, such as K. F6 and Ctrl+K go on. The [text field of a panel](Panels#let-the-player-type) does all this for you.

## Read the driving controls

`context.control(control)` tells what the player does on a driving control, whatever it is bound to. It is the value before the driving aids. It works on the track only.

For what the kart gets in the end, read `throttle`, `brake` and `steering` in its [state](Reading-the-Game#read-the-state-of-a-kart).

```rust
use krp_script_hook_sdk::{Color, Context, Control};

/// Call this in `frame`.
fn show_pedals(context: &mut Context) {
    let pedals = [(Control::THROTTLE, Color::GREEN), (Control::BRAKE, Color::RED)];
    let draw = context.draw();
    for (index, (control, color)) in pedals.into_iter().enumerate() {
        let height = 100.0 * context.control(control);
        draw.rectangle((40.0 + 30.0 * index as f32, 300.0 - height), 20.0, height, color);
    }
}
```

All go from 0 to 1, or from -1 to 1 where two directions are named.

| `Control` | Meaning |
| --- | --- |
| `STEER` | Left and right. |
| `THROTTLE` | The throttle. |
| `BRAKE` | The brake. |
| `FRONT_BRAKES` | The front brakes' own lever. |
| `SHIFT_UP` | Shift up. |
| `SHIFT_DOWN` | Shift down. |
| `CLUTCH` | The clutch. |
| `BRAKE_BIAS` | Brake bias to the rear and the front. |
| `RADIATOR_COVER` | The radiator cover, open and closed. |
| `RADIATOR_ARM_COVER` | Cover the radiator with an arm. |
| `CHANGE_VIEW` | Change the view. |
| `LOOK_BACK` | Look back. |
| `LOOK_LEFT` | Look left. |
| `LOOK_RIGHT` | Look right. |
| `VISOR_WIPE` | Wipe the visor. |
| `RAISE_ARM` | Raise an arm. |
| `COMPLAIN` | Complain. |
| `WIN_GESTURE` | Cheer. |
| `ANGRY_GESTURE` | Be angry. |
| `THUMBS_UP` | Thumbs up. |
| `CHAT` | Open the chat. |
| `CHANGE_DASH` | The dash's next page. |
| `LOW_SPEED` | The carburettor's low speed screw, in and out. |
| `PUSH` | Push the kart. |
| `STARTER` | Stop and start the engine. |
| `TUCK` | Tuck in. |
| `AIR_CHOKE` | Cover the air intake. |
| `WING_SLIDER` | The wing's slider. |

`context.control_inputs(control)` tells what the player has bound a control to: nothing, one input, or two for a control with two directions, the one towards -1 first. Each is a `BoundInput`:

| `BoundInput` | Meaning |
| --- | --- |
| `Key(Key)` | A key. |
| `Controller(ControllerInput)` | An input of a controller, which may not be connected. |

## Read wheels, pads and pedals

`context.controllers()` lists the controllers that the game reads, whether driving controls are bound to them or not. The game looks for wheels and joysticks only when it starts, and doesn't tell when one is pulled out. Pads that a plugin of the game reads, such as those of XInput, come and go.

| `Controller` | Meaning |
| --- | --- |
| `id` | Tells it from all others, and stays the same when the game is started again. No spaces. |
| `name` | The name that the game shows. |
| `axes`, `sliders`, `dials` | How many of each it has. |
| `buttons`, `hats` | How many it has at most: the game doesn't know the number of each controller. |
| `has_force_feedback` | It has a motor for force feedback. |

A `ControllerInput` names one input of a controller:

| Field | Meaning |
| --- | --- |
| `controller` | The `id` of the controller. |
| `kind` | What it is, an `InputKind`. |
| `number` | Which one of its kind, from 1. The two directions of an axis have the same number, and so do the four of a hat. |

| `InputKind` | Meaning |
| --- | --- |
| `AXIS` | An axis, towards its larger end: 1 there, 0 in the middle and -1 at the other end. |
| `AXIS_NEGATIVE` | The same axis, towards its smaller end: 1 there and -1 at the larger one. |
| `SLIDER` | Something that goes from 0 at rest to 1, such as a trigger. Most pedals are an axis. |
| `BUTTON` | A button: 0 or 1. |
| `HAT_UP`, `HAT_RIGHT`, `HAT_DOWN`, `HAT_LEFT` | A hat pressed in this direction, also diagonally: 0 or 1. |
| `DIAL` | A dial, from 0 to 1. |

These functions read an input:

| Function | Gives |
| --- | --- |
| `controller_value(&input)` | Its value, before the deadzone and the other settings of the player. Those belong to the driving controls. |
| `controller_button(&input)` | The input as a `Button`, which is down when the input is more than half way. |
| `input_name(&input)` | A name for the player, such as `L Trigger` or `Button 3`. The game knows real names for the controllers it has a profile of; for others the hook makes one up. |
| `pressed_inputs()` | The inputs of all controllers that went down since the last frame. |

- The value is 0 if there is no such input, and while another script has all input.
- Wheels and joysticks rest at 0 too while the game's window doesn't have the focus.
- As with keys, end what lasts as long as an input is held when it isn't down.

## Use a button of a wheel as a hotkey

`register_controller_hotkey(&input)` works like `register_hotkey`, and calls `Script::controller_hotkey`. The controller doesn't have to be connected. `release_controller_hotkey(&input)` gives the input back.

To let the player pick an input, wait for `pressed_inputs`. A pedal counts when it is half way down, a wheel when it is turned half as far as it goes. A `ControllerInput` can be written to a text and read from one, such as `81CA5840-F8CA-11F1-8003-444553540000 BUTTON 3`, so the choice can be kept in a file:

```rust
use std::path::PathBuf;

use krp_script_hook_sdk::{Color, Context, ControllerInput, Result, Script, script};

struct Picker {
    chosen: Option<ControllerInput>,
}

fn file(context: &Context) -> PathBuf {
    context.folder().join("button.txt")
}

fn choose(context: &mut Context, input: ControllerInput) -> Result<()> {
    context.register_controller_hotkey(&input)?;
    std::fs::write(file(context), input.to_string())?;
    Ok(())
}

impl Script for Picker {
    fn load(context: &mut Context) -> Result<Self> {
        let file = file(context);
        let mut chosen = None;
        if file.is_file() {
            let input = std::fs::read_to_string(file)?.parse()?;
            context.register_controller_hotkey(&input)?;
            chosen = Some(input);
        }
        Ok(Self { chosen })
    }

    fn frame(&mut self, context: &mut Context) {
        if self.chosen.is_some() {
            return;
        }
        context.draw().text((40.0, 40.0), 40.0, Color::WHITE, "Press a button");
        if let Some(input) = context.pressed_inputs().first().copied() {
            match choose(context, input) {
                Ok(()) => self.chosen = Some(input),
                Err(error) => context.log().warning(error.to_string()),
            }
        }
    }

    fn controller_hotkey(&mut self, context: &mut Context, input: &ControllerInput) {
        let name = context.input_name(input);
        context.log().info(format!("{name} was pressed"));
    }
}

script!(Picker);
```

The first script keeps an input; for others this fails with `Error::Taken`. The player may have bound a control of the game to it, which then happens as well: the log says so. While another script has all input, controller hotkeys rest.

## Add to the force on the wheel

`context.add_force_feedback(force)` adds to the force that the game puts on the player's wheel, **in this frame only**. To keep it up, call it in every `frame`. What other callbacks add may be lost.

Positive turns the wheel to the right, negative to the left. The game's own force is the torque of the steered wheels in Nm, up to about 30 in a tight corner. How strong that feels is up to the wheel and the player's settings.

For a vibration, change the sign every few frames. There is no other way to shake a wheel:

```rust
use krp_script_hook_sdk::{Context, Result, Surface};

/// Call this in `frame`, with a number that goes up by 1 in each.
fn shake_on_grass(context: &mut Context, frame: u32) -> Result<()> {
    let state = context
        .player_kart()
        .and_then(|kart| context.kart_state(kart.number));
    let on_grass = state.is_some_and(|state| {
        state.wheels[..2].iter().any(|wheel| wheel.surface == Surface::GRASS)
    });
    if on_grass {
        let is_right = frame / 3 % 2 == 0;
        context.add_force_feedback(if is_right { 3.0 } else { -3.0 })?;
    }
    Ok(())
}
```

**A wheel can hurt somebody**, so the hook keeps the force in bounds:

- What all scripts add together is at most 10, and at most half of what the motor can do. More than 10 in one call fails.
- It changes by at most 200 per second, so a jolt needs a few frames to build up.
- It ends at once when no script asks for a force any more, or when one stops or crashes.
- It ends when the game pauses, its window loses the focus, or the kart leaves the track.

The menu of a session with other players doesn't pause the game, so there the force goes on. The wheel also keeps the last force while a script holds up the game, so don't wait for anything in a script.

Without a wheel, or if the player has switched force feedback off, nothing happens.

`context.force_feedback()` gives the force that the wheel got last, or `None` if it gets none: off the track, during a pause and in the background, or because the player steers without force feedback.

| `ForceFeedback` | Meaning |
| --- | --- |
| `force` | The game's own force and what scripts added, in the same units and direction as above. |
| `limit` | The force at which the motor gives all it can, from the strength that the player has set: 30 at 100 %. The game cuts off what is above. |

## See also

- [Panels](Panels), [Changing karts](Changing-Karts), [Drawing on the screen](Drawing-on-the-Screen)
- Examples: [`hello`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/hello.rs) has a hotkey, [`free_camera`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/free_camera.rs) takes all input, [`dashboard`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/dashboard.rs) shows the steering.
- docs.rs: [`Context`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/struct.Context.html), [`Key`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/struct.Key.html), [`ControllerInput`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/struct.ControllerInput.html)
