# Spawning karts

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of decompiled code and disassembly, the game's `.cfg` files, and the runtime checks [of one kart](#runtime-check-2026-12-22-release14) and [of many karts and slots](#runtime-check-of-many-karts-and-slots-2026-12-22-release14) below. Statements are read from the code unless marked "observed" or "inferred".

A script can put more simulated karts on the track next to the player's: create, place, drive and remove them. The vehicle object, its fields and most engine calls are in [vehicle.md](vehicle.md), worlds and contacts in [physics-worlds.md](physics-worlds.md), the kart slots in [game-state.md](game-state.md). Addresses are RVAs.

## What a script can do

| Goal | How | Status |
| ---- | --- | ------ |
| Create a simulated kart | Engine call 479 in world 1, see [the arguments](#creating-479) | observed |
| Place it | 482 `(handle, x, z, yaw, y)`; later 481 works too. **481 on a kart that was never placed crashes the game** | observed |
| Drive it | 494–498 once per change; they stay until the next call | observed |
| Shift | 499, 500, 501, or the aid 516 | observed on `b_kz1` |
| Shift by script | 516 `(handle, 0)`, then 499 and 500. From neutral, 499 goes to second gear | observed on `b_kz1` |
| Tuck in, start the engine, gestures | 508, 507 and [511](input.md#gestures) once per change | observed; 507 only with an engine that has a starter |
| Switch its other aids | 517, 518, 520–522 `(handle, 0 or 1)` | observed on `b_kz1`, each with its [effect](engine-and-drivetrain.md#driving-aids) |
| Read it | 512 `(handle, out, -1)` | observed |
| Collide with it | Nothing to do | observed |
| Show it | A graphics model of its own, posed every frame, see [Model](#model) | observed |
| Let it make sounds | They belong to the model: `0x74430` | observed, also in the [recorded mix](#model) |
| Give it exhaust smoke | A particle block of its own, see [Particles](#particles) | observed |
| Give it a slipstream | Write `1` to vehicle `+0x22F90` | observed |
| Keep it out of `RunTelemetry` | Argument 14 of 479 = `0` | observed |
| Have it in `RaceTrackPosition` | Enter it in a free kart slot, see [Kart slot](#kart-slot) | observed |
| Remove it | 480 `(handle)`, before the session ends, see [Cleaning up](#cleaning-up) | observed |

No file has to be loaded beforehand, and neither a kart slot nor a model is needed for the simulation (observed).

## Recipe

All calls on the game's main thread, with a session loaded. Floats are `double`s through the engine dispatcher and `f32`s when a function is called directly.

1. **Create**: 479 with world `1` and argument 14 = `0`. Check that it returned `0`. It took 25 ms per kart (observed).
2. **Aids**: 522 `(handle, 1)` (`autoidle`), for a kart with a gearbox also 520 (`autoclutch`) and 521, and 516 if it should shift by itself. Do this before step 4: the engine runs after placing only if the kart has a clutch and `autoidle` is on. A `c_kf1` placed without 522 stood with a dead engine; with it, it idled at 35.7 revolutions per second (observed).
3. **Averages**, optional: 513 `(handle, 0, 0, 80)`, `(handle, 1, 3, 50)`, `(handle, 2, 3, 5)`, as the game does. They fill the [512 struct](vehicle.md#the-512-struct) from `0x13A8`.
4. **Place**: 482 `(handle, x, z, yaw, y)`, with the meaning given in [vehicle.md](vehicle.md#place-reset-hold). Until then the kart is not simulated, and 512 returns `1`. It must be 482: only this call sets the tyres' temperature pointers. With 481 instead, the call returned `0` and the game crashed at `0x1d3eb5` right after it (observed twice).
5. **Drive**: 494 (steer), 495 (throttle), 496 (brake), 497 (front brake), 498 (clutch). The game sends these only for the player's own handle (observed), so nothing overwrites them. For a driver of its own, a script reads 512 and sets the controls every frame.
6. **Model**, optional: load it once, then pose it every frame.
7. **Remove**: model first, then the vehicle, see [Cleaning up](#cleaning-up).

## Creating (479)

`0x1ce460`, wrapper `0x15fd70`. The paths are relative, and work for files inside the `.pkz` archives too. For a mod, the game puts the base folder of its [content list](content-files.md#content-lists) entry in front.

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

The new vehicle goes into pool 1. `0x1e90b0(handle)` returns its object, which starts with the handle. The karts of world 1 are also in a list: the pointer at `0x95A0B8` leads to an `int` count and then 16 bytes per kart, with a number at `+4` that counts within this world, **not the handle**, and the object at `+0xC`. The first spawned kart had handle `3` and number `2`, because the kart in world 3 has handle `2` (observed). Handles are used again after 480 (observed).

### Preload calls (535–552)

These are **not needed for 479**, which reads the files itself. They load the same files into small records, from which the game builds the vehicles of pools 2 and 3 ([vehicle pools](vehicle.md#vehicle-pools)). Their arguments are in [engine-calls.md](engine-calls.md#shared-kart-files-535552).

With the `c_kf1` files above, all of them except 550, which was not called, returned `0`: the load calls 535–547, 549, then 551 and 552 with the handles from the load calls. The two vehicles were freed with 528 and 532, the records with 536–548 (observed).

## Life of a spawned kart

- **Pit.** World 1 goes on while the player is in the pit, and so does the kart: with the throttle open it drove on there. It was still on the track, and moving, after the player came back (observed). 484 takes it out of the simulation, 481 brings it back.
- **The player's own kart** is not affected by creating, driving or removing others (observed).
- **Several karts.** Up to 10 cost no frame rate, see [How many](#how-many).

### How many

Measured on the test track with `c_kf1` karts 13.5 m apart and no models. The game itself holds the frame at about 6.2 ms (162 per second); "work" is the part of it that isn't waiting. "Load" is the time the physics needs for one second of game time (observed).

| Spawned karts | Frame | Work | Physics per frame | Physics share of the frame | Load |
| ------------- | ----- | ---- | ----------------- | -------------------------- | ---- |
| 0 | 6.18 ms | 1.41 ms | 0.21 ms | 3 % | 33 ms |
| 1 | 6.17 ms | 1.56 ms | 0.36 ms | 6 % | 55 ms |
| 5 | 6.12 ms | 1.96 ms | 0.85 ms | 14 % | 134 ms |
| 10 | 6.17 ms | 2.23 ms | 1.33 ms | 22 % | 207 ms |
| 15 | 11.5 ms | 10.3 ms | 7.85 ms | 68 % | 663 ms |
| 20 | 6.4–15.1 ms | up to 14.8 ms | up to 12.2 ms | up to 81 % | 435–748 ms |
| 30 | 60 ms | 60 ms | 59 ms | 97 % | 1,089 ms |
| 40 | 95 ms | 95 ms | 93 ms | 99 % | 1,664 ms |

- Other games ran on the same machine, so the values from 15 karts up vary a lot from run to run. In a second check, 15 standing karts cost nothing and 20 took 6.25 ms instead of 6.0 ms (observed), so 10 is the careful number.
- **A load above 1,000 ms hangs the game.** Each long frame then has more game time to catch up than the one before. With 39 karts a frame lasted 5 s and kept growing, until the game had to be ended (observed). For 30 and 40 the check limited the time passed to the client's tick to 50 ms per frame: the game then ran in slow motion, at 0.81 and 0.53 of real time, and recovered when the karts were removed.
- Driving karts cost more than standing ones: 20 rolling freely took 15.1 ms per frame instead of 10.8 ms. 19 at full throttle, only 2 to 3 m apart, took 11.0 ms instead of 7.3 ms (observed). How much of that is contact between them was not measured.
- Models come on top: 20 karts with 20 models took 9.6 to 14.4 ms per frame, of which posing them was 0.36 ms (observed).

### Collisions

The spawned kart is a full vehicle with the same collision categories as the player's, so the two collide. A player at 6.1 m/s ran into the standing kart from behind: both went on at about 3.2 m/s, and the player then pushed the other along. A [hit record](physics-worlds.md#hit-records) held kinds `6` and `6` with the handles of both karts and a closing speed of −6.13 m/s (observed).

### Slipstream

Vehicle `+0x22F90` (`int`) switches on the low-density box behind a kart; the box itself is described in [physics.md](physics.md#aerodynamics). The game keeps its size up to date, but the flag was `0` on a spawned kart too (observed).

Observed with the player 3.2 to 3.3 m behind a spawned kart, both accelerating:

| Leader | Flag | Box length (`0x22FF0`) | Density the player gets (`0x249CC`) |
| ------ | ---- | ---------------------- | ----------------------------------- |
| 9.2 m/s | `0` | 3.42 m | 1.226 |
| 9.6 m/s | `1` | 3.65 m | 1.166 |
| 10.8 m/s | `1` | 4.68 m | 1.077 |
| 11.1–11.4 m/s | `0` | 4.96–5.24 m | 1.226 |
| 12.4 m/s | `1` | 6.18 m | 1.000 |

The values fit the formula, density × (1 − 0.4 · (1 − distance / length)) straight behind. The leader's own density did not change, and the flag stayed `1` through 482 (observed). For a slipstream in both directions, set it on the player's vehicle as well: a spawned kart 4.5 m behind the player at 24 m/s then had a density of 0.833 instead of 1.229 (observed, 2026-12-23).

### Telemetry

After each step of 2 ms the engine (`0x1e8a30`) looks at every vehicle in the simulation whose `0x37F9C` is not `0`, and raises game event 4 for it every 10 ms. The handler (`0x11f7c0`) builds `RunTelemetry` for that vehicle, without a check that it is the player's.

- With `0x37F9C` = `0`, plugins got only the player's kart. With `1`, the data of both karts came in turn, twice as many calls, **with nothing that tells them apart** (observed by writing the field while driving).
- So pass `0`, or every plugin with a dashboard or a data logger gets mixed data. A script reads its kart with 512.

## Kart slot

A kart slot (`0x6F8540`, 50 × `0x9ED8`) is not needed. A free one can be filled by hand (observed in a test session):

| Slot offset | Value |
| ----------- | ----- |
| `0x0004` | vehicle handle |
| `0x000C` | race number |
| `0x8590` | `1` |
| `0x9ED0` | a free index in the recorder's table; `0` belonged to the player |
| `0x9EBC` | optional: handle of a kart for looks from 524 `(out handle, the nine files)`. Without it the kart is in a replay, but at the middle of the world |
| `0x0000` | `1`, written last |

The game then refreshed the live block at `0x85A4` from the vehicle by itself, and `RaceTrackPosition` listed the kart with race number, position and place on the lap. It survived a visit to the pit. For names and the other fields see [game-state.md](game-state.md#layout).

Limits:

- The `mtrack` screen of a test session draws only the player's slot. The `mtrackm` screen of a race session (`0x125380`) poses the model at slot offset `0x0198` for every slot in use with a connected, simulated kart, and turns its sounds on. Observed: with a model loaded there the game drew and posed it by itself; a slot without a model did no harm and its kart was invisible.
- **Recorder: accepts it.** `0x154DD0(out index, name, kart, bodywork, paint, int, intake, its paint, helmet, its paint, suit paint, suit font, race number, string, dash, dash paint)` adds a driver to the recording; write the index to `0x9ED0`, and a kart for looks to `0x9EBC`. The replay of the session and a saved file then showed both karts, the script's under its own name and number and at its recorded places (observed).
- **Timing: ignores it.** The kart crossed the line several times and got no lap, no `RunLap` and no `RaceLap` (observed). Laps come from the server's entries (read); how a script's kart gets them is in [result-exports.md](result-exports.md#karts-of-scripts-in-a-session).
- Online sessions with such a slot are not tried, so leave the slots alone there.
- At the end of the session the game goes through the slots, see [Cleaning up](#cleaning-up). To take the kart out earlier, clear `0x0000` before 480.

## Model

Without a model the kart is invisible, but still there to run into. A model is a block of 33,016 bytes (`0x80F8`) that the script owns; loading clears it. These are functions of the game, not engine calls. More about them is in [kart-models.md](kart-models.md).

| Step | Call |
| ---- | ---- |
| Find the kart's index | `0x15220(int* out, char* kart id)`, `0` if found |
| Find the bodywork's index | `0x2abf0(int* out, char* bodywork id)`, `0` if found |
| Load | `0x64380(model, int kart, int bodywork, char* paint, intake silencer, its paint, helmet, its paint, suit paint, suit font, char* race number, int number plate, char* name on the suit, dash, its paint, int flags)`. It always returns `0`, even when files are missing, so `0` does not prove that the model is there |
| Pose, every frame | 512 `(handle, struct, -1)` into a struct of 5,716 bytes, then `0x7c8a0(model, struct, 0, 0, 0, 0)` |
| Hide, show | `0x73570(model)`, `0x735e0(model)` |
| Sounds on, off | `0x74430(model, f32 volume - 1, f32 brake volume - 1)`, `0x744b0(model)` |
| Free | `0x737f0(model)` |

- The ids, paints and texts can be those of the player, from the slot: kart `0x30`, bodywork `0x50`, then in the order of the arguments `0x70`, `0x94`, `0xB4`, `0xD4`, `0xF4`, `0x114`, `0x134`, race number as text, `int` at `0x90`, `0x10`, `0x154`, `0x174`. The kart then showed the given race number on its plates (observed).
- Flags: `1` no sounds, `4` no cockpit model. The game uses `4` for remote karts, and so did the check. Repainting with `0x72de0` loads the sounds even into a model built with flag `1` (observed); they stay off until `0x74430`.
- **Loading stopped the game for 0.5 to 0.6 s** (observed). Do it in the pit or before the start. The game itself puts off the loading of remote karts' models while the player drives.
- Until the first pose the model stands at the middle of the world (observed).
- In the check, 512 and the pose ran after engine call 417, once per frame.
- **Several karts, or no long stop while driving:** preload the parts once, about 1 s in all, then build each kart with `0x71530` in 5 to 15 ms and paint it with `0x72de0` in 40 to 140 ms (observed with three `b_kz1`). `0x71530` returns `1` and builds nothing while the chassis, the tyres or a bodywork part is not preloaded, as in a test session where nobody preloaded them; afterwards it returned `0` (observed). The calls, their order and their limits are in [kart-models.md](kart-models.md#building-from-preloaded-models).

**Sounds.** `0x7c8a0` also updates the sounds, from the same struct. With them on, the game set the gain of a source (engine call 654) 10,600 times a second, with the spawned kart's off 5,053 times (observed). In the [recorded mix](game-sound.md#record-the-mix), with the player's own kart muted: silence before `0x74430`, the idling engine after it, louder and higher with its throttle at 1, about half as loud with volume 0.5, weaker with distance (0.063 at 7 m, 0.044 at 10 m, 0.013 at 30 m), left or right by its place, and silence after `0x744b0`.

### Particles

Tyre smoke, dust and exhaust are not part of the model. They need a block of 756 bytes, zeroed:

- `0x74730(block, "karts\c_kf1")` loads it: the engine from the kart's `gfx.cfg`, the exhaust pipes from the engine's
- `0x75ba0(block, 512 struct, f32 seconds)` updates it every frame
- `0x74c70(block)` frees it

With it the spawned kart left exhaust smoke when it accelerated (observed). A kart slot has this block at `0x8294`.

## Cleaning up

In this order, all observed on the track: stop the per-frame calls, `0x744b0(model)`, `0x74c70(particles)`, `0x737f0(model)`, 480 `(handle)`. After 480 the kart is gone from world 1's list, and 480 and 512 return `1` for its handle.

**The game does not remove a spawned kart at the end of a session.** Game event 44 (`0x962f0`) works in this order, partly seen in a trace: `EventDeinit` (926), `RaceDeinit` (935), then for each slot vehicle, particles, camera set, name tag and model, the vehicle in world 3, sounds and cameras, then the tracks of worlds 3 and 1 (311). 311 does not free vehicles. So:

- Remove everything in `EventDeinit` at the latest. World, vehicles and sounds still exist then. The whole order, for all that a script may have made, is in the [clean-up checklist](lifetimes.md#clean-up-checklist).
- A new session within the same event, such as from test to race, keeps the kart and needs no clean-up (observed).
- A kart left behind is simulated again in the next session, at its old coordinates, even if the new track has no ground there ([lifetimes.md](lifetimes.md#what-goes-stale)).
- A kart in a [slot](#kart-slot) is a special case. With slot offset `0x0194` at `0` the game leaves the vehicle alone. With `1` it calls 480 for it (observed in the trace), so then leave that to the game. In both cases it also frees the slot's model, camera set and name tag. With these empty, leaving a test session did not crash (observed).

## Runtime check (2026-12-22, `release14`)

Several test sessions on the test track, alone, with the player in a `c_kf1`, run with the probe. The recipes were then repeated from this file, with the same results, except the one with eight more karts. Every check compared the state before and after a call, or two values of one flag, as given in the sections above.

| Check | Result |
| ----- | ------ |
| 479 with a missing file, with a wrong id | `1`, handle `0`, one kart in the list |
| 479 with the arguments above, also with a null pointer as argument 12 | `0`, handle `3`, two karts in the list, not yet simulated |
| 481 instead of 482 as the first placement | crash |
| 482, then full throttle for 5 s | on the ground, engine idling, then from 0 to 13 m/s; the player's kart stayed where it was |
| 494 with `0.3`, 496 with `0.6` | turned right; slowed from 15.3 to 1.1 m/s in 3 s |
| `b_kz1`: 499, 499, 500, 501 | gears 2, 3, 2, 3 |
| `b_kz1` with 516, 520, 521, 522 | drove off by itself, 16.7 m/s after 3 s |
| Screenshots | kart and driver visible, turning with the simulation; gone after `0x73570`, back after `0x735e0` |
| Leaving with the kart in a slot, `0x0194` = `0`, then `1` | no crash with either; with `1` the trace showed 480 for the kart, after `EventDeinit` |

Other players [neither see nor touch](two-drivers.md#what-the-other-player-sees) a spawned kart (observed).

Not covered: damage to a spawned kart.

## Runtime check of many karts and slots (2026-12-22, `release14`)

Method: the same setup, with a library of the check's own that placed the karts and timed the frame, the client's tick and engine call 417 over 3 s for each count. `wglSwapIntervalEXT(0)` did not change the frame time, so the limit is not the display.

| Check | Result |
| ----- | ------ |
| 0 to 40 karts | The table in [How many](#how-many). All frees with 480 returned `0`; with 40 removed the frame was back at 6.7 ms |
| 20 models | The first took 1.84 s to load, the 20th 0.68 s; 23 engine models each; all gone after `0x737f0` |
| Kart in a slot, driven over the line in a test session and a race | `0x146810` gave 0 laps, no lap callback |
| The same kart added to the recorder | `SpectateVehicles` had 2 karts; at (0, 0, 0) without `0x9EBC`, with it at the recorded place |
| `mtrackm` opened from the pit of a test session, slots with and without a model | Both karts drove on, the model was drawn, no crash |

Not covered: karts of a class other than `c_kf1`, and a computer with nothing else running.

## Unknowns

- Only a person can check: how its slipstream feels.
