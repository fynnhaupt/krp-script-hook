# Engine calls

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays), and runtime checks where marked ([Runtime check: overriding the controls](#runtime-check-overriding-the-controls), [Runtime check: overriding the camera](#runtime-check-overriding-the-camera), [Runtime check: chat](#runtime-check-chat), [Runtime check: playing a sound](#runtime-check-playing-a-sound), [Runtime check: keyboard](#runtime-check-keyboard)).

What the ids of the engine dispatcher (`0x16fd90`, see [game-state.md](game-state.md)) do. The engine is used as an API here: this maps the calls the game module makes, not the engine's internals.

Names are descriptive, not symbols from the game. "Inferred" marks a meaning read from what the engine function does, with no other confirmation.

## How the map was made

- The game module has 744 one-line wrappers at `0x159620`–`0x165110`, one id each; 714 of them have callers. The "sites" counts below are callers of the wrapper (calling functions, counted once per wrapper).
- Each id was followed through the jump table `jpt_14016FDFA` (`0x196d74`) to the engine function its case calls. Its subsystem was then read from what that function reaches in up to three calls: imports (OpenGL, Winsock, Steam, file functions), the vehicle lookup `0x1e90b0`, and strings.
- Arguments are passed as variadic arguments, so a `float` arrives as a `double`. The game module's wrappers convert through `0x159640`.

## Subsystems by id range

The ids come in blocks, one per engine subsystem. Two blocks belong to vehicle types that Kart Racing Pro does not use: the engine is shared with PiBoSo's other games.

| Ids | Subsystem | Used ids | Sites | Evidence |
| --- | --------- | -------- | ----- | -------- |
| 0–61 | System: paths, files, time, config and parameter files, report writer, screenshots, clipboard, Steam | 55 / 62 | 671 | `mods\`, `cache\`, `screen%03d.tga`, `[%s]`, HTML report header, `steam_api64` |
| 62–80 | Render setup and post-processing | 19 / 19 | 50 | `blurFactor`, `texel_size`, OpenGL |
| 81–161 | Scene and mesh rendering, shaders | 65 / 81 | 183 | `level%d/scene`, GLSL sources, `shadowMap` |
| 162–247 | Effects: particles, trails, rain drops | 64 / 86 | 194 | `trail`, `drop` shaders |
| 248–308 | User interface: menus, widgets, fonts | 58 / 61 | 1,015 | `uidef`, `tooltip`, `addmenu`, `font` |
| 309–375 | Physics worlds and track: objects, collision, occluders. Most calls take a world index `1`–`3` (see [Physics step](#physics-step)) | 64 / 67 | 160 | `obj%d/coll/box%d`, `occluder%d/pos/x`, surface names `concrete`, `tire`, `haybale` |
| 376–391 | Animated vehicle parts (inferred) | 8 / 16 | 16 | `ref_mesh`, `wiper%d/angle_min` |
| 392–403 | Camera sets: up to 50, each a list of onboard and track cameras | 12 / 12 | 25 | `camera%d/name`, `camset%d/camera%d/fov` |
| 404–478 | Another vehicle type's powertrain (inferred) | 5 / 75 | 14 | `engine/inertia`, `engine/Stall/RPM` |
| 479–556 | Karts: create, destroy, state, controls, setup | 72 / 78 | 192 | `type` must be `kart`; `chassis/id`; vehicle lookup `0x1e90b0` |
| 557–650 | Bikes | 0 / 94 | 0 | `type` `bike`, `engine/mapping%d/id` |
| 651–686 | Sound (OpenAL) | 35 / 36 | 111 | `ALC_EXT_EFX`, `alGenEffects` |
| 687–717 | Input: `.dli` plugins, controllers, keyboard, mouse, force feedback | 31 / 31 | 55 | `%s\*.dli`, `GetControllerData`, `SetControllerRumble` |
| 718–766 | Controller bindings, file and folder listing | 46 / 49 | 223 | `AXIS`, `C_BUTTON`, `%s*.pkz` |
| 767–822 | Online: master server, lobby | 53 / 56 | 104 | `LOGIN`, `GETLIST`, `HOSTDATA`, `LAPDATA` |
| 823–887 | Network game: client, server, packets | 62 / 65 | 160 | Winsock, zlib |
| 888–923 | Not yet classified | 36 / 36 | 95 | |
| 924–951 | Plugins | 28 / 28 | 51 | see [plugin-interface.md](plugin-interface.md) |
| 952 | Values of the current telemetry tick | 1 / 1 | 3 | see [Physics step](#physics-step) |

## Karts (479–556)

Vehicles are addressed by a handle. The engine resolves it with `0x1e90b0`; most functions here return `1` for an unknown handle and `0` on success. The game module keeps the handle of a kart's vehicle in its kart slot at offset `0x4`.

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 479 | `0x1ce460` | `(out handle, …, name, …)`, 14 arguments | Creates a vehicle: allocates a 229,600-byte object and enters it in the handle table (`0x1e8fc0`). Called when a session builds its karts (`0x87260`, `0x8f2d0`) |
| 480 | `0x1de140` | `(handle)` | Destroys a vehicle |
| 481 | `0x1da1d0` | `(handle, float x, float z, float yaw, float y)` | Places the vehicle: clears its controls and motion, probes the ground at (x, z) from height y (`0x1e54f0`), and sets the matrix at object `0x24CC0` with the heading `yaw` in degrees. No game module caller; 482 calls it. See [Placing a vehicle](#placing-a-vehicle) |
| 482 | `0x1db110` | `(handle, float x, float z, float yaw, float y)` | Resets more of the vehicle's state (inferred: engine and wheels), then calls 481 with the same pose. Called when a track screen or the setup screen opens (`0x1243d0`, `0x12c880`, `0xda5b0`) |
| 484 | `0x1cdef0` | `(handle)` | Releases the vehicle's render and sound resources (inferred) |
| 485 | `0x1dc5d0` | `(handle, out, …)` | Fills a 708-byte struct |
| 489 | `0x1db790` | `(handle, setup)` | Writes a setup into the vehicle (`0x1db580`), in the layout 490 reads (inferred) |
| 490 | `0x1dd600` | `(handle, a2, out)` | Copies the vehicle's setup into a 7,520-byte buffer (`0x1dc8a0`): names of the parts, tyre sets and the setup values, not its motion. The most used kart call (18 sites), among them `RunTelemetry`, which reads only its first `int` |
| 491 | `0x1dd650` | `(handle, out float, flag)` | Reads one value, from one of two fields depending on a mode flag |
| 494 | `0x1ddc60` | `(handle, float)` | Sets steering, clamped to −1…1 (object field `0x24D4C`); `+1` steers right (observed) |
| 495 | `0x1ddcc0` | `(handle, float)` | Sets throttle, clamped to 0…1 (`0x24D50`) |
| 496 | `0x1ddd20` | `(handle, float)` | Sets brake, 0…1 (`0x24D54`) |
| 497 | `0x1ddd80` | `(handle, float)` | Sets front brake, 0…1 (`0x24D58`) |
| 498 | `0x1ddde0` | `(handle, float)` | Sets clutch, 0…1 (`0x24D5C`) |
| 499 | `0x1ddf70` | `(handle)` | Shift up: sets `0x24D60` to `1` |
| 500 | `0x1ddfa0` | `(handle)` | Shift down: sets `0x24D60` to `-1` |
| 508 | `0x1de0b0` | `(handle, int)` | Tucking on or off (`0x24DA0`); limits the steering, see [Tucking](#tucking) |
| 501–507, 509, 510, 516–523 | `0x1ddfd0` … `0x1de3b0` | `(handle, value)` | Set one control field each; meaning not yet known |
| 511 | `0x1e0c10` | `(handle, a, b, float)` | Control with a state machine; meaning not yet known |
| 512 | `0x1de480` | `(handle, out, index)` | Fills a 5,716-byte struct; index `0`–`2` (inferred: telemetry values) |
| 513 | `0x1e0db0` | `(handle, slot 0–4, …)` | Sets one of five slots (inferred: tyres or wheels) |
| 514 | `0x1e03e0` | 9 arguments | Reads a kart definition file: `chassis/id`, ballast, `engine/id`, tyre sets |
| 524–528 | `0x1e04f0` … `0x1e0b90` | | Create, read, write, copy the setup (`0x1dc8a0`, as 490) and destroy, for a second pool of vehicles at `0x96C4C0` (inferred: vehicles not driven by the local simulation, such as replays or remote karts) |
| 529–534 | `0x21b4a0` … `0x21d2f0` | | A third kind of vehicle object, looked up with `0x1e91d0` |
| 535–550 | `0x21d330` … `0x21f770` | | Load (`kart` type check) and free kart parts in five pools at `0x622DC8`–`0x622DF8` |
| 553–555 | `0x1dfc20` … `0x1dfd50` | | Start, read (4,148 bytes) and query a recorder in the vehicle (inferred: data logging). No callers |

Ids 494–498 are the kart's driver controls, as the game module sets them. The values the engine then applies are other fields of the vehicle object; they show up in the 512 struct and in `RunTelemetry` (see below).

### The 512 struct

Engine call 512 clears a 5,716-byte buffer and fills it from the vehicle object. If the object's `int` at `229,264` is `0` (inferred: no physics running yet), it returns `1` and leaves the buffer zeroed. Otherwise it sets `0x14` to `1`.

Fields known from `RunTelemetry`, which reads this struct with index `2` (see [plugin-interface.md](plugin-interface.md#runtelemetry-data-176-bytes)):

| Offset | Content |
| ------ | ------- |
| `0x18` | 3×4 `float` matrix, rows 16 bytes apart: orientation in the first three columns, position in the fourth (`0x24`, `0x34`, `0x44`) |
| `0x58` | the vehicle's steer value (object `0x24DC0`); `0x5C` is it times a factor. At runtime `0x24DC0` held the value of engine call 494 from the frame before |
| `0x64`–`0x6C` | velocity |
| `0x70` | speed |
| `0x74`–`0x7C` | angular velocity in radians per second |
| `0x8C`–`0x98` | throttle, brake, front brake, clutch as the engine applies them (object `0x24D6C`–`0x24D78`) |
| `0xA4` | engine speed in revolutions per second |
| `0xB8` | gear |
| `0xC0` | fuel |
| `0xC4`, `0xC8`, `0xCC` | temperatures |
| from `0xE4` | four wheels, 188 bytes each; `RunTelemetry` reads them from `0xF4` (material) |
| `0x13C0`–`0x13C8` | acceleration |

What the index (`0`–`2`) selects is not yet known; it goes to `0x1de3e0`.

### Placing a vehicle

The vehicle object holds its pose in a 3×4 `float` matrix at `0x24CC0`, rows 16 bytes apart: orientation in the first three columns, position in the fourth (`0x24CCC`, `0x24CDC`, `0x24CEC`). The y axis points up, so the track lies in the x–z plane. The 512 struct copies this matrix (at its offset `0x18`).

Engine calls 481 and 482 take the pose as four `float` in the order x, z, yaw, y. The engine function receives them as `(handle, xmm1, xmm2, xmm3, stack)`. When a track screen opens, the game module computes the kart's start pose from track data (`0x146730`) and calls 482 (`0x1243d0`):

- x and z from the start position;
- yaw as `atan2` of the forward direction in degrees;
- y, the start position's height.

### Runtime check: placing the kart

Runtime check (2026-12-21, `release14`; Steam's `kart.exe`). The method:

- The test `.dlo` plugin from [Runtime check: overriding the controls](#runtime-check-overriding-the-controls) called into the plugin on engine call 494, so on the game's main thread, once per frame.
- There the plugin read three keys and called the engine function behind 481 (`0x1da1d0`) directly:
  - F5 saved the kart's pose: x, y, z from the matrix and yaw as `atan2(m[2], m[10])` in degrees.
  - F6 placed the kart at its current pose.
  - F7 placed it at the saved pose.
- It logged the pose before and after each call, and every frame for 3 s after.

The player drove alone on track, saved a pose, drove on about 10 m, teleported back, then reset the kart in place while it was moving.

Observed:

- Both calls returned `0`, and the kart was at the new pose in the same frame.
- The yaw convention holds: the yaw read back matched the one passed to within 0.02°.
- The kart did not land exactly on x and z: the matrix position was 0.51 m off, both times, along the kart's own forward axis (the third column). So 481 places a point of the kart that lies 0.51 m from the matrix origin (derived from the two calls; which point is not known).
- y was set by the ground probe: the kart appeared a few centimetres above the passed height and settled within a few frames.
- The motion was cleared: x and z stayed fixed for the first frames after each call.
- Nothing moved the kart back. It stayed at the new pose and rolled on slowly from there; the session went on normally until `RunStop`.

Not covered: sessions with other players, and whether an online server corrects the pose.

### Where the controls are set

All calls to 494–511 come from one game module function, `0x91b20`, which handles game event 24. It does the following:

- It takes the local player's slot (`0x67AD10`) and the vehicle handle at slot offset `0x4`.
- It reads the vehicle's setup (490) and the current input (input globals at `0x66DE80` onward, engine calls 714, 717, 718).
- It sets each control once (494–511).

The engine raises game event 24 from its network layer. Since `0x91b20` is the only place that sets the controls, this path must also run in sessions without other players (inferred):

1. The engine's frame function `0x1aac80` calls `0x2fb2b0`, which calls `0x302450` (inferred: the network client's tick).
2. When that client's state is `7` (inferred: in a session), `0x302450` calls its callback with `19`.
3. The callback is `0x16f970`, which the game module registered through engine call 823. It translates `19` to game event 24.

The engine passes one argument to event 24; what it means is not yet known.

### Runtime check: overriding the controls

Runtime check (2026-12-21, `release14`; Steam's `kart.exe`, not the unpacked executable). The method:

- A test `.dlo` plugin replaced the engine dispatcher pointer with a trampoline.
- On engine call 494, before passing it on, the trampoline called into the plugin on the game's main thread. The plugin read three keys:
  - F8 replaced the `float` of 495 with `1.0`.
  - F9 and F10 replaced the `float` of 494 with `+1.0` and `−1.0`.
- Once per frame, the plugin logged the values the game module sent and the vehicle object's fields `0x24D4C`, `0x24D50`, `0x24D6C`, `0x24D70` and `0x24DC0`, which it found with `0x1e90b0`.
- A first run, with the keys read every 50 ms from another thread, also logged the call counts.

The `float` arrives as a `double` in `r8` and `xmm2`, as expected for a variadic argument. The trampoline replaced both.

Observed:

- Engine calls 494–498 came once per frame each, at the frame rate (about 130–166 per second). They also ran before `RunStart` and after `RunStop`. 499 and 500 never came.
- The kart reacted to every override: full throttle with no pedal, full steering with no wheel. `+1` steers right (reported by the player).
- The engine took the overrides at the next frame's sample, so within one frame (about 6 ms):
  - `0x24D4C` and `0x24DC0` held the steer value that was sent, with no smoothing.
  - `0x24D50` and `0x24D6C` held the throttle that was sent.
- After throttle `1.0` was released, `0x24D6C` fell to `0`, then rose within about one second to about `0.216` and stayed there with the kart standing (inferred: the engine's idle throttle).
- With no input, the player's steering stayed at about `−0.03` to `−0.02`: an offset of the player's controller.
- The player noticed no input lag in the second run, where the keys were read in the frame. In the first run there was lag, which came from the 50 ms key polling.
- One frame took 179 ms, against a median of 6 ms. It came right as F10 was pressed. F10 is the Windows menu key, so this is likely the window's menu handling and not the hook (inferred).

### Tucking

The game module sends engine call 508 every frame while driving (`0x91b20`, through the wrapper `0x1603b0`): `1` while the axis or key of `CTRL_TUCK` is above `0.5`, else `0`. The physics step (`0x1d6e00`) then works on these vehicle fields:

| Offset | Content |
| ------ | ------- |
| `0x24DA0` | the value of 508 |
| `0x24AC0` | `1` while the driver is tucked. Starts only with the steering inside ±0.1 and no other driver movement going on (`0x24AD8`, `0x24AE8`) |
| `0x24AC4` | progress from `0` to `1`, in about 0.8 s |

While tucked, the part of the steering beyond ±0.1 is multiplied by `1 - progress³`, so the steering ends up limited to ±0.1. Clutch and front brake are set to `0` (derived).

Runtime check (2026-12-22, `release14`), with the probe overriding 494 and 508 while driving straight:

- With 508 at `1` and `0x24AC0` at `1`, a steering of `-0.3` arrived at `0x24DC0` as `-0.1`; with 508 at `0` it arrived as `-0.3`.
- In a run where `0x24AE8` was `1`, tucking did not start.
- The player's wheel, untouched, sent `1` in some runs and `0` in others. A plugin that drives by itself must override 508 too: without that, the kart missed the test track's first bend and hit the wall.

## Camera

The engine draws a view with a camera that the game module hands it each frame. The game module computes that camera itself.

### Views (176–179)

The ids lie in the effects block of the table above, but they set up what the scene is drawn from.

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 178 | `0x2a7d00` | `(out view)` | Takes a free slot of 12 and returns its number, `1`–`12` (inferred: creates a view) |
| 179 | `0x2a7dc0` | `(view)` | Frees the slot (inferred) |
| 177 | `0x2a7e40` | `(view, camera)` | Copies 16 `float`s from `camera` into the slot: the camera matrix |
| 176 | `0x2a7e10` | `(view, fov)` | Stores the field of view in degrees, a `float` (as `double`, see [How the map was made](#how-the-map-was-made)) |

The slots are 228 bytes each, at `0x96E980`: `+0x0` in use, `+0x4` field of view, `+0x60` camera matrix. The function `0x2a57e0` attaches a slot to something else by pointer (inferred: to a render pass).

The camera matrix has the same layout as the kart's (see [Karts](#karts-479556)): three rows of rotation and position, the position in elements 3, 7 and 11, and a last row of `0 0 0 1`. `y` is up.

### Where the camera comes from

- **On track**, the frame function of the `mtrack` screen (`0x121100`) does the following once per frame:
  1. It computes the camera with `0x1c300(slot + 0x85A4, …, out)`, from the local player's slot.
  2. It sends the matrix at `out` with 177 and the `float` right after it, at `out + 0x40`, with 176. Both go to the view in `0x572364`.
  3. It keeps a copy of the matrix at `0x66C838`.
- **In a replay**, the frame function of the `replay` screen (`0xf7390`) gets the camera from engine call 393 and sends it with 177 and 176 to the view in `0x568284`.
- The other callers of 177 and 176 (`0x115c60`, `0x125380`, `0xb8300`, and 176 alone in `0x115390`, `0x1243d0`, `0x12c880`, `0xb8cb0`) are not yet decoded.

Camera sets (392–403) hold the cameras that a kart and a track define:

- 398 (`0x167bf0`) attaches a pose to a set: the set from slot offset `0x8588`, a mode, the slot's pose (`0x85BC`) and more. It stores them in a table at `0x60BF60` with 349 `float`s per set.
- 393 (`0x169770`) computes a camera: `(camera, set, out)`. Camera `0` is the nearest track camera, `1`…`N` the track's cameras (list at `0x60BF50`, count at `0x60BF58`), and after them the set's onboard cameras. `out` gets the matrix, the field of view at `+0x40` and a vector at `+0x44` whose meaning is not known.

### Runtime check: overriding the camera

Runtime check (2026-12-21, `release14`; Steam's `kart.exe`, not the unpacked executable). The method:

- A test `.dlo` plugin replaced the engine dispatcher pointer with a trampoline, as in [Runtime check: overriding the controls](#runtime-check-overriding-the-controls).
- On 177, the plugin logged the matrix. While F6 was on, it overwrote the matrix with the one captured when F6 was pressed.
- On 176, it logged the value. While F7 was on, it sent half of it.
- The session was alone on track, followed by a replay.

Observed:

- Only view `1` was used, on track and in the replay. Both calls came every frame.
- On track, the camera stood about 9–12 m above the track and followed the kart. The field of view was 65 while driving, 75 for a short while (inferred: another camera chosen by the player), 60 in the menus and 80 while the track loaded.
- In the replay the field of view changed between about 6 and 70 (inferred: track cameras that zoom).
- F6 on track: the camera stayed where it was while the kart drove on (reported by the player).
- F6 in the replay: the camera stopped following the kart (reported by the player).
- F7: the field of view changed (reported by the player).

So a camera sent with 177 and 176 is the one the engine draws, both on track and in a replay.

## Chat

The game module keeps the chat history itself. The engine only carries messages over the network.

### Chat history

The history is a ring buffer of 100 entries of 264 bytes at `0x6745A0`:

| Offset | Type | Field |
| ------ | ---- | ----- |
| `0x0` | `char[100]` | Name in front of the text; empty for none |
| `0x64` | `char[152]` | Text |
| `0xFC` | `u32` | Colour, RGBA bytes as in [plugin-interface.md](plugin-interface.md#draw); alpha is always set to `0xFF` |
| `0x100` | `int` | Game time in ms when added (`0x66C824`) |
| `0x104` | `u32` | Serial number, counting from `1` (`0x67B8E8` holds the last one) |

- `0x67ACCC` is the number of entries, up to 100.
- `0x67B8D8` is the oldest entry once the buffer is full.
- Joining a server clears the history (`0x87260`).

`0x7e880(name, text, colour)` adds an entry, and every chat line the player sees goes through it. The `mtrack` screen (`0x125380`) shows the newest three lines for 5 s each (`ID_CHAT1`–`ID_CHAT3`).

### Sending and receiving

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 822 | `0x2ffb50` | `(text, to)` | Queues a chat message (network message `29`) for the server: to everyone with `to` `-1`, otherwise to race number `to` |
| 841 | in the case (`0x1927cb`) | `(message, out from, out flag, out text)` | Reads a received chat message. `from` is a race number, or `-1` for the server |

- **Sending.** What the player types goes to `0x7dbf0`. It adds the line to the player's own history first, with the player's name (`0x67ACE8`) and colour (`0x67AD1C`). Then it handles the text:
  - A text starting with `!` is a server command: `start practice` … `start final`, `eject`, `kick`, `black`, `track reset`, `yes`, `no`.
  - A text starting with `@` followed by a race number is sent to that race number.
  - Any other text is sent to everyone with 822.
  - When the server has disabled chat (`chat_disabled`), it sends nothing.
- **Receiving.** Game event 29 (`0x8e2d0` → `0x7e9b0`) gets the message with 841 and adds it to the history:
  - From the server, with no name: red (`0xFF`), or light red (`0x7F7FFF`) when `flag` is set.
  - From a player: the player's name and colour, from the player list at `0x672CA0` (100 entries of 64 bytes: `+0x0` in use, `+0x4` race number, `+0x8` name, `+0x3C` colour). When `flag` is set, the name is shown in brackets and grey (`0x7F7F7F`). What `flag` means is not known.

### Runtime check: chat

Runtime check (2026-12-21, `release14`; Steam's `kart.exe`, not the unpacked executable). The method:

- The player hosted a server and was alone on it.
- A test `.dlo` plugin replaced the engine dispatcher pointer with a trampoline. On every 256th engine call it did three things:
  - It logged new history entries.
  - On F6 it called `0x7e880("Script", text, 0x00FF00)`.
  - On F7 it sent a message to everyone with 822, through the original dispatcher.

Observed:

- F6 returned `0` and the line appeared in the chat, in green. The history got entry `#1` with colour `0xFF00FF00` and the game time.
- F7 returned `0` each time (7 times), but no message came back: no 841 call and no new history entry.

This matches the code: the sender's client shows its own message itself, so it is not sent back. Whether the server got the message was not checked; that needs a second player or a dedicated server, whose console shows every chat message (`> %s (%s):`, game event 16).

## Sound (651–686)

The engine wraps OpenAL in buffers, which hold samples, and sources, which play a buffer. Both are addressed by handles. Most calls return `1` for an unknown handle and `0` on success.

### Buffers

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 666 | `0x2ea4c0` | `(count, out handles)` | Creates buffers |
| 667 | `0x2ea550` | `(count, handles)` | Deletes buffers; stops the sources that use them |
| 668 | `0x2ec210` | `(file, buffer, flags)` | Loads a WAV file (`RIFF`, `fmt `, `data`; PCM, 8 or 16 bit, mono or stereo) into a buffer |
| 669, 671, 670 | `0x2ec2d0`, `0x2ec410`, `0x2ec3c0` | | Load a WAV file into memory once; fill a buffer from it with `flags`; free it |

The `flags` of a buffer:

- Bit 0: the sound plays at its set gain wherever the listener is (`0x2e9d20`).
- Bit 1: 653 starts the sound at once. Without it, the sound starts at the next sound update (inferred from `0x2eaab0`; the runtime check heard no difference).

The game module loads 63 of its sounds with `0` and 4 with `1` (runtime check).

### Sources

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 664 | `0x2ea880` | `(count, out handles)` | Creates sources (96 bytes each) |
| 665 | `0x2ea990` | `(count, handles)` | Deletes sources |
| 658 | `0x2eaa50` | `(source, buffer)` | Sets the buffer |
| 653 | `0x2eaab0` | `(source)` | Plays |
| 663 | `0x2eabe0` | `(source)` | Stops |
| 662 | `0x2eac80` | `(source)` | Returns `1` while the source is playing |
| 654 | `0x2ead30` | `(source, gain)` | Gain |
| 655 | `0x2eac40` | `(source, loop)` | Loops when non-zero |
| 659 | `0x2eae30` | `(source, value)` | A `float` at source offset `0x3C` (inferred: pitch) |
| 660, 661 | `0x2ead70`, `0x2eadd0` | `(source, x, y, z)` | Position; velocity (inferred) |
| 656, 657 | `0x2eacb0`, `0x2eacf0` | `(source, value)` | Reference distance and rolloff factor |

Without bit 0, a source's gain falls off with distance like OpenAL's clamped inverse distance model: `gain × ref / (ref + rolloff × (max(d, ref) − ref))` (`0x2e9d20`).

OpenAL has only a limited number of voices. The sound update (`0x2ebe10`, from the frame function) sorts the sources by their current gain and gives the voices to the loudest. A source that is not looped and has finished is marked stopped.

### Listener

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 672 | `0x2ea440` | `(x, y, z)` | Listener position |
| 673 | `0x2ea480` | `(4 floats, 2 ints)` | Listener orientation (inferred) |
| 674 | `0x2ea460` | `(x, y, z)` | Listener velocity (inferred) |

All three come from `0x7d3f0(camera matrix)`, which the `mtrack` (`0x121100`) and `replay` (`0xf7390`) screens call with the same matrix they send with 177 (see [Camera](#camera)). So the listener is at the camera. A script that replaces the camera through 177 does not move the listener; it would have to replace 672 and 673 as well (derived).

Ids 675–679 handle groups of sources loaded from a file (inferred: a vehicle's engine sounds). Ids 681–686 are a second player, used only by the game module's frame (`0x11eed0`), which has not been decoded.

### Runtime check: playing a sound

Runtime check (2026-12-21, `release14`; Steam's `kart.exe`, not the unpacked executable). The method:

- A test `.dlo` plugin replaced the engine dispatcher pointer with a trampoline.
- On every 256th engine call, on F6 or F7, it called the original dispatcher with 666, 668, 664, 658, 654 (gain `1.0`) and 653. It loaded a 0.5 s, 880 Hz, 16-bit mono WAV file from an absolute path, with `flags` `1` (F6) or `3` (F7).
- It logged the results and the playing state (662) for 2 s.

Observed:

- Every call returned `0`. The handles counted up from buffer `74` and source `131`, after the game's own.
- The player heard the tone each time. F6 and F7 sounded the same.
- 662 returned `1` right after 653 and `0` about 0.5–0.75 s later, once the tone had ended.

So a script can play its own WAV file through the engine, from any path. The plugin did not delete its buffers and sources; a script should do so with 665 and 667.

## Keyboard

The engine reads the keyboard once per frame, in the input update (`0x2f90a0`, step 1 of the frame function, see [hook-points.md](hook-points.md#main-loop)).

- **DirectInput.** It reads the keyboard with DirectInput 8 (`GetDeviceState`, 256 bytes, `0x2f3380`), set to non-exclusive and foreground (`SetCooperativeLevel` with `6`, `0x2f3060`). Keys are DirectInput scan codes (`DIK_…`), not Windows virtual-key codes: `0x01` Esc, `0x11` W, `0x38` left Alt, `0x40` F6.
- **Four tables** of 256 bytes, one byte per key, at `0x663620`:

| Address | Holds | Read by |
| ------- | ----- | ------- |
| `0x663620` | `1` while the key is down | 704 |
| `0x663720` | the previous frame's down table | |
| `0x663820` | `1` in the frame the key went down | 703 |
| `0x663920` | `1` in the frame the key went up | |

- **Text input.** While a text field has the focus, such as the chat line, the engine sets `0x663610` and stops updating the tables (`0x2f9650`, called by the UI's text fields). When the field loses the focus, it takes the current state as the previous one, so keys held at that moment do not count as pressed.
- **Idle time.** `0x663618` counts milliseconds while no key, button or axis changes; 714 returns it.
- 688 sets `0x66361C`. While it is set, the engine leaves the mouse and some controller values alone (`0x2f90a0`, `0x2f9820`). The game module sets it in `0x11fcd0`; what it marks is not known.

### Runtime check: keyboard

Runtime check (2026-12-21, `release14`; Steam's `kart.exe`, not the unpacked executable). The method:

- A test `.dlo` plugin replaced the engine dispatcher pointer with a trampoline.
- On every engine call it read the four tables, `0x663610` and `0x66361C`, and whether the game's window was in the foreground. It logged every change.
- The player did four things in order:
  1. F6 tapped and held for about 2 s, on track.
  2. Typed in the chat, with F6 pressed while typing.
  3. Alt+Tab out of the game, F6 outside, back.
  4. W held, Alt+Tab out, W let go outside, back.

Observed:

- **Pressed and released last one update.** F6 tapped: down `0x40` and pressed `0x40`, 6 ms later pressed was empty again. On release, released `0x40` for one update. Held for 2.4 s, down stayed set the whole time; pressed and released came once each.
- **Text input.** The chat line set `0x663610`. For the 10 s it was set, the tables did not change: F6 did not show.
- **Background.** While the window was in the background, the tables did not change: F6 pressed outside did not show.
- **Keys held when leaving stay down.** W and Alt stayed in the down table for the 5 s in the background. When the window came back, both showed as released.
- **Loading.** The window was not in the foreground for the first 7 s of the start.
- **The flag `0x66361C`.** It was set for 1.5 s after leaving the track with Esc.

So a script that reads keys through 703 and 704 gets nothing while the player types in the chat or works in another window. A key held when the window loses the focus stays down until it comes back (derived).

## Other calls worth knowing

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 0, 1, 2 | `0x1ab5b0`, `0x1ab5e0`, `0x1ab660` | `(out path)` | Base folder; `mods\` and `cache\` below it, created if missing |
| 12 | `0x1a7ae0` | `(text)` | Appends a line to a text control (`EM_REPLACESEL`), dropping old lines when full (inferred: the dedicated server's console) |
| 17, 18 | `0x2ca1f0`, `0x2ca1b0` | | Random number, as `double` 0…1 and as `int` |
| 23–27 | thunks | | `mkdir`, `rmdir`, `remove`, `rename`, `access` |
| 30 | `0x1a7860` | `(folder)` | Saves a screenshot as `screenNNN.tga` |
| 31 | `0x1a7a20` | `(text)` | Copies text to the clipboard |
| 32, 33, 34 | `0x1ab210`, `0x1ab260`, `0x1ab340` | | Current time; date and clock time from it |
| 38, 39, 40 | `0x2e7d80`, `0x2e80e0`, `0x2e8030` | `(file, section, key, out)` | Reads a string, `int` or `float` from an INI-style file (`[section]`) |
| 41, 42 | `0x2e8150`, `0x2e8770` | `(file, section, key, value)` | Writes a string or `int` to such a file |
| 44, 45, 48 | `0x1bb2d0`, `0x1bb790`, `0x1bbc80` | | Opens a parameter file (keys like `chassis/id`) and returns a handle; reads a value by a `printf`-style key; closes it |
| 49–55 | `0x16d2b0` … `0x16d410` | | Writes an HTML report (inferred: race results export) |
| 257 | `0x25ae60` | | Looks up a UI string by name |
| 262, 263, 266 | `0x268b30`, `0x268d70`, `0x2690c0` | | UI widgets: 266 finds a widget by name (165 sites, the most used call); 262 and 263 set and get values (inferred) |
| 312, 313, 315, 358 | `0x1e56c0`, `0x1e5700`, `0x1e5770`, `0x1e57d0` | `(world 1–3, …)` | Query the track part of a physics world (at world offset `0xCE8`) |
| 394 | `0x167580` | `(out index, file, …)` | Creates a camera set from a file (`camera%d/name`, `camera%d/part`, …), up to 50 |
| 396, 397 | `0x16afb0`, `0x16b010` | `(set, …)` | Number of cameras in a set; name of camera `n` |
| 687 | `0x2f2bf0` | `(folder)` | Loads the `.dli` input plugins |
| 690, 693, 694, 700 | `0x2f3d30`, `0x2f4dd0`, `0x2f4ee0`, `0x2f3cd0` | | Controllers: data of controller `n` (1,920 bytes each), one axis, one button, number of controllers (inferred) |
| 703, 704 | `0x2f9630`, `0x2f9610` | `(key 0–255)` | Key pressed this frame; key down. See [Keyboard](#keyboard) |
| 705, 712 | `0x2f9710`, `0x2f9760` | | Mouse position and buttons; mouse movement (inferred) |
| 823 | `0x2fe4c0` | | Starts the game client and registers the client callback `0x16f970`, which raises game events 24–44 (see [game-events.md](game-events.md)) |
| 767 | `0x30a110` | | Starts the game server (inferred); the case also registers the server callback `0x16f6f0` (at `0x18ee29`), which raises game events 5–23 |

## Physics step

- Engine init (`0x1a8e00`) sets up physics with `0x1e36b0(2, 0x16f600)`: a fixed step of 2 ms (`0x622D18`), so 500 steps per second of simulated time, and a callback.
- There are three physics worlds of 24,928 bytes at `0x95A0A0` (index `1`–`3`). Each holds pools of vehicles of the engine's vehicle types; karts are one of them.
- `0x1e8a30(world, ms)` steps one world: as many 2 ms steps as fit in `ms`, and returns the rest, which the caller carries over.
- Each world is stepped from a different place:

| World | Stepped by | Holds |
| ----- | ---------- | ----- |
| 1 | the game client, in its network tick (client callback indices `20` and `21`, see [game-events.md](game-events.md#sources-of-game-events)) | the session's karts: game event 34 creates them here (engine call 479 with world `1`), and their handles are in the kart slots |
| 2 | the game server (server callback index `13`) | inferred: the server's copy of the session |
| 3 | the frame function, with the elapsed milliseconds; the rest is kept in `0x621B60` | one vehicle that game event 34 creates (handle in `0x66D14C`); what it is for is not known |

- In a session the client's tick (`0x302450`), once per frame, does three things in this order:
  1. It raises game event 24, which sets the controls.
  2. For every 30 ms of network time that has passed, it steps world 1 by 30 ms (callback index `20`) and raises game event 25.
  3. It steps world 1 by the remaining time (callback index `21`), so world 1 keeps up with real time.
- After each step, the engine checks every vehicle of the world. When the vehicle's simulated time has passed another 10 ms, it calls the callback `0x16f600(world, 0, vehicle handle, time in 10 ms units)`. The callback stores these four values (they are what engine call 952 returns) and raises game event 4, the telemetry tick.

Consequences (derived):

- Game event 4 runs per vehicle at 100 Hz of simulated time. `RunTelemetry`'s divisors (2, 5, 10) then give 50, 20 or 10 Hz.
- Game event 24, which sets the controls, runs once per frame, right before world 1 is stepped. A control set there holds for every 2 ms step of that frame.

## Unknowns

- The layout of the 7,520-byte setup buffer (490), and the 512 struct beyond the fields above.
- Whether a vehicle placed with 481 stays there in a session with other players, or the game server moves it back. Alone on track, it stays.
- Which point of the kart 481 places, 0.51 m along its forward axis from the matrix origin.
- Controls 501–511 and 516–523, and which vehicle pool belongs to replays or remote karts.
- Ids 888–923, and most ids of the render, effects, UI and sound blocks.
- The argument of game event 24, and the other network callbacks: which game events they raise and when.
- What `0x66361C` (engine call 688) marks.
- What bit 1 of a buffer's flags changes, and the second sound player (681–686).
- Whether a message sent with 822 reaches the server and the other players, and what the `flag` of 841 means.
- How `0x1c300` computes the on-track camera, and what the player's camera choice changes in it.
- Whether the engine smooths throttle and brake on their way up, as it does on the way down to idle.
