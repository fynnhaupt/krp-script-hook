# Model files

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of the Hex-Rays pseudocode and disassembly, the files in the game's `.pkz` archives, and a [runtime check](#runtime-check) that loaded, placed and animated shipped and hand-written models.

The files that describe what the engine draws apart from the track itself (for `.map` and `.trp` see [track-files.md](track-files.md)), and the engine calls that load, place, animate and change models.

Statements without a mark were read from the code or from the files. "Observed" was seen in the running game, "inferred" is a conclusion.

## What a script can do with it

A script can show its own object in the world with three engine calls (observed):

1. `81(out handle, "folder\box.edf", "", 0)` loads the model. `out` is a pointer to an `int`.
2. `91(handle, x, y, z)` puts it at a position, or `90(handle, matrix)` at a position with a rotation.
3. `92(handle)` removes it.

The engine draws every loaded model in every frame until it is freed; nothing has to be called per frame. The object is only a picture and has no collision (inferred: placing a model touches only the model).

- The path may be absolute, so a script can ship its own `.edf` (observed). A relative path is first looked up in the archives (`misc\objs\cone.edf`, observed).
- The files are simple enough to write: an `.edf`, `.hrc`, `.anm` and `.pnt` written from the layouts below were loaded and drawn correctly (observed).
- Models outlive a trip to the pit and back on track (observed). A script frees its own; handles are used again after 92 (observed), so an old handle may name somebody else's model. The game never frees a script's models, not even when the session ends (observed; see [lifetimes.md](lifetimes.md)).
- Simple shapes need no file: sphere (86), cylinder (87), box (89).
- A model can hang on a part of another model (83), move with an animation (129–136; example: [a standing driver](kart-models.md#a-standing-driver)), be faded (96), hidden (93) or have its textures repainted (100–111, 158).

Pass the numbers marked `f` as `double`: that is what the engine dispatcher expects.

## The formats

| Extension | Files | What it is | Loaded by |
| --------- | ----: | ---------- | --------- |
| `.edf` | 325 | Model: meshes, objects, bones, textures | `0x28bca0` |
| `.hrc` | 169 | Text: levels of detail of a model | `0x28cc20` |
| `.anm` | 18 | Movements of a model's objects | `0x294ef0`, `0x28f750` |
| `.pnt` | 32 | Paint: textures that replace those of a model | `0x282d00` |
| `.spr` | 3 | Pictures for a texture that the game draws into | `0x295b20` |
| `.fnt` | 8 | Font for the user interface and dashes | `0x2a41e0` |
| `.frm` | 3 | Text: frames of a picture for the user interface | `0x2a7f10` |
| `.scr` | 3 | Text: moving scenery of a track, such as flags | `0x29f040` |
| `.lyt` | 13 | Text: objects on a track layout, such as cones | `0x15a10` |
| `.grv` | 5 | Rubber on the track, per cell | `0x252680`, `0x2524a0` |

The counts are of the shipped archives. A parser built from the layouts below read all of the binary ones (`.edf`, `.anm`, `.pnt`, `.spr`, `.fnt`, `.grv`) to the last byte, and every compressed picture in `.edf` and `.pnt` unpacked to exactly the size its header gives. For all 169 `.hrc`, the models and scenes they name exist.

Conventions, as in track-files.md: metres, y up, left-handed, heading 0° is +z and 90° is +x; numbers are 4-byte little-endian `int` or `float`; a **list** is an `int` count followed by its items; `name[100]` is a zero-terminated text in 100 bytes. **Matrices** are 16 `float`s, row by row: elements 0, 4, 8 are the right vector, 1, 5, 9 up, 2, 6, 10 forward, 3, 7, 11 the position, and the last row is `0 0 0 1`.

## `.edf`

There is one version and no version number. Parts, in order:

| Part | Content |
| ---- | ------- |
| `EDF\0` | Magic |
| First scene | See [Scene](#scene) |
| Textures | List of [textures](#texture), used by all scenes of the file |
| Further scenes | Only with a trailer: more scenes, one after the other |
| Trailer | Optional (106 of 325 files): `int` file offset of the texture list; list of (`name[100]`, `int` file offset of the scene); `EXT\0`; `int` size of the whole trailer |

The loader finds the trailer through the last 8 bytes. The named scenes are the coarser levels of detail (`sidepodsb`, `sidepodsc`). The first scene is not in the trailer. Asking for a name that isn't there makes the load fail (observed).

### Scene

| Part | Content |
| ---- | ------- |
| Bounds | Minimum x, y, z, maximum x, y, z |
| Materials | List, 56 bytes each, see below |
| Vertices | `int` count *n*, then one array after the other: positions (3 `float`), UV (2), second UV (2), colour RGBA (4), normals (3), tangents (4; the last is 1 or -1) |
| Triangles | List of three vertex numbers, counted from the start of the scene |
| Objects | List of [objects](#object) |

A vertex position is relative to its object. The standard cross product `(b - a) × (c - a)` points away from the visible side, as in `.map` (99.9% of the shipped triangles, compared with their normals). All shipped vertex colours are white.

A material:

| Offset | Type | Content |
| -----: | ---- | ------- |
| `0` | `int` | Always 0 in `.edf` files |
| `4` | 3 `float` | Colour in ambient light |
| `16` | 3 `float` | Colour in direct light. The same as the first, except in 8 materials of six shadow models (`*_s.edf`) |
| `28` | 4 `int` | 0 |
| `44` | `int` | Texture number from 1; 0 for none |
| `48` | `int` | Second texture number. Drawing an `.edf` ignores it; only `.map` uses it (`0x2ada70`). 0 almost everywhere; in dashes the lit picture (`RPMLIGHT_on`) where the first is the unlit one |
| `52` | `int` | 0. Third texture number, also only for `.map` |

Parts are drawn in this order (`0x2b0ad0`, `0x2ad9b0`): solid ones, grouped by texture; those with a yes or no alpha (texture flag `0x1`); then see-through ones (flag `0x2`) from far to near.

### Object

An object is a node in a tree: a mesh, a bone or just a place to attach something to.

| Part | Content |
| ---- | ------- |
| Name | `name[100]`. Compared without regard to case |
| Flags | `int`, see below |
| Local matrix | 16 `float`, relative to the parent |
| Second matrix | 16 `float`. For a bone, the inverse of its world matrix at rest; zero for meshes |
| Parent | `int`, object number from 1; 0 for none |
| Children | List of object numbers **from 0** |
| Parts | List of 6 `int`: 0, material (from 0), first triangle, triangle count, first vertex, vertex count. A part is one draw call |
| Vertex range | `int` vertex count, `int` first vertex |
| Skin | Only with flag `0x2000`: 124 bytes per vertex: position (3 `float`), normal (3), tangent (4), `int` bone count (1 to 4 in the shipped ones), 10 `int` object numbers from 0, 10 `float` weights that add up to 1. Position and normal are in the model's space at rest, not in the object's |
| Vertex clips | Only with flag `0x10000`: list of clips. A clip: `int` frame count *f*; positions (*f* × vertices × 3 `float`), normals (the same), tangents (× 4), then *f* key times from 0 to 1 |
| Bounds | 6 `float`, in the object's own space |

The parts of all objects cover the scene's triangles and vertices without gaps, in order.

| Flag | Meaning | Shipped objects |
| ---- | ------- | --------------: |
| 0 | Mesh | 2,872 |
| `0x1000` | No geometry: root or attachment point (`CHASSIS`) | 679 |
| `0x1800` | Bone | 714 |
| `0x2000` | Mesh bent by bones: driver, marshals | 18 |
| `0x10000` | Mesh with vertex clips: only the cloth flags in `misc\flags` | 4 |

### Texture

| Part | Content |
| ---- | ------- |
| Name | `name[100]`, such as `FRONT_505_BODY`. A paint replaces textures by this name |
| Flags | `int`, see below |
| Size | `int` width, `int` height |
| Key | 16 bytes (inferred: a hash of the pixels) |
| Extra frames | `int` count *n*, then *n* keys of 16 bytes |
| Pixels | One pixel block, then one for each extra frame |
| Shine | See below |
| Layers | List: 56 bytes like a material, then a whole texture without layers of its own. Dirt and rubber on bodywork and tyres |

A **pixel block** is an `int` size of what follows, `int` format, `int` 0, and raw deflate data. Size 0 means no pixels.

| Format | Pixels |
| -----: | ------ |
| 0 | RGBA, 4 bytes |
| 1 | RGB, 3 bytes |
| 2, 3 | One channel, 1 byte |
| 4, 5 | Cube of 6 faces, RGBA or RGB |

In the shipped files, main textures, bump maps and paints have format 0, reflection and highlight maps and fonts 2, cubes 5. 1, 3 and 4 don't occur.

Texture flags. The loader adds some by name (`0x2825e0`):

| Flag | Meaning |
| ---- | ------- |
| `0x1` | Alpha is a yes or no at 0.5 (only `RADIATOR_CURTAIN`) |
| `0x2` | Transparent by its alpha |
| `0x20` | Mirror: the name contains `MIRROR`. Works on an own `.edf` loaded with 81 and placed with 90 (observed). For an upright picture, v has to grow upwards |
| `0x40` | Can be drawn into (calls 100–111): the name starts with `W_` (`w_plate`, `W_DASH`, `w_name`) |
| `0x80`, `0x100` | Not compressed and not kept in the cache |
| `0x200`, `0x400` | No repeat along u, along v |
| `0x1000` | Live screen: the name contains `SCREEN_LIVE`. An own `.edf` with such a texture was not drawn at all; the reason is unknown (observed) |

**Shine** starts with an `int` kind: 0 (nothing follows), 1 or 2 (tyres). For 1 and 2:

| Part | Content |
| ---- | ------- |
| Reflection | `int`; if not 0: 3 `float` (strength seen head-on, strength seen edge-on, exponent between them); `int`, and if not 0 a map whose alpha scales the reflection; `int` environment (0 the scene's own; 1 or 2: a cube texture follows, `env`) |
| Highlight | `int`; if not 0: `float` exponent (3 to 60; higher is smaller and sharper); `int`, and if not 0 a map |
| Bump | `int`; if not 0: `float` (always 1) and a normal map with an extra-frame count |
| Kind 2 only | `int`, and if not 0 3 `float` (light of its own, as with call 113; unused in the shipped files); `int` (1 on number plates; meaning unknown) |

The maps are textures without flags. The reflection and highlight maps have an extra-frame count only for kind 2; the cube never has one. The strength is `head-on + (edge-on - head-on) × (1 - cos)^exponent`, read from the shader.

### How textures are loaded

- A texture is loaded only if a material's first texture number names it. The loader renumbers just the first material it finds for a texture, and only by the first scene. When writing an `.edf`, use every texture in the first scene, and in exactly one material each; the shipped files never make this matter.
- Two textures with the same name, size and keys share one copy, also between models, unless they are mirrors, live screens or `W_` textures.
- The graphics settings can halve large textures (`0x283660`).
- With the texture setting `0x9770A0` at 4, and if the graphics card can, textures are compressed to DXT, and the result is kept in the user's `cache\textures\` folder, one file for each path (magic `CFL\0`, writer `0x2b8f30`). The index is the file `main` there (reader `0x2b8860`, writer `0x2b8a70`): `CCH\0`, `int` 256, `int` count, then 269 bytes per entry: path in 260, name of the cache file in 9.

## `.hrc`: levels of detail

A text file, one block per level:

| Key | Content |
| --- | ------- |
| `level%d/scene` | The `.edf`, relative to the `.hrc` |
| `level%d/name` | Named scene in it; without it the first scene |
| `level%d/switch` | From which measure on this level is used; 0 for level 0 |

All shipped ones have three levels, with switches such as 0/5/10 or 0/30/60. Objects of the higher levels are matched to those of level 0 by name and take over their movements, so calls only ever deal with level 0. If the `.edf` of a level is missing, the load still returns 0 and that level shows nothing (observed: returned 0).

For each view, `0x2ac5e0` computes `measure = tan(field of view / 2) × distance / radius × q1 × q2`, where both `q` come from the graphics settings (`2 × (2 × setting + 0.5)`; `0x9770B0` is one setting). The last level whose switch is below the measure is drawn. A model is not drawn at all when the measure is above 400, its bounds are outside the view, or its alpha is below 0.004. With a field of view of 65° and `q` of 1, a model of 0.5 m radius disappears at about 310 m (computed).

## `.anm`: animations

`ANM\0`, then a list of clips:

| Part | Content |
| ---- | ------- |
| Name | `name[100]`, such as `waving`, `steer`, `throttle` |
| Counts | `int` frames, `int` objects |
| Per object | `name[100]`; per frame a quaternion x, y, z, w and a position x, y, z (relative to the parent); `float` weight 0 to 1 |

- Clips have no length in seconds: the game sets the position from 0 to 1. The frame is `(frames - 1) × position`, and frames in between are blended (observed).
- Objects are matched by name. Objects the clip doesn't name keep their pose.
- A quaternion turns the other way than call 122: `(0, sin 45°, 0, cos 45°)` turns the object's front from +z to -x (observed).
- Shipped are the driver's movements (70 or 64 objects, up to 15 clips) and the marshals' (51 objects, 28 frames).

## `.pnt`: paints

`PNT\0`, `name[100]` (shown in the menu), and a list of textures: `name[100]`, `int` width, `int` height, 16-byte key, pixel block.

A paint replaces the pixels of every texture with the same name, whatever its size there. If the texture has extra frames, the paint must have `name#2`, `name#3` … for each of them in the same size, or the texture stays as it is. A paint argument may name up to 10 files, separated by `|`.

- The rows of a picture go from bottom to top (observed). `.edf` pixels go through the same function (`0x2b95e0`), so the same holds there (inferred).
- **New pixels need a new key.** The engine takes a texture that is already loaded if name, size and key are the same (`0x2825e0`), and doesn't look at the pixels (observed).
- Textures that the paint lacks keep what they show, so an empty paint restores nothing (observed).

How to repaint a loaded kart, and how to restore it: [live-swaps.md](live-swaps.md#repainting-with-158).

## Pictures and fonts

**`.spr`**: a list of pictures, each `int` x, y (from the top of the texture), width, height and RGBA pixels. In the shipped ones, the first is the empty scale and the others are the bars of the rev counter; calls 106–109 draw the first part of them.

**`.fnt`**:

| Part | Content |
| ---- | ------- |
| `FNT\0` | Magic |
| Name | 260 bytes, the font's name (`Arial Bold`) |
| Height | `int` |
| 256 characters | 10 `int` each: present, space before, width, space after, left, right, top and bottom in the picture, first kerning entry, number of kerning entries (inferred from the values: right - left is the width, bottom - top the height, and the counts add up) |
| Kerning | List of (`int` next character, `int` change of the distance) (inferred) |
| Picture | `int` width, `int` height, `int` size, then format (2), 0 and raw deflate, as in a pixel block |

Characters are bytes: 32 to 255 are present. Engine call 186 loads a font.

**`.frm`** (text): `num_frames`, `frame%d` (a picture), `animate`, `anim_length`, `anim_loop`. Engine call 233 loads it like a single picture; the same loader knows `.arr` (`sprite`, `num_x_slots`, `num_y_slots`), which no archive contains.

## Objects on a track

**`.lyt`** (text, `tracks\<id>\<id>.lyt`, or `<layout>\<layout>.lyt`): what stands on this layout.

| Key | Content |
| --- | ------- |
| `obj%d/name` | Name of an object in `misc\objs\objs.cfg` (`cone`, `haybale red`) |
| `obj%d/pos/x`, `/y`, `/z` | Position |
| `obj%d/rot/x`, `/y`, `/z` | Rotation in degrees |
| `customobj%d/name`, `customobj%d/model` | Adds a model of the track's own to the list, relative to the track's folder (for a layout, the parent track's). With the name of a stock object, it replaces that one. No shipped layout uses it |
| `customobj%d/coll/box0`, `/box1`, `customobj%d/material`, `customobj%d/soft` | Its collision, with the same meaning as in `objs.cfg` |

The game loads them with call 81 and places them with 90. Up to 50 kinds, stock and custom together. The shipped files also have `pos_x`, `pos_y`, `pos_z` and `rot_y`, which this loader doesn't read. The handles are in a list: pointer at `0x8F28D0`, count at `0x8F28C8`.

**`misc\objs\objs.cfg`**: `obj%d/name`, `obj%d/model`, `obj%d/coll/box%d` (up to two boxes of three sizes), `obj%d/material`, `obj%d/soft`. The last three belong to the physics, which reads both files on its own (`0x1e3a60`). For their values and how karts hit these objects, see [track-files.md](track-files.md#lyt-and-objects).

**`.scr`** (text), loaded by call 148, up to 100 objects:

| Key | Content |
| --- | ------- |
| `obj%d/name` | The `.edf`; `*` at the start means `misc\flags` instead of the track's folder |
| `obj%d/flag` | 0: a turning object. 1: a flag in the wind. All shipped ones are 1 |
| For 0 | `rot_axis`, `rot_time`, `pos`, `rot`, `radius`, `parent` |
| For 1 | `paint`, `pos`, `data`: a file with `channel%d/anim_time` and `channel%d/max_wind_speed`, one channel per vertex clip |
| `obj%d/texture%d/name`, `loop_time` | Runs through a texture's frames |
| `texture%d/name`, `loop_time` | The same for the track's own textures, up to 10 |

**`.grv`**: `GRV\0`, `int` rows, `int` columns, then one `int` per cell from 0 to `0x7FFFFFFF` (no rubber to most). It loads only if rows and columns match the track (329 to 939 rows of 50 or 56 in the shipped ones). Engine calls 324 and 325 write and read it; the game keeps `testing.grv` in the profile. What the rubber does, and the grids it is loaded into: [effects-and-weather.md](effects-and-weather.md#the-grids).

## Engine calls 81–161

Argument types: `i` integer, `p` pointer, `f` `double`. All return 0 when it worked and 1 when not; an unknown handle is harmless. Texture, object and clip numbers count from 1. Names ignore case.

### Loading, placing, removing

| Id | Function | Arguments | Purpose |
| -: | -------- | --------- | ------- |
| 81 | `0x29eb40` | `(p out handle, p path, p paints, i skip)` | Loads a `.edf`, `.hrc` or `.map`. `paints`: `""` or 0 for none. `skip` not 0 leaves out the texture layers |
| 82 | `0x29ea90` | `(p out, p path, p scene, p paints, i skip)` | The same with a named scene |
| 83 | `0x29ee40` | `(p out, p path, p paints, i parent model, p object name, i skip)` | Loads and attaches to an object of another model |
| 84 | `0x29ecf0` | `(p out, p path, p scene, p paints, i parent model, p object name, i skip)` | Both |
| 85 | `0x291b20` | `(p out)` | Empty model |
| 86 | `0x291c20` | `(p out, f radius, i segments, i colour)` | Sphere. Colour `0xRRGGBB` |
| 87 | `0x292350` | `(p out, f radius, f height, i segments, i colour, p matrix)` | Upright cylinder around the origin |
| 88 | `0x292d70` | `(i model, f radius, f height)` | Changes a cylinder's size |
| 89 | `0x294110` | `(p out, f x, f y, f z, i colour, p matrix)` | Box of these sizes around the origin |
| 90 | `0x2919c0` | `(i model, p matrix)` | Sets the model's matrix |
| 91 | `0x291a10` | `(i model, f x, f y, f z)` | Sets only the position |
| 92 | `0x2917c0` | `(i model)` | Removes the model. Models attached to it stay where they are, with parent 0 (observed) |
| 93 | `0x291870` | `(i model, i hide)` | 1 hides, 0 shows |
| 94, 95 | `0x2918c0`, `0x291900` | `(i model, i view)` | Never in this view; only in this view. `view` is the viewport's handle + 1 (observed with a second viewport); 0 ends it. The game hides a kart's outside models and shows its cockpit models in one viewport this way (`0x64040`, `0x641a0`) |
| 96 | `0x291940` | `(i model, f alpha, i keep depth)` | Fades the whole model, see [below](#fading-a-model-96). The game's own wrapper `0x15a190` leaves the last number out, so it is whatever was in the register. No visible effect on a model in the sky pass (observed by one checker) |
| 97 | `0x297f30` | `(i model)` | Draws the see-through parts of the model before all other see-through parts, see [below](#drawing-order-97). The game calls it for the pit stalls |
| 153 | `0x28f740` | `(p out, p path)` | Reads an `.edf` or `.hrc` into memory without showing it. Refuses `.map` |
| 154 | `0x28f480` | `(p out, p path, p scene)` | The same with a named scene |
| 155 | `0x28fcf0` | `(i preload)` | Frees it |
| 156 | `0x29eb60` | `(p out, i preload)` | Model from a preloaded one. It stays when the preloaded one is freed (observed) |
| 157 | `0x29ec10` | `(p out, i preload, i parent model, p object name)` | The same, attached |

The engine dispatcher passes one more integer to 153, 154, 156 and 157, which the functions ignore.

Preloading moves the hitch to a quiet moment. For a sky, 153 took 52–87 ms and 156 under 2 ms, against 55–123 ms for 81 (observed; [live-conditions.md](live-conditions.md#fading-the-sky)). Preloaded models have a table of their own (`0x625278`) and don't count as models. The game builds karts from them, and a script can too: [kart-models.md](kart-models.md#building-from-preloaded-models).

**Shadows** are separate: a model has to be added to a shadow set with the engine calls 218–228 ([effects-and-weather.md](effects-and-weather.md#labels-reflections-shadows-glows-204232)). A set takes at most 20 entries. 220 and 225 return 0 even when it is full and nothing was added, and 92 doesn't remove a model's entry. What that means for swapped parts: [live-swaps.md](live-swaps.md#one-part-0x65e60).

**The matrix of 87 and 89 must not be 0**: the game crashes (observed). It is the shape's place inside the model; pass a unit matrix.

An attached model follows the object's world matrix, so its own position doesn't count.

### Objects of a model

| Id | Function | Arguments | Purpose |
| -: | -------- | --------- | ------- |
| 120 | `0x294950` | `(p out number, i model, p name)` | Finds an object. Doesn't check for a level of detail, so it would fault on a `.map` model, which has none: look at the count at `+492` of the model first (read) |
| 121 | `0x294a90` | `(i model, i object, i hide)` | Hides an object and its children |
| 122 | `0x294af0` | `(i model, i object, f x, f y, f z)` | Turns it about its own axes, in degrees, first x, then y, then z, on top of its pose. +90 about y turns its front from +z to +x. A second call replaces the first; it does not add up (read) |
| 123 | `0x294ba0` | `(i model, i object, f x, f y, f z)` | Moves it by this much, in its parent's space. Replaces too (read) |
| 124 | `0x29ef50` | `(i model, i object, p out 64 bytes)` | World matrix, with animation and parents worked out at once, but **without bone chains** (observed): for an arm it gives the pose before it reaches for its target |
| 125 | `0x294c50` | `(i model, i object, p a, p b)` | Overrides the world matrix `w` with `a × inverse(b) × w` |
| 126 | `0x294d30` | `(i model, i object)` | Ends it |
| 127 | `0x294db0` | `(i model, i object, i layer 1..3, i frame)` | Frame of a texture layer for this object only (inferred) |
| 137 | `0x298670` | `(i model, p out chain, p tip object, p tip offset, p axis or 0, p first object, p last object)` | Adds a bone chain, see below |
| 138 | `0x2987d0` | `(i model, i chain, i type, p point, p direction, p pole or 0, f 0..1)` | Its target, see below |
| 139 | `0x2989c0` | `(i model, i chain)` | For debugging: adds coloured sectors that show the limits set with 140. The game never calls it |
| 140 | `0x2988d0` | `(i model, i object, f x min, f x max, f y min, f y max, f z min, f z max)` | Limits a bone's rotation in a chain, in **degrees** (observed). The game never calls it |

A **bone chain** turns the objects from the first one up through its parents to the last one, so that the tip (a point at an offset in the tip object's space) reaches a target. The game uses it for the steering rods (`SROD_L`, one object, tip `(0, -0.32, 0)`; observed) and for the driver's two arms, but only while a hand reaches for the shift lever, the intake or the radiator (`0x77340`); hands on the wheel come from the clip `steer` ([kart-models.md](kart-models.md#driver)). The target is set again every frame. `point` and `direction` must not be 0, whatever the type:

| Type | Target (`0x298de0`) |
| ---: | ------ |
| 0 | Off. The game sends it too |
| 1 | The point |
| 2 | On the line through the point along the direction, as far as the chain reaches |
| 3 | On the plane through the point with the direction as its normal |
| 4 | As 3, but only while the tip is behind the plane |

`pole` turns the chain about its own line, so that its `axis` points that way; the last number weakens it (0 fully, 1 not at all). Without a pole that number does nothing, and with type 1 the chain aims at the point in full. The game passes no pole for the driver's hands.

### Animation

| Id | Function | Arguments | Purpose |
| -: | -------- | --------- | ------- |
| 129 | `0x294ef0` | `(i model, p path)` | Adds the clips of a `.anm` |
| 130 | `0x2952d0` | `(i model, p out number, p name)` | Finds a clip. Unlike in 99 and 120, the model comes first |
| 131 | `0x295360` | `(i model, i clip, i mode 1..5)` | Switches the clip on. The code only checks that the mode isn't 0 (`0x298000`), so 1 to 5 do the same (read); the marshals use 1 |
| 132 | `0x2953e0` | `(i model, i clip)` | Switches it off. The objects stay as the clip last posed them, because a clip writes into their rest matrix at `+104`; 122 and 123 come on top of that (read) |
| 133 | `0x295440` | `(i model, i clip, f 0..1)` | Position. The engine doesn't advance it: set it every frame |
| 134 | `0x2954f0` | `(i model, i clip, f)` | Weight against other clips of the model. Starts at 0, but a single clip shows without it (observed) |
| 135 | `0x295560` | `(i model, i clip, i layer)` | Layer of a clip, from 0. Clips of a higher layer come first, those below fill what weight is left |
| 136 | `0x295640` | `(i model, i layer, f)` | Weight of a layer; starts at 1. **Crashes without an earlier 135** (observed), and accepts one layer too many, writing past the end |
| 119 | `0x297d60` | `(i model, i clip from 0, f 0..1)` | Position in a vertex clip, for all objects |
| 128 | `0x294e40` | `(i model, i object, i clip from 0, f 0..1)` | The same for one object |
| 159 | `0x28f750` | `(p out, p path)` | Reads a `.anm` into memory |
| 160 | `0x28fd40` | `(i animation)` | Frees it |
| 161 | `0x291010` | `(i model, i animation)` | Adds its clips to a model |

### Textures of a model

| Id | Function | Arguments | Purpose |
| -: | -------- | --------- | ------- |
| 99 | `0x295a80` | `(p out number, i model, p name)` | Finds a texture |
| 98 | `0x2957d0` | `(i model, i frame)` | Shows this frame of all textures; 0 is the main picture |
| 112 | `0x2958a0` | `(i model, i texture, i frame)` | The same for one: the flags of the marshals. A frame that is too high shows the last; a negative one isn't checked (read) |
| 113 | `0x295910` | `(i model, i texture, f red, f green, f blue)` | Light of its own, 0 for none. The lit starting lights get 3.0. Shows on plain textures only: a marshal and his flag shone at night, a cone and a helmet, which have layers (`cone_s`, `helmet_r`), didn't (observed) |
| 114 | `0x2959f0` | `(i model, i texture, f u, f v)` | Shifts the texture (`0x2762e0`). The game moves textures of the kart with it every frame |
| 115, 117 | `0x297a50`, `0x297ba0` | `(i model, i texture, i layer, i frame)`; without the texture for all | Frame of a layer |
| 116, 118 | `0x297af0`, `0x297c40` | the same with 3 `f` in place of the frame | Colour of a layer |
| 158 | `0x291300` | `(i model, p paints)` | Changes the [paint](#pnt-paints) of a loaded model. Returns 0 even if the file is missing (observed) |
| 152 | `0x282b20` | `(p out 100 bytes, p path)` | Name of a paint |

The next ones work only on textures with flag `0x40`. On others they return 1, **but 111 crashes the game** (both observed). 101, 104 and 111 don't check for a negative x or y. x and y count from the top left. Colours are `0xAABBGGRR`.

| Id | Function | Arguments | Purpose |
| -: | -------- | --------- | ------- |
| 100 | `0x295b20` | `(i model, i texture, p path, i column width, p out picture)` | Adds a `.tga`, `.bmp`, `.jpg`, `.dds` or `.spr` to draw with. Pictures count **from 0**. A column width splits it into columns, such as the letters of a font |
| 110 | `0x297880` | `(i model, i texture, i colour)` | Fills it |
| 105 | `0x2966f0` | `(i model, i texture, i x, i y, i picture, i column, i blend)` | Draws a picture over what is there. `blend` 0 takes only pixels with alpha from 128 |
| 102, 103 | `0x295ee0`, `0x296230` | the same | Draws it over the texture's original pixels; 103 writes the alpha too |
| 104 | `0x296580` | `(i model, i texture, i x, i y, i picture, i column)` | Copies it |
| 101 | `0x295d80` | `(i model, i texture, i x, i y, i picture)` | Brings the original back where a picture was |
| 111 | `0x297920` | `(i model, i texture, i x, i y, i width, i height)` | The same for a rectangle |
| 106–109 | `0x296ff0`, `0x297420`, `0x296a10`, `0x296cd0` | `(i model, i texture, i picture, f 0..1, …)` | Draws this share of a `.spr`'s pictures: a rev counter |

### For the track's model

The first argument is the track model's handle (150 takes any model).

| Id | Function | Arguments | Purpose |
| -: | -------- | --------- | ------- |
| 141 | `0x29b7c0` | `(model, i segments, p segments, f left, f right, i columns, i rows, i rows per block)`, from the dispatcher only | Creates an overlay of cells on the track. A segment has 72 bytes; left and right are the lateral limits of the track; 0 rows per block means all in one. The values come from the calls to the world in `0x176b0` (read) |
| 142, 143 | `0x29de90`, `0x29e050` | `(i, p cells, p changes)` | Sends the state of the cells for its two layers: 142 the rubber (from engine call 323), 143 the wetness (from 343). `cells` has one byte per cell; `changes` has one byte per block, and only blocks where it isn't 0 are sent. With 0 for `changes`, all are |
| 144, 145 | `0x29e210`, `0x29e2f0` | 144 as 141, plus `p texture folder`; 145 as 142 | The marbles beside the line (`effects\marbles`; 145 gets them from engine call 333) |
| 146, 147 | `0x29e3f0`, `0x29e460` | 147 as 142, but 2 bytes per cell; 146 `(model, i size, i size, i block size, i block size)` | The deformation of the ground (147 gets it from engine call 354). 146 works once, and only on a track with a height map whose two sizes are the ones given; otherwise it returns 1 (`0x2c2030`, read) |
| 148 | `0x29f040` | `(i, p path, p folder for *)` | Loads a `.scr` |
| 149 | `0x29a750` | `(i, f, f)` | Wind for the flags |
| 150 | `0x29e7a0` | `(i model, i count, p records of 24 bytes)` | Places many small objects such as tyre walls: position, then 3 `float` of rotation (inferred) |
| 151 | `0x29e920` | `(i, f field of view, p camera matrix, f near, f far, f, f red, f green, f blue)` | Camera and light of the `SCREEN_LIVE` textures (field of view, near and far inferred). The `float` after far is stored, but no reader was found (`0x2b3910` uses the four before it). The game sends 5, a matrix, 0.1, 1000, 15, 0.5, 0.5, 0.6 every frame (observed) |

## Engine calls 376–391

Two separate systems: particles, and water drops on a windscreen.

**376–385: particles.** The game module uses them for smoke, exhaust, dust, sand, sparks and water, fetches them with 383 and hands them to the engine calls 191–194 for drawing. Which effects there are, when the game makes them and where their particles lie in memory: [effects-and-weather.md](effects-and-weather.md#particles).

| Id | Function | Arguments | Purpose |
| -: | -------- | --------- | ------- |
| 376 | `0x197fc0` | `(p out, p settings)` | Creates a system from the values of `effects\particles\*.cfg` |
| 377 | `0x1982b0` | `(i system)` | Frees it |
| 378 | `0x198310` | `(i system, p out)` | Adds a source |
| 379 | `0x1983a0` | `(i system, i source)` | Removes it |
| 380 | `0x198400` | `(i system, i source, p position, p direction, f radius)` | Places it, as a disc of this radius; a position pointer of 0 pauses it |
| 381 | `0x198600` | `(i system, i source, f number per second, f strength)` | Up to 1; a weaker one makes smaller particles that live shorter |
| 382 | `0x1986c0` | `(i system, i source, p velocity, f spread in degrees)` | How the particles leave |
| 383 | `0x198830` | `(i system, p out count, p buffer, i maximum)` | Copies the living particles, 36 bytes each, the position first. The game sends a maximum of 1000 (observed) |
| 384, 385 | `0x198a20`, `0x198c30` | `(p settings, p out)`, `(i system, p out)` | A checksum of the settings (inferred) |

The settings have 204 bytes: `int` maximum number; `float` life, gravity, friction, start size, end size; `int` number of colour keys; five pairs of `float` time and value each for red (`+28`), green (`+68`) and blue (`+108`); `int` number of alpha keys (`+148`); five pairs for alpha (`+152`); 3 `float` (`+192`; the game passes 1).

**386–391: water drops on a windscreen.** 386 (`0x1a4d70`) reads a file with the magic `WSS\0`: a list of surfaces (`name[100]`, list of triangles with 9 `float` each), and wipers from a text file (`ref_mesh`, `wiper%d/pos`, `angle_min`, `angle_max`, `direction`, `offset`, `length`). 387 updates, 388 clears, 389 draws, 390 hides, 391 frees. The game module never calls them and no archive contains such a file, so Kart Racing Pro doesn't use them.

## In memory

| RVA | Content |
| --- | ------- |
| `0x975990` | Pointer to the model table: `int` count, then 16 bytes per model: `int` handle, 4 unused, pointer to the model. Sorted by handle |
| `0x625278` | Pointer to the same kind of table for preloaded models |
| `0x1c0910` | Lookup in such a table: `(table, handle)`, returns the pointer or 0 |
| `0x8F15A4` | Handle of the track's model |
| `0x8F15B8`, `0x8F15BC` | Number of pit stalls; their handles, one after the other (all looked at were 0 on the test track) |
| `0x8F28C8`, `0x8F28D0` | Number of `.lyt` objects; pointer to their handles |

A model has 6,416 bytes:

| Offset | Content |
| -----: | ------- |
| 0 | Path as given to the load call (a shape has its kind, such as `Sphere`) |
| 268 | 0 for `.edf` and `.hrc`, 1 for `.map` |
| 256, 260, 264 | For the sky and background pass: rotation in degrees, height, size (the last only for the background) |
| 272 | Flags: `0x20` sky pass (set by `0x297e10`), `0x40` background pass (set by `0x297ec0`), `0x80` faded, `0x100` hidden, `0x200` has a skin, `0x400` call 97 (no reader found), `0x2000` has vertex clips |
| 276, 280 | Handle of the parent model, its object number |
| 284 | Matrix; the position is at 296, 312 and 328 |
| 348 | Bounds, 6 `float` |
| 460, 472 | Centre and radius |
| 488, 492 | Level of detail drawn last, number of levels |
| 496 | Pointers to the levels, 8 bytes each, in the model itself: level *n* from 0 at 496 + 8 × *n* |
| 536, 544 | Number of textures, pointer to records of 72 bytes: `+0` pointer to the [texture](live-swaps.md#textures-in-memory), `+16` frame, `+32` own light (3 `float`), `+44` 1 after call 114, `+48` its u and v |
| 552, 560 | Number of clips, pointer to records of 152 bytes: `+0` name, `+100` frames, `+128` mode, `+132` position, `+140` weight, `+144` layer |
| 568 | Number of animation layers, 0 until call 135 |
| 604, 608 | Number of bone chains, pointer to records of 456 bytes: `+0` type, `+4` point, `+60` tip object, `+160` tip offset, `+172` first and `+272` last object |
| 616 | Alpha |
| 6400, 6404 | Views of calls 94 and 95 |

A level:

| Offset | Content |
| -----: | ------- |
| 16, 24 | Number of objects, pointer to them: 1,016 bytes each |
| 32, 40 | Number of materials, pointer to them: 56 bytes each, as in the [file](#scene) |

An object starts with its name:

| Offset | Content |
| -----: | ------- |
| 100 | Flags |
| 104 | Local matrix. For a box from 89, the matrix given there |
| 256 | World matrix |
| 672, 680 | Number of parts, pointer to them: 128 bytes each |

The flags of a texture are at `+100` of its struct, with the values from [Texture](#texture). Setting `0x2` there makes a loaded texture see-through, and the material colours can be changed in place (observed; the recipe that uses both is in [live-conditions.md](live-conditions.md#fading-the-sky)).

With one kart in a test session on the test track, the game had 71 models of its own (observed).

## Fading a model (96)

Observed on the test track with a kart and a cone: after call 96 alone, everything with a texture got darker instead of see-through, down to black at 0.15. A box from call 89 was right.

- The engine takes a part for see-through only by its texture's flag `0x2`, or, if it has no texture, by the model's alpha (`0x2ac430`). So a faded part with a texture is sorted among the solid ones, by texture and distance (`0x2ad9b0`). If it comes before the ground, it blends with the empty picture, and then hides the ground.
- With the last argument 0, faded parts don't write depth (`0x2ada70`), and the ground can cover them.

What works, for every part of the model (levels of detail: count at model `+492`, pointers from `+496`; nodes: count at `+16` and list at `+24` of a level, 1,016 bytes each; parts: count at `+672` and list at `+680` of a node, 128 bytes each; the model of a handle: `0x1c0910([0x975990], handle)`):

1. Set the bit `0x10` in the `int` at part `+8`. Parts with it are drawn after all other solid ones. No model had it set.
2. Add 10,000 to the `float` at part `+60`, the height of its middle, which only the sorting reads. Parts that share a texture are drawn together, the nearest first, so without this a faded kart next to a solid one with the same textures would be drawn with it.
3. Call 96 with 1 as the last argument.

To make it solid again, take back both and call 96 with alpha 1.

## Drawing order (97)

See-through parts (a texture with the flag `0x2`, or a faded model) are sorted by distance and drawn from far to near. Call 97 sets bit 0 at `+8` of each of the model's 128-byte part records. The comparison of the sort (`0x2ad9b0`) is the only reader found: marked parts come before all unmarked ones, whatever their distance. So anything see-through that isn't marked is drawn over the model, even from behind it. Trees and fences count too: they were drawn over a marked pane in front of them (observed). Two marked panes are not sorted from far to near either: the nearer one was drawn first, so the farther one lay over it (observed). Use 97 for a large pane that must not cover others, and for one at a time; it does nothing for solid models and nothing to shadows.

## Runtime check

Runtime check (2026-12-22, `release14`), with the probe on the test track, the kart standing at (-95.7, 0, -30) facing +x. The calls were sent with the probe's `engine` command. The first table comes from three sessions with screenshots; the second from two later sessions by another checker with the window minimized, so only from return values, memory and traces.

| Tried | Observed |
| ----- | -------- |
| 81 with `misc\objs\cone.edf`; with a file that doesn't exist | Handle 72 and 0; 0 as handle and 1. The table grew from 71 to 72 |
| 91, then 124 | The matrix had the position given. The cone, a hay bale and a marshal stood ahead of the kart where expected |
| 86, 87, 89 | Red sphere, blue cylinder, green box. A null matrix for 89 crashed the game |
| 129–133 on `flagman_right`, clip `waving` | The matrix of `Bip01 R Hand` differed at 0.25 and 0.75, and the marshal's pose changed. Setting the weight afterwards changed nothing |
| 83, a cone on `Bip01 Head` | 124 gave the same matrix for the cone and the head; the cone sat on the head. After 92 of the marshal the cone kept its matrix |
| 122 with 45 about y, 123 with 1 up, 96 with 0.5, on the hay bale | Turned towards +x, 1 m higher, see-through |
| 93; 112 with frame 2 on the marshal's flag | The cone was gone; the flag went from magenta to white |
| 113 with 3.0 | The marshal's clothes became about 1.6 times as bright; a cone in the sun didn't change |
| 110, 100, 105 on `w_plate` of a rear bumper | Red plate with the letters of the `.tga`. The same calls on a texture without `W_` returned 1 |
| 82 with `rbumperb`; with an unknown scene | Loaded; returned 1 |
| `to-pit` and `start` again | All models and matrices were still there |
| An own `.edf` (two objects, a texture with an extra frame, a named scene), `.pnt`, `.anm` and `.hrc`, by absolute path | Drawn with the expected shape, colours, frame and paint. The lid turned and rose as the clip says, blended between two frames. 158 changed the paint later |
| The own `.hrc` with a switch at 20, at 36 m and 96 m | Level 0 and level 1 (measure 14 and 38, computed from field of view 65 and radius 1.6). A shipped one with 0/5/10 went from 0 to 2 |

| Tried again or new | Observed |
| ------------------ | -------- |
| 81, 91, 124 on the cone; 82 with an unknown scene; 92 twice | As above; the second 92 returned 1 |
| 153 with the own `.edf`, 156, then 155 on the preload | New model, which stayed. A second 155 returned 1 |
| 159 and 161 with the own `.anm`, 133 with 0.55 | The lid stood at y 1.55, turned by 49.5° towards -x. 134 with 0.1 changed nothing |
| 114 with 0.25, 0.5 | Stored in the texture's record. The shift itself was not looked at |
| 94 and 95 with view 1 | Stored at 6400 and 6404 |
| 121 on a helmet's `visor`, 158 with `yellow.pnt` on the helmet (2026-12-23) | The visor was gone; the helmet yellow |
| 122 on the object of a hay bale with the angles for heading 40° and pitch 35°, beside a bale with that matrix through 90 | Turned alike, by eye |
| `.hrc` whose second level is missing | Returned 0; the game went on with that level selected |
| Chain `SROD_L` of the kart: matrix in memory against its target | The rod pointed at the target, 5 mm short |
| 140 on `SROD_L` with ±60, then ±180 | The rod's local rotation stopped at exactly 60° about x and z; then it was free again. 124 gave the same matrix all the time |
| 111 on a texture without `W_`; 136 on a model without 135 | Both crashed the game |
| Traces while driving | The game sends 114, 127, 138, 142, 143, 145, 147, 151 and 380–383 all the time, and never 139 or 140 |

Runtime check (2026-12-22, `release14`) of own `.edf` panels, with a fixed camera and two pictures compared pixel by pixel:

| Tried | Observed |
| ----- | -------- |
| Red pane, half see-through, 1 m in front of a blue one; then 97 on the red one | Where they overlap, the colour went from 111, 53, 82 to 82, 57, 112: blue now lies over red |
| Four such pairs side by side, in a second check: 97 on neither, on the red one in front, on the blue one behind, on both | Changed only where the pane in front was marked: with the red one, and with both. In both cases blue then lies over red |
| Panel with a texture named `MIRROR` | It shows the mirrored surroundings |
| `0x9770B8` at `1`, then the mirror turned | The mirror keeps its last picture. Back at `0`, 21 % of the panel changed |
| Kind 2 texture, plain grey, last `int` 0 and 1 | The same picture |
| Panel with a texture named `SCREEN_LIVE`, before and after 151 on it | Not drawn |

Not covered: models in the mirrors of a kart and in the replay, models with a skin or vertex clips written by hand, texture layers, chain types 2 to 4, and particles beyond the traces.

Statements marked observed that are not in these tables come from the runtime checks of [kart-models.md](kart-models.md), [world-drawing.md](world-drawing.md), [lifetimes.md](lifetimes.md), [live-conditions.md](live-conditions.md) and [live-swaps.md](live-swaps.md).

## Unknowns

- The last `int` of a kind 2 texture. It changed nothing on a plain grey texture; shine and bumps were not tried.
- Why an own model with a `SCREEN_LIVE` texture is not drawn. No stock `.map` or `.edf` has one to compare with.
