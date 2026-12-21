# Plugin callback data

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays). Nothing here was observed at runtime.

The layouts of the structs the game module passes to the `.dlo` plugin callbacks, read from the code that fills them. The callbacks, their sizes and engine calls are in [plugin-interface.md](plugin-interface.md); `RunTelemetry`, `RaceTrackPosition` and `Draw` are described there too.

Field names come from the code: where a value is read, how it is converted, and the strings next to it. Where a name rests on less than that, the row says "inferred". All fields are 4 bytes unless they are strings; strings are `char[100]`, null-terminated. Times the game module converts from seconds (`float × 1000.0` to `int`) are in milliseconds.

## Shared values

Several structs carry the same values.

**Event type** (`int`): the first `int` of a 176-byte struct at `0x5BC1A0`, which the game module copies whole (`0x142d20`, `0x142ce0`). It selects how the session records are laid out (`0x149300`):

| Value | Sessions |
| ----- | -------- |
| `1` | one session record (inferred: testing) |
| `2` | sessions `0`–`7`, see below (inferred: race weekend) |
| `4` | sessions `0`–`2`: session `1` has a length in minutes, session `2` a number of laps (inferred: challenge) |

**Session** (`int`), with event type `2`. The names come from the server commands in `0x7dbf0` (`start practice`, …) and from the CSV export names in `0x857d0`:

| Value | Session | Length given as |
| ----- | ------- | --------------- |
| `1` | practice | minutes |
| `2` | qualify | minutes |
| `3` | warmup | minutes |
| `4` | qualify heat | laps |
| `5` | second chance heat | laps |
| `6` | prefinal | laps |
| `7` | final | laps |

Session `0` has a record of its own; what it stands for is not known.

**Session group** (`int`): the index of a session among several of the same kind. The CSV export names practice, qualify and warmup files with group + 1, and qualify heats with two letters that `0x144c60` derives from the group.

**Session state** (`int`): a value per session record (its `int` at `+0xC`). Three values are visible in the code; they look like bit flags (inferred):

- `16`: running. `0x1444d0` then reports the remaining time (length minus elapsed).
- `32`: for practice, qualify and warmup, the session is over: `0x857d0` writes the CSV export, and `0x1444d0` reports the elapsed time.
- `512`: for sessions `4`–`7`, the race is over: `0x857d0` writes the CSV export.

**Conditions** (`int`) and two `float`: the weather record of the session (`0x7d510`), copied into each session record by `0x147d00`. The `float` are likely the air and the track temperature (inferred).

**Lap record** (24 bytes), one per lap in each entry's list: the `float` at `+0x4` and `+0x8` are the split times, `+0xC` is the lap time, `+0x14` the speed from `RaceSpeed`. `+0x0` and `+0x10` are not known.

## `EventInit` (748 bytes)

Built at the end of `0x8f2d0` (offline event start) and in `0x87260` (`connection` screen). Most kart values come from engine call 490, the local vehicle's 7,520-byte setup buffer (see [engine-calls.md](engine-calls.md)).

| Offset | Content |
| ------ | ------- |
| `0x000` | driver name, `char[100]` (the first non-empty of three profile strings at `0x66D514`, `0x66D578`, `0x66D9E9`) |
| `0x064` | kart id, `char[100]`: the kart's folder name under `karts\` |
| `0x0C8` | kart name, `char[100]`: `name` from the kart's `.ini` |
| `0x12C` | `2` if setup `+0x1D10` is non-zero, else `0` or `1` from another vehicle flag (inferred: drive type, `2` with a gearbox) |
| `0x130` | setup `+0x1D10` (`int`; inferred: number of gears) |
| `0x134` | setup `+0x1D28` × 60, `int` (an engine speed in RPM; inferred: maximum) |
| `0x138` | setup `+0x1D20` × 60 if setup `+0x1D1C` is non-zero, else `0` (RPM; inferred: rev limiter) |
| `0x13C` | setup `+0x1D2C` × 60 (RPM; inferred: shift point) |
| `0x140`–`0x14C` | setup `+0x1D30`–`+0x1D3C`, copied as they are; the engine fills `+0x1D30` with a flag (`0` or `1`). Not known |
| `0x150` | `float`: setup `+0x08` + `+0x0C` × `+0x10` (inferred: fuel capacity) |
| `0x154` | categories, `char[100]`: `cat` from the kart's `.ini`, up to three, joined (`0x152a0`) |
| `0x1B8` | a string from the kart slot (`+0x154`), `char[100]`. Not known |
| `0x21C` | track id, `char[100]`: the track's folder, or `folder/layout` (`0x67B900`, `0x67B920`) |
| `0x280` | track name, `char[100]` (track table at `0x950158`, entry `+0x20`) |
| `0x2E4` | `float` from engine call 315 for physics world 1 (`0x1e5770`: world `+0x6C`; inferred: track length) |
| `0x2E8` | event type |

