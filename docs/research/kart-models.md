# Kart and driver models

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of the Hex-Rays pseudocode and disassembly, and a [runtime check](#runtime-check-2026-12-22-release14) that built, posed, painted and freed karts of a script's own

How the game builds a kart with its driver as a set of models, how it poses them, and how a script can draw such a kart with no physics behind it: a ghost, a parked kart, a posed driver.

Addresses are RVAs. Statements without a mark were read from the code. "Observed" was seen in the running game, "inferred" is a conclusion. Loading and placing single models is in [model-files.md](model-files.md), the struct that poses a kart in [vehicle.md](vehicle.md#the-512-struct), the text files in [content-files.md](content-files.md#definition-files).

## What a script can do

| Goal | How | Checked |
| ---- | --- | ------- |
| Draw a second kart with driver, of any installed type | [The recipe](#recipe-a-ghost) | observed |
| Let it stand still | Pose it once. It stays drawn without further calls | observed |
| Move it | Pose it again whenever it moves, e.g. every frame before engine call 66 | observed at about 167 frames per second |
| Several karts | One model block each; the struct, the vehicle description and the setup can be shared | observed with three |
| Build more karts without a long hitch | [Preload the parts](#building-from-preloaded-models), then 5 to 15 ms for each kart and 40 to 140 ms for its paints | observed |
| Paints, race number, name on the suit | Arguments of the builders; `0x72de0` repaints a kart built from preloaded models | observed |
| See-through ghost | `0x73790(block, f32 alpha)` after the pose | observed with 0.4 |
| Hide and show | `0x73570(block)`; `0x735e0(block)` and the next pose | observed |
| Kart without driver | Struct field `0x12E0` = `1` | observed |
| Seated driver without kart | Pose, then engine call 93 `(model, 1)` on the kart's models. The next pose shows them again | observed |
| Standing driver | Engine calls only, [see below](#a-standing-driver) | observed |
| Driver raises an arm, cheers, takes a hand to the shift lever | Struct fields `0x136C`–`0x1388`, [see below](#driver) | observed in part |
| Cockpit view of an own kart | Build without flag `4`, pose with [mode `1`–`3`](#posing) | observed |
| Remove it | `0x737f0(block)`, 528 for the vehicle description | observed, the number of models was as before |

It is a picture only: nothing can run into it, and it has no exhaust or tyre smoke. For a kart with physics, its smoke and turning on the sounds of a model see [spawning-karts.md](spawning-karts.md); the model is the same.

The functions here are not engine calls but functions of the game module. They were called from the game's main thread, between two engine calls.

## Recipe: a ghost

Memory of the script: one model block of 33,016 bytes (`0x80F8`), one [512 struct](vehicle.md#the-512-struct) of 5,716 bytes, one setup record of 204 bytes. **Clear the struct and the record before the first use.** 526 does not fill all of the struct, and garbage in the damage level of a detachable part crashed the game at `0x7968e` (observed). 525 leaves the entries for gears the kart does not have as they were (see [setup.md](setup.md)), so clear the record before every 525.

| Step | Call |
| ---- | ---- |
| 1. Find the kart and the bodywork | `0x15220(int* out, kart id)`, `0x2abf0(int* out, bodywork id)`; `0` = found |
| 2. Load the description that the pose needs | Engine call 524 `(int* handle, nine files)`, [below](#the-nine-files-of-524) |
| 3. Get a setup | Engine call 525 `(handle, record)` gives the default setup |
| 4. Build the models | `0x64380(…)`, [16 arguments](#building-from-files). Flags `5` for a ghost. It always returns `0`, also when files are missing |
| 5. Make the struct from a made-up pose | Engine call 526 `(handle, struct, pose, record)`, [pose](#the-pose-of-526) |
| 6. Add what 526 leaves out, if wanted | Driver's hands, pedals, dirt: [fields](#what-the-pose-reads) |
| 7. Pose and show | `0x7c8a0(block, struct, 0, 0, 0, 0)`. `0` = done, `1` = the block is hidden |
| 8. Fade, if wanted | `0x73790(block, f32 alpha)`; the number is the second argument, in `xmm1` |
| Each frame it moves | Steps 5 to 8 again |
| At the end | `0x737f0(block)`, engine call 528 `(handle)` |

- **A ghost of the player's own kart** needs no 524 and 525: the slot holds a handle of the same kind at `0x9EBC` and the setup at `0x9BF8` (observed), and the ids at `0x30` and after ([game-state.md](game-state.md#layout)).
- **Step 4 stops the game for 0.3 to 0.5 s** (observed: 323, 408 and 516 ms). Do it in the pit, or preload.
- Until the first pose the kart stands at the world's origin (observed), so pose it in the same frame. The hidden flag is clear after building.
- The block outlives a trip to the pit and back (observed). It was also still allocated when a session was left; there the program ended without an error (observed). Its models, shadows, sounds and reflection map should also last into the menu and the next session: the game frees none of a script's, as tried with single ones ([lifetimes.md](lifetimes.md#all-resources); inferred for a whole block). So free it yourself, at the end of the session at the latest.
- `0x737f0` frees the models but does not clear the block. Clear it, or build again into it; both builders clear it first. Do not call it twice (inferred).
- On the stock track `essay` the kart casts a shadow (observed). On the test track none was visible.

### The nine files of 524

Relative paths as below, or with the entry's base folder in front for mods. For the stock KZ kart (observed):

| # | File |
| - | ---- |
| 1 | `karts\b_kz1\b_kz1.cfg` |
| 2 | `bodyworks/kits\fl\fl.cfg` |
| 3 | `chassis\b_kz\b_kz.cfg` |
| 4 | `engines\i_kz1\i_kz1.cfg` |
| 5 | `tyres\kh\kh.cfg` |
| 6 | `driver\senior.cfg` |
| 7 | `bodyworks/frontbumpers\fl\fl.cfg` |
| 8 | `bodyworks/sidepods\fl\fl.cfg` |
| 9 | `bodyworks/rearbumpers\fl\fl.cfg` |

File 6 is the driver's physics file. With `driver\driver.cfg`, which describes the model, 524 returns `1` (observed). The parts of a kart are named in its `gfx.cfg` (`chassis`, `engine`, `tyres`), the parts of a bodywork in the kit's `gfx.cfg`.

### The pose of 526

132 bytes (`0x1cac60`). Offsets are decimal.

| Offset | Type | Field | Goes to struct |
| ------ | ---- | ----- | -------------- |
| 0 | `f32[16]` | kart matrix, four rows, position in the last column | `0x18` |
| 64 | `f32[4]` | flex of the chassis at each corner, in radians: turns that corner with its wheel about the kart's forward axis. `0.5` at the left front pushed the wheel into the ground (observed) | `0xE4` |
| 80 | `f32[2]` | rotation of the front wheels, left and right, in degrees | `0x184`, `0x240` (observed) |
| 88 | `f32[2]` | speed of the front wheels, rad/s | `0x180`, `0x23C` (observed) |
| 96 | `f32` | rotation of the rear axle, degrees | rear wheels, `0x480` (observed) |
| 100 | `f32` | speed of the rear axle, rad/s | rear wheels, `0x47C` (observed) |
| 104, 108 | `f32` | left and right front wheel: tilt about the kart's forward axis, in degrees, the same direction on both sides (observed) | spindle and wheel matrices |
| 112, 116 | `f32` | left and right front wheel: degrees added to its steering angle (observed: `30` gave a heading of 29.4 and 30.6, `0` gave −0.6 and 0.6) | the same, and the heading at `+0x40` of the spindle |
| 120 | `f32` | steer, −1 to 1 | `0x58`, and in degrees `0x5C` |
| 124 | `int` | `1`: take the next value | |
| 128 | `f32` | how far the radiator is covered | `0xD8` |

With zeros behind the matrix the kart stands with straight wheels (observed). Take the height from the ground: the matrix of a kart that stands on the track had its origin 0.036 m above it on the flat test track (observed).

526 places wheels, spindles, detachable parts and driver for the setup (`toe`, `camber`, ride height, tyre type). It does **not** write pedals (`0x8C`–`0x9C`), hands, looking, tuck, dirt, wear, or the damage of the parts.

## Building the models

### Building from files

`0x64380` clears the block and builds the kart from the text files and models on disk.

| # | Argument |
| - | -------- |
| 1 | block |
| 2, 3 | kart index, bodywork index |
| 4 | paint id, or `0`. With `*` in front (`*official`) a paint of the bodywork, else of the kart |
| 5, 6 | intake id, its paint |
| 7, 8 | helmet id, its paint |
| 9, 10 | suit paint, font of the name on the suit |
| 11 | race number, as text |
| 12 | `int`: `1` paints the plate's background in the colour from the kart's `gfx.cfg`, `0` leaves it white |
| 13 | name on the suit |
| 14, 15 | dash id, its paint |
| 16 | flags |

Empty text (not a null pointer) stands for "no paint". Without paints kart and suit are white (observed).

**Check the helmet first:** `0x64380` takes any, also one for another type of driver. When the game reloads a kart from its slot (`0x93290`), it calls `0x2d210(kart id, helmet id, char out[112])` before and passes `out` as the helmet:

| Result | Meaning | `out` |
| ------ | ------- | ----- |
| `0` | the helmet has the `driver_type` of the kart | its id |
| `1` | it does not, or is not installed | the first helmet that fits |
| `2` | no helmet fits, or the kart is unknown | not written |

After `1` or `2` the game passes an empty helmet paint.

| Flag | Meaning | Used by the game for |
| ---- | ------- | -------------------- |
| `0x01` | no sounds | trainers |
| `0x02` | no shadows | the kart in the menus |
| `0x04` | no cockpit set | every kart but the player's |
| `0x08` | no driver | the kart in the menus |
| `0x10` | the `temporary` models of the `gfx.cfg` files instead of `model`, without shadows, dash, sounds and reflection map | — |
| `0x20` | leave out some textures when loading (`skip` of engine calls 81–84, 156 and 157) | the kart in the menus |

The game passes `0` for the player, `4` for other karts and replays, `5` for trainers and `0x2D` in the menus. No stock file has `temporary` keys, so with `0x15` the function built nothing (observed).

### Building from preloaded models

The game preloads the parts of karts that may join, and then copies them. A script can do the same (observed):

| Step | Call | Took |
| ---- | ---- | ---- |
| Chassis, seat, tyres, engine, driver | `0x6c170(kart index, 0)` | 0.7–0.8 s |
| Exhaust | `0x74d50(kart index)` | 2 ms |
| Bumpers, sidepods, fuel tank | `0x6cea0(bodywork index, 0)` | 146 ms |
| Intake silencer | `0x6d450(intake index, 0)` | 3 ms |
| Helmet | `0x6d890(helmet index, 0)` | 7 ms |
| Dash | `0x6dba0(dash index, drive type)`; the kart's `drivetype` (`0`, `1` or `2`) | 4 ms |
| Then for each kart | `0x71530(block, kart index, bodywork index, intake id, helmet id, dash id, flags)` | 5–15 ms |
| Its paints, number and name | `0x72de0(…)`: the arguments 1 to 15 of `0x64380` | 40 ms without paints, 80–140 ms with |

Lookups for the indexes: `0x2c3a0` intake, `0x2d190` helmet, `0x2ec30` dash, each `(int* out, id)`.

- `0x71530` returns `1` and builds nothing if the chassis, the tyres, or a bumper or sidepod is not preloaded (observed). Other missing parts are only left out.
- `0x72de0` loads what was left out, but remembers only the driver and the helmet as loaded. **Called a second time, it loads a dash or intake that was not preloaded again**, and after freeing one model of each stayed behind on the track with no owner (observed). Seat, engine and fuel tank are read to do the same. With everything preloaded, two calls left no model behind (observed). So preload everything, and repaint at will.
- **Never call `0x72de0` with only `0x6c170` done:** without `0x6cea0` for the bodywork it crashes the game (observed).
- `0x72de0` also loads the sounds, even for a block built with flags `5` (observed: `0x5E20` and `0x5E30` went to `1`). They stay silent until `0x74430` turns them on.
- The preloaders do nothing for a part that is there already. Beyond these numbers they give up: chassis 10, tyres 1, engines 5, drivers 2, seats 2, each kind of bodywork part 10, fuel tanks 5, intakes 5, helmets 5, dashes 5, both kinds together. **With one tyre type preloaded, a kart on another type cannot use this way.** The game then uses the shared models in `misc\temporary\`, if there are any.
- The numbers are shared with the game. In an online session it preloads too, so a script takes places from it (inferred).
- The game frees all preloaded parts at the end of a session (game event 44, `0x31320`). Free the karts before (inferred).

### Other functions

| Function | Does |
| -------- | ---- |
| `0x64df0`, `0x65e60` | Swap bodywork with fuel tank, intake and dash: free the old models and load the new ones from files. The first does one set, the second both sets of a block, and keeps the new parts hidden if the block is hidden. The game uses the second for the kart in the menus (`0x116c60`), but it also works on the player's kart on the track (observed). Each swap leaves the old parts' entries behind in the shadow groups, which hold at most 20 each. Arguments and limits: [live-swaps.md](live-swaps.md#one-part-0x65e60) |
| `0x731f0(kart index, bodywork index, paint id, model*)` | Finds a paint file and paints one model with it (engine call 158) |
| `0x73570(block)` | Hides everything |
| `0x735e0(block)` | Clears the hidden flag. The next pose shows the kart |
| `0x73790(block, f32)` | Alpha of all models (engine call 96) |
| `0x737f0(block)` | Frees models, shadows, sounds and reflection map |
| `0x63c50`, `0x63e30` | Show and hide all models of one [set](#a-set) |
| `0x641a0`, `0x64040` | Show the cockpit set only in one viewport, hide the outside set there (engine calls 95 and 94) |
| `0x74430(block, f32, f32)`, `0x744b0(block)` | Sounds on, off, [spawning-karts.md](spawning-karts.md#model) |
| `0x28880(vehicle, setup out, setup in, flags)` | Copies a setup field by field. Flag `1` leaves the fuel, `2` tyre set and pressures, `4` the fields 24 and 25 |

## Posing

`0x7c8a0(block, struct, mode, dash data, weather, viewport)`:

| Mode | Shown |
| ---- | ----- |
| `0` | outside set only |
| `1` | cockpit set in the given viewport, outside set in the others |
| `2` | as `1`, without steering wheel, dash, driver and helmet |
| `3` | as `1`, without driver and helmet |

`dash data` may be `0`. Weather `2` (rain) picks the wet visor and suit. `viewport` is its number plus 1. It also updates the sounds, even while the block is hidden; that does nothing until they are turned on.

A ghost needs mode `0`. The other modes need a block built without flag `4`, else they work like `0`. With flags `1` and viewport `1` they showed what the table says in the driver's view, and with viewport `2` that view kept the outside set (observed). In mode `1` the driver had no head: the cockpit helmet is not visible from outside. The cockpit set took 22 more models. `0x71530` builds only the outside set.

### What the pose reads

Fields of the 512 struct that `0x77340` uses. A script may set them by hand after 526.

| Offset | Moves |
| ------ | ----- |
| `0x18` | the whole kart |
| `0x5C` | steering wheel, and the driver's arms with it, in degrees |
| `0x8C`, `0x90` | throttle and brake pedal, and the driver's feet, 0 to 1 |
| `0x94`, `0x98`, `0x9C` | front brake lever, clutch lever, shift lever |
| `0xD8`, `0xDC` | cover of the radiator |
| `0xF4` + 188·i | wheel i (left front, right front, left rear, right rear): matrix `+0x28`; speed `+0x8C`, from 10 rad/s the blurred rim, from 20 and 65 other tyre pictures; rotation `+0x90`, which turns only the front brake disc: the wheel itself turns with its matrix, so use offset 80 of the pose; radius `+0x94`; dirt `+0x9C`, `+0xA0`, `+0xA4` (steps at 0.1 and 0.7); wear `+0xAC` (steps at 0.015, 0.3, 0.6) |
| `0x3E4` + 76·i | front spindles: matrix, and the heading at `+0x40` |
| `0x47C`, `0x480` | speed of the rear axle (blurs the chain from 10), its rotation (sprocket, chain, rear brake disc) |
| `0x488` | tyre type, which picks the tyre's picture |
| `0x48C`, `0x490` + 244·i | number of detachable parts, and each: hit `+0x64`, damage level `+0x68`, came off `+0x6C`, matrices |
| `0x12DC` | wing |
| `0x12E0` | `1`: no driver and helmet |
| `0x12E4` | driver matrix |
| `0x1364`, `0x1368` | tucked, how far |
| `0x136C`–`0x1378` | right hand |
| `0x137C`–`0x1388` | left hand |
| `0x138C`, `0x1398` | looking to a side: `1` left, `2` right; how far, 0 to 1 |
| `0x13B4` | lean of the head; half the value, limited to ±1 |

### Driver

The driver is one model with bones. Clips from `driver.anm` and its followers are mixed by weight. The hands on the wheel come from the clip `steer`. Two bone chains take over only when a hand reaches for the shift lever, the intake or the radiator (read; `0x77340`).

| Hand fields | Meaning |
| ----------- | ------- |
| `0x136C` (right), `0x137C` (left) | what the hand does, below; `0` = at the wheel |
| `0x1370`, `0x1380` | place in the clip, 0 to 1 |
| `0x1374`, `0x1384` | `1`: the clip is weighted with the next value; `0`: the clip has its full weight |
| `0x1378`, `0x1388` | how far the hand has gone, 0 to 1. The bone chains use it in both cases |

| Value of `0x136C` | Does | Checked |
| ----------------- | ---- | ------- |
| `1`, `2` | to the shift lever, shifting up or down | observed |
| `3` | raises an arm | observed |
| `4` | complains: raises the right arm with an open hand, then swings it down across the body | observed |
| `5` | cheers | observed |
| `6` | angry: raises an arm in front of the helmet, finger or fist up, then down | observed |
| `7` | thumbs up | observed |
| `8` | pulls a tear-off from the visor: hand to the visor and back to the wheel | observed |
| `9` | front brake lever | tried on `b_kz1`, which has none: the hand stays at the wheel |
| `10` | covers the intake silencer | observed |

| Value of `0x137C` | Does | Checked |
| ----------------- | ---- | ------- |
| `1` | clutch lever | read |
| `2` | covers the radiator | observed |

- **Shift lever, intake, radiator:** below 0.5 the hand leaves the wheel, from 0.5 to 1 it goes to the target. So set `0x1378` to `1` for the end position. With `0x1374` and `0x1378` both `0` the hand stays near the wheel (observed). The shift lever needs a kart with one: on `b_kz1` the right hand went down to the right of the wheel (observed; whether it touches the knob could not be judged).
- **Front brake and clutch lever:** with `0x1374` = `0` the place (`0x1370`, `0x1380`) mixes the clips for the released and the pressed lever; with `1` only the released one is used, weighted.

A ghost shows all of these too, and the look to the side and the tuck, if the fields are written into its struct before the pose (observed, right-hand gestures `3` to `8` and `10`).

Clip positions: steer and head at `0.5 · v + 0.5`, with v = steering wheel angle ÷ (`steer_rot` ÷ 2) or the lean of the head. Throttle and brake at the pedal × `throttlescale` or `brakescale`.

### A standing driver

No game function is needed (observed):

1. `81(out driver, "driver\driver.hrc", 0, 0)`
2. `129(driver, "driver\driver_stand.anm")`
3. `130(driver, out clip, "crossed arms")`. Others in the file: `hips`, `right hip`, `left hip`, `crossed arms in`, `crossed arms out`
4. `83(out helmet, "driver\helmets\sk6\helmet.hrc", 0, driver, "DriverRIG_Head", 0)`. The file name is `model` in the helmet's `gfx.cfg`
5. `131(driver, clip, 1)`, `133(driver, clip, 0.5)`, `134(driver, clip, 1.0)`: mode, position in the clip, weight
6. `90(driver, matrix)`
7. At the end `92(driver)` and `92(helmet)`

He is white and has no shadow (observed). Move the position in 133 every frame to play the clip.

## Places on a kart

Where something is that shall sit on a kart, right before engine call 66, when the game has posed all karts:

| Place | How |
| ----- | --- |
| Kart | The chassis model's matrix (`+284` in the model), moved back by the offset at `0x004` of the block |
| Wheel | The matrix of the tyre model. It turns with the wheel |
| Steering wheel | 124 on the chassis model with the node at `0x098` |
| Helmet | 124 on the helmet model with object `1`, then the model's matrix. The helmet hangs on the driver's head, and only 124 or drawing works its place out |

- Axes (observed on one or more karts of every make): the helmet's `x` goes to the crown, `y` to the right, `z` to the back. The steering wheel's `x` goes to its top, `y` to the driver, `z` to the left, but not in `r_ekart`. All four wheels have `x` along the axle to the right.
- The helmet's origin is in the neck, 0.24 m below the crown.
- The numbers of the models change when the game loads the kart anew, so read them from the block in every frame.
- In the cockpit the game hides the helmet in one viewport with 94 (`+6400` in the model). Give what sits on it the same value.
- The flag `0x100` at `+272` of a model is set while 93 hides it.

## How the game does it

| Kart | Function | How |
| ---- | -------- | --- |
| Karts in a session | `0x7fc00`, `0x820d0`, `0x93290` | `0x71530`, then `0x72de0`; `0x64380` if that fails |
| Trainers | `0x35670` builds, `0x120010` draws | Pose from the recording with `0x35200`, which calls 526; mode `0`; alpha. This is the recipe above |
| Kart in its pit place | `0x298d0(slot, –, struct out, matrix out or 0)` | Struct for a kart on the ground at the place from engine call 312, levelled by its four wheels, driver off (`0x12E0` = `1`) |
| Kart on its stand | `0x29340(slot, –, struct out, stand matrix out, place matrix out)` | The same, on the stand (`0x13E4` in the struct) |
| Kart in the menus | `0x116c60`, `0x115c60` | Block at `0x56A000` |

The trainer's kart is hidden when it is near the player's (less than 1.4 m to the side, 1 m up or down and 2 m along). Ahead of the player its alpha rises from 0.2 to 1 between 2 and 10 m, in a corridor that widens from 1.4 to 4 m to each side; elsewhere it is 1. The trainers' entries are at `0x8E9080`, `0x951080` and `0x8FD100` + 34,000·i, with the block at `+0x2D0` (`0x8E9350`, `0x951350`, `0x8FD3D0` + 34,000·i). More in [replays.md](replays.md#trainers).

## The model block

33,016 bytes; at `0x0198` in a kart slot. Values are model numbers and node numbers for engine calls 81–161, unless noted.

| Offset | Field |
| ------ | ----- |
| `0x0000` | [set](#a-set) seen from outside |
| `0x2F08` | cockpit set loaded |
| `0x2F0C` | cockpit set shown |
| `0x2F10` | set seen from the cockpit, same layout |
| `0x383C` | data of the dash (`0x57890`) |
| `0x5E18`, `0x5E1C` | group of shadows (engine call 218), of ambient shadows (223) |
| `0x5E20` | brake and tyre sounds loaded |
| `0x5E24` | sounds on; `0`: `0x76670` does nothing |
| `0x5E30` | engine sounds loaded; data of the sounds up to `0x80F0` |
| `0x80F0` | live reflection map from engine call 210. 211 ties it to the chassis model, 213 gives it to every model of the block, 212 frees it |
| `0x80F4` | hidden |

### A set

| Offset | Field |
| ------ | ----- |
| `0x000`, `0x004` | chassis model, its offset (3 × `f32`) |
| `0x010`, `0x020`, `0x030` | 4 tyre models; 4 empty models that carry the tyres' ambient shadows; 4 rim models |
| `0x040`, `0x050` | 4 rim nodes, 4 blurred rim nodes |
| `0x090`, `0x094`, `0x098` | steering column node, axis; steering wheel node |
| `0x09C` | 2 × 36 bytes, left and right: spindle node, axis `+0x4`, chain of the steering rod `+0x8`, point on the spindle `+0xC`, direction `+0x18` |
| `0x0E4` | engine model |
| `0x0E8`, `0x0EC` | rear sprocket node, axis |
| `0x0F0`, `0x0F4`, `0x100` | radiator node, position and direction for the hand |
| `0x10C`, `0x114` | 2 front brake discs, 2 axes |
| `0x11C`, `0x120` | rear brake disc, axis |
| `0x124`, `0x130` | throttle, brake: node, axis, largest turn |
| `0x13C`, `0x140` | chain of the brake rod, point on the chassis |
| `0x14C`, `0x158` | front brake lever, clutch lever: node, axis, largest turn |
| `0x164` | shift lever: node, axis, largest turn, position `0x170`, direction `0x17C` for the hand |
| `0x188`, `0x18C` | chain of the shift rod, point on the engine |
| `0x198`, `0x19C`, `0x1A0`, `0x1AC` | intake model, node, position and direction for the hand |
| `0x1B8`, `0x1C8` | 4 textures of the tyre's side, 4 of the tread |
| `0x1D8`, `0x278` | frame of each for each tyre type, `int[4][10]` |
| `0x318`, `0x31C`, `0x320` | chain texture, axis, ratio |
| `0x324`–`0x334` | radiator cover: texture, axis, ratio, node, largest turn |
| `0x338`–`0x364` | wing |
| `0x368`, `0x36C` | fuel tank model, seat model |
| `0x370`, `0x374`, `0x378` | front bumper, sidepods, rear bumper models |
| `0x37C`, `0x380` | number of detachable parts; parts of 124 bytes: model, name `+0x4`, nodes per damage level `+0x68`, number of levels `+0x78` |
| `0x858`–`0x86C` | loaded: fuel tank, seat, engine, intake, dash, driver |
| `0x870` | **driver model** |
| `0x874` | **helmet model** |
| `0x878`, `0x884` | driver's offset, `steer_rot` |
| `0x888`, `0x88C` | bone chain of the left hand, of the right hand |
| `0x890`, `0x894`, `0x898` | textures: visor, suit, name on the suit |
| `0x89C`, `0x8A0` | `throttlescale`, `brakescale` |
| `0x8A4`–`0x904` | 25 clip numbers: `steer`, `tuck`, `frontbrakesreleased`, `frontbrakespressed`, `clutchreleased`, `clutchpressed`, `head`, `lookleft`, `lookright`, `throttle`, `brake`, `shiftblend`, `shiftupleft`, `shiftupright`, `shiftdownleft`, `shiftdownright`, `raisearm`, `complaint`, `win`, `angry`, `thumbsup`, `tearoff`, `airchoke`, `radiatorblend`, `radiatorarmcover` |
| `0x908`, `0x90C` | left grip: type, position. Loaded, but `0x77340` never uses the grips |
| `0x918`, `0x91C` | right grip: type, position. A kart from preloaded models gets the left position here too |
| `0x928` | dash model |

So the driver's model is at `0x0A08` in a kart slot, the helmet at `0x0A0C`.

Axes: `0` x, `1` y, `2` z, `+4` for the other direction. A chain is the number that engine call 135 gives for a rod or an arm ([model-files.md](model-files.md#animation)).

## Preloaded definitions

What the preloaders keep, and what `0x6ebf0` builds from. They sit in the entries of the [lists in memory](content-files.md#lists-in-memory). A script needs them only to see what is loaded. Offsets are decimal.

| List | Loaded | Model | More |
| ---- | ------ | ----- | ---- |
| Karts | — | — | ids from `gfx.cfg`: chassis 1704, engine 1804, tyres 1904, driver 2004; plate colour 2104; drive type 2108 |
| Bodyworks | — | — | ids: front bumper 628, sidepods 660, rear bumper 692, fuel tank 724; `gfx.cfg` read 624 |
| Chassis | 296 (`3` = the shared stand-in) | 332 | definition of 3,736 bytes from 296, below |
| Tyres | 296 (`3` = the shared stand-in) | 332 (4) | definition of 1,204 bytes from 296, below |
| Engines | 296 | 300 | sprocket 304, chain 408, radiator 516, cover 640, shadow 856, `intakelinkobj` 860; exhaust: loaded 4308, number of pipes 4312, positions 4316, directions 4340, limits 4364 and 4368 in revolutions per second (rpm ÷ 60) |
| Bumpers, sidepods | 296 | 300 | shadow 304, ambient shadow 308, number of detachable parts 312, parts of 504 bytes from 316: name, 4 node names from `+100` (100 bytes each), their number `+500` |
| Seats, fuel tanks | 292 | 296 | shadow 300 |
| Intakes | 496 | 500 | node 504, position 604, direction 616, shadow 628 |
| Helmets | 496 | 500 | visor texture 504, shadow 604 |
| Dashes | 396, 404 | 400, 408 | the first pair from `gfx_c.cfg` (drive type 0 and 1), the second from `gfx_s.cfg` (2) |

**Chassis definition**, offsets from its start. Names are 100 bytes, points are 3 × `f32`:

| Offset | Key in `gfx.cfg` |
| ------ | ---------------- |
| 4, 36, 40 | id of the chassis, model, `xform` |
| 52, 152 | `steercolumn` name, axis |
| 156, 260, 264, 276, 280 | `steer` name; `leftgrip` type, position; `rightgrip` type, position |
| 292, 492 | `spindle0`–`1` names, axes |
| 500, 700, 724, 748, 772 | `steerlink0`–`1` names, `pos`, `rot`, `spindle` point and rotation |
| 796, 996, 1004, 1104 | `brakedisc0`–`1` names, axes; `rearbrakedisc` name, axis |
| 1108, 1216 | `throttle`, `brake`: name, axis `+100`, `maxrot` `+104` |
| 1324, 1424, 1524, 1528, 1540 | `brakelink` name, `root`, present, position, point on the chassis |
| 1552, 1660, 1768 | `frontbrakes`, `clutch`, `shifter`: name, axis `+100`, `maxrot` `+104`; `shifter` also position 1876, direction 1888 |
| 1900, 2000, 2004, 2016 | `shifterlink` name, present, position, point on the engine |
| 2028–2291 | `wing` |
| 2292, 2308, 2708 | 4 rim models, 4 `rim` names, 4 `rim_blur` names |
| 3108, 3112 | shadow, ambient shadow |
| 3116, 3216, 3316 | `fueltanklinkobj`, `seat/linkobj`, `seat/id` |
| 3416, 3516, 3616 | `dashlinkobj`, `bodyworklinkobj`, `enginelinkobj` |
| 3716, 3728, 3732 | `driver/xform`, `throttlescale`, `brakescale` |

**Tyre definition**: models 36 (4), side textures 52 (4 names), their frames 452 (`int[4][10]`), tread textures 612, their frames 1012, shadows 1172 (4), ambient shadows 1188 (4).

**Driver definition**: two of 1,056 bytes at `0x6F7CE0`: used 0, file name 4, model 36, shadow 40, `helmetlinkobj` 44, `steer_rot` 144, left hand 148 (`refobj`), 248 (position), 260 (`endeffector`), 360 (`root`), right hand the same from 460, suit texture 772, name texture 872, number of animation files 972, their handles from 976.

## Runtime check (2026-12-22, `release14`)

Five games with the [probe](../../crates/probe), alone, on the test track and on `essay`; screenshots compared by eye. The last one followed the recipes of this file step by step. Expected each time: a kart in the picture where there is none before, and the named change after each call.

| Check | Result |
| ----- | ------ |
| Second `c_kf1` with the player's names, handle and setup, number 77, flags `5` | `0x64380` returned `0` in 516 ms; after 526 and one `0x7c8a0` kart, driver and number stood 5.6 m ahead and stayed without further calls |
| Before the first pose | the kart stands at the world's origin |
| Steer `0.6`, `-1` | wheels, steering wheel and arms turn |
| `0x136C` = `3`, `5`, `7`; tuck; look left | each pose visible |
| Alpha `0.4` | see-through |
| `0x12E0` = `1`, then `0` | driver gone, back |
| 93 on the kart's models | the driver alone, sitting in the air |
| `0x73570`; pose; `0x735e0`; pose | gone; the pose returns `1` and shows nothing; back |
| Posed before 66 in every frame, 1 and 3 m off the driven kart | stayed in place beside it while it drove and steered; 820 frames in 4.9 s |
| `b_kz1` while the player drives a `c_kf1`, struct not cleared | crash at `0x7968e` |
| The same, cleared, on `essay` | white KZ kart with number 5 and a shadow; 23 more models |
| Hand to the shift lever at `0.6`, `0.95` and `1`, to the radiator, to the intake; throttle `1` | each visible; at `0.6` the hand has only just left the wheel |
| Pose with `30` at 104 and 108; `30` at 112 and 116; `0.5` at 64 | front wheels lean; front wheels steer; left front wheel sinks into the ground |
| Flags `1`, modes `1`, `2`, `3` in viewport `1`; mode `1` in viewport `2`; mode `0` | driver without head; no driver and steering wheel; no driver; outside set; outside set. 45 models instead of 23, all freed |
| Pose with 100, 200, 55, 66, 300 and 77 from offset 80 | the values stood in the struct at the offsets above |
| `0x71530` before preloading | `1` |
| Preloading, then three karts | 22 or 23 models each; all three visible, with numbers 5, 8 and none |
| `0x72de0` with paint `*official`, suit `red`, helmet `red`, number 23 | painted; the other karts unchanged |
| `0x72de0` twice, dash not preloaded; intake not preloaded; all preloaded | one model left behind after freeing, the dash seen as a dark thing in the air; one; none |
| Flags `0x15` | returns `0`, no models |
| Standing driver | stands with crossed arms and helmet |
| Pit and back | all still there |
| `0x737f0`, 528, 92 | number of models as before, picture empty; 93 and 528 with the old handles return `1` |
| Left the session with a kart alive | the program ended without an error (the probe's sessions end with the program) |

The number of models was read from the first `int` behind the pointer at `0x975990`.

Check of the [places on a kart](#places-on-a-kart) (2026-12-23, `release14`), with cones that the hook put there:

| Check | Result |
| ----- | ------ |
| Cones on helmet and steering wheel of `c_kf1` and spawned `b_kz1`, `l_kz1`, `ms_kz1`, `t_kz1`, `c_mini60`, `r_ekart`, `b_2015_kz1` | in the same place and direction on all, but for the steering wheel of `r_ekart` |
| Matrices after 66, three times while the kart accelerated in a curve | cone and kart fitted to 2 µm, cone and wheel too |
| To the pit and back; the kart loaded anew as `b_kz1`; an instant replay | cones still in their places |
| `+6400` of the helmet in the cockpit and behind the kart | `1`, `0` |

Not covered: the dash of an own block, sounds of an own block, replay, race and pit screens, sessions with other players, rain, VR, lost and damaged parts, wing and front brakes, mods, how smooth it looks in motion. `0x65e60` was checked in [live-swaps.md](live-swaps.md#runtime-check), `0x64df0` only through it. The blurred rims at high wheel speed were posed, but made no difference that could be judged in the picture.

## Unknowns

- Whether a script's preloaded parts get in the way of the game's own in an online session.
- Whether the driver's hand meets the shift lever exactly.
