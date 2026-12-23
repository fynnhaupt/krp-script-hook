# Effects and weather

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis (Hex-Rays output of the unpacked executable), the stock files in `effects.pkz` and `tracks.pkz`, and a [runtime check](#runtime-check-2026-12-22-release14).

Weather, wetness and rubber on the track, particles, skid marks and the visor, and what engine calls 162–247 and 888–923 do. Statements come from reading the code unless marked "inferred" or "observed".

## What a script can do

World 1 is the game client's physics world, world 2 the server's. A test session has both in one process.

| Goal | How | Checked |
| ---- | --- | ------- |
| Read the weather | `0x410120` (first record of the client's [weather block](#the-weather-record)) or world 1 at `0x95D438` | observed |
| Change temperature, air density or wind for the physics | engine call 369 `(world, record)`, or write the [world's fields](#where-it-is-kept). World 1 is what the player's own kart drives in | observed, with the [effect on driving](#what-the-physics-does-with-it) |
| Change the sky, sun and fog | `0x1a1b0(track index, conditions)`; the index comes from `0x13aa0(out, 0x67B900, 0x67B920)` | observed |
| Change the wind on the flags | `0x19cb0(wind speed, wind direction)`, two `float`s | read only |
| Switch the whole weather during a session | the steps in [live-conditions.md](live-conditions.md#the-complete-weather-switch) | observed |
| Set the wetness of the whole track | engine call 337 `(2, wetness 0–1)` on the server's world; the client has it within about 2 s | observed |
| Read the wetness | `float` at `0x95AEBC` (whole track), kart `+0x25B88` (under wheel 0) | observed |
| Turn rain or drying on or off | the conditions field of world 2's record (engine call 369) | observed |
| Read rubber, marbles and wetness cell by cell | [grids](#the-grids) of world 1 | rubber observed |
| Change them | the grids of world 2, directly or with engine calls 320, 330 and 340; world 1 has the change within 3 s, on a server [only while its player is on the track](server-scripting.md#the-ground) | rubber and marbles observed |
| Tune smoke, dust, water and sparks | `float`s in the [particle pools](#particles) | `min_slip` of the smoke observed |
| Change how many drops hit the visor | `float` at `0x408F88`, drops per second at rest | observed |
| Blank a viewport | engine call 169 `(viewport, 1)`, or the `int` at viewport `+0x8` | field observed |

What does not work, or not alone:

- Setting the wetness in world 1 only holds until the server's next change, at most about 10 s while it rains or dries (observed).
- The visor's drops follow the session record, not the worlds: with both worlds set to clear they kept coming (observed).
- Writing the weather block at `0x410120` changes nothing in the physics by itself: the game copies it to world 1 at session start (`0x85550`).
- The weather does not change by itself during a session; only the wetness does. A script can [switch it](live-conditions.md#the-complete-weather-switch). There is no time of day: the sun's position is one fixed vector per track (`sun_position` in the `.amb`). A script can [move the sun](live-conditions.md#time-of-day).
- On someone else's server there is no world 2 in the process (inferred), so a script can't set the weather there. World 1 only changes the player's own physics. A script on the server can: see [server-scripting.md](server-scripting.md#weather-for-everybody).

## The weather record

24 bytes, used everywhere the weather is passed on:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `+0x00` | `int` | conditions: `0` clear, `1` cloudy, `2` rainy |
| `+0x04` | `float` | air temperature, °C |
| `+0x08` | `float` | track temperature, °C |
| `+0x0C` | `float` | air density, kg/m³ |
| `+0x10` | `float` | wind speed (m/s, inferred) |
| `+0x14` | `float` | direction the wind comes from, degrees: `0` is +z, `90` is +x |

### Where it is kept

| Place | Layout |
| ----- | ------ |
| Client's block `0x410120`, 100 bytes | records for practice (also testing and challenge) `0x410120`, qualifying `0x410138`, warmup `0x410150`, races `0x410168`; then a `float` 0–1 at `0x410180` that picks one of up to three skies |
| Server's block `0x562F90`, 100 bytes | the same; sent to the clients as server message 8 (`0xa8030`, stored in `0x91430`) |
| Physics worlds | world start `0x95A0A0 + (n − 1) × 0x6160`; see below |
| Session record | conditions, both temperatures, wind speed and direction (`0x147d00`) |

`0x7d510(session, or −1 for the current one)` returns a pointer to the client's record for a session; `0x9ab50(session)` is the server's version.

Physics world fields, written by engine call 369 (`0x1e51f0`):

| World offset | World 1 | World 2 | Content |
| ------------ | ------- | ------- | ------- |
| `+0x3398` | `0x95D438` | `0x963598` | conditions (`int`) |
| `+0x339C` | `0x95D43C` | `0x96359C` | air temperature |
| `+0x33A0` | `0x95D440` | `0x9635A0` | track temperature |
| `+0x33A4` | `0x95D444` | `0x9635A4` | air density |
| `+0x33A8`, `+0x33AC`, `+0x33B0` | `0x95D448`… | `0x9635A8`… | wind vector: −sin(direction) × speed, 0, −cos(direction) × speed |

### What the physics does with it

The physics reads the fields on every step, so a change takes effect at once.

| Value | Effect |
| ----- | ------ |
| Air density | scales what the engine takes in, as density / 1.225 (`0x1cfa90`), and the aerodynamic forces (`0x1d4550`) |
| Air temperature | cools the engine (`0x1cfa90`) and the tyres (`0x1d2fd0`) towards it; the tyres start at it when the kart is reset (`0x1db110`) |
| Wind | aerodynamic forces and engine cooling use the speed relative to it |
| Track temperature | heat exchange with a tyre in contact, multiplied by the wetness (`0x1d1850`): **no effect on a dry track** |

To read the result: engine temperature, the one on the dash, is a `double` at `kart+0x23CF8`; `kart+0x25CB0` points to the three temperatures of tyre 0 (`double`).

Wetness lowers the grip in two steps (`0x1e3460`): on hard surfaces the friction goes from the surface's dry to its wet value between wetness 0 and 0.1, and drops further with more water.

### Air density

At 1.0 kg/m³ the idling KF1 stalled within 4 s without throttle (observed). Less air with the same fuel makes the [mixture](engine-and-drivetrain.md) too rich: 0.0723 against the best 0.0555, which leaves about half of the idle throttle. With the carburettor value at vehicle `0x23CD0` set to 0.0453, so that the mixture was 0.0555 again, the motor idled at 36.5 rps at the same density and the kart drove off. At 3.44 the mixture is far too lean instead (derived).

**A script that changes the density should multiply `0x23CD0` by density / 1.225.** This keeps the idle only from about 0.6 to 1.5 kg/m³. Observed with the KF1, started at 60 rps or less, without throttle:

| Density | Carburettor value unchanged (0.059) | Scaled |
| ------: | ----------------------------------- | ------ |
| 0.6 | stalls | idles at 37.6 rps |
| 1.0 | stalls; on full throttle it runs on | idles at 36.3 rps |
| 1.5 | not tried | idles at 33.5 rps |
| 2.0 | not tried | stalls; on full throttle it runs |
| 3.44 | stalls, on full throttle too | stalls, on full throttle too |

Above that the engine brake is the likely reason: it grows with the density as well (inferred). Engine calls 481 and 482 set `0x23CD0` back to the value of the setup (`0x1d0910`), so write it again after them.

### How the server makes the weather

The settings are at `0x410388` (realistic), `0x41038C` (conditions), `0x410390` (track conditions, `float`), `0x410394` (temperature), `0x410398` (wind direction), `0x41039C` (wind speed) and `0x410380` (dynamic surface disabled). They come from the `[settings]` of a test session (see [launch.md](launch.md)) or the `[weather]` and `[dynamicsurface]` sections of a server's file (`0x37dd0`: `realistic`, `conditions`, `temperature`, `wind_direction`, `wind_speed`, `track_conditions`; `disable`, `persistent`).

**Realistic off:** the settings are taken as they are. The wind direction counts in steps of 45°, and `track_conditions` is the wetness at the start, `0`–`1`. Every session of the event gets the same weather.

Track temperature and density are worked out in both cases (`0x96cf0`):

- Track temperature: air × 1.1 × (1.5 ± 0.1) when clear, air × 1.1 × (1.05 ± 0.05) otherwise.
- Density: p × 100 / (287.12 × (T + 273.15)), with p = (1030 when clear, else 1000, ± 5 hPa) / 2^(altitude / 5500).
- The altitude is `[track] altitude` in the track's `.ini`, default `0`. The stock tracks that give one have it under `[info]`, where this read does not find it, so they count as sea level (observed on `essay`).

**Realistic on** (`0x96cf0`), from the track's `.ini`:

| Section and key | Default | Use |
| --------------- | ------- | --- |
| `[weather]` `cloudy_prob`, `rainy_prob` | `0` | one random number: below `cloudy_prob` is cloudy, below the sum is rainy, else clear |
| `[weather]` `air_temp_base`, `air_temp_range` | `20`, `0` | base ± range; × 0.8 when cloudy, × 0.7 in rain |
| `[weather]` `wind_speed_base`, `wind_speed_range`, `wind_direction` | `0` | base ± range, not below 0 |

The stock tracks set only the two probabilities, so their air is 20, 16 or 14 °C and there is no wind.

Wetness at the start is `1` in rain, else `0`.

Later sessions of a race event start from an earlier one:

- Qualifying from practice, the races from warmup, even if no warmup is held (`0x97360`): same conditions, air ± 2 °C, a little wind drift. Here the factor is × 0.8 in rain too, so rain at 14 °C in practice is 16 °C in qualifying.
- Warmup from practice (`0x97950`): cloudy or clear is rolled again with `cloudy_prob`, air ± 3 °C. **It never rains in a warmup, so realistic races are never rainy either.**
- Both keep air and wind within base ± range, so on the stock tracks, with range 0, nothing drifts.
- Both read the wind range from `wind_temp_range`, not `wind_speed_range`.

### Sky and light

`0x1a1b0(track index, conditions)` reads the block `clear`, `cloudy` or `rainy` of the track's `.amb` and applies it: `ambient`, `sun_color`, `fog` (`density` and colour), `sky`, `sky2`, `sky3` (each with `_rot` and `_height`) and `sky_color`. It ends with engine call 73, which works out the light on the track's static objects again. It leaves the sun's direction alone: one set with engine call 180 stays (observed).

It does nothing if `0x8F15B4`, the conditions of the scene, already has that value. Write `-1` there first to force it, for example to get the track's own light back (observed). The game calls it at session start and, in replays, on every frame. `0x8F15B0` holds the number that picks the sky.

At session start (`0x85550`) `0x19cb0(wind speed, wind direction)` follows, with the two `float`s at `+0x10` and `+0x14` of the weather record. It makes engine call 149 on the track model, which sets the wind that moves the flags. It has nothing to do with the light.

How to switch or fade the weather while somebody drives, and what does not follow by itself, such as the tyres, is in [live-conditions.md](live-conditions.md).

## Wetness, rubber, marbles and deformation

Each world keeps these at world `+0xCE8` ("track part"). A cell value is an `int`, value × 2,147,483,647.

### Whole-track wetness

| | World 1 | World 2 |
| - | ------- | ------- |
| Value (`int`), world `+0xE10` | `0x95AEB0` | `0x961010` |
| Changed flag (byte), `+0xE14` | `0x95AEB4` | `0x961014` |
| As `float`, `+0xE1C`; renewed by engine call 343, which the client makes each frame for world 1 | `0x95AEBC` | `0x96101C`, stays `0` (observed) |

Only a world with a non-zero `int` at `+0xCE0` simulates the wetness: world 2 has `1`, world 1 has `0` (observed). This doesn't depend on the dynamic surface, so a server that disables it still has a track that gets wet and dries. Every 10 s of simulated time, `0x1e8530` adds the sum of these to the whole-track value and to every cell:

- **Rain:** `+1/108`. From dry to wet that alone takes 18 minutes.
- **Drying:** with h = 100 / air temperature − 1, `−10 / (3600 × h)`; 1.5 times that when clear. At or below 0.1 °C nothing dries. At 20 °C a wet track needs about 4 hours, 2 h 40 min when clear.

### The grids

A track has up to four sets of grids, one per ground area `0`–`3`, laid along the centre line. The set for area 0 is at track part `+312`, the others at `+608`, `+904` and `+1200`. The engine calls below, drying, the files and the network only touch area 0's. Offsets in the first set, from the track part:

| Offset | Content |
| ------ | ------- |
| `+312`, `+316`, `+320` | cell length, cell width, left edge (`float`) |
| `+328`, `+336` | rows, cells per row; row × cells per row + column is the index |
| `+352`, `+360`, `+364` | cells in all, cells per block, blocks |

Pointers per grid; the addresses are world 1's, world 2's are `+0x6160`:

| Rubber (groove) | Marbles | Wetness | Content |
| --------------- | ------- | ------- | ------- |
| `+368`, `0x95AEF8` | `+448`, `0x95AF48` | `+528`, `0x95AF98` | the grid |
| `+376` | `+456` | `+536` | changed flag per block (byte) |
| `+392` | `+472` | `+552` | baseline of the loaded track |
| `+400`, `0x95AF18` | `+480`, `0x95AF68` | `+560`, `0x95AFB8` | what the own tyres changed and the client has not sent; null in world 2 (observed) |
| `+408` | `+488` | `+568` | changed flags for that |
| `+424` | `+504` | `+584` | byte copy for drawing |

With the dynamic surface disabled there are no grids (`0x2598a0`), and the wheels use the whole-track wetness (`0x250fe0`).

What the tyres do to it (`0x1d1850`), written into the grid of own changes: they add rubber (less in the wet), throw marbles to the side, clear marbles they roll over, push water away, and dig into soft ground.

What it does to the tyres: grip is multiplied by 1 + 0.03 × rubber − 0.06 × rubber × wetness on surfaces 0–3, 6 and 8, so a rubbered line is worse than a clean one in full wet. Dirt picked up from marbles, grass and sand takes up to 30 %.

Per wheel, in the vehicle object at `0x25510 + 2152 × wheel`. For wheel 0, as probe addresses:

| Address | Content |
| ------- | ------- |
| `kart+0x25B80` | surface (`int`) |
| `kart+0x25B84` | rubber |
| `kart+0x25B88` | wetness |
| `kart+0x25B8C` | marbles |

Under an occluder (a roof, from the track's `.roc`) the wetness counts as 0 (`0x1e52d0`), and no drops fall on the visor.

### Engine calls

The first argument is always the world, and calls on a grid take the area next, which has no effect except in 346 and 347. "Block" calls work on part of a grid; the network code uses them.

| Id | Engine function | Arguments after the world | What it does |
| -- | --------------- | ------------------------- | ------------ |
| 317 | `0x1e5880` | | Sets the rubber back to the loaded track's |
| 318, 319 | `0x1e58e0`, `0x1e5910` | area, out | Pointer to the own changes; to the rubber grid |
| 320 | `0x1e5940` | area, data, block | Copies one block out of a whole grid at `data` (observed) |
| 321, 322 | `0x1e5970`, `0x1e59a0` | area, data, block | Set a baseline block, add to a block; `data` is the block alone |
| 323 | `0x1e59d0` | | Byte copy of the grid, for drawing |
| 324, 325 | | file | Save, load a `.grv` |
| 326 | `0x1e5a00` | `float` | Factor on rubber laid down and on marbles thrown and cleared |
| 327–335 | | | The same for marbles: reset, pointers, blocks, byte copy; 334 (`0x1e60c0`) and 335 (`0x1e60f0`) save and load a `.mrb` |
| 336 | `0x1e5be0` | | Sets the wetness back to the baseline |
| 337 | `0x1e5c10` | `float` 0–1 | Sets the wetness everywhere |
| 338–342 | `0x1e5c70`–`0x1e5d90` | | Pointers and blocks of the wetness. 339 also gives a pointer to the whole-track value; 340–342 take one before `data`, and either may be null |
| 343 | `0x1e5e20` | area, out pointer, … | Whole-track wetness as `float`, and the byte copy of the grid |
| 344 | `0x1e6120` | file | Saves a `.wet` |
| 345 | `0x1e5ed0` | `float` | Factor on water pushed away |
| 346–348 | | | Sizes of the grids |
| 349–356 | | | The same for the deformation (16.16 heights, `.dfm`) |
| 357 | `0x1e6030` | `float` | Factor on the deformation |
| 369 | `0x1e51f0` | weather record | Sets the weather of the world |

Calls 371 and 372 have nothing to do with the weather: they create invisible solid boxes and switch them on, see [physics-worlds.md](physics-worlds.md#boxes-from-a-script).

Calls 326, 345 and 357 get `groove_multiplier`, `wet_multiplier` and `deformation_multiplier` from `[testing]` in the profile's `profile.ini` (`0x11b3c0`, `0`–`20`, default `1`). On the track the game makes them on every frame for world 1 (`0x123cd0`), so a script has to change the values at `0x66E094`, `0x66E098` and `0x66E09C` instead.

The client sends what its own tyres changed; the server adds it to its grids and sends the changed blocks back (`0xb2a30`, `0x85410`). The network layer finds those by itself: engine call 769 (`0x302ee0`) gives it the grids of world 2, and it keeps a copy of each to compare with (comparison inferred). So a cell written straight into memory reaches the clients too.

When an event starts, and each time it comes back to waiting for its first session unless `[dynamicsurface] persistent` (`0x410384`) is set, the server puts rubber, marbles and deformation back to the track's own (`0x9acd0`). In a test session it then loads `testing.grv`, `testing.mrb` and `testing.dfm` from `profiles\<profile>\tracks\<track>\` (with a layout, its folder below that), which the game writes when it leaves the session (`0xb1b90`).

| File | Loaded by the track's name (`0xa8de0`) | From a saved race |
| ---- | -------------------------------------- | ----------------- |
| `.grv`, `.dfm` | yes, optional; `<layout>\<layout>.grv` for a layout | yes |
| `.mrb`, `.wet` | no | yes |

A server with `[race] save` writes all four as `<date>-<track>.*` next to an `.ini` (`0x995d0`), and `[race] resume` reads them back (`0x37dd0`).

With `[edit] groove = 1` in `global.ini`, a key combination on the track saves `temp.grv` (`0x123cd0`; `[edit] deformation` does the same for `temp.dfm`).

## Particles

Six pools, set up in `0x74270` from `effects\particles\<name>.cfg`. Each is 36,048 bytes and holds up to 1,000 particles:

| Pool | Address | Made when |
| ---- | ------- | --------- |
| smoke | `0x69EE00` | hard surface, wetness ≤ 0.01, slip × load above `min_slip` |
| dust | `0x67BA60` | surfaces 4, 7, 10 and 11, wheel speed at least `min_speed` |
| sand | `0x696120` | surface 5, same rule |
| water | `0x6A7AE0` | hard surface, wetness ≥ 0.1, same rule |
| sparks | `0x684740` | a vehicle touching concrete, armco or another vehicle, faster than `min_speed` (`0x55d70`; pairs in the 12 × 12 bytes at `0x6B0D00`, observed). It has room for 10 contacts, but engine call 417 gives it up to 20: with more than 10 the game crashes at `0x56073` (observed with five spawned karts in a heap). The hook lowers the 20 to 10; four karts in one place then did no harm (observed) |
| exhaustsmoke | `0x68D440` | throttle, and engine speed below the engine's `exhaust/smoke/max_rpm`, most at `top_rpm` |

Hard surfaces are 0–3, 6 and 8, as the 512 struct counts them.

| Pool offset | Content |
| ----------- | ------- |
| `+0x0`, `+0x4` | handle for the simulation (376), handle for drawing (191) |
| `+0x8` | particles alive now |
| `+0xC` | list of 36 bytes each: position, colour (RGBA bytes), velocity, size, a byte whose upper bits pick the picture |
| `+0x8CAC` | kind: `0` dust, sand and water, `1` smoke, `2` sparks, `3` exhaust smoke |
| `+0x8CB0` | `min_speed`, m/s |
| `+0x8CB4` | `min_slip` |
| `+0x8CB8`, `+0x8CBC`, `+0x8CC0` | `exit_speed_scale`, `exit_angle`, `exit_variance` |
| `+0x8CC4` | `frequency` |
| `+0x8CC8`, `+0x8CCC` | `size_speed_scale`, `size_slip_scale` |

- Which of these a pool reads depends on its kind: only the smoke has `min_slip`, and it has no `min_speed`; the exhaust smoke has neither; the sparks have no size scale.
- The remaining keys (`max_life`, `gravity`, `friction`, `start_size`, `end_size`, colour and alpha keys) are copied into the engine when the file is loaded.
- The simulation (`0x1991f0`) moves particles by gravity and friction only. The wind has no effect on them, and a positive `gravity` lifts them.
- `texture_slots` is given to 193: 2 to the power of it is how many pictures lie side by side in the texture. `motion/scale` goes to 194: seconds of flight that a streak is long.
- **A simulation moves its particles only on the 30 ms tick**, while a session runs, and all of a set go through the same colours. In a replay it rests, and the game draws what was recorded (read).
- It divides by `friction`, so that must not be `0` (read).

### How a simulation keeps its settings

Handle of the pool, looked up with `0x1c0910` in the table at `0x6219E8`, gives the record (`0x197fc0`, `0x1991f0`; read):

| Offset | Content |
| ------ | ------- |
| `+0`, `+8` | places for particles; pointer to them, 76 bytes each |
| `+16`, `+20`, `+24` | gravity, friction, life |
| `+28`, `+32` | size at the start and at the end |
| `+36`, then `+40`, `+80`, `+120` | number of colour keys; five pairs of time and value for red, green and blue |
| `+160`, `+164` | number of alpha keys; five pairs of time and alpha |
| `+204`, `+208`, `+212` | factors for red, green and blue. The game passes 1. A product above 1 spills into the next colour |
| `+216` | table of the sources |

So a script can tint, resize and thin out the game's own smoke in memory, together with `frequency` of the pool. All are read on each tick, so a change also shows on particles that are there already. The pools are loaded some time after `RaceEvent` (step 7 of the loader at `0x87260`) and freed in `0x962f0` after `RaceDeinit`.

### Particles of a script's own

With a drawer alone, without a simulation: 191, 193 for a picture, then 192 with an own list before call 66 of each frame. The list stays until the next 192.

- Without a texture they are plain squares in their colour (observed).
- 193 takes the game's textures, such as `effects\particles\smoke.tga`, and own files. A missing one gives `1`, and the drawer keeps the texture it had (observed).
- 192, 193, 194 and 195 give `1` for a drawer that doesn't exist (observed). 192 doesn't check the count.
- 194 makes a rectangle from the place back along the velocity, longer than its size by speed × scale. One that stands still, or flies straight at the camera, doesn't show. No call takes it back; bit 4 of the drawer's first `int` is the switch (read).
- They are lit as a whole by the sun. `0x2a3da0(drawer)` switches that off, so they keep their colour in the dark; only the lamp glows use it, and no engine call leads there.
- They are drawn in the order of the drawers and of the list, not by distance, and in every view.

Simulation calls: 376 create a set, 377 free it, 378 add an emitter, 379 remove one, 380 place an emitter `(set, emitter, position, normal, radius)` or stop it (null position), 381 its rate and size, 382 its velocity and spread, 383 fetch the particles. The game does this for every kart in `0x75ba0`.

## Skid marks and spray trails

| | Skid marks | Wake |
| - | ---------- | ---- |
| Strip handle | `0x68D418` | `0x684730` |
| Texture | `effects\skid.tga` | `effects\wake.tga` |
| Segments | 4,000, the oldest is overwritten | 400, each gone after 0.1 s |
| Count now | `0x6A7AD0` | `0x69EDF0` |
| Data | pointer at `0x6B0E30`, next index `0x6B0E38` | pointer at `0x68D420` |
| Made when | hard surface, wetness ≤ 0.01, slip × load above 2; darkest from 9 | hard surface, wetness ≥ 0.1 |

A new segment starts every 0.4 m. A segment is 88 bytes: `+0x0` joined to the one before, `+0x4` start of the one before, `+0x10`, `+0x14` width at start and end, `+0x18` start, `+0x24` end, `+0x30`, `+0x3C` normals, `+0x48`, `+0x4C` colours, `+0x50` texture position, `+0x54` length.

`0x53350` starts a skid mark and `0x53600` continues one. Both also hand the segment to the replay recorder.

## The visor

`0x1bcb0` loads two layers, `0x1e8c0` updates them on every frame:

- **Dirt** (`effects\visor\dirt.cfg`): up to 50 spots, one more for every 3,000 of the `float` at `0x139C` in the 512 struct.
- **Rain** (`rain.cfg`, `rain_params.cfg`): only with conditions `2`, taken from the session record. Drops per second = `genrate_base` + `genrate_speed` × speed; at most 50 drops of 488 bytes at `0x408FB0`. `genrate_base` is at `0x408F88`, `genrate_speed` at `0x408F8C`, and both can be changed live (`genrate_base` observed).

There is no falling rain in the calls read here: rain is the visor, the sky, the wet track and the spray. The game has no rain sound file either, only wet versions of the tyre sounds (`*_wet.wav` in `effects.pkz`).

## Engine calls 162–247: drawing

These are general drawing calls, not only effects. "No caller" means the game never makes the call.

### Viewports and visor layers (162–179)

Ten viewports of 1,872 bytes at `0x970CC0`. On the track the player's view is viewport `0` (observed).

| Id | Engine function | Arguments | What it does |
| -- | --------------- | --------- | ------------ |
| 162 | `0x2a5630` | `(out)` | Creates a viewport, `0`–`9`. Make calls 164 and 163 for it in the same frame: 162 alone crashed the game in the next one (observed, see [lifetimes.md](lifetimes.md#all-resources)) |
| 163 | `0x2a57e0` | `(viewport, view)` | Shows a view (176–179) in it |
| 164 | `0x2a5720` | `(viewport, left, right, top, bottom, near, far)` | Its rectangle, `0`–`1`, and depth range |
| 165 | `0x2a5810` | `(viewport, on)` | `+0xB4`: the main viewport, spread over side screens and preferred in VR |
| 166 | `0x2a5830` | `(viewport, on)` | `+0xBC`: for a view whose matrix is mirrored. It turns the culling and the planes of the view volume round. With a normal camera the picture is black; with a camera whose right vector is negated it is the normal picture, left and right swapped (observed). The engine sets it itself for mirrors; no caller in the game |
| 168 | `0x2a57b0` | `(viewport, no reflection, no 3D grass, no marbles)` | `+0x190`, `+0x194`, `+0x198`: the switches `0x9770D0`, `0x9770D4` and `0x9770D8` of [rendering.md](rendering.md) for one viewport (the first two observed); no caller |
| 167 | `0x2a5850` | `(viewport, on)` | `+0xB8`: keeps it in the 4:3 part of the screen; no caller |
| 169 | `0x2a5c40` | `(viewport, on)` | `+0x8`: hides it (observed: black screen); no caller |
| 170 | `0x2a5ad0` | `(viewport)` | Frees it and its layers |
| 171 | `0x2a5c60` | `(viewport, layer 0 or 1, file)` | Loads a visor layer |
| 172, 173 | `0x2a6090`, `0x2a6340` | | Checksums of a layer's textures; no caller |
| 174 | `0x2a63f0` | `(viewport, layer, float, drop count, drops, trail count, trails)` | Sets the drops: 24 bytes each with x, y, angle, size, picture `0`–`1`, strength (inferred). Trails are 48 bytes: both edges at the start (4 `float`s), both at the end (4), texture position at start and end, strength at start and end. The `float` is the opacity of the layer's own picture (`0x2b48a0`, read); rain has none and sends `0` |
| 175 | `0x2a6620` | `(viewport, layer)` | Hides the layer |
| 176–179 | | | Views, see [engine-calls.md](engine-calls.md#views-176179) |

### Lights (180–185)

100 lights of 60 bytes at `0x96F540`. The track's sun is the light in `0x8F15A8`.

| Id | Engine function | Arguments | What it does |
| -- | --------------- | --------- | ------------ |
| 180 | `0x2a6d20` | `(light, x, y, z)` | Direction |
| 181 | `0x2a6cf0` | `(light, r, g, b)` | Colour |
| 182 | `0x2a6ca0` | `(out, type)` | Creates one: `0` directional, `1` point, `2` spot |
| 183 | `0x2a6d90` | `(light)` | Frees it |
| 184 | `0x2a6dd0` | `(out, .lgh file, glow file or null)` | Loads a set of lights |
| 185 | `0x2a7600` | `(set)` | Frees the list, but not its lights: remove them with 183 first, see [below](#lamps-at-night) |

### Lamps at night

184 loads a `.lgh` file, also one of a script's own; no stock track has one. The format (keys read, values observed unless marked):

```ini
num_lights = 1
light0
{
	type = 1
	color
	{
		red = 4.0
		green = 3.6
		blue = 2.8
	}
	position
	{
		x = 0
		y = 4
		z = 0
	}
	attenuationfactor = 40
}
```

- `type`: `1` point, `2` spot. A spot also has the blocks `direction` (`x`, `y`, `z`) and `spot` (`innerangle`, `outerangle`, `falloff`), with the angles of the full cone in degrees.
- `attenuationfactor` *a*: full strength up to √*a* metres, then falling as *a* / distance², and nothing from 16 · √*a* metres on (`0x2a7670`, read; used for the track's static objects). With 40 that is 6.3 m and 101 m. Colours may be above 1.
- Karts and models take the light at once, the track's static objects (walls, fences, boards) only after the next call 73.
- **The ground of stock tracks takes no light from lamps.** On `essay`, `genk`, `lonato` and `zuera` road and grass stayed black under a lamp that lit the kart, on `essay` even with a colour of 60 (observed). So lamps don't make a stock track drivable at night: leave enough ambient light or sun. Only the project's own test track had a lit road; its ground is probably built differently (inferred).
- **To move a lamp, write its record**; there is no call for the place of one (read). 60 bytes: `+0` in use, `+4` type, `+8` position, `+20` 1 / *a*, `+24` direction *towards* the lamp, `+36` colour, `+48` and `+52` cosine of half the inner and outer angle, `+56` falloff. 182 takes the first record that is not in use, and 183 clears it.
- **Record 0 must stay free for the sun.** The renderer takes the direction of all shadows from it at a fixed address (`0x2b4f40`, `0x2a2d80`, `0x2a7bb0`; read), whatever light it holds. When the plugin callback `RaceEvent` comes, the sun doesn't exist yet, so 182 gives out number 0. Create a second light then and free the first; the loader (`0x176b0`) leaves the others alone (observed).
- 73 leaves the light of a lamp on the static objects until the next 73. So the hook switches the lamps of scripts off (`+0`) while 73 runs: they light karts and models only.
- A strip is lit as a whole by the lamps near it.
- **185 frees the list but not the lights** (`0x2a7600`). After 185 and 73 all still shone; after 183 and 73 they were gone (both observed). Remove each light with 183 first, or its place among the 100 is lost. The set's record is at `0x96F440` + 24 · n: count at `+4`, pointer to the list at `+8`.
- On the test track, at night (71 and 181 almost black), a lamp 4 m up with the values above took the lower part of the picture from 4, 4, 6 to 77, 74, 70; daylight gives 93, 93, 92. Road and lines are clear around the lamp and dark beyond. Colour 1, 0.9, 0.7 with an `attenuationfactor` of 15 is weak.

### Text (186–190)

| Id | Engine function | Arguments | What it does |
| -- | --------------- | --------- | ------------ |
| 186 | `0x2a41e0` | `(out, file)` | Loads a `.fnt` |
| 187 | `0x2a51a0` | `(font, x, y, size, colour, text, align)` | Draws text; align `1` centres it on x, `2` ends it at x, else it starts at x |
| 188 | `0x2a5510` | `(font)` | Releases it |
| 189 | `0x2a50b0` | `(font, x, y, size, colour, text)` | Draws text without correcting for the screen's shape; no caller |
| 190 | `0x2a5370` | `(out width, font, size, text)` | Width of a text; no caller |

### Particles and strips (191–203)

How to draw with strips, and the layout of a segment, is in [world-drawing.md](world-drawing.md#strips-198203). How many places the game itself uses in this and the other fixed arrays is in [lifetimes.md](lifetimes.md#runtime-check-2026-12-22-release14).

| Id | Engine function | Arguments | What it does |
| -- | --------------- | --------- | ------------ |
| 191 | `0x2a2ce0` | `(out, max)` | Creates a particle drawer |
| 192 | `0x2a3b20` | `(drawer, particles, count)` | Copies its particles, 36 bytes each as [above](#particles). Does not check the count against the maximum |
| 193 | `0x2a3b90` | `(drawer, texture, slots)` | Its texture |
| 194 | `0x2a3d20` | `(drawer, scale)` | Motion streaks |
| 195 | `0x2a3f70` | `(drawer)` | Frees it |
| 196, 197 | `0x2a4010`, `0x2a4140` | | Checksums; no caller |
| 198 | `0x2a1620` | `(out, max, texture, texture length, min corner, max corner, cell size, flag)` | Creates a strip set, at most 10: skid marks, the grid's lines, the racing line. Texture length is the metres of strip per repeat of the texture. The corners may be null: no bounds, and no cells. Flag `1` leaves the set out of the track's video screens. If the texture can't be read, it returns `1` and gives no handle, but keeps the place at `0x975600`; 199 with that place + 1 frees it (observed) |
| 199 | `0x2a2810` | `(set)` | Frees it |
| 200 | `0x2a1e70` | `(set, index, segment or null)` | Sets or clears one segment of 88 bytes |
| 201 | `0x2a1f70` | `(set, count, segments)` | Replaces all |
| 202 | `0x2a2a00` | `(set, visible)` | Shows or hides it |
| 203 | `0x2a2a40` | `(set, colour)` | One colour for all; only works on sets without bounds (observed) |

The racing line is the set in `0x8F1694`; `0x1b7c0(on)` shows and hides it with 202. While the line is on, the game makes 202 and 203 for it in every frame. 203 has no effect there, as the set has bounds. To hide the line, a script must send 202 with `0` in every frame, between 176 and 66 (observed). The start grid's lines are in `0x8F1684`.

### Labels, reflections, shadows, glows (204–232)

| Id | Engine function | Arguments | What it does |
| -- | --------------- | --------- | ------------ |
| 204–209 | `0x2a0810`, `0x2a0960`, `0x2a09e0`, `0x2a0a90`, `0x2a08c0`, `0x2a0900` | create a set, add a label, set its text and place, remove it, show the set, free the set | Labels in the 3D scene (inferred: name tags) |
| 210–213 | `0x29fa80`, `0x29fc10`, `0x29fc50`, `0x2956a0` | create, set, free, `(model, map)` | Live reflection map, and giving it to a model |
| 214–216 | `0x29fe10`, `0x2a02b0`, `0x2956e0` | create from a cube of six pictures, free, `(model, map)` | Fixed reflection map; 214 and 215 have no caller |
| 217 | `0x295720` | `(model, on, reflection, darkening, wetness)` | Wet look of the track. `0x19860` turns it on from a wetness of 0.01 and passes 0.35 and 0.45 every frame. Reflection: `0` none, `1` strong. Darkening: `0` keeps the bright dry road, `1` is almost black (observed) |
| 218–222, 227 | `0x27f810`, `0x27fb60`, `0x27fbc0`, `0x27ff50`, `0x27ffd0`, `0x27feb0` | `(out, size)` create; `(set, model, file)`, `(set, model, file, name)`, `(set, model, loaded model)` add; `(set, model, visible)`; `(set)` free | Shadow sets: the meshes that cast a kart's shadow |
| 223–226, 228 | `0x27f8d0`, `0x27fc30`, `0x27fc90`, `0x280030`, `0x27ff00` | the same without the visible call | The same for the soft shadow below the kart (`ambientshadow` in the `gfx.cfg` files) |
| 229–232 | `0x2a0350`, `0x2a06e0`, `0x2a0780`, `0x2a0750` | create, set, free, one value | Glows around lights; no caller, 184 uses the functions itself |

A model's shadow set (read): 218 with a size (the game takes `512` for karts, from `0x66C4A8`), then 219 with the model and the file that it is from, which is loaded a second time and whose objects follow those of the model by their names, also in a clip. It follows the model's place, hiding and opacity. 222 frees it, and has to come before 92.

**An ordinary model casts a wrong shadow** (observed): it has the complementary colour of its textures, light blue under an orange cone and green under a magenta flag. Of a marshal, whose mesh is bent by bones, most was missing. Karts have models of their own for it (`*_s.edf`), so a script would need one too.

### 2D drawing and widget events (233–247)

Positions are `0`–`1`, `(0, 0)` at the top left. When to call these, the picture formats and the UI events are in [ui.md](ui.md#drawing).

| Id | Engine function | Arguments | What it does |
| -- | --------------- | --------- | ------------ |
| 233 | `0x2a8a20` | `(out, file)` | Loads a picture |
| 234 | `0x2a8a30` | `(out, file, paint)` | The same with a `.pnt` file whose pictures replace those of the same name; no caller |
| 235 | `0x2a9130` | `(picture, left, top, right, bottom)` | Draws it |
| 236 | `0x2a9200` | `(picture, cell, left, top, right, bottom)` | Draws one cell of an `.arr` picture; no caller |
| 237 | `0x2a8b70` | `(picture, position)` | Picks the frame of an animated `.frm` picture, `0`–`1` |
| 238 | `0x2a8b10` | `(picture)` | Releases it |
| 239 | `0x2aa050` | `(4 points, colour)` | Quad |
| 240 | `0x2aa4a0` | `(picture, 4 points, colour)` | Quad with a picture |
| 241 | `0x2a9850` | `(left, top, right, bottom, colour)` | Filled rectangle |
| 242 | `0x2a9b00` | the same | Outline of a rectangle |
| 243 | `0x2a9690` | the same | Filled, without correcting for the screen's shape |
| 244, 245 | `0x2a9d60`, `0x2a9bd0` | `(x0, y0, x1, y1, colour)` | Line between two points; 245 without that correction |
| 246 | `0x16f4b0` | `(out, out, out, out text)` | Reads the widget event that game event 3 is being raised for (set by `0x16f420`) |
| 247 | `0x16f5b0` | four `int`s | Answers when game event 3 asks (`0x16f530`) |

Game event 3 is handled in `0x11f460`, which looks the event up in the table at `0x66C4E0`.

## Engine calls 888–923: recordings

**888–895: laps for the trainer** (`profiles\<profile>\trainers\*.trn`, magic `GHS`). Up to ten recordings of 35,872 bytes; their pointers are at `0x66BFA0`.

| Id | Engine function | What it does |
| -- | --------------- | ------------ |
| 888, 889 | `0x16bb60`, `0x16bc90` | Create, free |
| 890 | `0x16bdb0` | `(recording, out pose, time)`: pose at a time, interpolated |
| 891 | `0x16c1f0` | `(recording, pose, time)`: append |
| 892 | `0x16bd70` | Clear |
| 893, 894, 895 | `0x16c380`, `0x16c5f0`, `0x16c7b0` | Load, read only the header, save |

**896–923: the replay recorder** (magic `RPY`). Up to ten recorders, their pointers at `0x66BF00`, each with up to 50 channels.

| Id | Engine function | What it does |
| -- | --------------- | ------------ |
| 896, 901 | `0x19b9b0`, `0x1a1ce0` | Create, free |
| 897, 898, 899 | `0x19bb20`, `0x19bbf0`, `0x19bce0` | Add a channel: entries, poses, grid |
| 900 | `0x19bed0` | Allocate the buffer |
| 902, 903 | `0x1a0060`, `0x1a0190` | Write, read a list |
| 904, 905 | `0x1a02d0`, `0x1a0480` | Write, read one entry |
| 906, 907 | `0x1a05b0`, `0x1a0710` | Count the entries that are set, get the n-th |
| 908, 909 | `0x1a08c0`, `0x1a0df0` | Write, read a grid |
| 910, 911, 912 | `0x1a1010`, `0x1a1260`, `0x1a13b0` | Write, read a pose; its first and last time |
| 913, 914, 915 | `0x1a14f0`, `0x1a1700`, `0x1a1830` | Begin, end, read an event with a duration |
| 916, 917 | `0x1a19b0`, `0x1a1b00` | Count such events, get the n-th |
| 918 | `0x1a1c70` | `(recorder, out start, out end)`: the time recorded |
| 919 | `0x19e5a0` | Finish a frame of 30 ms |
| 920 | `0x19e480` | `(recorder, time)`: go to a time |
| 921, 922, 923 | `0x1a1f20`, `0x1a2960`, `0x1a33c0` | Load, save (from, to), read only the header |

A replay also holds the weather conditions, particles, skid marks and the four surface grids, so all of them follow the replay's time.

## Runtime check (2026-12-22, `release14`)

Steam's `kart.exe` with the probe, a test session alone on the test track. Settings: `weather_realistic=0`, `weather_conditions=2`, `temperature=30`, `track_conditions=0`, `wind_direction=2`, `wind_speed=5`. The expected values were worked out from the code before the run.

| Check | Expected | Observed |
| ----- | -------- | -------- |
| Record in both blocks | `2`, 30, 33–36.3, 1.14–1.15, 5, 90 | `2`, 30, 35.47, 1.1458, 5, 90 |
| Wind vector in worlds 1 and 2 | (−5, 0, 0) | (−5, 0, 0) |
| Wetness in world 2, rain at 30 °C | +0.00807 every 10 s | 0 → 0.008069 → 0.016138 → 0.024206 → 0.032275 |
| World 1 | follows world 2 | the same values, up to 2 s later |
| 369 on world 1 with 10 °C, 12 °C, 20 m/s from 180° | world 1 changes, world 2 does not; wind (0, 0, 20) | as expected |
| 337 `(2, 0.8)` | world 2 at once, then world 1 and the wheel | world 1 and wheel 0 at `0.8` after 1.8 s |
| `0x1a1b0(5, 0)`, then `0x19cb0` | blue sky instead of rain clouds | yes, in a screenshot |
| Full throttle at wetness 0.1 | water, no smoke, no skid marks | 124 water particles, 12 wake segments, 0 and 0 |
| Wetness 0, `min_slip` of the smoke set to 0, turning | smoke, no water | 346 smoke particles, 38 skid segments, 0 water |
| 337 on world 1 only, to 0.5 | overwritten by the server's next change | back to the server's value within 1–4 s |
| 369 on world 2 with conditions 0 at 10 °C | −0.000463 every 10 s | −0.000463 |
| The same with conditions 2 | +0.008951 every 10 s | +0.008951 |

A second set of runs in new sessions; speeds are after about 5 s on the straight of the test track:

| Check | Expected | Observed |
| ----- | -------- | -------- |
| `+0xCE0` of worlds 1 and 2; grids of own changes | `0` and `1`; world 2 has none | yes |
| One rubber cell of world 2 set to 0.5 in memory | the same cell in world 1 | yes, within 3 s, without setting the changed flag |
| 320 on world 2 with a grid full of 0.5, both blocks | wheel 0 reads rubber 0.5 | yes, within 3 s |
| Full throttle from standstill, four times unchanged | the same speeds | 10.09–10.12 m/s in the fifth reading |
| The same without the 5 m/s headwind | faster | 10.73 m/s |
| 30 m/s from behind, from the front | faster, slower | 3.3 instead of 2.0 m/s²; pushed backwards, engine stopped |
| Density 1.3 instead of 1.145 | faster | 13.9 instead of 10.8 m/s |
| Density 0.4, 1.0, 3.44 | slower, slower, faster | the engine stops on full throttle in all three; at 1.0 the cause is the mixture, at 3.44 not the mixture alone, see [Air density](#air-density) |
| Air at −20 °C | tyres cool from 30 °C | 27.3 °C |
| Track at 90 °C, dry | tyres as before | 30.02 °C, the same as at 35 °C |
| Track at 90 °C and 0 °C, wet | tyres warm, cool | 31.4 °C, 29.4 °C |
| Braking from 10 m/s at wetness 0, 0.1, 1 | longer each time | about 7.0, 5.2 and 3.9 m/s² |
| `genrate_base` set to 0, then 20 | no new drops, then many | none in 5 s, then all 50 in use |
| Viewport 0 `+0x8` set to 1, then back | view gone, then back | black screenshot, then the view |
| Exhaust smoke, full throttle from standstill | more, then less | 15 particles at idle, up to 116, then falling |
| Drive over the row of surfaces at 9–25 m/s | dust on surface 4, sand on 5, neither on 0 and 6 | yes: up to 262 dust, 4 sand |
| Realistic weather, test session on `essay` | 20 °C if clear, density for sea level | clear, 20 °C, track 32.5 °C, 1.2222 kg/m³, no wind |

Runtime check (2026-12-22, `release14`) of the wet look on `essay`, wetness 1 through 337, fixed camera, road colour as red, green, blue:

| Tried | Observed |
| ----- | -------- |
| Values of the game | 99, 103, 103 |
| 217 with reflection `0`, then `1` | 75, 74, 72; then 143, 156, 161 |
| 217 with darkening `0`, then `1` | 149, 152, 151; then 38, 42, 45 |
| 168 with no reflection | 136, 133, 130; 33.8 % of the picture changed. `0x9770D0` at `1` gives the same picture |
| 168 with no 3D grass | 2.0 % of the picture changed, the same as with `0x9770D4` |
| 168 with no marbles, and `0x9770D8` | No change: no marbles lay there |
| 166 with a normal and with a mirrored camera | Black; the normal picture flipped, without a differing pixel |

A second, independent check gave the same results for 217, 168 and 166. A mirrored camera without 166 is black as well.

Runtime check (2026-12-23, `release14`) of lamps from the hook, on `essay` with the light of midnight:

| Tried | Observed |
| ----- | -------- |
| Point light with colour 4 and *a* of 4 beside a cone, a hay bale and the kart | All three lit from its side; road and walls stayed dark |
| Its record rewritten as a spot of 30° from above | The cone and the bale lit, the kart and a helmet 1 m beside them dark |
| Lamp near a wall, then 73 with the lamp switched off meanwhile | The wall stayed dark, the kart was lit |
| 218 and 219 for a cone, a hay bale and a marshal in the sun; 222 | Coloured shadows, see [above](#labels-reflections-shadows-glows-204232); gone |
| Lamps created in `RaceEvent`, in a test session and twice in a replay file | The sun got record 0 and the lamps 1 and 2. The lamps lit the kart and a cone. The kart's shadow lay as without lamps, also after they were freed |
| The script stopped with two lamps and a kart | The numbers of lights and models went back |

Not covered:

- Cloudy and rainy realistic weather, race events, servers with other players, and replays.
- Marbles, deformation, the surface files, and a session without the dynamic surface.
- The wet look: the test track showed no clear difference in the screenshots. On `essay` the wet road mirrors trees and boards (observed, see [live-conditions.md](live-conditions.md#weather-and-light)).
- Sparks as particles; only the table of pairs was read in memory.

### Particles and trails of scripts

Checked 2026-12-23 on `krptest` at 1280 × 720, with pictures of the window. The frame rate without particles was 165, the limit of the screen.

| Tried | Observed |
| ----- | -------- |
| Drawers with own lists: `smoke.tga`, a glowing texture as streaks, no texture, an own TGA with two pictures side by side | Smoke, streaks that keep their colour, plain squares in their colours, both pictures |
| Bit 4 of a drawer's flags taken off, then 194 again | Squares, then streaks |
| Drawers whose source is on the driving kart and on a box | They stay on them |
| One more strip set with a white texture, segments behind the driving kart | A band in the segment's colour; 5 of the 10 places in use |
| 64 drawers with 1,000 smoke particles each, 10 m from the camera | 0.05 m and 2 m: 166 frames per second. 20 m: 9 |
| The same with at most 2,000 m² for each drawer: 1.4 m, 5 m, 20 m | 163 to 166 frames per second |
| Exhaust smoke: frequency × 4, sizes and life × 2, tints (1, 0, 0) | Thick red smoke |
| Tyre smoke with `min_slip` 0: frequency × 10, tints (0, 1, 0) | Green smoke |
| Instant replay; its speed at 0 | Particles and trails are drawn; they rest while the time does |
| A script crashed with 4 sources, after it had ended its trails | 6 drawers and 4 strip places in use, as before it |

## Unknowns

- Why the ground of stock tracks takes no light from lamps, and whether a track file can change that.
- Why the KF1 stops on full throttle at a density of 3.44 kg/m³ even with a matching carburettor value.
- How natural the wet track sounds. That the wet tyre samples replace the dry ones about 2 s after a live change, and go again, was [measured](game-sound.md#runtime-check-of-the-recorded-mix-2026-12-22-release14); spray has no sound of its own.
