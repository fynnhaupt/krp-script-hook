# Lifetimes of a script's things

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis (IDA export, Hex-Rays) and a [runtime check](#runtime-check-2026-12-22-release14). "Observed" was seen in the running game, "inferred" is a conclusion; the rest was read in the code.

What happens to the models, pictures, sounds, panels, boxes and karts a script made when the kart goes to the pit, the session ends, another event loads, a replay opens or the display mode changes.

## What a script can rely on

- **The game never frees a script's things.** There is no call that frees "all models" or "all sounds". At the end of a session the game frees its own things one by one, by the handles it kept (observed: 25 objects made for the test, from models to karts, outlived pit, session end, replay, a new event on another track and a change of the display mode).
- **So a script must free them itself.** What it forgets stays in memory, and models stay in the scene, until the game closes. Closing the game with everything still alive is harmless (observed: exit code 0).
- **A handle is only a small number, and freed numbers are used again at once.** A script that kept a freed model's number 73 found the `WHEEL_RF` model of a game's kart there after the next event had loaded (observed). Set a handle to `0` when you free it, and never keep a handle of the game's own things over a session end.
- **Three things break at the end of a session although their handle stays:** what is attached to a game model, box group A, and a kart of the script's own. See [What goes stale](#what-goes-stale).
- **Going to the pit and back changes nothing** (observed). Nothing has to be made again there.

### When to do what

| Moment | How a script notices | What to do |
| ------ | -------------------- | ---------- |
| The hook starts | – | Load what lasts as long as the game: pictures, fonts, sound buffers, preloaded models, panels. Once is enough |
| An event or replay file has loaded | Plugin callback `RaceAddEntry`: it is sent once for each kart, after the track and the models of that kart are loaded. **`EventInit` is too early:** at the start of a test session (`0x87260`) it comes before the track. Without callbacks: the static space of world 1, `0x95D380`, is no longer `0` | Make what belongs to the track or a kart: boxes (371, 372), racing lines (360), attached models (83), own karts (479, 482) |
| Kart leaves the pit, or goes back | `RunInit`, `RunDeinit` | Nothing |
| Session ends | `EventDeinit`, then `RaceDeinit` | Free own karts (480, 528), racing lines (362) and models attached to a kart or the track (92). Forget every handle and pointer of the game |
| Replay file closes | `RaceDeinit` only (observed; there is no `EventInit` or `EventDeinit` for a replay) | The same |
| Instant replay opens or closes | No callback came (observed); the screen changes, see [ui.md](ui.md) | Nothing |
| Display mode changes | the context at `0x625420` is another one | Make raw OpenGL and OpenAL objects again; engine handles need nothing |
| The script is unloaded | – | Free everything |

`EventDeinit` and `RaceDeinit` are sent at the start of the session's end (`0x962f0`), before the first free, so the game's own handles still work inside them. `RaceDeinit` comes at both kinds of end, and `RaceEvent` at both kinds of beginning (observed), so these two are the pair to use. Which screens and calls lead to these ends is in [sessions.md](sessions.md) and [replays.md](replays.md).

## All resources

"Table" means no fixed limit: the table grows, only memory ends it. "Stays" means the handle still names the same object. All frees take the handle as a plain number, except 665 and 667.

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
| Viewport | 162 / 170 | 10, the game used 1 | stays (inferred) | stays (inferred) | Free with 170, which frees its lens effects too |
| Particle simulation, with its emitters | 376 / 377 | table | stays | stays, but is only stepped while a session runs | Free with 377 |
| Particle drawer | 191 / 195 | table | stays | stays | Free with 195 |
| Strip set (marks, trails) | 198 / 199 | **10**; the game used 4 to 6 | stays | stays | Free with 199. Take one at most |
| Shadow set, soft shadow set | 218 / 222, 223 / 226 | table | stays | stays | Free |
| Live reflection map, fixed one | 210 / 212, 214 / 215 | table | stays (210) | stays (210) | Free |
| Sound buffer | 666 / 667 | table; equal samples are stored once | stays | stays | `667(1, pointer to handle)`; it also stops the sources that play it |
| Sound source | 664 / 665 | table; what the sound card can play at once is less | stays, a loop plays on | stays, **a loop plays on in the menu** | `665(1, pointer to handle)`. Stop loops with 663 at `RaceDeinit` |
| WAV file in memory | 669 / 670 | table | stays | stays | Free with 670 |
| `.ssc` sound group | 675 / 676 | table | stays | stays | Free with 676 |
| Ogg or video | 681 / 686 | table | stays | stays | Free with 686 |
| Camera set | 394, 402 / 395 | 50 | stays | stays | Free with 395. Only pass a handle you got: 395 doesn't check the range |
| Camera file | 400, 401 / 403 | table | stays | stays | Free with 403 |
| Track cameras (392), `.env` file (679) | 399, 680 | one each | the game's own | freed by the game | Don't load your own over them |
| Racing line | 360 / 362 | 100, the game uses 2 | stays | **stays, but belongs to a track that is gone** | Free with 362 at `RaceDeinit` |
| Recorder | 896 / 901 | **10**, the game uses 1 | stays | stays | Free with 901 |
| Timing object | 888 / 889 | **10**, the game uses 2 (read) | not tried | not tried | Free with 889 |
| Panel | 260 or `0x268a80` / 261 | 20 open at once (read) | stays open | **stays open over the menu** | Close with 263 or free with 261. 260 returns `1` if the panel is already loaded |
| Menu definitions from an own file | `0x265ad0` / none | 50 menus, of which the game has 15 (read) | stay | stay | Load each file only once: only the game's shutdown (249) frees them |
| Simulated kart | 479 / 480 | table | stays and is simulated | **stays, without ground** | Free with 480 at `RaceDeinit` |
| Kart for looks | 524 / 528 | table | stays | stays | Free with 528 |
| Box group A | 371 / none | 50 boxes, one group per world | stays | **gone, with a stale pointer left** | Call 371 and 372 again after each load, never 372 alone |

The mode change column was observed for every line that says "stays" and isn't marked. More on each kind: [rendering.md](rendering.md), [model-files.md](model-files.md), [effects-and-weather.md](effects-and-weather.md), [game-sound.md](game-sound.md), [camera.md](camera.md), [ui.md](ui.md), [vehicle.md](vehicle.md), [physics-worlds.md](physics-worlds.md).

## What goes stale

**Models attached to a game model.** 92 on the parent (`0x2917c0`) sets the parent handle of its children, model `+276`, to `0` and leaves the children alive. A cone that was attached to the kart's `CHASSIS` was still there in the menu with parent `0` (observed). It is not put back on the next kart. Free it and make it again, or attach it anew.

**Box group A.** The boxes hang in the static space of the world, which engine call 311 (`0x1e50a0`) destroys with the track. World `+0x516C` (number of boxes) and `+0x5940` (their space) keep their old values (observed), so 372 would write to freed memory. In the next event nothing of the old boxes is hit by a ray, and 371 followed by 372 works again (observed): 371 never looks at the old group. For the same reason, a second 371 on the same track leaves the first boxes solid.

**A kart of the script's own.** 311 frees the track, not the vehicles. In the menu the kart kept its place and wasn't simulated. When the next event loaded, it was simulated again at its old coordinates; on the new track there was no ground, and about 20 s later it was at y = −961 (observed). 480 still freed it.

**Racing lines.** A line keeps a pointer to the track part of its world. After the track is gone, 361, 363 and 366 on it read a freed or another track (read, not tried). 362 still freed it in the next event (observed).

**A new kart must be placed before the next step.** 479 leaves the pointer from each wheel to its tyre data at `0`. 482 (`0x1db110`) sets it, and 488 too, but not 481. Without it the game crashed in the tyre step (`0x1d2fd0`) at once, also after 481 (observed). Send 479 and 482 in the same frame.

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

The rest are fixed arrays. When they are full, the call returns `1`. A failed call may leave its output alone or write `0`, and `0` is a real handle for some, so check the return value.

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
| `0x962f0` | The session ends for the client: game event 44, also called by event 39 (`0x84230`), see [game-events.md](game-events.md) | Sends 926 and 935 (`EventDeinit`, `RaceDeinit`) first. Then for each kart slot its sounds, vehicle (480, 532), camera set, label, second vehicle (528) and models (`0x737f0`); the preview kart, the label set (209), the track cameras (399), the particle simulations (`0x746c0`), the track (`0x19700`), and 311 for worlds 3 and 1. Clears all 50 slots |
| `0xb1b90` | The event ends on the server (event 14) | The particle simulations and 311 for the server's world |
| `0xf0dd0` | A replay file closes or can't be used (from `0xfe110`, `0xef5a0`) | 935, then the same kinds of things as the session's end, and 311 for world 1 |
| `0x19700` | From both ends | Marshals and the track's model, its two racing lines (362), light, glows, sky, `.env` file |
| `0x1249e0` | Kart leaves the track screen | The view, viewport, pictures and panels that `0x1243d0` made for it |
| `0x11f300`, `0x1aaeb0` | The game closes | The menus (249) and the engine |

An instant replay (screen `replay` with argument 0, 3 or 5) only makes and frees its own pictures, views and panels. It keeps the session.

## Change of the display mode

Engine call 61 (`0x1ab070`) stores the mode and sets `0x3EF4C4`. After the next frame `0x1aaf60` closes the OpenGL context and the OpenAL device, opens both again, and fills everything from copies in memory: models, textures, pictures, fonts, shadow and reflection maps, particle drawers, strip sets, lens effects and sound buffers. Looping sources play on, one-shots are stopped.

So handles stay valid. **What a script made with OpenGL or OpenAL directly is lost**, and the old numbers may name new objects. Compare the context at `0x625420` and the sound device at `0x625808` with the last ones before each use.

## Runtime check (2026-12-22, `release14`)

Method: test track, test session with `c_kf1`, driven by the probe. In the pit, 25 objects with a handle table were made (some kinds more than once, such as six models), and one in each fixed array except viewports and timing objects, plus a box, a child on the chassis, a silent looping source and an own panel. After each step every handle was looked up. The same pointer means the object stayed; `0` or another pointer would mean it was freed.

| Step | Result |
| ---- | ------ |
| Onto the track, back to the pit | All pointers, slots and the panel unchanged. A ray still hit the box |
| Mode change with 61 from 1280 × 720 to 1024 × 576 | Context and sound device new, all 25 pointers the same, the source still playing |
| Instant replay opened and closed | Unchanged |
| Session left to the main menu | All 25 the same. The game's models went from 71 to 25, its simulated karts from 2 to 0. The child's parent went from 3 to `0`. The static space `0x95D380` became `0`; box count 1 and the pointer at `0x95F9E0` stayed. The panel stayed open |
| Script's model 73 freed, replay file opened and closed | The other 24 the same. The ray went through the box's place |
| New local event on `essay` | The other 24 the same. Number 73 was now `WHEEL_RF`. The ray went through the box's place until 371 and 372 were called again. The old kart had fallen |
| Fixed arrays filled up | Successes until `1` came back, with those already in use: lights 98 + 2, views 10 + 2, viewports 9 + 1, strip sets 3 + 7, recorders 8 + 2, racing lines 97 + 3, camera sets 48 + 2 |
| Same picture and font loaded again, then freed once | Same handle; count 1, 2, 1 |
| Second game: all made, then all freed | All 33 frees returned `0`, and every table and array was back at its count from before |
| Second game: all made again, session left with `leave` | The game closed with exit code 0 and no crash report |

The first event's strip sets were 4 by the game; on `essay` it used 6, which left 4 for scripts.

Not covered: multiplayer, where a session can end and restart without the menu; a viewport or timing object kept over a session end; fixed reflection maps (214); emitters inside a simulation; whether the pictures look right after a mode change (only handles and contexts were compared); more than 20 open panels or 50 menus.

## Unknowns

- What the player sees and hears: whether a script's models and labels are drawn in the menu and in a replay, and whether a loop sounds the same after a mode change.
- Whether the game restarts a session on the server's order (next session of an event, `RaceSession`) without `0x962f0`. The frees suggest that only the end of the event counts (inferred).
- What 361, 363 and 366 do with a racing line whose track is gone.
- How many sources OpenAL plays at once on a given sound card.
