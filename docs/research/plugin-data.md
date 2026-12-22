# Plugin callback data

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays), then checked at runtime; see [Runtime check](#runtime-check). Rows marked "observed" rest on those runs.
- Second source: the game maker's public plugin example, <http://www.kartracing-pro.com/downloads/krp_example.c> (fetched 2026-12-22), for data version `6` and interface version `9`, the ones `release14` asks for. Rows marked "header" rest on its comments

The layouts of the structs the game module passes to the `.dlo` plugin callbacks, read from the code that fills them. The callbacks, their sizes and engine calls are in [plugin-interface.md](plugin-interface.md); `RunTelemetry`, `RaceTrackPosition` and `Draw` are described there too.

Field names come from the code: where a value is read, how it is converted, and the strings next to it. Where a name rests on less than that, the row says "inferred". All fields are 4 bytes unless they are strings; strings are `char[100]`, null-terminated. Times the game module converts from seconds (`float × 1000.0` to `int`) are in milliseconds.

## Traps for script authors

- **Read strings only up to the zero.** The bytes after it are leftovers (observed).
- **An invalid lap has two forms.** In a race: `invalid = 1` and a lap time. In a timed or test session: `invalid = 0` and lap time `0` (observed). Check both.
- **`RaceLap`'s best-lap marker is off by one**: it marks the second-best lap. Work out the best lap from the lap times, or from `RunLap`'s rank.
- **`RaceCommunication` leaves unused fields unset.** Read only the fields that belong to its type. Its numbers differ from the header's.
- **The gap in `RaceClassification` can be negative**: in a timed or test session, a driver without a lap has minus the leader's best time there (observed). Check for a best lap first.
- **Changing the weather during a session sends no callback** (observed); see [live-conditions.md](live-conditions.md#plugins).
- **`RaceClassification` holds garbage in a challenge** (event type `4`): only its head is valid (observed).
- **The green light sends no callback** at a standing start; see [sessions.md](sessions.md#race-step-by-step).
- **`TrackCenterline`'s race data is `0`** outside replays; read the lines from the event struct instead.
- **A challenge's race does not end by its laps** in `release14`; see [sessions.md](sessions.md#event-types-and-sessions).

## Shared values

Several structs carry the same values.

**Event type** (`int`): the first `int` of a 176-byte struct at `0x5BC1A0`, which the game module copies whole (`0x142d20`, `0x142ce0`). It selects how the session records are laid out (`0x149300`):

| Value | Sessions |
| ----- | -------- |
| `-1` | replay; only in `RaceEvent` (`0xef5a0`, header) |
| `1` | testing: session `0` is waiting, session `1` the test session. The header says "always 0", but the callbacks carried `1` (observed) |
| `2` | race: sessions `0`–`7`, see below |
| `4` | challenge: session `0` waiting, `1` practice with a length in minutes, `2` race with a number of laps |

What the sessions are and how they follow each other is in [sessions.md](sessions.md).

**Session** (`int`), with event type `2`. The names come from the server commands in `0x7dbf0` (`start practice`, …) and from the CSV export names in `0x857d0`:

| Value | Session | Length given as |
| ----- | ------- | --------------- |
| `0` | waiting: before the first session, or nobody on the server | |
| `1` | practice | minutes |
| `2` | qualify | minutes |
| `3` | warmup | minutes |
| `4` | qualify heat | laps |
| `5` | second chance heat | laps |
| `6` | prefinal | laps |
| `7` | final | laps |

**Session group** (`int`): the index of a session among several of the same kind. The CSV export names practice, qualify and warmup files with group + 1, and qualify heats with two letters that `0x144c60` derives from the group.

**Session state** (`int`): a value per session record (its `int` at `+0xC`). It is always `0` in a test session and in session `0`. The names are those of the server's live feed (`0xad9b0`); more in [sessions.md](sessions.md#session-states).

| Value | Timed session (practice, qualify, warmup) | Race (sessions `4`–`7`, challenge session `2`) |
| ----- | ----------------------------------------- | ----------------------- |
| `4096`, `8192` | | an admin orders the grid; done |
| `256` | | pre-start: the karts go to the grid; the session time counts down from 120 s (observed) |
| `128` | | warm-up lap; the session time counts down, from 180,000 or 120,000, by the track's length (observed) |
| `2048` | | rolling start (observed) |
| `32` | over: `0x857d0` writes the CSV export, and the session time counts up from 0 (code and observed) | start lights, 8 to 11 s; the session time counts down (observed). `RaceSessionState` passes it on as `16` in sessions `4`–`7` |
| `16` | running; the session time is the remaining time (code and observed) | running; the session time is the elapsed time (observed) |
| `512` | | over: `0x857d0` writes the CSV export; the session time counts up from 0 (code and observed) |
| `1024` | | completed, 5 s before the next session (observed) |

**Conditions** (`int`) and two `float`: `0` clear, `1` cloudy, `2` rain, then the air and the track temperature in °C. They come from the session's [weather record](effects-and-weather.md#the-weather-record) (`0x7d510`), the same one the game passes to the physics with engine call 369 when a session starts (`0x85550`).

**Lap record** (24 bytes), one per lap in each entry's list: the `float` at `+0x4` and `+0x8` are the split times, `+0xC` is the lap time, `+0x14` the speed from `RaceSpeed`. `+0x0` holds flags (bit 0: invalid), `+0x10` the session time at which the lap ended, in seconds.

**Speeds** are in metres per second: the HTML export multiplies them by 3.6 for km/h and by 2.23694 for mph (`0x3cf60`); the header says the same.

**Lap number and lap index**: `RunLap` and `RaceLap` count laps from 1. `RaceSplit` and `RaceSpeed` carry the index of the lap in progress, counted from 0, so their lap `0` belongs to `RaceLap` lap 1 (observed).

## `EventInit` (748 bytes)

Built in `0x87260` (`connection` screen) when the player joins an event, test sessions included, and at the end of `0x8f2d0`, when a spectator changes to driver. The kart values from `0x12C` to `0x150` are copies from the [kart description](setup.md#kart-description) that engine call 490 returns; "description" below means that buffer.

| Offset | Content |
| ------ | ------- |
| `0x000` | driver name, `char[100]` (the first non-empty of three profile strings at `0x66D514`, `0x66D578`, `0x66D9E9`) |
| `0x064` | kart id, `char[100]`: the kart's folder name under `karts\` |
| `0x0C8` | kart name, `char[100]`: `name` from the kart's `.ini` |
| `0x12C` | drive (description `+0x1D14`): `0` direct, `1` clutch, `2` gearbox. Observed `1` for a KF1 kart, `2` for a KZ1 |
| `0x130` | number of gears (`+0x1D10`), `0` without a gearbox. Observed `0` and `6` |
| `0x134` | maximum engine speed in RPM (`+0x1D28` × 60). Observed `15999` and `14000` |
| `0x138` | first rev limiter in RPM (`+0x1D20` × 60), `0` without one (`+0x1D1C` is `0`). Observed `15999` and `0` |
| `0x13C` | shift speed in RPM (`+0x1D2C` × 60). Observed `12000` and `13600` |
| `0x140` | `1` if the kart has a radiator cover that can be adjusted (`+0x1D30`), else `0`. The header calls it the cooling: `0` air, `1` water. Observed `1` (KF1) |
| `0x144` | best engine temperature in °C (`float`, `+0x1D34`). Observed `50` (KF1) |
| `0x148`, `0x14C` | lower and upper limit of the temperature alarm in °C (`float`, `+0x1D38`, `+0x1D3C`). Observed `40` and `60` (KF1) |
| `0x150` | largest fuel load in litres (`float`): least + step × number of steps (`+0x08`, `+0x0C`, `+0x10`). Observed `9` (KF1) |
| `0x154` | categories, `char[100]`: `cat` from the kart's `.ini`, up to three, joined (`0x152a0`) |
| `0x1B8` | a string from the kart slot (`+0x154`), `char[100]`: the dashboard (header). `"mychron4"` (observed) |
| `0x21C` | track id, `char[100]`: the track's folder, or `folder/layout` (`0x67B900`, `0x67B920`) |
| `0x280` | track name, `char[100]` (track table at `0x950158`, entry `+0x20`) |
| `0x2E4` | track length in metres (`float`), from engine call 315 for physics world 1 (`0x1e5770`: world `+0x6C`). Observed: it equals the sum of the `TrackCenterline` segment lengths |
| `0x2E8` | event type |

## `RunInit` (120 bytes)

Built when a track screen opens (`0x1243d0`, `0x12c880`), right after the kart is placed (engine call 482).

| Offset | Content |
| ------ | ------- |
| `0x00` | session (`0x5C87A8`) |
| `0x04` | session group; `0` with event types `1` and `4` |
| `0x08` | conditions |
| `0x0C`, `0x10` | air and track temperature in °C. After a [complete live weather switch](live-conditions.md#the-complete-weather-switch), the next `RunInit` has the new conditions and temperatures (observed: `2`, `14.0`, `16.5`) |
| `0x14` | setup name, `char[100]` (`0x66CB64`), with a prefix: `*` for unsaved changes (observed), `\` for a shipped setup, `:` for the server's; empty for the kart's defaults. More in [setup.md](setup.md#names) |

## `RunLap` (16 bytes) and `RaceLap` (40 bytes)

Both are built in `0x85db0` from one network lap message. `RunLap` is sent only for the local kart (the message's race number matches the local slot, `0x67AD10`) and only while `0x67AD0C` is `0`.

`RunLap`:

| Offset | Content |
| ------ | ------- |
| `0x00` | lap number, from 1 (message `+0x24`; observed) |
| `0x04` | invalid lap: bit 0 of the message's flags, as `0` or `1`. Set only for race laps with a missed checkpoint (observed: `0` and lap time `0` in a test session, `1` with a lap time in a race) |
| `0x08` | lap time in ms |
| `0x0C` | 1 + the number of this driver's earlier laps that were faster (`0x144ef0`), so `1` for a personal best; `0` when the lap has no time. Observed: laps of 65.4 s, 55.9 s and 60.6 s gave `1`, `1`, `2`. Invalid race laps are compared as well |

`RaceLap`:

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group |
| `0x08` | race number |
| `0x0C` | lap number, from 1 (observed) |
| `0x10` | invalid lap (`0` or `1`) |
| `0x14` | lap time in ms |
| `0x18`, `0x1C` | split 1 and split 2 in ms (observed: the same values as `RunSplit`) |
| `0x20` | the lap's speed from `RaceSpeed` (`float`; observed) |
| `0x24` | `0`, `1` or `2`. The code sets it only when exactly one of the driver's earlier laps was faster (`0x144ef0` reports `1`), and then `2` if this driver leads the session (`0x1473c0`, `0x1477d0`), else `1`. Observed: `0` for the laps of 65.4 s and 55.9 s, `2` for the slower 60.6 s after them. The header calls it `m_iBest`: `1` a personal best, `2` the overall best. The code compares the count of faster laps with `1` instead of `0`, so the value comes with the second-best lap (inferred: a bug). In event type `4` only `1` occurs (read) |

## `RunSplit` (12 bytes) and `RaceSplit` (24 bytes)

Both are built in `0x86300` from one split message. `RunSplit` is sent only for the local kart, like `RunLap`.

`RunSplit`:

| Offset | Content |
| ------ | ------- |
| `0x00` | split index |
| `0x04` | split time in ms |
| `0x08` | split time minus the same split of the driver's best lap, in ms; on the first lap, the split time itself (observed) |

`RaceSplit`:

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group. In a test session not set by the server, so any value (observed: `313`) |
| `0x08` | race number |
| `0x0C` | lap index, from 0 (observed) |
| `0x10` | split index |
| `0x14` | split time in ms |

## `RaceSpeed` (20 bytes)

Built in `0x864d0`. The speed is stored in the lap record at `+0x14` (`0x14c170`).

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group |
| `0x08` | race number |
| `0x0C` | lap index, from 0 (observed) |
| `0x10` | speed in metres per second (`float`). Observed 29–32 on flying laps with a KF1 kart, 12 on a race's first lap, and 13.9 while the kart was driven at 14 m/s |

`RaceSpeed` came once per lap, when the kart crosses the track's speed trap. Where that is depends on the track: about 0.9 s after the finish line on the first track, 30 m after it on the test track (observed).

## `RaceEvent` (208 bytes)

Built in `0x87260` (`connection` screen) and `0xef5a0` (`replay` screen) from the server's event message. Its first 176 bytes become the struct at `0x5BC1A0` (`0x142ce0`).

| Offset | Content |
| ------ | ------- |
| `0x00` | event type |
| `0x04` | event name, `char[100]` (the message's `+0x4`); empty for a replay (observed) |
| `0x68` | track name, `char[100]` |
| `0xCC` | track length in metres (`float`), as in `EventInit` (header) |

Opening a replay file sends it with type `-1`; closing the file sends `RaceDeinit` (observed). See [replays.md](replays.md#what-plugins-get).

## `RaceAddEntry` (416 bytes) and `RaceRemoveEntry` (4 bytes)

`RaceAddEntry` is built in five places (`0x7fc00`, `0x820d0`, `0x87260`, `0x8f2d0`, `0xef5a0`).

| Offset | Content |
| ------ | ------- |
| `0x000` | race number |
| `0x004` | driver name, `char[100]` |
| `0x068` | kart name, `char[100]`: `name` from the kart's `.ini` |
| `0x0CC` | kart short name, `char[100]`: `short name` from the kart's `.ini` |
| `0x130` | categories, `char[100]` |
| `0x194` | `0`: the game has loaded this entry's kart, but not always its models: when another driver joins while the player is on track, the game builds them only once the player has left the track (`0x7fc00`, `0x93290`; observed with a [simulated driver](two-clients.md#joining-and-leaving)). See [lifetimes.md](lifetimes.md#when-to-do-what). `1`: it has not, and the next two fields are `0`. `1` comes for the entries in the server's messages while joining (`0x87260`), and for a kart in a replay file whose data is not fully loaded (`0xef5a0`). Observed on joining a server: the player's own entry came twice within 1 ms, first with `0`, then with `1`. The header calls it `m_iUnactive`, the driver has left the event; do not rely on that |
| `0x198` | number of gears, from the [kart description](setup.md#kart-description) (engine call 527), as `EventInit` `0x130` |
| `0x19C` | maximum engine speed in RPM, as `EventInit` `0x134` |

`RaceRemoveEntry` (`0x86c30`) carries the race number only. When a driver who has done a lap leaves, it does not come at once, but it can when a session starts (observed), see [two-drivers.md](two-drivers.md#when-the-other-driver-leaves). The game's handler for a driver who leaves (`0x846f0`) sends no `RaceAddEntry`.

## `RaceSession` (444 bytes)

Built in `0x85550` when a session starts, and in `0x87260`.

| Offset | Content |
| ------ | ------- |
| `0x000` | session |
| `0x004` | session group |
| `0x008`, `0x00C` | the two groups of a heat, `0` = A, `1` = B, …; only for session `4`. For other sessions not written, so stack garbage (observed) |
| `0x010` | session state |
| `0x014` | length in ms (minutes × 60,000), for sessions with a length |
| `0x018` | number of laps, for sessions with laps |
| `0x01C` | number of entries (up to 50) |
| `0x020` | race numbers of the entries, `int[50]` |
| `0x0E8` | the starting grid: the race number at each position (`0x147480`; session record `+0x24D0`), `int[50]`. `0` in a timed session (observed), `-1` in a testing event. Both lists hold garbage behind the last entry (observed) |
| `0x1B0` | conditions |
| `0x1B4`, `0x1B8` | air and track temperature in °C |

## `RaceSessionState` (16 bytes)

Built in `0x857d0`.

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group |
| `0x08` | session state |
| `0x0C` | length of the state in ms (header: session length, `0` for no limit). Observed: `180000` and, on a shorter track, `120000` with state `128`; the length of the start lights with state `32` in a challenge's race; else `0` |

For sessions `4`–`7`, a state of `32` is passed on as `16`, and `0x0C` as the length `0x146d90` reports, which is `0` for these sessions. Observed: in a race, `RaceSessionState` came with `128`, `16` and `512`; the `32` that `RaceClassification` showed for 11 s arrived here as `16`, while the race was not yet running. A second `16` came only at a rolling start, when the race began. In a challenge's race, `32` came as `32` with its length (`8573`), and nothing at the green.

## `RaceCommunication` (40 bytes)

Built in `0x86580`, which also writes the message into the chat. The meanings come from the localized strings it picks (`cc_retired`, `cc_disqualified`, `cc_jumpstart`, …).

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group |
| `0x08` | race number |
| `0x0C` | type: `1` a change of state, `2` a penalty |
| `0x10` | state, with type `1`: `1` DNS, `2` retired, `3` disqualified |
| `0x14` | reason for a disqualification, with state `3`: `0` jump start, `1` too many offences, `2` rolling start speeding, `3` rolling start too slow, `4` rolling start corridor crossing, `5` rolling start overtaking, `6` race director |
| `0x18` | offence, with type `2`: `1` jump start, `2` cutting, `3` rolling start speeding, `4` rolling start too slow, `5` rolling start corridor crossing, `6` rolling start overtaking |
| `0x1C` | with type `2`: index of the lap in which it happened, from 0 |
| `0x20` | with type `2`, the penalty: `0` time, `1` position (dropped to last) |
| `0x24` | with type `2`: the penalty time in **seconds** (observed: `10` for a jump start, `5` for a cut); with a position penalty, how many of these the session has seen so far (observed: `1`) |

The server sets only the fields of the message's type. The others hold garbage (observed). The header's numbers differ: it leaves out reason `2` and offence `2` and counts on from `3`, gives the penalty types as `1` and `2`, and the time in milliseconds. The table follows the code; states `1` to `3`, offences `1` to `5`, both penalty types, and reasons `0`, `1`, `3`, `4` and `6` were observed (penalty type `1` and reason `1` by calling the server's penalty functions).

On joining, `0x87260` passes on the states and penalties the server already has, with all unused fields `0`. So type `1` can come with state `0`, racing (observed).

## `RaceClassification` (20 bytes, entries of 40 bytes)

Built in `0x93290`.

| Offset | Content |
| ------ | ------- |
| `0x00` | session |
| `0x04` | session group |
| `0x08` | session state |
| `0x0C` | session time in ms from `0x1444d0`; whether it counts up or down depends on the session state (see [Shared values](#shared-values)) |
| `0x10` | number of entries (`0x5BEA14`) |

Entry, in the order of the classification (session record `+0x2830`). A driver who has left stays listed with his laps (observed):

| Offset | Content |
| ------ | ------- |
| `0x00` | race number |
| `0x04` | state, for sessions `4`–`7` (`0x141660`): `1` DNS, `2` retired, `3` disqualified; `0` otherwise |
| `0x08` | best lap time in ms |
| `0x0C` | the best lap's speed (`float`, the lap record's `+0x14`; observed: the `RaceSpeed` value of that lap) |
| `0x10` | best lap's number (`0x14ab00`) |
| `0x14` | number of laps |
| `0x18` | gap in ms (`0x1455c0`, `0x1458c0` against position 0): the gap to the leader. In a race it changes only at the finish line. In a timed or test session, an entry without a lap has minus the leader's best time (observed: `-54082` against a best lap of 54,082 ms) |
| `0x1C` | gap in laps, for sessions `4`–`7` |
| `0x20` | sum of the penalty times in ms, for sessions `4`–`7` (`0x141f30`; observed: `15000` for 10 s and 5 s) |
| `0x24` | `1` in the pit, `0` on track (observed; the [entry](sessions.md#entry-576-bytes)'s `+0xD0`) |

With event type `4`, the code fills no entries: they hold stack garbage, with the count set (observed). When there are no session records yet, the entries carry only the race number and `1` at `0x24`.

`RaceClassification` came about every 30 ms, in timed sessions and in races (observed).

## `TrackCenterline`

Built in `0x87260` and `0xef5a0` from engine call 346, which returns the track's segments, seven `float` each.

Segment (28 bytes):

| Offset | Content |
| ------ | ------- |
| `0x00` | type (`int`, converted from the engine's `float`): `0` straight, `1` curve (observed: `0x08` is `0` exactly for type `0`) |
| `0x04` | length in metres (`float`; observed: the lengths add up to the track length) |
| `0x08` | curve radius in metres (`float`), positive to the right, negative to the left; `0` for a straight |
| `0x0C` | heading at the segment's start, in degrees (`float`) |
| `0x10`, `0x14` | start position x and z (`float`) |
| `0x18` | height of the centre line at the segment's **end**, in metres (`float`). The start height is the end height of the segment before; for the first segment, that of the last. The header says "height at the start", but the engine reads it as the end (`0x2545e0`), and so do the stock tracks; see [track-files.md](track-files.md#trp) |

The runtime check confirms the geometry: from one segment's start to the next is the segment's length, in the direction of its heading as `atan2(Δx, Δz)`, the same yaw convention as the kart pose ([engine-calls.md](engine-calls.md#placing-a-vehicle)). A curve turns the heading by its length divided by its radius (in radians): a positive radius turns it up.

Race data (16 bytes), from `0x13fc30`:

| Offset | Content |
| ------ | ------- |
| `0x00` | `0x5BC534`: the finish line's position along the centre line, in metres |
| `0x04`, `0x08` | `0x5BC558`, `0x5BC57C`: the two splits |
| `0x0C` | `0x5BC5A0`: the speed trap |

On every join, all four are `0` (observed): `0x141fc0` clears the event struct just before `TrackCenterline`, and the lines come in a later message (`0x13fd90`). Afterwards the addresses hold them (observed: `60`, `250`, `400`, `90` on the test track, as in its `.rdf`). When a replay is loaded, the four come from the replay's header (`0x158e40`), and saved replays hold the right values (`60`, `250`, `400`, `90` in four files from the test track). So the race data is set there; the callback itself was not watched.

## `RaceVehicleData`

On the track, its fields come from the local kart's slot (`0x67AD10`; `0x121100`, `0x125380`). Only the `replay` screen, which also shows live spectating, takes the slot of the watched kart, `0x5693A4` (`0xf7390`); without one, the race number is `-1` and the rest `0`. All values but the race number are in the slot's copy of the 512 struct; see [game-state.md](game-state.md#live-block).

| Offset | Content |
| ------ | ------- |
| `0x00` | race number |
| `0x04` | `1` on the track, else `0`; the next fields then mean nothing |
| `0x08` | engine speed in RPM (`int`) |
| `0x0C` | gear (`int`), `0` for neutral or no gearbox. Observed `2` and `3` with a KZ1 |
| `0x10` | speed in metres per second (`float`) |
| `0x14` | steering (`float`), from `-1` (left) to `1` (right) |
| `0x18` | throttle (`float`), `0` to `1` |
| `0x1C` | brake (`float`), `0` to `1` |

Steering, throttle and brake were observed in their fields with the controls held. Throttle and brake are the values **after** the driving aids: with automatic idle, the throttle showed `0.216` with the control at `0` (observed).

## Runtime check

Runtime check (2026-12-21, `release14`; Steam's `kart.exe`). A test `.dlo` plugin exported every callback except `RunTelemetry` and `Draw`. It logged each struct decoded with the layouts above and as raw bytes; `RaceTrackPosition` and `RaceVehicleData` only every 2 s.

The player started a server of their own and joined it alone, with a KF1 kart on Circuit International d'Essay. The server was set to a 5-minute qualifying, a warm-up lap and a race with a standing start; it reported them as session `2` (qualify, as the session table says) and session `7` with 2 laps (final: a single race is the final). The player drove three laps in the first and two in the race.

Observed:

- Every exported callback came, except `RaceHoleshot` (as the code says, nothing sends it) and `RaceRemoveEntry`.
- Every size matched the table in [plugin-interface.md](plugin-interface.md#callbacks).
- The order on joining: `RaceEvent`, `TrackCenterline`, `RaceSession`, `EventInit`, then 8 s later `RaceAddEntry` (twice), `RaceCommunication`, and the first `RaceClassification`. `RunInit` and `RunStart` followed when the player drove out.
- Per lap: `RunSplit` and `RaceSplit` at each split, `RunLap` and `RaceLap` at the line, `RaceSpeed` about 0.9 s later.
- At the end: `RunDeinit` when the player left the track; `EventDeinit` and `RaceDeinit` when they left the server; `Shutdown` when the game closed.
- The field values are noted in the tables above as "observed". Where they agree with the static reading, the row was left as it was.

Not covered by that run: other karts on the server, sessions `1` and `3`–`6`, invalid laps, penalties, and event types `1` and `4`.

Second runtime check (2026-12-22, `release14`; the probe on the test track, nobody at the controls): a test session (event type `1`), then that session turned into a race and into a challenge by writing to the game's structs. The method and what was driven are in [sessions.md](sessions.md#runtime-check). It gave the rows above on invalid laps, penalties, the unset fields, and event types `1` and `4`. An independent series added a qualify session, warm-up lap, rolling starts, retiring, DNS and a challenge's race.

A third check joined a session over the network with a second game; the method is in [two-clients.md](two-clients.md). Another driver had driven a lap there and left. Observed on joining:

- `RaceAddEntry` came three times instead of two: also for the driver who had left.
- `RaceCommunication` came twice, and `RaceLap` for the best lap of the driver who had left.
- `RaceClassification` had both entries, `RaceTrackPosition` only the kart on track.

A fourth check fed the client made-up drivers; the method is in [two-clients.md](two-clients.md#simulating-other-drivers). Observed:

- `RaceAddEntry` came once per driver, also when his kart had no models yet, with `0` at `0x194`.
- `RaceTrackPosition` had one entry per kart on the track, the player's first (order of the kart slots). A kart that went off the track was missing at once.
- `RaceVehicleData` came only for the player's own kart.
- `RaceClassification` in a test session: best laps of 54.000 s and 55.500 s gave the gap `1500`.
- `RaceSplit` and `RaceLap` came for the other driver too.
- `RaceRemoveEntry` came with the race number when the server's message `9`/`8` came. A driver who only leaves raises no callback; see [when the server sends it](two-clients.md#joining-and-leaving).

Two and three drivers at once, also in a race, were checked in [two-drivers.md](two-drivers.md#plugin-callbacks). Not covered by any: sessions `1` and `3`–`6` with event type `2`, and `TrackCenterline` in a replay.

## Unknowns

- The callbacks in a race with more than three drivers. With [three](two-drivers.md#plugin-callbacks) they came as with two.
