# Cameras

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis (IDA export, Hex-Rays), the camera files in the stock `.pkz` archives, and [runtime checks](#runtime-check). Facts seen in the running game are marked "observed", conclusions "inferred"; the rest was read in the code.

How the game picks and computes its cameras, and how a script can switch, move or replace them. How a camera reaches the engine (engine calls 176–179) is in [engine-calls.md](engine-calls.md#camera).

## What a script can do

All of this runs on the main thread; engine call 868 in a forwarder is a good moment (see [hook-points.md](hook-points.md)).

| Goal | How | State |
| ---- | --- | ----- |
| Switch between cockpit and chase camera while driving | Write `0` (cockpit) or `1` (chase) to the `int` at `0x408860`, or call `0x1c230()`, which toggles it like the player's key | observed |
| Change the cockpit field of view | Write the `float` at `0x66E040`. It works from the next frame | observed |
| Change the chase camera's field of view | Replace the value of engine call 176; the game uses a fixed 75 | 75 observed |
| Put the driving camera anywhere | Replace the matrix of 177 and the value of 176 in a forwarder. Set `0x408860` to `1` first, so the game renders the kart for an outside view | replacing 177 and 176 observed, see [engine-calls.md](engine-calls.md#runtime-check-overriding-the-camera); the advice is derived |
| Show an onboard or trackside camera while driving | Ask engine call 393 for it and use its matrix and field of view in 177 and 176, see [Any camera at any time](#any-camera-at-any-time) | 393's results observed; the combination is derived |
| Add own onboard cameras | Load an own `cameras.cfg` with engine call 394 | observed |
| Switch the replay camera | Return `1` from the plugin callback `SpectateCameras`, or write the `int` at `0x56939C` | writing observed; the callback's answer read only |
| Fly freely in a replay | Set `0x56939C` to the free roam number and write position, angles and field of view, see [Free roam](#replay-cameras) | observed |

There is no free camera while driving. The player has two views there, and no other.

## Conventions

- Matrices are 16 `float`s, row by row: the columns are right, up, forward and position, so the position is in elements 3, 7 and 11. `y` is up. Distances are metres.
- Angles are degrees. Positive yaw turns right, positive pitch looks down (observed).
- The field of view is the horizontal angle on a 4:3 screen. On a wider screen the engine widens it (`0x2ab8a0`): the picture shows `2·atan(tan(fov / 2) · aspect / 1.3333)`. At 16:9, `65` shows about 81° and `75` about 91°.

A camera that the game computes, `out` below, starts the same everywhere:

| Offset | Content |
| ------ | ------- |
| `+0x00` | camera matrix |
| `+0x40` | field of view, `float` |
| `+0x44` | velocity of what the camera is on, 3 `float`s; zero for trackside cameras |

## The driving camera

`0x1c300(slot + 0x85A4, look back, side look, out)` computes the camera once per frame. The callers are the frame functions of the screens `mtrack` (`0x121100`, alone on track) and `mtrackm` (`0x125380`, with other players). `look back` is an `int`, `side look` a `float` from -1 (left) to 1 (right). Besides the fields above, `out + 0x50` is `1` when the cockpit view is chosen, and `out + 0x54` is `1` when the cockpit camera was used.

Afterwards the caller sends 177 and 176 and keeps copies:

| Address | Content |
| ------- | ------- |
| `0x572364` / `0x5723E4` | view number in `mtrack` / `mtrackm` |
| `0x66C834` | handle of the kart the camera is on (slot offset `0x8594`) |
| `0x66C838` | camera matrix, 16 `float`s |
| `0x66C878` | camera velocity |
| `0x66C884` | look yaw. Game event 24 (`0x91b20`) reads it (inferred: to turn the driver's head) |

The sound listener (`0x7d3f0`) and engine call 837 (inferred: tells the server where this player is looking) take the game's own camera. A camera replaced in 177 does not change them.

### View choice

| Address | Type | Content |
| ------- | ---- | ------- |
| `0x408860` | `int` | `0` cockpit (from the driver's head), `1` chase. Loaded from `[view] curview` in `profile.ini` when the track opens (`0x1bcb0`), saved when it closes (`0x21050`) |
| `0x408864` | `int` | cockpit forced: `0` in `mtrack`, the race's setting `0x67BA34` in `mtrackm` |

While `0x408864` is not `0`, the game shows the cockpit whatever `0x408860` says, and `0x1c230` does nothing (both observed). Don't clear it on a server: it is a rule of the race.

`0x1c280(out int)` tells whether the cockpit is active.

### Controls

The values lie as `float`s at `0x6F7AA0 + 4 · number`. `0x371c0` refreshes them from the devices, so writing them has no effect (observed for look back and look right).

| Number | Address | Control | Default key |
| ------ | ------- | ------- | ----------- |
| 14 | `0x6F7AD8` | change view, above 0.5 | V |
| 15 | `0x6F7ADC` | look back, above 0.5 | left Ctrl |
| 16 | `0x6F7AE0` | look left | comma |
| 17 | `0x6F7AE4` | look right | period |

- Left and right both above 0.5 also look back.
- Side look is right minus left. Below 0.1 it is ignored; above, `((value − 0.1) / 0.9)²` of 60°, or of 150° with the setting `full_heading`.
- Look back turns the cockpit camera to 150°; the chase camera turns fully round.

### Where the driver looks

The look yaw is the side look plus the corner anticipation, limited to ±150°. The `float` at `0x408898` moves towards it at 600° per second, and the camera uses that.

Corner anticipation (`0x66E064`):

- `0`: off.
- `1`: looks at a point on the centre line ahead. Its distance is `max(min_distance, factor · speed ^ speed_factor)`, and the angle is scaled with `corner_anticipation_scale`.
- `2`: steering (slot offset `0x85FC`) times `steer_heading_scale`. Steering 0.5 with the default 20 turned the camera 10° right (observed).

With free look, another input replaces this. `free_look_input` picks it:

| Value | Input | Engine call |
| ----- | ----- | ----------- |
| `0` | mouse, up to 150° yaw and 20° pitch. A button resets it (711) | 705 |
| `1` | a head tracker, `0x663AA8` | 715 |
| `2` | a head tracker, `0x663A28`; angles only | 716 |
| `3` | two joystick axes, from `freelook_joystick_name`, `_center`, `_range` | — |
| `4` | a head tracker, `0x663AC0`; limited to ±134° yaw, -93° to 82° pitch, ±75° roll, movement × 0.4 | 717 |

The engine loads three tracker libraries (`0x2f8610`): FreeTrack (`FreeTrackClient64.dll`), TrackIR (`NPClient64.dll`) and `kinect.dll`. Which value belongs to which was not read.

### Cockpit camera

The base is the driver's head, a matrix at slot offset `0x98C8`. The camera follows its position and direction, but not its roll. Then come, in the driver's own frame:

| Part | Amount | Limit |
| ---- | ------ | ----- |
| Seat pitch | 15° · `pitch` setting; 7.5° down by default (observed) | — |
| Nod under acceleration and braking | `long` · `pitch_factor` · `pitchmul` | ±4.5° |
| Shift sideways | `lateral` · `lat_factor` · `shiftmul_lat` | ±0.09 m |
| Shift up and down | `vertical` · `vert_factor` · `shiftmul_vert` | ±0.09 m |
| Shift forward and back | `long` · `long_factor` · `shiftmul_long` | ±0.15 m |
| Lean | 3° · `lateral`, only with the `lean` setting | ±10° |
| Tilt with the kart | head roll · `tilt` | — |

`lateral`, `vertical` and `long` are the three `float`s at slot offset `0x9958`: the acceleration at the head in g (inferred). `long` read 0.24 at full throttle and -0.67 under full braking. Under braking the camera nodded about 1° down and moved about 3 cm forward, as the amounts above predict (observed).

There is no random shake. All movement comes from these three values and from the head itself, which shakes with the kart. To stop the added movement, write `0` to the four `…mul` settings below.

**Tucking.** While the driver tucks, slot offset `0x9908` is `1` and the `float` at `0x990C` runs up to `1`. It blends the camera to 25° down, 0.4 m forward and 0.1 m lower, with no look yaw. When not tucked, `0x990C` keeps falling below zero, so check `0x9908` first (all observed, except the look yaw).

**VR.** When the headset delivers a pose (engine call 718 returns `0`), its angles and position replace the look and the head movement. Tilt stays. See [VR](#vr).

The wind sound plays only with the cockpit camera.

### Chase camera

It looks along the kart's direction of travel or heading (vector at slot offset `0x994C`), without roll. It starts from the mean of the four wheels' ground contact points, turns by the look yaw, and moves 3.3 m back and 1.1 m up (observed). The field of view is always 75 (observed). It has no head movement and no smoothing of its own.

The contact points are 3 `float`s each at slot offsets `0x8700`, `0x87BC`, `0x8878`, `0x8934`; the wheel matrices lie 0x40 bytes before them.

### Settings

The player's settings, from `profile.ini` (`0x11b3c0`). The camera reads them every frame, so a write works at once (observed for `fov` and `corner_anticipation`, derived for the rest). Restore what you change: the game writes these values to the profile when it saves the settings (`0x10c3e0`).

| Address | Type | Key in `[view]` | Default |
| ------- | ---- | --------------- | ------- |
| `0x66E040` | `float` | `fov`; the menu allows 40–105 | 65 |
| `0x66E044` | `float` | `tilt`, in VR `tilt_vr` | 0.5, in VR 0 |
| `0x66E048` | `float` | `pitch`, in VR `pitch_vr` | 0.5, in VR 0 |
| `0x66E04C` | `float` | `shiftmul_lat` | 1 |
| `0x66E050` | `float` | `shiftmul_vert` | 1 |
| `0x66E054` | `float` | `shiftmul_long` | 1 |
| `0x66E058` | `float` | `pitchmul` | 1 |
| `0x66E05C` | `int` | `lean` | 0 |
| `0x66E060` | `int` | `full_heading` | 0 |
| `0x66E064` | `int` | `corner_anticipation` | 0 |
| `0x66E068` | `float` | `corner_anticipation_scale` | 0.5 |
| `0x66E06C` | `float` | `steer_heading_scale` | 20 |
| `0x66E070` | `int` | `free_look` | 0 |
| `0x66E074` | `int` | `free_look_input` | 0 |
| `0x66E078` | `int` | `hide_swheel` | 0 |
| `0x66E07C` | `int` | `hide_driver` | 0 |

For the chase camera, `[ext_view]` has its own `corner_anticipation` (`0x66E084`, default 0) and `free_look` (`0x66E088`, default 1).

The factors come from `misc/view.cfg` (`0x1bcb0`), read when the track opens. The file's `corner_anticipation/scale` is not read.

| Address | Key | In the code | In the shipped file |
| ------- | --- | ----------- | ------------------- |
| `0x408870` | `pitch_factor` | 1.5 | 1.5 |
| `0x408878` | `lat_factor` | 0.03 | 0.03 |
| `0x40887C` | `vert_factor` | 0.03 | 0.03 |
| `0x408880` | `long_factor` | 0.05 | 0.05 |
| `0x40889C` | `corner_anticipation/speed_factor` | 1 | 1 |
| `0x4088A0` | `corner_anticipation/factor` | 1.2 | 1.2 |
| `0x4088A4` | `corner_anticipation/min_distance` | 10 | 15 |

The limits in the table above are not in the file, but writable: `0x408874` (4.5°), `0x408884`, `0x408888` (0.09 m), `0x40888C` (0.15 m).

## Camera sets

Every kart has a camera set in the engine: its onboard cameras and its pose. The track's own cameras are one list for all sets.

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 392 | `0x168280` | `(.tsc path, centre line and track length …)` | Loads the track's cameras |
| 393 | `0x169770` | `(camera, set, out)` | Computes a camera. Returns `1` when it had to fall back |
| 394 | `0x167580` | `(out set, kart file, helmet file)` | Makes a set from two `cameras.cfg` files; either may be null. Returns `1` when all 50 are taken |
| 395 | `0x167db0` | `(set)` | Frees a set |
| 396 | `0x16afb0` | `(set, out count)` | Number of cameras, the track's included |
| 397 | `0x16b010` | `(set, index, out name)` | Name of a camera; index `0` is camera `1` |
| 398 | `0x167bf0` | `(set, attached, position, surface, kart matrix, second matrix, helmet matrix, velocity, track distance)` | Gives the set its pose. The matrices and vectors are pointers, the two last matrices may be null; `track distance` is a `double` |
| 399 | `0x1688c0` | `()` | Frees the track's cameras |
| 400, 401 | `0x16b160`, `0x16b3d0` | `(out handle, file)` | Loads a kart's or a helmet's file once, to share it |
| 402 | `0x16b5c0` | `(out set, kart handle, helmet handle)` | Makes a set from shared files |
| 403 | `0x16bb10` | `(handle)` | Frees a shared file |

The kart's set index is at slot offset `0x8588`. It is valid while the state at `0x0194` is `1` (inferred).

### Camera numbers

With `T` groups from the track, `K` kart cameras and `H` helmet cameras, engine call 393 takes:

| Camera | Shows |
| ------ | ----- |
| `0` | automatic: the first group whose `surface` fits where the kart is |
| `1` … `T` | a group of trackside cameras. Inside it, the game picks one by itself |
| `T + 1` … `T + K` | the kart's cameras |
| `T + K + 1` … `T + K + H` | the helmet's cameras |

`T` is the `int` at `0x60BF58`. On the test track with the default kart: `Trackside`, `Radiator`, `Sidepod 1`, `Sidepod 2`, `Nassau 1`, `Nassau 2`, `Nose`, `Helmet 1`, `Helmet 2` (observed).

- With set `-1`, or a set without a pose, 393 returns the first camera of the group, without panning or zooming (set `-1` observed).
- A number too high gives a camera at the origin with field of view 60, and `1` (observed).

### Any camera at any time

The game poses the local kart's set in every frame while driving, because the big screens along the track use it (`0x19e00`; the calls observed, their purpose inferred). So 393 works there at once, except for the helmet cameras: the game leaves out the helmet matrix.

For a helmet camera, pose the set yourself, right before 393 (observed):

1. Get the number of the driver model's `helmet` node: engine call 120 `(out node, model, "helmet")`, with the model from slot offset `0x0A0C`.
2. Get the node's matrix: engine call 124 `(model, node, out matrix)`.
3. Send 398 with `slot + 0x85BC` as the kart matrix, that matrix as the helmet matrix, and `slot + 0x8608` as the velocity.
4. Send 393.

The head matrix at slot offset `0x98C8` doesn't work as the helmet matrix: its axes differ, and the picture is turned round and rolled (observed).

Own cameras (observed): write a `cameras.cfg`, load it with 394 from any path, pose the new set with 398 every frame, ask 393 for camera `T + 1`, and free the set with 395. Don't pose the game's own set differently in the middle of a frame unless you need to: the big screens read it too.

### Memory

Sets lie at `0x60BF60`, 50 of 1,396 bytes (`0x574`) each:

| Offset | Content |
| ------ | ------- |
| `0x000` | in use |
| `0x004` | attached: has a pose |
| `0x008` | position |
| `0x014` | surface, `0` track, `1` pit lane |
| `0x018` | size of the kart, 3 `float`s |
| `0x024`, `0x064`, `0x0A4` | kart matrix, second matrix, helmet matrix |
| `0x0E4` | velocity |
| `0x0F0` | number of kart cameras |
| `0x0F4` | kart cameras, 10 of 60 bytes |
| `0x34C` | `ref_rot` of the helmet |
| `0x358` | number of helmet cameras |
| `0x35C` | helmet cameras, 10 of 52 bytes |
| `0x564` | centre of the kart, 3 `float`s |
| `0x570` | distance along the track |

| Offset in a camera | Kart camera | Helmet camera |
| ------------------ | ----------- | ------------- |
| `0x00` | name, 24 bytes | name, 24 bytes |
| `0x18` | part, `int` | position |
| `0x1C` | position | |
| `0x24` | | pitch, yaw |
| `0x28` | pitch, yaw | |
| `0x30` | | field of view |
| `0x34` | field of view | |
| `0x38` | gyro, `int` | |

### `cameras.cfg`

One lies in each kart's folder (`karts\<id>\`), one in each helmet's (`driver\helmets\<id>\`). At most ten cameras are read from each, `camera0` to `camera9`.

| Key | In | Meaning |
| --- | -- | ------- |
| `center/x`, `y`, `z` | kart | Point that trackside cameras aim at, from the kart's origin |
| `size/x`, `y`, `z` | kart | Size of the kart, for zoom and visibility |
| `ref_rot/x`, `y`, `z` | helmet | Rotation between the helmet node and the camera |
| `cameraN/name` | both | Name in the replay's list |
| `cameraN/part` | kart | `0` fixed to the kart, `1` to the second matrix of 398, which the game leaves out in every call seen |
| `cameraN/position` | both | Right, up, forward |
| `cameraN/rotation` | both | Pitch, yaw: `10, 90` looks right and 10° down (observed) |
| `cameraN/fov` | both | Field of view |
| `cameraN/gyro` | kart | `1` keeps the horizon level |

No stock file uses `part` or `gyro`.

### `.tsc`

The trackside cameras: `tracks\<id>\<id>.tsc`, or `tracks\<id>\<layout>\<layout>.tsc`. `numcamset` gives the number of groups; each `camsetN` has `name`, `surface` (`0` track, `1` pit lane), `numcameras` and the `cameraN`:

| Key | Meaning |
| --- | ------- |
| `type` | see below |
| `pos` | Position |
| `rot` | Type `0`: yaw at rest. Others: pitch and yaw |
| `fov` | Field of view |
| `pos2`, `center` | Second point and middle, for types `2` and `3` |
| `limit/enable`, `start`, `end` | Use the camera only while the kart is between these distances along the track, in metres. `start` may be larger than `end`; a negative value counts from the end of the lap |
| `autozoom/enable`, `reference`, `min`, `max` | Type `0` only: zooms so that the kart fills the share `reference` of the picture, between `min` and `max` degrees |

| Type | Camera |
| ---- | ------ |
| `0` | Stands still and pans with the kart |
| `1` | Stands still with a fixed direction |
| `2` | Slides on the line from `pos` to `pos2`, next to the kart, with a fixed direction |
| `3` | Slides on the arc round `center` from `pos` to `pos2`, looking outwards |

The stock tracks have 111 cameras of type `0`, 24 of type `1`, 3 of type `2` and 1 of type `3`.

Of the cameras in a group, the game takes the nearest one that qualifies, in every frame:

- With `limit`, the kart must be in the range. Without, it must be in front of the camera, at most 90° from its direction.
- For types `1` to `3`, a corner of the kart's box must be in the picture.
- If none qualifies, the group's first camera is shown, and 393 returns `1`.

In memory the groups lie at the pointer `0x60BF50`, 64 bytes each: name at `+0x04`, surface `+0x24`, number of cameras `+0x28`, pointer to cameras `+0x30`, last chosen camera `+0x38`. A camera has 116 bytes: type `+0x00`, `pos` `+0x24`, pitch `+0x30`, yaw `+0x34`, `fov` `+0x3C`, `pos2` `+0x40`, `center` `+0x4C`, `limit` `+0x58`, `+0x5C`, `+0x60`, `autozoom` `+0x64` to `+0x70`.

## Replay cameras

The `replay` screen (`0xf7390`) picks its camera with the `int` at `0x56939C`. `N` is the number from engine call 396 for the followed kart, kept at `0x5682CC`:

| `0x56939C` | Camera |
| ---------- | ------ |
| `0` | automatic, engine call 393 with camera `0` |
| `1` … `N` | that camera of the kart's set |
| `N + 1` | orbit round the kart |
| `N + 2` | free, attached to the kart |
| `N + 3` | free roam |
| `N + 4` | headset, only with VR |

Without a loaded kart, `N` is `0`, and the list is automatic, free roam, headset. A number too high is lowered to the last (observed). The screen starts with `0`. `0x5693A4` is the slot index of the followed kart, `-1` for none.

Writing `0x56939C` switches the camera in the next frame (observed for automatic, a group, a kart camera, both helmet cameras, orbit, free and free roam). The numbers below are `float`s and can be written too (observed for orbit and free roam). The mouse and keys start from what you wrote.

| | Orbit | Free | Free roam |
| - | ----- | ---- | --------- |
| Position | distance `0x5682B4`: 4.5, 1.5–5.5 | from the kart, `0x569358`, `0x56935C`, `0x569360`: 0, 0.5, -3; up to ±5, 0–5, ±5 | world, `0x5694C0`, `0x5694C4`, `0x5694C8` |
| Yaw | `0x5682D0` | `0x5682E0` | `0x568298` |
| Pitch | `0x5682D4`: 20, 5–40 | `0x5682E4`: ±40 | `0x56829C`: ±80 |
| Roll | `0x5682D8` | `0x5682E8` | `0x5682A0` |
| Field of view | `0x569364`: 60, 40–80 | `0x569390`: 60, 40–80 | `0x56936C`: 60, 3–80 |
| Speed step, `int` | `0x569388`: 4, 1–6 | `0x5682DC`: 4 | `0x5694E8`: 4, 1–6 |

- Free roam takes over the pose of the camera before it (observed), so it starts where the picture was. Write its position only after the switch, at the earliest in the next frame.
- Free roam stays within 10 m of the track's bounds, up to 100 m high and at least 0.1 m above the ground.
- Its mode is the `int` at `0x569368`: `0` keys, `1` mouse, `2` follows the kart.

### `SpectateCameras`

The game asks the plugins in every replay frame which camera to show (`0x164e80`, engine call 951; the call observed):

| Argument | Content |
| -------- | ------- |
| 1 | number of cameras: `N + 4`, the headset not counted; `2` without a kart (inferred) |
| 2 | their names, one after the other, each ending with a zero byte. The first is `Auto` (observed) |
| 3 | current camera, as in the table above |
| 4 | `int` to fill in |

A plugin that returns `1` after filling in argument 4 switches to that camera. The first plugin that returns `1` wins. This is the way without fixed addresses, and it works for replays only. `SpectateVehicles` (950) does the same for the followed kart.

### Keys

- Right Alt held: numpad `+` and `-` step through the cameras; numpad `1` automatic, `2` orbit, `3` free, `0` free roam, `4` to `9` cameras 1 to 6. The digits `1` to `4` add tens.
- Right Shift held: the same for karts.
- Numpad `.` changes between mouse and keys. Numpad `/` shows name tags.
- Moving the camera: the `RPLY_` controls, from A, D, W, S, Q, Z and the arrows by default.

## Menu cameras

| Screen | Function | Camera |
| ------ | -------- | ------ |
| Home and viewer | `0x115c60` | Orbit or free, computed by `0x33af0` from a struct at `0x569DE0`: mode `+0x00` (`0` orbit, `1` free), distance `+0x04`, angles `+0x08`, `+0x0C`, shift `+0x10`, `+0x14`, free angles `+0x18`, `+0x1C`, free position `+0x20`. Starts from `home_camera…` and `home_freecamera…` in the profile's `[ui]` |
| Pit | `0xb8300` | Orbit round the kart or the setup view; the automatic camera of set `0` (393) while `0x67AD0C` is not `0` |

## VR

Read only; there was no headset.

- Engine call 63 tells whether VR is on (`0x621B54`). 718 (`0x1ab180`) reads the headset through `Oculus.dll` or `OpenVR.dll`: three angles in radians (yaw, pitch, roll) and three distances. It returns `1` without VR.
- 65 sets the headset's zero position. 64 and 720 switch between the stereo view and a flat panel (inferred): stereo while driving and for the replay's headset camera, flat for its others.
- In the cockpit, the game sends the head's pose with engine call 80 (inferred: where the panel with the interface floats).
- A forwarder that replaces 177 replaces the camera with the head movement already in it. To keep the headset working, add its pose from 718 to your own camera.

## Runtime check

Runtime check (2026-12-22, `release14`; Steam's `kart.exe` with the [probe](../../crates/probe/src/lib.rs), on the test track, window minimized). One game, alone, about two minutes. The method: write a global or send an engine call, then compare the camera in `0x66C838`, the value of 176, the view at `0x96E980` or the result of 393 with the kart's pose.

| Check | Observed |
| ----- | -------- |
| `0x408860` from `0` to `1` | field of view 65 → 75; camera from the head to 3.30 m behind and 1.10 m above the mean contact point |
| `0x1c230` | back to `0`; with `0x408864` at `1` it did nothing, and the cockpit stayed although `0x408860` was `1` |
| `0x66E040` at 90 | cockpit sent 90, chase still 75 |
| `0x66E064` at `2`, steering 0.5 | `0x408898` and `0x66C884` at 10, camera 10° to the right |
| Tuck | `0x9908` at `1`, `0x990C` at `1`, camera 25° down and about 0.5 m further forward than before |
| Full throttle, then full brake | `0x9960` at 0.24, then -0.67; camera pitch and shift as in the table |
| 393 while driving | cameras `0`, `1`, `2`, `3`, `7` as in the files; helmet camera right with the `helmet` node's matrix, wrong without |
| Own `cameras.cfg` | set `1` made, name and field of view read, camera at 2 m up, 3 m back, looking right and 10° down; freed |
| Replay | list of 13 with `N = 9`; every camera switched by writing `0x56939C`; free roam and orbit went to the written pose |

While driving, 176, 177, 393 and 398 came once per frame each (about 1,500 frames). In the pit, 177, 393 and 398 came once per frame too (inferred from the totals of the same count).

Opening the replay from the track and going back starts the run again: `RunInit` and `RunStart` came, and the kart stood at the start.

Not covered: how any of it looks, because the window was minimized; other players; the pit and home cameras; the trackside types `1` to `3`; look back and side look.

## Unknowns

- What the picture looks like with a replaced camera in the cockpit view: which parts of the driver and kart are hidden, and what the visor does. A person has to look.
- Whether `SpectateCameras` really switches the camera when a plugin answers. The probe doesn't export it.
- Which head tracker belongs to `free_look_input` `1`, `2` and `4`.
- VR: everything beyond the code.
- Whether servers do anything with the camera position in engine call 837.
- How the panning camera (type `0`) smooths its aim. It uses points on the centre line (`0x169770`), not only the kart.
- Whether slot offset `0x994C` is the kart's heading or its direction of travel. They were the same in the check.
