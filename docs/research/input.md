# Input

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (Hex-Rays) of the unpacked executable and of the shipped `plugins\xinput64.dli` (SHA-256 `09dd1265b1ef1847bc5c09efe46591bc42cd42a146f3f213f64e3a1cc09caadc`), the game's own config files, and the [runtime checks](#runtime-checks) at the end. "Observed" marks what a runtime check confirmed.

How keys, mouse, wheels and gamepads become the driver's controls, how the game stores their bindings, and how force feedback gets back to the wheel. The `.dli` plugin interface itself is in [plugin-interface.md](plugin-interface.md#input-plugins-dli).

## What a script can do

| Goal | Way |
| ---- | --- |
| Drive the kart like a player | Load a `.dli` with a virtual controller, from any folder, with engine call 687, and bind the controls to it with 735. The kart drives through the game's normal input path, with no hook. Observed |
| Drive the kart directly | Change the arguments of engine calls 494–498 and the like on their way through the engine dispatcher, see [Driver controls](#driver-controls) |
| Know what the player does on the controls | Read the 32 values at `0x6F7AA0`, or call 724 with a handle from `0x66DBC0` |
| Add an own control that the player's devices can drive | 721 creates it, 732 and 733 let the player pick an input, 724 reads it. Observed |
| Press a key for the game | While the window is in the background, set the byte of the key in the raw keyboard buffer at `0x979528` to `0x80`, and later back to `0`. The game's own hotkeys and controls both see it (observed). In the foreground each input update overwrites the buffer before the game uses it (derived) |
| Rumble a gamepad | 743 and 744. The game never uses them, and the shipped `xinput64.dli` has no rumble, so it takes a `.dli` of your own. Observed |
| Add an effect to the wheel | Add to the force in engine call 730, see [Force feedback](#force-feedback) |
| Shift lights on the wheel | 754 |

Three traps:

- **Do not call 512 with index `0`, `1` or `2`: use `-1`.** Three fields of its struct are kept once per index and cleared by reading: the steering torque (`0x00`), the steering rate (`0x60`) and the last gear shift (`0xBC`). Index `0` feeds the client's tick, `1` the track screens with the force feedback, `2` `RunTelemetry`. Any other index clears nothing and gives `0` in these three (observed); the rest of the struct is the same. See [Force feedback](#force-feedback).
- **687 does not connect stored bindings.** A control that is already bound to a controller of the new `.dli`, for example from `controls.txt`, stays dead. See [Stored bindings](#stored-bindings).
- **735 needs a whole 184-byte struct**, 733 a table of 256 bytes, and 512 a buffer of 5,716 bytes. A shorter buffer corrupts the game's memory.

## Update order

The input update `0x2f90a0(elapsed ms)` runs first in every frame (see [hook-points.md](hook-points.md#main-loop)):

1. Keyboard, unless a text field has the focus (`0x663610`).
2. Mouse, then the mouse stick.
3. The interface's mouse: cursor, buttons, wheel.
4. DirectInput joysticks (`0x2f88c0`).
5. `.dli` plugins (`0x2f1b90`). When a scan here finds a new controller, every binding is looked up again (`0x2efe40`).
6. Head tracking: FreeTrack, Kinect, TrackIR.
7. Every control (`0x2efaa0` → `0x2ef3b0`), which also sends force feedback, rumble and lights.
8. Controller profiles for new `.dli` controllers (`0x2ed9d0`).
9. The idle timer `0x663618`: it grows while no device changes, else it goes to `0`.

Later in the frame, game event 24 (`0x91b20`) turns the control values into engine calls.

## Devices

### Keyboard

DirectInput 8, non-exclusive, foreground. `GetDeviceState` fills 256 bytes at `0x979528`; bit 7 set means down. The indices are DirectInput scan codes. The tables for engine calls 703 and 704 are made from this buffer; see [engine-calls.md](engine-calls.md#keyboard).

Controls read the raw buffer at `0x979528`, not those tables. While a text field has the focus, the engine updates neither (`0x2f90a0`):

- A control whose key is held when a text field takes the focus stays pressed until the field loses it, even if the player lets go (observed).
- 703 and 704 report no new keys while the player types, but they keep their last answers. If the focus is given in the same frame as a key press, 703 reports that key as just pressed in every frame until the focus ends. Given one frame later, 703 reports it once. 704 reports a held key as down until the focus ends (all observed).

What to do about it: [script-camera-and-panels.md](script-camera-and-panels.md#text-fields).

In the background, `GetDeviceState` fails and leaves the buffer as it is. Observed: a byte set there stayed for the 2.8 s until it was cleared.

Typed text goes another way: window messages fill a queue of up to 256 `uint16` at `0x978680` (count at `0x978668`), characters as they are, and End, Home, the arrows and Delete as `0x100` + virtual key (`0x2f1110`). Ctrl+V pastes the clipboard.

### Mouse

| What | Where | Meaning |
| ---- | ----- | ------- |
| Cursor of the interface | `0x978890`, `0x978894` | x and y from `0` to `1`, from window messages (`0x2f1330`) |
| Wheel | `0x978898`, `0x97889C` | detents collected since the last update; the last update's value |
| Buttons of the interface | `0x9788A0`–`0x9788A2` | left, right, middle |
| Movement | `0x663AEC`, `0x663AF0` | counts since the last update, from DirectInput (non-exclusive, foreground) |
| Mouse stick | `0x663AFC`, `0x663B00` | x and y from `-1` to `1` |

The mouse stick is a virtual stick: the movement adds up and is clamped to a range, then goes through deadzone, smoothing and linearity. The game uses it to look around (free look input `0`: x × 150°, y × 20°, in `0x1c300`), not to steer. No binding kind exists for the mouse.

Its settings are in `global.ini`, section `[core]`:

| Key | Default | Engine call | Effect |
| --- | ------- | ----------- | ------ |
| `mouse_sensitivity` | 80 | 706 | range = 100 + 900 × (1 − s ÷ 100) counts. Observed: 280 at 80, 1,000 at 0, 100 at 100 |
| `mouse_deadzone` | 0 | 707 | |
| `mouse_linearity` | 0 | 708 | exponent − 1 |
| `mouse_smooth` | 0 | 709 | rate per second; below `0.01` it is off |

### DirectInput joysticks

- Up to 16 game controllers, listed once at start (`0x2f17b0`). A wheel plugged in later is not found.
- Cooperative level exclusive and foreground, so they give nothing while the window is in the background, and force feedback stops.
- Their count is at `0x654B70`; each has a 1,920-byte record at `0x654B80`.

| Offset | Content |
| ------ | ------- |
| `0x08` | instance GUID (16 bytes) |
| `0x18` | instance name |
| `0x5C` | product name |
| `0x9C` | display name; a second device of the same name gets ` (2)` and so on |
| `0xDC` | name from the [controller profile](#controller-profiles), which 734 returns; empty without one |
| `0x120`, `0x170`, `0x1C0`, `0x210`, `0x260`, `0x2B0` | axis blocks X, Y, Z, Rx, Ry, Rz (80 bytes each) |
| `0x308`, `0x358` | the two slider blocks |
| `0x3A8` | number of axes |
| `0x3AC` | type of each axis (8 `int`): `0` X … `5` Rz, `6` and `7` the sliders. The axis number of a binding is an index into this table |
| `0x3CC` | the device has force feedback |
| `0x3D0` | `IDirectInputDevice8*` |
| `0x3D8` | the state, an 80-byte `DIJOYSTATE`: 8 axes by type, 4 POV hats at `0x3F8` (hundredths of a degree, low word `0xFFFF` if centered), 32 buttons at `0x408` (bit 7 if down) |
| `0x428` | the state when 732 last started to listen for an input |
| `0x478`, `0x4CC` | names of the hats and buttons from the controller profile, 20 bytes each; `0x4C8` has a flag for each hat |

An axis block:

| Offset | Content |
| ------ | ------- |
| `0x00` | present |
| `0x04` | number of the axis |
| `0x08` | pointer to the calibration in use: minimum, maximum, center (`int`) |
| `0x10` | its own minimum, maximum, center |
| `0x1C`, `0x20` | smallest and largest value seen while calibrating |
| `0x28` | the axis has a force feedback motor |
| `0x30` | its force feedback effect |
| `0x38` | its name from the controller profile (24 bytes) |

An axis is normalised from the center to each end separately: (value − center) ÷ (maximum − center) above it, ÷ (center − minimum) below it (`0x2f3af0`).

- **Reading fails while the window is in the background.** The engine then asks for the device again and keeps the last state (`0x2f88c0`), so a button that was down stays down. A device that has never been read has a state of zeros, in which every hat points up.
- The engine normalises all eight axis blocks, also those of axes that the device lacks. Each needs a pointer to a calibration: a made-up record without them crashed the game at `0x2f3af4` (observed).

`joysticks.cfg` in the game folder switches off inputs of a device, by its product name: a masked axis stays at the center, a masked hat centered, a masked button up. The shipped file masks two buttons of `Wireless Controller`.

### Calibration

Calibration is for DirectInput devices only. The settings dialog (`0xfe8c0`) uses the calls in this order:

| Step | Call | Effect |
| ---- | ---- | ------ |
| Dialog opens | 695 | the seen range starts at the current value |
| Every frame | 696 | widens the seen range by the current value |
| Show it | 693, 694 | raw value; seen minimum and maximum |
| OK | 689 | the seen range becomes the calibration, with the **current** position as the center |
| Settings closed and changed | 699, then 701 | keeps it, and writes `calib.txt` |
| Settings closed without calibrating | 698 | goes back to the stored calibration |

697 loads the stored calibration into the live copy when the controls page opens. So the player must hold the wheel straight and leave the pedals free while pressing OK (derived).

`calib.txt` in the profile folder: the number of devices, then for each `{`, GUID, name, number of axes, for each axis its type, center, minimum and maximum, `}`. 702 loads it and takes an entry only if GUID, name and axes match.

### Head tracking

| Call | Source | Loaded from |
| ---- | ------ | ----------- |
| 715 | FreeTrack | `FreeTrackClient64.dll`, folder from `HKCU\Software\Freetrack\FreetrackClient`, value `Path` |
| 716 | Kinect | `kinect.dll` (`KinectInit`, `KinectGetData`, `KinectDeinit`); rotation only |
| 717 | TrackIR | `NPClient64.dll`, folder from `HKCU\Software\NaturalPoint\NATURALPOINT\NPClient Location`, value `Path`; its two signature texts are checked |
| 718 | VR headset | the loaded VR library; returns `1` without one (observed) |

Each fills three `float` of rotation in radians and three of position. FreeTrack, Kinect and TrackIR are refreshed every frame, except while [`0x66361C`](#the-pause-flag-0x66361c) is set. 719 makes the current yaw and place of the VR headset the new center, but not its pitch and roll; the game calls it at start and for `SYST_VRRESET`.

`free_look_input` in `profile.ini`, section `[view]`, picks one: `0` mouse stick, `1` FreeTrack, `2` Kinect, `3` a joystick, `4` TrackIR. For `3`, `global.ini` names the device (`freelook_joystick_name`) and gives `freelook_joystick_center` and `freelook_joystick_range` (32767); its axes 0 and 1 become ±180°.

## Controls and bindings

A **control** here is one named input of the game, such as `CTRL_STEER`. There is room for 200, in 336-byte records at `0x9797C0`. A control's handle is its index + 1. The game's own 52 take the handles 1–52 (observed).

### Types

| Type | Value | Second input |
| ---- | ----- | ------------ |
| `1` | `0`…`1` | no |
| `2` | `-1`…`1` | for keys and buttons: input 2 minus input 1 |
| `3` | `1` for one update when the input passes `0.5` | no |
| `4` | `1` while the input is above `0.5` | no |

The other inputs of a type `2` control:

- An axis needs a range on both sides of its center, or the engine clears the binding when it looks it up.
- A hat takes one input, the direction for `-1`; the opposite direction gives `1` (observed).
- A slider or dial moves the control to one side only: to `-1`, or to `1` with "inverted" set (observed for a slider with the flag set: half way gave `0.5`). 733 refuses them, but its check looks at the kind of the binding before, so it can take one after 740 (derived).

### From the device to the value

`0x2ef3b0`, for each control in each update:

1. **Raw value** of the bound input. For an axis, the flag "inverted" says which direction counts. In type `2`, `1` leaves the value as it is and `0` negates it: the settings page asks for "left" first, so an axis that falls to the left is stored as `1`. In the other types, `0` uses the positive half and `1` the negative half.
2. **Deadzone**: `0` inside it, then (|v| − dz) ÷ (1 − dz). 725 returns this value.
3. **Smoothing**, types `1` and `2`: the value moves towards its target by at most rate × time. One rate is for moving away from `0` ("press"), one for moving back ("release").
4. The edge or threshold of types `3` and `4`.
5. **Linearity**: sign × |v|^(1 + linearity).
6. **Gain**: × 2^gain, then clamped. 724 returns this value.

Observed with a virtual axis at `-0.5`: deadzone `0.2` gave `-0.375`, linearity `1` then `-0.140625`, gain `1` then `-0.28125`. A key with press rate `0.5` took 2 s to reach `1`; with release rate `0.25` it fell by `0.1` in 0.4 s.

The settings page maps its sliders to these numbers (`0x101fb0`):

| Slider | Number |
| ------ | ------ |
| Deadzone 0–50 % | `0`…`0.5` |
| Linearity 0–100 % | `2`…`0` |
| Linearity 100–200 % | `0`…`-0.5` |
| Smoothing, press and release, 0–100 % | `10`…`3` per second |
| Gain | `-1`…`1`, shown as 2^gain |

### Control record

| Offset | Content |
| ------ | ------- |
| `0x00` | used |
| `0x04` | scratch control without a name (722) |
| `0x08` | group: `0` driving, `1` replay and system |
| `0x0C` | name (32 bytes) |
| `0x2C` | type, see above |
| `0x30` | number of bound inputs, `0`–`2` |
| `0x34` | device: `1` keyboard, `2` DirectInput, `3` `.dli` |
| `0x38` | device id: the GUID, or the id text of a `.dli` controller |
| `0x60` | index of the device, `-1` if it is not there |
| `0x64` | kind of input. DirectInput: `0` axis, `1` button, `2` hat. `.dli`: `0` axis, `1` slider, `2` button, `3` hat, `4` dial |
| `0x68` | inverted |
| `0x6C`, `0x70` | the inputs, counted from `0`. A key is its scan code. A hat is hat × 4 + direction (`0` up, `1` right, `2` down, `3` left) |
| `0x74` | reverses the force feedback |
| `0x78`, `0x7C`, `0x80` | smoothing on, press rate, release rate |
| `0x88`, `0x8C`, `0x90` | linearity, deadzone, gain |
| `0x94`–`0xA4` | force feedback: on, two axes, max force, deadzone, linearity |
| `0xA8` | force feedback state: `0` none, `1` stopped, `2` running |
| `0xB0`, `0xB4` | the force of the last 730 |
| `0xC0` | rumble on |
| `0xC4` | rumble pulses: 2 motors × 3 pulses of 16 bytes: active, duration, elapsed, strength |
| `0x138`–`0x140` | the three values of the last 754 |
| `0x144` | the bound input is analog |
| `0x148` | value after the deadzone |
| `0x14C` | final value |

### Binding struct

734 and 735 pass a binding as 184 bytes. Observed: 735 with this struct bound axes, a slider and a key.

| Offset | Content |
| ------ | ------- |
| `0x00` | type of the control (`int`) |
| `0x04` | analog |
| `0x08` | device, as at `0x34` above |
| `0x0C` | index of the device |
| `0x10` | display name of the device, `char[100]` (734 only) |
| `0x74` | kind of input |
| `0x78` | inverted |
| `0x7C` | number of inputs |
| `0x80`, `0x9C` | input 1 and 2, 28 bytes each: number (`int`), a byte with the key's character or a hat flag, then the input's name |

735 works out the number of inputs by itself. It binds by the device's index at that moment, but keeps the device's id, so the binding survives a new order of devices.

### Stored bindings

A binding names its device by id. The engine turns that into an index when the binding is loaded or set, and again for every control when a scan finds a new controller.

- **The scan inside 687 does not trigger this.** Observed: `CTRL_STEER` was bound by a file to a controller that did not exist yet. After 687 the controller was there, but the control's index stayed `-1` and its value `0`. When a later scan found a second controller, the index became `0` and the value reached 494.
- So after 687, bind with 735, or load the file again with 737. A `.dli` can also report `0` controllers during 687 and its controller from the next scan on, 2 s later (derived).
- Device not there: the binding stays, with index `-1`. Device there but without that input: the binding is cleared (`0x2efe00`).

A GUID in `controls.txt` has uppercase digits and no braces: `81CA5840-F8CA-11F1-8003-444553540000`.

A scan that finds a new `.dli` controller also connects the bindings of a joystick whose record appeared meanwhile (observed with a made-up one).

### Letting the player pick an input

1. 740 clears the binding, 732 with the handle remembers the state of all devices.
2. Call 733 with the handle and 256 bytes, once per frame. A byte that is not `0` makes it ignore that key. It returns `1` while nothing happened, `0` when bound, and `2` when a two-way control has its first input and waits for the second.
3. An axis counts once it moved by a quarter of its half range.

736 compares two controls: `0` means they share an input. The settings page uses this to take the input away from the other control (`0x100be0`).

### Engine calls

`handle` is a control's handle. `float` results go through pointers; `double` marks a floating-point argument, which the dispatcher takes as `double`. All return `0` for success unless noted.

| Id | Engine function | Arguments | Meaning |
| -- | --------------- | --------- | ------- |
| 687 | `0x2f2bf0` | `(folder)` | Loads every `.dli` of a folder and scans for controllers at once. Can be called again later with another folder (observed), but see [Stored bindings](#stored-bindings) |
| 688 | `0x2f8f40` | `(int)` | Sets `0x66361C`, see [below](#the-pause-flag-0x66361c) |
| 689, 694–699, 701, 702 | `0x2f4a30` … | | Calibration, see [Calibration](#calibration). 694 is `(joystick, axis, out int min, out int max)`, 701 and 702 take a path |
| 690 | `0x2f3d30` | `(joystick, out name)` | Display name of a DirectInput joystick |
| 691 | `0x2f3db0` | `(joystick, out int)` | Number of its axes |
| 692 | `0x2f3dd0` | `(joystick, axis, out name)` | `X`, `Y`, `Z`, `Rx`, `Ry`, `Rz`, `Slider1`, `Slider2` |
| 693 | `0x2f4dd0` | `(joystick, axis, out int)` | Raw value of an axis |
| 700 | `0x2f3cd0` | `(out int)` | Number of DirectInput joysticks |
| 703, 704 | `0x2f9630`, `0x2f9610` | `(key)` | Returns `1` if the key was pressed this frame; is down |
| 705 | `0x2f9710` | `(out float x, out float y, out int[3])` | Mouse stick and buttons |
| 706–709 | `0x2f97a0` … `0x2f9810` | `(int)`, then `(double)` | Mouse stick settings, see [Mouse](#mouse) |
| 710 | `0x2f9750` | `(int on)` | Freezes the mouse stick with `0` |
| 711 | `0x2f9820` | `()` | Centers the mouse stick |
| 712 | `0x2f9760` | `(out float x, out float y)` | Mouse movement |
| 713 | `0x2f9790` | `(out int)` | `1` while the cursor stands still |
| 714 | `0x2f9880` | `(out int)` | Milliseconds without any input |
| 715–718 | `0x2f9890` … | `(out float[3] rotation, out float[3] position)` | Head tracking, see [Head tracking](#head-tracking) |
| 719 | `0x1ab1d0` | `()` | Centers the VR headset: yaw and place, not pitch and roll (observed with a [simulated one](rendering.md#runtime-check-of-vr-2026-12-22-release14)) |
| 720 | `0x1ab1f0` | `(int)` | With `1`, 718 keeps returning the last head pose; sent on pause (`1`) and resume (`0`) |
| 721 | `0x2ee5e0` | `(out handle, name, type, group)` | Creates a control |
| 722 | `0x2ee6d0` | `(out handle)` | Creates a scratch control |
| 723 | `0x2ee690` | `(handle)` | Frees a control |
| 724, 725, 753 | `0x2efb40`, `0x2efb70`, `0x2f0fb0` | `(handle, out float)` | Final value; value after the deadzone; raw value |
| 726 | `0x2f0aa0` | `(handle, int two axes)` | Creates the force feedback effect |
| 727, 728, 729 | `0x2f0bc0`, `0x2f0b10`, `0x2f0b60` | `(handle)` | Releases it; starts it; stops it and sets the force to `0` |
| 730 | `0x2f0a20` | `(handle, float[2])` | Sets the force. Returns `1` and stores nothing if force feedback is off for the control |
| 731 | `0x2f0a60` | `(handle, int, out int)` | Whether the bound device supports force feedback |
| 732, 733 | `0x2ef0b0`, `0x2ef0e0` | `(handle)`, `(handle, byte[256])` | Listens for an input, see above |
| 734, 735 | `0x2eee30`, `0x2eef10` | `(handle, 184 bytes)` | Reads and sets the binding |
| 736 | `0x2efc70` | `(handle, handle)` | `0` if both use the same input |
| 737, 738 | `0x2f0560`, `0x2f0970` | `(path)` | Loads and saves all controls that have a name |
| 739 | `0x2ee790` | `(to, from)` | Copies binding, settings, type and group; the name stays (observed), unless the target is a scratch control |
| 740 | `0x2ee9a0` | `(handle)` | Clears the binding |
| 741, 742 | `0x2eea20`, `0x2ee9d0` | `(handle, enable, max force, deadzone, linearity)` | Sets (`int`, 3 `double`) and reads (4 pointers) the force feedback settings |
| 743 | `0x2f0c10` | `(handle, int)` | Rumble: `0` on, `1` off, `2` off and forget the pulses |
| 744 | `0x2f0ca0` | `(handle, double strength 0, duration 0, strength 1, duration 1)` | Starts a rumble pulse on each motor |
| 745, 746 | | `(handle, double)`, `(handle, out float)` | Sets and reads the linearity |
| 747, 748 | | same | Deadzone |
| 749, 750 | | same | Gain |
| 751, 752 | | `(handle, enable, press, release)` | Sets and reads the smoothing |
| 754 | `0x2f0f60` | `(handle, double now, first light, last light)` | Rev lights of the wheel, in revolutions per second |
| 755 | `0x2edbf0` | `(folder, double)` | Loads the [controller profiles](#controller-profiles); the number is what `maxforce = 1` stands for |
| 756, 757 | `0x2edec0`, `0x2eded0` | `(out int)`, `(index, out name)` | Profiles that fit a connected device |
| 758 | `0x2edf20` | `(index, handles, count, out int, out int[])` | Applies a profile to the controls it names |
| 759 | `0x2ee1f0` | `(index, handles, count, float[])` | `1` if the controls no longer match the profile |
| 760, 761 | `0x2ecbc0`, `0x2ee150` | `(name, int type)`, `(index, out float[])` | Registers a key of a profile's `custom` block (at most 10; type `1` is a `float`); reads a profile's values |

The ids 762–766 belong to files, not input. 763 (`out handle, folder, extension, out 264-byte entry`), 764 (`handle, out entry`) and 765 (`handle`) find the first, the next, and end a file search. It covers folders and `.pkz` archives; the extension `/` lists folders. 762 limits which archives count. 766 (`0x1bdef0`) takes a pointer to 16 bytes and an `int`: a key that the file loader `0x1bc200` compares with protected files. The game passes the player's id.

743 and 744 have no caller in the game module.

### The game's controls

Three tables list the controls with their default keys: `0x3CADB0`, `0x3CB2A0` and `0x3CB4E0`, 32 bytes per entry. `0x36c80` creates them. Keys are DirectInput scan codes, in decimal.

**Driving.** Handles at `0x66DBC0`, values at `0x6F7AA0`, 4 bytes each, refreshed by `0x371c0` from game event 24:

| Index | Name | Type | Default key | Use |
| ----- | ---- | ---- | ----------- | --- |
| 0 | `CTRL_STEER` | 2 | 203, 205 (left, right) | 494 |
| 1 | `CTRL_THROTTLE` | 1 | 200 (up) | 495 |
| 2 | `CTRL_BRAKE` | 1 | 208 (down) | 496 |
| 3 | `CTRL_FRONTBRAKES` | 1 | 56 (left Alt) | 497 |
| 4 | `CTRL_SHIFTUP` | 3 | 57 (Space) | 499 |
| 5 | `CTRL_SHIFTDOWN` | 3 | 42 (left Shift) | 500 |
| 6 | `CTRL_SHIFTUPPL` | 4 | 57 | 501, with gearbox preload |
| 7 | `CTRL_SHIFTDOWNPL` | 4 | 42 | 501, with gearbox preload |
| 8 | `CTRL_CLUTCH` | 1 | 46 (C) | 498 |
| 9 | `CTRL_BRAKEBIAS` | 2 | 209, 201 | 502 |
| 10 | `CTRL_BRAKEBIASDIRECT` | 1 | 209 | never read by `0x91b20` |
| 11 | `CTRL_RADIATORCOVER` | 2 | 211, 210 | 503 |
| 12 | `CTRL_RADIATORCOVERDIRECT` | 1 | 211 | never read by `0x91b20` |
| 13 | `CTRL_RADIATORARMCOVER` | 4 | 17 (W) | 510 |
| 14 | `CTRL_CHANGEVIEW` | 3 | 47 (V) | camera |
| 15 | `CTRL_LOOKBACK` | 4 | 29 (left Ctrl) | camera |
| 16, 17 | `CTRL_LOOKLEFT`, `CTRL_LOOKRIGHT` | 1 | 51, 52 | camera |
| 18 | `CTRL_VISORWIPE` | 3 | 45 (X) | 511, gesture 8 |
| 19 | `CTRL_RAISEARM` | 4 | 50 (M) | 511, gesture 3 |
| 20 | `CTRL_COMPLAIN` | 3 | 49 (N) | 511, gesture 4 |
| 21 | `CTRL_WINGESTURE` | 3 | 48 (B) | 511, gesture 5 |
| 22 | `CTRL_ANGRYGESTURE` | 3 | 36 (J) | 511, gesture 6 |
| 23 | `CTRL_THUMBSUP` | 3 | 35 (H) | 511, gesture 7 |
| 24 | `CTRL_CHAT` | 3 | 20 (T) | opens the chat (inferred) |
| 25 | `CTRL_CHANGEDASH` | 3 | 32 (D) | dash page (inferred) |
| 26 | `CTRL_LOWSPEED` | 2 | 38, 24 (L, O) | 505 |
| 27 | `CTRL_PUSH` | 4 | 25 (P) | 506 |
| 28 | `CTRL_STARTER` | 2 | 30, 31 (A stops, S starts) | 507 |
| 29 | `CTRL_TUCK` | 4 | 44 (Z) | 508 |
| 30 | `CTRL_AIRCHOKE` | 4 | 16 (Q) | 509 |
| 31 | `CTRL_WINGSLIDER` | 2 | 207, 199 | 504 |

By default only steering, throttle, both brakes and the clutch are smoothed. As full strokes per second: steering 3 and 3, throttle and brakes 7.9 and 9.3, clutch 6.5 and 9.65 (press and release, computed from the table).

**Replay.** Handles at `0x66DC40`, values at `0x6F7B20`. All have smoothing 3 and 3, deadzone `0.1` and linearity `1` (observed in a saved `controls.txt`). The game sets this deadzone and linearity after it has loaded the file, so changing them in the file has no effect:

`RPLY_LEFT` 30, `RPLY_RIGHT` 32, `RPLY_FORWARD` 17, `RPLY_BACKWARD` 31, `RPLY_UP` 16, `RPLY_DOWN` 44, `RPLY_ROTATELEFT` 203, `RPLY_ROTATERIGHT` 205, `RPLY_ROTATEUP` 200, `RPLY_ROTATEDOWN` 208 (type 1), `RPLY_ROLL` 42 (type 4), `RPLY_SPEEDUP` 201, `RPLY_SPEEDDOWN` 209 (type 3), `RPLY_FOVOPEN` 211, `RPLY_FOVCLOSE` 210 (type 1).

**System.** Handles at `0x66DC7C`, values at `0x6F7B60`, type 3, refreshed every frame by `0x37280`:

`SYST_ESCAPE` (no key), `SYST_ENTER` 28, `SYST_SPACE` 57, `SYST_INSTANTREPLAY` 23, `SYST_VRRESET` 66. The Escape key itself always works: `0x11f460` asks for it with 703.

### Fixed keys

These keys are asked for with 703 and 704 and cannot be changed. Ctrl+F, V, R and C take the left or the right Ctrl; Ctrl+K, B, G and D only the left one. Which keys each screen asks for, and which are free for a script: [script-camera-and-panels.md](script-camera-and-panels.md#keys-the-game-uses).

| Key | Effect | Where |
| --- | ------ | ----- |
| Escape | back; on track, opens and closes the pause menu | `0x11f460` |
| Ctrl+F | frame rate on and off | `0x11eed0` |
| Ctrl+V | the game's version on and off (engine call 21, text from `0x197db0`) | `0x11eed0` |
| Ctrl+R | render statistics, only with `render_stats` in `global.ini` `[debug]` | `0x11eed0` |
| F9 | next song, if there is music | `0x11eed0` |
| F10 | screenshot into `hrsshots` | `0x11eed0` |
| F11 | screenshot into `scrshots` | `0x11eed0` |
| F5, F8 | debug switches, only with `physics` in `[debug]` | `0x11eed0` |
| 1 … 0 | send the chat texts `autochat_01` … `autochat_10`, in multiplayer on track. Off while `0x66DE74` (`disable_driving_chat` in the profile) is not `0` | `0x125380` |
| F5 | shows and hides the chat history, in multiplayer on track | `0x125380` |
| F2, F4 | vote yes, vote no (engine call 863 with `2`, `1`) | `0x12c060` |
| Ctrl+C | copies an id text to the clipboard (inferred) | `0xe5a30` |
| F3 | nothing: the engine asks for it, but the function it calls is empty | `0x1aac80` |
| F7 | changes the network overlay, only with `netcode` in `global.ini` `[debug]` | `0x1aac80` |
| R | in the kart viewer: loads all parts of the shown kart and driver again (`0x116c60`) | `0x118fc0` |
| C; W, A, S, D, Q, Z | in the kart selection (`bike_choose`), the viewer and the pit's photo screen: C switches between orbit and free camera, the others move the free camera and are asked for only while it is on, see [camera.md](camera.md#menu-cameras) | `0x32c30` |
| number pad, Tab and others | in the replay screen, see [replays.md](replays.md#keys) | `0xf7390` |
| Ctrl+K, Ctrl+B | only while the [debug overlay](profile-and-config.md#globalini) shows, in a test session: **overwrites** `registration.bin` in the folder of the kart (K) or of its bodywork kit (B) with 16 new bytes, and writes a code for it to `kart.txt` or `bodywork.txt` | `0x121100` (`0x1206e0`, `0x120c00`) |
| Ctrl+G, Ctrl+D | save debug files, only with the debug switches `0x66D164` and `0x66C808` | `0x123cd0` |

### Files

**`controls.txt`** in the profile folder has one line per control:

`NAME <binding> deadzone linearity gain smooth press release ff maxforce ffdeadzone fflinearity`

| Binding | Input |
| ------- | ----- |
| `KEY k1 [k2]` | keys |
| `AXIS guid n inverted` | DirectInput axis |
| `BUTTON guid b1 [b2]` | DirectInput button |
| `POV guid n` | DirectInput hat |
| `C_AXIS id n inverted` | `.dli` axis |
| `C_SLIDER id n`, `C_DIAL id n`, `C_BUTTON id b1 [b2]`, `C_POV id n` | other `.dli` inputs |

The second number is there only for type 2. A control without a binding has a line with the numbers only. Loading that line changes nothing (observed), and the default keys are set before the file is loaded. So a control the player has cleared gets its default key back at the next start (derived). A device's id is read with `%36s`, so the id of a `.dli` controller must have at most 36 characters and no space.

**`profile.ini`**, section `[input]`:

| Key | Default | In memory | Meaning |
| --- | ------- | --------- | ------- |
| `controller_profile` | | `0x66DB34` | name of the profile, or `custom` |
| `gearbox_preload` | 0 | `0x66DB98` | hold the shift lever (501) instead of single shifts (499, 500) |
| `brakebias_direct` | 0 | `0x66DB9C` | the input sets the brake bias itself instead of moving it |
| `radiatorcover_direct` | 0 | `0x66DBA0` | the same for the radiator cover |
| `driver_tracking` | 0 | `0x66DBA4` | tuck by leaning forward, with VR or TrackIR |
| `wheelrotation_enable`, `wheelrotation_angle` | 0, 360 | `0x66DBA8`, `0x66DBAC` | the real wheel's rotation in degrees |
| `speedsensitivity`, `speedsensitivity_scale` | 0, 1.0 | `0x66DBB0`, `0x66DBB4` | less steering at speed |
| `steeringwheelleds`, `steeringwheelleds_range` | 0, 1200 | `0x66DBB8`, `0x66DBBC` | rev lights; how many RPM before the maximum they start |

Section `[aids]`, all on by default: `autoshift` (`0x66DE80`), `brakehelp` (`…84`), `tractionhelp` (`…88`), `bestline` (`…8C`), `shifthelp` (`…90`), `autoclutch` (`…94`), `autoidle` (`…98`), `autotyreschange` (`…9C`), `autobrake` (`…A0`).

**`core.ini`**, section `[input]`, all optional: `ffupdateperiod` (10 ms), `ledsupdateperiod` (30 ms), `ffspring` (0).

### Controller profiles

`controllers\*.cfg` holds ready-made bindings for known devices: ClubSport Wheel, Driving Force Pro, DualShock 4, G25, G27, G29, G920 and XInput. A profile is listed only if a device of that name is connected (derived, and observed: no profile was listed with no device).

| Key | Meaning |
| --- | ------- |
| `profile/name`, `profile/short_name` | name in the settings |
| `profile/type` | `joystick` for DirectInput (default) or `controller` for `.dli` |
| `controller/name`, `name2` … `name4` | device names it fits: the product name, or the type name in a `.dli`'s info |
| `controller/calibration/axisN/…` | `name`, `range/min`, `range/max`, `center`; used if there is no stored calibration |
| `input/name`, `input/axisN/internal_name`, `input/axisN/name`, `input/buttonN`, `input/povN/…`, `input/dialN` | display names |
| `controlN/name` | the control, such as `CTRL_STEER` |
| `controlN/input/type` | `axis`, `slider`, `button`, `pov` or `dial` |
| `controlN/input/num`, `num2`, `sign`, `direction` | the input, counted from `1`; joystick axes use `name` instead. For a hat, `direction` (`N`, `E`, `S`, `W`) replaces `num`, so it is always hat 1 (derived) |
| `controlN/linearity`, `deadzone`, `gain`, `smooth/…`, `forcefeedback/…` | settings of the control |
| `custom/…` | `wheelrotation_enable`, `wheelrotation_angle`, `speedsensitivity`, `speedsensitivity_scale` |

At most 10 profiles with a connected device, 3 files of type `controller`, and 20 controls per file.

## Driver controls

`0x91b20` (game event 24, once per frame while driving) refreshes the 32 values and sends them on. The engine writes each into the vehicle object (`kart` below; `0x24DC0` and similar are what the physics makes of it, see [engine-calls.md](engine-calls.md)). All ids take the vehicle's handle first.

| Id | Value | Field in `kart` |
| -- | ----- | --------------- |
| 494 | steering, `double` −1…1, see [Steering](#steering) | |
| 495, 496, 497, 498 | throttle, brake, front brake, clutch, `double` 0…1 | |
| 499, 500 | shift up, shift down; no value | `0x24D60` |
| 501 | shift lever held: `1` up, `-1` down, `0` free; always `0` without gearbox preload | `0x24D64` |
| 502 | brake bias, `double`, clamped to 0…1; sent only if the setup allows it (`2` at `0x790` of the 490 buffer) | `0x23A0C` |
| 503 | radiator cover, `double`, clamped to the kart's range | `0x23D7C` |
| 504 | wing slider, `double`; only for karts that have one (`0x24A1C`) | `0x24A28` |
| 505 | low speed manoeuvre, `(int on, double direction)`; only while the throttle is at most `0.5` | `0x24D88`, `0x24D8C` |
| 506 | push the kart, `int` | `0x24D94` |
| 507 | starter: `1` start, `-1` stop the engine, `0` | `0x24D9C` |
| 508 | tuck, `int`; always `0` while `0x67BA48` is set | `0x24DA0` |
| 509 | air choke, `int` | `0x24DA8` |
| 510 | arm over the radiator, `int` | `0x24DB0` |
| 511 | `(int part, int action, double amount)`, see [Gestures](#gestures) | `0x24AD8`… |
| 516 | automatic gearbox | `0x37B2C` |
| 517 | brake help | `0x37B30` |
| 518 | traction help | `0x37B44` |
| 519 | no caller seen | `0x37B48` |
| 520 | automatic clutch | `0x37AFC` |
| 521 | shift help; always `1` with the automatic gearbox | `0x37B08` |
| 522 | automatic idle | `0x37AEC` |
| 523 | automatic tyre change | `0x37B4C` |

- `0x67BA38` is the server's rule `no_aids`: while it is set, 516, 517, 518 and 521 are not sent (observed), so these four keep their last value.
- `0x67BA48` is the server's rule `no_tucking`: while it is set, 508 is `0` although the key is held (observed).
- 520 and 522 are forced to `1` in the first state after a race session starts, session state `256` (see [plugin-data.md](plugin-data.md)): in sessions `4`–`7` of event type `2`, and in session `2` of event type `4`.
- 502 and 503 without the direct setting move by `0.2` per second while the input is held.
- `autobrake` holds the kart on a slope before the start, in the same sessions, in the states `256` and `32`: when the kart is slower than 0.5 m/s with the throttle below `0.1`, and all four wheels touch the ground, the brake is at least |slope angle|^0.1.
- The aids are sent every frame, so a script that wants to change one must change the argument, or the global under `0x66DE80`.
- While the pause menu is open, `0x91b20` does not run and none of these calls come (observed).

### Steering

The value of 494 is `CTRL_STEER` times two optional factors:

- **Speed sensitivity.** `1` below 4 m/s, then falling in a line to `0.4` at 4 + 28 × (2 − scale) m/s. Observed: an input of `0.3` arrived as `0.2918` at 5.3 m/s.
- **Wheel rotation.** × `wheelrotation_angle` ÷ the rotation of the kart's own wheel, so that both turn by the same angle. The kart's rotation is the `float` at `0xA0` of the struct that 491 fills: twice the steering angle at full lock. Observed for the kart `c_kf1`: 180°, and an input of `0.2` arrived as `0.4` with an angle of 360.

There is no other steering aid in the game module. The engine limits the steering while tucked ([Tucking](engine-calls.md#tucking)).

### Gestures

511 runs two small state machines in the vehicle object (`0x1e0c10`):

| Part | Action | Fields |
| ---- | ------ | ------ |
| `0` arm | `0` none, `3` raise the arm, `4` complain, `5` win, `6` angry, `7` thumbs up, `8` wipe the visor | action `0x24AD8`, phase `0x24AE0` |
| `2` head | `0` ahead, `1` left, `2` right; the amount goes from `0.1` to `1` | action `0x24AE8`, amount `0x24AEC`, phase `0x24AF0` |

- An arm gesture starts only when none is running and the driver is not tucked. Only `3` lasts as long as it is sent; the others play once.
- The field `0x24AD8` holds more than these: the engine itself sets `1` and `2` for the hand that shifts up and down, `9` for the front brake and `10` for covering the airbox (`0x1d5a80`; for the last, see [engine-and-drivetrain.md](engine-and-drivetrain.md#hand-over-the-air-box)). While one of them runs, no gesture starts.
- Tucking, and the gestures `5`, `6` and `8`, keep the head from turning.
- The amount comes from the look angle of the camera (`0x66C884`, degrees): half at 60°, full at 150°.
- Put into the game's own 511 by a script, all six started (`0x24AD8` showed the action), and `3` ended with it. For a spawned kart, to which the game sends nothing, one call of 511 is enough: `3` stayed for the 6 s it was watched, the others ended by themselves after 1 to 2.5 s (observed, 2026-12-23).
- Observed: while a key bound to `CTRL_RAISEARM` was held, `0x24AD8` was `3`; after it was let go, it went back to `0`.

## Force feedback

### From the tyres to the force

1. In every 2 ms physics step, the engine works out the torque of the steered wheels about the steering axis, and adds it to three sums in the vehicle object (`0x1d90c0`): the sums at `0x24F60`, `0x24F64`, `0x24F68`, the number of steps at `0x24F6C`, `0x24F70`, `0x24F74`.
2. Engine call 512 with index `0`, `1` or `2` returns one mean, at `0x00` of its struct, and clears that sum (`0x1de3e0`). Observed: the count of index `0` went from 3 to 0 and the other two stayed; with index `7`, none changed and the torque was `0`. The steering rate at `0x60` works the same way: the mean, over the same steps, of the change of the value of 494 per second (`0x1d42f0`).
3. `0x28ef0` calls 512 for the kart slots and stores the whole struct at slot `0x85A4`: once per frame from the track screens with index `1`, and from the client's tick (`0x93290`) with index `0`. See [Kart slot](#kart-slot).
4. The track screens (`0x121100`, `0x125380`) send 730 with −torque × `ff_scale`. `ff_scale` comes from `[cockpit]` in the kart's `.ini` (default 1; of the shipped karts only `c_mini60` has another, 2). Observed: torque `-23.02` at the slot, force `23.02` in the control.

The game itself calls the value the steering torque, in a debug text of `0x121100`. It is in Nm, by PiBoSo's public plugin example (see [shipped-plugins.md](shipped-plugins.md#what-they-settle)). While the game is paused (835 returns `1`), no force is sent.

### From the force to the wheel

`0x2ef3b0` sends the force every `ffupdateperiod`:

1. Mean of the force since the last send.
2. Fades out near the center: if the control's value is inside the force feedback deadzone, × (1 − cos(π × |v| ÷ dz)) ÷ 2.
3. ÷ max force, clamped to −1…1.
4. sign × |f|^(1 + linearity).
5. Reversed if the field at `0x74` is set.
6. Sent as a DirectInput constant force, magnitude × 10,000.

The game uses this one constant-force effect with infinite length and one axis; there are no springs, dampers or vibration effects. While the effect exists, the wheel's own centering spring is off, unless `ffspring` is `1`.

It works only when `CTRL_STEER` is bound to an axis of a DirectInput device with a motor. A `.dli` controller cannot get it. To read the torque, a script needs no wheel: it is at slot `0x85A4`. The force at `0xB0` of the control is there only while force feedback is on for the control (`0x94`, off by default). Observed: `0` by default, and minus the torque after 741 had switched it on.

| Setting | Number |
| ------- | ------ |
| Strength 25–150 % | max force = 30 ÷ strength, so 30 at 100 % and 20 at 150 % |
| Reverse | negative max force |
| Deadzone 0–20 % | `0`…`0.2` |
| Linearity 0–100 % | `-0.4`…`0` |
| `maxforce = 1` in a controller profile | × 30, so 100 % |

To add an effect, change the first `float` behind the pointer of 730, or add an own force there. The force is not smoothed further, only averaged over 10 ms.

### What a wheel would get

Recorded in the running game with the call that sends the force (`0x2f3c90`) replaced in memory by a recorder, so without a wheel or driver. `c_kf1`, strength 100 %, deadzone and linearity 0. The force is the one of 730; "sent" is what would go to the motor, −1 to 1:

| Situation | Force | Sent |
| --------- | ----- | ---- |
| Straight at up to 16 m/s on flat asphalt, grass, sand, kerb surface | at most 3.4, mostly below 1 | at most 0.08 |
| Laps of the test track at 11 m/s | RMS 13, at most 27; changes by 0.8 from one send to the next (RMS) | at most 0.90 |
| Corner at 1.5 m/s, steering 0.3 | 29.6, nearly constant | 0.99 |
| Corner at 1 m/s, steering 0.6 | 37 on average, at most 61 | at the limit 89 % of the time |
| Wall head-on at 12.6 m/s | at most 3.1, over after 25 ms | 0.11 |
| Wall at an angle at 12.3 m/s | from 0 to 19 within one interval, 22 at most, still 7.6 after 70 ms | 0.82 |
| Standing kart hit straight from behind, 9.7 m/s | at most 4 | 0.12 |
| The same, 0.7 m to one side, twice per side | a push of about 0.1 s up to 75–79, the other way round on the other side | at the limit for about 0.07 s |
| The same in a new game, eight hits | very different: at most 8 at +0.7 m (three times), 58–65 at −0.7 m (three times, twice first one way and then the other), 39 at +0.5 m, 16 at −0.5 m | not recorded |

- **A hit from another kart has no fixed strength.** The same offset gave 8 in one game and 78 in another, so set an effect of your own by the contact, not by this force.
- **Surfaces make no shaking.** On the flat surfaces of the test track grass, sand and kerb differ little from asphalt. Real kerbs also have a shape; that was not tried.
- Tight slow corners reach the limit at 100 % already, so a script's own effect is not felt there. Lower the strength or scale the force in 730 to leave room.
- The force was sent every 12 ms (middle value) with `ffupdateperiod` 10: once per frame at most, as soon as the period is over.

The settings, in the corner with force 29.6: 100 % sent 0.99, 150 % exactly 1 (cut off), reversed −0.99, linearity −0.4 (0 %) 0.99, because it raises only small forces. Deadzone 0.2 with the control near its center left 0.03.

A second check read the force itself (`0xB0` of the control) in every frame of a new game, without the recorder. It gave 29.5 in the first corner, 35–40 in the second, at most 3.3 on the straight, 0.4 at the wall head-on and 25 at an angle.

### The direction

**The force of 730 points to the left if it is positive**, while the control turns to the right with positive numbers. Observed: in a corner to the right at 6 m/s with the control at `0.2` it was `22`, against the steering, and in the same corner to the left `-22`. Which way a motor then turns is up to the wheel and the setting "Reverse".

### Life of the effect

| When | Calls |
| ---- | ----- |
| A track screen opens (`0x1243d0`, `0x12c880`) | 726, 728 |
| Every frame | 730 |
| Pause menu opens, in a session without other players (`0x11fcd0`), or the instant replay (`0x123cd0`) | 729 |
| Pause menu closes | 728 |
| The track screen closes | 727, and 754 with `0` |

729 and 727 send a `0` before they stop the effect (observed). A pause by other means, such as a script that holds the simulation, only stops the calls of 730, and the engine keeps up the last force until somebody sends a `0` (derived).

### Rumble

Each motor of a control has three pulse slots. Once rumble is on (743 with `0`), the engine takes the strongest running pulse of each motor, averages it, and calls the plugin's `SetControllerRumble` 30 times per second. A pulse of duration `0` runs until another call replaces it, or 744 sends strength `0` with duration `0`. Only `.dli` controllers get rumble.

### Rev lights

754 stores three speeds in revolutions per second. The engine sends them every `ledsupdateperiod` to the DirectInput device with an `Escape` command: `{ size 20, version 1, now, first light, last light }` (`0x2f7c80`). The game sends the engine speed, the maximum minus `steeringwheelleds_range`, and the maximum. That is the format of Logitech's wheels (inferred).

## The pause flag `0x66361C`

Engine call 688 sets it: `1` when the pause menu of a session without other players opens, `0` when it closes (`0x11fcd0`). While it is set, the mouse stick and the head tracking keep their last values, so the view does not move behind the menu. In multiplayer, `0x124b00` freezes only the mouse stick and the VR pose, with 710 and 720, and the force feedback goes on.

Observed: a simulated Escape on track set it to `1`, and stopped 494–511, 516–523 and 730, while 512 went on. 688, 729, 720 and 834 came once each, and the plugins got `RunStop`. A second Escape cleared it and brought `RunStart`. So a script can read `0x66361C` to know that the session is paused.

## Kart slot

For a kart that is simulated on this computer, the bytes from `0x85A4` of its slot (see [game-state.md](game-state.md)) are a copy of the 512 struct, refreshed by `0x28ef0` in every frame of the track screens and in the client's tick. For the other players' karts, `0x28ef0` fills these fields from network data instead (`0x27910`). A field of the 512 struct at offset `n` is at `0x85A4 + n` in the slot:

| Slot | 512 struct | Content |
| ---- | ---------- | ------- |
| `0x85A4` | `0x00` | steering torque in Nm |
| `0x85B8` | `0x14` | the struct is filled |
| `0x85BC` | `0x18` | pose matrix |
| `0x85FC` | `0x58` | steering, −1…1 |
| `0x8600` | `0x5C` | steering in degrees of the kart's wheel (observed: `18` at `0.2`) |
| `0x8604` | `0x60` | steering rate, see [above](#from-the-tyres-to-the-force) |
| `0x8614` | `0x70` | speed in m/s |
| `0x8630`, `0x8634` | `0x8C`, `0x90` | throttle, brake, after the aids |
| `0x8648` | `0xA4` | engine speed in revolutions per second |
| `0x865C` | `0xB8` | gear |
| `0x8660` | `0xBC` | a shift since the last frame: `1` up, `2` down, `3` failed, else `0` |
| `0x8698` | `0xF4` | first of the four wheels |

So a script can read all of this from the slot, without calling 512. All fields of the struct: [vehicle.md](vehicle.md#fields).

## Runtime checks

Runtime check (2026-12-22, `release14`), with the probe on the test track, kart `c_kf1`, window minimized, no DirectInput device connected. A small test `.dli` was loaded from another folder with 687. It showed one controller with two axes, a slider, four buttons, a hat and a dial, took its state from a file, and logged every call.

Observed, besides what is marked above:

- 687 raised the plugin count to 2 and the controller count to 1. The plugin got `Startup`, `Update`, `GetNumControllers`, `GetControllerInfo`, then `GetControllerData` with its id, in that order. It got `Shutdown` when the game closed.
- The engine's copy of the data held all fields at the offsets in [plugin-interface.md](plugin-interface.md#input-plugins-dli), including the hat and the dial.
- With `CTRL_STEER` and `CTRL_THROTTLE` bound to the virtual controller, axis `200` of `1000` and slider `100` of `200` gave `0.2` and `0.5` at `0x6F7AA0`, then in 494 and 495, and the kart drove off.
- 733 returned `1` until the second axis moved to `-0.9`, then `0`, and had bound axis `1` with "inverted" set.
- 736 gave `1` for two different bindings, and `0` after one was copied to the other.
- 744 with strengths `0.6` and `0.3` for 1.5 s and 0.5 s reached `SetControllerRumble` as `(id, 0.6, 0.3)`; the second number dropped to `0` first. A pulse of duration `0` ran until 743 with `1`.
- When the plugin reported no controller, the record's "present" field went to `0`, but the engine still asked for its data and the binding still worked. Two controllers of one plugin got two records.

A second, independent check with another test `.dli` (a new game, same setup) repeated the bindings, the pause and the rumble pulses, and added:

- Setting the "last shift" of the vehicle (`0x242FC`, one `int` per index) to `1` and `2` for the indices `0` and `1`: 512 with index `7` left both, with index `1` it cleared only the second.
- With `0x67BA38` set, one second of engine calls had 520, 522 and 523, but no 516, 517, 518 and 521.
- With the tuck key held, 508 went from `1` to `0` when `0x67BA48` was set, while `CTRL_TUCK` stayed `1`.
- After 741 with max force `30`, the torque was `-18.93` and the force in the control `18.93`.
- The bindings of [Stored bindings](#stored-bindings), and a slider and a hat on `CTRL_STEER`.

### Runtime check of wheels and pads (2026-12-23, `release14`)

With the hook's functions for controllers, kart `c_kf1`, on the test track. A test `.dli` showed a pad, and added a made-up record behind the last DirectInput joystick, with an `IDirectInputDevice8` of its own that takes its state from a file and logs what an effect gets. So no wheel, no driver, and no force to a real device. One real device was connected, a DualShock 4 as a DirectInput joystick without a motor; it was only read. For the checks with the window in the background and for the last ones in the foreground, a stand-in answered `GetForegroundWindow` within the game's process, as other programs were in use.

- Axes, sliders, buttons, hats and dials of both kinds came out at the places above, and the engine's own `CTRL_STEER` had the same value.
- The bindings of the player gave the right inputs: two-way axes, sliders, buttons, hats and keys.
- A pad that went away and came back kept its id.
- A force added in 730 reached the motor divided by the max force: 5 of 30 gave `0.167`.
- With linearity `-0.4` a force of 9.45 of 30 reached the motor as `0.50`, as |f|^(1 + linearity) says. The linearity is at `0xA4` of the control, as a `float`.
- With the window in the background the game went on sending its own force, which a real device refuses (derived).
- Pause menu: `0`, stop. Back to the pit: `0`, stop, release. After a script had crashed, the next send, 13 ms later, was the game's own force again.

Not covered: everything that needs a real device. That is the force on a wheel, calibration, the rev lights, a mouse and head tracking. The force was recorded [later](#what-a-wheel-would-get), VR checked with a [simulated headset](rendering.md#runtime-check-of-vr-2026-12-22-release14).

## Unknowns

- How the force feedback and the settings above feel on a wheel (the numbers are [above](#what-a-wheel-would-get)), the force on kerbs with a real shape, and whether the rev lights work on other wheels than Logitech's. Only a person with the hardware can tell.
- The value of a pulse when several run on one motor was read, but only one was tried.
- How the gestures look: only a person can watch them.
