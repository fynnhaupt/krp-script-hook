# Replays, trainers and lap records

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of a decompiled and disassembled export of the unpacked executable, and [runtime checks](#runtime-check).

How the game records a session, what is in a `.rpy` file, how the `replay` screen plays it, and what else keeps lap data: trainers (the game's ghosts), best lines, best laps and CSV files. Terms as in [game-state.md](game-state.md), [game-events.md](game-events.md) and [plugin-interface.md](plugin-interface.md). "512 struct" is the kart state described in [vehicle.md](vehicle.md#the-512-struct).

Marks: "observed" was seen at runtime, "inferred" is a conclusion. Everything else was read in the code.

## What a script can do

| Goal | How |
| ---- | --- |
| Save what was recorded so far | `0x158510(path, -1, -1)`, at any time in a session, with any path (observed). See [Saving](#saving) for its traps |
| Save a part | the same with a start and an end in milliseconds; use multiples of 30 (observed) |
| Open the replay of the running session | `0x11a5d0("replay", 0)` from the pit (observed) |
| Open a file | check it with `0x1585b0(path, out)`, write its path to `0x66C200`, then `0x11a5d0("replay", 1)` from the menu (observed), see [Opening a file](#opening-a-file) |
| Instant replay | `0x11a5d0("replay", 5)` on track (observed) |
| Seek | write milliseconds to `0x66ECD4` (observed) |
| Pause, speed, backwards | write `0x66ECDC` (observed), see [Playback state](#playback-state) |
| Pick kart and camera | write `0x5693A4` and `0x56939C`, or export `SpectateVehicles` and `SpectateCameras` |
| Close the replay | `0x11aa10()` (observed) |
| Read a file outside the game | the [file format](#the-rpy-file) is complete below; every byte of five test files was decoded |
| Change a file | the game loads it: there is no checksum. A file cut short by a tool, with another driver's name and every kart moved by 2 m, played like that (observed) |
| Record the physics, 500 samples per second | [The kart's own data log](#the-karts-own-data-log), unused by the game |
| Race against a recorded lap | [Trainers](#trainers) |
| Draw a ghost of one's own | [kart-models.md](kart-models.md#recipe-a-ghost) |

Call these on the main thread, at a point where no screen function runs (see [launch.md](launch.md#where-to-call-from)).

Limits:

- There is no video export: no string and no function for it.
- A replay is played back, not simulated. No `RunTelemetry`, lap or split callbacks come from it.
- A file plays only with the same track: two check values must match. A kart that isn't installed ends the loading with an error.

## Recording

Every session is recorded into memory, all karts at once. Nothing is written to disk until someone saves (the dedicated server can do it by itself).

- **Rate:** one frame every 30 ms (33.3 per second), in the client's network tick `0x93290`. The dedicated server does the same in `0xad9b0`.
- **Time:** milliseconds since the recording began, which is when the session is joined. `0x155ae0(&start, &end)` returns what is available; the end is 30 ms before the last recorded frame.
- **Buffer:** a ring of `[core] replay` megabytes in `global.ini` (× 1,000,000 bytes, default 20, at most 512; value at `0x66D154`). Dedicated server: `[core] replay` in its own file, default 10. When it is full the oldest frames go, and the start moves forward.
- **Size:** one kart took 33 KB per second while exhaust smoke was in the air and 7 KB per second without (observed, test track). So 20 MB hold roughly 10 to 50 minutes of one kart.

### Saving

`0x158510(path, start, end)` saves the recording, with `-1` for the beginning or the end of what there is. **It returns `0` whether it worked or not** (observed):

- If the folder doesn't exist, nothing is written.
- If the start lies after the end, an empty file is left, and it stays open until the game closes.

So check the result with `0x1585b0(path, out)`. It returns `0` for a readable file and fills in 72 bytes: track id, layout (32 bytes each), length of the recording in whole seconds, creation time (`int` each). For the empty file it returned `1` (observed).

### The recorder

The recorder is a generic part of the engine: a set of channels, a ring buffer of frames, and markers. Up to ten exist; pointers at `0x66BF00`, handle = index + 1. The game's handle is at `0x60BDB0` and was `1` (observed). `0x155b10` creates it.

| Engine call | Engine function | Does |
| ----------- | --------------- | ---- |
| 896 | `0x19b9b0` | create (name, data version) |
| 897 / 898 / 899 | `0x19bb20` / `0x19bbf0` / `0x19bce0` | add a value, packed or grid channel |
| 900 / 901 | `0x19bed0` / `0x1a1ce0` | allocate the buffer / destroy |
| 902 / 903 | `0x1a0060` / `0x1a0190` | write / read a list channel |
| 904 / 905 | `0x1a02d0` / `0x1a0480` | write / read one element of a value channel; writing the same value again records nothing |
| 906 / 907 | `0x1a05b0` / `0x1a0710` | count / list the elements the last seek changed |
| 908 / 909 | `0x1a08c0` / `0x1a0df0` | write / read a grid |
| 910 / 911 | `0x1a1010` / `0x1a1260` | write / read a packed element; reading interpolates |
| 912 | `0x1a13b0` | first and last time a packed element was written |
| 913 / 914 | `0x1a14f0` / `0x1a1700` | add a marker / finish it with its data |
| 915 / 916 / 917 | `0x1a1830` / `0x1a19b0` / `0x1a1b00` | read a marker / count / find the nth |
| 918 | `0x1a1c70` | start and end time |
| 919 | `0x19e5a0` | close the frame, advance by 30 ms |
| 920 | `0x19e480` | go to a time |
| 921 / 922 / 923 | `0x1a1f20` / `0x1a2960` / `0x1a33c0` | load a file / save / read only the header |

Fields of the recorder object (1,800,136 bytes): `0x1B7768` marker count, `0x1B7770` pointer to the markers, `0x1B7788` start time, `0x1B77BC` end time including the last frame (both `int`, ms).

## The .rpy file

Folder: `replays` in the user data folder; the save dialog creates it. All numbers are little-endian, and nothing is aligned. There is no checksum, and the whole file is not compressed.

| Field | Size | Content |
| ----- | ---- | ------- |
| magic | 4 | `RPY`, `0` |
| format | 4 | `10` |
| game | 10 | `krp`, filled up with zeros or leftovers; read up to the first zero |
| data version | 4 | `18` |
| creation time | 4 | Unix time |
| header size | 4 | `23744` |
| header | 23,744 | see [Header](#header) |
| start, end | 4 + 4 | ms |
| channel count | 4 | `21` in the files of a test session |
| channels | | per channel: id, kind, element size, count (4 bytes each), then the extras of its kind |
| frame data size | 4 | bytes of all frames |
| start state | | the state before the first frame, channel by channel |
| frames | | |
| marker count | 4 | |
| markers | 40 each | |

The game refuses another format, game name, data version or header size.

The four kinds of channel:

| Kind | Extras in the channel list | Size in the start state | In a frame, after a `u16` count *n* |
| ---- | -------------------------- | ----------------------- | ----------------------------------- |
| `0` list | – | size × count + 2 | *n* elements: the whole list, new in every frame |
| `1` value | – | (size + 2) × count | *n* × (`u16` element, old value, new value) |
| `2` grid | width, height, bytes per cell, tile width, tile height | (size + 2 × tiles) × count | *n* × (`u16` grid, `u16` tile, `u16` length, data) |
| `3` packed | a 35,848-byte packing description, largest packed size (4), then per element: used, first time, last time (4 each) | (size + 2) × count | *n* × (`u16` element, `u8` jump counter, `u16` length, packed bits) |

- **Frame:** length (4), the channels in order, the same length again (4). The length covers only the channels. The repeated length and the old values let the game play backwards.
- **Time of a frame:** frame *i*, counted from 0, holds the state at `start + 30 × (i + 1)` (observed). Between two frames the game interpolates.
- **Grid data** is a raw deflate stream (no zlib header) of the tile's cells, row by row, as byte differences to the state before. The last tile of a row or column is smaller when the grid doesn't divide evenly.
- **Markers:** ten `int`: id, type, time, three keys, four data values.

### Markers

| Type | Written | Keys | Data |
| ---- | ------- | ---- | ---- |
| `1` session (`0x1591b0`) | session starts | – | session, group, two heat values |
| `2` lap (`0x159310`, `0x159360`) | at the start of the lap, finished at its end | session, group, entry index | lap number, lap time in ms |
| `3` contact (`0x1594a0`) | a kart touches another kart (observed with [two drivers](two-drivers.md#contact-between-two-karts), and also in the game of a third who only watched; or a loose object, inferred) | session, group | lead-in in ms: the jump goes this far before the contact (`0x159570`); race number; the other one's race number. `-1` for one that is not a kart |

Only finished markers inside the saved range are saved, so the lap in progress is missing.

Driving into a wall makes no contact marker (observed: 6.7 m/s into concrete). The client watches for contacts with engine call 419 `(1, 1)`, and only a `2` as the second argument includes walls (`0x1e79d0`; inferred which class is a wall). Such a hit is in channel 22.

**The game's own bug:** marker times are saved relative to the start of the file, but neither loading nor the jump list (`0xf1a40`) adds the start back. In a file that starts at 10,000 ms, a lap that began at 15,540 had the marker time 5,540 after loading (observed). The list then goes to the wrong place (read). When you read such a file yourself, add the start.

### Channels

| Id | Kind | Size × count | Content |
| -- | ---- | ------------ | ------- |
| 1 | 1 | 12 × 1 | weather: conditions (`int`), wind speed, direction the wind comes from in degrees (`float`). A session with 5 m/s and 90° gave `1`, `5.0`, `90.0` (observed) |
| 2 | 1 | 4 × 1 | `float` that goes with the wet grid (`0x159070`) |
| 3 | 2 | grid × 3, 1 byte per cell | track surface: `0` groove, `1` marbles, `2` wet |
| 4 | 2 | grid × 1, 2 bytes per cell | deformation. Missing on the test track (observed) |
| 5 | 1 | 4 × 1 | event type; `1` in a test session (observed) |
| 6 | 1 | 32 × 1 | session, group, two heat values, session state, session time in ms, the leader's laps, laps of the session. In a test session the heat values held leftovers (observed) |
| 7 | 1 | 8 × 1 | pit light (`0x140d90`: `1` or `2`; `2` in a test session, observed), start lights (`0x1409e0`) |
| 8 | 1 | 4 × 1 | the flag shown at the line, from `0x13ff10` for all karts: `1` white, `2` and `3` chequered, `4` green; the highest wins, `0` for none (colours inferred) |
| 9 | 1 | 40 × 50 | per kart: last lap (`float` s), laps (`u16` at `4`), best lap (`float` s at `8`), number of the best lap (`u16` at `0xC`), position (`u16` at `0xE`), then six `int`: race time, gap, laps down, state, in the pit (`1`/`0`), a value from `0x148670` |
| 10 | 1 | 68 × 50 | per kart (`0x1555f0`): 12 `int`, chosen steps of the setup: steering ratio, Ackermann, caster left and right, toe, camber left and right, ride height front and rear, track width spacers front and rear, tyre set. Then 5 `float`: two angles per front spindle (512 struct `0x428`, `0x474`, then `0x42C`, `0x478`) and the radiator covering (`0xD8`) |
| 11 | 1 | 4 × 50 | per kart: garage place + 1, `0` for none |
| 12 | 1 | 4 × 50 | per kart: `1` while it is on track (observed) |
| 13 | 3 | packed × 50 | per kart: the [kart state](#kart-state) |
| 14 | 1 | 80 × 4000 | skid marks, one [strip segment](#strip-segments) each |
| 15, 16, 17, 18, 20, 21 | 0 | 36 × up to 1000 | particles (`0x7cd90`): smoke, dust, sand, water, sparks, exhaust smoke. Each: position (3 `float`), a `u16` at `0xC`, colour (4 bytes at `0x10`), three `float` from `0x14`. The exhaust smoke was the bulk of the test files |
| 19 | 0 | 80 × up to 400 | spray trails behind wheels on a wet track (`0x152f00`), as strip segments |
| 22 | 0 | 36 × up to 20 | what karts touch, for the sounds (`0x56390`): see [Contacts](#contacts) |

In channels 9 to 13 the element is the entry index of the header, not the race number. The kart slot has it at `0x9ED0`.

#### Strip segments

Start and end point (3 `float` each), a normal at both, then at `0x30` and `0x32` the width at start and end in millimetres (`u16`), at `0x34` a byte that is not `0` when it joins the segment before, at `0x38` where that one started (3 `float`), at `0x44` and `0x45` the opacity at both ends (bytes), at `0x48` and `0x4C` position in the texture and length.

#### Contacts

| Offset | Content |
| ------ | ------- |
| `0x00` | id; the same as long as the two touch |
| `0x04` | byte: `0` in the frame they meet, else `1` |
| `0x05`, `0x06` | the two materials (bytes) |
| `0x08` | position (3 `float`) |
| `0x14` | speed along the surface (3 `float`) |
| `0x20` | speed across it, m/s; negative when closing in |

A kart that drove into a wall at 6.6 m/s gave a first record with `0` and −6.657 at the wall, then records with `1` as long as it leaned on it (observed). A script can find hits in any replay this way.

### Header

The header is at `0x6060F0` while a session or a replay runs. Names are 32 bytes each; read them up to the first zero.

| Offset | Content |
| ------ | ------- |
| `0x00`, `0x20` | track id, layout |
| `0x40`, `0x44` | two check values of the track (engine call 358). They must match the installed track |
| `0x48` | name of the track's `.pnt` file; empty for `default.pnt` |
| `0x68` | `float` 0–1 that picks one of the track's skies (`0x176b0`). It differs from session to session (observed) |
| `0x6C`, `0x70` | number of places on the starting grid, then 50 × (distance along the track, offset to the side; `float`) |
| `0x200`, `0x204` | number of garage places, then 50 × (distance, offset, angle; `float`) |
| `0x45C`–`0x468` | four `float`, race data as in `TrackCenterline` |
| `0x46C`–`0x474` | three `float`: offsets to the side of the two lanes for a rolling start, and their length (`corridor0`, `corridor1`, `corridors_length` of the track's `.rdf` file) |
| `0x478` | 50 entries × 452 bytes |

An entry. Its order matches the keys of a session's parameter file (names inferred from that and from the values seen):

| Offset | Content | Offset | Content |
| ------ | ------- | ------ | ------- |
| `0` | used | `232` | helmet paint |
| `4` | driver's name | `264` | suit paint |
| `36` | kart id | `296` | suit font |
| `68` | bodywork | `328` | dash |
| `100` | paint | `360` | dash paint |
| `132` | `int`, slot `0x90` | `392` | race number |
| `136` | intake | `396` | string, slot `0x10` (empty in the test) |
| `168` | intake paint | `428`, `432` | flag and time: when the kart left, that is, gave up its garage place. The game doesn't load karts that left before the file starts (`0x154c70`) |
| `200` | helmet | `436`, `440` | flag and time of the last lap data |

`0x158820(entry, out)` copies an entry (424 bytes): race number at `0`, slot `0x10` string at `4`, name at `36`, kart id at `68`, the rest in the order above.

### Kart state

A kart takes about 85 bytes per frame instead of the 5,716 bytes of the 512 struct. The packing description in the file tells how. Use the one from the file: the bounds in it come from the track.

**The description:** an `int` with the number of fields, then 140 bytes per field. Offsets inside a field:

| Offset | Content | Offset | Content |
| ------ | ------- | ------ | ------- |
| `0x00` | type | `0x30` | step of x, y, z (type 6) |
| `0x04` | flags: `1` the value wraps around, `2` it is not carried on past the last frame, `4` it may be the default | `0x3C` | minimum of x, y, z |
| `0x08` | step | `0x48`, `0x54` | maximum, number of steps of x, y, z |
| `0x0C`, `0x10` | minimum, maximum | `0x60` | bits of x, y, z |
| `0x14` | second step | `0x6C`, `0x70` | step and maximum of the length |
| `0x18`, `0x1C` | second minimum, maximum | `0x74`, `0x78` | number of steps and bits of the length |
| `0x20`, `0x24` | number of steps, first and second | `0x7C` | fields that follow the default and are left out |
| `0x28`, `0x2C` | bits, first and second | `0x80` | default, in steps |
| | | `0x84`, `0x88` | groups, fields per group (type 8) |

The last `int` of the description, at `0x8C04`, is the size of the unpacked values.

Minimum and maximum are `float` also for type 1. Bits are read from the lowest bit of the first byte upwards. A number *v* stands for `minimum + v × step`.

| Type | Values | Bits in the packet |
| ---- | ------ | ------------------ |
| 1 | `int` | with flag 4 first one bit: `1` = default. Then the number, unless it was the default |
| 2 | `float` | as type 1 |
| 3 | bool | 1 |
| 4 | angle in degrees, and a rate (second minimum and step) | first bits, second bits |
| 5 | three angles in degrees | a third of the bits for each |
| 6 | position; then a vector as heading − 180°, pitch − 90° and length | x, y, z; first bits, second bits, length |
| 7 | heading − 180°, pitch − 90° | first bits, second bits |
| 8 | which groups are present | first bits: how many; then second bits for each index. Only those groups follow |

The vector of type 6 is `(cos pitch × sin heading, sin pitch, cos pitch × cos heading) × length`.

"Left out": when a field with a count at `0x7C` is at its default, the next fields, as many as the count says, carry no number and stand for step `0`, their minimum. One of them with flag 4 would still have its default bit; no field of the kart state is built that way.

**The fields**, in order, with their offset in the 512 struct. Offsets marked `+` are those of the first wheel; the others follow 188 bytes apart:

| Field | Type | 512 struct | Content and step |
| ----- | ---- | ---------- | ---------------- |
| 0 | 6 | `0x24`, `0x34`, `0x44`; `0x64`–`0x6C` | position, 0.5 mm, inside the track's bounds; velocity up to 78 m/s, 0.075 m/s and 0.1° |
| 1 | 5 | `0x18` | orientation, 0.05° |
| 2 | 2 | `0x58` | steering `-1`–`1`, 0.01 |
| 3–6 | 2 | `0xE4`, `0xE8`, `0xEC`, `0xF0` | how far the chassis bends at each corner, −0.1–0.02, 0.001 |
| 7, 8 | 4 | `0x184`, `0x180`; `0x240`, `0x23C` | rotation of the front wheels, 0.1°, and their speed, −100–360 rad/s, 1 |
| 9 | 4 | `0x480`, `0x47C` | the same for the rear axle |
| 10 | 2 | `0xA4` | engine speed in revolutions per second, 0.75 |
| 11 | 3 | `0xA8` | engine stalled or broken |
| 12, 13 | 2 | `0xAC`, `0xA0` | how far the rev limiter cuts in; throttle the engine gets, 0–1, 0.01 |
| 14–17 | 2 | `0x8C`, `0x90`, `0x94`, `0x98` | throttle, brake, front brake, clutch, 0.01 |
| 18 | 2 | `0x9C` | shift lever, −1–1, 0.01 |
| 19, 20 | 1 | `0xBC`, `0xB8` | shift: `1` up, `2` down, `3` failed; gear |
| 21, 22 | 3, 1 | `+0xF4`, `+0xF8` | wheel on the ground; surface material |
| 23–25 | 2 | – | contact point relative to the wheel, 1 mm |
| 26–28 | 2 | – | velocity at the contact patch (`+0x174`) minus the kart's, 0.1 m/s |
| 29–31 | 2 | `+0x168`, `+0x16C`, `+0x170` | slip ratio and slip angle, each divided by the value of best grip; load divided by a quarter of the weight |
| 32–37 | 2 | `+0x190`–`+0x198`, `+0x1A0`–`+0x1A8` | dirt on the tyre: dust, grass, sand; wear of its three zones |
| 38–88 | | | fields 21–37 for the other three wheels |
| 89 | 2 | `0x12DC` | position of a movable wing, 0–1, 0.01 |
| 90–92 | 1, 2, 2 | `0x1364`, `0x1368`, `0x13B4` | tucked, how far; sideways acceleration in g, averaged over 0.1 s |
| 93–104 | 1, 2 | `0x136C`–`0x1398` | what the driver's two hands and the head do: per part an action and phases of its animation |
| 105 | 8 | | which of 15 groups are present |
| 106–210 | 3, 1, 1, 2, 2, 2, 5 | `0x4F4` + 244 × group | a detachable part such as a bumper: was hit, damage level, came off; position (1 mm) and three angles, from the matrix at `0x500` + 244 × group |

What these fields mean comes from the 512 struct itself; the packing was read and compared.

The jump counter is the byte at `0x13A0` of the struct. When it differs between two frames, the game doesn't interpolate between them but takes the nearer one (`0x19d8b0`), so a kart put back on the track doesn't fly across it. A wheel's angle is interpolated with the help of its speed (`0x1c7c70`).

Reading (`0x1538d0`) clears the 512 struct, fills in these fields and lets the engine work out others from them, such as the wheels' matrices (`0x160aa0`). **Everything else is `0` in a replay**, for example fuel and temperatures.

## Playback

The `replay` screen: enter `0xf6d40`, frame `0xf7390`, leave `0xfe110`. The argument says what to play:

| Argument | Plays | Starts |
| -------- | ----- | ------ |
| `0` | the running session, from the pit | 10 s before the end, playing |
| `1` | the file at `0x66C200` | at the beginning, paused |
| `3` | live, see [Live](#live-spectating) | |
| `4` | the intro; goes to the menu at its end | |
| `5` | instant replay, from the control `SYST_INSTANTREPLAY` on the track screen of a test session (`mtrack`, `0x123cd0`) | 10 s before the end, playing. When it reaches the end, back to the track |

- During `0` and `5` the end of the recording moves on as long as the session does. Whether it does depends on the [pause](game-state.md#pause), which the screen itself doesn't change:
  - **Opened by the game on track,** with the control or from the pause panel, the session is paused first (engine call 834, `0x1630a0(1)`; it works only when the player is alone). Then nothing is recorded, the end stands still, and an instant replay closes itself after its 10 s at normal speed (observed with 834 and `0x11a5d0` called by the probe: 10.2 s, in two checks). Number pad 1 (to the end) closes it at once, and Escape at any time (observed). The pause stays on, so the track screen comes back with its pause panel (observed after Escape).
  - **Opened by a script with `0x11a5d0` alone,** the session goes on. At normal speed the instant replay stays about 10 s behind and never ends by itself; at eight times the speed it caught up and closed (observed). To get what the control does, pause first with 834 `(1)` (observed); the pause stays on afterwards.
- Leaving with `0x11aa10()` goes back to the screen before. From the track screen the same call goes on to the pit without the usual clean-up (observed: the kart stayed on track, and `RunDeinit` did not come), so check the current screen first.

### Opening a file

1. Leave a running session first, so that `0x5722D8`, the number of open screen groups, is `0`. The probe does it from the pit like this, all in one frame (observed): `0x11aa10()`, `0x5722E0` set back to `0` (otherwise the game closes), `0x11ad70("ui", "home/main_menu", 0)`. **Use this way out only once per game:** after the second time the next event had a garbage screen path, and both games in which this was tried crashed later (observed; that this way out is the cause is inferred, see [lifetimes.md](lifetimes.md#runtime-check-2026-12-22-release14)).
2. `0x1585b0(path, out)` must return `0`, and `0x13aa0(out, track, layout)` must find the track. Opening checks neither: `0x158560` ignores a file it can't read (read).
3. Write the path to `0x66C200` and call `0x11a5d0("replay", 1)`.
4. `0x5694B4` holds the error: `0` fine, `1` another version of the track, `2` a kart is missing.

**With a session still open the replay breaks:** the client's tick then goes on recording into the opened file's recorder. The start and end of a file of 18 s kept moving while it was paused, and its oldest frames got lost (observed, after a push of `home/main_menu` without step 1). The file on disk stays as it is.

### Playback state

All `int`:

| Address | Content |
| ------- | ------- |
| `0x56828C` | the screen's argument |
| `0x66ECE0`, `0x66ECC0` | first and last time, ms |
| `0x66ECD4` | position, ms. Clamped to the range in the next frame |
| `0x66ECDC` | speed: `0` paused, `1` normal, the keys go up to `16` and `-16`. Other values work the same way |
| `0x66ECC8` | not `0`: slow motion, the speed is a divisor (`4` = a quarter). **With speed `0` the game crashes** (observed; read: it divides by the speed). So set the speed before this, and set this to `0` before pausing |
| `0x66ECD8` | remainder for slow motion, ms |
| `0x66ECCC`, `0x66ECC4` | start and end of the marked part, ms; `-1` for none. Playback stops at the end mark, or backwards at the start mark (observed), with speed `0`. The save dialog saves only this part |
| `0x66ECD0` | `1`: live. The position then follows the end; set this to `0` first, best with `0xf1920(panel)` |
| `0x5693A4` | slot index of the watched kart |
| `0x56939C` | camera, see [Cameras](#cameras) |

Engine sounds and hits are only heard at speed `1` without slow motion (read).

Useful functions: `0xef480(n)` returns the slot of the *n*th kart, counted from 0 (the last one if *n* is too large), `0xef510(race number)` the slot of a race number (`-1` if there is none). `0xf1110(name)` saves the marked part as `replays\<name>.rpy`, and `0x119080(name)` deletes that file.

### Reading karts in a replay

The game fills the kart slots from the recording in every frame: the 512 struct at slot `0x85A4`, the setup values at `0x9BF8` and "on track" at `0x85A0`. Scripts that read slots therefore work in a replay too, with one trap:

- **In a session that isn't paused (arguments `0` and `5`), the live game writes the same slots first.** At the start of a frame, before the screen runs, a slot can hold the live kart, or zeros while it is in the pit (observed). The recorded state is there after the replay's part of the frame, for example in the plugin callbacks the screen sends.
- With a file there is no session, and the slots held only recorded values (observed).

### What plugins get

Opening a file sends `RaceEvent` with type `-1`, an empty name, and the track's name and length, then `TrackCenterline` and one `RaceAddEntry` per kart; closing it sends `RaceDeinit` (observed, `TrackCenterline` only read). In every mode the screen sends `RaceTrackPosition`, `RaceVehicleData`, `SpectateVehicles` and `SpectateCameras` each frame, and `Draw` with state `2`, or `1` when live.

### Spectate callbacks

Both are optional plugin exports with the calling convention of the other callbacks (see [plugin-interface.md](plugin-interface.md)). The `replay` screen calls them every frame (observed as engine calls 950 and 951), so they work in replays and when spectating, not while driving.

| Export | Arguments | Returns |
| ------ | --------- | ------- |
| `SpectateVehicles` | `(int count, const Entry* karts, int current, int* select)` | `1` to switch to `*select` |
| `SpectateCameras` | `(int count, const char* names, int current, int* select)` | `1` to switch to `*select` |

- An `Entry` is 104 bytes: race number (`int`), driver's name (100 bytes).
- The camera names lie one behind the other, each ended by a zero. The first is `Auto`; they come in the game's language.
- A script without exports can answer engine calls 950 and 951 itself, before the engine asks the plugins: write the index to the fourth argument and return `1` (observed for both, the camera with another index).
- `current` and `*select` are indexes into the list; `current` is `-1` while no kart is watched. A camera index that is too large is lowered to the last one. The first plugin that returns `1` wins (`0x19b870`, `0x19b910`).

### Cameras

With *n* cameras on the kart (*n* at `0x5682CC`; `9` for `c_kf1`, observed), `0x56939C` means:

| Value | Camera | Its values |
| ----- | ------ | ---------- |
| `0` | automatic, the track's cameras | |
| `1`–*n* | on the kart | |
| *n* + 1 | orbit | yaw `0x5682D0`, pitch `0x5682D4` (5–40), roll `0x5682D8`, distance `0x5682B4` (1.5–5.5), field of view `0x569364` (40–80), step size `0x569388` |
| *n* + 2 | free, moves with the kart | offset `0x569358`, `0x56935C`, `0x569360` (±5, 0–5, ±5), yaw, pitch (±40), roll from `0x5682E0`, field of view `0x569390` (40–80), step size `0x5682DC`, mode `0x568274`: `0` keys, `1` mouse |
| *n* + 3 | free roam | position `0x5694C0`, `0x5694C4`, `0x5694C8`, yaw `0x568298`, pitch `0x56829C`, roll `0x5682A0`, field of view `0x56936C` (3–80), step size `0x5694E8` (`1`–`6`), mode `0x569368`: `0` keys, `1` mouse, `2` stays in place and keeps looking at the watched kart. Held within 10 m of the track's bounds, at most 100 m above them and at least 0.1 m above the ground |
| *n* + 4 | VR; not in the list for `SpectateCameras` | |

Positions, angles (degrees) and fields of view are `float`; step sizes and modes are `int`. The list for `SpectateCameras` had 13 names with *n* = 9 (observed). For a kart without loaded detail, *n* is `0`, `1` is free roam and `2` is VR.

For a camera flight, a script sets `0x56939C` to *n* + 3 once and writes the free roam values every frame (read, not tried).

### Keys

Fixed keys on the number pad (read with engine calls 703, just pressed, and 704, held):

| Key | Does | Key | Does |
| --- | ---- | --- | ---- |
| 5 | play | 9 | rewind, up to 16× |
| 0 | pause | 3 | fast forward, 2× to 16× |
| 4, 6 | one frame back, forward | 8 | slow, backwards |
| 7, 1 | to the start, the end | 2 | slow motion, 1/2 to 1/16 |
| / | names above the karts (`0x568290`) | . | next mode of the free camera (keys, mouse, …); read only while one is on |

Right Shift with number pad 1 to 0 picks kart 1 to 10, with − and + the neighbour on the track; the digits 1 to 5 of the top row choose the ten first. Right Alt picks the camera: 1 automatic, 2 orbit, 3 free, 0 free roam, the others the cameras of the kart. Tab opens the classification, Ctrl+Tab the telemetry panel. Space hides and shows the replay's panels, and Escape closes the replay (both observed). Which keys are free for a script is in [script-camera-and-panels.md](script-camera-and-panels.md#keys-free-for-scripts).

The free cameras use 15 controls of the player's profile, named in the table at `0x3cb2a0`: `RPLY_LEFT`, `RIGHT`, `FORWARD`, `BACKWARD`, `UP`, `DOWN`, `ROTATELEFT`, `ROTATERIGHT`, `ROTATEUP`, `ROTATEDOWN`, `ROLL`, `SPEEDUP`, `SPEEDDOWN`, `FOVOPEN`, `FOVCLOSE` (each with the prefix `RPLY_`). Their values are 15 `float` from `0x6F7B20`, in this order.

## Live spectating

Spectating on a server is the same `replay` screen with argument `3`.

- Without a kart of one's own, `0x67AD0C` is not `0`. The server lists open it through the screen group `spectate`; a driver gets there from the pit with `chat/replay`.
- Live, karts come from the slots, not from the recorder. Only karts being received are shown: slot `0x8590` is not `0` for them.
- The player can leave live at any time by seeking, and return with `ID_LIVE`: the client records everything it receives.
- Every client tick sends the id of the watched kart (`0x66C834`, from slot `0x8594`) and the camera's position and view direction (from the matrix at `0x66C838`) to the server through `0x1631d0`, and a flag after 300 s without input (`0x66C888`, time since the last input in ms). Inferred: the server uses them to choose which karts to send, so a camera moved far away by a script may see fewer karts.

In a test session argument `3` worked from the pit with a single kart (observed).

## Trainers

Trainers are the game's ghosts: other karts, drawn from a recorded lap, while driving alone. Files end in `.trn`; the magic is `GHS`.

- **Only in test sessions** (`0x67BA4C`, the [session mode](network.md#alone-or-online), is `0`), and only with `[testing] trainer` in `profile.ini` (default `1`; `0x66E08C`).
- **The best lap** is recorded automatically and saved when the session is left, if it was faster: `profiles\<profile>\trainers\<track>[-<layout>]_<kart>.trn`, where `<kart>` was `KF1` for `c_kf1` (observed). At the next session on that track it is loaded again (observed), even if the track has changed since (`0x35670`, read).
- **Up to ten more** can be added in the pit. They come from `trainers\*.trn` in the user data folder, or from the profile's own best laps of other karts.
- **Lead:** `[testing] trainer_lead` (`0x66E090`, `float`, −1 to 1 s) lets trainers run ahead or behind.
- A trainer starts with the player's lap and disappears at the end of its own. It has no collision (inferred: only drawing code uses it).
- **Near the player's kart** it is hidden or see-through (`0x120010`), measured along the axes of the player's kart:
  - Hidden while it is less than 1.4 m to the side, 1 m up or down and 2 m ahead or behind.
  - From 2 to 10 m ahead, and less than 1 m up or down, its alpha rises from 0.2 to 1. This holds in a corridor that widens from 1.4 to 4 m to each side; towards its edges the alpha rises to 1 too.
  - Everywhere else it is solid.
- **A script can draw a ghost in the same way**, with a model block of its own: see [kart-models.md](kart-models.md#recipe-a-ghost).

| Function | Does |
| -------- | ---- |
| `0x1136a0(int* index, name)` | loads `trainers\<name>.trn` as an additional trainer; a name of `*`, a space and a kart's name takes the profile's best lap with that kart. Returns `0` if it worked. Track, check values and kart must fit; otherwise `1` (observed for a missing file) |
| `0x112da0(name)` | saves the best lap as `trainers\<name>.trn` in the user data folder and creates that folder. Call it only if `0x8F1550` is above 0: the game's dialog checks that, the function doesn't (read) |

Both need a session with trainers (`0x6F7B8C` = `1`, set at the first tick). `0x8F1550` (`float`) is the best lap in seconds, `0x8F6888` is `1` while it is one loaded from a file.

The track screen (`0x121100`) draws trainers from these entries. In each, the recorder is at `4` and the [model block](kart-models.md#the-model-block) at `0x2D0`:

| Entry | Trainer |
| ----- | ------- |
| `0x8E9080` | the best lap, driven in this session; drawn while `0x8F6888` is `0` |
| `0x951080` | the best lap, loaded from its file; drawn while `0x8F6888` is not `0` |
| `0x8FD100` + 34,000 × *i*, *i* from 0 to 9 | the additional ones: also used (`int`) at `0`, lap time (`float`) at `33,736`, name at `33,740` |

### The .trn file

| Field | Size | Content |
| ----- | ---- | ------- |
| magic | 4 | `GHS`, `0` |
| format | 4 | `2` |
| game | 10 | `krp` |
| data version | 4 | `3` |
| header size | 4 | `1176` |
| header | 1,176 | track id, layout (32 bytes each), two check values; from `72` the kart as in a replay entry: kart id, bodywork, paint, `int` at `168`, eight names from `172`; race number at `428`, name at `432`, lap time in seconds (`float`) at `464`, 708 bytes of setup values from `468` |
| count, size | 4 + 4 | samples, and their bytes |
| samples | | per sample: time in the lap (`float`, s), length (`u16`), packed bits, length again (`u16`) |

One sample per client tick, 30 ms apart: 1,544 for a lap of 46.339 s, 32 bytes each (observed). The bits are packed as in the [kart state](#kart-state), but with fewer fields, and **the packing description is not in the file**: `0x33e30` builds it from the bounds of the track. The fields are 0–9, 14–18 and 89–104 of the kart state; some steps and defaults differ. The engine keeps these laps with the calls 888–895 (create `0x16bb60`, destroy, read at a time `0x16bdb0`, append `0x16c1f0`, clear, load `0x16c380`, read the header, save `0x16c7b0`), 1,000,000 bytes at most per lap.

## Best lines

`tracks\<track>[\<layout>]\bestline.tl` holds the racing line that `[aids] bestline` in `profile.ini` (default `1`; `0x66DE8C`) shows on the track. Format, from the ten files in `tracks.pkz`:

| Offset | Content |
| ------ | ------- |
| `0` | `TL`, a space, `0` |
| `4` | number of points |
| `8` | per point two `float`: distance along the centre line and offset to the side, in metres |

The points are about 4 m apart. Without the file, the engine makes a line down the middle with two points per metre (`0x24fff0`).

## Lap records and CSV files

| File | Written | Content |
| ---- | ------- | ------- |
| `profiles\<profile>\records.ini` | when a test session is left, if faster (`0x112550`) | section `[track]` or `[track/layout]`, key kart id, value `<seconds> <Unix time>` (observed) |
| `exports\<YYYYMMDD-HHMMSS>-<track>-<session>.csv` | at the end of a session, if `[export] auto` in `profile.ini` is set (default `0`; `0x66E0A0`). Not for test sessions | "PiBoSo CSV Export" (`0x857d0`, `0x48230`): event, conditions, entries, classification, fastest lap, every lap with splits and speed, penalties. Format: [result-exports.md](result-exports.md#csv) |
| `logdata.csv` | by the plugin `telemetry64.dlo` that comes with the game, not by `kart.exe` | "PiBoSo CSV File": 17 columns of `RunTelemetry` data, from time and distance to the position |
| replays of the dedicated server | at the end of a session, if `[replay] save` is set (`0x995d0`) | `<directory><prefix><YYYYMMDD-HHMMSS>-<session>-<track[_layout]>.rpy`; default folder `replays` |

`<session>` is `practiceN`, `qualifyN`, `warmupN`, `qualifyheatXY`, `secondchanceheat`, `prefinal` or `final`, for replays also `testingday`.

`0x66E0A0` can be set at runtime to get the CSV file without a change to the profile (observed, see [result-exports.md](result-exports.md#csv)).

## The kart's own data log

Engine calls 553, 554 and 555 belong to a log inside a vehicle object, not to the replay recorder. The game never calls them, but they work (observed). It holds far more than `RunTelemetry`, for the kart driven on this machine.

| Engine call | Arguments | Does |
| ----------- | --------- | ---- |
| 553 (`0x1dfc20`) | `(vehicle)` | switches the log on and allocates 207,400,000 bytes: a ring of 50,000 records. Calling it twice leaks the first buffer |
| 554 (`0x1dfc80`) | `(vehicle, out, index)` | copies one record of 4,148 bytes: `0` the oldest, `-1` the newest. Returns `1` if there is none |
| 555 (`0x1dfd50`) | `(vehicle, int* count)` | number of records. Returns `1` while the log is off or the kart is not in the simulation |

`vehicle` is the kart's handle, the `int` at `4` in its slot (`1` for the player's kart in a test session, observed).

`0x1dfda0` writes one record in every physics step of 2 ms, so the ring holds the last 100 s. 5,125 ms of driving gave 2,561 records (observed).

A record, read from the writer; the values of one record fitted the kart where marked "observed". All are `float` but the gear and the flags. Matrices are 64 bytes, vectors 3 `float` in world axes:

| Offset | Content |
| ------ | ------- |
| `0x00`, `0x04`, `0x08` | speed in m/s, engine speed in revolutions per second, gear (`int`) (observed) |
| `0x0C` | point where the air's side and lift force act |
| `0x18`, `0x24` | side and lift force, downforce of the air, in N. The drag is not in it |
| `0x30`–`0x3C` | steer, throttle that makes torque, brake, clutch |
| `0x40`, `0x44` | steer again, and a second steering value in degrees |
| `0x48`, `0x4C` | front and rear ride height, m |
| `0x50`, `0x80` | per wheel, 12 bytes each: contact point, ground normal (observed) |
| `0xB0`, `0xE0`, `0x110` | per wheel: load, lengthwise and sideways force of the tyre, in N, as vectors |
| `0x140` + 756 × wheel | the wheels, see below |
| `0xD10`, `0xD7C` | matrices of the two front spindles, each followed by 44 bytes that were not traced |
| `0xEC0` | matrix of the kart (observed) |
| `0xF00`, `0xF0C` | centre of gravity and its height over the ground (inferred) |
| `0xF10` | wheelbase, m (observed) |
| `0xF14` | acceleration in g, kart axes |
| `0xF20` | load on all wheels, N (observed) |
| `0xF24` | matrix of the driver |
| `0xF64` | matrices of the three bodies of the chassis |
| `0x1024`, `0x102C` | the two hinges between them: angle in degrees each, then its rate in degrees per second each (`0x1d9500`) |

A wheel:

| Offset | Content |
| ------ | ------- |
| `0x00` | matrix |
| `0x40` | load, N |
| `0x44`, `0x48`, `0x4C` | slip ratio, slip angle and camber in degrees |
| `0x64` | angular speed, rad/s |
| `0x68`–`0x70` | three values, not traced |
| `0x74` + 40 × *n* | 15 points of the tyre's surface: position, touches the ground (`int`), the ground below it, its normal |
| `0x2CC` | vertical deflection of the tyre, m, negative when pressed (inferred) |
| `0x2D0`, `0x2DC`, `0x2E8` | contact point, its normal, lowest point of the tyre (inferred) |

## Runtime check

Runtime check (2026-12-22, `release14`; Steam's `kart.exe`), with the probe on the test track `krptest`, kart `c_kf1`, in four runs. Expected beforehand: if the format is right, a decoder that reads the file only through its own lengths and descriptions ends exactly at the last byte, and its positions are those the game showed.

**Format.** A driver script drove for about 140 s with one timed lap. The recording was saved whole and as parts, and decoded with a script:

- Whole (0–149,520 ms): 5,700,471 bytes, 4,984 frames. Parts of 60,000–90,000 and 10,000–70,000 ms: 1,000 and 2,000 frames. No byte was left over, both lengths of every frame agreed, and every old value was the last new value of that element.
- 219 kart positions sampled while driving lay on the decoded path; the nearest frame was never more than 0.19 m away, less than half of what the kart covers in 30 ms at that speed.
- With a replay file open and paused at 69,990 ms and at 100,010 ms, the 512 struct in the kart slot was compared with the decoded frames, interpolated for the second time. All 88 values with an offset in the table above agreed to within a fiftieth of their step or 0.0001, except the three rotations at 100,010 ms, which were up to 0.5° off (inferred: the game uses the rate there).
- The lap marker held lap 1 with 46,338 ms; the game's own best lap was 46.33867 s. The trainer file had the same time.

**A second check of the file format**, with new recordings:

- A session with `temperature=30`, `weather_conditions=1`, wind of 5 m/s and direction `2` (90°). If the two `float` of channel 1 were temperatures, one had to be 30; they were 5 and 90.
- The kart was put 12 m in front of a concrete wall with engine call 481 and drove into it. Channel 22 and the missing contact marker are described above.
- The unpacked length of all 7,958 kart states of the first three files matched their packing description.
- A script cut the 10,000–70,000 ms file to 600 frames, changed the driver's name and added 4,000 steps of 0.5 mm to every x. The game loaded it with error `0`, sent the new name in `RaceAddEntry`, and at 15,000 ms the kart stood at x = −45.285, exactly where the changed file puts it (−47.285 before).
- `0x1585b0` gave `32` for a recording of 32,100 ms.

**Trainers.** After a lap of 54.739 s, `0x112da0` wrote a file of 74,170 bytes into a new `trainers` folder, `0x1136a0` loaded it again as the first additional trainer, with the lap time and name at the offsets above.

**Playback.**

- From the menu, reached as described in [Opening a file](#opening-a-file), files opened with argument `1`, and the range stayed as in the file.
- Position, pause, speeds `4`, `-2`, `16` and a quarter worked by writing the values; the measured speeds were right within a few percent. With marks at 20,010 and 25,020 ms, playback at `-1` stopped at the first and at `1` at the second, both with speed `0`.
- Speed `0` together with slow motion ended the game at once.
- A seek 120 s back took less than 0.2 s.
- One call of `0x11aa10()` that closed argument `0` took 24 s, a later one 0.1 s. The cause is not known; other games ran at the same time. Eight later closes took 0.1 to 0.2 s, and one of a file 0.6 s (observed).

**Keys and the way back to the track** were checked in the runs of [script-camera-and-panels.md](script-camera-and-panels.md#runtime-check): the control for the instant replay, number pad 1, Escape, Space, and which keys the replay asks for with and without a free camera.

**Not covered:** a session on a server and spectating there, more than one kart, contact markers, a wet track, deformation, the save dialog, what the other keys do, the picture itself (the window was minimized), and trainers on screen.

## Unknowns

- What leaves a contact marker besides a kart touching a kart.
- The parts of the 4,148-byte record marked as not traced or inferred.
- Kart state fields 93–104 one by one.
- Why closing a replay once took 24 s. It did not happen again in nine more closes, and the code that runs then only reads the track's light and sky again.
- Only a person can check: how trainers look while driving, and how smooth a scripted camera is.
