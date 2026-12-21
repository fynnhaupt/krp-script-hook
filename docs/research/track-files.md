# Track files

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays), the stock tracks in `tracks.pkz`, and a [runtime check](#runtime-check) with a track written from scratch.

What a track consists of, and the two binary formats, well enough to write a track without PiBoSo's tools. [`krpfiles.py`](../../crates/probe/track/krpfiles.py) writes both formats.

A reader built from the layouts below consumes all 14 stock `.trp` and all 9 stock `.map` files; the only bytes left over are the `EXT` trailers. Field meanings come from comparing values and from the runtime check, unless marked.

## The folder

A track is the folder `tracks\<id>\` in `tracks.pkz` (a zip), or `mods\tracks\<id>\` in the user data folder (observed). Its files are named after the id:

| File | Content |
| ---- | ------- |
| `.ini` | Name, length, pictures, weather probabilities (`rainy_prob = 1` makes it rain, observed) |
| `.map` | What is drawn |
| `.trp` | What is driven on and crashed into, and the centre line |
| `.rdf` | Finish line, splits, checkpoints, pit stalls, starting grid, as distances along the centre line |
| `.amb` | Sun, light and sky per weather. `*clearsky.edf` and the like name the stock skies |
| `.tsc` | Trackside cameras |
| `.tga` | Picture for the menu, named in the `.ini` |

These seven are enough for a test session. Stock tracks also have `.roc` (occluders), `bestline.tl`, `stall.edf` and others.

In the `.rdf`, `long` is the distance in metres from the start of the centre line, `lat` the distance to its right, and `angle` is relative to its heading. With `starttype = 1`, the pit stalls are the listed `start_stallN`; a test session uses stall 0, however far from the centre line (tried up to 95 m).

## Conventions

- Metres, y up, left-handed: heading 0° is +z, 90° is +x. Blender's (x, y, z) becomes (x, z, y).
- All numbers are 4-byte little-endian, `int` or `float`. A list is an `int` count followed by its items.
- Triangles wind differently in the two files. With the standard cross product, `(b - a) × (c - a)` points to the visible side in `.trp` and away from it in `.map`.

## `.trp`

Loaded by `0x256850`.

| Part | Content |
| ---- | ------- |
| Magic | `TRP\0` |
| Header | centre line start x, z, heading in degrees; its length; bounds (min x, y, z, max x, y, z; in `ring_kartbahn` 2 m lower and 20 m higher than the ground) |
| Materials | list, 52 bytes each: 16-byte name, 9 floats. Stock tracks have six: `asphalt`, `grass`, `sand`, `kerb`, `soil`, `concrete`. The meaning of the floats is unknown |
| Centre line | list of segments, 60 bytes each, see below |
| Ground | list of vertices (x, y, z); list of triangles (three indices); one `int` surface per triangle; one `int` area per triangle |
| Walls | list of vertices; list of triangles; one `int` wall type per triangle |
| Tree | list of nodes over the ground triangles, 40 bytes each, see below |
| Trailer | track limits: left and right extreme, then a list of (left, right) with one entry per started 1.8 m of the centre line; then `EXT\0` and an `int`, the trailer's size with these 8 bytes. The loader accepts a file without it |

A segment: `int` type (`0` straight, `1` curve), length, radius (`0` for a straight, positive to the right, negative to the left), sweep in degrees (always positive), one float that is `0` in the segments looked at (inferred: slope), distance at its start, and a 3×3 matrix `cos θ, sin θ, x, -sin θ, cos θ, z, 0, 0, 1` for its start point and heading θ.

A tree node: bounds (6 floats), first triangle, triangle count, child, child. Children count from 1, `0` is none. Every leaf holds one triangle, and the triangles are stored in the order of the leaves.

### Surfaces

| Value | Name prefix in the 3D file | Material reported to plugins |
| ----- | -------------------------- | ---------------------------- |
| 0 | `TRKASPH` | 1 |
| 1 | `TRKBASPH` | 1 |
| 2 | `TRKCASPH` | not tried |
| 3 | `TRKCONC` | 4 |
| 4 | `TRKGRAS` | 5 |
| 5 | `TRKSAND` | 6 |
| 6 | `TRKKERB` | 7 |
| 7 | `TRKSOIL` | 8 |
| 8 | `TRKLINE` | not tried |
| 9 | `TRKTURF` | not tried |

- Values `0`, `1` and `3`–`7` were tried at runtime. The last column is the wheel material of [`RunTelemetry`](plugin-interface.md#runtelemetry-data-176-bytes).
- Areas are `0`–`4` in the stock tracks; `0` is the normal track. The others are the pit and off-track modifiers `PIT_`, `PITIN_`, `PITOUT_` and `OFF_` (inferred, order not checked).
- Wall types follow the order `CONC`, `WIRE`, `TYRE`, `ARMC`, `HAYB`, `PLAS` (inferred; `0` tried).

## `.map`

Loaded by `0x28a850`. Without the magic, the loader tries the file as EDF (`0x28a5c0`).

| Part | Content |
| ---- | ------- |
| Magic | `MAP\0` |
| Materials | list, 56 bytes each: `0`, six floats (colours, inferred), four `0`, texture number from 1 (`0` for none), two `0` |
| Scene | [mesh](#mesh-and-tree) with three UV sets, then its tree |
| Textures | list of [textures](#texture), each followed by a list of extra ones (56 bytes and a texture; empty in the stock track looked at) |
| Ground areas | list, read by `0x2bf590`; `0`–`2` entries in stock tracks. May be empty |
| Shadow casters | list of vertices (x, y, z), then their UVs (2 floats each); list of triangles; list of shadow textures (width, height, size, data); tree |
| Ground | list of vertices; list of triangles; list of nodes: bounds, child, child, triangle count, first triangle |
| Reflections | [mesh](#mesh-and-tree) with two UV sets, then its tree: the standing objects with y negated, normals and winding kept. The unchecked read of its tree is in `0x2b1310` |
| Rest | 12 values, then a list of 32-byte entries, an `int`, and a sized block. All may be `0` |
| Trailer | optional, ends in `EXT\0` and its size, as in `.trp` |

**No tree may be empty.** The drawing code reads the first node of the shadow tree (`0x2ad5d0` → `0x2ad140`) and of the reflection tree (`0x2b1310` → `0x2ac4d0`) without looking at the count. An empty shadow tree crashed the game at `0x2ac2d1`, but only after three runs without trouble, so a track that loads is not yet a track that works.

### Mesh and tree

- **Mesh:** `int` vertex count, then one array after the other: position (3 floats), UV sets (2 each), colour (4), normal (3), tangent (4). Then the list of triangles.
- **Tree:** list of nodes: bounds (6 floats), child, child, triangle count, first triangle, then a list of parts. A part is one draw call: `0`, material (from 0), first triangle, triangle count, first vertex, vertex count. In the shadow tree a part has five values: shadow texture (from 1, `0` for none), first triangle, triangle count, first vertex, vertex count.
- Indices are absolute. One node with every part is enough for a small track.

### Texture

Read by `0x288160`:

1. Name (100 bytes), flags, width, height, 16-byte key (inferred: a hash; the game reuses a loaded texture with the same name and key), number of extra frames.
2. The pixels: `int` size of what follows, format (`0` RGBA, `1` RGB), `0`, and the raw deflate stream (no zlib header).
3. `int`: `0`, or `1`/`2` for a block with specular, reflection and bump maps.

## Runtime check

Runtime check (2026-12-22, `release14`), with the test track from [`crates/probe/track`](../../crates/probe/track/build_track.py) and the probe (see [launch.md](launch.md#runtime-check)):

- **Placement.** The kart stood where the `.rdf` put it, facing +x, and the coloured walls were on the expected sides.
- **Ground.** On the 2 m high ramp the kart's y was 2.00 m above its y on the flat.
- **Walls.** The kart hit the wall at x = 200 at 33 m/s and was thrown back.
- **Surfaces.** Driving over the pads changed the wheel materials at the pads' edges, to the values above.
- **Timing.** On a full lap, `RunSplit` came at 250 m and 400 m and `RunLap` at 60 m, where the `.rdf` has the lines.
- **Rain.** One run with `rainy_prob = 1` showed drops on the visor and did not crash.

## Unknowns

- The nine floats of a `.trp` material, and what `TRKBASPH` changes.
- The ground areas and the rest block of `.map`, and both files' trailers in detail.
- Whether the game misses anything in a `.trp` without a trailer.
