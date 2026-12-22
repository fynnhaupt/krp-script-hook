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
| Change temperature, air density or wind for the physics | engine call 369 `(world, record)`, for world 1 and world 2 | fields observed; the effect on driving not measured |
| Change the sky, sun and fog | `0x1a1b0(track index, conditions)`, then `0x19cb0()`; the index comes from `0x13aa0(out, 0x67B900, 0x67B920)` | observed |
| Set the wetness of the whole track | engine call 337 `(2, wetness 0–1)` on the server's world; the client has it within about 2 s | observed |
| Read the wetness | `float` at `0x95AEBC` (whole track), kart `+0x25B88` (under wheel 0) | observed |
| Turn rain or drying on or off | the conditions field of world 2's record (engine call 369) | observed |
| Read or change rubber, marbles and wetness cell by cell | [grids](#wetness-rubber-marbles-and-deformation), engine calls 317–348 | pointer to wetness observed, the rest read |
| Tune smoke, dust, water and sparks | `float`s in the [particle pools](#particles) | `min_slip` of the smoke observed |

What does not work, or not alone:

- Setting the wetness in world 1 only holds until the server's next change, at most about 10 s while it rains or dries (observed).
- Writing the weather block at `0x410120` changes nothing in the physics by itself: the game copies it to world 1 at session start (`0x85550`).
- The weather does not change during a session; only the wetness does. There is no time of day: the sun's position is one fixed vector per track (`sun_position` in the `.amb`).
- On someone else's server there is no world 2 in the process (inferred), so a script can't set the weather there. World 1 would only change the player's own physics.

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

The physics reads them on every step, so a change takes effect at once. Users: `0x1cfa90` divides the density by 1.225 and reads the air temperature and the wind (inferred: engine power and cooling); `0x1d2fd0` lets temperatures approach the air temperature (inferred: tyres); `0x1d1850` uses the track temperature with the tyre in contact; `0x1d4550` uses density and wind (inferred: air resistance).

### How the server makes the weather

The settings are at `0x410388` (realistic), `0x41038C` (conditions), `0x410390` (track conditions, `float`), `0x410394` (temperature), `0x410398` (wind direction), `0x41039C` (wind speed) and `0x410380` (dynamic surface disabled). They come from the `[settings]` of a test session (see [launch.md](launch.md)) or the `[weather]` and `[dynamicsurface]` sections of a server's file (`0x37dd0`: `realistic`, `conditions`, `temperature`, `wind_direction`, `wind_speed`, `track_conditions`; `disable`, `persistent`).

**Realistic off:** the settings are taken as they are. The wind direction counts in steps of 45°, and `track_conditions` is the wetness at the start, `0`–`1`. Every session of the event gets the same weather.

**Realistic on** (`0x96cf0`), from the track's `.ini`:

| Section and key | Default | Use |
| --------------- | ------- | --- |
| `[track]` `altitude` | `0` | air density. The stock tracks looked at have `altitude` under `[info]`, where this read does not find it |
| `[weather]` `cloudy_prob`, `rainy_prob` | `0` | one random number: below `cloudy_prob` is cloudy, below the sum is rainy, else clear |
| `[weather]` `air_temp_base`, `air_temp_range` | `20`, `0` | base ± range; × 0.8 when cloudy, × 0.7 in rain |
| `[weather]` `wind_speed_base`, `wind_speed_range`, `wind_direction` | `0` | base ± range, not below 0 |

The stock tracks set only the two probabilities, so their air is 20, 16 or 14 °C and there is no wind.

- Wetness at the start: `1` in rain, else `0`.
- Track temperature: air × 1.1 × (1.5 ± 0.1) when clear, air × 1.1 × (1.05 ± 0.05) otherwise.
- Density: p × 100 / (287.12 × (T + 273.15)), with p = (1030 when clear, else 1000, ± 5 hPa) / 2^(altitude / 5500).

Later sessions of a race event start from an earlier one:

- Qualifying from practice, the races from warmup (`0x97360`): same conditions, air ± 2 °C, a little wind drift.
- Warmup from practice (`0x97950`): cloudy or clear is rolled again with `cloudy_prob`, air ± 3 °C. **It never rains in a warmup, so realistic races are never rainy either.**
- Both read the wind range from `wind_temp_range`, not `wind_speed_range`.

### Sky and light

`0x1a1b0(track index, conditions)` reads the block `clear`, `cloudy` or `rainy` of the track's `.amb` and applies it: `ambient`, `sun_color`, `fog` (`density` and colour), `sky`, `sky2`, `sky3` (each with `_rot` and `_height`) and `sky_color`. It does nothing if `0x8F15B4`, the conditions of the scene, already has that value. The game calls it at session start and, in replays, on every frame. `0x8F15B0` holds the number that picks the sky.

`0x19cb0` follows each call; it is engine call 149 on the track model (inferred: refreshes what depends on the light).

## Wetness, rubber, marbles and deformation

Each world keeps these at world `+0xCE8` ("track part"). A cell value is an `int`, value × 2,147,483,647.

### Whole-track wetness

| | World 1 | World 2 |
| - | ------- | ------- |
| Value (`int`), world `+0xE10` | `0x95AEB0` | `0x961010` |
| Changed flag (byte), `+0xE14` | `0x95AEB4` | `0x961014` |
| As `float`, `+0xE1C`; renewed by engine call 343, which the client makes each frame | `0x95AEBC` | `0x96101C` |

Only a world with a non-zero `int` at `+0xCE0` simulates the wetness: world 2 has `1`, world 1 has `0` (observed). Every 10 s of simulated time, `0x1e8530` adds the sum of these to the whole-track value and to every cell:

- **Rain:** `+1/108`. From dry to wet that alone takes 18 minutes.
- **Drying:** with h = 100 / air temperature − 1, `−10 / (3600 × h)`; 1.5 times that when clear. At or below 0.1 °C nothing dries. At 20 °C a wet track needs about 4 hours, 2 h 40 min when clear.

### The grids

A track has up to four sets of grids, one per ground area `0`–`3`, laid along the centre line. The set for area 0 is at track part `+312`, the others at `+608`, `+904` and `+1200`. Offsets in the first set, from the track part:

| Offset | Content |
| ------ | ------- |
| `+312`, `+316`, `+320` | cell length, cell width, left edge (`float`) |
| `+328`, `+336` | rows, cells per row; row × cells per row + column is the index |
| `+352`, `+360`, `+364` | cells in all, cells per block, blocks |
| `+368` | pointer to the rubber (the game calls it groove): world 1 at `0x95AEF8` |
| `+448` | pointer to the marbles: `0x95AF48` |
| `+528` | pointer to the wetness: `0x95AF98` |

Next to each pointer are the baseline of the loaded track, a byte copy for drawing and two lists of changed blocks. With the dynamic surface disabled there are no grids, and the pointers are null (inferred).

What the tyres do to it (`0x1d1850`): they add rubber (less in the wet), throw marbles to the side, clear marbles they roll over, push water away, and dig into soft ground.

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

The first argument is always the world. "Block" calls work on part of a grid; the network code uses them.

| Id | Engine function | Arguments after the world | What it does |
| -- | --------------- | ------------------------- | ------------ |
| 317 | `0x1e5880` | | Sets the rubber back to the loaded track's |
| 318, 319 | | | Pointers to the rubber grid |
| 320, 321, 322 | | block, data | Set a block, set a baseline block, add to a block |
| 323 | `0x1e59d0` | | Byte copy of the grid, for drawing |
| 324, 325 | | file | Save, load a `.grv` |
| 326 | `0x1e5a00` | `float` | Factor on rubber laid down |
| 327–335 | | | The same for marbles: reset, pointers, blocks, byte copy; 334 (`0x1e60c0`) and 335 (`0x1e60f0`) save and load a `.mrb` |
| 336 | `0x1e5be0` | | Sets the wetness back to the baseline |
| 337 | `0x1e5c10` | `float` 0–1 | Sets the wetness everywhere |
| 338–342 | | | Pointers and blocks of the wetness |
| 343 | `0x1e5e20` | area, out pointer, … | Whole-track wetness as `float`, and the byte copy of the grid |
| 344 | `0x1e6120` | file | Saves a `.wet` |
| 345 | `0x1e5ed0` | `float` | Factor on water pushed away |
| 346–348 | | | Sizes of the grids |
| 349–356 | | | The same for the deformation (16.16 heights, `.dfm`) |
| 357 | `0x1e6030` | `float` | Factor on the deformation |
| 369 | `0x1e51f0` | weather record | Sets the weather of the world |

Calls 326, 345 and 357 get `groove_multiplier`, `wet_multiplier` and `deformation_multiplier` from `[testing]` in the profile's `profile.ini` (`0x11b3c0`, `0`–`20`, default `1`). On the track the game makes them on every frame for world 1 (`0x123cd0`), so a script has to change the values at `0x66E094`, `0x66E098` and `0x66E09C` instead.

Clients collect what their own tyres changed and send it; the server merges it and sends changed blocks back (`0xad9b0`, `0xb2a30`, `0xb5eb0`).

At the start of a test, practice or race event's first session (inferred), the server puts rubber, marbles and deformation back to the track's own (`0x9acd0`), unless `[dynamicsurface] persistent` (`0x410384`) is set. In a test session it then loads `testing.grv`, `testing.mrb` and `testing.dfm` from `profiles\<profile>\tracks\<track>\`.

Files next to a track, all optional: `.grv`, `.mrb`, `.wet`, `.dfm`. With `[edit] groove = 1` in `global.ini`, a key combination on the track saves `temp.grv` (`0x123cd0`; `[edit] deformation` does the same for `temp.dfm`).

## Particles

Six pools, set up in `0x74270` from `effects\particles\<name>.cfg`. Each is 36,048 bytes and holds up to 1,000 particles:

| Pool | Address | Made when |
| ---- | ------- | --------- |
| smoke | `0x69EE00` | hard surface, wetness ≤ 0.01, slip × load above `min_slip` |
| dust | `0x67BA60` | surfaces 4, 7, 10 and 11, wheel speed at least `min_speed` |
| sand | `0x696120` | surface 5, same rule |
| water | `0x6A7AE0` | hard surface, wetness ≥ 0.1, same rule |
| sparks | `0x684740` | contact between certain pairs of materials, faster than `min_speed` (`0x55d70`) |
| exhaustsmoke | `0x68D440` | throttle, and engine speed below the engine's `exhaust/smoke/max_rpm`, most at `top_rpm` |

Hard surfaces are 0–3, 6 and 8, as the 512 struct counts them.

| Pool offset | Content |
| ----------- | ------- |
| `+0x0`, `+0x4` | handle for the simulation (376), handle for drawing (191) |
| `+0x8` | particles alive now |
| `+0xC` | list of 36 bytes each: position, colour (RGBA bytes), velocity, size, a byte (inferred: picture) |
| `+0x8CB0` | `min_speed`, m/s |
| `+0x8CB4` | `min_slip` |
| `+0x8CB8`, `+0x8CBC`, `+0x8CC0` | `exit_speed_scale`, `exit_angle`, `exit_variance` |
| `+0x8CC4` | `frequency` |
| `+0x8CC8`, `+0x8CCC` | `size_speed_scale`, `size_slip_scale` |

- Which of these a pool reads depends on its kind; the smoke has no `min_speed`, the others no `min_slip`.
- The remaining keys (`max_life`, `gravity`, `friction`, `start_size`, `end_size`, colour and alpha keys) are copied into the engine when the file is loaded.
- The simulation (`0x1991f0`) moves particles by gravity and friction only. The wind has no effect on them, and a positive `gravity` lifts them.
- `texture_slots` is given to 193; `motion/scale` to 194 (inferred: draws a streak along the velocity).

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

- **Dirt** (`effects\visor\dirt.cfg`): up to 50 spots, one more for every 3,000 of the `int` at `0x139C` in the 512 struct.
- **Rain** (`rain.cfg`, `rain_params.cfg`): only with conditions `2`, taken from the session record. Drops per second = `genrate_base` + `genrate_speed` × speed; at most 50 drops of 488 bytes at `0x408FB0`. `genrate_base` is at `0x408F88`, `genrate_speed` at `0x408F8C`, so both can be changed live (inferred).

There is no falling rain in the calls read here: rain is the visor, the sky, the wet track and the spray.

## Engine calls 162–247: drawing

These are general drawing calls, not only effects. "No caller" means the game never makes the call.

### Viewports and visor layers (162–179)

Ten viewports of 1,872 bytes at `0x970CC0`.

| Id | Engine function | Arguments | What it does |
| -- | --------------- | --------- | ------------ |
| 162 | `0x2a5630` | `(out)` | Creates a viewport, `0`–`9` |
| 163 | `0x2a57e0` | `(viewport, view)` | Shows a view (176–179) in it |
| 164 | `0x2a5720` | `(viewport, left, right, top, bottom, near, far)` | Its rectangle, `0`–`1`, and depth range (near and far inferred) |
| 165 | `0x2a5810` | `(viewport, value)` | Sets `+0xB4`; meaning unknown |
| 166–169 | `0x2a5830`, `0x2a5850`, `0x2a57b0`, `0x2a5c40` | `(viewport, …)` | Set `+0xBC`, `+0xB8`, `+0x190`…, `+0x8`; no caller |
| 170 | `0x2a5ad0` | `(viewport)` | Frees it and its layers |
| 171 | `0x2a5c60` | `(viewport, layer 0 or 1, file)` | Loads a visor layer |
| 172, 173 | `0x2a6090`, `0x2a6340` | | Checksums of a layer's textures; no caller |
| 174 | `0x2a63f0` | `(viewport, layer, float, drop count, drops, trail count, trails)` | Sets the drops: 24 bytes each with x, y, angle, size, picture `0`–`1`, strength (inferred). Trails are 48 bytes |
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
| 185 | `0x2a7600` | `(set)` | Frees the set |

### Text (186–190)

| Id | Engine function | Arguments | What it does |
| -- | --------------- | --------- | ------------ |
| 186 | `0x2a41e0` | `(…, file)` | Loads a `.fnt` |
| 187 | `0x2a51a0` | `(font, x, y, size, colour, text, align)` | Draws text; align `1` centres it on x, `2` ends it at x, else it starts at x |
| 188 | `0x2a5510` | `(font)` | Releases it |
| 189 | `0x2a50b0` | `(font, x, y, size, colour, text)` | Draws text without correcting for the screen's shape; no caller |
| 190 | `0x2a5370` | `(out width, font, size, text)` | Width of a text; no caller |

### Particles and strips (191–203)

| Id | Engine function | Arguments | What it does |
| -- | --------------- | --------- | ------------ |
| 191 | `0x2a2ce0` | `(out, max)` | Creates a particle drawer |
| 192 | `0x2a3b20` | `(drawer, particles, count)` | Sets its particles, 36 bytes each as above |
| 193 | `0x2a3b90` | `(drawer, texture, slots)` | Its texture |
| 194 | `0x2a3d20` | `(drawer, scale)` | Motion streaks |
| 195 | `0x2a3f70` | `(drawer)` | Frees it |
| 196, 197 | `0x2a4010`, `0x2a4140` | | Checksums; no caller |
| 198 | `0x2a1620` | `(out, max, texture, distance, min corner, max corner, cell size, flag)` | Creates a strip set: skid marks, the grid's lines, the racing line. Distance is `100` (inferred: how far it is drawn) |
| 199 | `0x2a2810` | `(set)` | Frees it |
| 200 | `0x2a1e70` | `(set, index, segment or null)` | Sets or clears one segment of 88 bytes |
| 201 | `0x2a1f70` | `(set, count, segments)` | Replaces all |
| 202 | `0x2a2a00` | `(set, visible)` | Shows or hides it |
| 203 | `0x2a2a40` | `(set, colour)` | One colour for all |

The racing line is the set in `0x8F1694`; `0x1b7c0(on)` shows and hides it. The start grid's lines are in `0x8F1684`.

### Labels, reflections, shadows, glows (204–232)

| Id | Engine function | Arguments | What it does |
| -- | --------------- | --------- | ------------ |
| 204–209 | `0x2a0810`, `0x2a0960`, `0x2a09e0`, `0x2a0a90`, `0x2a08c0`, `0x2a0900` | create a set, add a label, set its text and place, remove it, show the set, free the set | Labels in the 3D scene (inferred: name tags) |
| 210–213 | `0x29fa80`, `0x29fc10`, `0x29fc50`, `0x2956a0` | create, set, free, `(model, map)` | Live reflection map, and giving it to a model |
| 214–216 | `0x29fe10`, `0x2a02b0`, `0x2956e0` | create from a cube of six pictures, free, `(model, map)` | Fixed reflection map; 214 and 215 have no caller |
| 217 | `0x295720` | `(model, on, float, float, float)` | Wet look of the track. `0x19860` turns it on from a wetness of 0.01 |
| 218–222, 227 | `0x27f810`, `0x27fb60`, `0x27fbc0`, `0x27ff50`, `0x27ffd0`, `0x27feb0` | `(out, size)` create; `(set, model, file)`, `(set, model, file, name)`, `(set, model, loaded model)` add; `(set, model, visible)`; `(set)` free | Shadow sets: the meshes that cast a kart's shadow |
| 223–226, 228 | `0x27f8d0`, `0x27fc30`, `0x27fc90`, `0x280030`, `0x27ff00` | the same without the visible call | The same for the soft shadow below the kart (`ambientshadow` in the `gfx.cfg` files) |
| 229–232 | `0x2a0350`, `0x2a06e0`, `0x2a0780`, `0x2a0750` | create, set, free, one value | Glows around lights; no caller, 184 uses the functions itself |

### 2D drawing and widget events (233–247)

Positions are `0`–`1` across the screen.

| Id | Engine function | Arguments | What it does |
| -- | --------------- | --------- | ------------ |
| 233 | `0x2a8a20` | `(file, out)` | Loads a texture |
| 234 | `0x2a8a30` | `(file, …, out)` | The same with a second string; no caller |
| 235 | `0x2a9130` | `(texture, left, top, right, bottom)` | Draws it |
| 236 | `0x2a9200` | the same and a colour | No caller |
| 237 | `0x2a8b70` | `(texture, alpha)` | Its opacity |
| 238 | `0x2a8b10` | `(texture)` | Releases it |
| 239 | `0x2aa050` | `(4 points, colour)` | Quad |
| 240 | `0x2aa4a0` | `(texture, points, colour)` | Quad with a texture |
| 241 | `0x2a9850` | `(left, top, right, bottom, colour)` | Filled rectangle |
| 242 | `0x2a9b00` | the same | Outline of a rectangle |
| 243 | `0x2a9690` | the same | Filled, without correcting for the screen's shape |
| 244, 245 | `0x2a9d60`, `0x2a9bd0` | | Line; 245 without that correction |
| 246 | `0x16f4b0` | `(out, out, out, out text)` | Reads the widget event that game event 3 is being raised for (set by `0x16f420`) |
| 247 | `0x16f5b0` | four `int`s | Answers when game event 3 asks (`0x16f530`) |

Game event 3 is handled in `0x11f460`, which looks the event up in the table at `0x66C4E0`.

## Engine calls 888–923: recordings

**888–895: laps for the trainer** (`profiles\<profile>\trainers\*.trn`, magic `GHS`). Ten recordings of 35,872 bytes at `0x66BFA0`.

| Id | Engine function | What it does |
| -- | --------------- | ------------ |
| 888, 889 | `0x16bb60`, `0x16bc90` | Create, free |
| 890 | `0x16bdb0` | `(recording, out pose, time)`: pose at a time, interpolated |
| 891 | `0x16c1f0` | `(recording, pose, time)`: append |
| 892 | `0x16bd70` | Clear |
| 893, 894, 895 | `0x16c380`, `0x16c5f0`, `0x16c7b0` | Load, read only the header, save |

**896–923: the replay recorder** (magic `RPY`). Ten recorders at `0x66BF00`, each with up to 50 channels.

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
| 919 | `0x19e5a0` | Finish a frame (30 ms, inferred) |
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

Not covered:

- The effect of temperature, density and wind on lap time or speed.
- Realistic weather, race events, servers with other players, and replays.
- Single grid cells, marbles, deformation and the surface files.
- The wet look: the test track showed no clear difference in the screenshots.
- Dust, sand, sparks and exhaust smoke. At 10,000 rpm and above there was no exhaust smoke.

## Unknowns

- Whether a server without the dynamic surface still simulates the whole-track wetness.
- The values set by engine calls 165–169, and the three `float`s of 217.
- The `float` of 174 and the layout of a trail.
- Which pairs of materials make sparks (table at `0x6B0D00`).
- What engine call 371 (`0x1e6390`, no caller) is for.
- Whether changing temperature or conditions in the middle of a session upsets anything that was set up at its start, such as the choice of tyres.
- How rain, spray and a wet track sound, and whether they follow a live change: someone has to listen.
