# Rendering

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (Hex-Rays export and disassembly), and runtime checks where marked. Statements without a mark were read in the code. "Inferred" means the code suggests it, but nothing proves it.

How the game draws a frame, and where a script can draw into it. Terms and call conventions as in [engine-calls.md](engine-calls.md) and [hook-points.md](hook-points.md). Engine calls are written `id (arguments)`: `i` is an integer, `f` a `float` passed as a `double`, `p` a pointer; `out` is a pointer that receives a handle.

## What a script can do

| Goal | How | Checked |
| ---- | --- | ------- |
| Draw own 3D over the world, hidden by it where it should be | In the engine dispatcher forwarder, let call 66 through, then load the camera's matrices, turn the depth test on and draw with OpenGL. Not with HDR: the depth buffer is empty then. See [After call 66](#after-call-66) | Observed with a clear visor |
| Draw 2D under the game's HUD | The same place | 2D after 66 observed |
| Draw 2D over what the HUD draws, under the widgets of all panels | The plugin callback `Draw` | Read |
| Draw 2D over a panel's widgets | Event 19 of an own panel, see [ui.md](ui.md#events) | Observed |
| Draw 2D over everything | Before `SwapBuffers`, see [hook-points.md](hook-points.md#overlay-before-the-swap) | Observed |
| Put a box or ball in the world | Calls 89 and 86, then 91 or 90 to place it, 92 to remove it | Observed |
| Put text in the world | Calls 204, 205, 206 | Observed |
| Draw lines, pictures and textured triangles in the world, hidden where they should be | Strip sets, calls 198–203, see [world-drawing.md](world-drawing.md#strips-198203) | Observed |
| Load a model into the world | Call 81, then 91 or 90 | Observed |
| Change fog, ambient light, the sun's colour and direction | Calls 72, 71, 181, 180. The sun is light 0 | Observed |
| Read the camera | View and viewport structs, see [Camera](#camera) | Observed |
| Switch shaders, shadows or reflections off while running | Write the [options](#render-options) | Shaders observed |
| Change or remove the FPS cap while running | Write `0x622488` and `0x621A38`, see [Frame timing](#frame-timing) | Observed |
| Replace a shader with a file | Not possible: the GLSL is inside the executable. See [Shaders](#shaders) | Read |

Drawing calls made **before** call 66, such as in the forwarder at call 868, do not show on track: the world is painted over them (observed). Objects, world text, fog and lights stay set, and the next call 66 draws them.

## Frame order

The frame function `0x1aac80`, outside a dedicated server. Which point suits which task, and what each screen sends, is in [frame-order.md](frame-order.md).

| Step | Function | What |
| ---- | -------- | ---- |
| 1 | `0x2f90a0`, `0x2fb2b0`, `0x1e8a30` | Input, network, physics world 3 |
| 2 | `0x1a95f0` → `0x26b440` | Begin frame: in VR it gets the head poses and binds the eye target; then clears colour and depth. The clear colour is at `0x977170` |
| 3 | `0x262100`, `0x26ba60` | UI update |
| 4 | `0x197cb0` | **Game event 1**: the game module's frame (`0x11eed0`), with the frame function of the open [screen](game-events.md#screens). Of the 3D scenes, only the replay's is drawn in here. If it returns non-zero, steps 5–11 are skipped |
| 5 | `0x2ebe10` | Sound update (no drawing) |
| 6 | `0x16ebc0` | Video decoding (no drawing) |
| 7 | `0x2624b0` | UI drawing: first event 5 to every visible panel, then the widgets of all panels. **On track, the 3D world, the HUD and the plugin callback `Draw` are drawn in event 5 of the HUD panel**, so all widgets lie over them |
| 8 | `0x1a9830`, `0x1a9f20` | FPS, version and render statistics (`0x1a9830`); network statistics (`0x1a9f20`) |
| 9 | `0x1a7610` | Screenshot, if `0x621A48` is set |
| 10 | `0x1ab100` | Buffer swap; in VR it also hands over the eye images |
| 11 | `0x1aaf60` | Applies a waiting change of the display mode |

On track, the engine calls of a frame come in this order. The first two are made in game event 1, the others in the callback of the HUD panel (`0x121100` for `testing_hud`, `0x125380` for `idd_multi_hud` in multiplayer), which the engine calls in step 7:

| Order | Call | What |
| ----- | ---- | ---- |
| 1 | 868 | Before any screen function |
| 2 | 20, 21 | Show or hide the FPS and the game version |
| 3 | 164 | Viewport size, near and far distance |
| 4 | 177, 176 | Camera matrix, field of view |
| 5 | 174 or 175, 90 and others | Dirt and rain on the visor; kart, driver and object positions |
| 6 | **66** | **Draws the world** |
| 7 | 235, 187, 241 | HUD |
| 8 | 946, 947 | Plugin callbacks `RaceTrackPosition`, `RaceVehicleData` |
| 9 | 948 | Plugin callback `Draw`. In this callback, only debug text can follow |

The frame functions of the two track screens, `0x123cd0` and `0x12c060`, run in game event 1 and draw no world.

Where call 66 comes from, by screen. Screens without a 3D scene don't send it.

| Screen | Function | Runs in |
| ------ | -------- | ------- |
| `mtrack`, `mtrackm` (on track) | `0x121100`, `0x125380` | Step 7, event 5 of the HUD panel |
| `pit` | `0xb8840` | Step 7, event 5 of the panel `idd_home` |
| `home` | `0x115c60`, from the panel callback `0x118b50` | Step 7, event 19 of a widget: among the widgets, not before them |
| `replay` | `0xf7390`, its frame function | **Step 4**: 177, 176, 66, 946, 947, 948, then 20 and 21; so before all of the UI drawing (observed, see [frame-order.md](frame-order.md#what-each-screen-does)) |

### Runtime check (2026-12-22, `release14`)

Method: the probe on the test track, one kart, 1280 × 720 in a window. `counts` for the numbers per frame, `trace` for the order, `shot` for pictures. Expected, if the table above is true: 66, 164, 176, 177 and 948 each come once per 868, in the order given.

Observed:

- On track, in 354 frames: 354 each of 868, 164, 177, 176, 66, 946, 947 and 948. A second run gave the same, 358 times in 358 frames, and also for 20, 21, 174 and 175.
- In the pit, in 348 frames: 348 each of 868, 177 and 66; no 946, 947 or 948.
- The order in the log was 20, 164, 177, 176, 90, 66, 946, 947, 948.
- A full-width rectangle drawn with call 243 at call 868 was not in the picture: the world covered it.

Not covered: 187, 235 and 241 (the HUD was not on screen, so they were not sent), VR. The replay and more screens were checked later, see [frame-order.md](frame-order.md#runtime-check). The place of 174 and 175 in the order is read, not traced.

## After call 66

At the end of call 66 (`0x2b4f40`) the engine turns lighting off, sets the shader program to 0 and sets the viewport to the full target.

What else it leaves behind depends on the pass that ran last. Observed directly after call 66, with one viewport:

| State | Clear visor | Dirt on the visor | Rain on the visor | HDR on |
| ----- | ----------- | ----------------- | ----------------- | ------ |
| Projection and modelview matrix | the camera's | **identity** | **identity** | **identity** |
| Depth test | on | on | **off** | **off** |
| Depth writing | off | off | off | off |
| Blending | on | on | on | off |
| Depth buffer | the scene's | the scene's | the scene's | **empty** (1.0 everywhere) |

The replay and the pit leave the same state as the track (observed).

**With several viewports, the matrices and the depth buffer are those of the viewport drawn last.** In the others the depth buffer is empty (observed), so nothing drawn there with OpenGL is hidden. See [world-drawing.md](world-drawing.md#several-viewports).

With a clear visor and with HDR, the shader program and the framebuffer were 0 and lighting was off. Face culling and fog (with the track's density) were on and the alpha test was off with a clear visor. The active texture unit was 7 (`GL_TEXTURE7`) with a clear visor and 0 with dirt or rain.

The visor gets dirty by driving: the game sends call 174 with a growing opacity every frame in the cockpit view, and the effect is drawn from 1/255 on. So a script that relies on the leftover matrices works at the start of a run and breaks later (inferred: the dirt was forced in the check, not driven up).

Rules for drawing here:

1. **Load your own matrices**, from the view and the viewport. [Camera](#camera) has the formulas. This works over a dirty visor too (observed).
2. **Turn the depth test on.** Select texture unit 0 and switch its texture off, or bind your own: a texture of the scene is still enabled there.
3. **Fog is still on**, so it colours what you draw with distance, like the world (observed). Disable `GL_FOG` if you don't want that.
4. **Put the OpenGL state back, or go through the state cache.** The engine remembers the state it set and skips calls it thinks are not needed.
5. With HDR on, use objects, strips and world text instead: the scene's depth stays in another framebuffer.

The steps in full are in [world-drawing.md](world-drawing.md#opengl-after-call-66).

### Runtime check (2026-12-22, `release14`)

Method: the probe sent call 66 itself, then read the state with `glGetIntegerv`, `glGetFloatv` and `glReadPixels`, in a 1280 × 720 window. Dirt was forced with `174 0 0 0.5 0 0 0 0`; for rain the game was started with rain and a wet track; for HDR, `0x9770DC` was set to 1 and the mode set again with call 61.

Observed:

- The states in the table. In the rain, switching both lens effects off (`175 0 0`, `175 0 1`) and sending 66 again gave the camera's matrices and the depth test back, so the lens effects are the cause.
- In the pit, the matrices were the camera's as well (field of view 60).
- With a clear visor, a triangle drawn with `glBegin` in world coordinates 8 m ahead of the camera showed: its pixel changed from (88, 92, 107) to (162, 0, 220). It was drawn in (255, 0, 255); the tint comes from the texture still enabled (inferred).
- The same below the ground did not show at the pixel read inside it, so the depth test works.
- A rectangle drawn after that with call 243 had exactly its own colour.

Not covered: VR, checked [later](#runtime-check-of-vr-2026-12-22-release14). Several viewports, the replay, fog and own matrices over a dirty visor were checked later, see [world-drawing.md](world-drawing.md#runtime-checks).

### State cache

A pointer to it is at `0x976BD0`; it belongs to the current render target and changes with it. The setters do nothing if the cached value is already the wanted one.

| Offset | Type | State | Setter |
| ------ | ---- | ----- | ------ |
| +0 | 4 × `float` | Clear colour | `0x2739c0` |
| +16 | `int` | Lighting on | `0x26caa0 (on)` |
| +20 | `int` | Fog on | `0x26cb00 (on)` |
| +24 | 3 × `float` | Fog colour | `0x26cb60 (float*)` |
| +36 | `int` | Depth test **off** | `0x26ca40 (off)` |
| +40 | `int` | Depth writing **off** | `0x26c9e0 (off)` |
| +44 | `int` | Blending on (source alpha, one minus source alpha) | `0x26c8f0 (on)` |
| +48 | `int` | Alpha test on (`GL_GEQUAL`) | `0x26c960 (on, float reference)` |
| +80 + 28·n | `int` | 2D texture on for unit n (0–7) | `0x26c690 (on)`: unit 0; turns the others off |
| +84 + 28·n | `int` | Cube map on for unit n | |
| +88 + 28·n | `int` | 2D texture bound to unit n | `0x26c890 (texture)`: unit 0 |
| +312 | `int` | Shader program | `0x26cbb0 (program)`; `0x26cc00` sets a material's program and textures |

## Camera

Coordinates are in metres, with y up and a left-handed system: camera z points forward. Matrices are row-major 4 × 4 `float`, with the position in elements 3, 7 and 11. OpenGL needs them transposed.

**Viewports**: 10 × 1872 bytes at `0x970CC0`. The handle from call 162 is the index, from 0; the game keeps its own at `0x572308`.

| Offset | Type | Meaning |
| ------ | ---- | ------- |
| +0 | `int` | In use |
| +4 | `int` | Index + 1. Calls 94 and 95 take this number |
| +20, +24 | `float` | Width and height as a part of the target (1 = all) |
| +28, +32 | `float` | Left and right edge, 0–1 |
| +36, +40 | `float` | 1 − bottom edge, 1 − top edge |
| +48 | pointer | Its view |
| +104 | `float` | Near distance as set by call 164 |
| +112 | `float` | Far distance |
| +188 | `int` | Mirrored picture (call 166), see [effects-and-weather.md](effects-and-weather.md) |
| +196, +200 | `int`, `float` | Orthographic flag and size |
| +400, +404, +408 | `int` | Off switches: ground reflection, 3D grass, marbles; set by call 168. In mirrors they come from `0x9770E0`–`0x9770E8` |
| +416 | 2 × 728 bytes | Lens effect slots |

**Views** (cameras): 12 × 228 bytes at `0x96E980`. Their handles (call 178) count from 1. Call 163 `(i viewport, i view)` connects the two.

| Offset | Type | Meaning |
| ------ | ---- | ------- |
| +0 | `int` | In use |
| +4 | `float` | Field of view in degrees |
| +0x20 | matrix | Meant for world → camera, but call 66 fills it only in its own copy: here it stays the identity (observed) |
| +0x60 | matrix | **Camera → world**. Its columns are right, up and forward; elements 3, 7, 11 are the camera's position |

The frustum (`0x2ab8a0`, normal viewports):

- `aspect` = (width part ÷ height part) × target width ÷ target height
- `t` = tan(field of view ÷ 2); if `aspect` > 1.3333, `t` = `t` × `aspect` ÷ 1.3333
- half width at distance 1 = `t`; half height = `t` ÷ `aspect`
- near distance used = near × tan(10°) ÷ `t`; far as set

The projection matrix (column-major, as OpenGL takes it) is then: [0] = 1/`t`, [5] = `aspect`/`t`, [10] = (far + near)/(far − near), [11] = 1, [14] = −2·far·near/(far − near), the rest 0.

**World to screen**: take the point relative to the camera's position; x, y, z in the camera are its dot products with right, up and forward. With z > 0, x₂ = x / (z·`t`) and y₂ = y·`aspect` / (z·`t`) lie between −1 and 1 on screen.

The current target's size is behind two pointers: `[[0x976D60]]+24` width, +28 height (`int`), +32 aspect (`float`).

### Runtime check (2026-12-22, `release14`)

Method: the cockpit camera on the test track. The viewport and view were read with `peek`, the matrices with `glGetFloatv` after a call 66 of the probe's own, and compared with the formulas.

Observed:

- The first viewport (handle 0) had near 0.1, far 1000, all of the target. The view had field of view 65 and the camera at (−95.63, 0.76, −30.00), with the kart at (−95.58, 0.04, −30.00).
- With `t` = tan(32.5°) × 1.7778 ÷ 1.3333 = 0.8494, the formulas give [0] = 1.177, [5] = 2.093 and a near distance of 0.0208. The matrix held 1.177, 2.093 and −0.0415 in [14], which is a near distance of 0.0208.
- The modelview matrix was the inverse of the camera matrix.
- The target read 1280, 720, 1.7778. In a window **started** minimised the size is 0 and the aspect is not a number. The game reads the window's size only when it makes the window (`0x66B9C8`, `0x66BE70`), so minimising it later keeps 1280 × 720 there, see [frame-order.md](frame-order.md#minimised-and-in-the-background).

Not covered: orthographic viewports, VR, mirrors. Other window shapes, fields of view and a second viewport fitted the formulas in a later check, see [world-drawing.md](world-drawing.md#runtime-checks).

## The world pass (call 66)

`66 (i time in ms)` → `0x2b4f40`. It draws all viewports, in this order:

1. Update the track's script objects, collect viewports, mirrors (at most 10) and the cameras of video screens on the track (at most 10).
2. Choose levels of detail, run animations, place attached objects (`0x299dc0`).
3. Find the visible terrain (`0x2c3ed0`).
4. Draw the reflection cube maps that need it: 6 faces of 90°, near 0.1, far 100 (`0x2b41b0`).
5. Prepare the shadow groups (`0x280730`).
6. Draw the pictures for video screens (`0x2b3910`).
7. If HDR is on, bind its target (`0x27d000`).
8. For each viewport: mirror pictures (`0x2b34b0`), the scene (`0x2b1ad0`), lens effects (`0x2b48a0`).
9. If HDR is on, finish it (`0x27d100`).
10. With several monitors (`core.ini` `[display] setup`), draw the scene again for each extra picture and read it back.
11. In VR, bind the UI's own target. Restore the state named in [After call 66](#after-call-66).

The scene (`0x2b1ad0`), for the main picture as for mirrors, screens and cube maps, which leave parts out by flags:

| Step | Function | What |
| ---- | -------- | ---- |
| 1 | `0x281550` | Shadow maps: each shadow caster is drawn white, seen from the sun, into its own texture |
| 2 | `0x2ad7c0`, `0x2ad5d0`, `0x2ad6b0` | Screen-space shadow picture: baked track shadows and the shadow maps are collected in one texture that the shaders read as `shadowMap` |
| 3 | `0x2b1310` on a mirrored camera | Ground reflection, only on a wet track (call 217) |
| 4 | `0x2b1310` | Sky, then background; both move with the camera. Then the depth buffer is cleared |
| 5 | `0x2c3410` | Terrain |
| 6 | `0x2b0ad0` | Opaque objects, sorted by state |
| 7 | `0x2b08c0` | Things on the ground: skid marks, marbles, 3D grass |
| 8 | `0x2b0ad0` | Transparent objects |
| 9 | `0x2a0ad0`, `0x2a0690`, `0x2a2d80` | World text; lamp glows, put into the particles; particles (calls 191–195, see [effects-and-weather.md](effects-and-weather.md#particles)) |

Calling 66 a second time in a frame works (observed), and the game does so itself for high-resolution screenshots (call 30, `0x1a7860`). It costs a full scene.

## Lighting, fog and sky

| Call | Function | Effect |
| ---- | -------- | ------ |
| 69 `(p sky, f, f, p background, f, f, f, p colour)` | `0x26b500` | Sky and background models with rotation in degrees, height and (background) size. The colour is 3 `float`; it fills the reflection's sky. **Returns 1 and does nothing while a sky is set** (`0x977140`): send 70 first |
| 70 `()` | `0x26b620` | Remove the sky and the background. The clear colour at `0x977170` then shows in their place (observed) |
| 71 `(f r, f g, f b)` | `0x26b680` | Ambient light, kept at `0x977160` |
| 72 `(f density, f r, f g, f b)` | `0x26b6e0` | Fog, kept at `0x977090` (density) and `0x977130` (colour, limited to 0–1). `GL_EXP`; density 0 is no fog. The sky gets no fog |
| 180 `(i light, f x, f y, f z)` | | Direction **towards** the light |
| 181 `(i light, f r, f g, f b)` | | Its colour |
| 182 `(out, i type)` / 183 `(i light)` | | Create / free a light: 0 directional, 1 point, 2 spot. Handles count from 0 |
| 73 `()` | `0x26b760` | Work out the light on the track's static objects again: walls, fences, boards, trees beside the track. Ground, karts and background follow a change without it. Takes 15–21 ms on `essay` (observed) |
| 184 `(out, p .lgh, p glow.cfg)` / 185 | | Load / free a track's lamps, see [Lamps at night](effects-and-weather.md#lamps-at-night) |

Lights are 100 × 60 bytes at `0x96F540`: +0 in use, +4 type, +8 position, +20 1 ÷ `attenuationfactor` of the lamp's file, +24 direction, +36 colour, +48 and +52 cosines of the cone, +56 falloff. **The sun is light 0**; the game keeps its handle at `0x8F15A8`. The shadow maps are drawn from its direction, too.

The sky is drawn unlit: 71, 72 and 181 do not change it (observed). How to tint it, fade one sky into another or change the time of day is in [live-conditions.md](live-conditions.md).

In each frame the scene (`0x2b1ad0`) places only two models around the camera: the sky, whose handle is at `0x977144`, and the background, at `0x977148`. The sky doesn't reach below the horizon, so a high camera shows black beyond the edge of the terrain (observed, see [script-camera-and-panels.md](script-camera-and-panels.md#free-camera)).

### Where the values come from (`.amb`)

`0x176b0` reads `tracks\…\<track>.amb` when a track is loaded; `0x1a1b0` reads it again when the weather changes, without `sun_position`.

| Key | Goes to |
| --- | ------- |
| `sun_position/x`, `/y`, `/z` | 180 |
| `background`, `background_rot`, `background_height`, `background_size` | 69 |
| `<weather>/ambient/red`, `/green`, `/blue` | 71 |
| `<weather>/sun_color/red`, `/green`, `/blue` | 181 |
| `<weather>/fog/density`, `/red`, `/green`, `/blue` | 72 |
| `<weather>/sky`, `sky_rot`, `sky_height` | 69 |
| `<weather>/sky2`, `sky2_rot`, `sky2_height`, the same with 3 | 69: a random number picks one of the skies there are (inferred) |
| `<weather>/sky_color/red`, `/green`, `/blue` | 69 |

`<weather>` is `clear`, `cloudy` or `rainy`. A sky name that starts with `*` is taken from `misc\skies\`, which holds `clearsky`, `cloudysky` and `rainysky` `.edf`, each also with a `2`.

### Runtime check (2026-12-22, `release14`)

Method: change values on the test track, take a picture each time. Expected, if the table is true: the picture changes at once; if false, not at all.

Observed:

- `72 0.02 0 0 1` coloured the ground and walls blue with distance. The sky stayed clear.
- `72 0 1 1 1` removed it again.
- `71 0.1 0.1 0.6` made the kart, a box and a ball dark. The test track's ground did not get darker.
- Light 0 was in use and directional, with direction (0.447, 0.716, −0.537) and colour (0.5, 0.5, 0.5); light 1 was not in use. Ambient was (0.6, 0.6, 0.6).
- `181 0 1 0 0` turned the light on the steering wheel and the driver red and the yellow arrows on the track orange. The grey ground stayed as it was.
- `180 0 −0.447 0.716 0.537` lit the side of a ball that had been in the shade. That side faces the new direction, so the direction points towards the light.
- With the track's sky set, call 69 returned 1 and changed nothing. After 70, which returned 0, 69 with `misc\skies\rainysky.edf` and no background returned 0 and set the sky.
- Use call 72, not `poke`: setting the "fog on" flag `0x977094` to 0 by hand left fog on for everything, the sky too, because of the state cache.

Not covered: 182–185. Pictures of a changed sky and the effect of 73 come from a later check, see [live-conditions.md](live-conditions.md#runtime-check-2026-12-22-release14).

## Objects in the world

Objects are found by handle in the pool at `0x975990`, 6416 bytes each. Only some fields: +268 kind (1 = track), +272 flags (0x80 transparent, 0x100 hidden), +284 matrix, +616 alpha.

| Call | Effect |
| ---- | ------ |
| 81 `(out, p file, p paint, i)` | Load a model as an object. Paint may be 0. Returns 1 and handle 0 if the file is missing |
| 83 `(out, p file, p paint, i parent, p node, i)` | The same, attached to a node of another object |
| 85 `(out)` | Empty object |
| 86 `(out, f radius, i segments, i colour)` | Ball |
| 87 `(out, f radius, f height, i segments, i colour, p matrix)` | Cylinder |
| 89 `(out, f x, f y, f z, i colour, p matrix)` | Box with these side lengths. The matrix is the box's pose **inside** the object and adds to the pose from 90 or 91: pass an identity matrix and place the object afterwards (observed). **It must not be null** |
| 90 `(i object, p matrix)` | Place it with a matrix |
| 91 `(i object, f x, f y, f z)` | Place it by position |
| 92 `(i object)` | Remove it |
| 93 `(i object, i hide)` | Hide or show |
| 94 / 95 `(i object, i viewport)` | Hide it in this viewport / show it only there. The number is the viewport's handle **+ 1**; 0 is none. Observed with a second viewport |
| 96 `(i object, f alpha)` | Transparency, 0–1 |
| 99 `(out, i object, p name)` | Find a texture by name; counts from 1 |
| 112 `(i object, i texture, i frame)` | Choose a frame of an animated texture |
| 114 `(i object, i texture, f, f)` | Move the texture |
| 120 `(out, i object, p name)` | Find a node by name; counts from 1 |
| 121 `(i object, i node, i hide)` | Hide or show a node |
| 122 `(i object, i node, f x, f y, f z)` | Turn a node about its own axes, in degrees |
| 123 `(i object, i node, f x, f y, f z)` | Move a node away from its place, in its parent's space |
| 124 `(i object, i node, p out)` | A node's matrix in the world |
| 129 `(i object, p .anm)`, 131 `(i object, i animation, i mode)`, 132, 133 `(i object, i animation, f 0–1)` | Load, play (mode 1–5), stop, set an animation |
| 153, 154, 156, 157, 155 | Shared models: load, make instances, free |
| 158 `(i object, p paints)` | Paint again; several names are separated by `\|` |

All calls from 81 to 161 are in [model-files.md](model-files.md#engine-calls-81161), which calls an object a model and a node an object.

Colours for 86, 87 and 89 are `0xRRGGBB`. Every other colour below is `0xAABBGGRR`.

### Text in the world

The game uses this for the names above the karts (`misc\helpers\name3d.fnt`, set handle at `0x8F6898`).

| Call | Effect |
| ---- | ------ |
| 204 `(out, p font, f near, f fade in, f far, f fade out)` | Create a set of labels that share a font and distances. Far 0 is no limit |
| 205 `(i set, out)` | Add a label |
| 206 `(i set, i label, p position, f height, p text, i colour, i background)` | Set the label: 3 `float` in the world, height in metres, at most 99 characters. A background with alpha 0 is not drawn; a text colour with alpha 0 hides the label |
| 207 `(i set, i label)` | Remove the label |
| 208 `(i set, i show)` | Show (1) or hide (0) the set |
| 209 `(i set)` | Free the set |

Labels turn to the camera. They are drawn without a depth test, so they show **through** walls and karts. The text is copied without a length check into 100 bytes.

The distances of call 204 are **not metres**. They scale with the label's height and the zoom (`0x2a0ad0`):

distance in metres = value × height × tan(30°) ÷ tan(field of view ÷ 2)

A label is hidden nearer than `near` and fades in over the next `fade in`; it fades out over the last `fade out` before `far`. The game passes 0, 0, 200, 50 with a height of 0.3 m, so a name above a kart ends at about 54 m with a field of view of 65.

### Lines

Strip sets (calls 198–203) draw flat ribbons, textured quads and triangles in the world, with depth: karts and walls hide them (observed). A line is a thin ribbon turned to the camera. The calls and recipes are in [world-drawing.md](world-drawing.md#strips-198203).

Lines with a width in pixels need OpenGL after call 66. The engine's own code for such 3D lines, a list of boxes at `0x9759A0`, is never filled. Calls 244 and 245 draw 2D lines.

### Runtime check (2026-12-22, `release14`)

Method: from the probe, on the test track with the kart standing: create, place, take a picture. Expected, if the tables are true: the things show at their places.

Observed:

- `86 out 0.5 16 0x00FF00` made a green ball, `89 out 1 1 1 0xFF8000 <identity matrix>` an orange box of 1 m. Both were lit by the sun. Call 91 put them 8 m ahead, to the left and right.
- `96 ball 0.4` made the ball see-through. `92 box` removed the box.
- 204, 205 and 206 showed a red `HELLO` (`0xFF0000FF`) on a half-dark plate (`0x80000000`) at the given point.
- With 0 as the matrix of call 89, the game stopped answering and closed.
- `81 out misc\objs\cone.edf 0 0` returned 0 and a handle; after call 91 the cone stood on the track. A missing file returned 1 and handle 0. Call 83 with an unknown node name returned 1.
- With far 20 and height 0.5, the formula gives a limit of 9.1 m. A label 8.6 m away showed, one 9.6 m away did not.
- A label 0.6 m below the ground showed through it.

Turning and moving nodes (122, 123), attaching (83), animations (129–133) and texture frames (112) were tried in another check and work, see [model-files.md](model-files.md#runtime-check).

Calls 94 and 95, strips and boxes with an identity matrix were checked in [world-drawing.md](world-drawing.md#runtime-checks).

## 2D drawing

All of these draw at once, into the current target, and load identity matrices. They go through the state cache and turn the depth test back on, but they leave the identity matrices behind.

| Call | Effect |
| ---- | ------ |
| 186 `(out, p .fnt)` / 188 `(i font)` | Load / free a font. `misc\misc.fnt` is the game's |
| 187 `(i font, f x, f y, f height, i colour, p text, i align)` | Text. Align 0 left, 1 centre, 2 right |
| 190 `(p float, i font, f height, p text)` | The text's width, in the same unit as `x` |
| 233 `(out, p file)` / 238 | Load / free a picture |
| 235 `(i picture, f left, f top, f right, f bottom)` | Draw it |
| 237 `(i picture, f position)` | Which frame of an animated `.frm` picture to draw, 0–1. No effect on other pictures; see [ui.md](ui.md#pictures) |
| 239, 240 | Free quads, without and with a picture: 4 points of 12 bytes |
| 241 `(f left, f top, f right, f bottom, i colour)` | Filled rectangle |
| 242, the same | Outline of a rectangle |
| 243, the same | As 241, in parts of the whole window |
| 244, 245 `(f x1, f y1, f x2, f y2, i colour)` | Line between two points; 245 in parts of the whole window |

The remaining calls are in [ui.md](ui.md#drawing), where all but 188, 234 and 238 were tried in the game.

Coordinates are 0–1 with (0, 0) at the top left. Except for 189, 243 and 245 they are **not** parts of the window, but of a rectangle with the UI's aspect (`0x9770F0`), in the middle of the window. If the window has another aspect, values below 0 and above 1 reach the edges. `0x26bbd0 (float* left, float* top, float* right, float* bottom)` gives that rectangle in parts of the window.

Two aspects are easy to mix up:

| Address | Aspect | Set by |
| ------- | ------ | ------ |
| `0x9770F0` | The UI's | Call 248, from the `ratio` line of `ui\ui.ui`: 16:9 (1.7778 observed) |
| `0x976C08` | The screen's | Call 62 `(i ratio)`, from `display_ratio`. In a window always width ÷ height. In fullscreen 0 is width ÷ height, 1 is 4:3, 2 is 16:9, 3 is 5:3, 4 is 16:10, 5 is 5:4 |

## Render options

Call 67 `(p options)` copies the options to `0x9770A0`. The renderer reads most of them every frame, so writing them there works at once. Exceptions: textures need loading again (inferred), and HDR needs the graphics made anew.

| Address | Setting in the profile, `[gfx]` | Meaning |
| ------- | ------- | ------- |
| `0x9770A0` | none: `texture_quality` in `global.ini`, `[core]` | 4 by default |
| `0x9770A4` | `texturesize` | |
| `0x9770A8` | `texturefilter` | |
| `0x9770AC` | `anisotropic` | As `float`: 2 to the power of the setting |
| `0x9770B0` | `detail_bias` | `float` |
| `0x9770B4` | none | `float`, detail bias of the terrain |
| `0x9770B8` | none | Mirrors keep their last picture (observed) |
| `0x9770BC` | `screens_disable` | No pictures on track screens |
| `0x9770C0` | `reflection_disable` | No reflections from cube maps |
| `0x9770C4` | `shaders_disable` | Fixed-function drawing; no reflection cube maps either |
| `0x9770C8` | `map_shadow_disable` | No baked track shadows, **and no shadow maps** |
| `0x9770CC` | `shadow_disable` | No shadow maps |
| `0x9770D0` | none | No ground reflection on a wet track (observed) |
| `0x9770D4` | `3d_grass`, inverted | No 3D grass (observed) |
| `0x9770D8` | `marbles_disable` | No marbles |
| `0x9770DC` | `hdr_enable` | HDR and bloom. Takes effect with the next call 61 |
| `0x9770E0`, `0x9770E4`, `0x9770E8` | none | In mirrors: no ground reflection, no 3D grass, no marbles |

Options without a setting are 0 in the game. `hdr_enable`, `marbles_disable`, `map_shadow_disable` and `screens_disable` are only read, so they have no menu entry and must be set by hand in the profile (inferred).

`[gfx]` also holds the size, colour depth, `fullscreen`, `refresh`, `vsync`, `multisample`, `display_ratio` and `drawdistance` (the far distance of call 164, `0x66DE20`).

Observed: writing 1 to `0x9770C4` on track removed the chrome and reflections from the kart in the next picture, and 0 brought them back. With `0x9770DC` = 1, HDR came on after call 61 set the mode again.

`core.ini` holds switches for old drivers in `[hacks]`: `nofbo`, `novbo`, `nopbo`, `nopbuffer`, `norendertotexture`, `force32ib`, `interleavedvb`, `interleavedvbpadding`, `mapvb`, `colormipmaps`.

## Shaders

- All GLSL is stored as strings in the executable, from `0x3efad0` on; the last one starts at `0x4058c0`. Most begin with `#version 110`. `0x26ef70 (program*, vertex, fragment)` compiles and links them with the ARB shader functions. It takes the text itself, no file name, so **no file can replace a shader**. A script could detour `0x26ef70` or the OpenGL function pointers.
- Shaders are compiled when the graphics start (call 61 in game event 0), **before** the plugins are loaded (call 924, both in `0x11d400`). So a plugin's `Startup` is too late for the first compile. They are compiled again after a change of the display mode (`0x1aaf60` rebuilds all OpenGL objects).
- Failed compiles are not reported: the log text is fetched and dropped.
- There is one program for each combination of features. `0x2ada70` picks it for each part of an object: paint mask, bump map, specular map, reflection map or cube map, shadow, wet ground. Without a fitting one, or with `shaders_disable`, it uses fixed-function OpenGL.
- Common uniforms: `tex`, `basetex`, `mask`, `bumpMap`, `specMap`, `glossMap`, `cubeMap`, `reflectionMap`, `shadowMap`, `WetMap`, `Wet`, `WetFactor`, `LightPosition`, `TexCoordProj`, `ObjToCubeSpace`, `CameraRot`, `RefFactor`, `RefFactorMin`, `FresExp`, `alphaMul`. Attribute: `Tangent`.

### Post-processing

- **HDR and bloom**, only with `hdr_enable`: the scene goes into a `float` target, is halved, keeps only what is brighter than 1.0, is blurred both ways at a quarter of the size, and is added to the picture (`0x27d100`). The threshold is fixed. No engine call changes it.
- **Radial blur** (`blurFactor`, `0x3efad0`): used in the last HDR step if `0x624714` is not 0. The game only ever writes 0 there, so it is dead code.
- **Lens effects**: 171 `(i viewport, i slot, p cfg)` loads one, 174 gives it drops and trails, 175 turns it off. The game uses slot 0 for dirt on the visor and slot 1 for rain. They work without HDR.

Without HDR and lens effects there is no post-processing.

## Context and window

- One legacy (compatibility) context, made with `wglCreateContext` (`0x2bbc20`); its handle is at `0x625420`. Observed: OpenGL 4.6 on an NVIDIA card, 24-bit depth, 8-bit stencil. So old and new OpenGL both work.
- `0x26db40` fetches the extension functions. Render targets use `EXT_framebuffer_object`.
- `0x26b890` writes `e3dlog.txt` with the driver's name, version and limits.
- The window is made by `0x1a6f70`, its window procedure is `0x1a6d10`. In a window it is centred with a title bar; in fullscreen it is a topmost popup.
- Call 61 `(width, height, colour depth, fullscreen, refresh, vsync, multisample)` sets the mode: at once the first time, later after the next swap (`0x1aaf60`). `fullscreen` 1 changes the display mode with `ChangeDisplaySettingsEx`, 2 only covers the screen. `vsync` 0 and 1 set the swap interval; other values leave it.
- **A mode change makes a new window and a new context** (observed: the handles at `0x66BE60` and `0x625420` changed after call 61), so textures, buffers and shaders a script made are lost, and so are its hooks on the window. Compare `wglGetCurrentContext` with the last one to notice it. Engine handles stay valid, see [lifetimes.md](lifetimes.md#change-of-the-display-mode).
- `core.ini` `[display] setup` names a file for several monitors. The extra pictures are read back and copied to windows with `BitBlt`.

## Frame timing

`WinMain` (`0x1ab6e0`) measures time with `timeGetTime` and waits before each frame:

| Address | Meaning |
| ------- | ------- |
| `0x621A38` | 1: cap on. 0: only wait until 1 ms has passed |
| `0x622488` | Shortest frame time in whole ms: 1000 ÷ cap |

The cap comes from `core.ini`, `[framerate] cap`: 200 by default. A value outside 10–1000 turns the cap off. As the time is a whole number, a cap of 144 becomes 6 ms, so 166 FPS. The wait is a `Sleep`, so Windows' timer decides how exact it is.

Observed, on track:

| `0x621A38` | `0x622488` | Frames per second |
| ---------- | ---------- | ----------------- |
| 1 | 5 | 165, 135 and 62 in three runs |
| 1 | 50 | 15 |
| 0 | any | 432 and 533 in two runs |

62 and 15 fit a `Sleep` that is rounded up to steps of about 15.6 ms (inferred; other copies of the game ran at the same time). Scripts must not take the frame time from the cap.

## Screenshots and statistics

| Call | Effect |
| ---- | ------ |
| 20 `(i show, i corner)` | FPS. The game sends it every frame with its own value, so a script has to change the argument in the forwarder. Ctrl+F switches it |
| 21 `(i show, i corner)` | The game version, also sent every frame. Ctrl+V switches it |
| 22 `(i show, i corner)` | Render statistics: triangles, batches, textures. Stays on (observed). Ctrl+R switches it |
| 29 `(p folder)` | Normal screenshot at the end of the frame, with HUD and UI, `.jpg` or `.tga` by `core.ini` `[screenshot] format`. F11 |
| 30 `(p folder)` | High-resolution screenshot as `.tga`, at once in the call: draws the world again at the size in `core.ini` `[hrs]`, without HUD. F10 |

Corner: 0 top left, 1 top right, 2 bottom left, 3 bottom right. The network statistics (`0x1a9f20`) have no part in these calls; the engine switches them itself with a key (`0x621A00`).

## VR

Checked with a [simulated headset](#runtime-check-of-vr-2026-12-22-release14) on the OpenVR path; the Oculus path was only read.

- Command line: `-vr` tries Oculus, then OpenVR; `-vro` Oculus only; `-vrs` OpenVR only. `0x621B54` (call 63) is 0 none, 1 Oculus, 2 OpenVR; `0x975E4C` holds the same for the current frame.
- **Two modes**, switched by call 64. `1`, while driving: both eyes side by side in one picture, left eye in the left half, with the interface on a panel in the world. `0`, in the menus: one flat picture with the interface in it, which the headset shows as a screen. `0x975E50` holds the mode of the frame: `1` stereo, `2` flat.
- Each eye is a viewport with the headset's own frustum, in one call 66.
- After call 66 the UI's own texture is bound (in stereo). 2D goes there, and it is shown as a panel in the world (`0x2b71d0`), placed by call 80. So a script that draws 3D after call 66 draws into the **UI panel** in VR, not into the eyes.
- For 3D in both eyes use objects, strips and world text, which call 66 draws itself (observed for all three). For OpenGL of your own see [below](#own-opengl-in-both-eyes).
- **Call 80** takes the panel's pose (matrix, layout as in 177) and its **width in metres**; the height is 3/4 of it. The game sends 1.4 m, straight in front of the driver's normal view at 1.4 m distance, and the panel does not turn with the head. A script can replace both arguments (observed).
- The panel is drawn over everything, also over things nearer than itself (observed: a filled panel hid a ball at half its distance).
- Leaving the track without the game's own button skips call 64: the pit was then drawn in stereo and its menu was **not visible** in the eyes. `64 0` and `720 1` put it right (observed).

### The eyes

| RVA | Type | Content |
| --- | ---- | ------- |
| `0x975E50`, `0x975E54` | `int` | Mode, number of eyes |
| `0x975E58` | 2 × 32 bytes | Per eye: `0x0` half of the picture (0 left, 1 right); `0x4`, `0x8`, `0xC`, `0x10` tangents up, down, left, right, all positive; `0x14` how far the eye is to the right of the camera; `0x18` and `0x1C` are up and forward in the library, but the game **ignores** them (read and observed: 0.2 and 0.3 m there changed nothing) |
| `0x975A00`, `0x975A04` | `int` | Width and height of the whole picture |
| `0x975A2C`, `0x975A30` | `int` | Its framebuffer and its texture |
| `0x976CF0` | 3 `int` | The panel's target: kind, framebuffer, texture. It has the UI's 4:3 shape |

A point at `x` right, `y` up and `z` forward of the camera, in metres, is in an eye at these parts of its half, from the left and from the top:

- (`(x − offset) / z` + left) ÷ (left + right)
- (up − `y / z`) ÷ (up + down)

### Own OpenGL in both eyes

Right after call 66, in stereo (observed: boxes drawn so lay within 0.5 pixels of the game's own balls at the same places, in both eyes):

1. Keep the bound framebuffer and the viewport. Bind the framebuffer at `0x975A2C`.
2. For each eye set the viewport to its half, and the projection from its tangents: `[0]` = 2 ÷ (left + right), `[5]` = 2 ÷ (up + down), `[8]` = (left − right) ÷ (left + right), `[9]` = (down − up) ÷ (up + down), the rest as call 66 left it.
3. With a clear visor, call 66 leaves the matrices of the **right** eye. For the left one add (offset right − offset left) to `[12]` of the modelview matrix. With dirt on the visor both matrices are identity, as [without VR](#after-call-66): build your own.
4. Bind the old framebuffer and set the old viewport, or the interface goes to the wrong place.

**Only the right eye's depth is there then**: a box below the ground was hidden there and showed in the left eye (observed). So this suits things that nothing hides. For the rest use objects and strips.

### The headset library

The game talks to a small library of its own, `OpenVR.dll` in the game folder, which talks to SteamVR's `openvr_api.dll`. The game calls (`0x2bc4d0`–`0x2bca50`), each returning `0` for success:

| Function | Arguments | Does |
| -------- | --------- | ---- |
| `OpenVRInit` | 4 × out `int` | Width and height of the game's window, width and height of the picture for both eyes |
| `OpenVRSetup` | texture, width, height | The picture to hand to the headset; starts in flat mode |
| `OpenVR3D`, `OpenVR2D` | – | The mode, from call 64 |
| `OpenVRBeginFrame` | out mode, out number, out eyes | Fills the table above |
| `OpenVREndFrame` | 5 × out `int` | Submits the picture; answers whether and which part the window shows |
| `OpenVRGetTracking` | out 3 `float`, out 3 `float` | Angles and place of the head, for 718 |
| `OpenVRReset` | – | From call 65. In the shipped library it moves the flat screen and does nothing in stereo |
| `OpenVRShutdown`, `OpenVRDeinit` | – | End |

Windows gives the game a library of this name that is already in the process. So a launcher that loads one of its own before the game's code runs replaces it, without a change in the game folder. That gives a VR picture without a headset, for tests (observed).

### Runtime check of VR (2026-12-22, `release14`)

Method: the game started with `-vrs` from a launcher that first loaded a simulated `openvr.dll`: 800 × 900 pixels per eye, the eyes 64 mm apart, tangents 1.1 up, 1.3 down, 1.2 outwards, 0.9 inwards, and head poses set by the check. The picture handed to it was saved and read. This shows what the game sends to a headset, not how it looks or feels in one. A second check with another library of its own (700 × 800 pixels per eye, 70 mm, tangents 1.0, 1.4, 1.3, 0.8) repeated every row but the dash in the chase camera, and gave the same.

| Check | Observed |
| ----- | -------- |
| Start | call 63 returned `2`; 718 returned `0` |
| On the track | two pictures with the right shift between them; arrows on the road, cockpit, world label and balls in both |
| Balls at three places | centres within 0.5 pixels of the formula above, in both eyes |
| State after 66 | the panel's framebuffer, viewport 960 × 720; matrices of the right eye; depth test and blending on, shader program 0 |
| Dirt on the visor | drawn in both eyes; both matrices identity after 66 |
| A square drawn after 66 without changing the target | only in the panel's texture |
| 241 from 0 to 1 after 66 | on the panel, 1.4 m wide, 1.4 m in front; in height only the middle three quarters of the panel, the part a 16:9 window shows |
| 80 replaced: place, then width 1 | the panel moved, and shrank to 0.71 of its width. The second check replaced only the width, 0.7 for 1.4: half as wide and high |
| Chase camera | the kart's dash of the interface was on the panel |
| Pit with 64 at `0` | one flat picture of 1600 × 900 with the menu in it, framebuffer of the eyes' picture bound after 66 |
| Back on the track | stereo again |

Not covered: a real headset and SteamVR, Oculus, how the frame rate holds, rain, HDR, mirrors, more viewports, the replay.

## Unknowns

- How track screens look with `0x9770BC` at `1`, and lying marbles with `0x9770D8`: they were read, not seen.
- How VR looks and feels in a real headset, and whether the Oculus path does the same. The picture was checked with a simulated headset only.
