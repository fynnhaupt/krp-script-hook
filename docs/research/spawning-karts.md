# Spawning karts

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of decompiled code and disassembly, the game's `.cfg` files, and the [runtime check](#runtime-check-2026-12-22-release14) below. Statements are read from the code unless marked "observed" or "inferred".

A script can put more simulated karts on the track next to the player's: create, place, drive and remove them. The vehicle object, its fields and most engine calls are in [vehicle.md](vehicle.md), worlds and contacts in [physics-worlds.md](physics-worlds.md), the kart slots in [game-state.md](game-state.md). Addresses are RVAs.

## What a script can do

| Goal | How | Status |
| ---- | --- | ------ |
| Create a simulated kart | Engine call 479 in world 1, see [the arguments](#creating-479) | observed |
| Place it | 482 the first time, later 481 or 482: `(handle, x, z, yaw, y)` | observed |
| Drive it | 494–498 once per change; they stay until the next call | observed |
| Shift | 499, 500, 501, or the aid 516 | observed on `b_kz1` |
| Read it | 512 `(handle, out, -1)` | observed |
| Collide with it | Nothing to do | observed |
| Show it | A graphics model of its own (`0x64380`), posed every frame (`0x7c8a0`), see [Model](#model) | observed |
| Let it make sounds | They belong to the model: `0x74430` | the sound calls are observed, nobody listened |
| Give it exhaust smoke | A particle block of its own, see [Particles](#particles) | observed |
| Give it a slipstream | Write `1` to vehicle `+0x22F90` | observed |
| Keep it out of `RunTelemetry` | Argument 14 of 479 = `0` | observed |
| Have it in `RaceTrackPosition` | Enter it in a free kart slot, see [Kart slot](#kart-slot) | observed |
| Remove it | 480 `(handle)` | observed |

No file has to be loaded beforehand, and neither a kart slot nor a model is needed for the simulation (observed).

## Recipe

All calls on the game's main thread, with a session loaded. Floats are `double`s through the engine dispatcher and `f32`s when a function is called directly.

1. **Create**: 479 with world `1` and argument 14 = `0`. Check that it returned `0`. It took 25 ms per kart (observed).
2. **Aids**: 522 `(handle, 1)` (`autoidle`), for a kart with a gearbox also 520 (`autoclutch`) and 521, and 516 if it should shift by itself. Do this before step 4: without clutch and `autoidle` the engine is off after placing.
3. **Averages**, optional: 513 `(handle, 0, 0, 80)`, `(handle, 1, 3, 50)`, `(handle, 2, 3, 5)`, as the game does. They fill the 512 struct from `0x13A8`.
4. **Place**: 482 `(handle, x, z, yaw, y)`. Until then the kart is not simulated.
5. **Drive**: 494 (steer), 495 (throttle), 496 (brake), 497 (front brake), 498 (clutch). The game sends these only for the player's own handle (observed), so nothing overwrites them. For a driver of its own, a script reads 512 and sets the controls every frame.
6. **Model**, optional: load it once, then pose it every frame.
7. **Remove**: model first, then the vehicle, see [Cleaning up](#cleaning-up).

## Creating (479)

`0x1ce460`, wrapper `0x15fd70`. All paths are as the game's files are addressed, inside the `.pkz` archives or not.

| Argument | Type | Content | Stock `c_kf1` |
| -------- | ---- | ------- | ------------- |
| 1 | `int*` | out: handle, `0` on failure | |
| 2 | `int` | physics world, `1`–`3` | `1` |
| 3 | `char*` | kart | `karts\c_kf1\c_kf1.cfg` |
| 4 | `char*` | bodywork kit | `bodyworks/kits\na\na.cfg` |
| 5 | `char*` | chassis | `chassis\c_kf-b\c_kf-b.cfg` |
| 6 | `char*` | engine | `engines\m_kf1\m_kf1.cfg` |
| 7 | `char*` | tyres | `tyres\kh\kh.cfg` |
| 8 | `char*` | driver | `driver\senior.cfg` |
| 9 | `char*` | front bumper | `bodyworks/frontbumpers\na\na.cfg` |
| 10 | `char*` | sidepods | `bodyworks/sidepods\na\na.cfg` |
| 11 | `char*` | rear bumper | `bodyworks/rearbumpers\na\na.cfg` |
| 12 | `char*` | id the kart file must have, or null for no check | `c_kf1` |
| 13 | `int` | limited tyre sets, kept at vehicle `0x37AE8`. The game passes `0x67BA3C` | `0` |
| 14 | `int` | whether the kart raises game event 4, the [telemetry](#telemetry) tick, kept at `0x37F9C`. The game passes `1` for the player's kart in world 1 and `0` for the one in world 3 | `0` |

It returns `0`, or `1` if a file is missing or does not fit. The kart's file names the ids of chassis, engine, tyres and driver and the type of kit, and each file must have the id asked for. The kit's file names the ids of its bumpers and sidepods. After a failure the handle is `0` and no vehicle is left; observed with a missing chassis file and with a wrong argument 12.

`b_kz1` (chassis `b_kz`, engine `i_kz1`, tyres `kh`, driver `senior`, everything of bodywork `fl`) worked the same way while the player drove a `c_kf1` (observed).

The new vehicle goes into pool 1 and into its world's list: the pointer at `0x95A0B8` leads to an `int` count and then 16 bytes per kart, with the handle at `+4` and the object at `+0xC` (observed). Take the object from `0x1e90b0(handle)`. Handles are used again after 480 (observed).

### Preload calls (535–552)

These are **not needed for 479**, which reads the files itself. They load the same files into small records, from which the game builds the vehicles of pools 2 and 3 ([vehicle pools](vehicle.md#vehicle-pools)). "Load" calls return `0` or `1`.

| Load | Free | Arguments of the load call |
| ---- | ---- | -------------------------- |
| 535 `0x21d330` | 536 | `(int* out, char* kart file)` |
| 537 `0x21d780` | 538 | `(int* out, char* kit file)` |
| 539 `0x21d890` | 540 | `(int* out, char* chassis file)` |
| 541 `0x21e630` | 542 | `(int* out, char* engine file)` |
| 543 `0x21f0a0` | 544 | `(int* out, char* tyres file)` |
| 545 `0x21f340` | 546 | `(int* out, char* driver file)` |
| 547 `0x21f420` | 548 | `(int* out, char* file, int kind)`: `0` front bumper, `1` sidepods, `2` rear bumper |

| Call | Function | Arguments |
| ---- | -------- | --------- |
| 549 | `0x21f630` | `(kart, kit, char* chassis, engine, tyres, driver, front bumper, sidepods, rear bumper)`: copies out the ids the kart and the kit ask for |
| 550 | `0x21f770` | `(kart, engine, out, char* file)`: reads a saved setup made for this kart |
| 551 | `0x221040` | `(int* out, kart, kit, chassis, engine, tyres, driver, front bumper, sidepods, rear bumper)`: a pool 2 vehicle, for drawing |
| 552 | `0x2211d0` | `(int* out, int world, the same nine, char* kart name)`: a pool 3 vehicle, which stands for a remote kart and is moved, not simulated (inferred from the order of the game's call at `0x7fc00`) |

The arguments without a type are handles from the load calls. None of these was called in the runtime check.

## Life of a spawned kart

- **Pit.** World 1 goes on while the player is in the pit, and so does the kart: with the throttle open it drove on there. It was still on the track, and moving, after the player came back (observed). 484 takes it out of the simulation, 481 brings it back.
- **The player's own kart** is not affected by creating, driving or removing others (observed).
- **Several karts.** Eight more at once ran in real time, and the frame rate stayed at 163 per second (observed; it was probably limited by the display).

### Collisions

The spawned kart is a full vehicle with the same collision categories as the player's, so the two collide. A player at 6.1 m/s ran into the standing kart from behind: both went on at 3.3 m/s, and the player then pushed the other along. A [hit record](physics-worlds.md#hit-records) held kinds `6` and `6` with the handles of both karts and a closing speed of −6.13 m/s (observed).

### Slipstream

Vehicle `+0x22F90` (`int`) switches on the low-density box behind a kart; the box itself is described in [physics.md](physics.md#aerodynamics). The game keeps its size up to date but leaves the flag at `0`, also for a spawned kart.

Observed with the player 3.2 to 3.3 m behind a spawned kart, both accelerating:

| Leader | Flag | Box length (`0x22FF0`) | Density the player gets (`0x249CC`) |
| ------ | ---- | ---------------------- | ----------------------------------- |
| 9.2 m/s | `0` | 3.39 m | 1.224 |
| 9.5 m/s | `1` | 3.61 m | 1.166 |
| 10.7 m/s | `1` | 4.62 m | 1.077 |
| 11.1–11.7 m/s | `0` | 4.89–5.46 m | 1.224 |
| 13.0 m/s | `1` | 6.72 m | 0.976 |

The values fit the formula, density × (1 − 0.4 · (1 − distance / length)) straight behind. The leader's own density did not change. The flag stays `1` through 482. For a slipstream in both directions, set it on the player's vehicle as well (inferred).

### Telemetry

After each step of 2 ms the engine (`0x1e8a30`) looks at every vehicle in the simulation whose `0x37F9C` is not `0`, and raises game event 4 for it every 10 ms. The handler (`0x11f7c0`) builds `RunTelemetry` for whatever handle it gets and does not check that it is the player's.

- With `0x37F9C` = `0`, plugins got only the player's kart. With `1`, the data of both karts came in turn, twice as many calls, **with nothing that tells them apart** (observed by writing the field while driving).
- So pass `0`. Otherwise every plugin with a dashboard or a data logger gets mixed data. A script reads its kart with 512.

## Kart slot

A kart slot (`0x6F8540`, 50 × `0x9ED8`) is not needed. A free one can be filled by hand (observed in a test session):

| Slot offset | Value |
| ----------- | ----- |
| `0x0004` | vehicle handle |
| `0x000C` | race number |
| `0x8590` | `1` |
| `0x9ED0` | a free index in the recorder's table; `0` belonged to the player |
| `0x0000` | `1`, written last |

The game then refreshed the live block at `0x85A4` from the vehicle by itself, and `RaceTrackPosition` listed the kart with race number, position and place on the lap. It survived a visit to the pit. For names and the other fields see [game-state.md](game-state.md#layout).

Limits:

- The `mtrack` screen of a test session draws only the player's slot. The `mtrackm` screen of a race session poses the model of every slot in use; not tried with a spawned kart.
- Slots also feed the recorder, the timing and the server's entry list. Lap times, the replay and online sessions with such a slot are not tried, so in an online session leave the slots alone.
- Do not write `0x0194` unless everything it stands for is loaded: at the end of the session the game then frees model, cameras and name tag.
- Clear `0x0000` before removing the vehicle.

## Model

Without a model the kart is invisible, but still there to run into. A model is a block of 33,016 bytes (`0x80F8`), zeroed, that the script owns.

| Step | Call |
| ---- | ---- |
| Find the kart's index | `0x15220(int* out, char* kart name)` |
| Find the bodywork's index | `0x2abf0(int* out, char* bodywork name)` |
| Load | `0x64380(model, int kart, int bodywork, char* paint, intake silencer, its paint, helmet, its paint, suit paint, suit font, char* race number, int number plate, char* name on the suit, dash, its paint, int flags)`, returns `0` |
| Pose, every frame | `0x7c8a0(model, 512 struct, 0, 0, 0, 0)` |
| Hide, show | `0x73570(model)`, `0x735e0(model)` |
| Sounds on, off | `0x74430(model, f32 volume - 1, f32 brake volume - 1)`, `0x744b0(model)` |
| Free | `0x737f0(model)` |

- The names can be those of the player, from their slot (`0x30`–`0x174`). With race number `77` the kart showed 77 on its plates (observed).
- Flags: `1` no sounds, `4` no cockpit model. The game uses `4` for remote karts, and so did the check.
- **Loading stopped the game for 0.58 s** (observed). Do it in the pit or before the start. The game itself puts off the loading of remote karts' models while the player drives.
- Until the first pose the model stands at the middle of the world (observed).
- For the pose, fill a struct with 512 and index `-1` each frame. In the check both calls ran after engine call 417, once per frame.
- `0x71530(model, kart, bodywork, intake silencer, helmet, dash, flags)` is no shortcut: it only copies models that the game has preloaded, returns `1` otherwise, and leaves the paints to `0x72de0`.

**Sounds.** `0x7c8a0` also updates the sounds, from the same struct. With them on, the game set the gain of a source (engine call 654) 10,600 times a second, with the spawned kart's off 5,053 times (observed).

### Particles

Tyre smoke, dust and exhaust are not part of the model. They need a block of 756 bytes:

- `0x74730(block, "karts\\c_kf1")` loads it from the kart's `gfx.cfg`
- `0x75ba0(block, 512 struct, f32 seconds)` updates it every frame
- `0x74c70(block)` frees it

With it the spawned kart left exhaust smoke when it accelerated (observed). A kart slot has this block at `0x8294`.

## Cleaning up

In this order, all observed on the track: stop the per-frame calls, `0x744b0(model)`, `0x74c70(particles)`, `0x737f0(model)`, 480 `(handle)`. After 480 the kart is gone from world 1's list, and 480 and 512 return `1` for its handle.

**The game does not remove a spawned kart at the end of a session.** Game event 44 (`0x962f0`) works in this order: `EventDeinit` (926), `RaceDeinit` (935), vehicles and models of the slots, the vehicle in world 3, sounds and cameras, then the tracks of worlds 3 and 1 (311). It frees a vehicle only through a kart slot with `0x0194` = `1`, and 311 does not free vehicles. So:

- Remove everything in `EventDeinit` at the latest. World, vehicles and sounds still exist then.
- A kart left behind would stay in world 1's list for the next session (inferred). Leaving the session with one left over did not crash, but in the check that also closes the game (observed).

## Runtime check (2026-12-22, `release14`)

Two test sessions on the test track, alone, with the player in a `c_kf1`, run with the probe. Every check compared the state before and after a call, or two values of one flag, as given in the sections above.

| Check | Result |
| ----- | ------ |
| 479 with a missing file, with a wrong id | `1`, handle `0`, one kart in the list |
| 479 with the arguments above | `0`, handle `3`, two karts in the list, not yet simulated |
| 482, then full throttle for 5 s | on the ground, engine idling at 35.7 revolutions per second, then from 0 to 13 m/s; the player's kart stayed where it was |
| 494 with `0.3`, 496 with `0.6` | turned right; slowed from 15.3 to 1.1 m/s in 3 s |
| `b_kz1`: 499, 499, 500, 501 | gears 2, 3, 2, 3 |
| `b_kz1` with 516, 520, 521, 522 | drove off by itself, 16.7 m/s after 3 s |
| Screenshots | kart and driver visible, turning with the simulation; gone after `0x73570`, back after `0x735e0` |

Not covered: race sessions, playing online, replays, laps of a spawned kart, damage to it, other tracks, and a second session in the same run of the game. The probe could not read anything during event 44, because leaving runs inside one of its own commands.

## Unknowns

- Whether a spawned kart left over disturbs the next session in the same run of the game.
- Whether the timing, the recorder and the `mtrackm` screen accept a slot filled by hand.
- What happens online: other players do not get the kart, since only the player's own is sent (inferred).
- How many karts can run before the game slows down.
- Only a person can check: how the spawned kart sounds, and how its slipstream feels.
