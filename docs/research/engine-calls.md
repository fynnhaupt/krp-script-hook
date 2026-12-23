# Engine calls

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays) and of an export of the same database, and runtime checks where marked ([Runtime check: overriding the controls](#runtime-check-overriding-the-controls), [Runtime check: overriding the camera](#runtime-check-overriding-the-camera), [Runtime check: chat](#runtime-check-chat), [Runtime check: playing a sound](#runtime-check-playing-a-sound), [Runtime check: keyboard](#runtime-check-keyboard)).

What the ids of the engine dispatcher (`0x16fd90`, see [game-state.md](game-state.md)) do. This file is the index: [Subsystems by id range](#subsystems-by-id-range) names the file with the details of every id. The engine is used as an API here: this maps the calls, not the engine's internals.

Names are descriptive, not symbols from the game. "Inferred" marks a meaning read from what the code does, with no other confirmation. "Observed" marks what a runtime check showed, here or in the linked file. Everything else is read from the code.

## What a script can do with it

A script can send its own calls, and see or change the calls the game module makes. How to get there: [hook-points.md](hook-points.md#engine-dispatcher-pointer).

| Goal | Calls | Details |
| ---- | ----- | ------- |
| Drive the kart | 494–500 | [Where the controls are set](#where-the-controls-are-set) |
| Create and drive another kart | 479, 482, 494–500, 480 | [spawning-karts.md](spawning-karts.md) |
| Move, reset or hold the kart | 481, 482, 483 | [Placing a vehicle](#placing-a-vehicle), [vehicle.md](vehicle.md#place-reset-hold) |
| Read the kart's state | 512 | [The 512 struct](#the-512-struct) |
| Read or change the setup | 485–493 | [setup.md](setup.md#engine-calls) |
| Replace the camera | 176, 177, 393 | [Camera](#camera), [camera.md](camera.md) |
| Draw | 187, 235, 239–245 in 2D; 81–161 and 204–209 in the world | [rendering.md](rendering.md), [model-files.md](model-files.md) |
| Show a menu | 248–308 | [ui.md](ui.md#an-own-panel) |
| Play a sound | 651–686 | [Sound](#sound-651686) |
| Read keys, mouse and controls | 687–761 | [Keyboard](#keyboard), [input.md](input.md) |
| Write in the chat | 822 | [Chat](#chat) |
| Ask the track | 312–316, 346–348 | [track-files.md](track-files.md#asking-the-running-game) |
| Change the weather | 337, 369 | [effects-and-weather.md](effects-and-weather.md) |
| Pause | 834 | [game-state.md](game-state.md#pause) |
| Read and write files | 23–28, 38–60, 763–765 | [content-files.md](content-files.md#engine-calls) |

Rules:

- Call on the game's main thread.
- Pass as many arguments as the call takes: the engine reads them without a check. 38 without its size and 348 with one pointer too few closed the game (observed).
- Pass a `float` as a `double`, see [How the map was made](#how-the-map-was-made). A pointer to a `float` stays a pointer to a `float`.
- Most calls return `0` on success and `1` on failure. Calls that answer a question, such as 662, 703 or 835, return the answer.

## How the map was made

- The game module has 744 one-line wrappers at `0x159620`–`0x165110`, one id each; 714 of them have callers. The "sites" counts below are callers of the wrapper (calling functions, counted once per wrapper).
- Each id was followed through the jump table `jpt_14016FDFA` (`0x196d74`) to the engine function its case calls, and from there to the game functions that use it. The arguments come from the case, the wrapper and the call sites.
- Arguments are passed as variadic arguments, so a `float` arrives as a `double`. The game module's wrappers convert through `0x159640`.

## Subsystems by id range

The ids come in blocks, one per engine subsystem. The engine is shared with PiBoSo's other games, so some blocks belong to vehicle types that Kart Racing Pro does not have. "Used" counts the ids that the game module calls.

| Ids | Subsystem | Used | Sites | Details |
| --- | --------- | ---- | ----- | ------- |
| 0–61 | System: folders, files, time, ini and parameter files, reports (49–55 HTML, 56–60 XML), screenshots, clipboard, Steam, window | 56 / 62 | 673 | [content-files.md](content-files.md#engine-calls), [below](#other-calls-worth-knowing) |
| 62–80 | Render setup: aspect, VR, the world pass (66), options, sky, fog, ambient light, display modes (74–79) | 19 / 19 | 50 | [rendering.md](rendering.md), [below](#render-setup-6280) |
| 81–161 | Models: load, place, animate, repaint; overlays on the track's model | 65 / 81 | 183 | [model-files.md](model-files.md#engine-calls-81161) |
| 162–247 | Drawing: viewports, visor layers, views (176–179), lights, text, particles, strips on the ground, labels, reflections, shadows, 2D. 246 and 247 belong to the user interface: read an event, answer it | 64 / 86 | 194 | [effects-and-weather.md](effects-and-weather.md#engine-calls-162247-drawing), [rendering.md](rendering.md#2d-drawing), [ui.md](ui.md#events) |
| 248–308 | User interface: panels, widgets, lists, texts | 58 / 61 | 1,015 | [ui.md](ui.md#engine-calls) |
| 309–375 | Physics worlds: track, surface state, racing lines (360–368), weather (369), occluders (370), boxes (371–374). Most take a world index `1`–`3` | 64 / 67 | 160 | [physics-worlds.md](physics-worlds.md#engine-calls-309375), [track-files.md](track-files.md#asking-the-running-game) |
| 376–391 | Particle systems (376–385); water drops and wipers on a windscreen (386–391, not used by the game) | 8 / 16 | 16 | [model-files.md](model-files.md#engine-calls-376391) |
| 392–403 | Camera sets: the cameras of karts, helmets and track | 12 / 12 | 25 | [camera.md](camera.md#camera-sets) |
| 404–416 | Another vehicle type (inferred); 410–416 have no case | 0 / 13 | 0 | – |
| 417–422 | Contacts and hit records of a physics world | 5 / 6 | 14 | [physics-worlds.md](physics-worlds.md#contacts) |
| 423–478 | Another vehicle type (inferred) | 0 / 56 | 0 | – |
| 479–523 | Karts simulated on this machine | 43 / 45 | 101 | [below](#karts-479556), [vehicle.md](vehicle.md#engine-calls), [setup.md](setup.md#engine-calls) |
| 524–528 | Karts without physics, for drawing | 5 / 5 | 33 | [below](#karts-479556), [vehicle.md](vehicle.md#vehicle-pools) |
| 529–534 | Remote karts | 6 / 6 | 16 | [below](#karts-479556), [vehicle.md](vehicle.md#remote-karts) |
| 535–552 | Kart and part files, loaded once and shared | 18 / 18 | 42 | [below](#shared-kart-files-535552) |
| 553–555 | A data log in the vehicle | 0 / 3 | 0 | [replays.md](replays.md#the-karts-own-data-log) |
| 556–650 | Bikes | 0 / 95 | 0 | – |
| 651–686 | Sound: OpenAL, a track's `.ssc` and `.env` files (675–680), an Ogg player (681–686) | 35 / 36 | 111 | [below](#sound-651686), [game-sound.md](game-sound.md) |
| 687–761 | Input: devices, keyboard, mouse, head tracking, controls, bindings, force feedback, rumble, controller profiles | 73 / 75 | 168 | [input.md](input.md#engine-calls), [below](#keyboard) |
| 762–766 | Folder listing, protected files | 4 / 5 | 110 | [content-files.md](content-files.md#files-and-folders) |
| 767–821 | Game server | 52 / 55 | 103 | [below](#game-server-767821), [network.md](network.md) |
| 822–876 | Game client; search for servers in the local network (872–876) | 53 / 55 | 108 | [below](#game-client-822876), [network.md](network.md#client-calls) |
| 877–887 | Master server | 10 / 11 | 53 | [below](#master-server-877887), [network.md](network.md#master-server) |
| 888–895 | Trainer laps (`GHS`) | 8 / 8 | 14 | [effects-and-weather.md](effects-and-weather.md#engine-calls-888923-recordings), [replays.md](replays.md#trainers) |
| 896–923 | Replay recorder (`RPY`) | 28 / 28 | 81 | [effects-and-weather.md](effects-and-weather.md#engine-calls-888923-recordings), [replays.md](replays.md#the-recorder) |
| 924–951 | Plugins; 943 has no case | 27 / 28 | 50 | [plugin-interface.md](plugin-interface.md#callbacks) |
| 952 | Values of the current telemetry tick | 1 / 1 | 1 | [Physics step](#physics-step) |

The game module has no wrapper for 7, 8, 15, 84, 107, 111, 116–119, 128, 139, 140, 172, 173, 189, 190, 196, 197, 229–232, 234, 236, 243–245, 371, 372, 375, 384, 385, 404–416, 418, 423–478, 553–650, 743, 744, 782, 809, 846, 871, 878 and 943. It has a wrapper but no caller for 14, 36, 37, 91, 103, 104, 108, 123, 136, 166–169, 214, 215, 221, 272, 289, 297, 386–391, 481, 519, 683, 762 and 794. 14, 410–416 and 943 have no case and do nothing; 7, 8, 15 and 37 are empty. The others are there for a script to use, and the game never gets in its way: 371, 372, 553–555, 743 and 744 were tried and work (observed, see the linked files).

## Karts (479–556)

Vehicles are addressed by a handle. The engine resolves it with `0x1e90b0`; most functions here return `1` for an unknown handle and `0` on success. The game module keeps the handle of a kart's vehicle in its [kart slot](game-state.md#kart-slots) at offset `0x4`. All calls take the handle first, except 479, 524 and 529, which return one.

| Id | Engine function | Arguments after the handle | Does |
| -- | --------------- | -------------------------- | ---- |
| 479 | `0x1ce460` | 14, see [spawning-karts.md](spawning-karts.md#creating-479) | Creates a vehicle: allocates a 229,600-byte object and enters it in the handle table (`0x1e8fc0`). Argument 12 is the `id` that the kart's `.cfg` must have, or null for no check. The game calls it when a session builds its karts (`0x87260`, `0x8f2d0`); a script can create karts of its own with it (observed). The first placement must then be 482: 481 crashes the game (observed) |
| 480 | `0x1de140` | – | Destroys a vehicle. The game does not do this for a script's kart at the end of a session (observed), see [lifetimes.md](lifetimes.md#what-goes-stale) |
| 481, 482 | `0x1da1d0`, `0x1db110` | `float x, float z, float yaw, float y` | Place the vehicle; 482 also resets it. See [Placing a vehicle](#placing-a-vehicle) |
| 483, 484 | `0x1db4e0`, `0x1cdef0` | `int mode`; – | Hold the vehicle where it is; take it out of the simulation. 484 disables the kart's bodies and its collision and frees nothing: 512 then returns `1`, and `0` again after 481 (observed). See [vehicle.md](vehicle.md#place-reset-hold) |
| 485, 486 | `0x1dc5d0`, `0x1dbc00` | `setup, file` | Read a setup file (708-byte struct), write one |
| 487, 488 | `0x1dc2e0`, `0x1dc3d0` | `setup` | Write the setup into the vehicle; 488 also applies fuel, tyres, pressure, toe, camber and caster at once |
| 489 | `0x1db790` | `out setup` | Reads the vehicle's current setup, 204 bytes. See [setup.md](setup.md#setup-record) |
| 490 | `0x1dd600` | `setup or 0, out` | Reads the [kart description](setup.md#kart-description), 7,520 bytes: names of the parts and the range of every setup choice, not the setup itself |
| 491 | `0x1dd650` | `out, int set` | Reads fuel, tyres, brake bias and more, 164 bytes. See [vehicle.md](vehicle.md#reading-tyres-and-fuel-491) |
| 492, 493 | `0x1dd990`, `0x1dda60` | `int set`; `int set, float[12]` | Make a tyre set new; set its wear |
| 494 | `0x1ddc60` | `float` | Sets steering, clamped to −1…1 (object field `0x24D4C`); `+1` steers right (observed) |
| 495 | `0x1ddcc0` | `float` | Sets throttle, clamped to 0…1 (`0x24D50`) |
| 496 | `0x1ddd20` | `float` | Sets brake, 0…1 (`0x24D54`) |
| 497 | `0x1ddd80` | `float` | Sets front brake, 0…1 (`0x24D58`) |
| 498 | `0x1ddde0` | `float` | Sets clutch, 0…1 (`0x24D5C`) |
| 499 | `0x1ddf70` | – | Shift up: sets `0x24D60` to `1` |
| 500 | `0x1ddfa0` | – | Shift down: sets `0x24D60` to `-1` |
| 501–507, 509–511 | `0x1ddfd0` … `0x1e0c10` | | Shift lever, brake bias, radiator cover, wing, pushing, push start, starter, hands on airbox and radiator, gestures and looking. See [vehicle.md](vehicle.md#controls) |
| 508 | `0x1de0b0` | `int` | Tucking on or off (`0x24DA0`); limits the steering, see [Tucking](#tucking) |
| 512 | `0x1de480` | `out, int index` | Reads the vehicle's state, 5,716 bytes. See [The 512 struct](#the-512-struct) |
| 513 | `0x1e0db0` | `int slot, int kind, int samples` | Starts a running average that the 512 struct then holds. See [vehicle.md](vehicle.md#running-averages-513) |
| 514 | `0x1e03e0` | | Without a handle: reads the ids of the parts from a kart's `.cfg` (chassis, engine, tyres, driver) and from a bodywork's (front bumper, sidepods, rear bumper) |
| 515 | `0x1e0e50` | | Without a handle: checksums of a kart's and a bodywork's files, which the server compares |
| 516–523 | `0x1de260` … `0x1de3b0` | `int` | Driving aids: autoshift, brake help, traction help, unused, autoclutch, shift help, auto idle, new tyres on reset. See [vehicle.md](vehicle.md#driving-aids) |
| 524–528 | `0x1e04f0` … `0x1e0b90` | | Create, default setup, place the parts in a 512 struct, kart description, destroy, for karts without physics (pool `0x96C4C0`). Every kart slot has one, handle at `0x9EBC` |
| 529–534 | `0x21b4a0` … `0x21d2f0` | | Create from files, set and read the pose, destroy, set and read the setup, for remote karts (looked up with `0x1e91d0`). Handle in the kart slot at `0x8598` |
| 535–552 | `0x21d330` … `0x2211d0` | | See [Shared kart files](#shared-kart-files-535552) |
| 553–555 | `0x1dfc20` … `0x1dfd50` | | Start, read and count an unused [data log](replays.md#the-karts-own-data-log) |

Ids 494–498 are the kart's driver controls, as the game module sets them. The values the engine then applies are other fields of the vehicle object; they show up in the 512 struct and in `RunTelemetry`.

### Shared kart files (535–552)

A session with many karts loads every kart, part and driver file once. Each loader returns a handle; the next calls build vehicles from those handles instead of files. The client loads while it connects (`0x87260`) and the server when an event starts (`0xa8de0`); `0x31320` and `0xb1b90` free. 479 does not need them. With the files of `c_kf1`, all of them except 550 returned `0`, and so did 528 and 532 for the vehicles of 551 and 552 (observed, see [spawning-karts.md](spawning-karts.md#preload-calls-535552)). 550 is read only.

| Load, free | Engine functions | Load takes | Holds | Table |
| ---------- | ---------------- | ---------- | ----- | ----- |
| 535, 536 | `0x21d330`, `0x21d760` | `(out handle, file)` | A kart's `.cfg`; `type` must be `kart` | `0x622DE8` |
| 537, 538 | `0x21d780`, `0x21d870` | the same | A bodywork's `.cfg`: the ids of its front bumper, sidepods and rear bumper | `0x622DD0` |
| 539, 540 | `0x21d890`, `0x21e610` | the same | A chassis and its geometry | `0x622DF8` |
| 541, 542 | `0x21e630`, `0x21f040` | the same | An engine and its curves | `0x622DE0` |
| 543, 544 | `0x21f0a0`, `0x21f320` | the same | Tyres | `0x622DF0` |
| 545, 546 | `0x21f340`, `0x21f400` | the same | A driver: id, mass, box for the inertia | `0x622DD8` |
| 547, 548 | `0x21f420`, `0x21f5e0` | `(out handle, file, int kind)` | A bodywork part: kind `0` front bumper, `1` sidepods, `2` rear bumper | `0x622DC8` |

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 549 | `0x21f630` | `(kart, bodywork, out chassis, out engine, out tyres, out driver, out front bumper, out sidepods, out rear bumper)` | The part ids as text, as 514 reads them from the files. Either handle can be `0` |
| 550 | `0x21f770` | `(kart, engine, out setup, file)` | Reads a setup file for a loaded kart. The server uses it for the setup it prescribes |
| 551 | `0x221040` | `(out handle, kart, bodywork, chassis, engine, tyres, driver, front bumper, sidepods, rear bumper)` | As 524: a kart without physics |
| 552 | `0x2211d0` | `(out handle, int world, the same nine handles, text)` | As 529: a remote kart. The client creates it in world `1`, the server in world `2`. The text is the expected kart `id`: with another one the call fails, as for 479 |

### The 512 struct

Engine call 512 is `(handle, out, index)`. It clears 5,716 bytes and fills them from the vehicle object. If the kart is not in the simulation (the object's `int` at `229,264` is `0`), it returns `1` and leaves the zeros. Otherwise it sets `0x14` to `1`.

- All fields: [vehicle.md](vehicle.md#fields). Those of engine and drivetrain in detail: [engine-and-drivetrain.md](engine-and-drivetrain.md#telemetry-struct-512).
- Every kart slot holds a copy at `+0x85A4`, so a script rarely needs the call.
- The index picks one of three readers: `0` the client tick, `1` the pit, track and replay screens, `2` `RunTelemetry`. Three fields count since that reader's last call and are cleared by it: the averages of steering torque (`0x00`) and steer rate (`0x60`), and the last shift (`0xBC`). **A script should pass `-1`**, which takes nothing away from the game; see [vehicle.md](vehicle.md#the-index).

The fields used most:

| Offset | Content |
| ------ | ------- |
| `0x18` | 3×4 `float` matrix, rows 16 bytes apart: orientation in the first three columns, position in the fourth (`0x24`, `0x34`, `0x44`) |
| `0x58` | the steer value the engine applies |
| `0x64`–`0x6C`, `0x70` | velocity, speed |
| `0x74`–`0x7C` | angular velocity in radians per second |
| `0x8C`–`0x98` | throttle, brake, front brake, clutch as the engine applies them |
| `0xA4` | engine speed in revolutions per second |
| `0xB8` | gear |
| `0xC0` | fuel |
| `0xC4`, `0xC8`, `0xCC` | temperatures of cylinder, engine and water |
| `0xE4`–`0xF0` | bend of the chassis, 4 `float`s |
| from `0xF4` | four wheels, 188 bytes each: touches the ground (`+0x0`), surface (`+0x4`), and more |
| `0x139C` | distance driven, m. The game also takes the dirt on the visor from it |
| `0x13C0`–`0x13C8` | acceleration, averaged over 5 steps of 2 ms |

### Placing a vehicle

The vehicle object holds its pose in a 3×4 `float` matrix at `0x24CC0`, rows 16 bytes apart: orientation in the first three columns, position in the fourth (`0x24CCC`, `0x24CDC`, `0x24CEC`). The y axis points up, so the track lies in the x–z plane. The 512 struct copies this matrix (at its offset `0x18`).

Engine calls 481 and 482 take the pose as four `float` in the order x, z, yaw, y. The engine function receives them as `(handle, xmm1, xmm2, xmm3, stack)`.

- **x and z are the middle of the front axle.** The matrix lands about 0.51 m behind it (observed).
- `yaw` is in degrees: `0` looks along +z, `90` along +x (observed).
- `y` is only the height from which the ground is searched (`0x1e54f0`).
- A vehicle that was never placed needs 482 first, see [spawning-karts.md](spawning-karts.md#recipe).
- 481 clears motion and controls. It ends a hold by 483, and puts a kart that is in the pit or was taken out by 484 back into the simulation. Fuel, temperatures, damage, and dirt and wear of the tyres stay.
- 482 first resets fuel, temperatures, damage and the kart's time, and makes the bodywork whole again. The game calls it when the track or setup screen opens (`0x1243d0`, `0x12c880`, `0xda5b0`), with the start pose from the track data (`0x146730`). 481 has no caller in the game module.

Details: [vehicle.md](vehicle.md#place-reset-hold). Online, the server takes the pose the client reports and sends no correction, so all other players see such a jump ([observed](two-drivers.md#what-the-other-player-sees)). Offer it only when the player is alone, see [network.md](network.md#alone-or-online).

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
- The kart did not land exactly on x and z: the matrix position was 0.51 m off, both times, along the kart's own forward axis (the third column). That point is the middle of the front axle (observed later, see [vehicle.md](vehicle.md#place-reset-hold)).
- y was set by the ground probe: the kart appeared a few centimetres above the passed height and settled within a few frames.
- The motion was cleared: x and z stayed fixed for the first frames after each call.
- Nothing moved the kart back. It stayed at the new pose and rolled on slowly from there; the session went on normally until `RunStop`.

Not covered: sessions with other players.

### Where the controls are set

All calls to 494–511 and 516–523 come from one game module function, `0x91b20`, which handles game event 24. It does the following:

- It takes the local player's slot (`0x67AD10`) and the vehicle handle at slot offset `0x4`.
- It reads the kart description (490) and the current input: 32 `float`s at `0x6F7AA0`, which `0x371c0` fills from the controls, and engine calls 714, 717, 718. How a device value becomes a control: [input.md](input.md#driver-controls).
- It sets each control once (494–511), and the driving aids (516–523) from the player's `[aids]` settings at `0x66DE80`–`0x66DEA0`.
- Two rules of the server act here: with `0x67BA38` (no aids) set, 516, 517, 518 and 521 are not sent; with `0x67BA48` (no tucking) set, 508 is always `0` (both observed).

The engine raises game event 24 from its network layer, also in sessions without other players, because the game then runs a server for itself (see [network.md](network.md#alone-or-online)):

1. The engine's frame function `0x1aac80` calls `0x2fb2b0`, which calls `0x302450`, the client's tick.
2. When the client's state is `7` (in the session), `0x302450` calls its callback with `19` and the elapsed milliseconds.
3. The callback is `0x16f970`, which the game module registered through engine call 823. It turns `19` into game event 24, with the milliseconds as argument. `0x91b20` uses them only to move the brake bias (502) and the radiator cover (503) by 0.2 per second.

While the session is paused, none of these calls comes.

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
  - `0x24D50` and `0x24D6C` held the throttle that was sent. Throttle and brake are not smoothed either way, see [engine-and-drivetrain.md](engine-and-drivetrain.md#is-throttle-or-brake-smoothed).
- After throttle `1.0` was released, `0x24D6C` fell to `0`, then rose within about one second to about `0.216` and stayed there with the kart standing (the auto idle aid, engine call 522).
- With no input, the player's steering stayed at about `−0.03` to `−0.02`: an offset of the player's controller.
- The player noticed no input lag in the second run, where the keys were read in the frame. In the first run there was lag, which came from the 50 ms key polling.
- One frame took 179 ms, against a median of 6 ms. It came right as F10 was pressed. F10 is the Windows menu key, so this is likely the window's menu handling and not the hook (inferred).

### Tucking

The game module sends engine call 508 every frame while driving (`0x91b20`, through the wrapper `0x1603b0`): `1` while the axis or key of `CTRL_TUCK` is above `0.5`, else `0`. With the server's rule against tucking (`0x67BA48`) it is always `0`. The physics step (`0x1d6e00`) then works on these vehicle fields:

| Offset | Content |
| ------ | ------- |
| `0x24DA0` | the value of 508 |
| `0x24AC0` | `1` while the driver is tucked. Starts only with the steering inside ±0.1 and no other driver movement going on (`0x24AD8`, `0x24AE8`) |
| `0x24AC4` | progress: rises by 1.2 per second up to `1`, falls by 2.1 per second. It keeps falling below `0`, so it means something only while `0x24AC0` is set |

While tucked, the part of the steering beyond ±0.1 is multiplied by `1 - progress³`, so the steering ends up limited to ±0.1. Clutch and front brake are set to `0` (derived).

Runtime check (2026-12-22, `release14`), with the probe overriding 494 and 508 while driving straight:

- With 508 at `1` and `0x24AC0` at `1`, a steering of `-0.3` arrived at `0x24DC0` as `-0.1`; with 508 at `0` it arrived as `-0.3`.
- In a run where `0x24AE8` was `1`, tucking did not start. That is the head looking to a side, here from a wheel whose axis at rest turned the driver's head. It keeps tucking from starting from an amount (`0x24AEC`) of `0.1` on (`0x1d6e00`, read).
- With the head straight, `0x1364` of the 512 struct followed 508 for the player's kart, standing and at 8 m/s, and in the slot of a simulated driver who sent it. Turning the wheel to 0.5 didn't end it. The probe overrides 508 with `0` from the start, so `tuck off` comes first (observed 2026-12-23).
- The player's wheel, untouched, sent `1` in some runs and `0` in others. A plugin that drives by itself must override 508 too: without that, the kart missed the test track's first bend and hit the wall.

## Camera

The engine draws a view with a camera that the game module hands it each frame. The game module computes that camera itself. How it does so, and what the player can choose: [camera.md](camera.md).

### Views (176–179)

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 178 | `0x2a7d00` | `(out view)` | Creates a view: takes a free slot of 12 and returns its number, `1`–`12` |
| 179 | `0x2a7dc0` | `(view)` | Frees the slot |
| 177 | `0x2a7e40` | `(view, camera)` | Copies 16 `float`s from `camera` into the slot: the camera matrix |
| 176 | `0x2a7e10` | `(view, fov)` | Stores the field of view in degrees, a `float` (as `double`, see [How the map was made](#how-the-map-was-made)) |

The slots are 228 bytes each, at `0x96E980`: `+0x0` in use, `+0x4` field of view, `+0x60` camera matrix. Call 163 `(viewport, view)` connects a view to a viewport; see [rendering.md](rendering.md#camera) for both, and for turning a point in the world into one on the screen.

The camera matrix has the same layout as the kart's (see [Karts](#karts-479556)): three rows of rotation and position, the position in elements 3, 7 and 11, and a last row of `0 0 0 1`. `y` is up.

### Where the camera comes from

| Screen | Sent by | View kept at |
| ------ | ------- | ------------ |
| On track alone (`mtrack`) | `0x121100`, the callback of the panel `testing_hud` | `0x572364` |
| On track in multiplayer (`mtrackm`) | `0x125380`, the callback of the panel `idd_multi_hud` | `0x5723E4` |
| Replay | `0xf7390`, the screen's frame function | `0x568284` |
| Pit | `0xb8300`, called while the panel `idd_home` draws (`0xb8840`) | `0x563020` |
| Home and kart viewer | `0x115c60` | `0x569DDC` |

`0x1243d0`, `0x12c880`, `0xb8cb0` and `0x115390`, which open these screens, send 176 once as well.

- **On track**, the camera comes from `0x1c300(slot + 0x85A4, …, out)`, for the local player's slot. The matrix at `out` goes out with 177 and the `float` at `out + 0x40` with 176. A copy of the matrix stays at `0x66C838`. All of this runs while the engine draws the user interface, after game event 1; see [hook-points.md](hook-points.md#main-loop).
- **In a replay**, the camera comes from engine call 393.

Camera sets (392–403) hold the cameras that a kart, a helmet and a track define: 394 loads a set, 398 gives it the kart's pose, 393 computes one of its cameras. `0` is the first group of trackside cameras whose surface fits, then come the track's groups, the kart's cameras and the helmet's. All calls and numbers: [camera.md](camera.md#camera-sets).

### Runtime check: overriding the camera

Runtime check (2026-12-21, `release14`; Steam's `kart.exe`, not the unpacked executable). The method:

- A test `.dlo` plugin replaced the engine dispatcher pointer with a trampoline, as in [Runtime check: overriding the controls](#runtime-check-overriding-the-controls).
- On 177, the plugin logged the matrix. While F6 was on, it overwrote the matrix with the one captured when F6 was pressed.
- On 176, it logged the value. While F7 was on, it sent half of it.
- The session was alone on track, followed by a replay.

Observed:

- Only view `1` was used, on track and in the replay. Both calls came every frame.
- On track, the camera stood about 9–12 m above the track and followed the kart. The field of view was 65 while driving (the default of the cockpit camera), 75 for a short while (the chase camera's fixed value), 60 in the menus and 80 while the track loaded.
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

`0x7e880(name, text, colour)` adds an entry, and every chat line the player sees goes through it. In multiplayer, the panel `idd_multi_hud` (`0x125380`) shows the newest three lines for 5 s each (`ID_CHAT1`–`ID_CHAT3`).

### Sending and receiving

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 822 | `0x2ffb50` | `(text, to)` | Queues a chat message (network message `29`) for the server: to everyone with `to` `-1`, otherwise to the client with the id `to` |
| 841 | in the case (`0x1927cb`) | `(message, out from, out private, out text)` | Reads a received chat message. `from` is a client id, or `-1` for the server |

A client id is not a race number. The [player list](network.md#player-list) at `0x672CA0` has both the ids and the kart slots, which hold the race numbers. It lists the other clients only; the player's own id is at `0x67ACE4`.

- **Sending.** What the player types goes to `0x7dbf0`. It adds the line to the player's own history first, with the player's name (`0x67ACE8`) and colour (`0x67AD1C`). Then it handles the text:
  - A text starting with `!` is a [server command](network.md#chat-and-commands), such as `!start final` or `!yes`.
  - `@name text` and `@#number text` go to one player, by name or race number.
  - Any other text is sent to everyone with 822.
  - When the server has disabled chat (`chat_disabled`), it sends nothing.
- **Receiving.** The server passes a message to everyone but its sender. Game event 29 (`0x8e2d0` → `0x7e9b0`) gets it with 841 and adds it to the history:
  - From the server, with no name: red (`0xFF`), or light red (`0x7F7FFF`) when it is private.
  - From a player: the name and colour from the player list. A private message has the name in brackets and is grey (`0x7F7F7F`).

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

This matches the code: the sender's client shows its own message itself, and the server does not send it back. That the server gets it was checked later: engine call 803 came once for each message (observed, see [network.md](network.md#runtime-check)).

Between two games on one PC (observed, see [two-clients.md](two-clients.md#runtime-check-2026-12-22-release14)):

- A client's message reaches the server, but the server drops it while chat is off there (`0xE066B4` is not `0`). 822 returns `0` either way.
- A message that the server sends with 802 raises 841 in the client.

## Sound (651–686)

The engine wraps OpenAL in buffers, which hold samples, and sources, which play a buffer. Both are addressed by handles. Most calls return `1` for an unknown handle and `0` on success. What the game plays when, the sound files of karts and tracks, and OpenAL itself: [game-sound.md](game-sound.md).

### Volume and start

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 651 | `0x2e9530` | `(gain)` | Master volume, 0–1 |
| 652 | `0x1a9580` | | Starts OpenAL, with the settings of `[SOUND]` in `kart.ini`. The game sends it once |
| 252 | `0x262480` | `(gain)` | Volume of the user interface's sounds, which the engine plays by itself |

### Buffers

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 666 | `0x2ea4c0` | `(count, out handles)` | Creates buffers |
| 667 | `0x2ea550` | `(count, handles)` | Deletes buffers; stops the sources that use them |
| 668 | `0x2ec210` | `(file, buffer, flags)` | Loads a WAV file (`RIFF`, `fmt `, `data`; PCM with format tag 1, 8 or 16 bit, mono or stereo) into a buffer. A buffer can be filled only once: a second load changes nothing and still returns `0` |
| 669, 671, 670 | `0x2ec2d0`, `0x2ec410`, `0x2ec3c0` | | Load a WAV file into memory once; fill a buffer from it with `flags`; free it |

The `flags` of a buffer:

- Bit 0: the sound plays at its set gain wherever the listener is (`0x2e9d20`).
- Bit 1: 653 and 663 act at once instead of at the next sound update, and the source gets no reverb. 653 then drops a sound whose gain is below 0.001 (`0x2eaab0`; observed).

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
| 659 | `0x2eae30` | `(source, pitch)` | Pitch, `1.0` is normal (observed) |
| 660, 661 | `0x2ead70`, `0x2eadd0` | `(source, x, y, z)` | Position; velocity, for the Doppler effect |
| 656, 657 | `0x2eacb0`, `0x2eacf0` | `(source, value)` | Reference distance and rolloff factor |

Without bit 0, a source's gain falls off with distance like OpenAL's clamped inverse distance model: `gain × ref / (ref + rolloff × (max(d, ref) − ref))` (`0x2e9d20`).

OpenAL has only a limited number of voices. The sound update (`0x2ebe10`, from the frame function) sorts the sources by their current gain and gives the voices to the loudest. A source that is not looped is marked stopped when it has finished or lost its voice. Below a gain of 0.001 it waits instead, and 662 keeps returning `1` (observed).

### Listener

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 672 | `0x2ea440` | `(x, y, z)` | Listener position |
| 673 | `0x2ea480` | 6 floats | Listener orientation: the forward vector, then the up vector |
| 674 | `0x2ea460` | `(x, y, z)` | Listener velocity; the game passes the camera's |

All three come from `0x7d3f0(camera matrix)`, which the track screens, the replay and the pit call with the matrix they send with 177 (see [Where the camera comes from](#where-the-camera-comes-from)). So the listener is at the camera. A script that replaces the camera through 177 does not move the listener; it has to replace the arguments of 672, 673 and 674 as well (observed, see [script-camera-and-panels.md](script-camera-and-panels.md#the-sound-listener)).

### Files with several sounds, and music

| Ids | Does | Details |
| --- | ---- | ------- |
| 675–678 | Load, free, start and stop the looped sounds along a track (`.ssc`) | [game-sound.md](game-sound.md#track-sounds-idssc) |
| 679, 680 | Load and free a track's rooms with reverb (`.env`) | [game-sound.md](game-sound.md#reverb-idenv) |
| 681–686 | Open, play, pause, set the gain of, ask and close an Ogg stream. The game plays its menu music with it | [game-sound.md](game-sound.md#music-681686) |

### Runtime check: playing a sound

Runtime check (2026-12-21, `release14`; Steam's `kart.exe`, not the unpacked executable). The method:

- A test `.dlo` plugin replaced the engine dispatcher pointer with a trampoline.
- On every 256th engine call, on F6 or F7, it called the original dispatcher with 666, 668, 664, 658, 654 (gain `1.0`) and 653. It loaded a 0.5 s, 880 Hz, 16-bit mono WAV file from an absolute path, with `flags` `1` (F6) or `3` (F7).
- It logged the results and the playing state (662) for 2 s.

Observed:

- Every call returned `0`. The handles counted up from buffer `74` and source `131`, after the game's own.
- The player heard the tone each time. F6 and F7 sounded the same (bit 1 changes only when the sound starts, and the reverb).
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
- 688 sets `0x66361C`: `1` while the pause menu of a session without other players is open. The engine then leaves the mouse stick and the head tracking alone; see [input.md](input.md#the-pause-flag-0x66361c).
- **The game's own controls do not use these tables.** They read DirectInput's buffer at `0x979528`. Text fields and the other devices: [input.md](input.md#devices).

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
- **The flag `0x66361C`.** It was set for 1.5 s after Esc on the track, which opens the pause menu.

So a script that reads keys through 703 and 704 gets nothing while the player types in the chat or works in another window. A key held when the window loses the focus stays down until it comes back (derived).

## Render setup (62–80)

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 62 | `0x26bb60` | `(int option)` | Aspect of the screen, with the user interface's and the mouse's |
| 63 | in the case | – | Returns the VR system: `0` none, `1` Oculus, `2` OpenVR |
| 64 | `0x26bb70` | `(int on)` | VR: `1` stereo with the interface on a panel, `0` one flat picture (observed), see [rendering.md](rendering.md#vr) |
| 65 | in the case | – | VR: passes a reset to the headset's library; 719 sets the zero of yaw and place (observed) |
| 66 | `0x2b4f40` | `(int time in ms)` | Draws the world, see [rendering.md](rendering.md#the-world-pass-call-66) |
| 67 | `0x26b7d0` | `(options)` | Sets the [render options](rendering.md#render-options) |
| 68 | `0x2b8860` | `(folder)` | Opens the texture cache in a folder. The game does it once at the start, with `textures\` in its cache folder |
| 69–73 | `0x26b500` … `0x26b760` | | Sky, ambient light, fog, lighting of the track, see [rendering.md](rendering.md#lighting-fog-and-sky) |
| 80 | `0x272ad0` | `(matrix, float)` | In VR: places the panel with the user interface in the world; the second is its width in metres (observed) |

**Display modes (74–79).** The dialog with the graphics settings (`0x10a630`) fills its lists with these. They are read, not observed. The engine's own list of modes is behind the pointer `0x624848`, with its length at `0x6248DC`: 20 bytes each, starting with width, height, colour depth and refresh rate as `int`.

| Id | Engine function | Arguments | Gives |
| -- | --------------- | --------- | ----- |
| 74 | `0x273a50` | `(out width, out height, out or 0, out or 0)` | The current size (`0x976C00`, `0x976C04`), and two values of the graphics setup (`0x27ef00`): `0x976BE0`, the multisampling, and `0x62496C`, `1` for full screen (both inferred). In a window: 1280, 720, 0, 0 (observed) |
| 75 | `0x273a80` | `(out count)` | Number of different sizes |
| 76 | `0x273b10` | `(out sizes, int most)` | The sizes, width and height as two `int`. The game asks for at most 50 |
| 77 | `0x273bd0` | `(width, height, out count, out int[])` | Colour depths for a size |
| 78 | `0x273c70` | `(width, height, depth, out count, out int[])` | Refresh rates for a size and depth |
| 79 | `0x275d80` | `(out float)` | Strongest anisotropic filter of the graphics card, `1.0` without support |

## Game server (767–821)

The server runs in the player's own game as well, whenever he is not a client of another one (see [network.md](network.md#alone-or-online)). `client` is a client id. An `entity` is a client's kart in the network. The server's list of clients is at `0x4104C0`. Everything here is read, not observed, unless marked.

**Start, state, end**

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 767 | `0x30a110` | 21, among them the server's name (first), whether a password is needed (second) and the most clients (sixth) | Starts the server and registers its callback `0x16f6f0`, which raises game events 5–23 |
| 818 | `0x30a1a0` | 7 | Starts a server that mirrors another one, on a dedicated server (`0x37dd0`) |
| 773 | `0x309b70` | `(out error)` | Why the start failed, `0` if it did not (`0` observed) |
| 774 | `0x309b90` | `(out state, out reason, out part, out code)` | The mirroring server's connection to the other: `0` none, `1` connecting, `2` connected, `3` in the session. The rest as for 828. **A normal server gives `3` too** (observed), so this doesn't tell whether a server mirrors another |
| 771 | | – | Stops the server: game event 14 comes, the state `0x9954A4` goes from `3` to `0`, and a dedicated server's process runs on (observed) |
| 772 | `0x309e90` | `(settings, size)` | Starts the event again with new settings and keeps the connections. The new conditions and temperature were used. The players leave the session (client state `5`) and load again after they confirmed their kart, which makes call 833 (observed). **Crashes the game of a player who is on track, and the server if the track is unknown**, see [server-scripting.md](server-scripting.md#starting-the-event-again) |
| 811 | `0x303680` | – | Announces the server to the master server. A hook that drops the call [keeps the server private](dedicated-server.md#a-hook-through-a-launcher) (observed) |
| 812 | `0x303690` | `(out text)` | The server's name (observed) |
| 821 | `0x303620` | `(out clients, out most, out int)` | Number of clients, the limit, and whether a password is needed: `0x9A2228`, which the login checks before it compares the password (`0x304340`). `1`, `2`, `1` with one guest (observed) |

**Settings and data for the clients**

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 775 | `0x3031f0` | `(out settings)` | The [event settings](network.md#event-settings), 536 bytes (observed) |
| 776 | `0x303210` | `(out data)` | Data of the challenge. The game asks only in session mode 4 |
| 777 | `0x303230` | `(out int)` | The rating class a client needs; `0` without one (observed) |
| 787 | `0x3035c0` | `(data, 336)` | Sets the client's part of the event settings, which 829 reads |
| 788 | `0x3035f0` | `(data, size)` | Sets the long information for the server list: track, layout, checksums, entries, licences |
| 789 | `0x303650` | `(data, size)` | Sets the short one, and sends both to the master server |
| 785 | `0x305900` | `(data, size)` | Adds an item to the list that every client gets: track (`0`), karts (`1`), bodyworks (`2`) with their checksums. The client reads it with 848 and 849 |
| 786 | `0x3059a0` | `(data, size)` | The same for admins: settings (`0`), tracks (`1`), categories (`2`). Read with 850 and 851 |

**Clients**

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 778 | `0x3097d0` | `(client, out data)` | A client's login data. **It writes 464 bytes** for a normal client (observed); the function copies as much as the client sent, or what 779 set. The game itself passes 656 bytes of room |
| 779 | `0x309820` | `(client, data, size)` | Sets the login data that the other clients get, which 843 reads |
| 780 | `0x309870` | `(client, out data)` | The login data that came with the wish to drive, 464 bytes (game event 12). Without such a wish it returns `0` and writes nothing (observed) |
| 781 | `0x3098c0` | `(client or 0, data, size)` | Sets the checksums that a client must match; `0` for all |
| 782 | `0x309930` | `(client, int, list)` | Asks a client for a data check, at a random time within 30 s. Never called |
| 809 | `0x303ee0` | `(client, out reason, out, out)` | Why the server dropped the client (client `+0x11C8`, set by `0x303f40`). Reasons as in the [table of network.md](network.md#client-events): here 1 timeout, 2 internal, 3 game data differs, 4 removed by 808, 5 removed by a poll; the other two values depend on the reason, for 3 one is the block's number (inferred). Never called. For a client in good order it gives `0`; in the same tick as 808 it gives `4`, `0`, `0`, so a script can read the reason in game event 10; later it returns `1`, because the client is gone (observed) |
| 783, 784 | `0x3057e0`, `0x305840` | `(client, out count)`; `(client, index, out data, out size)` | The client's own list of checksums (game event 9): 50 items, the first with 19 bytes. An index past the end returns `1` (observed) |
| 800 | `0x309ac0` | `(client, out kind, out size, out data)` | Data that a client sent with 840 (game event 20): `1` and `32` for tyre wear. Returns `1` before that (observed) |
| 801 | `0x309b30` | `(client, out int)` | `1` while the player is away, as his client reports with 837 (observed) |
| 807 | `0x309d30` | `(client, int may vote, int vote)` | Sets whether a client may vote in the running poll, and its vote |
| 808 | `0x304170` | `(client, int ban)` | Removes a client; with `1` his [address is banned](network.md#bans) (both observed) |
| 810 | `0x304190` | `(client)` | Makes a client an admin of level 2 (console command `admin`). 831 on his side goes from `0` to `2` (observed) |

**Karts and track surface**

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 796, 797 | `0x303720`, `0x303b40` | `(out entity, client)`; `(entity)` | Creates and removes the entity of a client's kart |
| 793 | `0x303870` | `(entity, out active, out valid, out, out state, out float[3], out float[3])` | A kart's state as its client sent it. The client has the same as 857. The state is 788 bytes. Returns `1` for an unknown entity (observed) |
| 794 | `0x303980` | `(entity, active, int, state)` | Sets a state. Never called. With `active` `0` for a driver's kart, 793 said active again within a tick or so, but not valid, for all the 2.8 s it was watched, although the driver was on track (observed) |
| 795 | `0x303ac0` | `(entity, out size, out data)` | A kart's static data (game event 18), 708 bytes (observed) |
| 798 | `0x303cc0` | `(int)` | In a rolling start: the place of the leading kart along the track, as a part of its length times 2³¹; `0` for none. All clients get it, see 861. The server writes it anew every tick: a script's value arrives only if a hook drops the game's own calls (observed) |
| 768 | `0x302e80` | `(min, max, types, ranges, count)` | Sets how a kart's state is packed for the network. The function does not use the first two |
| 769 | `0x302ee0` | `(layer, grid, across, along, bytes per cell, block across, block along, 2, layer)` | Registers a grid of the track surface that the network keeps the same everywhere. Layers: `0` rubber, `1` marbles, `2` wetness of the whole track, `3` wetness, `4` deformation; see [effects-and-weather.md](effects-and-weather.md#the-grids) |
| 770 | `0x3031a0` | `(layer, out data)` | A pointer to the block of a layer that came in last (game events 19 and 22), 8 bytes, not the block itself (observed) |

**Messages, chat, polls**

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 790, 791 | `0x3055f0`, `0x305690` | `(kind, sub, data, size)`; `(client, kind, sub, data, size)` | Send a [session message](network.md#session-messages) to all; to one client |
| 819 | `0x309d90` | `(out kind, out sub, out data)` | Reads a session message of the mirrored server (game event 23). **Never call it on a server that mirrors none:** the size is then `-8`, and the server ends with a damaged heap (observed) |
| 792 | `0x303530` | `(data, size)` | Sends a lap or result to the master server. Returns `1` if the server is not announced (observed) |
| 820 | `0x309dd0` | `(int, data, size)` | Sends results of a challenge to the mirrored server |
| 799 | `0x309a40` | `(client, out command, out data)` | Reads a command (game event 17; observed). `client` is `-1` after a poll (observed) |
| 802 | `0x309c00` | `(text, client)` | Sends a chat message from the server, at most [99 bytes](server-scripting.md#when-a-message-arrives); `-1` for all. Raises game event 16 on the server as well. Returns `0` also for a client that isn't there (observed) |
| 803 | `0x305ab0` | `(out from, out to, out text)` | Reads a chat message (game event 16; observed) |
| 804, 805 | `0x305b00`, `0x305b40` | `(file)`; `(text)` | Opens the chat log; adds a line. 804 returns `1` if a chat log is open already (observed) |
| 806 | `0x309ce0` | `(out client, out kind, out command, out size, out data)` | The poll that a client wants to start (game event 15), and later the last one (observed) |

**Live feed and remote admin.** Observed; messages, protocol and how to stop the feed: [result-exports.md](result-exports.md#live-feed)

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 813 | `0x3065f0` | `(0, port, password)` or `(1, flags, path)` | Starts the live feed over UDP or into a file. Port `0` is the game's plus 10. Flags: `1` positions, `2` contacts between karts, `4` (with `2`) also with walls. Returns `1` if the feed is already on or the file can't be opened |
| 814 | `0x3066e0` | `(out state, out flags)` | State `1` waiting, `2` sending, and the flags in use. Returns `1` while the feed is off |
| 815, 816 | `0x306c70`, `0x306d80` | `(data, size)` | Send a record: 815 for `MSG`, 816 for `DATA`, the classification and positions. Return `1` while the feed is off or before the tool's `START`. **Keep a record at 1,300 bytes or less:** over UDP, 1,450 bytes blocked the feed with 815 and hung the game with 816 |
| 817 | `0x307230` | `(port, password)` | Starts the [remote admin](result-exports.md#remote-admin). Port `0` is the game's plus 20. Call it once: a second call with the same port breaks it, although it returns `0`; one with another port works |

## Game client (822–876)

[network.md](network.md#client-calls) describes 822, 823, 828–831, 834, 835, 837–839, 841–843, 852, 853, 855–859 and 862–866. 822 and 841 are also [above](#chat). The others, read unless marked observed:

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 844 | `0x300590` | `(out data)` | The player's own login data as the server took it, 464 bytes (the call was seen while joining) |
| 833 | `0x300a90` | `(data, 464)` | Sets the player's login data. The client can only log in after that (`0xc65f0`) |
| 825, 826 | `0x2fe6e0`, `0x2fe940` | as 768 and 769, with `1` and `256 + layer` at the end | The same for the client. 826 also works off the blocks that came in before |
| 827 | `0x2febb0` | `(layer, out pointer)` | A pointer to the block of the track surface that came in last (game event 41), 8 bytes (observed) |
| 848, 849 | `0x3006e0`, `0x300720` | `(out count)`; `(index, out data, out size)` | The server's list of tracks, karts and bodyworks with their checksums, from 785: 51 items, the first with 13 bytes. An index past the end returns `0` too and writes nothing (observed) |
| 850, 851 | `0x300860`, `0x3008a0` | the same | The list for admins, from 786. 850 gave `0` for a guest without rights (observed) |
| 845 | `0x3005b0` | `(data, size)` | Sets the checksums of the track and the player's kart |
| 847 | `0x300640` | `(data, size)` | Adds the checksum of one kart or bodywork |
| 824 | `0x2febd0` | – | The loading is done: sends what 845 and 847 collected |
| 846 | `0x3005e0` | `(int count, up to 8 int)`, as one array | Inferred: the answer to a data check. Never called |
| 870 | `0x2fe490` | – | Leaves because the game data differs: 828 then gives reason 7, and the server raises event 10 at once (observed) |
| 836 | `0x300090` | – | Ends the client: raises game event 44 and frees everything. Client state `0`, the plugins get `EventDeinit` and `RaceDeinit`, and a connected server raises event 10 at once (observed). Called by a script while on track, the game stopped answering after it (observed once); while loading it went on. The game then stops its own server with 771 |
| 871 | `0x2fee70` | `(out reason, out int)` | The two values the server sent when it ejected the player (game event 38): `4` and `0` after 808 (observed). The second is the second `int` of that message (`0x31`); nothing else in the game uses it (read). Never called |
| 854 | `0x2fee20` | `(out text)` | The server's welcome text, which the game shows in the chat (observed) |
| 832 | `0x3009e0` | `(settings, 536)` | An admin sends new event settings to the server, which starts the event again with them. From a player without rights nothing changed (observed) |
| 840 | `0x2ffc10` | `(kind, data, size, client)` | Sends data to another client, or to the server with client `0`; also [data of a script](network.md#data-of-a-script). Kind `0` is a setup (840 bytes). Kind `1` sends the wear of the tyre set in use to the server (32 bytes; observed with zeros, server event 20) |
| 860 | `0x3003a0` | `(entity, 708, setup)` | Sends the setup of the player's kart to the server. The others read it with 858. Server event 18 followed (observed) |
| 861 | `0x300450` | `(out int)` | The value of 798, which the screen uses in a rolling start (`0x125380`). Arrived unchanged (observed) |
| 867 | `0x300d50` | `(poll, out yes, out no, out approved)` | The result of the last poll. Returns `1` while it runs or if there was none; `1`, `0`, `1` after one yes (observed) |
| 868 | `0x300d90` | `(out int)` | Milliseconds since the last tick of 30 ms. The game asks once per frame, before anything else; see [hook-points.md](hook-points.md#candidates) |
| 869 | `0x300da0` | `(out int)` | Milliseconds that world 1 is ahead of the last tick |

**Servers in the local network.** Only while the game searches:

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 872, 875 | `0x2fdb10`, `0x2fdfa0` | – | Opens and closes the search |
| 873 | `0x2fdb60` | – | Empties the list and searches (again) |
| 874 | `0x2fdba0` | – | Returns `1` while searching |
| 876 | `0x2fdfe0` | `(int first, out records, int most, out count)` | The servers found, 472 bytes each |

### Runtime check: server and client calls

Runtime check (2026-12-22, `release14`; a [dedicated server of our own with a hook inside](dedicated-server.md#runtime-check-a-hook-inside-2026-12-22-release14), one guest with the probe, both on one PC). An independent check repeated most of it, also on a server without a password, where the third value of 821 was `0`. Every call was made on the main thread, with the expected result written down first where there was one. Behind each result buffer lay 8 KB of marked memory, which shows how much a call really writes.

- **Wrong before:** 778 was thought to write 124 bytes. A buffer of that size damaged the heap, and the server ended within a second, twice, at a harmless later call. The third number of 821 and the second argument of 767 are the password flag, not the booked places. 770 and 827 give a pointer, not the data. 852 takes the login data and its size.
- **Poll.** The guest's `!track reset` started one. 864 on his side gave "may vote" and "yes" before he had voted, so the starter's vote counts as yes. After the time was up 867 gave one yes, no against, approved, and the server raised event 17 with client `-1` and command `4`. A second poll right after was refused with the game's message to wait.
- **Rights.** After 810 the guest's 839 with command `4` was run at once, and his 832 started the event again with other conditions. Before 810, 832 changed nothing.
- **Joining** makes these client calls, in this order: 823, 848, 844, 825, 826, 845, 847, 824, 854 (first call of each).
- **Server events in a session** for one guest: 8 (wants in), 11 (starts loading), 9 (checksums), 18 (setup).

Not covered: 807, 838, 846 and 862 with kinds `1` and `2`, whitelist, anything that needs two guests (840 with a setup, 779, 843 of another player).

## Master server (877–887)

Read, not observed.

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 877 | `0x2f9a30` | `(address)` | Adds an address, up to 10. They come from `[master]` in `kart.ini` |
| 878 | | | Never called |
| 879, 884 | `0x2fd640`, `0x2fd7f0` | `(int kind, text, text, text, data, size)`; – | Logs in; logs out |
| 880 | `0x2fd780` | `(out state, out error, out text)` | `0` not logged in, `1` logging in, `2` logged in |
| 881 | `0x2fc5c0` | `(int)` | Asks for the list of servers |
| 882 | | – | Returns `1` while the list comes in |
| 883 | `0x2fc630` | as 876 | The servers |
| 885 | `0x2fd900` | `(out 9 bytes)` | The player's licence id |
| 886 | `0x2fd930` | `(out int[2])` | The player's rating values |
| 887 | `0x2f99c0` | `(id, text)` | Returns `0` if the text is that licence id |

## Other calls worth knowing

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 0, 1, 2 | `0x1ab5b0`, `0x1ab5e0`, `0x1ab660` | `(out path)` | The default folders for user data, mods and cache. The folders in use are at `0x66D200`, `0x66D304` and `0x66D408` |
| 12, 13 | `0x1a7ae0`, `0x1a7cb0` | `(text)`; `(file)` | Writes a line into the dedicated server's window and log file; opens that file |
| 17, 18 | `0x2ca1f0`, `0x2ca1b0` | 17: `(out double)`; 18: not checked | Random number, as `double` 0…1 and as `int`. 17 without its pointer is an access violation (observed) |
| 20, 21, 22 | `0x1a9d70`, `0x1a9db0`, `0x1a9df0` | `(int on, int corner)` | Show the frame rate, the game's version and render statistics on the screen. The game sends 20 and 21 every frame; 22 stays (observed) |
| 23–27 | thunks | | `mkdir`, `rmdir`, `remove`, `rename`, `access` |
| 29, 30 | `0x1a8c90`, `0x1a7860` | `(folder)` | Saves a screenshot; 30 in high resolution, with the size from `[hrs]` in `core.ini` |
| 31 | `0x1a7a20` | `(text)` | Copies text to the clipboard |
| 32, 33, 34 | `0x1ab210`, `0x1ab260`, `0x1ab340` | | Current time; date and clock time from it |
| 38 | `0x2e7d80` | `(file, section, key, out text, int size)` | Reads a text from an ini file. The size of the buffer is required, and the rest of it is filled with zeros |
| 39, 40 | `0x2e80e0`, `0x2e8030` | `(file, section, key, out)` | Read an `int`, a `float` |
| 41, 42, 43 | `0x2e8150`, `0x2e8770`, `0x2e87f0` | `(file, section, key, value)` | Write a text, an `int`, a `float`. Each rewrites the whole file |
| 44, 48 | `0x1bb2d0`, `0x1bbc80` | `(out handle, file)`; `(handle)` | Opens a parameter file (keys like `chassis/id`), at most 10 at once; closes it |
| 45, 46, 47 | `0x1bb790`, `0x1bb940`, `0x1bbb90` | `(handle, out, key)` | Reads a text, an `int`, a `float`. Pass the finished key, without formats and of at most 111 characters |
| 49–55, 56–60 | `0x16d2b0` … `0x1abf70` | | Write an HTML page; an XML file (observed). Arguments: [content-files.md](content-files.md#report-writers); order and pitfalls: [result-exports.md](result-exports.md#own-reports-through-the-engine) |
| 257 | `0x25ae60` | `(key, out text)` | The translated text for a key, up to 2,048 bytes |
| 262, 263 | `0x268b30`, `0x268d70` | `(panel, flags, topmost)`; `(panel)` | Opens a panel; closes it. See [ui.md](ui.md) |
| 266 | `0x2690c0` | `(panel, name, out widget)` | Finds a widget by name (165 sites, the most used call) |
| 312–316 | `0x1e56c0` … `0x1e57a0` | `(world, …)` | Points, distances and sizes of the track. See [track-files.md](track-files.md#asking-the-running-game) |
| 337, 369 | `0x1e5c10`, `0x1e51f0` | `(world, …)` | Set the wetness of the whole track; the weather. See [effects-and-weather.md](effects-and-weather.md) |
| 417 | `0x1e6db0` | `(world, out list, out count, most, reader)` | Contacts of the karts, cleared per reader when read. The game uses both readers of worlds 1 and 2, so a script should not call it there; see [physics-worlds.md](physics-worlds.md#current-contacts) |
| 419 | `0x1e6f80` | `(world, int mode)` | Switches the hit records on: `1` without walls, as the client does, `2` with them. Acts only while they are off. Read with 421, cleared with 422; see [physics-worlds.md](physics-worlds.md#hit-records). A script that switches them on in world 2 for the live feed must also write the mode to the `int` at `0x41040C`: otherwise the game never marks the records as read (`0x9b2f0`, `0xad9b0`). The game sets that `int` itself only at the start of an event (`0xa8de0`) |
| 687 | `0x2f2bf0` | `(folder)` | Loads the `.dli` input plugins of a folder |
| 690, 693, 694, 700 | `0x2f3d30`, `0x2f4dd0`, `0x2f4ee0`, `0x2f3cd0` | | DirectInput joysticks: name, raw value of an axis, its smallest and largest value while calibrating, number of joysticks |
| 703, 704 | `0x2f9630`, `0x2f9610` | `(key 0–255)` | Key pressed this frame; key down. See [Keyboard](#keyboard) |
| 705, 712 | `0x2f9710`, `0x2f9760` | | Mouse stick (x and y from −1 to 1) and buttons; mouse movement since the last update |
| 834, 835 | `0x300ac0`, `0x300af0` | `(int pause)`; – | Pauses the session; returns whether it is paused. Only while alone (observed) |
| 852 | `0x300930` | – | Asks the server to let a spectator drive |
| 863 | `0x300c00` | `(int answer)` | Votes in a poll: `1` no, `2` yes |
| 913, 914 | `0x1a14f0`, `0x1a1700` | | Begin and end a marker in the replay; see [replays.md](replays.md#markers) |

## Physics step

- Engine init (`0x1a8e00`) sets up physics with `0x1e36b0(2, 0x16f600)`: a fixed step of 2 ms (`0x622D18`), so 500 steps per second of simulated time, and a callback.
- There are three physics worlds of 24,928 bytes at `0x95A0A0` (index `1`–`3`). Each holds pools of vehicles of the engine's vehicle types; karts are one of them. Their layout: [physics-worlds.md](physics-worlds.md#the-three-worlds).
- `0x1e8a30(world, ms)` steps one world: as many 2 ms steps as fit in `ms`, and returns the rest, which the caller carries over.
- Each world is stepped from a different place:

| World | Stepped by | Holds |
| ----- | ---------- | ----- |
| 1 | the game client, in its network tick (client callback indices `20` and `21`, see [network.md](network.md#client-events)) | the session's karts: the player's own (engine call 479 with world `1`, handle in the kart slot) and the remote ones (529) |
| 2 | the game server (server callback index `13`) | the server's copy of the session, with a kart of 529 for every client |
| 3 | the frame function, with the elapsed milliseconds; the rest is kept in `0x621B60` | the kart that the setup screen shows (handle in `0x66D14C`), on an endless flat plane from engine call 310 |

- In a session the client's tick (`0x302450`), once per frame, does three things in this order:
  1. It raises game event 24, which sets the controls (callback index `19`, with the elapsed ms and `0`).
  2. For every tick of 30 ms that has passed, it steps world 1 up to that tick (index `20`, with the ms left of the tick and the network time) and raises game event 25.
  3. It steps world 1 by the remaining time (index `21`, with the rest of the ms and `0`), so world 1 keeps up with real time.
- Indices `20` and `21` return the ms that were not simulated. A script can scale time there or for the whole tick, see [live-conditions.md](live-conditions.md#slow-motion-and-pause).
- After each step, the engine checks every vehicle of the world. When the vehicle's simulated time has passed another 10 ms, it calls the callback `0x16f600(world, 0, vehicle handle, time in 10 ms units)`. The callback stores these four values (they are what engine call 952 returns) and raises game event 4, the telemetry tick.
- Engine call 834 stops the client's and the server's tick, and with them worlds 1 and 2, but not world 3.

Consequences (derived):

- Game event 4 runs per vehicle at 100 Hz of simulated time. `RunTelemetry`'s divisors (2, 5, 10) then give 50, 20 or 10 Hz.
- Game event 24, which sets the controls, runs once per frame, right before world 1 is stepped. A control set there holds for every 2 ms step of that frame.

## Unknowns

- What the blocks 404–416 and 423–478 belong to. The game never calls them.
- When a server sends which second value with an ejection (871).
- Whether the calls still marked as read behave as described: on the server above all 768, 769, 776, 779, 781, 782, 785–789, 796, 797, 807, 818 and 820, which the game was seen to make (but for 776, 782, 807, 818 and 820) and no script made; on the client 846. The calls of the master server and of the search in the local network were left out on purpose, as they contact others.
