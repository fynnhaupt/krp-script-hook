# Script camera and script panels in practice

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: a [runtime check](#runtime-check) on the test track with screenshots, and static analysis of the exported pseudocode and disassembly. "Observed" means seen in the running game, "inferred" means deduced, "read" means read in the code but not tried.

A free camera on the track, an own panel over the driving view, keeping the player's input from the game, and the keys the game already uses. How the parts work is in [camera.md](camera.md), [ui.md](ui.md), [input.md](input.md) and [rendering.md](rendering.md); this file says what happens when a script uses them together.

A *forwarder* is a function that a hook puts in front of the engine dispatcher (pointer at `0x60BDB8`), see [hook-points.md](hook-points.md). Numbers of keys are DirectInput scan codes, decimal. The player's *kart slot* starts at `0x6F8540 + 0x9ED8 × (n − 1)`, with *n* the `int` at `0x67AD10`.

## What a script can do

| Goal | How | Status |
| ---- | --- | ------ |
| Free camera on the track, kart held or driving | Replace the matrix of 177 and the value of 176 in every frame, with the chase view on (`0x408860` = `1`) | observed |
| Move the ears with it | Replace the arguments of 672, 673 and 674 in every frame | observed |
| Hide the driver's body or the helmet | 93 `(handle, 1)` in every frame, after 672 and before 66 | observed |
| Hold the kart meanwhile | 483 `(vehicle, 1)`, let go with `0`. The vehicle's handle is at `0x04` in the kart slot | observed |
| Own panel with mouse and text input while driving | Load it as in [ui.md](ui.md#an-own-panel), pointer on with 251 `(1)` | observed |
| Take the whole keyboard and all controls away from the game | Answer [five engine calls](#blocking-the-games-input) in the forwarder | observed |
| Keep Escape from opening the pause menu | Return `1` for event 6 in the own panel | observed |
| Free the own panel or change the screen in its callback | 263 and 261, or the game's screen functions, straight from the callback | observed |
| Pick a hotkey that the game doesn't use | [Keys free for scripts](#keys-free-for-scripts) | observed on track, in the pit and in the replay |

Three traps:

- **Giving a text field the focus freezes the driving keys as they are.** A held throttle key stays pressed until the focus ends. See [Text fields](#text-fields).
- **A freed panel can still get events.** Keep the callback's code loaded for at least one more frame. See [Freeing a panel in its own callback](#freeing-a-panel-in-its-own-callback).
- **In the cockpit view, an own camera shows a driver without a head,** and the visor's dirt lies over the picture.

## Free camera

Replacing 177 `(view, matrix)` and 176 `(view, field of view)` is enough: the whole scene was drawn from there. The game keeps its own camera in `0x66C838` and goes on with it (both observed).

- The view was `1`. Its field of view is then at `0x96E984` and its matrix at `0x96E9E0`.
- The matrix is a pointer to 16 `float`s, four rows of four. The columns are right, up, forward and position; the last row is `0 0 0 1`. `y` is up, in metres.
- The field of view is a `double`, in degrees.

| Question | Answer |
| -------- | ------ |
| Kart held or driving | Both work. With a camera fixed in the world, the kart drove away under throttle and the picture stayed right, exhaust smoke included (observed) |
| Culling | It follows the replaced camera. From 120 m above, looking down, the terrain and the kart were all there (observed) |
| Sky | It doesn't reach below the horizon: from 120 m up, everything beyond the edge of the terrain was black (observed, test track). Keep such a camera low, or tilt it so that the edge isn't in the picture |
| How far it sees | The draw distance from the player's settings, the `float` at `0x66DE20`; `1000` in the check (see [rendering.md](rendering.md)) |
| Dash | The 2D dash at the bottom right follows the chosen view, not the camera: shown in the chase view, not in the cockpit view (observed) |
| Order in the frame | 177 and 176, then 672, 673, 674, then 66, which draws (observed) |

### Cockpit or chase view

`0x7c8a0` poses the kart for the view the player has chosen, not for the camera that is really used. In the cockpit view it shows a second set of models for the inside and hides the outside ones in the main picture (read).

| View (`0x408860`) | Own camera outside the kart shows |
| ----------------- | --------------------------------- |
| `0` cockpit | the whole kart and the driver, but **without head and helmet**. Dirt on the visor is drawn over the picture |
| `1` chase | the whole kart and the driver with helmet; no dirt |

All observed in screenshots. So write `1` to `0x408860` first and restore the player's value afterwards. The game saves this value to the profile when the track closes (see [camera.md](camera.md#view-choice)).

For the dirt, the check forced its opacity (engine call 174) to 0.6, to see it without driving through dirt.

On a server that forces the cockpit (`0x408864` is not `0`), the chase view can't be had. A camera outside then shows the driver without a head (inferred).

### Hiding the driver or the steering wheel

In the cockpit view, the game's own settings also act on an own camera (observed):

| Write | Effect |
| ----- | ------ |
| `0x66E07C` = `1` (`hide_driver`) | no driver; the steering wheel stays |
| `0x66E078` = `1` (`hide_swheel`) | no driver **and** no steering wheel |

In the chase view, hide the models themselves with engine call 93 `(model, 1)`:

| Model handle, offset in the kart slot | Hides |
| ------------------------------------- | ----- |
| `0x0A08` | the driver's body; the helmet stays in the air |
| `0x0A0C` | the helmet |

Each observed alone. The helmet's node named `helmet` is found (120) in the model at `0x0A0C` only, not in the one at `0x0A08`.

The game shows both again in every frame (`0x63c50`), so send 93 in every frame. Right after 672 worked (observed); after 66 it is too late for that frame (inferred).

### The sound listener

It doesn't follow a camera replaced in 177: it stayed at the game's own camera (observed). Replace these too, in every frame:

| Call | Arguments | The engine keeps them as `float`s at |
| ---- | --------- | ------------------------------------ |
| 672 | position, 3 `double`s | `0x625838` |
| 673 | forward vector, then up vector, 6 `double`s | `0x625850` |
| 674 | velocity, 3 `double`s. Give your camera's own, or zero for one that stands still: the engine uses it for the Doppler effect | `0x625844` |

With all three replaced, the engine held the new values; without, the game's own came back in the next frame (observed). In the [recorded mix](game-sound.md#record-the-mix), with a spawned kart idling and the listener put 3 m beside it, the sound moved between left and right as the listener turned, and its level followed the distance (observed).

## An own panel on the track

The panel came from an own `.mnu` file, opened with 262 `(panel, 0, 1)` while the kart was driving. The session went on, and the panel got its events. Opening it doesn't show the pointer: send 251 `(1)`. Closing the pause menu hides the pointer again (observed), so send it once more afterwards.

### Mouse

- Clicks reach the panel (event 9) while the kart drives on (observed).
- The mouse cannot steer: a control can be bound to the keyboard or a controller, not to the mouse.
- Moving it still turns the view if the player has free look with the mouse on; with free look off, the view stayed (observed). To stop that, freeze the mouse stick with 710 `(0)`: the view stays where it is. 710 `(1)` lets it go again, 711 `()` centres it (observed).

### Keys

An open panel takes no keys from the game. While it was open, the arrow keys steered and gave throttle, and V changed the view (observed). That also holds for a **modal** panel, `(panel, 1, 1)`: "modal" stops the events of the panels below, not the driving controls and not the fixed keys (observed for the arrows and V).

Escape is an event, and goes from the top panel down (observed):

| Own panel | Its answer to event 6 | What happens |
| --------- | --------------------- | ------------ |
| not modal | `0` | the pause menu opens as well (`0x66361C` = `1`) |
| not modal | `1` | only the own panel gets it |
| modal | `0` | the panels below get nothing |

### Text fields

While an edit box has the focus (`0x663610` = `1`), characters go into the box and fixed keys such as V do nothing (observed). But the engine then stops reading the keyboard state, and the driving controls keep using the last one:

- Up and Left were held when the box got the focus and let go while typing. Both controls stayed at full for the whole second, throttle `1` in the kart slot at `0x8630`. The values of the controls (`0x6F7AA0`) went to `0` when the focus ended (observed).
- A script gave the box the focus with 271 in the very frame in which its hotkey was pressed. From then on 703 reported the hotkey as "just pressed" in **every** frame, 100 of 100, until the focus ended (observed). A hotkey that toggles something would toggle in every frame.

So, for a chat box or a console on the track:

1. Give the focus one frame after the hotkey, not in the same frame. Then 703 reported the hotkey once only; 704 still said "held" until the focus ended (observed).
2. [Block the controls](#blocking-the-games-input) while the box has the focus. The frozen throttle and steering then went to `0`, and typing still worked (observed).
3. Ignore your own hotkeys as long as `0x663610` is not `0`.

The focus ends with Escape (event 17, value `2`), Enter (value `1`) or a click elsewhere (value `4`; all observed).

## Blocking the game's input

A forwarder that answers these calls itself keeps the player's input from the game, for as long as it likes:

| Call | Asks for | Answer |
| ---- | -------- | ------ |
| 703 `(key)`, 704 `(key)` | key just pressed, key held | return `0` |
| 724 `(control, out float)` | value of a control: driving, replay and system | write `0.0` |
| 705 `(out x, out y, out buttons)` | the mouse as a stick, 2 `float`s from `-1` to `1`, and 3 `int`s for the buttons; the last pointer may be `0` | write zeros |
| 712 `(out x, out y)` | mouse movement since the last frame, 2 `float`s | write zeros |

Return `0` from 724, 705 and 712 too. Observed: with a held throttle key, the throttle went to `0`; V and Escape did nothing. After the block, the key that was still held worked again at once.

With free look on, zeros in 705 turn the view straight ahead, and after the block it jumps back to where the mouse stick is (observed). Centre the stick with 711 at the end, or freeze it with 710 instead of answering 705.

- The block also stops events 6, 7 and 8 (Escape, Enter, Space) for **all** panels, the own one included: the game makes them from 703 and 724 (`0x11f460`). Read the keys for your panel yourself, by calling the original dispatcher.
- Clicks and typed characters still arrive. They don't pass through these calls.
- To block only a few controls, compare the handle in 724 with the tables at `0x66DBC0` (driving), `0x66DC40` (replay) and `0x66DC7C` (system). See [input.md](input.md#the-games-controls).
- To brake the kart instead of letting it roll, give the brake's handle `1.0`, or hold the kart with 483 (read).

Not covered by the block: head tracking (715 to 718), a joystick used for free look (693), Alt+F4 and other window messages, F7 with the debug switch `netcode`, which the engine asks for itself (`0x1aac80`), and force feedback (read).

## Freeing a panel in its own callback

The engine collects a panel's events and then sends them one by one. For each it reads the handle anew from the panel's place in the stack of open panels, but keeps the callback (`0x262100`). It frees fonts and pictures of an unloaded panel, but not the panel's struct (`0x268d70`, `0x269050`; read). All of these worked, and the game went on (observed):

| In the callback | On event | Result |
| --------------- | -------- | ------ |
| Free the own panel (263, 261) | 9 (click) | events 4 and 2 come during the call |
| the same | 5 or 19 (drawing) | the same |
| Close and open again | 9 | fine; the click doesn't come twice |
| Free, with an Escape in the same frame as the click | 9 | after event 2 came **event 6 with panel handle `0`**. The pause menu opened as well |
| the same, with another open panel above | 9 | after event 2 came **event 6 with the handle of the other panel**, which had already had its own |
| Go from the track to the pit | 9 | fine, see below |
| the same | 5 | fine. Event 5 came twice in that frame |
| Go from the pit to the track, by the start button's own event | 9 | fine |
| Free, then change the screen, and the other way round | 9 | both fine |

To go from the track to the pit alone, the check called the callback of the pause menu, `0x11fcd0(0, 7, 0, 0)`. To go back, it pressed the pit's start button: `0x111bc0(panel, 9, 0, "ID_START")` with the handle at `0x66E7B0`.

What follows:

- **After freeing a panel in its callback, ignore every further event in that callback** until the panel is loaded again, and return `0`. The handle alone doesn't tell: it can be `0` or that of another panel. So give each panel a callback of its own.
- **Don't unload the DLL that holds the callback in the callback, or in the same frame.** An event that waits in the queue would call code that is gone (inferred).
- **Nothing closes your panel on a screen change.** A topmost one stayed open and visible in the pit. One that isn't topmost got event 4 with value `1` and was covered by the pit's panel (observed). Close it yourself, or open it with `topmost`.

## Keys the game uses

### On every screen

Asked for with 703 and 704, not rebindable. The hotkeys with Ctrl take the left or the right one unless the table says otherwise.

| Key | Scan code | Does | Where |
| --- | --------- | ---- | ----- |
| Escape | 1 | event 6: back, pause menu | `0x11f460` |
| Ctrl+F | 33 | frame rate | `0x11eed0` |
| Ctrl+V | 47 | version text | `0x11eed0` |
| F10 | 68 | large screenshot | `0x11eed0` |
| F11 | 87 | screenshot | `0x11eed0` |
| F9 | 67 | next song, only if there is music | `0x11eed0` |
| F3 | 61 | the engine asks for it, but does nothing with it | `0x1aac80` |
| Ctrl+R; F5, F8 | 19; 63, 66 | only with `render_stats`; `physics` in `global.ini` `[debug]` | `0x11eed0` |
| F7 | 65 | only with `netcode` in `[debug]` | `0x1aac80` |

The rebindable system controls work everywhere too: Enter (28) is event 7, Space (57) event 8. F8 (66) resets the headset's zero position, I (23) opens the instant replay in a test session on the track.

F and V are asked for without Ctrl as well, but nothing happens then (observed). V is also the default key for the view.

### Per screen

These come on top of the list above.

| Screen | Keys | Where | Status |
| ------ | ---- | ----- | ------ |
| `mtrack` (alone on track) | the driving controls. Only with debug switches: **left** Ctrl with K, B, G, D | `0x121100`, `0x123cd0` | 703 and 704 observed without debug switches: only the list above |
| `mtrackm` (with others) | the driving controls; 1 to 0 (2–11) send chat texts, unless `0x66DE74` is not `0`; F5 (63) chat history; F2, F4 (60, 62) votes; T (20) opens the chat, a driving control | `0x125380`, `0x12c060` | read |
| Pause menu | Enter goes back to the pit | | observed |
| Pit | nothing more | | observed |
| Photo screen of the pit | C (46) switches the free camera on and off; W, A, S, D, Q, Z (17, 30, 31, 32, 16, 44) move it and are asked for only while it is on; Space hides and shows the panels | `0x32c30`, `0xb8e40` | observed |
| Kart selection (`bike_choose`) | C and the free camera's keys, as in the photo screen | `0x32c30` | C observed |
| Viewer | C, the free camera's keys and Space, as in the photo screen; R (19) loads the shown parts again | `0x32c30`, `0x118fc0` | C, R and Space observed |
| Main menu | nothing more | | observed |
| Settings | nothing more on the graphics page | | observed |
| Profiles | Ctrl+C (46) copies an id text | `0xe5a30` | asked for only while Ctrl is held (observed) |
| Replay | see below | `0xf7390` | observed |

The number keys, and F5, in `mtrackm` do nothing while a modal panel lies above the HUD: the game asks for them only if event 5 has the value `0` (read).

R in the viewer needs no Ctrl. On the other screens R does nothing without the debug switch.

**Replay.** Always asked for (observed):

- Tab (15), and with Ctrl
- the number pad: 0 to 9 and `/` (71–73, 75–77, 79–82, 181). `.` (83) only while a free camera is on
- Space hides and shows the panels
- the replay controls: A, D, W, S, Q, Z, the arrows, left Shift, Page Up and Down, Insert, Delete. The player can change these

And while right Alt (184) or right Shift (54) is held: 1 to 4, 0 (2–5, 11), numpad `-` and `+`. What the keys do is in [replays.md](replays.md#keys).

### Driving controls

By default they take nearly every other letter: A, B, C, D, H, J, L, M, N, O, P, Q, S, T, V, W, X, Z, comma, period, Space, left Ctrl, left Shift, left Alt, the arrows, Insert, Delete, Home, End, Page Up and Down. The list with scan codes is in [input.md](input.md#the-games-controls).

**The player can bind any other key too, so a script must check its hotkey against the bindings.** The control records lie at `0x9797C0`, 336 bytes each; 52 were in use. A control uses the key if:

| Offset | Must be |
| ------ | ------- |
| `0x00` | not `0` (in use) |
| `0x34` | `1` (keyboard) |
| `0x30` | number of bound keys, 1 or 2 |
| `0x6C`, `0x70` | one of them is the key's scan code |

The control's name is at `0x0C`, for a message to the player (records observed in the running game).

### Keys free for scripts

Not used by the game and not by a default binding, on track, in the pit and in the replay. Each was pressed there for 60 ms: the game made no engine call it doesn't make anyway, and no control moved (observed). On the other screens they are free as far as the code shows.

| Keys | Scan codes | Note |
| ---- | ---------- | ---- |
| E, Y, U, G, K | 18, 21, 22, 34, 37 | G and K: not with left Ctrl, because of the debug switches |
| `-`, `=`, `[`, `]`, `;`, `'`, `` ` ``, `\`, `/` | 12, 13, 26, 27, 39, 40, 41, 43, 53 | places on a US keyboard. Other layouts print other characters on them |
| the key right of the left Shift (`<` on many European keyboards) | 86 | missing on US keyboards |
| Backspace, Caps Lock | 14, 58 | |
| F1, F6 | 59, 64 | the best choice for menus |
| F3 | 61 | the engine asks for it and ignores it |
| F12 | 88 | Steam's own screenshot key by default |
| numpad `*`, numpad Enter, Num Lock, Scroll Lock, Pause | 55, 156, 69, 70, 197 | the locks also switch the keyboard's state |

Free with a restriction:

| Keys | Scan codes | Clash |
| ---- | ---------- | ----- |
| F | 33 | Ctrl+F |
| R | 19 | in the viewer; Ctrl+R with a debug switch |
| 1 to 0, F2, F4, F5 | 2–11, 60, 62, 63 | with others on track; 1 to 4 and 0 also in the replay with right Alt or Shift; F5 with the `physics` switch |
| F7, F9 | 65, 67 | `netcode` switch; music |
| number pad, Tab, right Alt, right Shift, right Ctrl | 71–83, 181, 15, 184, 54, 157 | in the replay; right Ctrl with F, V and C |

Leave the Windows and menu keys (219–221) alone: Windows takes them.

How to ask for a key: 703 for "just pressed" and 704 for "held", see [engine-calls.md](engine-calls.md#keyboard). While the window is in the background, the keyboard state stays as it was (see [input.md](input.md#keyboard)), and while a text field has the focus, "just pressed" can stick, see [Text fields](#text-fields).

Typed characters go to a focused text field whether the key is "free" or not.

## Runtime check

Runtime check (2026-12-22, `release14`; Steam's `kart.exe` with the [probe](../../crates/probe/src/lib.rs), test track, one kart, alone, 1280 × 720 window). Two sessions; the second repeated the checks of the first.

Method: the probe's `set` replaced arguments of engine calls. A small helper DLL, loaded into the running game, added a second forwarder (block, list of the keys asked for), the callback of the own panel, and a keyboard and mouse: it replaced the read functions of the game's two DirectInput devices, and sent mouse and character messages to the game's window. So the game's own code from the device on was in use, but no real device. The arrow keys were bound for this session only, in memory. The pictures were judged from screenshots.

| Check | Observed |
| ----- | -------- |
| 177 and 176 replaced, kart held | matrix at `0x96E9E0` changed, `0x66C838` and the listener not |
| 672, 673 and 674 replaced | the new values at `0x625838`, `0x625850` and `0x625844` |
| Six pictures of driver and kart, in both views | as in [Free camera](#free-camera) |
| Camera 120 m up | terrain and kart complete, black beyond the terrain |
| Fixed camera, kart let go with throttle | kart at 5.8 m/s, picture right |
| Panel open, arrow keys and V pressed | values `-1` and `1` in `0x6F7AA0`, view changed |
| Mouse moved by 100 counts, free look off | the mouse stick `0x663AFC` from 0 to 0.357, look yaw stayed 0 |
| The same with free look on | look yaw 53.6°. It was 0 while 705 was answered with zeros, and 53.6° again afterwards |
| Text field with held keys | see [Text fields](#text-fields) |
| Block on and off | see [Blocking the game's input](#blocking-the-games-input) |
| Twelve actions in the callback | see [Freeing a panel in its own callback](#freeing-a-panel-in-its-own-callback) |
| Keys asked for, in nine screens | see [Per screen](#per-screen) |
| 54 keys on track, 36 in the replay, 43 in the pit | as in the lists above |

A few engine calls (320, 322, 330, 332, 340, 342, 770, 827) came now and then while a key was pressed, but with other keys each time. So the keys don't cause them (inferred).

Not covered: with others on track; VR; other karts, tracks and resolutions; a real mouse and keyboard.

## Unknowns

- How a panel with the mouse feels while someone drives. A person has to try it.
- How natural a moved listener seems together with the picture. Only level and side were measured.
- What other players' karts look like through an own camera in the cockpit view, and whether the server's order of karts (see [camera.md](camera.md#the-driving-camera)) leaves distant ones too old for a camera far from the own kart. Delay and loss alone [cost little](connection-quality.md#how-the-pose-is-worked-out) (observed with two karts). The server does [follow a point](two-drivers.md#what-the-server-knows-about-the-watched-point) that a script sets (observed).
- The keys in `mtrackm` were read in the code, not tried.
- How a replaced 177 feels in a real headset. Both eyes [follow it](camera.md#vr), and the head no longer moves the picture (observed with a simulated headset).
