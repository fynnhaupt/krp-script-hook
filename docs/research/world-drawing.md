# Drawing in the world

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis (IDA export: Hex-Rays and disassembly) and [runtime checks](#runtime-checks). Facts seen in the running game are marked "observed", conclusions "inferred"; the rest was read in the code.

How a script draws its own lines, boxes, text, pictures and triangles at places in the world. How a frame is built, and what call 66 leaves behind, is in [rendering.md](rendering.md); where the camera comes from is in [camera.md](camera.md). Engine calls are written `id (arguments)`: `i` is an integer, `f` a `float` passed as a `double`, `p` a pointer.

## What a script can do

There are three ways. All were tried in the game, except calls 235 and 240 here: they are in [ui.md](ui.md#drawing).

| | Engine calls | OpenGL after call 66 | Projected 2D |
| - | ------------ | -------------------- | ------------ |
| Hidden by what stands in front | Yes; [labels](#text) never | Yes | No, but a script can [test it](#is-the-point-hidden) |
| Lines | [Strips](#strips-198203), always a ribbon | Yes, width in pixels | Calls 244, 245 |
| Boxes | 89, or 12 strips for the edges | Yes | – |
| Text | 204–206, shown through walls | Yes, with an own font | Call 187 |
| Pictures (sprites) | Strips with an own picture | Yes | Calls 235, 240 |
| Textured triangles | Strips with one end 0 wide | Yes | – |
| Several viewports | Right in each | Depth only in the last one drawn | Project for each |
| Dirt or rain on the visor | Drawn under it | Over it | Over it |
| HDR on | Works | No depth | Works, without the hidden test |
| Replay, pit | Works | Works | Works |
| VR (read only) | In both eyes | On the floating UI panel | On the floating UI panel |

**Start with strips and objects.** They need no OpenGL, stay until removed, and the engine draws them with the right depth in every picture. Take OpenGL for what they can't do, such as text that walls hide, and projected 2D for markers that should stay the same size.

| Id | Is it a way to draw? |
| -- | -------------------- |
| 198–203 | Yes: textured ribbons, see [Strips](#strips-198203) |
| 204–209 | Yes: text |
| 86, 87, 89, 81 | Yes: ball, cylinder, box, model |
| 191–195 | Yes: particles, see [effects-and-weather.md](effects-and-weather.md#particles-and-strips-191203) |
| 360–368 | No: they hold the racing line as geometry. The arrows on the track are a strip set that the game makes from it. See [An own racing line](#an-own-racing-line) |
| 97 | No: it sets a flag on an object, to receive shadows. On a box from call 89 it changed nothing visible (observed) |

## Strips (198–203)

The game draws skid marks, spray trails, the lines of the starting grid and the racing line with them. A strip set has one texture and a fixed number of segments, and each segment is a quad with four free corners, apart from one rule below. So a set is a list of textured quads in the world.

| Id | Engine function | Arguments | Effect |
| -- | --------------- | --------- | ------ |
| 198 | `0x2a1620` | `(p out handle, i segments, p texture file, f texture length, p min, p max, f cell size, i flag)` | Creates a set. Returns 0 on success |
| 199 | `0x2a2810` | `(i set)` | Frees it; 1 if there is none |
| 200 | `0x2a1e70` | `(i set, i index, p segment)` | Sets one segment; 0 as the segment clears it. The segment is copied |
| 201 | `0x2a1f70` | `(i set, i count, p segments)` | Clears all, then sets `count` from an array |
| 202 | `0x2a2a00` | `(i set, i show)` | Shows (1) or hides (0) the set |
| 203 | `0x2a2a40` | `(i set, i colour)` | One colour for all segments. **Only for sets without bounds**, and there is no way back to the segments' own colours |

- **At most 10 sets** (pointers at `0x975600`). In a test session the game had 4, with the handles 1 to 4 (observed), and may need one more for a starting grid (inferred). Make few sets: one per texture.
- The texture can be an own file, given with its full path (observed with `.tga`). `.tga`, `.bmp`, `.jpg` and `.dds` are known. 32-bit `.tga` with alpha works.
- **Texture length** is how many metres of a strip one repeat of the texture covers.
- **Min and max** are optional, 3 `float` each: the box that all segments lie in. With them, the set is divided into cells of `cell size` (the game passes 100), and cells outside the picture are skipped. A segment whose middle lies outside the box is refused with 1 (observed). Pass 0, 0 and any cell size for no bounds: that is simpler, and fast enough, see [Cost](#cost).
- **Flag** 1 leaves the set out of the video screens along the track.
- **The index is not checked** against the number of segments.
- **Check that the file exists first.** If the texture can't be loaded, 198 returns 1, but the unfinished set keeps its place among the 10 (observed), and no handle comes back.

### The segment

88 bytes:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x00` | `int` | 1: joined to the segment before |
| `0x04` | 3 `float` | Start of the segment before; only read when joined |
| `0x10`, `0x14` | `float` | Width at the start and at the end, in metres |
| `0x18` | 3 `float` | Start: middle of the first edge |
| `0x24` | 3 `float` | End: middle of the last edge |
| `0x30`, `0x3C` | 3 `float` each | Normal at the start and at the end, length 1 |
| `0x48`, `0x4C` | `u32` | Colour at the start and at the end, `0xAABBGGRR` |
| `0x50`, `0x54` | `float` | Position in the texture at the start, and length, in metres |

The corners, with `×` as the usual cross product:

- direction = end − start, made length 1
- at the end: end ± (normal at the end × direction) × width ÷ 2
- at the start: the same with the start's normal and width. When joined, the direction there is start − start of the segment before, so that the edges of both meet

What that means (all observed):

- **It shows only from the side its normal points to.** For both sides, add a second segment with the normals turned round.
- Seen from that side with the start below, the picture is upright: its top is at the end, its left on the left. Width is left to right, length is bottom to top.
- Texture length 1 with position 0 and length 1 shows the whole picture once, whatever the size of the segment.
- Colours blend from start to end, alpha included, and multiply the texture. The sun and the ambient light shade them, by the normal.
- It is drawn after the opaque objects, tested against the depth buffer, and doesn't write to it. So karts and walls hide it, and strips don't hide each other: where see-through ones overlap, the later one lies on top.
- On the ground, lift it by 0.04 m along the normal, as the game does for the racing line, or it flickers with the ground (inferred).

### Recipes

**Line** from A to B: start A, end B, width such as 0.04. As it is a flat ribbon, turn it to the camera: normal = the part of (camera − A) at right angles to the direction, made length 1. Without a turn towards the camera it can vanish when seen from its edge. Observed: a red line through a box and behind the kart, hidden exactly where it should be.

**Edges of a box**: 12 lines.

**Sprite** that faces the camera: the same normal, with start and end below and above each other. Update the segment with 200 when the camera moves. The camera of the current frame is known once 177 has passed; so do it in the forwarder when 66 arrives, before passing 66 on (derived; the checks used a camera that stood still).

**Any triangle** P, Q, R (observed, with a picture on it):

1. start = middle of P and Q, end = R, width at the start = distance from P to Q, width at the end = 0
2. s = (Q − P) made length 1; normal n = (R − P) × (Q − P) made length 1, for both ends
3. joined = 1, and "start of the segment before" = start − (s × n)

It shows from the side n points to; swap P and Q for the other side. The lower edge of the picture lies on PQ, from P (left) to Q (right), and the picture's top edge shrinks into R.

**Text that walls hide**: put the letters into a texture and draw a sprite. Or use [OpenGL](#text-of-an-own-font).

### An own racing line

As the game does it (`0x16fd0`, observed with an own set and colours):

1. 365 `(line, out length)` gives the length, 366 `(line, f distance, p out)` a point (x, y, z). The best line's handle is at `0x8F1690`; see [track-files.md](track-files.md#racing-line-objects).
2. 314 `(1, x, z, y, p out)` with y a little higher gives the ground there and its normal, see [physics-worlds.md](physics-worlds.md#ground-probe).
3. One joined segment for each metre or so, 0.04 m above the ground, position in the texture = distance so far.

The game's own set is `0x8F1694` (texture `misc\helpers\raceline.tga`). It sends 203 for it in every frame, but the set has bounds, so its colour never changes (observed: a red in that call left the arrows yellow). To colour the line, make an own set and hide the game's.

### Cost

4,000 segments in one set without bounds took the frame rate from about 875 to 857 per second, on the test track with the cap off (observed). The engine sends the segments to the graphics card in every frame anyway, once for each picture, so changing them adds only the copy.

## Boxes, balls and models

Calls 86, 87, 89 and 81 with 90–96 are in [model-files.md](model-files.md) and [rendering.md](rendering.md#objects-in-the-world). For drawing:

- The matrix in 89 is the pose of the box **inside** the object. Pass an identity matrix and place the object with 90 or 91; else both add up.
- 94 and 95 work: with the number of a second viewport, a box was hidden there (94) or shown only there (95) (observed). The number is the viewport's handle + 1.
- They write depth, so strips and OpenGL are hidden by them.

## Text

Calls 204–206 are in [rendering.md](rendering.md#text-in-the-world). They turn to the camera in every viewport and are never hidden. The size is in metres, so they shrink with distance.

The names above the karts are such a set, with its handle at `0x8F6898`. Create an own set instead of adding to it: the game shows and hides its set itself (208).

## OpenGL after call 66

In the forwarder: let 66 through, then draw. This worked on track, in the pit, in the replay, with a clear and a dirty visor, from a trackside camera 100 m away with a field of view of 5°, and after changes of the window size (observed). The steps:

1. `glPushAttrib(0xFFFFF)`, which is every attribute, and push both matrices. Popping them at the end is enough: nothing in the game's picture changed over many hundred frames (observed). The state includes the active texture unit. The shader program is 0 after 66; leave it so. If you bind buffers or vertex arrays, put those back too (not tried).
2. For each texture unit 0–7, from 7 down to 0: `glActiveTexture`, disable `GL_TEXTURE_2D` and `GL_TEXTURE_CUBE_MAP`. A texture of the scene is still on otherwise.
3. Disable lighting, alpha test and face culling. Enable the depth test with `GL_LEQUAL`, and blending. `glDepthMask(0)` for see-through things.
4. For each viewport in use: set `glViewport`, load the [matrices](#the-camera), draw in world coordinates.
5. Set `glViewport` back to the whole target.

- Textures, display lists and buffers are lost with a new context. Keep `wglGetCurrentContext()` and make them again when it changes (observed to work after call 61). Strips, objects and labels survive by themselves (observed).
- The game leaves an error in `glGetError` (1281, observed). Clear it before you look for your own.

### Text of an own font

`wglUseFontOutlines` makes a display list of flat polygons for each letter, 1 unit high. Multiply the modelview matrix by one with the camera's right, up and forward vectors times the size, and the position; then `glCallLists`. The text faces the camera, and boxes hide it letter by letter (observed).

### Several viewports

The depth buffer holds only the viewport that was drawn last. Every scene clears the depth of the whole target after its sky (`0x273db0`), not only its own part. With a second viewport in a corner, depth read 1.0 everywhere in the first, and lines and triangles there were no longer hidden by the kart and the boxes (observed). Strips were right in both.

Viewports are drawn in the order of their handles, each over the ones before. So OpenGL for an earlier viewport must also not paint over a later one that lies on top.

The game itself has one viewport on track, in the pit and in the replay (observed). More come from mirrors and video screens, which are pictures of their own and not in this list, and from scripts.

## The camera

Read it after 177 and 176 have passed, for example when 66 arrives or later. From memory, for each viewport `v` = `0x970CC0` + 1872 × handle with `+0` not 0 and `+8` 0:

| Value | Where |
| ----- | ----- |
| Part of the window: width, height | `v + 20`, `v + 24` |
| Left edge; bottom edge counted from below | `v + 28`; `v + 36` |
| Near, far | `v + 104`, `v + 112` |
| View | pointer at `v + 48` |
| Field of view `fov`, in degrees | view `+ 4` |
| Camera matrix, row by row | view `+ 0x60`: right = elements 0, 4, 8; up = 1, 5, 9; forward = 2, 6, 10; position = 3, 7, 11 |
| Target size W, H | `[[0x976D60]] + 24`, `+ 28` |

Or take them from the calls: 177 `(view, p matrix)` has the same matrix and 176 `(view, f fov)` the field of view.

### World to screen

With P the point and C the camera's position:

1. d = P − C; x = d · right, y = d · up, z = d · forward. With z ≤ 0 the point is behind the camera: draw nothing
2. aspect = (part width × W) ÷ (part height × H)
3. t = tan(`fov` ÷ 2); if aspect > 1.3333, t = t × aspect ÷ 1.3333
4. x₂ = x ÷ (z × t), y₂ = y × aspect ÷ (z × t). Both between −1 and 1: in the picture
5. from the left = left + part width × (x₂ + 1) ÷ 2; from the top = 1 − (bottom + part height × (y₂ + 1) ÷ 2)

So `fov` is **horizontal, on a 4:3 picture**. On wider pictures the height stays and the sides grow; on narrower ones the width stays and the height grows.

Step 5 gives parts of the whole window, as calls 243, 245 and 189 take them. The other 2D calls (187, 235, 239–242, 244) count in the UI's rectangle. Convert with `0x26bbd0(p left, p top, p right, p bottom)`, which gives this rectangle in parts of the window:

- x for the UI = (from the left − left) ÷ (right − left); y likewise with top and bottom
- In a window of the UI's shape, 16:9, both are the same

### Matrices for OpenGL

Column by column, as `glLoadMatrixf` takes them:

- Projection: near used n = near × tan(10°) ÷ t; [0] = 1 ÷ t, [5] = aspect ÷ t, [10] = (far + n) ÷ (far − n), [11] = 1, [14] = −2 × far × n ÷ (far − n), the rest 0
- Modelview: right.x, up.x, forward.x, 0, right.y, up.y, forward.y, 0, right.z, up.z, forward.z, 0, −C · right, −C · up, −C · forward, 1
- `glViewport(left × W, bottom × H, part width × W, part height × H)`

### Is the point hidden?

Read the depth at its pixel after call 66 and compare it with the point's own:

- depth = ([10] + [14] ÷ z) ÷ 2 + 0.5, with [10] and [14] from the projection matrix
- `glReadPixels(x, H − 1 − y, 1, 1, GL_DEPTH_COMPONENT, GL_FLOAT, out)`; the point is hidden if the value read is smaller

Take a point a little nearer than the thing you mark, or it hides itself. Markers went from green to red behind a box (observed). `glReadPixels` makes the processor wait for the graphics card; keep it to a few points per frame (inferred). It doesn't work with HDR, nor in any but the last viewport. The other way is a [ray cast](physics-worlds.md#ray-casts), which sees only what has physics.

## VR

Read only. The scene function `0x2b1ad0` runs once for each eye and draws strips, objects and labels itself, so those show in both eyes with the right depth. After 66 the UI's texture is bound, so OpenGL and 2D land on the floating panel. The formulas above don't fit the eyes: each has the headset's own frustum, and call 66 keeps it in a copy of the viewport on its stack.

## Runtime checks

Runtime check (2026-12-22, `release14`; Steam's `kart.exe`), with the [probe](../../crates/probe/src/lib.rs), four games of up to three minutes on the test track and one on `essay`. The probe loaded a small library of the check's own with `LoadLibraryA`, which made the engine calls, and drew right after call 66. The camera was fixed by replacing the arguments of 177 and 176; the pictures come from call 29. The kart stood at (−95.6, 0, −30).

### The formula

Six magenta balls (call 86) of 6 cm radius hung at known points. Expected if the formula is right: the middle of each ball's pixels lies at the computed place; if the aspect or the direction of the field of view were wrong, the outer ones would be off by many pixels.

| Window | Field of view | Balls compared | Largest distance of the middle, x and y |
| ------ | ------------- | -------------- | ----------------- |
| 1280 × 720 | 65 | 5 | 0.2, 0.6 pixels |
| 1280 × 720 | 30 | 4 | 0.2, 0.3 |
| 1280 × 720 | 100 | 3 | 0.6, 0.2 |
| 1000 × 750 | 65 | 4 | 0.3, 0.4 |
| 800 × 900 | 65 | 5 | 0.3, 0.4 |
| 1700 × 680 | 65 | 5 | 0.4, 0.4 |

One example: the ball at (−90, 2.6, −31.5), seen from (−101, 1.9, −34) with yaw 68°, 6° down, was computed at (763.46, 232.61) and found at (763.66, 232.55). Left out are balls that a label, a sprite or a line of the track touched in the picture, or that were too small to find.

Crosses drawn with call 245 and distances with 187 sat on the balls in the 16:9 and in the 1700 × 680 window, with the game's own chase and cockpit cameras while the kart drove off, and in the replay with the trackside camera (field of view 5.0°, 90 to 102 m away).

Depth: for a ball 7.24 m ahead the buffer held 0.9971314, which the formula turns into 7.184 m; its near side is at 7.18 m.

### Strips, OpenGL and labels

| Check | Observed |
| ----- | -------- |
| Own 32-bit `.tga` with an F as a sprite behind an orange box | Upright, not mirrored, see-through where its alpha was, lower part hidden by the box |
| The same with the normal away from the camera | Not in the picture. From a camera on the other side it was there, and the first was gone |
| Textured triangle with free corners | At the computed corners |
| Red line through the box and past the kart; 12 lines round the box | Each hidden where the box or kart is in front |
| Ribbon on the ground, end colour with alpha 0 | Fades out |
| 203 on the set without bounds; 202 with 0 | All in the new colour; gone |
| Set with bounds: segment inside, segment outside, 203 | 0; 1; colours unchanged |
| 203 on the game's racing line, colour replaced by red | Arrows stayed yellow |
| 80 joined segments along the racing line | A band from green to red on the ground, hidden by the kart |
| 198 with a missing file | 1; its place at `0x975600` was taken afterwards. The game went on for the half second until it was closed |
| OpenGL: wire box round the kart, triangle through the orange box, textured quad, own text | All cut exactly where they pass behind something |
| Dirt on the visor (174, sent after the game's own 175) | The matrices left behind were identity, as in [rendering.md](rendering.md#after-call-66); with own matrices all was in place. Strips had the dirt over them, OpenGL not |
| Second viewport (162, 178, 163, 164, 176, 177) in the upper right | All of it at the right places in both; OpenGL in the first without depth, in the second with |
| 94 and 95 with number 2 | Red box only in the first viewport, green box only in the second |
| To the pit and back on track; into the replay | Sets, objects and labels stayed. In the pit all is under the menu's panels |
| HDR on (`0x9770DC` and 61), in the replay | Sprites, boxes and labels right; OpenGL over everything |
| Call 97 on a grey slab under the kart, on the test track and across a shadow's edge on `essay` | No change |

Not covered: mirrors and video screens, rain, more than one monitor, a sprite that follows a moving camera, buffers and own shaders in OpenGL.

## Unknowns

- VR: everything beyond the code. A person with a headset has to look.
- What call 97 changes in the picture, and for which objects.
- Whether 199 can clean up after a failed 198, with the number of the taken place, and whether such a set does harm later.
- Whether strips get the shadows of karts and of the track. The code gives them the shadow picture; no check had a shadow on one.
- What happens to a script's strip sets when another track loads. The game frees only the sets it made itself (read), so a script should free its own.
