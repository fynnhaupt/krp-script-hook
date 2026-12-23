# Physics worlds

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of an IDA Pro export (decompiled code and assembly), and [runtime checks](#runtime-check-2026-12-22-release14) with the probe

The track as the physics sees it: ground probes, solid boxes and objects, contacts, surface state, and the stepping of time. How a kart moves inside a world isn't covered here. Files are described in [track-files.md](track-files.md), the dispatcher and its rules in [engine-calls.md](engine-calls.md).

Statements are read from the code unless marked. "Observed" means seen in the runtime check, "inferred" means a guess from context, "derived" means it follows from the code but was not tried.

## What a script can do

| Goal | How | Status |
| ---- | --- | ------ |
| Ground height, slope and surface at a point | Engine call 314, or `0x1e54f0` for groove, marbles, wetness and track position too | observed |
| Cast a ray in any direction against ground, walls, objects and karts | A ray geom and `0x30f6f0` (see [Ray casts](#ray-casts)) | observed |
| Track position from a point, and back | Engine calls 313 and 312 | observed |
| Add invisible solid boxes | Engine calls 371 and 372. The game module has no call to either, so they are free for scripts | observed |
| Move or switch off one box or hard track object | `0x30f530`, `0x30f6c0` on its geom | observed |
| Move a cone, or make an area that brakes | Write the soft object's entry and call `0x2557b0` (see [Track objects](#track-objects)) | observed |
| Move the picture of a track object | Engine call 90 with the handle from `[0x8F28D0]` | matrix change observed, picture not seen |
| Know what each kart touches | Read the contact list at world `+0x60`. Not engine call 417: it takes contacts away from the game (see [Current contacts](#current-contacts)) | observed |
| Know about collisions after the fact | Read the hit records at world `+0x6158` | observed |
| Set the wetness of the whole track | Engine call 337 in world 2 | observed alone on the track |
| Change gravity | Write the three floats at `[world + 0x40] + 0x38` | observed |
| Slow and fast motion | Scale the milliseconds of the network tick (see [Time](#time)) | observed, factor 0 to 2 |
| Fast forward | Call `0x1e8a30(world, ms)` | observed |
| Pause a local session | Engine calls 834 and 835 | observed |
| Drive through walls and objects | Clear collide bits of the kart, or switch the wall space off (see [Collision bits](#collision-bits)) | observed |
| Switch kart-to-kart collisions off | Clear collide bits of both karts (see [Collision bits](#collision-bits)) | observed; needed in [every player's game](two-drivers.md#switching-collisions-off). The server still counts a contact |

None of the engine calls below casts a ray; the ground probe looks straight down only. The linked ODE has rays, though, and they work.

All of this changes only the player's own game. In a session with others, the server and the other players have their own worlds.

## The three worlds

The physics is ODE (Open Dynamics Engine), linked into `kart.exe`. World `i` (`1`–`3`) is at `0x95A0A0 + 0x6160 * (i - 1)`:

| World | RVA | Holds | Track |
| ----- | --- | ----- | ----- |
| 1 | `0x95A0A0` | the client's session | the track file |
| 2 | `0x960200` | the local server's session. Master of the surface state | the same track file |
| 3 | `0x966360` | one vehicle, see [engine-calls.md](engine-calls.md#physics-step) | none: an endless flat plane (engine call 310) |

### Layout

Offsets from the world's start. `0x1e36b0` sets the worlds up.

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x0` | `int` | index, `1`–`3` |
| `0x18` | pointer | pool of karts simulated here |
| `0x20` | pointer | pool of other players' karts (engine calls 529–534) |
| `0x8`, `0x10`, `0x28`, `0x30` | pointer | pools of vehicle types the game doesn't use for karts |
| `0x40` | pointer | ODE world: gravity x, y, z (`float`) at `+0x38`, `+0x3C`, `+0x40`; ERP `0.4` at `+0x48`; CFM `2e-6` at `+0x4C` |
| `0x48` | pointer | root collision space |
| `0x50` | pointer | contact joints, emptied every step |
| `0x58` | `int` | counter for contact ids, starts at `123` |
| `0x60` | 20 × 160 bytes | [current contacts](#current-contacts) |
| `0xCE0` | `int` | `1`: this world computes the surface state (argument 10 of engine call 309 was `0`) |
| `0xCE4` | `float` | seconds since the last weather update |
| `0xCE8` | struct | [track part](#track-part) |
| `0x1830` | `int` | number of object types, at most 50 |
| `0x1834` | 136 bytes each | [object types](#track-objects) |
| `0x32C4`, `0x32C8` | `int` | number of placed objects, room |
| `0x32D0` | pointer | [placed objects](#track-objects), 64 bytes each |
| `0x32D8` | `int` | their checksum |
| `0x32E0` | pointer | space that holds everything static: the spaces of ground, walls, objects and box groups |
| `0x32E8` | pointer | space of the ground mesh |
| `0x32F8` | pointer | geom of the ground mesh (`.trp`) |
| `0x3328` | pointer | geom of the height field (`.trh`) |
| `0x3348`, `0x3358` | pointer | space and geom of the walls |
| `0x3378` | pointer | space of the track objects |
| `0x3398` | `int` | weather, set by engine call 369: `2` wets the track, `0` dries it faster than `1` (inferred: clear, cloudy, rain) |
| `0x339C` | `float` | air temperature in °C (inferred), `20` at first |
| `0x33A0` | `float` | track temperature in °C (inferred), `30` at first |
| `0x33A4` | `float` | air density (inferred), `1.225` at first |
| `0x33A8` | 3 `float` | wind vector |
| `0x33B4` | `int` | number of [occluders](#occluders), at most 50 |
| `0x33B8` | 152 bytes each | occluders |
| `0x5168` | `int` | checksum of the occluders |
| `0x516C` | `int` | number of boxes in [box group A](#boxes-from-a-script) |
| `0x5170` | 40 bytes each | boxes of group A, room for 50 |
| `0x5940` | pointer | space of group A |
| `0x5948`, `0x5950`, `0x6120` | | the same for group B |
| `0x6128` | `int` | `1`: flat plane instead of a track; its normal and distance follow (4 `float`) |
| `0x613C` | `int` | value of engine call 418 |
| `0x6140` | `int` | [hit record](#hit-records) mode |
| `0x6144` | `int` | world time in ms, grows by the step size per step while the mode isn't `0` |
| `0x6148`, `0x614C`, `0x6150` | `int` | hit records: room, count, count of those still open |
| `0x6158` | pointer | hit records, 36 bytes each |

### Track part

Offsets from world `+0xCE8`.

| Offset | Content |
| ------ | ------- |
| `0` | `1` for a `.trp`, `2` for a `.trh` |
| `4`, `8` | material count, materials (60 bytes each) |
| `80`, `128`, `176`, `224` | four centre lines, 48 bytes each: `+4` segment count, `+8` segments (96 bytes each), `+28` length, `+32` open-ended. Line 0 is the track; 1–3 are pit, pit entry and pit exit (order inferred) |
| `272`, `284` | bounds, minimum and maximum |
| `296` | wetness of the whole track (fixed point, see [Surface state](#surface-state)) |
| `312`, `608`, `904`, `1200` | surface state grids, one per line, 296 bytes each |
| `1504`, `1512` | vertex count, vertices |
| `1520`–`1544` | ground triangles: count, indices, surfaces, areas |
| `1552`–`1584` | walls: vertex count, vertices, triangle count, indices, wall types |
| `2048`, `2052`, `2056` | [soft objects](#track-objects): count, room, list (232 bytes each) |
| `2068`–`2076` | checksums |

## Ground probe

Engine call 314 `(world, x, z, y, out)` looks straight down. Note the order: height comes last.

- It finds the highest ground that is not more than 0.5 m above `y`. To find the top surface, pass a large `y`. To find the ground under a bridge, pass the height below it.
- Returns `0` when there is ground, `1` when there is none (off the track, or the only ground is higher) or the world index is wrong.
- Walls and objects don't count.

The full version is `0x1e54f0(world pointer, float x, float z, float y, flags, out)`. Flag `0` fills every field; engine call 314 passes flag `1`, which leaves out those marked "full".

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x0` | 3 `float` | the point: x, y, z. y includes the small bumps of the surface material |
| `0xC` | 3 `float` | normal |
| `0x18` | `int` | surface, as in [track-files.md](track-files.md#surfaces). Always `3` in a flat-plane world |
| `0x1C` | `int` | area |
| `0x20` | `int` | `1` if it comes from a height field |
| `0x24`, `0x28`, `0x2C` | `float` | groove, marbles, wetness, `0`–`1` (full) |
| `0x30` | 3 `float` | `0` |
| `0x3C` | `int` | centre line (full) |
| `0x40`, `0x44` | `float` | distance along it and to its side, in m (full) |

The buffer is 72 bytes.

Bumps: a `.trp` material carries four pairs of amplitude and wavelength in m, and one more float whose use was not found. All stock tracks have the same values: asphalt, concrete and kerb `0.00125`/2, `0.0025`/5, `0.005`/10, `0`/35, last float `0`; grass and soil three times the amplitudes, last float `-0.02`; sand six times, last float `-0.04`. `0x25a490` adds the bumps to the height.

## Ray casts

Observed against the ground mesh, the walls, a box and the kart. The class table at `0x6648B0` has colliders for rays against every geom class in use, height fields included (not tried).

1. Get 144 bytes, 16-byte aligned, from `0x31ebc0(144)`.
2. Call the ray's constructor `0x33a050(memory, 0, float length)`.
3. Set the flag `0x40000` in the `int` at `+0xC`. A mesh then returns only its closest hit; without it, up to the room given (from the code, only the first was observed).
4. Write the direction, a unit vector, to `+0x18`, `+0x28` and `+0x38` of the block that `[geom + 0x28]` points to (the third column of the rotation).
5. Set the start with `0x30f530(geom, x, y, z)`. Do this last and for every cast: it also marks the geom's bounds as outdated.
6. Call `0x30f6f0(ray, target, room for hits, out, 64)`. It returns the number of hits.

The target can be one geom or a whole space: world `+0x32E0` for everything static, `+0x48` for the karts too.

| Offset in a hit | Type | Content |
| --------------- | ---- | ------- |
| `0x0` | 3 `float` | point |
| `0x10` | 3 `float` | normal |
| `0x20` | `float` | distance from the start |
| `0x28`, `0x30` | pointer | the ray, the geom that was hit |
| `0x38`, `0x3C` | `int` | triangle in a mesh, else `-1`. Which of the two depends on the order of the arguments; with the ray first it was `0x3C` |

- With a space, each geom gives its own hit, **in no order**: take the smallest distance.
- What is switched off as a space, such as box group A before engine call 372, isn't hit. Cones aren't either: they have no geom.
- The triangle's index leads to its surface or wall type, see [Track part](#track-part).
- Call it from the game's own thread only: the mesh collider keeps its state in globals.

## Engine calls 309–375

`world` is `1`–`3`. Floats are passed as `double`. All return `0` when it worked and `1` when not, such as for a wrong world index. **Handles are not checked for being in use:** engine calls 361 and 365–367 with an unused handle, and 366 with no track loaded, crash the game (observed, see [lifetimes.md](lifetimes.md#what-goes-stale)).

### Track and lines

| Id | Function | Arguments | Meaning |
| -- | -------- | --------- | ------- |
| 309 | `0x1e45a0` | `(world, track file, groove file, marbles file, wetness file, deformation file, layout, object types, occluders, int no surface state, int with deltas, extra file)` | Load a track. Unused files are `0`. The game tries the `.trp` first, then `.trh` |
| 310 | `0x1e51a0` | `(world, float point[3], float normal[3])` | Use an endless flat plane instead of a track |
| 311 | `0x1e50a0` | `(world)` | Unload the track. Empties the hit records and sets the world time to `0`, but keeps the hit record mode |
| 312 | `0x1e56c0` | `(world, line 0–3, along, to the side, out 60 bytes)` | Ground point at a track position. Fields as in the ground probe up to `0x20`; forward direction (3 `float`) at `0x30`. Positive is to the right |
| 313 | `0x1e5700` | `(world, x, z, y, out float along, out float to the side)` | Track position of a point, on line 0 only |
| 314 | `0x1e5670` | `(world, x, z, y, out 72 bytes)` | [Ground probe](#ground-probe) |
| 315 | `0x1e5770` | `(world, out float)` | Length of the track in m |
| 316 | `0x1e57a0` | `(world, out float min[3], out float max[3])` | Bounds of the track |
| 346 | `0x1e61b0` | `(world, line, out int count, out pointer to segments, out float left, out float right, out int across, out int along, out int rows)` | Segments of a line, [28 bytes each](#segments); then its grid: left and right edge in m, cells across and along, rows per block |
| 347 | `0x1e6230` | `(world, line, out int across, out int along, out int 4, out int rows)` | Size of the grid of a line. The third is the bytes per cell |
| 348 | `0x1e6280` | `(world, out int cells x, out int cells z, out int 4, out int block x, out int block z)` | Size of the deformation grid and of its blocks; `0`, `0`, `4`, `0`, `0` without a height field |
| 358 | `0x1e57d0` | `(world, 3 outs)` | Checksums of the track. The third includes objects and occluders, so changes to those files show |
| 359 | `0x1e5850` | `(world, out bytes, out size)` | Contents of the extra file of 309, up to 100 bytes |

#### Segments

An entry of engine call 346, seven `float`: type (`0` straight, `1` curve), length, radius (positive to the right), heading at its start in degrees, x and z of its start, height at its **end** (checked against the ground of the stock tracks, see [track-files.md](track-files.md#trp)). The game hands these values to plugins in `TrackCenterline`.

### Surface state

Groove (rubber on the line), marbles, wetness and deformation. Line 0 has a grid of cells along and across the track (on the test track 1.8 m by 0.3 m). The values are `int`, with `0x7FFFFFFF` for `1`. The probe looks for a grid on every line, but the calls below work on line 0 only and ignore their `line`.

| | Groove | Marbles | Wetness | Deformation |
| - | ------ | ------- | ------- | ----------- |
| Back to the loaded state `(world)` | 317 | 327 | 336 | 349 |
| Pointer to the changes not sent yet, only in a world that doesn't compute the surface state (world 1) `(world, line, out)` | 318 | 328 | 338 | 350 `(world, out)` |
| Pointer to the current values `(world, line, out)` | 319 | 329 | 339 `(…, out base, out grid)` | 351 `(world, out)` |
| Set a block `(world, line, data, block)` | 320 | 330 | 340 `(world, line, base, data, block)` | 352 `(world, data, block)` |
| Set a block of the loaded state | 321 | 331 | 341 | – |
| Add changes to a block | 322 | 332 | 342 | 353 |
| 8-bit copy for drawing, and which blocks changed | 323 | 333 | 343 | 354 |
| Save to a file `(world, file)` | 324 | 334 | 344 | 355 |
| Load from a file `(world, file)` | 325 | 335 | – | 356 |
| Speed of change `(world, factor)` | 326 (with marbles) | 326 | 345 | 357 |

- Their functions lie between `0x1e5880` and `0x1e6180`, in no strict order; the game module has a small wrapper for each.
- 337 `0x1e5c10` `(world, 0–1)` sets the wetness of the whole track: the base value and line 0's grid.
- Deformation exists only on height field tracks.
- World 2 is the master. The client's world 1 gets the changed blocks from the server through `0x85410`. A change to world 1 alone is therefore local and is overwritten: a wetness set in world 1 alone was gone 20 s later, see [physics.md](physics.md#track-state) (observed).
- The game sets the three speeds (326, 345, 357) of world 1 every frame from `0x123cd0` (observed), so a script's own value does not last there.
- Every 10 s of simulated time, a world that computes its surface state changes the wetness: with an air temperature T above 0.1 °C it dries by `10 / (3600 * (100 / T - 1))`, and 1.5 times as fast with weather `0`. At 20 °C that is 4 hours, or 2 h 40 min. Rain (weather `2`) adds 1/108 while the drying goes on, so at 20 °C a dry track is fully wet after 19 to 20 minutes.

### Racing line

Files with the magic `TL ` (`bestline.tl`): pairs of distance along the track and offset to its side. There are 100 slots; handles start at `1`.

| Id | Function | Arguments | Meaning |
| -- | -------- | --------- | ------- |
| 360 | `0x1e6920` | `(world, out int handle, file, int create, int no segments)` | Load. With `create`, a missing file gives a line along the centre with a point every 0.5 m. 363 and 364 need the last argument to be `0` |
| 361 | `0x24ff80` | `(handle, along, out float)` | Offset to the side at a distance along the **centre line** |
| 362 | `0x24ff00` | `(handle)` | Free |
| 363 | `0x250290` | `(handle, x, z, out int segment, out)` | Nearest segment to a point: its index, then 20 bytes: type (`int`), length, radius (`0` for a straight, positive to the right), `0`, distance from its start to the point (`float`) |
| 364 | `0x2502d0` | `(handle, segment, out int next, out)` | The segment **after** the given one: its index (`0` after the last), then the first 16 bytes as in 363 |
| 365 | `0x24ffa0` | `(handle, out float)` | Length of the racing line itself |
| 366 | `0x24ffd0` | `(handle, along, out float[3])` | Point at a distance along the **racing line** |
| 367 | `0x250300` | `(handle, out int)` | Number of points |
| 368 | `0x250330` | `(handle, out points, out int closed)` | All points, 12 bytes each |

A script can load a racing line of its own and follow it. Free it with 362, and never use the handle afterwards. A handle is in use when the pointer at `0x96C4E0 + 8 * (handle - 1)` isn't `0`.

### Weather, occluders and boxes

| Id | Function | Arguments | Meaning |
| -- | -------- | --------- | ------- |
| 369 | `0x1e51f0` | `(world, values[6])` | `int` weather; `float` air temperature, track temperature, air density, wind speed, wind direction in degrees. The wind vector becomes `-speed * (sin, 0, cos)`. Names inferred, see [Layout](#layout) |
| 370 | `0x1e6300` | `(world, out int count, out)` | [Occluders](#occluders), 24 bytes each |
| 371 | `0x1e6390` | `(world, count, boxes)` | Create [box group A](#boxes-from-a-script) |
| 372 | `0x1e65b0` | `(world, int on)` | Switch group A on or off |
| 373 | `0x1e6600` | `(world, count, boxes)` | Create group B. The game does this for world 1 while loading (`0x87260`): one box of 1.5 × 1.6 × 2.4 m per pit stall |
| 374 | `0x1e6820` | `(world, int on[])` | Switch each box of group B on or off. The game does this for world 1 every client tick (`0x93290`): a stall's box is on while the other player it belongs to is connected but not on the track |
| 375 | `0x1e8c80` | `(world, out int)` | Checksum of temperatures, air density, wind, the value of 418 and the speed of 357. The game doesn't use it |

Neighbours outside the block are 417–422, see [Contacts](#contacts).

## Solid things

### Boxes from a script

Engine call 371 takes `count` boxes of 28 bytes:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x0` | 3 `float` | centre x, y, z. y is the middle of the height |
| `0xC` | `float` | rotation about the vertical axis in degrees |
| `0x10` | 3 `float` | size x, y, z in m |

- The group starts switched off; 372 switches it on.
- **Never pass more than 50 boxes:** the function doesn't check, and would write over the fields behind it.
- Call it once per loaded track. A second call puts new boxes in place of the old ones in the world's fields, but the old ones stay solid, with no way left to switch them off (observed).
- To add or move boxes later, create all 50 at once, park the unused ones far away, and move each through its geom at world `+0x5190 + 40 * i`. To resize one, write its geom's size, then set its position again (observed).
- Both calls work from the plugin callback `RaceEvent` on (observed).
- After the track was unloaded, the count at world `+0x516C` and the pointer at `+0x5940` keep their old values, but the space is freed. The old boxes are not solid in the next event (observed). Call 371 before 372 on every new track, never 372 alone. More in [lifetimes.md](lifetimes.md#what-goes-stale).
- The boxes are invisible, and contacts with them use default values (friction limit 300) and are neither in engine call 417 nor in the hit records.

### Geoms

Functions for any geom or space (ODE names inferred from their code). Floats are `float` here, not `double`.

| RVA | Arguments | Meaning |
| --- | --------- | ------- |
| `0x30f530` | `(geom, x, y, z)` | Set the position |
| `0x30fd70` | `(geom, float rotation[12])` | Set the rotation: three rows of four, the fourth unused |
| `0x30f6b0`, `0x30f6c0` | `(geom)` | Switch on, off |
| `0x30f690`, `0x30f6a0` | `(geom, bits)` | Set the category bits, the collide bits |
| `0x314b10` | `(space, sx, sy, sz)` | Create a box, returns the geom |
| `0x312130` | `(space)` | Create a space inside another |
| `0x311c30` | `(geom)` | Destroy a geom or a space with all that is in it (observed) |
| `0x30f6f0` | `(geom, geom, int room, out hits, int 64)` | Test two geoms or spaces against each other, as in [Ray casts](#ray-casts) |

| Offset in a geom | Content |
| ---------------- | ------- |
| `0x8` | class: `1` box, `5` ray, `8` triangle mesh, `10`–`13` spaces |
| `0xC` | flags; `0x10` is "switched on", `0x20` a box with a size of `0` |
| `0x10` | user data |
| `0x18` | body, `0` for everything static |
| `0x28` | pointer to position (3 `float`, 1 unused) and rotation (12 `float`) |
| `0x38` | next geom in the same space |
| `0x58` | the space it is in, or 0 (observed: a kart's space has the world's, the ground's has the static one) |
| `0x78`, `0x7C` | category bits, collide bits |
| `0x80` | a box: size (3 `float`). A space: number of geoms, and the first geom at `0x88` |

A solid thing with no body never moves by itself. It can be moved, but it doesn't push with the speed of the move: contacts only see where it is (derived). Even the walls can be moved, all at once, through the geom at world `+0x3358` (observed); their picture stays.

### Track objects

Cones, hay bales, tyres and barriers. The types come from `misc\objs\objs.cfg` (`obj%d`) and from the track's layout (`customobj%d`), at most 50 together; the placement from the layout (`.lyt`: `obj%d/name`, `pos`, `rot`). All are static: no object can be knocked over.

An object type, 136 bytes from world `+0x1834`:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0` | `char[100]` | name |
| `100` | `int` | number of boxes, `0`–`2` |
| `104` | 2 × 3 `float` | their sizes |
| `128` | `int` | wall type: concrete `0`, armco `1` (inferred), tyre `2`, wire fence `3`, hay bale `4`, plastic `5`, see [Materials](#materials) |
| `132` | `int` | `soft`: `0` hard, `1`–`3` soft |

`objs.cfg` and the layout can name only `concrete`, `tire`, `haybale` and `plastic`; anything else counts as concrete.

The 16 stock types, in this order from `0`: `cone` (soft `2`), `haybale red`, `haybale white`, `tyre`, `tyre red`, `tyre white`, `tyre stack`, `tyre stack red`, `tyre stack white`, `marshal 1`, `marshal 2`, `marshal 3 l`, `marshal 3 r`, `plastic barrier red`, `plastic barrier white`, `tyrewall`. Marshals have no boxes.

A placed object, 64 bytes, from `[world + 0x32D0]`:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x0` | `int` | type |
| `0x4` | 3 `float` | position; y is the bottom of the box |
| `0x10` | 3 `float` | rotation in degrees |
| `0x20` | pointer | space with one geom per box. **Only set for hard objects with boxes.** The others keep what the memory held before, such as pieces of text (observed for cones), so look at the type first |
| `0x28` | struct | the geoms' user data: `0x80`, the world, the object's index |

- The engine lists the soft objects in the order of the layout: the `n`th placed object that has boxes and is soft is the `n`th after the soft blocks of the track itself (observed with six cones).
- To take a hard object away, switch its geoms off with `0x30f6c0` and on again with `0x30f6b0`; hide its model with engine call 93 (observed).
- To move a hard object: move each geom of its space with `0x30f530`. The geom's y is the position's y plus half the box height. The fields at `0x4` and `0x10` are only a record.
- **Soft objects** have no geom. A kart that overlaps one gets a drag force on each axis of `0.5 * k * area * v²`, with `k` 900, 600 or 300 for soft `1`, `2`, `3` (`0x1d54b0`, `0x1d52f0`). The ratio between `1` and `3` was observed, see [track-files.md](track-files.md#runtime-check). They are in a list of their own, see below.
- **Drawing is separate.** `0x15a10` loads one model per placed object, in the order of the layout. Their handles are an `int` array at `[0x8F28D0]`, the count is at `0x8F28C8`. Engine call 90 `0x2919c0` `(model, matrix)` sets a model's 4×4 matrix of `float`: rows of four with x, y, z of the position as the last value of the first three rows. Engine call 81 `(out int model, file, 0, 0)` loads a model.

A soft object, 232 bytes, from the pointer at world `+0x14F0` (the count is at `+0x14E8`). Soft blocks that a `.trp` or `.trh` brings itself, in its [`EX3` trailer](track-files.md#trailers) (`0x256650`), come first in the list; those of the layout follow:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x0` | `int` | wall type |
| `0x4` | `float` | softness: `0`, `0.5` or `1` for soft `1`, `2`, `3` |
| `0x8` | 3 `float` | centre of the box |
| `0x14`, `0x20` | 3 `float` each | up and forward direction |
| `0x2C` | 3 `float` | size |
| `0x38` | | derived from the fields above: matrix at `0x40`, half sizes at `0x80`, bounds |

To move, turn or resize one, write the fields and call `0x2557b0(entry)`, which computes the rest (observed). This also makes areas that brake: a soft object can be of any size and is invisible without its model.

### Occluders

Flat roofs from the track's `.roc`. They are not solid. The ground probe reports wetness `0` below them (`0x1e52d0`), and engine call 370 hands them to the game module (inferred: for drawing rain).

An entry of engine call 370 is six `float`: x, y, z, rotation in degrees, size x, size z.

## Contacts

Each step, `0x1e8530` lets ODE find the pairs that touch (`0x1e8310`) and decides on each contact in `0x1e79d0`. That function is the place to hook for a collision callback: it gets the world, the two geoms, the contact (its hit data at `+0x40`, laid out as in [Ray casts](#ray-casts)) and room for four `float`: friction, bounce, ERP, CFM. It returns `-1` to drop the contact, `0` to use those four, or something else for the default values. The default is a friction of 300, no bounce, an ERP of 0.005 and a CFM of 0.00005; it applies if the space of one side has no user data, as with a space of a script's own (read). What friction does to a kart is in the [runtime check](#runtime-check-moved-objects-and-friction-2026-12-23-release14).

### Collision bits

Two things touch when the category bits of one meet the collide bits of the other. Static groups carry the bits on their space, karts on the space and on the geoms in it. ODE compares the two outermost spaces first: a kart's own space and, for everything static, the space at world `+0x32E0`, whose category is `0x3`. If they don't match, nothing inside is looked at. If they do, the bits further in decide, and there a kart's geoms still have their own.

| What | Category | Collides with |
| ---- | -------- | ------------- |
| The space of everything static | `0x3` | `0` |
| Ground | `0x1` | `0` |
| Walls, objects, box groups | `0x2` | `0` |
| Kart simulated here (space at vehicle `+0x24B38`) | `0x300` | `0xF03` |
| Its wheels | `0x200` | `0xF02` |
| Another player's kart (space at vehicle `+0x24E08`) | `0xC00` | `0xF02`, or `0x300` if the hit record mode was `0` when it was created |

- **Through walls and objects:** set the collide bits of the local kart's space to `0xF00` (`0x30f6a0`, or the `int` at `[vehicle + 0x24B38] + 0x7C`). The kart drove through a wall and stayed on the ground, because the wheels use the ground probe (observed). Clearing only `0x2` changed nothing (observed): ground and walls share the outer space.
- **Through the track's walls only:** switch their space off with `0x30f6c0([world + 0x3348])` (observed).
- **Through other karts** (also with [two drivers](two-drivers.md#switching-collisions-off)): take `0xC00` from the collide bits of the local kart's space (`0xF03` becomes `0x303`) **and** `0x300` from the other karts' (`0xF02` becomes `0xC02`). With both, a simulated remote kart drove through the own one without a contact or a hit record; with only one of the two changed, whichever it was, they still collided; with the old values they collided again (observed). The other kart's vehicle is `0x1e91d0(handle)`, with the handle from its slot's `0x8598`. Do it again for every kart that joins, also for one that comes back: it gets a new body. The other player is still hit, unless his game does the same (observed with two drivers).
- **Through other karts, from one kart only:** take `0xF00` from the collide bits **and** `0x300` from the category bits (`+0x78`) of the space of one kart simulated here: `0x3` and `0x0` are left. Then nobody else's bits have to change, and nothing has to be redone when a kart joins. A `c_kf1` drove at 14 m/s through a spawned kart and through a simulated remote one (529, 530), neither of which moved, still hit the wall, and collided with both again after the bits were back; it worked the same with the bits of the spawned kart (observed, 2026-12-23). In the other players' games nothing changes.
- Engine call 418 `0x1e6e90` `(world, int off)` is meant for switching collisions between vehicles off. But it only reaches the vehicle pools at world `+0x28` and `+0x30`, not the karts' pools at `+0x18` and `+0x20`, and the game doesn't use it.

While the [hit record](#hit-records) mode isn't `0`, contacts between two other players' karts are dropped; the hit record is written all the same (both observed with simulated drivers). With a mode above `1` also those between such a kart and a wall are dropped. In world 1 the mode is `1`, so the other karts do hit walls there (derived).

### Materials

A writable table at `0x622D20 + 12 * id`: friction, bounce, stiffness, each a `float`.

| Id | Material | Friction | Bounce | Stiffness |
| -- | -------- | -------- | ------ | --------- |
| 1 | asphalt, concrete | 1000 | 0.1 | 200 |
| 2 | grass | 10000 | 0 | 25 |
| 3 | soil and other ground | 10000 | 0 | 25 |
| 4 | sand | 20000 | 0 | 25 |
| 5 | armco (inferred) | 200 | 0.2 | 100 |
| 6 | tyre, also the karts' wheels | 1000 | 0.8 | 25 |
| 7 | wire fence | 2000 | 0.4 | 50 |
| 8 | hay bale | 10000 | 0 | 25 |
| 9 | plastic | 50 | 0.2 | 100 |
| 10 | kart body | 10 | 0.4 | 50 |
| 11 | another vehicle type (engine call 557), which the game doesn't use | 100 | 0.1 | 25 |

Wall types `0`–`5` have the materials 1, 5, 6, 7, 8 and 9 (`0x1e7420`). The game has names only for `0`, `2`, `4` and `5`, for `objs.cfg` (`0x1e3a60`). The other two were worked out:

- Type `3` is a wire fence: in all six stock tracks that have it, most of the drawn surfaces at those walls have fence textures (`fence_square`, `ck_fence`). Its impact sounds are the set `wirefence`, see [game-sound.md](game-sound.md#impacts).
- Type `1` is armco (inferred): its impact sounds are the set `armco`. No stock track has such a wall.

For a pair, friction is `sqrt(f1 * f2)`, a limit on the force rather than a coefficient, and bounce is `sqrt(b1 * b2)`. This is about bodies that crash; the grip of a rolling tyre is computed elsewhere.

### Current contacts

The world keeps up to 20 pairs of things that touch, 160 bytes each, from world `+0x60`. Read them there between two steps, such as once per frame. The two touch while the `int` at `0x14` isn't `0`; the entry stays taken for longer, see the first moment below.

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x0`, `0x8` | pointer | who: the user data of each side. `+0x0` kind, `+0x8` owner, `+0x10` index |
| `0x10` | `int` | id, the same as long as the contact lasts |
| `0x14` | `int` | steps it has lasted |
| `0x18`, `0x1C` | `int` | the two [materials](#materials) |
| `0x20` | `int` | contact points in the last step |
| `0x24` | `float` | speed along the normal |
| `0x28` | 3 `float` | position, the average of the points |
| `0x34` | 3 `float` | normal |
| `0x40` | 3 `float` | sliding velocity |
| `0x4C`, `0x74` | 40 bytes each | the first moment of the contact, for each reader of 417, until it is read |

Kinds: `0x1000` body and `0x2000` wheel of a kart simulated here, `0x4000` and `0x8000` of another player's kart; the owner is the vehicle, which starts with its handle. `0x40` walls, `0x80` a track object; for the object the owner is the world and the index is that of the placed object.

The user data of the sides lie at fixed places, so a side can be told from its address alone, without reading it (derived). That matters because an entry can stay after its vehicle is gone: if nothing in the world is simulated, a step doesn't renew the list (`0x1e8530`, read).

| Side | Place of the user data |
| ---- | ---------------------- |
| Kart simulated here | vehicle `+0x37BB0` the body, `+0x25D38` + `0x868` × index the wheels |
| Another player's kart | its object `+0x37E80` the body, `+0x26008` + `0x868` × index the wheels |
| Part of a kart's bodywork | its part record `+0x358`. The kart simulated here has the records at `[vehicle + 0x23320]`, their count at `+0x23318`; another player's at `[object + 0x235F0]`, count at `+0x235E8`; see [Damage](physics.md#damage) |
| Walls | world `+0x3360` |
| Track object | `[world + 0x32D0]` + 64 × index + `0x28`; there are as many as the `int` at world `+0x32C4` says |

The front bumper is what hits a wall first, so without the parts a script misses most crashes (observed). A part that came off keeps its user data. Then the `int` at `+0x610` of its record isn't `0`, and what it touches is no longer up to the kart, except for the hit that broke it.

**The first moment** of a contact, in the 40 bytes for each reader:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x0` | `int` | `1` until the reader has fetched it |
| `0x4`, `0x8` | `int` | the two materials |
| `0xC`, `0x18` | 3 `float` | position, normal |
| `0x24` | `float` | speed along the normal |

The step in which the contact begins writes it, if the flag is `0` (`0x1e69c0`), and only 417 of that reader clears it. An entry is given to another pair only when its steps, its points and both flags are `0`; the same pair gets its old entry and id again (`0x1e6c70`). Reader `1` fetches only while the track is drawn (`0x121100`, `0x56390`), which comes after engine call 868. So a script that looks at 868 sees every contact since the last picture in the 40 bytes at `0x74`, also one that began and ended between two frames, and takes nothing away (observed, see [below](#runtime-check-contacts-2026-12-23-release14)). While the track isn't drawn, as in the pit, an old first moment stays (read).

Engine call 417 `0x1e6db0` `(world, out contacts, out int count, max, reader)` gives the same list plus contacts that began and ended since that reader's last call. **Scripts should not call it for worlds 1 and 2:** there are only two readers, and the game uses both. In world 1, the client tick reads as `0`, and every frame as `1` for the sounds of contacts (`0x56390`). A contact that a script fetches first is no longer new for the game. An entry is 60 bytes:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x0` | `int` | id |
| `0x4` | `int` | `0` new, `1` ongoing |
| `0x8`, `0xC` | `int` | the two materials |
| `0x10` | 3 `float` | position |
| `0x1C` | 3 `float` | normal |
| `0x28` | 3 `float` | sliding velocity, `0` when new |
| `0x34` | `float` | speed along the normal |
| `0x38` | `float` | duration in s, `0` when new |

### Hit records

A log of who hit whom. The mode at world `+0x6140` decides what goes in: `0` nothing, `1` kart against kart, more than `1` also walls and objects. The client uses `1` for world 1.

A record, 36 bytes, from `[world + 0x6158]`:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x0`, `0x4` | `int` | first side: kind and id |
| `0x8`, `0xC` | `int` | second side: kind and id |
| `0x10` | `float` | closing speed in m/s, negative |
| `0x14` | `int` | world time of the first touch in ms |
| `0x18` | `int` | `1` while the record is open |
| `0x1C` | `int` | world time of the last touch in ms |
| `0x20` | `int` | `1` if closed and not read yet |

Kinds: `1` wall or object, `4` and `5` other vehicle types, `6` a kart simulated here (id is the handle of engine call 479), `7` another player's kart (handle of engine call 529). A record is closed 1 s after the last touch. The closed ones come first in the array and keep their place; the open ones follow. The array grows, so read the pointer every time.

Two karts simulated in world 1, the player's and [one that a script spawned](spawning-karts.md#collisions), collide too. The record then has kind `6` on both sides, each with the handle of its vehicle (observed).

| Id | Function | Arguments | Meaning |
| -- | -------- | --------- | ------- |
| 419 | `0x1e6f80` | `(world, mode)` | Set the mode. Works only while it is `0` |
| 420 | `0x1e72b0` | `(world, time)` | Set the world time and empty the log. Works only while the mode isn't `0` |
| 421 | `0x1e71f0` | `(world, in/out int index, out 28 bytes)` | Next closed, unread record from `index` on: the first six fields and its age in ms. `1` at the end |
| 422 | `0x1e7300` | `(world)` | Mark all as read |

The game reads world 1's records with 421 and marks them with 422 in every client tick (`0x93290`). A script that calls 421 there finds nothing, so it should read the array itself and remember how far it got. The game puts each hit between karts into the replay as a marker (type `3`, `0x1594a0`, engine calls 913 and 914).

## Time

`0x1e8a30(world, ms)` makes `ms / step` steps and returns what is left of `ms`. The step size is the `int` at `0x622D18`, `2` ms. Each step has the length `step * 0.001` s. When no vehicle is active in a world, it skips collision and motion.

- **The step size is precision, not speed.** At `1` the kart moves as fast as at `2`. At `4` it soon starts to hop (observed). Leave it at `2`.
- **Slow and fast motion, best way:** scale the milliseconds that the network tick `0x2fb2b0` passes on to the server and the client. Worlds 1 and 2, the session clock, lap times and particles then stay consistent (observed). The recipe and a comparison of all three ways are in [live-conditions.md](live-conditions.md#slow-motion-and-pause).
- **Only the player's world:** the client tick `0x302450` steps world 1 through the callback pointer at `0x12393D0`. Scaling the milliseconds there works too (observed), but world 2 and the session clock go on in real time, so a split at half speed shows twice the time. The [recipe](live-conditions.md#recipe-scale-only-the-players-physics) says what the hook must return.
- **Slow motion without a hook:** make each step shorter. The factor `0.001` is loaded at `0x1e8a8c` from the constant `0x383CAC`. The 4 bytes at `0x1e8a90` are the distance from `0x1e8a94` to the constant (normally `0x19B218`); point them to a `float` of your own, e.g. `0.0005` for half speed. It must lie within 2 GB of the code; the first 12 bytes of the material table at `0x622D20` are free. It acts on all three worlds. The world time at `+0x6144` keeps running at normal speed, and so do lap times: a split at half speed was timed in real time (observed).
- **Never go above `0.001` this way:** at `0.002` the kart was thrown into the air and spun (observed). To go faster, make more steps instead.
- **Fast forward:** a script can call `0x1e8a30(1, ms)` itself, from the frame. The world stays ahead by that time.
- **Pause:** engine call 834 `(0 or 1)` `0x300ac0` stops the network tick `0x2fb2b0`, and with it worlds 1 and 2 (flag at `0x663BDC`). Frames go on. World 3 goes on. It returns `1` and does nothing where pausing isn't allowed (inferred: anything but a local session with one player). Engine call 835 `0x300af0` returns the flag. The game itself sets it in `0x11fcd0` and `0x123cd0`.

In a session with others, slow motion or fast forward takes the player's kart out of step with everyone else.

## Runtime check (2026-12-22, `release14`)

Alone in a test session, on the test track (`krptest`) and on `hoddesdon`, with the probe's `engine`, `call`, `peek` and `poke`.

| Check | Observed |
| ----- | -------- |
| World fields | indices `1`, `2`, `3`; gravity `0, -9.81, 0`; flat plane only in world 3; hit record mode `1` in world 1, `0` in 2 and 3; step size `2` |
| 314 on the ramp, slope at half its height | y = 1.006 (built: 1.0), normal (-0.0995, 0.995, 0) |
| 314 on top of the ramp (2.0 m) | found from y = 1.6 and y = 100; from y = 1.4 it returned `1` |
| 314 on the sand and soil pads | surfaces `5` and `7`. Outside the track `1`; in world 3 surface `3` |
| 312 and 313 | 20 m along and 2 m to the side is at z = -32 with the track heading +x at z = -30; the point at z = -28 gave -2 |
| 337 with `1`, then `0` | the full probe's wetness read `1`, then `0`, in worlds 1 and 2 |
| 371 and 372 with one box of 2 × 1 × 4 m | the kart hit it at 4 m/s and stood in front of it at half throttle |
| `0x30f530` on that box, 10 m further | the kart drove through the old place and was stopped at the new one; after 372 with `0` it drove on |
| A stock hay bale of `hoddesdon` moved in front of the kart | the kart stopped at it. 417 reported materials `10` and `8`, the hit records an open record of kinds `6` and `1`, closing speed -2.93 m/s |
| `0x30f6c0` on that bale | the kart drove through it, up to the wire fence behind it (material `7`) |
| A cone's soft object moved into the kart's way and enlarged to 3 × 1 × 3 m | at half throttle the kart was held at about 1 m/s inside it, where it did 2.3 m/s without; it sped up again behind it. 417 reported nothing |
| Model of the bale, engine call 90 | the matrix in the model changed to the values sent |
| Hit record mode set to `2` by writing it, then into a concrete wall | materials `10` and `1`; a record of kinds `6` and `1` with -5.87 m/s, already marked as read |
| 417 while standing against a box of 371 | no contact |
| `trace` and `counts` of 417 | the game itself calls it with reader `1` once per frame and with `0` once per tick |
| Contact list while standing against a wall | one entry: kinds `0x1000` and `0x40`, owner the vehicle, materials `10` and `1`, normal (1, 0, 0), 1,654 steps. Engine call 417 gave the same values |
| Ray at a wall 295 m away, and at the ground 1 m below | point, normal and distance right; the horizontal ray gave no hit on the ground mesh |
| Ray at the spaces world `+0x32E0` and `+0x48` | walls, ground and a box; with `+0x48` also parts of the kart. A box of a switched-off group wasn't hit |
| All walls moved with `0x30f530` | the ray hit the moved wall, and the kart was stopped by it |
| A box of size 0 resized to 2 × 1 × 4 m | solid; the kart stood in front of it |
| Collide bits of the kart's space `0xF01`, then `0xF00` | still held by the wall, then drove through it |
| Wall space switched off | the kart drove through the wall |
| Gravity y = `1` for 1.2 s, then back | the kart rose to about 1.1 m and fell down again |
| Step constant `0.0005` | the kart covered half the distance its speed says; world time ran normally. From the finish line to the first split, 190 m at 11.1 m/s, `RunSplit` gave 34.68 s, as long as it took in real time |
| Step constant `0.002`, step size `4` | the kart hopped or was thrown up |
| Step size `1` | no difference in speed |
| `0x1e8a30(1, 1000)` from the frame | took under 20 ms, world time jumped by 1000 ms, and the kart was then 3.6 m further along, more than it could have braked in |
| 834 with `1` for 2 s, then `0` | 835 returned `1`; kart and world time stood still, and went on from there without catching up |
| Occluder of `hoddesdon`, 370 | the values of its `.roc` |
| 360–362, 364–367 on `bestline.tl` | loaded, gave plausible values, freed. 361 with an unused handle crashed the game |
| 360 with `create` for a missing file, then 361–367 | 1,177 points on 588.5 m, offset `0`, points and segments as built. The left curves had a negative radius |
| 346–348 on the test track | 6 segments as built, edges -4 and 4 m, 29 × 327 cells, 172 rows per block; no deformation grid |

Scaled time, boxes across events and collisions with a spawned kart were checked in [live-conditions.md](live-conditions.md#time), [lifetimes.md](lifetimes.md#runtime-check-2026-12-22-release14) and [spawning-karts.md](spawning-karts.md#collisions).

Not covered: sessions with more than one player ([simulated](two-clients.md#contacts) later), height field tracks, other vehicle types, and whether a moved model looks right.

## Runtime check: contacts (2026-12-23, `release14`)

Method: test sessions on `krptest` and `essay`, window minimized, karts `c_kf1` and `b_kz1`. A script read the lists at engine call 868 in every frame and made karts drive into things at 4 to 12 m/s. Two other drivers were [simulated](two-clients.md#simulating-other-drivers).

| Check | Observed |
| ----- | -------- |
| Wall at 5 m/s | first moment with −4.77 m/s in the frame of the hit, normal (−1, 0, 0), away from the wall. One frame later its flag was `0`. The contact lasted 24 frames |
| Wall at 12 m/s | the bumper came off in the first frame of the hit, whose first moment was still there with −11.44 m/s; the nose hit 22 ms later with −6.41 m/s |
| Wall with frames of 500 ms | two of four hits had begun and ended inside one frame (`0` steps); their first moments were there with −4.80 and −4.83 m/s |
| Sliding along a wall | one entry for 41 frames |
| Three placed objects on `essay`, of the types `0`, `1` and `2` | kind `0x80`, with the index of the placed object |
| Spawned kart, simulated kart | one contact with the player's, whichever drove into the other |
| Simulated kart into a wall | in the contact list, also while the player was in the pit |
| Two simulated karts | only in the hit records, −5.00 m/s; closed one second after the last touch |

Not covered: two real players, contacts in the rain, more than 20 contacts at once.

## Runtime check: moved objects and friction (2026-12-23, `release14`)

On `essay` in a test session, window shown, with a script that used the hook's functions. The kart was put on the grass at (30, 125) and sent off at 8 m/s in the direction of x, again for each row.

| In its way at x = 38 | Fastest and slowest speed, place after 2.6 s |
| -------------------- | -------------------------------------------- |
| Nothing | 7.9 to 7.1 m/s, x = 49.4 |
| A hay bale of the track, moved there | stopped at x = 36.2, back at 0.7 m/s |
| The same bale, hidden there | 7.9 to 7.1 m/s, x = 49.2 |
| A cone, moved there | from 7.6 to 6.2 m/s within 1.3 m, x = 46.7 |
| The same cone, hidden there | 7.9 to 7.1 m/s, x = 49.2 |
| Nothing, after both were put back | 7.9 to 7.1 m/s, x = 49.4; the list of all objects was the same as before |

Own boxes in a row as a wall, hit at an angle of 18° with 10 m/s, position after 1.6 s:

| Friction | Result |
| -------- | ------ |
| `0` (three runs) | slid along the wall: 13 m on, heading along it, 6.0 to 7.8 m/s |
| `300`, the default (two runs) | turned towards the wall and stopped after 6 m |
| `1500` (two runs) | thrown round to the other side of the wall's direction after 5 m |

Bounce from `0` to `1` on a box hit head on at 6 m/s: back at 0.63 to 0.77 m/s, no clear difference, as [seen before](hook-points.md#inline-hooks).

## Unknowns

- Whether solid things must be changed in world 2 too when the local server checks something against it. Alone on the track, changes to world 1's solid things worked without it.
- The last float of a `.trp` material.
