# Lifetimes of a script's things

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis (IDA export, Hex-Rays) and two runtime checks, [of every kind of thing](#runtime-check-2026-12-22-release14) and [of what is left behind](#runtime-check-of-leftovers-2026-12-22-release14). "Observed" was seen in the running game, "inferred" is a conclusion; the rest was read in the code.

What happens to the models, pictures, sounds, panels, boxes and karts a script made when the kart goes to the pit, the session ends, another event loads, a replay opens or the display mode changes.

## What a script can rely on

- **The game never frees a script's things.** There is no call that frees "all models" or "all sounds". At the end of a session the game frees its own things one by one, by the handles it kept (observed with one or more of nearly every kind below).
- **So a script must free them itself.** What it forgets stays in memory, and models stay in the scene, until the game closes. Closing the game with everything still alive is harmless (observed: exit code 0).
- **A handle is only a small number, and freed numbers are used again at once.** A script that kept a freed model's number 73 found the `WHEEL_RF` model of a game's kart there after the next event had loaded (observed). Set a handle to `0` when you free it, and never keep a handle of the game's own things over a session end.
- **Four things break at the end of a session:** what is attached to a game model, box group A, a kart of the script's own, and racing lines. See [What goes stale](#what-goes-stale).
- **Going to the pit and back changes nothing** (observed).
- **A change of the display mode makes a new window, OpenGL context and sound device** (observed). Engine handles survive it, a script's own hooks and OpenGL objects don't. See [Change of the display mode](#change-of-the-display-mode).

### When to do what

| Moment | How a script notices | What to do |
| ------ | -------------------- | ---------- |
| The hook starts | – | Load what lasts as long as the game: pictures, fonts, sound buffers, preloaded models, panels. Once is enough |
| The track of an event or replay file is in the physics | `RaceEvent`, for both. Without callbacks: the static space of world 1, `0x95D380`, is no longer `0` | Make boxes (371, 372) and racing lines (360). Observed: made right after `RaceEvent`, both worked |
| The models are there | `RaceAddEntry`, once or twice for the player's kart. **At `EventInit` (test session) and `RaceEvent` neither the track's model `0x8F15A4` nor the kart's models exist yet** (observed) | Attach models (83), make own karts (479, 482). First check that the model handle in the [kart slot](game-state.md), `+0x0198`, isn't `0`: on a server the callback also comes for karts without models (field `0x194` is `1`), and another driver's models are built later while the player is on track (observed with a [simulated driver](two-clients.md#joining-and-leaving)) |
| Kart leaves the pit, or goes back | `RunInit`, `RunDeinit` | Nothing |
| Another driver leaves | Slot `+0x8590` becomes `0`; `RaceRemoveEntry` comes at once only for a driver without a lap, else [at a session start or not at all](two-drivers.md#when-the-other-driver-leaves). The game frees that kart's sounds and models some time later (`0x93290`; observed after 72 s and after 262 s with [simulated drivers](two-clients.md#joining-and-leaving)) | Forget its handles; free or re-attach what was attached to it |
| Session ends | `EventDeinit`, then `RaceDeinit` | Free own karts (480, 528), racing lines (362) and models attached to a kart or the track (92). Forget every handle and pointer of the game |
| Replay file closes | `RaceDeinit` only (observed; there is no `EventInit` or `EventDeinit` for a replay) | The same |
| Instant replay opens or closes | No callback came (observed); the screen changes, see [ui.md](ui.md) | Nothing |
| Display mode changes | The context at `0x625420` or the window at `0x66BE60` is another one | Make raw OpenGL and OpenAL objects and hooks on the window again; engine handles need nothing |
| The script is unloaded | – | Free everything |

`EventDeinit` and `RaceDeinit` are sent at the start of the session's end (`0x962f0`), before anything with a handle is freed, so the game's own handles still work inside them. `RaceEvent` and `RaceDeinit` come for events and replay files alike (observed), so they are the pair to use. Which screens and calls lead to these ends is in [sessions.md](sessions.md) and [replays.md](replays.md).

### Clean-up checklist

One of each thing was made on the track and removed in this order, in one call, twice: in the pit, and in the main menu after the session's end. Both times nothing of it was left, and the next event had the same counts as in a game without a script (observed). A second, independent check ran the list right before `0x11aa10` left the session, with a model attached to the kart's `CHASSIS` as well, with the same result (observed). What a script doesn't have, it skips.

1. Stop everything that runs per frame with the kart: controls, 512, the pose, particles.
2. Kart slot filled by hand: write `0` to `0x0000`.
3. Sounds off `0x744b0(model)`, then free the particles `0x74c70(block)` and the kart's model `0x737f0(model)`.
4. Kart for looks: 528. For one in a slot the game has already done this if the session has ended; 528 then returns `1`, which does no harm (observed).
5. Simulated kart: 480. Then zero the whole slot.
6. Racing line: 362, and set the handle to `0` at once: [a freed one crashes the game](#what-goes-stale).
7. Label set 209, strip set 199.
8. Models: 92, those attached to a kart first. Preloaded models last: 155.

Boxes of group A can't be removed; they go with the track.

A script without a clean-up left its kart, line, strip set, label set and preloaded model in the menu and in the next event (observed).

**A new session within the same event needs no clean-up.** When a test session became a race, and when the race started again, there was no `EventDeinit`, no `RaceDeinit` and no 311, only `RaceSession` and `RaceCommunication` (with `RaceSessionState` before them on the restart). The spawned kart, its slot and its model were unchanged (observed).

## All resources

"Table" means no fixed limit: the table grows until the memory is full. "Stays" means the handle still names the same object. All frees take the handle as a plain number, except 665 and 667.

| Resource | Make / free | Limit | Pit, instant replay, mode change | Session end, replay file, new event | What the script must do |
| -------- | ----------- | ----- | -------------------------------- | ----------------------------------- | ----------------------- |
| Model | 81–87, 89, 148, 156 / 92 | table | stays | stays | Free with 92. A model attached to a game model loses its parent, see [below](#what-goes-stale) |
| Preloaded model | 153, 154 / 155 | table | stays | stays | Free with 155 |
| Preloaded animation | 159 / 160 | table | stays | stays | Free with 160 |
| Picture (sprite) | 233, 234 / 238 | table; shared by file name | stays | stays | One 238 for each 233 |
| Font | 186 / 188 | table; shared by file name | stays | stays | One 188 for each 186 |
| Label set (3D text) | 204 / 209 | table | stays | stays | 209 frees its labels too, and gives its font back |
| Light | 182 / 183 | 100, one of them the sun | stays | stays | Free with 183. Never free handle `0`, the sun |
| View | 178 / 179 | 12, the game used 1 | stays | stays | Free with 179 |
| Viewport | 162 / 170 | 10, the game used 1 | stays (in a replay inferred) | stays | Free with 170, which frees its lens effects too. After 162, call 164 (rectangle) and 163 (view) in the same frame: 162 alone crashed the game in the next one (observed) |
| Particle simulation, with its emitters | 376 / 377 | table | stays | stays, but is only stepped while a session runs | Free with 377 |
| Particle drawer | 191 / 195 | table | stays | stays | Free with 195 |
| Strip set (marks, trails) | 198 / 199 | **10**; the game used 4 to 6 | stays | stays | Free with 199. Take one at most. A 198 that can't read its picture still uses up a place, see [below](#how-handles-work) |
| Shadow set, soft shadow set | 218 / 222, 223 / 226 | table | stays | stays | Free |
| Live reflection map, fixed one | 210 / 212, 214 / 215 | table | stays | stays | Free |
| Sound buffer | 666 / 667 | table; equal samples are stored once | stays | stays | `667(1, pointer to handle)`; it also stops the sources that play it |
| Sound source | 664 / 665 | table; what the sound card can play at once is less | stays, a loop plays on | stays, **a loop plays on in the menu** | `665(1, pointer to handle)`. Stop loops with 663 at `RaceDeinit` |
| WAV file in memory | 669 / 670 | table | stays | stays | Free with 670 |
| `.ssc` sound group | 675 / 676 | table | stays | stays | Free with 676 |
| Ogg or video | 681 / 686 | table | stays | stays | Free with 686 |
| Camera set | 394, 402 / 395 | 50 | stays | stays | Free with 395. Only pass a handle you got: 395 doesn't check the range |
| Camera file | 400, 401 / 403 | table | stays | stays | Free with 403 |
| Track cameras (392), `.env` file (679) | 399, 680 | one each | the game's own | freed by the game | Don't load your own over them |
| Racing line | 360 / 362 | 100, the game uses 2 | stays | **stays, but belongs to a track that is gone; 366 then crashes** | Free with 362 at `RaceDeinit`. Pass `1` as fourth argument: a 360 that fails uses up a place, see [below](#how-handles-work) |
| Recorder | 896 / 901 | **10**, the game uses 1 | stays | stays | Free with 901 |
| Timing object | 888 / 889 | **10**; the game uses 2, 3 with a ghost, and one more for each loaded trainer (read) | stays | stays | Free with 889 |
| Panel | 260 or `0x268a80` / 261 | 20 open at once (read) | stays open | **stays open over the menu** | Close with 263 or free with 261. 260 returns `1` if the panel is already loaded |
| Menu definitions from an own file | `0x265ad0` / none | 50 menus, of which the game has 15. **Not checked:** the 51st writes outside the array (read) | stay | stay | Load each file only once: only the game's shutdown (249) frees them |
| Simulated kart | 479 / 480 | table; 10 to 20 before the [frame rate drops](spawning-karts.md#how-many) | stays and is simulated once placed | **stays, stands still until the next event** | Free with 480 at `RaceDeinit` |
| Kart for looks | 524 / 528 | table | stays | stays | Free with 528 |
| Box group A | 371 / none | 50 boxes, **not checked:** more overwrite the pointer to their space (read); one group per world | stays | **gone, with a stale pointer left** | Call 371 and 372 again after each load, never 372 alone |

"Stays" was observed for every line where nothing else is noted. More on each kind: [rendering.md](rendering.md), [model-files.md](model-files.md), [effects-and-weather.md](effects-and-weather.md), [game-sound.md](game-sound.md), [camera.md](camera.md), [ui.md](ui.md), [vehicle.md](vehicle.md), [physics-worlds.md](physics-worlds.md).

## What goes stale

**Models attached to a game model.** 92 on the parent (`0x2917c0`) sets the parent handle of its children, model `+276`, to `0` and leaves the children alive. A cone that was attached to the kart's `CHASSIS` was still there in the menu with parent `0` (observed). It is not put back on the next kart. Free it and make it again, or attach it anew.

**Box group A.** The boxes hang in the static space of the world, which engine call 311 (`0x1e50a0`) destroys with the track. World `+0x516C` (number of boxes) and `+0x5940` (their space) keep their old values (observed), so 372 would write to freed memory. In the next event nothing of the old boxes is hit by a ray, and 371 followed by 372 works again (observed): 371 never looks at the old group. A second 371 on the same track leaves the first boxes solid, with no way left to switch them off (observed).

**A kart of the script's own.** 311 frees the track, not the vehicles. In the menu, and while a replay file was open, the kart kept its place and wasn't simulated. When the next event loaded, it was simulated again at its old coordinates; on the new track there was no ground, and about 20 s later it was at y = −961 (observed). On another track with ground at the same place it stood there and could be driven (observed). The player's new kart got another handle, the lowest free one. 480 still freed it.

**Racing lines.** A line points to the track part of its world (`+0xCE8`), a fixed place. 311 empties it and the next track fills it again. The calls don't check whether the track or the line still exists (all observed):

| Line | 361, 365, 367 | 363 | 366 |
| ---- | ------------- | --- | --- |
| Valid, no track loaded | the old values | works | **crash** at `0x25542a` |
| Valid, another track loaded | the old values | answers from the old line's shape | a point on the **new** track, at the old line's distance |
| Freed | **crash**, null pointer at `0x24e5ff`, `0x24ffb5`, `0x250315` | null pointer (read) | **crash** at `0x24e91a` |

362 freed an old line both in the menu and in the next event, and returned `1` for one that was already freed (observed).

**What is still drawn.** A script's label, box, strip set and free kart model show in the instant replay, and in the main menu too, around the menu's own kart if they are near the middle of the world (observed in screenshots). Hide or free them if that disturbs.

**A new kart must be placed with 482 first.** 479 leaves the pointer from each wheel to its tyre data at `0`; only 482 (`0x1db110`) and 488 (`0x1dc3d0`, read) set it. A kart that was never placed is not simulated and does no harm, in the pit or on track. 481 as the first placement crashed the game at the next physics step, in `0x1d2fd0` (all observed).

## How handles work

Most engine objects are in a **handle table**: a count, then 16 bytes per entry (handle, padding, pointer), sorted by handle.

| Function | Arguments | Effect |
| -------- | --------- | ------ |
| `0x1c06e0` | `(pointer to table, handle out, size)` | Makes a zeroed object and gives it the **lowest free number** from 1 on |
| `0x1c0a90` | `(pointer to table, handle)` | Frees the object and its number |
| `0x1c0910` | `(table, handle)` | Pointer to the object, or `0`. This is how to ask whether a handle is alive |
| `0x1c0bf0` | `(pointer to table)` | Clears a whole table. Its only caller is 209, for the labels in one set |

- The table moves in memory when it grows or shrinks. The objects don't (observed): a pointer from `0x1c0910` holds until the object is freed.
- A live handle proves only that *something* has that number.
- Pictures and fonts have a reference count (picture `+340`, font `+260`): loading the same file name again gives the same handle and one more reference (observed). `.frm` pictures are never shared.

| Table pointer | Objects | Table pointer | Objects |
| ------------- | ------- | ------------- | ------- |
| `0x975990` | models | `0x6257B8` | sound buffers |
| `0x625278` | preloaded models | `0x6257C8` | sound sources |
| `0x625270` | preloaded animations | `0x625880` | WAV files in memory |
| `0x625290` | pictures | `0x625878` | `.ssc` groups |
| `0x9755E0` | fonts | `0x61E1D0` | Ogg and video |
| `0x625280` | label sets | `0x61D008` | camera files |
| `0x625288` | particle drawers | `0x95A090` | simulated karts |
| `0x6219E8` | particle simulations | `0x96C4C0` | karts for looks |
| `0x9759B8`, `0x9759B0` | shadow sets, soft shadow sets | `0x95A098` | remote karts (529 / 532) |
| `0x975980`, `0x975988` | live, fixed reflection maps | `0x622988` | open files |

A table pointer is `0` while its table is empty.

The rest are fixed arrays. When one is full, the call returns `1`, except for the menu definitions. A failed call may leave its output alone or write `0`, and `0` is a real handle for some, so check the return value.

**Two calls lose a place when they fail** (observed): 360 without a file and with `0` as fourth argument, and 198 with a picture it can't read. They return `1` and give no handle, but the place stays taken. For 198 that is one of only ten; 199 with the number of the place + 1 frees it, see [world-drawing.md](world-drawing.md#strips-198203). After such a 360 the place points to freed memory, so don't pass its number to 362.

| Array | Places | Handles from | Address |
| ----- | ------ | ------------ | ------- |
| lights | 100 × 60 bytes | 0 (the sun) | `0x96F540` |
| views | 12 × 228 bytes | 1 | `0x96E980` |
| viewports | 10 × 1,872 bytes | 0 | `0x970CC0` |
| strip sets | 10 pointers | 1 | `0x975600` |
| camera sets | 50 × 1,396 bytes | 0 | `0x60BF60` |
| racing lines | 100 pointers | 1 | `0x96C4E0` |
| recorders | 10 pointers | 1 | `0x66BF00` |
| timing objects | 10 pointers | 1 | `0x66BFA0` |
| menu definitions | 50 pointers | – | `0x96D5D0` |
| open panels | 20 × 20 bytes, the panel's handle first | – | `0x96D76C` |

## What the game frees, and where

All of it goes through handles the game module keeps, so nothing of a script is hit.

| Function | When | What it frees |
| -------- | ---- | ------------- |
| `0x962f0` | The session ends for the client: game event 44, also called by event 39 (`0x84230`), see [game-events.md](game-events.md) | Sends 926 and 935 (`EventDeinit`, `RaceDeinit`) first. Then for each kart slot its sounds, vehicle (480, 532), camera set, label, second vehicle (528) and models (`0x737f0`); the preview kart, the label set (209), the track cameras (399), the particle simulations (`0x746c0`), the track (`0x19700`), and 311 for worlds 3 and 1. Clears all 50 slots. The trainers and the ghost with their timing objects go in `0x36b60` |
| `0xb1b90` | The event ends on the server (event 14) | Karts of its entries (532, 528), the kart files it loaded, the particle simulations if the flags `0x6F7468` and `0x6B0FF4` are set, and 311 for its world, 2 |
| `0x93290` | Each frame of the client (event 25), for a driver who has left | Once the instant replay no longer needs that kart: its camera set and label, then its second vehicle (528), models and sounds. A script notices the moment by engine call 528 (observed); its handle is the slot's `0x9EBC` (observed). No plugin callback comes (observed) |
| `0xf0dd0` | A replay file closes or can't be used (from `0xfe110`, `0xef5a0`) | 935, then the same kinds of things as the session's end, and 311 for world 1 |
| `0x19700` | From both ends | Marshals and the track's model, its two racing lines (362), light, glows, sky, `.env` file |
| `0x1249e0` | Kart leaves the track screen | The view, viewport, pictures and panels that `0x1243d0` made for it |
| `0x11f300`, `0x1aaeb0` | The game closes | The menus (249) and the engine |

An instant replay (screen `replay` with argument 0, 3 or 5) only makes and frees its own pictures, views and panels. It keeps the session.

## Change of the display mode

Engine call 61 (`0x1ab070`) stores the mode and sets `0x3EF4C4`. At the end of the frame, after the picture is shown, `0x1aaf60` closes the OpenAL device and the OpenGL context, destroys the window, opens all three again, and fills everything from copies in memory: models, textures, pictures, fonts, shadow and reflection maps, particle drawers, strip sets, lens effects and sound buffers. Looping sources play on, one-shots are stopped.

So handles stay valid. **What a script made with OpenGL or OpenAL directly is lost**, and the old numbers may name new objects. So is everything tied to the window, such as a replaced window procedure. Compare the context at `0x625420`, the sound device at `0x625808` and the window at `0x66BE60` with the last ones before each use.

## Runtime check (2026-12-22, `release14`)

Method: test track, test session with `c_kf1`, driven by the probe. In the pit, 26 objects with a handle table were made (some kinds more than once, such as six models), and one in each fixed array, plus a box, a child on the chassis, a silent looping source and an own panel. After each step every handle was looked up with `0x1c0910`. The same pointer means the object stayed. The steps with a handle were done in two independent rounds; filling the arrays and loading a picture twice in one.

The probe commands for the steps:

| Step | Commands |
| ---- | -------- |
| Look up a handle | `call 0x1c0910 p:[<table pointer>] <handle>` |
| Change the mode | `engine 61 1024 576 32 0 0 0 0` |
| Instant replay, and back | `call 0x11a5d0 s:replay 5`, `call 0x11aa10` |
| From the pit to the main menu, in one `send` | `call 0x11aa10`, `poke 0x5722E0 i32 0`, `call 0x11ad70 s:ui s:home/main_menu 0` |
| Replay file, from the menu | `poke 0x66C200 text <path>`, `call 0x11a5d0 s:replay 1`; close with `call 0x11aa10` |
| New local event, from the menu | `poke 0x5630BC i32 0`, `poke 0x66E124 text <track>`, `call 0xbb860 0 9 0 s:ID_START`. The announce flag `0x9A14D0` stayed `0` |

Leave to the menu this way once per game. After the second time the next event's screen path was garbage (`3149824/time_trial`), one game crashed in it while drawing strip sets (`0x2a253c`) and another on leaving again (`0x11aad7`). The cause is probably this way out, not a script's things: with all of them alive, one leave and one new event never crashed (inferred).

| Step | Result |
| ---- | ------ |
| Onto the track, back to the pit | All pointers, places and the panel unchanged. A ray still hit the box |
| Mode change from 1280 × 720 to 1024 × 576 | Window, context and sound device new, all pointers the same, the source still playing |
| Instant replay opened and closed | Unchanged |
| Session left to the main menu | All pointers the same. The game's own things were gone: racing lines, timing objects, recorder, three of its four strip sets, its simulated karts. The child's parent went from 3 to `0`. The static space `0x95D380` became `0`; box count 1 and the pointer at `0x95F9E0` stayed. The panel stayed open |
| Script's model 73 freed, replay file opened and closed | The others the same. The ray went through the box's place |
| New local event on `essay` | The others the same. Number 73 was now `WHEEL_RF`. The ray went through the box's place until 371 and 372 were called again. The old kart was falling: y = −961, in the other round −1,098 |
| State when the callbacks of that event came | `RaceEvent` and `EventInit`: `0x95D380` set, track model and `CHASSIS` handle `0`. `RaceAddEntry`, 2 s later: both set |
| 371, 372 and 360 right after `RaceEvent` | All returned `0`; in the pit a ray hit the box |
| Fixed arrays filled up | Successes until `1` came back, with those already in use: lights 98 + 2, views 10 + 2, viewports 9 + 1, strip sets 3 + 7, recorders 8 + 2, racing lines 97 + 3, camera sets 48 + 2 |
| Same picture and font loaded again, then freed once | Same handle; count 1, 2, 1 |
| All made, mode change, menu, new event, all freed | All 35 frees returned `0`, and every table and array was back at its count from before |
| Game closed with everything alive | It closed normally, exit code 0 |

Not covered: multiplayer, where drivers leave; whether the pictures look right after a mode change (only handles and contexts were compared); more than 20 open panels, 50 menus or 50 boxes.

## Runtime check of leftovers (2026-12-22, `release14`)

Method: several games on the test track, its variant with pads and `essay`, driven by the probe. A library of the check's own made the calls and caught access violations, so that a crash could be read as an address. New sessions within an event were started with `0x139000(7, 0, …)`.

| Check | Result |
| ----- | ------ |
| 361, 363, 365–367 with a valid line, with no track, on another track, with a freed line | The table in [What goes stale](#what-goes-stale). 363 with a freed line was not run |
| Session left with karts 3 and 4 in slots (`0x0194` = `0`) and 5 without one | The trace showed 528 for the slots' karts for looks, 480 only for the game's own karts, and 311 for worlds 3, 1 and 2. Karts 3 to 5 were all still there |
| Replay file opened from the menu with these karts alive | Opened and closed without an error; the karts didn't move |
| Test session to race, then the race again | No 926, 935, 311 or 480; kart, slot and models unchanged |
| Clean-up list in the pit; in the menu | Karts, models, lines, strip sets, label sets and preloaded models back at the count of a game without a script (menu: 25 models, no karts, no lines, 1 strip set) |
| The same without the list | In the menu one more kart, model preload, line, strip set and label set; all still there in the next event |

A second check, with its own commands and no library, repeated the leftover kart in the menu, in a replay file and in the next event, the new sessions within an event, and the list right before the session's end. Three crashes were made without a guard, and Windows' event log gave the same addresses: 361 with a freed line at `0x24e5ff`, 366 with no track at `0x25542a`, and `0x72de0` after `0x6c170` alone in `MSVCR90`. 366 with handle `0` returned `1`.

Not covered: the list run from inside the `EventDeinit` callback itself.

## Unknowns

- How many sources OpenAL offers on other systems. Here it offered 255 and the game used its 32 (`max_sounds`); a loop had the same level and frequency before and after a device rebuild ([measured](game-sound.md#runtime-check-of-the-recorded-mix-2026-12-22-release14)).
