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
| Put the driving camera anywhere | Replace the matrix of 177 and the value of 176 in a forwarder. Set `0x408860` to `1` first: in the cockpit view the driver has no head and helmet, and the visor's dirt lies over the picture. See [script-camera-and-panels.md](script-camera-and-panels.md#cockpit-or-chase-view) | observed |
| Show an onboard or trackside camera while driving | Ask engine call 393 for it and use its matrix and field of view in 177 and 176, see [Any camera at any time](#any-camera-at-any-time) | 393's results observed; the combination is derived |
| Add own onboard cameras | Load an own `cameras.cfg` with engine call 394 | observed |
| Switch the replay camera | Return `1` from the plugin callback `SpectateCameras`, or write the `int` at `0x56939C` | observed, both |
| Fly freely in a replay | Set `0x56939C` to the free roam number and write position, angles and field of view, see [Free roam](#replay-cameras) | observed |

There is no free camera while driving. The player has two views there, and no other.

## Conventions

- Matrices are 16 `float`s, row by row: the columns are right, up, forward and position, so the position is in elements 3, 7 and 11. `y` is up. Distances are metres.
- Angles are degrees. Positive yaw turns right, positive pitch looks down (observed).
- The field of view is the horizontal angle on a 4:3 screen. On a wider screen the engine widens it (`0x2ab8a0`): the picture shows `2·atan(tan(fov / 2) · aspect / 1.3333)`. At 16:9, `65` shows about 81° and `75` about 91°. The full formula from a point in the world to the picture is in [world-drawing.md](world-drawing.md#world-to-screen).

A camera that the game computes, `out` below, starts the same everywhere:

| Offset | Content |
| ------ | ------- |
| `+0x00` | camera matrix |
| `+0x40` | field of view, `float` |
| `+0x44` | velocity of what the camera is on, 3 `float`s; zero for trackside cameras |

## The driving camera

`0x1c300(slot + 0x85A4, look back, side look, out)` computes the camera once per frame. While driving, `slot + 0x85A4` holds the kart's 512 struct (`0x28ef0`, see [engine-calls.md](engine-calls.md#the-512-struct)), so a slot offset below minus `0x85A4` is the offset in that struct. The callers are the frame functions of the screens `mtrack` (`0x121100`, alone on track) and `mtrackm` (`0x125380`, with other players). `look back` is an `int`, `side look` a `float` from -1 (left) to 1 (right). Besides the fields above, `out + 0x50` is `1` when the cockpit view is chosen, and `out + 0x54` is `1` when the cockpit camera was used.

Afterwards the caller sends 177 and 176 and keeps copies:

| Address | Content |
| ------- | ------- |
| `0x572364` / `0x5723E4` | view number in `mtrack` / `mtrackm` |
| `0x66C834` | entity id of the kart the camera is on (slot offset `0x8594`, the network's id of a kart, see [game-state.md](game-state.md#kart-slots)). `0` in the pit, and for free roam and the headset camera of a live replay screen |
| `0x66C838` | camera matrix, 16 `float`s |
| `0x66C878` | camera velocity |
| `0x66C884` | look yaw. Game event 24 (`0x91b20`) reads it (inferred: to turn the driver's head) |

The sound listener (`0x7d3f0`) and engine call 837, which tells the server what this player watches, take the game's own camera. A camera replaced in 177 does not change them (observed for the listener, read for 837). To move the listener too, see [script-camera-and-panels.md](script-camera-and-panels.md#the-sound-listener).

The server uses 837 to send the near karts first (`0x307780`): it measures from the kart with the id in `0x66C834`, and from the camera's position in `0x66C838` only if there is no such kart. See [network.md](network.md#how-fresh-the-values-are).

### View choice

| Address | Type | Content |
| ------- | ---- | ------- |
| `0x408860` | `int` | `0` cockpit (from the driver's head), `1` chase. Loaded from `[view] curview` in `profile.ini` when the track opens (`0x1bcb0`), saved when it closes (`0x21050`) |
| `0x408864` | `int` | cockpit forced: `0` in `mtrack`, the race's setting `0x67BA34` in `mtrackm` |

A script that forces a view has to keep it out of the profile: the game saves it before any plugin hears that the track closes (observed: the next start began with the forced view). The save is the engine call 42 `(file, section, key, value)` with the key `curview`; replacing the value there worked. Simpler, and for all settings of the view alike: [have the script's value there only while the picture is made](profile-and-config.md#a-value-only-while-the-picture-is-made).

The player's key calls `0x1c230` while the picture is made, and that sends engine call 711 right after it has changed `0x408860`.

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
- Look back turns the cockpit camera to 150°, to the side it already looks at (right from straight ahead). The chase camera turns fully round and stands in front of the kart.

To try these without the keys, call `0x1c300` with your own values and `out`: the result matched this for look back and side look in both views (observed). The call moves the look yaw and `0x66C884` along.

### Where the driver looks

The look yaw is the side look plus the corner anticipation, limited to ±150°. The `float` at `0x408898` moves towards it at 600° per second, and the camera uses that.

Corner anticipation (`0x66E064`):

- `0`: off.
- `1`: looks at a point on the centre line ahead. Its distance is `max(min_distance, factor · speed ^ speed_factor)`, and the angle is scaled with `corner_anticipation_scale`.
- `2`: steering (slot offset `0x85FC`) times `steer_heading_scale`. Steering 0.5 with the default 20 turned the camera 10° right (observed).

The chase camera uses this only when `corner_anticipation` in `[ext_view]` is not `0` either; the kind always comes from `[view]`.

With free look, another input replaces the look yaw. In the chase camera, `free_look` in `[ext_view]` must be on too. `free_look_input` picks the input:

| Value | Input | Engine call |
| ----- | ----- | ----------- |
| `0` | mouse, up to 150° yaw and 20° pitch. A button resets it (711) | 705 |
| `1` | FreeTrack (`FreeTrackClient64.dll`), `0x663AA8` | 715 |
| `2` | face tracking with `kinect.dll`, `0x663A28`; angles only | 716 |
| `3` | two joystick axes, from `freelook_joystick_name`, `_center`, `_range` | — |
| `4` | TrackIR (`NPClient64.dll`), `0x663AC0`; limited to ±134° yaw, -93° to 82° pitch, ±75° roll, movement × 0.4 | 717 |

The engine loads the tracker libraries at the start (`0x2f8610`) and reads them in every input update (`0x2f90a0`).

### Cockpit camera

The base is the matrix at slot offset `0x98C8`: the driver's eyes. It is a fixed point of the kart, not the animated head: the kart's matrix, moved by `driver_eyes` from the chassis file (`0x1cb260`, `0x1de480`). On the default kart that is 0.73 m above the kart's origin (observed).

The camera follows its position and direction, but not its roll. It turns about a neck, 0.1 m below and 0.05 m behind the eyes (at rest it was where this puts it, to the millimetre; observed). Then come, in this frame without roll:

| Part | Amount | Limit |
| ---- | ------ | ----- |
| Seat pitch | 15° · `pitch` setting; 7.5° down by default (observed) | — |
| Nod under acceleration and braking | `long` · `pitch_factor` · `pitchmul` | ±4.5° |
| Shift sideways, towards the inside of the corner | `lateral` · `lat_factor` · `shiftmul_lat` | ±0.09 m |
| Shift up and down, against the acceleration | `vertical` · `vert_factor` · `shiftmul_vert` | ±0.09 m |
| Shift forward (braking) and back | `long` · `long_factor` · `shiftmul_long` | ±0.15 m |
| Lean | 3° · `lateral`, only with the `lean` setting | ±10° |
| Tilt with the kart | kart roll · `tilt` | — |

`lateral`, `vertical` and `long` are the three `float`s at slot offset `0x9958`: the kart's acceleration in g along its own right, up and forward axes, without gravity, averaged over the last 50 physics steps, 0.1 s (`0x1d5800`, `0x1d9500`). A right turn gave up to about 2 in `lateral` (observed). `long` read 0.24 at full throttle and -0.67 under full braking. Under braking the camera nodded about 1° down and moved about 3 cm forward, as the amounts above predict (observed).

There is no random shake. All movement comes from these three values and from the kart itself. To stop the added movement, write `0` to the four `…mul` settings below.

**Tucking.** While the driver tucks, slot offset `0x9908` is `1` and the `float` at `0x990C` runs up to `1`. It blends the camera to 25° down, 0.4 m forward and 0.1 m lower, with no look yaw. When not tucked, `0x990C` keeps falling below zero, so check `0x9908` first (all observed, except the look yaw).

**VR.** When the headset delivers a pose (engine call 718 returns `0`), its angles and position replace the look and the head movement. Tilt stays. See [VR](#vr).

The wind sound plays only with the cockpit camera.

### Chase camera

It looks along the kart's heading (vector at slot offset `0x994C`), without roll. The heading is the kart's forward axis averaged over the last 80 physics steps, 0.16 s, so the camera follows a turn or spin with a short delay. It is not the direction of travel (both observed while the kart slid). It starts from the mean of the four wheels' ground contact points, turns by the look yaw, and moves 3.3 m back and 1.1 m up (observed). The field of view is always 75 (observed). It has no head movement.

The contact points are 3 `float`s each at slot offsets `0x8700`, `0x87BC`, `0x8878`, `0x8934`; the wheel matrices lie 0x40 bytes before them.

### Settings

The player's settings, from `profile.ini` (`0x11b3c0`). The camera reads them every frame, so a write works at once (observed for `fov` and `corner_anticipation`, derived for the rest). Restore what you change: the settings menu reads these values when it opens (`0x108400`) and saves them to the profile (`0x10c3e0`). The menu doesn't touch the four `…mul` values and `[ext_view]`.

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

For the chase camera, `[ext_view]` has two more switches: `corner_anticipation` (`0x66E084`, default 0) and `free_look` (`0x66E088`, default 1). Each works only together with the one above.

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
| 392 | `0x168280` | `(.tsc path, number of points, points, closed, track length)` | Loads the track's cameras. The points are the centre line's, 3 `float`s each; `closed` is `1` for a loop; the length is a `double` |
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
| `0` | automatic: the first group whose `surface` fits where the kart is, or the first group if none fits |
| `1` … `T` | a group of trackside cameras. Inside it, the game picks one by itself |
| `T + 1` … `T + K` | the kart's cameras |
| `T + K + 1` … `T + K + H` | the helmet's cameras |

`T` is the `int` at `0x60BF58`. On the test track with the default kart: `Trackside`, `Radiator`, `Sidepod 1`, `Sidepod 2`, `Nassau 1`, `Nassau 2`, `Nose`, `Helmet 1`, `Helmet 2` (observed).

- With set `-1`, or a set without a pose, 393 returns the first camera of the group, without panning or zooming (set `-1` observed).
- A number too high gives a camera at the origin with field of view 60, and `1` (observed).

### Any camera at any time

The game poses the local kart's set in every frame while driving, because the big screens along the track use it (`0x19e00`; the calls observed, their purpose inferred). So 393 works there at once, except for the helmet cameras: the game leaves out the helmet matrix.

For a helmet camera, pose the set yourself, right before 393 (observed):

1. Get the number of the helmet model's `helmet` node: engine call 120 `(out node, model, "helmet")`, with the model from slot offset `0x0A0C`. The driver's body, at `0x0A08`, has no such node (observed).
2. Get the node's matrix: engine call 124 `(model, node, out matrix)`.
3. Send 398 with `slot + 0x85BC` as the kart matrix, that matrix as the helmet matrix, and `slot + 0x8608` as the velocity.
4. Send 393.

The eye matrix at slot offset `0x98C8` doesn't work as the helmet matrix: its axes differ, and the picture is turned round and rolled (observed).

**On another kart** (observed with a simulated driver): the set of the local kart also works for the cameras of others. Save its `0x574` bytes, pose it with 398 `(set, 1, position, surface, kart matrix, 0, 0, velocity, track distance)` from the other kart's [512 struct](vehicle.md#the-512-struct), ask 393, and put the bytes back. The game takes the surface from the area of the ground under the kart: `1` for the areas 1 to 3, else `0` (`0x19e00`, read). With that, "Automatic" chose a pit lane camera on the pit lane and a trackside one on the grass beside it (observed). The names and results fit that kart, trackside cameras included. The eye matrix (`0x1324` in the struct) gives the cockpit camera without the head's movements: it lay within 1 cm of the game's own for the player's kart standing still.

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
| `cameraN/part` | kart | `0` fixed to the kart, `1` to the second matrix of 398. Any other value: fixed in the world, `position` is a place on the track (observed with `2`). The game never sends a second matrix, so `1` does the same in its own sets (read) |
| `cameraN/position` | both | Right, up, forward |
| `cameraN/rotation` | both | Pitch, yaw: `10, 90` looks right and 10° down (observed) |
| `cameraN/fov` | both | Field of view |
| `cameraN/gyro` | kart | `1` keeps the horizon level (observed) |

No stock file uses `part` or `gyro`.

### `.tsc`

The trackside cameras: `tracks\<id>\<id>.tsc`, or `tracks\<id>\<layout>\<layout>.tsc`. `numcamset` gives the number of groups; each `camsetN` has `name`, `surface` (`0` track, `1` pit lane), `numcameras` and the `cameraN`:

| Key | Meaning |
| --- | ------- |
| `type` | see below |
| `pos` | Position |
| `rot` | Type `0`: yaw at rest. Types `1` and `2`: yaw, then pitch, the other way round than in `cameras.cfg` (observed). Type `3` doesn't read it |
| `fov` | Field of view |
| `pos2`, `center` | Second point and middle, for types `2` and `3` |
| `limit/enable`, `start`, `end` | Use the camera only while the kart is between these distances along the track, in metres. `start` may be larger than `end`; a negative value counts from the end of the lap |
| `autozoom/enable`, `reference`, `min`, `max` | Type `0` only: zooms so that the kart fills the share `reference` of the picture, between `min` and `max` degrees |

| Type | Camera |
| ---- | ------ |
| `0` | Stands still and pans with the kart. In a track group (`surface` `0`) it aims a little ahead of the kart along the lap while the kart comes closer, and behind it while it drives away: by 0.1 s times the speed towards the camera (read) |
| `1` | Stands still with a fixed direction |
| `2` | Slides on the line from `pos` to `pos2`, next to the kart, with a fixed direction |
| `3` | Slides on the arc round `center` from `pos` to `pos2`, looking outwards |

Types `1` to `3` were checked by changing the test track's camera in memory, `limit` as well (observed). An own `.tsc` can be loaded in the running game: 399, then 392 (observed with one camera of type `1`).

The stock tracks have 111 cameras of type `0`, 24 of type `1`, 3 of type `2` and 1 of type `3`.

Of the cameras in a group, the game takes the nearest one that qualifies, in every frame:

- With `limit`, the kart must be in the range. Without, it must be in front of the camera, at most 90° from its direction.
- For types `1` to `3`, a corner of the kart's box must be in the picture.
- If none qualifies, the group's first camera is shown, and 393 returns `1`.

In memory the groups lie at the pointer `0x60BF50`, 64 bytes each: name at `+0x04`, surface `+0x24`, number of cameras `+0x28`, pointer to cameras `+0x30`, last chosen camera `+0x38`. A camera has 116 bytes: type `+0x00`, `pos` `+0x24`, pitch `+0x30`, yaw `+0x34`, `fov` `+0x3C`, `pos2` `+0x40`, `center` `+0x4C`, `limit` `+0x58`, `+0x5C`, `+0x60`, `autozoom` `+0x64` to `+0x70`.

## Replay cameras

The `replay` screen (`0xf7390`) also shows an online race live (inferred: while `0x66ECD0` is `1`). It picks its camera with the `int` at `0x56939C`. `N` is the number from engine call 396 for the followed kart, kept at `0x5682CC`:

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
| Speed step, `int` | `0x569388`: 4, 1–6 | `0x5682DC`: 4, 1–6 | `0x5694E8`: 4, 1–6 |

- Free roam takes over the pose of the camera before it (observed), so it starts where the picture was. Write its position only after the switch, at the earliest in the next frame.
- The limits hold for written values too, except the field of view of free roam: `100` stayed and was shown, while pitch `85` became `80`, and orbit's `100` became `80` (observed).
- Free roam stays within 10 m of the track's bounds, up to 100 m above their top and at least 0.1 m above the ground.
- Its mode is the `int` at `0x569368`: `0` keys, `1` mouse, `2` keeps looking at the kart. The free camera's is at `0x568274`: `0` keys, `1` mouse.

### `SpectateCameras`

The game asks the plugins in every replay frame which camera to show (`0x164e80`, engine call 951; the call observed):

| Argument | Content |
| -------- | ------- |
| 1 | number of cameras: `N + 4`, the headset not counted; `2` without a kart |
| 2 | their names, one after the other, each ending with a zero byte. The first is `Auto` (observed) |
| 3 | current camera, as in the table above |
| 4 | `int` to fill in |

A plugin that returns `1` after filling in argument 4 switches to that camera (observed: in a replay with `N` = 9, the answers `1`, `8` and `10` were at `0x56939C` afterwards and `99` became `12`; with `8` the picture showed the camera on the helmet). Answer once: the camera stays, and a plugin that answers in every frame takes the choice from the player. The first plugin that returns `1` wins. The game lowers a number that is too high, but doesn't check for negative ones. This is the way without fixed addresses, and it works for replays only. `SpectateVehicles` (950) does the same for the followed kart (observed, see [plugin-interface.md](plugin-interface.md#spectatevehicles-and-spectatecameras)).

### Keys

- Right Alt held: numpad `+` and `-` step through the cameras; numpad `1` automatic, `2` orbit, `3` free, `0` free roam, `4` to `9` cameras 1 to 6. After the digit `1` to `4` (`0` ends it), the numpad digit `d` shows camera `10 · digit + d − 3`.
- Right Shift held: the same for karts.
- Numpad `.` changes between mouse and keys. Numpad `/` shows name tags.
- Moving the camera: the `RPLY_` controls, from A, D, W, S, Q, Z and the arrows by default.

## Menu cameras

| Screen | Function | Camera |
| ------ | -------- | ------ |
| Home, with the viewer and the kart selection (`bike_choose`) | `0x115c60` | Orbit or free, computed by `0x33af0` from a struct at `0x569DE0`, or at `0x569E0C` while the `int` at `0x569D68` is `1`, as the kart selection sets it (read): mode `+0x00` (`0` orbit, `1` free), distance `+0x04`, angles `+0x08`, `+0x0C`, shift `+0x10`, `+0x14`, free angles `+0x18`, `+0x1C`, free position `+0x20`. Starts from `home_camera…` and `home_freecamera…` in the profile's `[ui]`, the second struct from `home_camera2…` and `home_freecamera2…` |
| Pit | `0xb8300` | Orbit round the kart or the setup view; the automatic camera of set `0` (393) while `0x67AD0C` is not `0`. The photo screen uses `0x33af0` with a struct of the same layout at `0x563078` |

The player moves the camera (`0x32c30`) only in the viewer, the kart selection and the pit's photo screen, not in the main menu. The keys are in [script-camera-and-panels.md](script-camera-and-panels.md#per-screen).

## VR

Checked with a [simulated headset](rendering.md#runtime-check-of-vr-2026-12-22-release14) unless marked "read"; nobody wore a real one.

- Engine call 63 tells whether VR is on (`0x621B54`). 718 (`0x1ab180`) reads the headset through `Oculus.dll` or `OpenVR.dll`: three angles in radians (yaw, pitch, roll) and three distances. It returns `1` without VR.
- 718 counts yaw to the right, pitch down and roll to the right as positive, and the distances right, up and forward in metres. The camera at `0x66C838` turned and moved by exactly the pose set.
- 719 sets the zero of the **yaw and the place** that 718 returns, not of pitch and roll: with the head at yaw 0.3, pitch 0.2, roll 0.1 and moved, yaw and place were 0 afterwards, pitch and roll unchanged. 65 only passes the reset on to the headset's library. The game sends both together (read). 64 switches the stereo view on or off (`0x26bb70`). 720 with `1` freezes the pose that 718 returns, `0` lets it go on. The game uses both together: stereo and moving while driving and for the replay's headset camera, flat and frozen for the replay's other cameras and off the track.
- The game sends a pose 1.4 m in front of the eyes with engine call 80 (observed: the panel with the interface is there, see [rendering.md](rendering.md#vr)).
- The chase camera takes the headset's pose as well, in place of the look (observed for yaw and height, where 0.2 m moved the camera by 0.2 m).
- In the pit the pose does not move the camera, although 718 returns it.
- A forwarder that replaces 177 replaces the camera with the head movement already in it. To keep the headset working, add its pose from 718 to your own camera. Observed: both eyes followed the replaced camera, each from its own place, and turning the head changed nothing.

## Runtime check

Runtime check (2026-12-22, `release14`; Steam's `kart.exe` with the [probe](../../crates/probe/src/lib.rs), on the test track, window minimized). Two sessions of about two minutes, one game each, alone on track. The method: write a global or send an engine call, then compare the camera in `0x66C838`, the value of 176, the view at `0x96E980` or the result of 393 with the kart's pose.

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
| Standing still, cockpit | camera 0.013 m in front of and 0.007 m below the eye point, as the neck and 7.5° down give |
| `0x1c300` called with look back `1`, side look `1`, `-1`, `0.55` | cockpit yaw 150°, 60°, -60°, 15°; chase: 3.3 m in front of the kart, looking back, and 60° |
| A slide with steering 0.7 | `0x994C` followed the kart's forward axis about 0.08 s late, 30° and more away from the direction of travel |
| Trackside camera changed to type `1`, `2`, `3` | fixed direction; next to the kart on the line; on the arc, looking outwards. Turned away from the kart, 393 returned `1` |
| `limit` 0 to 1, then 1 to 0 | 393 returned `1`, then `0` |
| Own `.tsc`, `rot = 30, 10` | camera 30° right, 10° down |
| Replay | list of 13 with `N = 9`; every camera switched by writing `0x56939C`; free roam and orbit went to the written pose |

While driving, 176, 177, 393 and 398 came once per frame each (about 1,500 frames). In the pit, 177, 393 and 398 came once per frame too (inferred from the totals of the same count).

Opening the replay from the track and going back starts the run again: `RunInit` and `RunStart` came, and the kart stood at the start.

Not covered: how any of it looks, because the window was minimized (for a replaced camera, see the screenshots' results in [script-camera-and-panels.md](script-camera-and-panels.md#free-camera)); other players; the pit and home cameras; look back and side look with the real keys.

### Settings of the view, 2026-12-23

`release14`, on the test track, window shown, with the hook's `hold_view_value` and pictures of the window.

| Tried | Result |
| ----- | ------ |
| View, field of view (30, 80, 90, 100), driver, steering wheel | As asked for from the next picture, and the player's own after the release |
| The four `…mul` settings at 0, 1 and 3, slowly driving a curve with `long` at about -0.06 | Nod of 0, 0.07° and 0.24°, in proportion to factor times `long` |
| `corner_anticipation` 1 on a lap, 2 with steering 0.5 | Look 7° to the inside in the curves and 0 on the straights; 10° |
| The player's key while a script held the view | No effect, also not after the release. Without a script it changed the view |
| A script's own camera and a held cockpit view, in either order | The camera's picture showed the driver with head; after its release the held view was back, then the player's |
| Engine call 93 with the driver model or the helmet of the own kart, before 66 | Gone in both views; back in the next picture without the call |
| `0x408864` at `1` from a server with `force_cockpit` | The cockpit stayed; field of view and hidden driver worked there |

## Unknowns

- VR in a real headset, and VR in the replay.
