# Live conditions

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis (Hex-Rays output and disassembly of the unpacked executable) and a [runtime check](#runtime-check-2026-12-22-release14).

How to change the weather, the time of day and the speed of time while somebody drives. Statements come from reading the code unless marked "inferred", "derived" (follows from the code, not tried) or "observed". Bits and flags are given as values. The basics are in [effects-and-weather.md](effects-and-weather.md), [rendering.md](rendering.md#lighting-fog-and-sky) and [physics-worlds.md](physics-worlds.md#time).

## What a script can do

| Goal | How | Checked |
| ---- | --- | ------- |
| Switch between clear, cloudy and rain on track | the [complete switch](#the-complete-weather-switch): six steps, about 0.1 s in one frame | observed |
| Fade one sky into another | the [crossfade](#fading-the-sky) | observed |
| Move the sun, change light and fog on every frame | engine calls 180, 181, 71 and 72; 73 only [now and then](#time-of-day) | observed |
| Make it night | the same, plus a [darker sky](#a-darker-or-tinted-sky) | observed |
| Slow motion, fast motion, a smooth stop | scale the ms in a hook on `0x2fb2b0`, see [slow motion](#slow-motion-and-pause) | observed, scale 0 to 2 |
| Slow down only the player's kart physics | scale the ms in the client's callback at `0x12393D0` | observed |
| Fit wet tyres without going to the pit | engine calls 490, 489 and 488, see [tyres](#tyres) | observed |

What does not work, or not alone:

- Changing only the drawing, the physics record or the wetness. Each is a separate copy, and nothing in the game carries a change from one to the others.
- Telling plugins: a live switch causes no plugin callback (observed).
- Rain sound: the game has none.
- Darkening the sky with the light: the sky is drawn unlit (observed).
- All of this is for a player alone, or for the player's own server. On someone else's server world 2 is not in the process, so only the own look and the own kart's physics would change, and scaling time would put the client out of step with the server (inferred).

Call everything on the game's main thread. "Engine call" means a call through the engine dispatcher, whose pointer is at `0x60BDB8`. Its `float` arguments are passed as `double`, as in any variadic C function; the game's own functions below take real `float`s.

## The complete weather switch

World 1 is the client's physics world, world 2 the server's. The record is the 24-byte [weather record](effects-and-weather.md#the-weather-record): conditions (`int`: `0` clear, `1` cloudy, `2` rainy), then five `float`s: air temperature, track temperature, air density, wind speed, wind direction.

The script chooses all six values. The formulas the game uses for track temperature and density are in [effects-and-weather.md](effects-and-weather.md#how-the-server-makes-the-weather).

| Step | Call | What it changes |
| ---- | ---- | --------------- |
| 1. Kept records | copy the 24 bytes to the pointers returned by `0x7d510(-1)` (client) and `0x9ab50(session)` (server) | the choice of the wet default setup (`0x85040`), what the next start uses, what the server sends to players who join later |
| 2. Physics | engine call 369 `(1, record)` and `(2, record)` | temperatures, density and wind in both worlds; in world 2 also whether it rains or dries |
| 3. Session records | `0x147d00(session, conditions, air, track, wind speed, wind direction)` for the client, `0x13d900` with the same arguments for the server | visor drops, the pit's info line, `RunInit`, exports, the replay's weather |
| 4. Drawing | `0x13aa0(out index, 0x67B900, 0x67B920)`, then `0x1a1b0(index, conditions)` | ambient light, sun colour, fog, sky and background; makes engine call 73 itself |
| 5. Flags | `0x19cb0(wind speed, wind direction)`, two `float`s | the wind that moves the flags (engine call 149) |
| 6. Wetness | engine call 337 `(2, 0–1)` | the water on the whole track |

`session` is the first `int` that `0x144370(int *)` writes; give it room for at least five.

Details that matter:

- **Step 1:** the server sends its records to a joining client as server message 8. The client only stores them (`0x91430`), so sending that message again does not switch anything by itself.
- **Step 3:** `0x1482f0` reads the client's session record back. It feeds the visor's drops (`0x1e8c0`), the rain frame of the helmet's visor and suit layer (`0x77340`, engine calls 112 and 115), the replay's weather channel (`0x155090`, on every tick) and the scene on return from a replay (`0xfe110`).
- **Replays show the switch.** A replay recorded across clear, rain and clear again showed each with its sky, light and wet track, also when seeking back. Own light set with 71 is not recorded: there the replay showed the normal light (observed on `essay`).
- **Step 4:** `0x1a1b0` does nothing if `0x8F15B4` already holds the conditions. Write `-1` there first to make it read the `.amb` again, for example to undo changes of the light (observed).
- **Step 4** does not put the sun back: a direction set with engine call 180 stays (observed). `0x8F15B0` (`float`, 0–1) picks among `sky`, `sky2` and `sky3`.
- **Step 6:** the client follows within about 2 s. For rain that sets in slowly, send rising values; each one sets the whole track to one value, so it wipes out a dry line. Or leave it to the game: world 2 adds 1/108 every 10 s while its conditions are rainy.

### What follows by itself

| Thing | Follows |
| ----- | ------- |
| Wet look of the track, with reflections | the wetness, from 0.01 |
| Wet tyre sounds, water spray instead of smoke, wake instead of skid marks | the wetness under the wheel, from 0.1 |
| Grip | the wetness under the wheel |
| Drops on the visor | the session record (step 3). They stop on leaving rain (observed) |

A wheel or camera under a roof (an [occluder](physics-worlds.md#occluders)) stays dry. In the pit stall of `essay` the wetness under the wheel read `0` and no drops fell; 4 m further it was `0.6` with drops (observed).

### Sound

`effects.pkz` holds no rain sound, only the tyres' `*_wet.wav`. A script that wants to hear rain has to bring its own sound.

### Tyres

Nothing changes the tyres on a switch. To fit another type while driving (observed):

1. Engine call 490 `(vehicle, 0, buffer)` fills the kart's setup description (7,520 bytes were enough). As `int`s by byte offset: number of tyre types at `+2308`, number of sets at `+3200`, the type of each set from `+5704`.
2. Engine call 489 `(vehicle, record)` reads the current setup record, an array of `int`s (177 are enough).
3. Write the type to index 26 and the number of a set of that type to index 27. The set counts over all types.
4. Engine call 488 `(vehicle, record)` applies it at once and returns `0`.
5. Write both to `0x66C8A0 + 104` and `+ 108` as well, or the garage shows the old tyres and "Done" puts them back ([setup.md](setup.md)).

`vehicle` is the `int` at `0x6F8544 + 0x9ED8 × (slot − 1)`; the own slot is at `0x67AD10`. On the stock KF1 the types are `0` soft, `1` medium, `2` wet, and set `8` is the first wet one. A server can limit tyres (`0x67BA3C`, `0x67BA40`, `0x67BA44`); engine call 488 was only tried without limits. More on the record in [setup.md](setup.md).

In the pit, writing `1` to `0x66D150` makes the game load the default setup again, the wet one if the client's record says rain. With `leftwet` as the default for `wet_testing` (`0x66CF54`), the kart got its wet tyres (type 2, set 8) after a switch to rain, and the dry ones again after the switch back; the flag went back to `0` each time (observed). Without a default setup file nothing changes (observed).

### Plugins

With all callbacks logged, a switch caused none. The next `RunInit`, after going to the pit and starting again, carried the new conditions, air and track temperature. A script hook that offers a switch should tell its scripts itself.

### Cost

The whole switch ran in one frame: 92–145 ms on `essay`, 84 ms on the test track. That is a visible hitch. Engine call 73 is 15–21 ms of it on `essay`; the rest is reading the `.amb` and loading the sky (inferred).

## Fading the sky

Changing the sky at once looks abrupt. This recipe shows the new sky behind the old one and fades the old one out (observed):

1. Load the new sky: engine call 81 `(int *out, "misc\\skies\\rainysky2.edf", 0, 0)` returns `0` and gives a handle.
2. Put it into the sky pass: `0x297e10(handle, rotation, height)`, both `float`, the rotation in degrees. Keep the old handle, the `int` at `0x977144`, and write the new one there. On every frame the game places the sky with that handle around the camera, and no other (`0x2b1ad0`). When the new handle was written only after the fade, the new sky jumped at that moment (observed).
3. Move the old sky to the background pass, which can blend. Its model is `0x1c0910(pointer at 0x975990, old handle)`:

   | Where | Write |
   | ----- | ----- |
   | model `+272` (`int`) | `0x40` instead of `0x20` |
   | texture flags: `int` at `+100` of the texture, which is the first pointer at the address held by model `+544` | set the bit `0x2` (see-through) |
   | each material of the first level: `+4`, three `float`s | 1 ÷ ambient light, so that it keeps its brightness |
   | the same material: `+16`, three `float`s | `0` (no direct light) |

   The pointer to the first level is model `+496` itself. The level has the number of materials at `+32` and a pointer to them at `+40`; each is 56 bytes.
4. On each frame, lower the old sky's alpha a little, from just under 1 to 0, with engine call 96 `(old handle, alpha)`. The game no longer moves the old sky with the camera, so also copy the three `float`s of its position, model `+296`, `+312` and `+328`, from the new sky's model (checked with a standing kart and two skies of height 0).
5. Remove the old sky with engine call 92 `(old handle)`.

Fade ambient light, fog and sun colour over the same time with engine calls 71, 72 and 181. When the ambient light changes, write the 1 ÷ ambient light of step 3 again (derived). A normal switch afterwards worked and freed the new sky (observed). While it is in the background pass, the old sky gets fog: a slight haze at the density of `essay`, 0.0012.

Loading the second sky with 81 is a hitch of its own, 55–123 ms. To avoid it, preload the file at a quiet moment: engine call 153 `(int *preload, path, 0)`, 52–87 ms. Then 156 `(int *out, preload, 0)` gives the handle of step 1 in under 2 ms. 155 `(preload)` frees the preloaded file (observed; the model from 156 was a normal sky).

## Time of day

The game has no time of day, but all parts of the light can be set at any moment:

| Engine call | Arguments | Changes |
| ----------- | --------- | ------- |
| 180 | sun's handle (`int` at `0x8F15A8`), x, y, z | direction towards the sun, any length |
| 181 | sun's handle, r, g, b | sun colour |
| 71 | r, g, b | ambient light, clamped to 0–1 |
| 72 | density, r, g, b | fog |
| 73 | none | works out the light on the track's static objects again |

Karts, ground and background trees react at once. The track's static objects (walls, fences, boards, the trees beside the track and the paddock's ground on `essay`) keep the old light until engine call 73 (observed). That call took 15–21 ms on `essay`. So send 180, 181, 71 and 72 on every frame, together 1–5 µs, and 73 only every few seconds or in steps.

These values gave a believable day (observed as pictures at 12, 17, 18 and 20 h). With `a` = (hour − 6) ÷ 12 × π, the sun's direction is (cos a, max(sin a, 0.05), −0.3). The colours blend with the sun's height `sin a`:

| | High sun (from 0.5) | Low sun (at 0) | Night (from −0.1) |
| - | ------------------- | -------------- | ----------------- |
| Sun | 1, 0.98, 0.9 | 1, 0.45, 0.15 | 0, 0, 0 |
| Ambient | 0.42, 0.43, 0.45 | 0.35, 0.25, 0.25 | 0.05, 0.06, 0.12 |
| Fog, density 0.002 | 1, 0.9, 0.8 | 0.9, 0.5, 0.3 | 0.02, 0.02, 0.05 |

Blend high to low between heights 0.5 and 0, and the result to night between 0.4 and −0.1, so at height 0 it is already mostly night.

A weather switch overwrites all of this except the direction. To go back to the track's own light: write `-1` to `0x8F15B4`, call `0x1a1b0(index, conditions)`, and send 180 with the `sun_position` of the track's `.amb`.

### A darker or tinted sky

The sky does not react to light, fog, its material colours or engine call 96, and clearing the bit `0x4` of its texture flags changes nothing either (all observed). Three ways around it:

| Way | How | Checked |
| --- | --- | ------- |
| Tint the game's sky | move it to the background pass as in step 3 of the [crossfade](#fading-the-sky), without the see-through bit. The ambient colour of its materials is then the wanted tint ÷ ambient light | observed, night and dusk |
| No sky | engine call 70 removes sky and background; the four `float`s at `0x977170` (normally 0) then colour the empty sky. Set them back to 0 afterwards | observed, dark blue night |
| Another sky file | engine call 70, then 69 `(sky path, rotation, height, background path or 0, rotation, height, size, pointer to 3 floats)`. It loads the files itself, and returns `1` while a sky is set. Rotations are in degrees; the 3 `float`s are the `sky_color` of the `.amb`. With `0` the track's distant background is gone | observed with a stock sky, without background |

The tint is multiplied by the ambient light on each colour channel. Correct for it on every change of the ambient light: a fixed orange tint of 3, 1.8, 1.2 looked purple at an ambient light of 0.23, 0.20, 0.23.

For lamps at night, load an own `.lgh` with engine call 184 and call 73. They light karts, walls and boards, but **not the road and grass of stock tracks** (observed on four), so keep enough ambient light to drive by. See [Lamps at night](effects-and-weather.md#lamps-at-night).

## Slow motion and pause

Time can be scaled at three places. Only the first keeps the whole game consistent:

| | Whole tick, `0x2fb2b0` | Client's callback, `0x12393D0` | Step constant, `0x1e8a90` |
| - | ---------------------- | ------------------------------ | ------------------------- |
| Player's physics (world 1) | scaled | scaled | scaled |
| Server's physics (world 2) | scaled | real time | scaled |
| Session clock, lap and split times | scaled: a lap shows its normal time | real time: a lap in slow motion shows a longer time | real time |
| World 1's own clock | scaled | scaled | real time |
| Particles | scaled | real time | not checked |
| Network clock, server clock | scaled | real time | real time (inferred) |
| Range | 0 to 2 observed | 0.25 and 0.5 observed | see [physics-worlds.md](physics-worlds.md#time) |

The rest of the frame function `0x1aac80`, with world 3, still gets the real ms, so camera, HUD and menus run in real time (read for world 3, inferred for the others). Sound is [its own topic](#sound-in-slow-motion).

The controls don't get slower either: their smoothing runs in the input update, with real ms. The function that passes them on (`0x91b20`) gets the scaled ms, but uses them only for the keys that move the brake bias and the radiator cover.

### Recipe: scale the whole tick

`0x2fb2b0(int ms)` runs once per frame, called only from the frame function `0x1aac80` (at `0x1aad2f`), and is 58 bytes long. If the pause flag at `0x663BDC` is `0`, it calls in this order:

| Function | Work |
| -------- | ---- |
| `0x2e6490(ms)` | sends delayed network packets, a debugging aid |
| `0x2fdbc0(ms)` | server list |
| `0x2fc6e0(ms)` | master server |
| `0x30c700(ms)` | server |
| `0x302450(ms)` | client |

Replace it with a function that does the same but gives the last two a scaled value:

1. Add ms × scale to a sum kept between frames (as `double`).
2. Pass the whole ms of the sum to `0x30c700` and `0x302450`, and keep the fraction.
3. Give the first three the real ms.

For a smooth stop, lower the scale to 0 over a second or so. The kart keeps its speed and goes on when the scale rises again. At scale 0 the pause flag stays `0` and no pause screen appears. The game's own pause is engine call 834 ([game-state.md](game-state.md#pause)).

Limits:

- **Small scales look jerky.** The physics moves in steps of 2 ms. Below a scale of 2 × fps ÷ 1000 (0.12 at 60 fps, 0.29 at 144 fps) some frames get no step. Setting the step size, the `int` at `0x622D18`, to `1` should halve that (derived), but may change how the kart drives.
- **Ticks get rare.** Particles, the replay recorder and other work done once per 30 ms tick run every 30 ms ÷ scale. At 0.25 the smoke moved once per 120 ms (observed).
- **Only alone.** Never scale time in a session with others.

### Recipe: scale only the player's physics

`0x302450` calls the function at `0x12393D0` with `(int code, value, value)`:

| Code | Arguments | When | What the game's function `0x16f970` does |
| ---- | --------- | ---- | ---------------------------------------- |
| 19 | ms, 0 | every frame | reads the controls |
| 20 | ms left of the tick, network time | each full 30 ms tick | physics of world 1 (`0x1e8a30`), particles (`0x199b10`), windscreen drops (`0x1a6af0`; the game creates none), game event 25 |
| 21 | rest of the ms, 0 | every frame, last | physics of world 1 |

For 20 and 21 it returns the ms it did not simulate. To scale:

1. Save the pointer at `0x12393D0` and write your own function there. The game reads it on every call, but sets it again when the client starts (`0x2fe4c0`), so renew it in each session.
2. For codes 20 and 21, add ms × scale to a sum, call the original with the whole ms of it, and add what it returns back to the sum.
3. Return `0`.
4. Pass every other code on unchanged, with full 64-bit arguments: some carry pointers.

World 2 and the session clock run on at full speed, so this suits an effect of a moment rather than a slow motion lap.

### Sound in slow motion

The engine sounds go on at normal pitch, because the engine's speed is a value of the physics and doesn't change: 95.8 turns per second at 12.06 m/s with and without slow motion (observed). At scale 0 the engine keeps sounding (inferred from the unchanged value).

To lower the pitch, replace the pointer to `alSourcef` at `0x978258` and multiply the value when the second argument is `0x1003` (`AL_PITCH`). With factor 0.5 two sources went from 0.84 to 0.49 and from 0.65 to 0.38, and back to 0.98 and 0.75 afterwards (observed; the kart's speed changed a little meanwhile). A sound whose pitch the game never sends again keeps its old one.

Measured in the [recorded mix](game-sound.md#record-the-mix), with a 1 kHz sample on the sources: the idling engine gave the same tones and level at scale 1, 0.5 and 0, so **at scale 0 it goes on as a steady tone**. Rolling at 11.1 m/s gave 912 Hz at scale 1 and 0.5. With pitch factor 0.5 both dropped to exactly half, at the same level. A second check with the [physics-only recipe](#recipe-scale-only-the-players-physics) gave the same idle tones at 1, 0.5 and 0.

## Runtime check (2026-12-22, `release14`)

Method: a test DLL of our own, loaded into a game started by the probe, held the hooks and recipes above; the probe called it and read memory. Pictures were taken with the game's window at 1280 × 720 and compared by eye. A second DLL, written from this file alone, then repeated the switch, the crossfade, the light, the darker skies, the tyre change and both kinds of slow motion. It gave the same results, except for the crossfade: its steps above are the corrected ones. Braking, particles and the sound pitch were checked once only.

### Weather and light

On `essay` with the stock KF1, started clear at 20 °C and dry. All switches while on track, except the last:

| Switch | Record: air, track, density, wind | Time | Seen |
| ------ | --------------------------------- | ---- | ---- |
| clear to rain, wetness 1 | 14, 16.5, 1.2129, 5 m/s from 90° | 98–145 ms | rain sky, darker light, the road mirrors trees and boards; both worlds hold the record, wind vector (−5, 0, 0) |
| rain to cloudy, wetness 0 | 18, 20.8, 1.196, 2 m/s from 0° | 130–137 ms | cloudy sky, dry road |
| cloudy to clear | 26, 42.9, 1.19 | 96–107 ms | clear sky and sunlight |
| to rain, in the pit | as the first | 113 ms | pit line: "Rainy, Air Temp: 14 C - Ground Temp: 16 C, 18 km/h East" |

- World 1's wetness was still 1 0.4 s after a change to 0, and 0 after 3 s.
- `RunInit` after the switch in the pit: conditions 2, 14.0, 16.5.
- With the ambient light set to 0.9, 0.1, 0.1, `0x1a1b0` with the same conditions left it; after writing `-1` to `0x8F15B4` it was the track's again.
- Light at 12, 17, 18 and 20 h, with and without engine call 73, and an animation of 2 h per second.
- Crossfade: the old sky kept its look at alpha 0.995, and the picture at alpha 0 was the same as after engine call 92.
- 6 s after a switch with all callbacks logged: none.

Tyres: from type 1, set 4 to type 2, set 8. The type in the kart's state (engine call 512, `+0x488`) changed from 1 to 3. No jump when changed at 7.9 m/s while accelerating. Braking from about 14 m/s, one run each:

| | Dry | Wetness 1 |
| - | --- | --------- |
| Medium | 7.3 m/s² | 4.0 m/s² |
| Wet | 6.75 m/s² | 5.6 m/s² |

### Time

On the test track, with a small driver program on laps of 590 m:

| | Normal | Whole tick × 0.5 | Callback × 0.5 | Whole tick × 2 |
| - | ------ | ---------------- | -------------- | -------------- |
| Line to split 1 at about 11 m/s, real time | 17.34 s | 34.80 s | 34.80 s | |
| The same, time in `RunSplit` | 17.337 s | 17.388 s | 34.787 s | |
| In 3 s: session clock `0x66C82C` | 3.00 s | 1.50 s | 3.00 s | 6.00 s |
| World 1's clock `0x9601E4` | 3.00 s | 1.50 s | 1.50 s | 6.01 s |
| Network clock `0xE0700C`, server's clock `0x9A14BC` | 3.00 s | 1.50 s | 3.00 s | 6.00 s |
| In 2 s: world 2's timer for rain and drying, `float` at `0x960EE4` | | 0.99 s | 2.01 s | |

- Stop from scale 1 to 0 within 1 s at 15.9 m/s: the speed stayed at 15.86 m/s and the session clock stood still; after the way back to 1 the kart drove on.
- Scale 0 for 20 s: nothing moved, and the session went on afterwards.
- Size of an exhaust particle: +0.00323 per 60 ms normally and with the callback × 0.25; +0.0016 per 120 ms with the whole tick × 0.25.

Not covered: race events, sessions with others, replays of a session with slow motion, the helmet's rain frames (only read), HDR, mirrors and VR with the sky in the background pass.

## Unknowns

- How slow motion feels, with and without the lower pitch, and how smooth it looks: needs a person.
- How a ghost or trainer looks with scaled time. The time a trainer is posed at follows the session clock: over steps of 5 to 6 s it moved on by 0.35, 3.25 and 5.1 s at scale 0, 0.5 and 1 (observed); the picture was not compared.
- How the crossfade looks while driving, and with skies of different heights.