## `RunInit` (120 bytes)

Built when a track screen opens (`0x1243d0`, `0x12c880`), right after the kart is placed (engine call 482).

| Offset | Content |
| ------ | ------- |
| `0x00` | session (`0x5C87A8`) |
| `0x04` | session group; `0` with event types `1` and `4` |
| `0x08` | conditions |
| `0x0C`, `0x10` | the two weather `float` (inferred: air and track temperature) |
| `0x14` | setup file name, `char[100]` (`0x66CB64`; empty at event start, set by `0x84c20`) |

## `RunLap` (16 bytes) and `RaceLap` (40 bytes)

Both are built in `0x85db0` from one network lap message. `RunLap` is sent only for the local kart (the message's race number matches the local slot, `0x67AD10`) and only while `0x67AD0C` is `0`.

`RunLap`:

| Offset | Content |
| ------ | ------- |
| `0x00` | message `+0x24` (inferred: lap number) |
| `0x04` | invalid lap: bit 0 of the message's flags, as `0` or `1` |
| `0x08` | lap time in ms |
| `0x0C` | 1 + the number of this driver's earlier laps that were faster (`0x144ef0`), so `1` for a personal best; `0` when the lap has no time |

`RaceLap`:

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group |
| `0x08` | race number |
| `0x0C` | message `+0x24` (inferred: lap number) |
| `0x10` | invalid lap (`0` or `1`) |
| `0x14` | lap time in ms |
| `0x18`, `0x1C` | split 1 and split 2 in ms |
| `0x20` | message `+0x20`, copied as it is. Not known |
| `0x24` | `0`, `1` or `2`, from the driver's lap ranking and the entry that leads the session (`0x1473c0`, `0x1477d0`): `2` when this driver leads. What it marks exactly is not settled (inferred: best lap, `2` the overall best) |

## `RunSplit` (12 bytes) and `RaceSplit` (24 bytes)

Both are built in `0x86300` from one split message. `RunSplit` is sent only for the local kart, like `RunLap`.

`RunSplit`:

| Offset | Content |
| ------ | ------- |
| `0x00` | split index |
| `0x04` | split time in ms |
| `0x08` | split time minus the same split of the driver's best lap, in ms |

`RaceSplit`:

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group |
| `0x08` | race number |
| `0x0C` | message `+0xC` (inferred: lap number) |
| `0x10` | split index |
| `0x14` | split time in ms |

## `RaceSpeed` (20 bytes)

Built in `0x864d0`. The speed is stored in the lap record at `+0x14` (`0x14c170`).

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group |
| `0x08` | race number |
| `0x0C` | message `+0xC` (inferred: lap number) |
| `0x10` | speed (`float`; unit not known) |

## `RaceEvent` (208 bytes)

Built in `0x87260` (`connection` screen) and `0xef5a0` (`replay` screen) from the server's event message. Its first 176 bytes become the struct at `0x5BC1A0` (`0x142ce0`).

| Offset | Content |
| ------ | ------- |
| `0x00` | event type |
| `0x04` | event name, `char[100]` (the message's `+0x4`) |
| `0x68` | track name, `char[100]` |
| `0xCC` | `float` from engine call 315 (inferred: track length, as in `EventInit`) |

## `RaceAddEntry` (416 bytes) and `RaceRemoveEntry` (4 bytes)

`RaceAddEntry` is built in five places (`0x7fc00`, `0x820d0`, `0x87260`, `0x8f2d0`, `0xef5a0`).

| Offset | Content |
| ------ | ------- |
| `0x000` | race number |
| `0x004` | driver name, `char[100]` |
| `0x068` | kart name, `char[100]`: `name` from the kart's `.ini` |
| `0x0CC` | kart short name, `char[100]`: `short name` from the kart's `.ini` |
| `0x130` | categories, `char[100]` |
| `0x194` | `0` where the sender has the entry's kart data; `1` in `0x87260` and `0xef5a0` where it does not, with the two fields after it `0` (inferred: inactive) |
| `0x198` | setup `+0x1D10` from engine call 527 for the entry's vehicle (as `EventInit` `0x130`) |
| `0x19C` | setup `+0x1D28` × 60 (as `EventInit` `0x134`) |

`RaceRemoveEntry` (`0x86c30`) carries the race number only.

## `RaceSession` (444 bytes)

Built in `0x85550` when a session starts, and in `0x87260`.

| Offset | Content |
| ------ | ------- |
| `0x000` | session |
| `0x004` | session group |
| `0x008`, `0x00C` | two values of the session record (`+0x4`, `+0x8`), set only for session `4`. Not known |
| `0x010` | session state |
| `0x014` | length in ms (minutes × 60,000), for sessions with a length |
| `0x018` | number of laps, for sessions with laps |
| `0x01C` | number of entries (up to 50) |
| `0x020` | race numbers of the entries, `int[50]` |
| `0x0E8` | one `int` per entry (`0x147480`; session record `+0x24D0`), `int[50]`. Not known (inferred: grid position) |
| `0x1B0` | conditions |
| `0x1B4`, `0x1B8` | the two weather `float` |

## `RaceSessionState` (16 bytes)

Built in `0x857d0`.

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group |
| `0x08` | session state |
| `0x0C` | message `+0x10` (inferred: session time) |

For sessions `4`–`7`, a state of `32` is passed on as `16`, and `0x0C` as the length `0x146d90` reports, which is `0` for these sessions.

## `RaceCommunication` (40 bytes)

Built in `0x86580`, which also writes the message into the chat. The meanings come from the localized strings it picks (`cc_retired`, `cc_disqualified`, `cc_jumpstart`, …).

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group |
| `0x08` | race number |
| `0x0C` | type: `1` a change of state, `2` a penalty |
| `0x10` | state, with type `1`: `2` retired, `3` disqualified |
| `0x14` | reason for a disqualification: `0` jump start, `1` too many offences, `2`–`5` four rolling start reasons, `6` race director |
| `0x18` | offence, with type `2`: `1` jump start, `2` cutting, `3`–`6` four rolling start reasons |
| `0x1C` | message `+0x20`. Not known |
| `0x20` | penalty type: `0` time, `1` position |
| `0x24` | penalty time (`int`, shown as is in the chat; unit not known) |

## `RaceClassification` (20 bytes, entries of 40 bytes)

Built in `0x93290`.

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group |
| `0x08` | session state |
| `0x0C` | session time from `0x1444d0`: the remaining time while the state is `16`, the elapsed time when it is `32` |
| `0x10` | number of entries (`0x5BEA14`) |

Entry, in the order of the classification (session record `+0x2830`):

| Offset | Content |
| ------ | ------- |
| `0x00` | race number |
| `0x04` | state, for sessions `4`–`7` (`0x141660`); `0` otherwise |
| `0x08` | best lap time in ms |
| `0x0C` | the best lap record's `+0x10`. Not known |
| `0x10` | best lap's number (`0x14ab00`) |
| `0x14` | number of laps |
| `0x18` | gap in ms (`0x1455c0`, `0x1458c0` against position 0; inferred: to the leader) |
| `0x1C` | gap in laps, for sessions `4`–`7` |
| `0x20` | penalty time in ms, for sessions `4`–`7` (`0x141f30`) |
| `0x24` | a value of the entry's record (`0x5BC1A0` `+ 0x2948 + 0x240 × i`). Not known |

When there are no session records yet, the entries carry only the race number and `1` at `0x24`.

## `TrackCenterline`

Built in `0x87260` and `0xef5a0` from engine call 346, which returns the track's segments, seven `float` each.

Segment (28 bytes):

| Offset | Content |
| ------ | ------- |
| `0x00` | type (`int`, converted from the engine's `float`) |
| `0x04`–`0x18` | the other six values, copied as they are. Not known |

Race data (16 bytes), from `0x13fc30`:

| Offset | Content |
| ------ | ------- |
| `0x00` | `0x5BC534` (inferred: the finish line's position along the centerline) |
| `0x04`, `0x08` | `0x5BC558`, `0x5BC57C` (inferred: the two split positions) |
| `0x0C` | `0x5BC5A0`. Not known |

## `RaceVehicleData`

Its fields come from the kart slot of `0x5693A4`; see [game-state.md](game-state.md#kart-slots).

## Unknowns

- The meanings marked "not known" or "inferred" above, in particular the setup buffer fields behind `EventInit`, the `RaceLap` marker and the segment values.
- Session `0` with event type `2`, and the sessions of event type `4`.
- The units of speed and penalty time.
- None of these layouts is checked at runtime yet. A test plugin that logs every callback's data during one session would confirm most of them.
