# Track files

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis (IDA Pro, Hex-Rays), the stock tracks in `tracks.pkz`, and [runtime checks](#runtime-check) with tracks written from scratch and two stock tracks.

What a track consists of, how to write one without PiBoSo's tools, and how to ask the running game about it. [`krpfiles.py`](../../crates/probe/track/krpfiles.py) writes both binary formats.

Statements without a mark were read from the code or from the files. "Observed" was seen in the running game, "inferred" is a conclusion.

## What a script can do with it

| Wish | Way |
| ---- | --- |
| Length of the lap | Engine call [315](#asking-the-running-game) |
| A distance along the lap → a point in the world, with heading and ground height | Engine call 312 |
| A point in the world → distance along the lap and offset from the centre line | Engine call 313 |
| Surface and height of the ground under a point | Engine call 314 |
| Rubber, marbles and wetness under a point | Function [`0x1e54f0`](#asking-the-running-game) |
| Shape of the centre line | Engine call 346, or `TrackCenterline` in [plugin-interface.md](plugin-interface.md) |
| Racing line | Engine calls [360–368](#racing-line-objects) |
| Finish line, splits, checkpoints, pit stalls, grid | [Race data](#race-data-in-memory) in memory |
| Query a track that isn't loaded | Load its `.trp` into world 3 with engine call [309](#other-calls) (observed) |
| Start the kart elsewhere | Write its pit stall in the race data (observed) |
| Move a split | Write its two end points in the server's race data (observed) |
| List the installed tracks | [Track list](#track-list) in memory |

## The folder

A track is the folder `tracks\<id>\` in `tracks.pkz` (a zip), or `mods\tracks\<id>\` in the user data folder (observed). Ids must be shorter than 32 characters. Its files are named after the id, unless given here:

| File | Content |
| ---- | ------- |
| [`.ini`](#ini) | Name, length, pictures, weather |
| [`.map`](#map) | What is drawn |
| [`.trp`](#trp) | What is driven on and crashed into, and the centre line. If it doesn't load, the game tries [`.trh`](#trh), a height map (no stock track has one) |
| [`.rdf`](#rdf) | Finish line, splits, checkpoints, pit stalls, starting grid |
| [`.amb`](#amb) | Sun, light and sky per weather |
| `.tsc` | Trackside cameras, see [camera.md](camera.md#tsc) |
| `.tga` | Picture for the menu, named in the `.ini` |
| [`.lyt`](#lyt-and-objects) | Objects such as cones, hay bales and tyres |
| [`.roc`](#roc) | Roofs that keep the rain off |
| [`.grv`, `.dfm`](#dynamic-surface-files) | Rubber and deformation to start with |
| [`bestline.tl`](#bestlinetl) | Racing line |
| [`marshals.cfg`](#marshalscfg) | Where the marshals stand |
| `.scr` | Moving objects: flags, turning things, animated textures, see [model-files.md](model-files.md#objects-on-a-track) |
| `stall.edf` | Model drawn at every pit stall |
| `line.tga` | Texture of the lines drawn along the start corridors. Without it, players who come [from a track that has one](server-scripting.md#a-track-without-linetga) crash |
| `.pnt`, `default.pnt` | Paint for the track model; which one depends on `[paint]` in the `.ini` |
| `.lgh`, `glow.cfg` | Lights and their glow, see [effects-and-weather.md](effects-and-weather.md). No stock track has them |
| `.ssc`, `.env` | [Looped sounds](game-sound.md#track-sounds-idssc) at fixed places and [reverb rooms](game-sound.md#reverb-idenv). No stock track has them |
| `<kart>\<name>.stp` | Setups that come with the track (`0x84c20`). No stock track has them |
| `.key` | Licence of a paid track on a server, up to 100 bytes (`0x96b70`, `0x96950`) |

The first seven are enough for a test session.

If the model in the `.map` has nodes named `Starting_LightR1_Off` to `Starting_LightR4_Off`, `Starting_LightG_Off`, `Pit_LightR_Off` and `Pit_LightG_Off`, the game uses them as start and pit lights (`0x176b0`).

### Layouts

A layout is a subfolder with an `.ini` of its own: `tracks\<id>\<layout>\<layout>.ini`. It counts as a track of its own in the [track list](#track-list).

| From the layout's folder | From the parent's folder |
| ------------------------ | ------------------------ |
| `.ini`, `.trp`/`.trh`, `.rdf`, `.tsc`, `.lyt`, `.grv`, `.dfm` (named after the layout), `bestline.tl`, `marshals.cfg` | `.map`, `.amb`, `.roc`, `.scr`, `.env`, `.lgh`, `glow.cfg`, `stall.edf`, `line.tga`, `.pnt` |

From its `.ini`, the game takes the names, `length`, the pictures and `[photo]`. Weather, altitude, `[paint]`, author and location come from the parent's `.ini` (`0x12830`, `0x96cf0`). Without `pic`, a layout takes the parent's picture.

## Conventions

- Metres, y up, left-handed: heading 0° is +z, 90° is +x. Blender's (x, y, z) becomes (x, z, y).
- `long` is the distance in metres from the start of the centre line, `lat` the distance to its right (left is negative).
- All numbers are 4-byte little-endian, `int` or `float`. A list is an `int` count followed by its items.
- Triangles wind differently in the two files. With the standard cross product, `(b - a) × (c - a)` points to the visible side in `.trp` and away from it in `.map`.

A reader built from the layouts below consumes all 14 stock `.trp`, 9 `.map`, 5 `.grv` and 13 `bestline.tl` to the last byte.

## `.trp`

Loaded by `0x256850`.

| Part | Content |
| ---- | ------- |
| Magic | `TRP\0` |
| Header | centre line start x, z, heading in degrees; its length; bounds (min x, y, z, max x, y, z; in `ring_kartbahn` 2 m lower and 20 m higher than the ground) |
| Materials | list, 52 bytes each, see [below](#materials-and-bumps) |
| Centre line | list of segments, 60 bytes each, see below |
| Ground | list of vertices (x, y, z); list of triangles (three indices); one `int` surface per triangle; one `int` area per triangle |
| Walls | list of vertices; list of triangles; one `int` wall type per triangle |
| Tree | list of nodes over the ground triangles, 40 bytes each, see below |
| Trailers | see [below](#trailers) |

A **segment**: `int` type (`0` straight, `1` curve), length, radius (`0` for a straight, positive to the right, negative to the left), sweep in degrees (always positive), height of the centre line at the segment's end, distance at its start, and a 3×3 matrix `cos θ, sin θ, x, -sin θ, cos θ, z, 0, 0, 1` for its start point and heading θ. The end heights of all 468 stock segments match the ground there to less than a millimetre. The game uses them only to choose the right level where a track crosses itself.

A **tree node**: bounds (6 floats), first triangle, triangle count, child, child. Children count from 1, `0` is none. Every leaf holds one triangle, and the triangles are stored in the order of the leaves.

### Materials and bumps

A material has a 16-byte name and nine floats. It makes the ground uneven without triangles:

- Four pairs of amplitude and wavelength in metres. The bump at (x, z) is the sum of amplitude × smooth noise(x / wavelength, z / wavelength), added to the triangle's height (`0x25a3f0`, called by `0x25a490`). The noise is the same on every start.
- A ninth float. No code that reads it was found.

The game looks up the materials by name, and each surface has a fixed one. Surfaces above 9 have none, so no bumps:

| Material | Surfaces | Amplitudes at 2, 5, 10, 35 m | Ninth float |
| -------- | -------- | ---------------------------- | ----------- |
| `asphalt` | 0, 1, 2, 8 | 1.25, 2.5, 5, 0 mm | 0 |
| `concrete` | 3 | the same | 0 |
| `kerb` | 6 | the same | 0 |
| `grass` | 4, 9 | three times that | −0.02 |
| `soil` | 7 | three times that | −0.02 |
| `sand` | 5 | six times that | −0.04 |

All stock tracks have these values. A track can bring others, for a bumpy or a perfectly flat one. The surface decides about grip, not the material; for that see [physics.md](physics.md#surfaces).

### Surfaces

The number also picks the tyre's grip: it is the section of the `.tyre` file, here in the column "Section" (`0x2224d0`). For the values see [physics.md](physics.md#surfaces).

| Value | Name prefix in the 3D file | Section | Material reported to plugins |
| ----- | -------------------------- | ------- | ---------------------------- |
| 0 | `TRKASPH` | `asphalt1` | 1 |
| 1 | `TRKBASPH` | `asphalt2`, 0.01 less grip than `asphalt1` with the stock tyres | 1 |
| 2 | `TRKCASPH` | `asphalt3`, 0.01 less again | 1 |
| 3 | `TRKCONC` | `concrete` | 4 |
| 4 | `TRKGRAS` | `grass` | 5 |
| 5 | `TRKSAND` | `sand` | 6 |
| 6 | `TRKKERB` | `kerb` | 7 |
| 7 | `TRKSOIL` | `soil` | 8 |
| 8 | `TRKLINE` | `paint` | 1 |
| 9 | `TRKTURF` | `artificial turf`; no stock track uses it | 10 |

- There are sections for four more: `10` `soft soil`, `11` `compact soil`, `12` `gravel`, `13` `rock`. No stock track uses them, and no stock tyre has values for them. The loader takes any value, and 314 gives it back (observed with `12`).
- The last column is the wheel material of [`RunTelemetry`](plugin-interface.md#runtelemetry-data-176-bytes): surface + 1, except that engine call 512 (`0x1de480`) turns the asphalts and paint into 0 first. To tell them apart, use engine call 314 or the wheel's surface in the vehicle (`kart+0x25B80`, see [effects-and-weather.md](effects-and-weather.md)). `1` and `4`–`8` were observed.
- Where two triangles lie on top of each other at the same height, the test track's special surfaces win over the asphalt (observed).

### Areas

The area of a triangle says which line it belongs to. The game uses it when it looks up rubber, marbles and wetness under a point (`0x1e54f0` → `0x254ca0`), and takes the nearest line that the area allows. Engine call 313 ignores it and always answers for the centre line (observed).

| Area | Meaning |
| ---- | ------- |
| 0 | The track |
| 1–3 | Line 1, the pit lane |
| 4 | Next to the track (grass and the like). Counts for every line |
| 5 | Line 2 |
| 6 | Line 3 |

If the file lacks that line, the area counts for the track. All seven were observed, with and without the lines. Stock tracks use `0`–`4`. The names `PIT_`, `PITIN_`, `PITOUT_` and `OFF_` in the 3D files belong to them (inferred).

### Wall types

The type decides how a wall bounces and rubs (`0x1e7420`, numbers in [physics.md](physics.md#collisions)) and [what a hit sounds like](game-sound.md#impacts):

| Value | What it is | Collision class | Sound set |
| ----- | ---------- | --------------- | --------- |
| 0 | concrete | 1 | `concrete` |
| 1 | armco (inferred) | 5 | `armco` |
| 2 | tyres, the bounciest | 6 | `tyreswall` |
| 3 | wire fence | 7 | `wirefence` |
| 4 | hay bales | 8 | `armco` |
| 5 | plastic | 9 | `armco` |

- The game has no names for the walls of a track. `0`, `2`, `4` and `5` are what it makes of the [object materials](#lyt-and-objects) `concrete`, `tire`, `haybale` and `plastic` (`0x1e3a60`). `3` is what stock tracks use for their fences: on all six main tracks that have such walls the `.map` draws fence textures there (`fence_square`, `ck_fence` and the like), and most are 1 to 3 m high. `1` follows from its sound set.
- Name prefixes in the 3D files are `CONC`, `ARMC`, `TYRE`, `WIRE`, `HAYB` and `PLAS`; that they belong to the values in this order is inferred.
- Stock tracks use `0`, `2`, `3` and `5`. Only `0` was driven into.

### Trailers

Each ends in a 4-byte tag and an `int`, its size with these 8 bytes. The loader reads them from the end of the file backwards. All are optional; every stock file has only the first. A file without any still loads and answers all queries, but has no grid and so no rubber (observed).

| Order from the end | Tag | Content |
| ------------------ | --- | ------- |
| 1 | `EXT\0` | Limits of the track: leftmost and rightmost `lat`, then a list of (left, right), one per started 1.8 m of the centre line |
| 2 | `EXT\0` | Three more lines: pit lane (1), and two others (2, 3; inferred: pit entry and exit). Each is an `int` (`0` for none), x, z, heading and a list of segments. Then limits for each of the three |
| 3 | `EX3\0` | List of soft blocks, 56 bytes each: material, softness, size, position, up and forward direction. They work like [soft objects](#lyt-and-objects) and share their list |

The limits also size the [grids](#dynamic-surface-files) for rubber and wetness: rows = entries in the list, columns = (right − left) / 0.3 m, rounded up, + 2.

## `.trh`

A height map instead of ground triangles, loaded by `0x257140`. The layout was checked with a file written from scratch.

| Part | Content |
| ---- | ------- |
| Magic | `TRH\0` |
| Heights | samples in x and in z (two `int`), then one 16-bit signed integer each, x fastest |
| Size | size x, height range, size z, lowest x, y, z |
| Surfaces | list of layers: surface (`int`), thickness in metres, mask width and height (`int`), mask |
| Areas | list of layers: area (`int`), mask width and height, mask |
| The rest | the same as in a `.trp`, from the header to the tree. Then the limits of the centre line without tag and size, then the optional trailers 2 and 3 |

- Height = lowest y + (value + 32,768) / 65,535 × range, interpolated between the samples.
- A mask has one byte per point, 0 to 255, and covers the whole height map. Without one (sizes `0`), a layer is everywhere.
- **Surface:** the last layer lies on top. Thickness × mask gives its depth, and the first layer from the top with more than 1 cm counts, adding up the thinner ones above it. The first in the list is the ground below them all. Without any layer it is `7`, soil.
- **Area:** from the last layer down, the first one with more than half of what is left, otherwise the strongest.
- The [deformation](#dynamic-surface-files) digs through the layers, so the surface can change while driving (read, not tried).
- The height map gets no bumps. It can have ground triangles as well. The queries read the first tree node without a check, so put at least one triangle in, anywhere outside (inferred).

## `.map`

Loaded by `0x28a850`. Without the magic, the loader tries `MP2\0` followed by an `int` version of at least 288 (`0x28a5c0`). No stock track has that. It never tries `.edf`: the file's extension decides between the two (`0x28cc20`).

| Part | Content |
| ---- | ------- |
| Magic | `MAP\0` |
| Materials | list, 56 bytes each: `int` flag (`0` or `1`; with `1`, half the diffuse colour is added to the ambient one, on tree walls and the like), ambient and diffuse colour (three floats each), four `0`, three texture numbers from 1 (`0` for none): base, second (tyre marks, shadows) and third (puddles). Inferred: one per UV set |
| Scene | [mesh](#mesh-and-tree) with three UV sets, then its tree |
| Textures | list of [textures](#texture), each followed by a list of extra ones (56 bytes and a texture; empty in every stock track) |
| [Grass](#grass) | list, `0`–`2` entries in stock tracks |
| Shadow casters | list of vertices (x, y, z), then their UVs (2 floats each); list of triangles; list of shadow textures (width, height, size, data); tree |
| Ground | list of vertices; list of triangles; list of nodes: bounds, child, child, triangle count, first triangle |
| Reflections | [mesh](#mesh-and-tree) with two UV sets, then its tree: the standing objects with y negated, normals and winding kept. The unchecked read of its tree is in `0x2b1310` |
| [Shade](#shade) | 12 values, a list of nodes, an `int`, and a sized block. All may be `0` |
| [Trailer](#road-mesh) | optional, ends in `EXT\0` and its size, as in `.trp` |

**No tree may be empty.** The drawing code reads the first node of the shadow tree (`0x2ad5d0` → `0x2ad140`) and of the reflection tree (`0x2b1310` → `0x2ac4d0`) without looking at the count. An empty shadow tree crashed the game at `0x2ac2d1`, but only after three runs without trouble, so a track that loads is not yet a track that works.

### Mesh and tree

- **Mesh:** `int` vertex count, then one array after the other: position (3 floats), UV sets (2 each), colour (4), normal (3), tangent (4). Then the list of triangles.
- **Tree:** list of nodes: bounds (6 floats), child, child, triangle count, first triangle, then a list of parts. A part is one draw call: `0`, material (from 0), first triangle, triangle count, first vertex, vertex count. In the shadow tree a part has five values: shadow texture (from 1, `0` for none), first triangle, triangle count, first vertex, vertex count.
- Indices are absolute. One node with every part is enough for a small track.

### Texture

Read by `0x288160`. For the flags, the pixel formats and the extra maps see also [model-files.md](model-files.md#texture).

1. Name (100 bytes), flags, width, height, 16-byte key (inferred: a hash; the game reuses a loaded texture with the same name and key), number of extra frames, a 16-byte key per extra frame.
2. The pixels, once per frame: `int` size of what follows, format (`0` RGBA, `1` RGB), `0`, and the raw deflate stream (no zlib header).
3. `int`: `0`, or `1`/`2` for a block with more maps:

| Part, each after an `int` that is `0` if it is missing | Content |
| ------------------------------------------------------ | ------- |
| Specular | three floats; optionally a map; optionally a second map (`1` or `2` for its kind, with one sized block of pixels) |
| Reflection | one float, optionally a map |
| Bumps | one float and a map |
| Only in block `2` | three floats; then one more switch |

The names are inferred. A map is laid out like a texture without flags; specular and reflection maps have frames only in block `2`, bump maps always.

### Grass

Blades drawn on the fly on the listed triangles, up to a distance that depends on their height (read by `0x2bf590`, drawn by `0x2c0090`). An entry:

| Part | Content |
| ---- | ------- |
| Triangles | list, 68 bytes each: three points; u of the three corners, then v; two random seeds |
| Tree | list of nodes, 40 bytes each |
| Density | blades per m² |
| Height | least height and random extra, in metres |
| Width | least width and random extra, in metres |
| Texture | width, height, size, data. Four kinds of blade side by side |
| Colours | width, height, then RGBA pixels that tint the blades. `0`, `0` for none |
| Mask | width, height, then one byte per pixel: the share of blades that grow. `0`, `0` for none |

Stock tracks have lawn (25 or 50 blades per m², 5–22 cm high) and plants (0.03 or 0.1 per m², 40–60 cm). Only `zuera` has a mask.

### Shade

An octree that says how much each spot lies in the shade of the scenery. The game looks up the value at a kart or other moving object and multiplies the sunlight on it with 1 − value (`0x282450`, `0x2ada70`).

| Part | Content |
| ---- | ------- |
| 12 values | least x, y, z; greatest x, y, z; cells per leaf in x, y, z (`int`; 8, 2, 8 in every stock file); size of a cell in metres (1, 2, 1) |
| Nodes | list, 32 bytes each: eight child numbers from 1, `0` for none. In the child's index, bit 0 is the upper half in x, bit 1 in y, bit 2 in z |
| `int` | number of the root, from 1 |
| Data | size in bytes, then the leaves |

If a node's first `int` has bit `0x1000000`, the node is a leaf, and the lower 24 bits are the offset of its data. Leaf data is run-length encoded, x fastest, then y, then z. In each control byte the low 7 bits + 1 are the length of the run. With the high bit set one value follows for the whole run, otherwise one per cell. 255 is full shade.

All 8 stock trees could be walked to the last leaf, six levels deep. `ring_kartbahn` has none.

### Road mesh

The trailer is the road once more, as a [mesh](#mesh-and-tree) with three UV sets, followed by two `int` per triangle: `3` in every stock file, and the material (inferred). Engine call 141 (`0x29b7c0`) cuts it along the centre line, to draw rubber and wetness on it.

## Text files

They use the game's usual format: `key = value`, sections in `[ ]` in the `.ini`, blocks in `{ }` elsewhere. Below, `a/b` is `b` in the block `a`, and `N` counts from 0 unless noted.

### `.ini`

Read by `0x12830` for the list of tracks, and once more by the server for the weather.

| Key | Meaning |
| --- | ------- |
| `[info] name`, `short_name`, `length` | Required |
| `[info] altitude` | Shown to the player; default `0`. For the air density the game reads `[track] altitude`, which no stock track has, so they all count as sea level (observed on `essay`, see [effects-and-weather.md](effects-and-weather.md#how-the-server-makes-the-weather)) |
| `[ui] pic` | Picture; required, except in layouts |
| `[ui] pic_info`, `author`, `location` | Optional |
| `[data] code` | Read, but not used |
| `[paint] testing`, `race` | Name of the `.pnt` for test sessions and for races |
| `[weather] …` | `cloudy_prob`, `rainy_prob`, `air_temp_base`, `air_temp_range`, `wind_speed_base`, `wind_speed_range`, `wind_temp_range`, `wind_direction`; used only with realistic weather, see [effects-and-weather.md](effects-and-weather.md#how-the-server-makes-the-weather). `wind_temp_range` is the wind's range too, but for the later sessions of a race event (`0x97360`, `0x97950`), so set both the same. Stock tracks have only the first two. `rainy_prob = 1` makes it rain (observed) |
| `[photo] long`, `lat`, `angle` | Where the kart stands on the photo screen (`0xb9180`) |

### `.rdf`

Read by `0x139f10`. What the game does with the lines is in [sessions.md](sessions.md#laps).

| Key | Meaning |
| --- | ------- |
| `finish_line/long`, `left`, `right` | The finish line: its distance, and the `lat` of its two ends |
| `speedtrap_line/…` | The same for the speed trap |
| `split1/…`, `split2/…` | The two splits. Numbers start at 1. A lap needs both and the speed trap, otherwise it doesn't count in a race and has the time 0 elsewhere (`0x12ef00`) |
| `num_checkpoints`, `checkpointN/long`, `left`, `right`, `penalty` | Lines the kart must cross on every lap; missing one makes the lap invalid. In a race the lap still counts, and the penalties of the missed lines, in seconds, are added up (`0x12d2f0`) and rounded up (observed). A kart that already has five penalties is disqualified instead (`0x134830`, `0x12fb40`). Outside a race the lap gets the time 0 (`0x12ef00`, observed) |
| `pit_lane/numstalls`, `pit_lane/start_stallN/long`, `lat`, `angle` | Pit stalls, up to 50; `angle` in degrees to the right of the centre line's heading (observed) |
| `starting_grid/numstalls`, `starting_grid/stallN/long`, `lat` | Starting grid, up to 50 |
| `corridor0`, `corridor1`, `corridors_length` | `lat` of the two lanes for a [rolling start](sessions.md#rolling-start), `corridor0` for even grid positions (counted from 0) and `corridor1` for odd ones (`0x149b00`), and their length, default 70 m; no stock track sets it. The game draws lines 1.25 m to both sides of each, from the finish line backwards |
| `pit_in/long`, `left`, `right`, `pit_out/…` | Loaded and part of the checksum of the race data. No other use was found, and no stock track has them |

The server's loader doesn't check the numbers of stalls and checkpoints (there is room for 50 each). More would overwrite what follows.

**Not read by the game**, though every stock file has them: `line`, `checkpointN/start`, `starting_grid/stallN/angle` (the karts always face along the track), and all the other keys in `pit_lane` and `starting_grid`: `starttype`, `startstartlong`, `startposx`, `numstallsperrow`, `rowspacing` and so on. They are inferred to be the settings from which an editor made the stalls.

A test session uses pit stall 0, however far from the centre line (tried up to 95 m).

### `.amb`

Where each value goes is in [rendering.md](rendering.md#where-the-values-come-from-amb).

`sun_position/x`, `y`, `z`; `background` (a model) with `background_rot`, `background_height`, `background_size`; and per weather `clear`, `cloudy`, `rainy`:

| Key | Meaning |
| --- | ------- |
| `ambient/red`, `green`, `blue`, `sun_color/…`, `sky_color/…` | Colours, `0`–`1` and a little more |
| `fog/density`, `red`, `green`, `blue` | Fog |
| `sky`, `sky2`, `sky3` | Models of the sky; the game picks one at random. `*` at the start means `misc\skies\`, as in `*clearsky.edf` |
| `sky_rot`, `sky_height`, `sky2_rot` … | Rotation and height of each |

### `.lyt` and objects

`objN/name`, `objN/pos/x`, `y`, `z`, `objN/rot/x`, `y`, `z`. The game doesn't read `pos_x`, `pos_y`, `pos_z` and `rot_y`, which the stock files have as well.

The names come from `misc\objs\objs.cfg`: `cone`, `haybale red`, `haybale white`, `tyre`, `tyre red`, `tyre white`, `tyre stack`, `tyre stack red`, `tyre stack white`, `marshal 1`, `marshal 2`, `marshal 3 l`, `marshal 3 r`, `plastic barrier red`, `plastic barrier white`, `tyrewall`. A track can add its own in the `.lyt`, up to 50 kinds in all. One with the name of a stock object replaces it.

| Key | Meaning |
| --- | ------- |
| `customobjN/name`, `model` | Name, and model in the track's folder (the parent's, for a layout) |
| `customobjN/coll/box0`, `box1` | Up to two collision boxes: width, height, length |
| `customobjN/material` | `concrete`, `tire`, `haybale` or `plastic`: the [wall type](#wall-types) `0`, `2`, `4` or `5`. Anything else counts as `concrete` |
| `customobjN/soft` | See below; default `0` |

`objs.cfg` has the same keys, as `objN/…`. No stock track has custom objects. An `objN` with an unknown name ends the list for the collisions (observed), while drawing only skips it.

All objects stay where they are (`0x1e45a0`):

- `soft = 0`: a solid box.
- `soft = 1`, `2`, `3`: a volume that karts drive through and that brakes them with (3 − 2s) × 150 × area × speed², where s is `0`, `0.5` or `1` (`0x1d52f0`). `1` brakes three times as much as `3` (observed). It uses only the last of its boxes. Of the stock objects only the cone is soft, with `2`. How to move one or make one in memory is in [physics-worlds.md](physics-worlds.md#track-objects).
- Without a box, like the marshals: nothing to hit.

### `.roc`

`occluderN/pos/x`, `y`, `z`, `rot`, `size/x`, `size/z`; up to 50. Below such a rectangle the ground counts as dry (`0x1e52d0`), see [physics-worlds.md](physics-worlds.md#occluders).

### `marshals.cfg`

`flagman/pos/x`, `y`, `z`, `flagman/long`, and the same for `marshalN`, up to 100. The game picks the model for the left or the right side of the track itself.

### `bestline.tl`

`TL \0`, then a list of points (`long`, `lat`). A positive `lat` is to the right of the centre line: in all 13 stock tracks the line lies at 0.9 to 2.6 m on average in right-hand bends with a radius below 30 m, and at −1.5 to −3.3 m in left-hand ones (worked out from the files). Stock files have a point every 4 m. The line through them has a length of its own, which engine call 365 returns.

### Dynamic surface files

| File | Magic | Then |
| ---- | ----- | ---- |
| `.grv` rubber | `GRV\0` | rows, columns, one `int` per cell, 0 to 2³¹ − 1 |
| `.mrb` marbles (loose rubber beside the line) | `MRB\0` | the same |
| `.wet` wetness | `WET\0` | wetness off the grid, then the same |
| `.dfm` deformation | `DFM\0` | two sizes and one `int` per cell; only for height maps |

From the track's folder, the game loads only `.grv` and `.dfm` (`0x0a8de0`). `.mrb` and `.wet` come from saved races, `.mrb` also from the last test session, see [effects-and-weather.md](effects-and-weather.md#engine-calls).

Rows and columns must be those of the [track's limits](#trailers), otherwise the game ignores the file. That happens to the stock `lonato.grv`: it has 659 rows, the track 660, so Lonato starts without rubber, while Genk's file is loaded (both observed).

## Asking the running game

Engine calls, on a physics world from `1` to `3`. World 1 is the local kart's; world 2 has the same track in a test session (observed). `float` arguments are sent as `double`. The calls return `0` when they worked and `1` when there is nothing there; the output means nothing then.

| Id | Engine function | Arguments | Result |
| -- | --------------- | --------- | ------ |
| 312 | `0x1e56c0` | `(world, line, long, lat, out 60 bytes)` | [Point](#point) at a distance. `line`: `0` centre line, `1` pit lane, `2`, `3`. On a closed line `long` wraps around. The height is without bumps |
| 313 | `0x1e5700` | `(world, x, z, y, out long, out lat)` | Nearest place on the centre line, whatever the [area](#areas). `1` if there is no ground at (x, z). `y` matters only where the track crosses itself |
| 314 | `0x1e5670` | `(world, x, z, y, out 72 bytes)` | [Point](#point) on the ground: the highest ground that is not more than 0.5 m above `y`, with bumps |
| 315 | `0x1e5770` | `(world, out)` | Length of the centre line |
| 316 | `0x1e57a0` | `(world, out 3 floats, out 3 floats)` | Bounds |
| 346 | `0x1e61b0` | `(world, line, out count, out pointer, out left, out right, out columns, out rows, out rows per block)` | The line's segments, 28 bytes each and all `float`: type, length, radius, heading, x, z, height at the end (`0x2521b0` copies the file's value; `TrackCenterline` hands out the same segments); its limits; the size of its grid. The memory belongs to the engine |
| 347 | `0x1e6230` | `(world, line, out columns, out rows, out 4, out rows per block)` | Size of the line's grid |
| 370 | `0x1e6300` | `(world, out count, out 24 bytes each)` | Occluders: x, y, z, rotation, size x, size z |

Mind the order **x, z, y** in 313 and 314.

### Point

| Offset | Content |
| ------ | ------- |
| `0x00` | x, y, z |
| `0x0C` | normal of the ground |
| `0x18` | [surface](#surfaces) (`int`) |
| `0x1C` | [area](#areas) (`int`) |
| `0x20` | `1` on a height map (observed) |
| `0x24`, `0x28`, `0x2C` | rubber, marbles, wetness, `0`–`1`; only from `0x1e54f0` |
| `0x30` | direction (x, 0, z); only from 312. It is the centre line's, even if another line was asked for |
| `0x3C` | line, `0`–`3`; only from `0x1e54f0` |
| `0x40`, `0x44` | `long`, `lat` on that line; only from `0x1e54f0` |

For rubber, marbles and wetness call the function `0x1e54f0(world pointer, x, z, y, 0, out 72 bytes)` with real `float`s; engine call 314 passes `1` instead of `0`, which leaves these fields at `0`. The world pointer is `0x95A0A0 + 0x6160 × (world − 1)`.

### Other calls

| Id | Arguments | What it does |
| -- | --------- | ------------ |
| 309 | `(world, .trp or .trh, .grv, .mrb, .wet, .dfm, .lyt, objs.cfg, .roc, int, int, .key)` | Loads a track into a world (`0x1e45a0`). Files may be null, and absolute paths work, so a script can load any track file into world 3, which normally holds only a flat plane, and query it (observed; 311 first) |
| 310 | `(world, pointer, pointer)` | Replaces the track by a plane (`0x1e51a0`) |
| 311 | `(world)` | Unloads it |
| 324, 325; 334, 335; 344; 355, 356 | `(world, file)` | Save and load `.grv`; `.mrb`; save `.wet`; save and load `.dfm` |
| 348 | `(world, out samples x, out samples z, out 4, out block x, out block z)` | Size of the height map, `0` without one |
| 358 | `(world, out, out, out)` | Sums over the track's data (inferred: to compare tracks online) |
| 359 | `(world, out bytes, out size)` | Content of the `.key` |
| 373, 374 | `(world, count, 28 bytes each)`; `(world, one int per box)` | Boxes, 1.5 × 1.6 × 2.4 m, one at every pit stall (`0x87260`, from the list at `0x5BC618`), and which of them are solid. The game makes one solid while a kart is parked there (inferred) |
| 371, 372 | `(world, count, 28 bytes each)`; `(world, int)` | A second set of boxes, made solid all at once. No caller. A script can use them (observed), but they go with the track; see [lifetimes.md](lifetimes.md#what-goes-stale) |
| 375 | `(world, out)` | Hash of the world's state (inferred). No caller |

317–323, 326–333, 336–343, 345, 349–354 and 357 change and copy the dynamic surface; see [physics.md](physics.md#track-state) and [effects-and-weather.md](effects-and-weather.md).

### Racing line objects

The engine holds up to 100 lines. The game keeps two: the handle at `0x8F1690` is the best line, the one at `0x8F168C` the centre line. Without a `bestline.tl` both are the centre line (observed).

The points can be read without a call: the pointer at `0x96C4E0 + 8 * (handle - 1)` leads to the number of points (`int`, `+0`), a pointer to them (`+8`), each `long` and `lat`, and the length (`float`, `+0x10`). On `essay` all 303 points were those of the file (observed). When the track is freed the pointer is `0`, but the game's handle stays (read).

| Id | Arguments | Result |
| -- | --------- | ------ |
| 360 | `(world, out handle, .tl file, make if missing, int)` | Makes a line. If the file is missing and the fourth argument is `1`, it follows the centre line. The last argument must be `0`, or 363 and 364 have no pieces. With `0` as fourth argument and a missing file it returns `1` and handle `0`, but keeps one of the 100 places, which then points to freed memory (observed, `0x24fff0`). So pass `1`, or check the file first; see [lifetimes.md](lifetimes.md#how-handles-work) |
| 361 | `(handle, long, out)` | `lat` of the line there |
| 362 | `(handle)` | Frees it |
| 363 | `(handle, x, z, out index, out 20 bytes)` | Nearest piece of the line: type (`1` curve), length, radius (negative to the left), `0`, distance within it |
| 364 | `(handle, index, out next index, out 16 bytes)` | The piece after it, for example to look ahead for the next corner |
| 365 | `(handle, out)` | Length of the line |
| 366 | `(handle, distance, out 3 floats)` | Point at a distance along it |
| 367, 368 | `(handle, out count)`; `(handle, out points, out closed)` | All points, one every 0.5 m for a centre line |

### Race data in memory

The content of the `.rdf` lies in two structs with the same layout. The one at `0x572410` belongs to the server part of the game, which takes the times; the one at `0x5BC1A0` to the client. In a test session both are in the same process.

| Offset | Content |
| ------ | ------- |
| `0x38C` | Length of the track (`float`) |
| `0x394` | Finish line, 36 bytes: `long`, `left`, `right`, left end (x, y, z), right end (x, y, z) |
| `0x3B8` | Splits 1 and 2, 36 bytes each |
| `0x400` | Speed trap, 36 bytes |
| `0x424`, `0x428`, `0x42C` | Start corridors: two `lat`, length |
| `0x430`, `0x454` | `pit_in`, `pit_out`, 36 bytes each |
| `0x478`, `0x47C` | Number of pit stalls; the stalls, 72 bytes each: `long`, `lat`, `angle`, four corners, direction |
| `0x128C`, `0x1290` | Starting grid, the same way |
| `0x20A0`, `0x20A4` | Number of checkpoints; 40 bytes each: a line as above, then the penalty |

- The client's copy has world points for the finish line and the pit stalls, also on somebody else's server, but not for the other lines, and no checkpoints (observed).
- The game times a kart when it crosses the line between the two world points, going forward (`0x14bf20`). So the points at `+0x0C` and `+0x18` of a line in the server's copy count, not its `long`: after writing them for split 1, `RunSplit` came at the new place (observed).
- The kart starts from the client's copy. After writing `long`, `lat` and `angle` of its stall, the next start was there, with that angle (observed).
- Up to 50 stalls, grid places and checkpoints fit.
- `0x146730(kart id, out 3 floats)` gives a kart's pit stall as `long`, `lat`, `angle`. The kart id is the one in `RaceAddEntry`; it was `2` in a test session (observed).

These are changes for test sessions and one's own server. Against others the server has its own copy, and it decides.

### Track list

`0x950158` points to the list, `0x8F1554` holds the number of tracks, layouts included. A record has 1,204 bytes:

| Offset | Content |
| ------ | ------- |
| 0, 32, 96 | id, name, short name (text) |
| 160, 164 | length, altitude (`float`) |
| 168, 428 | picture, info picture |
| 688, 752 | author, location |
| 816 | layout id, empty for the main track |
| 848, 880 | group folder, root folder (both empty for stock tracks) |
| 1140, 1172 | paint for tests, for races |

- Tracks may lie one folder deeper, `tracks\<group>\<id>\` (`0x13520`).
- The list is sorted by name. The stock tracks are read first, and a mod with the id and layout of one replaces it.
- A picture that a layout takes from its parent starts with `*`.

### Track in a physics world

At world `+0xCE8`; `0x95AD88` for world 1. For the grids see [effects-and-weather.md](effects-and-weather.md).

| Offset | Content |
| ------ | ------- |
| 0 | `1` for a `.trp`, `2` for a height map |
| 4, 8 | materials: number, pointer (60 bytes each) |
| 16 | material + 1 for each surface, 15 `int` |
| 80, 128, 176, 224 | the four lines: number of segments `+4`, pointer `+8` (96 bytes each), x, z, heading `+16`, length `+28`, `1` if not closed `+32` |
| 272 | bounds |
| 1504–1544 | ground |
| 1552–1584 | walls |
| 1592, 1600 | tree over the ground: number of nodes, pointer |
| 1856, 1860, 1864, 1872 | height map: samples in x and z, pointer to them as loaded, pointer to the copy in use |
| 1880–1900 | its size x, size z, height range, lowest x, y, z |
| 2048, 2056 | soft blocks: number, pointer (232 bytes each) |

## Runtime check

Runtime check (2026-12-22, `release14`), with the test track from [`crates/probe/track`](../../crates/probe/track/build_track.py) and the probe (see [launch.md](launch.md#runtime-check)):

- **Placement.** The kart stood where the `.rdf` put it, facing +x, and the coloured walls were on the expected sides.
- **Ground.** On the 2 m high ramp the kart's y was 2.00 m above its y on the flat.
- **Walls.** The kart hit the wall at x = 200 at 33 m/s and was thrown back.
- **Surfaces.** Driving over the pads changed the wheel materials at the pads' edges, to the values above.
- **Timing.** On a full lap, `RunSplit` came at 250 m and 400 m and `RunLap` at 60 m, where the `.rdf` has the lines.
- **Rain.** One run with `rainy_prob = 1` showed drops on the visor and did not crash.

A second check (2026-12-22, `release14`) on `krptest`, `lonato` and `genk`. The expected values were worked out beforehand from the files:

- **Length and bounds.** 315 and 316 returned the values in the `.trp`.
- **312 and 313.** Five distances on `krptest` and `lonato` gave the expected points and headings, `long` past the end wrapped, and three points turned back into their distances. Line 1 returned `1` on the test track, as did 313 outside the ground.
- **314.** It named the right surface on all six pads and on a patch of surface 2 on `lonato`. The height was up to 4.4 mm off the triangle's, within what the bumps allow. On the ramp it gave 2.00 m for `y` = 3 and `1` for `y` = 0.
- **Lines.** On `lonato` the best line's `lat` matched the file at two points; its length is 1,158.4 m, the centre line's 1,187.2 m.
- **Rubber.** The grid had Genk's file value for value, and only `0` at the place checked on Lonato.
- **Split moved.** With its points moved from 250 m to x = 0, `RunSplit` came between x = −3.1 and 0.7.
- **Pit stall moved.** With `long` 100, `lat` 2, `angle` 45 the kart started at (−0.5, −31.5), facing 135°: 0.7 m behind the point (0, −32), as at its normal stall.

A third, independent check (2026-12-22, `release14`) on `krptest` and with files written for it. They were loaded into world 3 while the kart stood in world 1 (the function `0x1e45a0` of engine call 309), and the expected values were written down first:

- **Repeated.** 315, 316, 312, 313, 314 on a pad and on the ramp, and the race data gave the expected values again. At one place 312 gave a height of exactly 0, 314 one 0.1 mm higher: the bump.
- **Lines and areas.** A track with a pit lane and lines 2 and 3, and one 20 m tile for each area 0–6: `0x1e54f0` answered for the lines 0, 1, 1, 1, 1, 2, 3 with the right `lat`. Without the extra lines it was line 0 on every tile.
- **No trailer.** 312, 313, 314 and `0x1e54f0` worked; rubber was `0`.
- **Height map.** Of 5 × 3 samples with two surface and two area layers, 314 gave the expected height at five places, and the expected surface and area at each, two of them close to a mask's edge.
- **Soft objects.** A custom box of 6 × 3 × 10 m from a `.lyt`, loaded into world 1, which the kart hit at 20 m/s. At full throttle it went on through it at 1.36 m/s with `soft = 1` and at 2.38 m/s with `soft = 3`. With drag three times as strong, the ratio should be √3 = 1.73; it was 1.75.
- **Moved again.** In the same run the pit stall was moved to `long` 50, and the kart started at x = −50.6. Split 1 was moved to x = 10, and `RunSplit` came at x = 9.5.
- **Crash.** With the track of world 1 replaced like this, going back to the pit crashed the game.

Not covered: 371–374, driving into walls of types other than `0`, deformation, the shade values, how anything looks, and anything online.

## Unknowns

- What the ninth float of a `.trp` material does.
- What lines 2 and 3 are for (inferred: pit entry and exit), and what `pit_in` and `pit_out` were meant for.
- Whether wall type `1` is really armco: no stock track has such a wall.
- The names of the extra maps of a `.map` texture.
- How grass, bumps with other values, height maps and custom models look and feel: someone has to drive and look.
