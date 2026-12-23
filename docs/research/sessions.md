# Sessions and race logic

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of the decompiled and disassembled executable (Hex-Rays export), and a [runtime check](#runtime-check). Statements are read from the code unless marked "inferred" or "observed".

How the game runs events, sessions, laps, penalties and classifications, and where a script finds them. The structs that reach plugins are in [plugin-data.md](plugin-data.md).

## What a script can do with it

| Goal | How | Tried |
| ---- | --- | ----- |
| Read the session, its state, laps, results, penalties of every kart | Read the client's event struct at `0x5BC1A0` ([layout](#event-struct)), or call the [getters](#getters) | yes |
| Know the finish line, splits and speed trap | Read `0x5BC534`, `0x5BC558`, `0x5BC57C`, `0x5BC5A0` once the player has joined. `TrackCenterline` gives `0` outside replays | yes |
| Know the checkpoints | Only the server has them: `0x5744B0` (count) and `0x5744B4`. That covers offline play, where the server runs in the same process | yes |
| Know the start lights and flags | Call `0x1409e0` (lights), `0x140d90` (pit light), `0x13ff10` (flags of a kart) | yes |
| See the green light | Poll the state: it goes from `32` to `16`. `RaceSessionState` does not come at a standing start | yes |
| Start a session offline | Call `0x139000(session, 0, server time)` on the server; see [Trying a race alone](#trying-a-race-alone) | yes |
| Disqualify a kart offline, only in a race | Call `0x131790(race number)` | yes |
| Give a penalty offline, only in a race | Call `0x12fb40(0x572410, race number, offence, float seconds)`, or `0x12fe60(0x572410, race number, offence)` for a drop to last | yes |
| Change laps, minutes, lines, checkpoints offline | Write them in the server's struct at `0x572410` (and the client's, for the display) | laps, minutes, a checkpoint |

On someone else's server a script can only read: the server decides, and its struct is not in the player's process.

## Server and client

The race logic runs on the **server**; the client shows what the server reports. Offline sessions work the same way, with a local server in the same process (observed: both structs were filled).

| | Server | Client |
| - | ------ | ------ |
| Event struct (302,464 bytes, same layout) | `0x572410` | `0x5BC1A0` |
| Tick | `0x13ad60`, from game event 7 (`0xad9b0`) | `0x142040`, from game event 25 (`0x93290`), every 30 ms |
| Timed session, race, test session | `0x138370`, `0x134830`, `0x1319f0` | only counts the time |

The server reports through the callback pointer at `0x5BC190` (it holds `0x9b2f0`), called as `(code, data)`. The client gets the same code and data in game event 43 (`0x91430`):

| Code | Size | Report | Client handler | Plugin callbacks |
| ---- | ---- | ------ | -------------- | ---------------- |
| 1 | 40 | lap completed | `0x85db0` | `RunLap`, `RaceLap` |
| 2 | 16 | lap timing started | `0x85c80` | |
| 3 | 24 | split | `0x86300` | `RunSplit`, `RaceSplit` |
| 4 | 20 | speed trap | `0x864d0` | `RaceSpeed` |
| 5 | 452 | session starts | `0x85550` | `RaceSession` |
| 6 | 28 | session state | `0x857d0` | `RaceSessionState` |
| 7 | 44 | change of state, penalty | `0x86580` | `RaceCommunication` |
| 8 | 4 | entry removed | `0x86c30` | `RaceRemoveEntry` |
| 9 | 12 | entry added to the session | `0x86cf0` | |
| 10 | 608 | starting grid | `0x86d30` | |

A hook on the server callback sees each decision before it is sent. While the client loads (`0x410184` set), the messages are queued (`0x870e0`) and handled later by the `connection` screen (`0x87260`).

Lap report (code 1): race number, session, group, flags, session time at the end of the lap (s), lap time (s), split 1, split 2 (s), speed (m/s), laps done; 4 bytes each.

## Event types and sessions

The event type is the first `int` of the struct.

| Type | Event | Sessions |
| ---- | ----- | -------- |
| `1` | testing | `0` waiting, `1` testing: no length, state always `0`. The test session is this one, with session `1` (observed) |
| `2` | race event, also a quick race (qualify and final only) | `0` waiting, `1` practice, `2` qualify, `3` warmup, `4` qualify heats, `5` second chance, `6` prefinal, `7` final |
| `4` | challenge | `0` waiting, 120 s; then either `1` practice, in minutes, or `2` race, in laps. **The race never ends by its laps**: `0x12f220` marks karts as finished only with type `2` (observed: length 1, still running after 2 laps). It ends when every kart has retired or is disqualified |

Opening a [replay](replays.md#what-plugins-get) file sends `RaceEvent` with type `-1` (`0xef5a0`).

**Session `0`** is the time before the first session, or an empty server: the console calls it `WAITING`. When the last kart leaves, the server goes back to it (`0x13acb0`), unless the setting `force_start` (`0x9C`) is on.

**Order** (`0x12d3a0`): practice, qualify, warmup, prefinal, final; sessions without a length are left out. A server starts a timed session by itself as soon as an entry is there, or at once with `force_start`. It does not start a race from session `0`: that takes an admin. Only a resumed event (`resume` in the server's file) starts its next session by itself, also a race, after 15 minutes. After the last session the same session starts again (observed: the final came back with state `256`); a dedicated server also asks `0x139b00` whether the event is over.

**Groups.** Practice, qualify and warmup are split into groups when there are more entries than the group size (36, or fewer if the track has fewer pit or grid stalls). There is room for two groups.

**Heats and second chance** are in the code but do not run in `release14`: the event start (`0xa8de0`) sets their laps to `0`, and `0x1338b0` refuses to start them.

**Race length** (`0xa8de0`). The final's length is given in laps, or in percent of the race distance: `floor(km × percent / 100 × 1000 / track length) + 1` laps. The distance is the shortest `[race] length` (km) in the `.ini` files of the karts allowed on the server; stock karts have 10 to 30. With percent, the prefinal always gets the final's laps divided by 1.5, rounded up; with laps, only if it is set to `-1`.

**Console** of a server (`0xad010`): `!start practice`, `qualify`, `warmup`, `qualifyheat`, `secondchance`, `prefinal`, `final`; `!black <id>`, `!eject`, `!kick`, `!admin`, `!track reset`. An admin's client asks for the same through game event 17 (`0xb27d0`).

## Session states

Names from the server's live feed (`0xad9b0`).

| State | Name | Race | Practice, qualify, warmup |
| ----- | ---- | ---- | ------------------------- |
| `4096` | `GRIDEDITING` | an admin orders the grid; only with the setting `grid_edit` (`0xA0`). Ends with [`0x13ea00`](result-exports.md#functions-that-change-something) (observed) | |
| `8192` | `GRIDEDITINGCOMPLETE` | 5 s, then `256` | |
| `256` | `PRESTART` | karts go to their grid stalls, at most 120 s | |
| `128` | `WARMUPLAP` | warm-up lap, if set | |
| `2048` | `ROLLINGSTART` | rolling start, if set | |
| `32` | `STARTSEQUENCE` / `COMPLETE` | start lights | over, 5 s, then the next session |
| `16` | `INPROGRESS` | race | running |
| `512` | `RACEOVER` | over, for the minutes at `0x84` (default 3) | |
| `1024` | `COMPLETE` | 5 s, then the next session | |

A public header names `64` "sighting lap"; no code here sets it.

### Race, step by step

1. **`256`.** Ends when every kart has stood in its grid stall for 6 s, or after 120 s.
   - A kart in the pit holds it up (observed), unless its player is away (entry `0x154`). At the end, karts still in the pit become DNS (observed).
   - A kart that has been on track for 5 s and is not wholly in its stall is disqualified for a jump start (observed, also with 4 cm outside). The 5 s are not counted anew: a kart still on track from the session before, outside its stall, was out at once. So was the kart of an away player, although it stood in the pit (both observed).
2. **`2048`, `128` or `32`**: rolling start, else warm-up lap, else the lights.
3. **`128`.** Lasts `ceil(grace time × 1.5 / 60,000)` minutes ([grace time](#event-struct) at `0x390`; observed: 2 minutes on a 588.5 m track). Ends early when every kart has crossed the line once and stood in its stall for 6 s (observed).
4. **`32`.** Lasts 6 s plus a random 2 to 5 s (observed: 9,070 and 8,337 ms). [Jump starts](#penalties) are judged here.
5. **`16`.** All karts' first lap is timed from the green light, not from the line (observed). The first kart to complete all laps ends the race; each other kart finishes at its next crossing. After the grace time, the rest count as finished too. When every kart has finished or is out, the state changes at once (observed).
6. **`512`**, then **`1024`** (observed: 60 s with the setting at `1`, then 5.0 s).

Going back to the pit in the states `2048`, `128`, `32` and `16` retires the kart (observed in `128` and `16`). When all karts are out, the race ends as soon as it reaches `16`, so a rolling start went to `512` within 60 ms, while the start lights still ran their full time (both observed).

**No message for the green.** The switch from `32` to `16` is made by the client itself when the time is up (`0x142040`). `RaceSessionState` already said `16` when state `32` began, since `0x857d0` passes `32` on as `16` in races (observed). A challenge's race passes on `32`, and nothing at the green (observed). At a rolling start the server does send `16` (observed).

### Timed sessions

- The session time counts down to `0`. A lap started before that may be finished, for at most the grace time; a lap started later does not count. Observed: a lap that ended 32 s after the time was up counted.
- 10 s after the last kart is done, the state goes to `32`; 5 s later the next session starts (both observed).

### Rolling start

The karts drive one lap behind the leader, then through the **corridor**: the last `corridors_length` metres before the finish line (`.rdf`; default 70, and no stock track sets it). The race starts when all karts still in have crossed the line once and are in the corridor.

| Where | Rule | Consequence |
| ----- | ---- | ----------- |
| Outside the corridor, from 8 s after the start of the state | The leader: 20 to 60 km/h. Other karts: below 60 km/h, checked only while they are ahead of the leader | See below |
| Same | Not too far behind the leader: position × 10 m while the leader is within 100 m before the corridor, growing to position × 30 m elsewhere. The second kart has position 1 | Drop to last; a kart with nobody behind it is disqualified |
| In the corridor | 30 to 50 km/h, every kart | See below |
| In the corridor | Each kart in its own lane, 2.5 m wide. The lane's middle is at `0x424` for even grid positions (from 0) and at `0x428` for odd ones | A corner of the wheelbase outside by more than 0.5 / 1.0 / 1.5 m: 3 s / 10 s / disqualified |
| At the start of the race | No overtaking | 10 s per kart overtaken, up to two; more is a disqualification |

**Speed limits.** The excess adds up in km/h × s, apart for too fast and too slow. Every full 2 become 1 s of penalty; above 20 in all, the kart is disqualified.

Tried with one kart: standing still after the start of the state led to a disqualification for being too slow after 9.0 s, at a sum of 20.4; a stretch at 65 km/h gave 3 s, one slightly too slow 1 s. In the corridor, 1.5 m beside the lane's middle gave 3 s, and 3 m beside it a disqualification on entering; both fit the limits above with the kart's width. The rules that need several karts are only read.

## Laps

- **Lines.** Finish line, splits, speed trap and checkpoints are segments across the track. `0x14bf20` tests whether the kart's path between two ticks cuts one, and interpolates the moment, so times are finer than a tick. A line crossed backwards must be crossed back before it counts again.
- **Start.** Outside races, timing starts at the first crossing of the finish line; the splits and speed traps before it do not count. The first `RaceSpeed` thus comes on the first lap (observed).
- **A lap needs** both splits, the speed trap, and no visit to the pit (`0x12ef00`). Otherwise a race does not count the lap at all, and its time runs on into the next one; a timed or test session counts it with lap time `0`.
- **Missed checkpoints** are the game's track limits: there is no test for wheels off the track. Each checkpoint has a penalty in seconds in the `.rdf`; the missed ones are added up (`0x12d2f0`).

| | Race | Timed and test session |
| - | ---- | ---------------------- |
| Lap with a missed checkpoint | counts, lap time kept, flag "invalid" set, time penalty of the sum, rounded up (observed) | counts, lap time `0`, flag "invalid" **not** set (observed) |

So a plugin must treat both `invalid = 1` and `lap time = 0` as an invalid lap. Online, a [gap in the connection](connection-quality.md#laps-and-splits) at a checkpoint or split has the same effect (observed). The game does the same for the best lap (`0x148c60`).

Stock tracks have 3 to 14 checkpoints, mostly with 5 s, some with 6, 10 or 12.

## Penalties

A result holds up to five penalties. A sixth offence disqualifies the kart (reason `1`).

| Offence | Name | When | Penalty |
| ------- | ---- | ---- | ------- |
| `1` | jump start | in the last 3 s of state `32`: kart not wholly in its stall, turned more than 8°, or faster than 0.5 m/s | 10 s (observed). Earlier than that: disqualified |
| `2` | cutting | race lap with missed checkpoints | sum of the `.rdf` penalties (observed: 5) |
| `3` | rolling start: speeding | see above | time (observed) |
| `4` | rolling start: too slow | see above | time (observed), or drop to last |
| `5` | rolling start: corridor crossing | see above | 3 (observed) or 10 s, given when the race starts |
| `6` | rolling start: overtaking | see above | 10 s per kart |

Penalty types: `0` time in **seconds**, `1` drop to last; its value counts such drops in the session, and the kart dropped later is placed further back. **A drop counts only between two karts without a completed lap** (`0x14c620`, read); from the first lap on it changes nothing. Time penalties are added to the race time when the classification is made; they do not change the lap times.

Kart state and reason of a disqualification:

| State | Meaning | | Reason | Meaning |
| ----- | ------- | - | ------ | ------- |
| `0` | racing | | `0` | jump start |
| `1` | DNS (observed) | | `1` | too many offences (observed) |
| `2` | retired (observed) | | `2` | rolling start: speeding |
| `3` | disqualified (observed) | | `3` | rolling start: too slow (observed) |
| | | | `4` | rolling start: corridor crossing (observed) |
| | | | `5` | rolling start: overtaking |
| | | | `6` | race director (observed with `0x131790`) |

## Classification and gaps

- **Race** (`0x14c800`): more laps first, then the earlier end of the last lap plus time penalties. Before the first lap, the grid order counts, with karts dropped to last behind. Retired karts are ranked by their laps; behind all come the disqualified ones, then DNS.
- **Timed** (`0x14a670`): best lap; on a tie, the one set first. Karts without a lap are ordered by race number. `0x14d910` makes the combined ranking of the groups.
- **Grid** (`0x1323d0`): the prefinal's result, else the qualify ranking, else the order of the entries. Karts that are not there go last.
- **Gaps** in a race (`0x1458c0`) change only at the finish line: a time if the kart is less than a full lap behind, taken at the last lap both have done, else a number of laps. A kart that has finished gets the difference in laps if there is one. They are `0` for the leader, when the other kart is DNS, retired or disqualified, and in a challenge.

## Flags and lights

`0x13ff10(race number, out int a, out int b)`, for a kart on track (`0x12db70` is the server's twin):

| `a` | Flag | When |
| --- | ---- | ---- |
| `1` | yellow | an incident at most 200 m ahead |
| `2` | green | no yellow, and an incident at most 150 m behind |
| `4` | blue | neither, and in a race after its first 10 s a kart with more laps is at most 100 m behind |

An incident is a kart slower than 10 m/s on track area `0`, the track itself (not the pit lane), in races only after 10 s.

| `b` | Flag | When |
| --- | ---- | ---- |
| `2` | green | first 20 s of the warm-up lap or rolling start (observed) |
| `16` | white | the kart is about to start, or has just started, its last lap |
| `32` | chequered | the time of a timed session is over |
| `64` | chequered | the kart is about to finish its last lap, or the race is over (observed) |

`16`, `32` and `64` show only from 200 m before the finish line to 100 m after it (observed). Yellow and green for an incident were observed in a test session with a [simulated driver](two-clients.md#simulating-other-drivers): a standing kart ahead gives yellow, one behind green, and one that moves at 15 m/s neither. The HUD also knows `8`, black; nothing sets it.

`0x1409e0(out int)`, the start lights:

| Value | When |
| ----- | ---- |
| `1` to `4` | number of lights: at 2, 3, 4 and 5 s of state `32`; `4` stays until the start (observed) |
| `5` | green: first 20 s of a race with a standing start (observed) |
| `4` | also in `256` before a warm-up lap or rolling start and in a challenge, and in `2048` after 20 s (observed for the rolling start) |

`0x140d90(out int)`, the pit exit light: `2` green while a session runs (also in a test session), nothing after the end of a race, `1` red in `256`, `128` and `32`, and when a timed session is over (observed).

The lamps on the track are set from these by `0x19940` and `0x19b10`; the flags are drawn by `0x1ad80`.

## Event struct

Offsets from `0x5BC1A0` (client) or `0x572410` (server). All fields are 4 bytes unless noted.

| Offset | Content |
| ------ | ------- |
| `0x00` | event type |
| `0x04` | event name, `char[100]` |
| `0x68`, `0x6C`, `0x70` | practice, qualify, warmup minutes |
| `0x74`, `0x78`, `0x7C`, `0x80` | laps of qualify heat, second chance, prefinal, final |
| `0x84` | minutes of state `512` |
| `0x88`, `0x8C` | warm-up lap, rolling start (flags) |
| `0x90` | group size |
| `0x98` | most karts in a prefinal or final: at most 34 |
| `0x9C` | `force_start` of a server: sessions start and go on without karts. `1` in a test session (observed) |
| `0xA0` | `grid_edit`: the admin may edit the grid before a race |
| `0xA4`, `0xA8`, `0xAC` | challenge: `0` practice or `1` race; practice minutes; race laps |
| `0xB0` | a resumed event, 628 bytes, server only: number of entries, their race numbers and more. `0x17C`: the last session done; the order goes on after it. `0x320`: the last session to run (`pause_session`), `0` for the final |
| `0x324` | physics world |
| `0x328` | track id, `char[100]` |
| `0x38C` | track length, `float` |
| `0x390` | grace time after the finish in ms, server only: length × 50 + 30,000 (observed: 59,424 for 588.5 m) |
| `0x394`, `0x3B8`, `0x3DC`, `0x400` | finish line, split 1, split 2, speed trap, 36 bytes each: `float` position along the centre line, left, right, and two world points (x, y, z). The client has the points of the finish line only (observed) |
| `0x424`, `0x428`, `0x42C` | lateral positions of the two corridor lanes, corridor length (`float`) |
| `0x430`, `0x454` | pit entry and pit exit line |
| `0x478`, `0x47C` | number of pit stalls; stalls, 72 bytes each |
| `0x128C`, `0x1290` | number of grid stalls; stalls, 72 bytes each |
| `0x20A0`, `0x20A4` | number of checkpoints; checkpoints, 40 bytes each: a line as above and the penalty in seconds (`float`, `+0x24`). Server only (observed) |
| `0x2874`, `0x2878` | number of entries; [entries](#entry-576-bytes), room for 50 |
| `0xC608`, `0xC60C` | current session and group |
| `0xC610`, `0xC614` | next session and group, server only |

The first 176 bytes are the event's settings; `RaceEvent` and the server's join message carry them.

A stall: position along the centre line, lateral, angle, four corners (x, y, z each), direction (x, y, z). A positive lateral position is on the right (observed).

### Session records

`0x149300(struct, session, group)` returns the record.

| Offset | Record |
| ------ | ------ |
| `0x9900` | type `1` |
| `0xC618` | types `2` and `4`, session `0` |
| `0xF320`, `0x155D8`, `0x1B890` | practice, qualify, warmup; the next group 11,528 bytes later |
| `0x21B48` | heats, up to 10 groups |
| `0x3E958`, `0x41660`, `0x44368` | second chance, prefinal, final |
| `0x47070` | challenge sessions `1` and `2` |

`0x14D30`, `0x1AFE8` and `0x212A0` hold the groups of practice, qualify and warmup: the number of groups, the entries per group (two `int`), and 50 race numbers per group. At `+0x19C` follows the combined ranking (`0x14d910`): 50 × 36 bytes with the race number, the group, the best lap (24 bytes) and its number.

### Entry (576 bytes)

| Offset | Content |
| ------ | ------- |
| `0x00`, `0x28`, `0x68`, `0x88` | driver name, kart name, kart short name, categories (strings) |
| `0xC4` | race number |
| `0xC8` | has left; kept for the results |
| `0xCC` | index of its pit stall, `-1` for none |
| `0xD0` | `1` in the pit, `0` on track |
| `0xD4` | ms on track (counts on the server only, observed) |
| `0xD8` | no position received yet |
| `0xDC` | position, `float[3]`: the middle of the front axle (observed) |
| `0xE8` | position one tick before |
| `0xF4` | direction it faces, `float[3]` |
| `0x108`, `0x10C` | position along the centre line and lateral, in metres |
| `0x110` | speed, m/s |
| `0x11C` | four corners (x, y, z each): the corners of the wheelbase, front first |
| `0x14C` | bit 0: incident, bit 2: about to be lapped |
| `0x154` | the player is away: no input for 300 s (observed) |
| `0x158` | the lap is spoilt by a pit visit |
| `0x15C` | checkpoints passed in this lap, `int[50]`, server only |
| `0x224` | lap timing: `0` running, `1` not started, `2` waiting for the race to start |
| `0x228` | session time at the start of the lap, in s (`float`) |

### Session record (11,528 bytes)

| Offset | Content |
| ------ | ------- |
| `0x00` | in use |
| `0x04`, `0x08` | the two letters of a heat, `0` = A |
| `0x0C` | state |
| `0x10`, `0x14` | number of entries; race numbers, `int[50]` |
| `0xE0` | [results](#result-184-bytes), 184 bytes each, in the order of the race numbers above |
| `0x24D0` | starting grid: race number per position, `int[50]` |
| `0x2598`, `0x259C` | server: how many of them are there, those behind had left; `1` once the grid is made (read) |
| `0x25A8`, `0x2670`, `0x2738` | the grid of the admin's preview, and by how many places he moved each one, in two lists; `int[50]` each (read) |
| `0x2800`, `0x2804` | most laps done by a kart, laps of the race |
| `0x2808`, `0x280C` | the leader has finished, ms since then |
| `0x2810` | random part of the start sequence, ms |
| `0x2814` | how long all karts have been ready in state `256` or `128`, ms |
| `0x2818` | number of drops to last |
| `0x281C` | session time when the state last ended, ms |
| `0x2828`, `0x282C` | length of the state, time in it, ms |
| `0x2830` | classification, race numbers |
| `0x28F8` | ranking by best lap, only in races; in timed sessions the classification is that |
| `0x29C0` | ranking by ideal lap, only in timed sessions |
| `0x2A88` | rankings by sector, `int[3][50]`, only in timed sessions |
| `0x2CE0`, `0x2CE4`, `0x2CE8` | conditions, air temperature, track temperature |
| `0x2CEC`, `0x2CF0` | wind speed, wind direction |

### Result (184 bytes)

| Offset | Content |
| ------ | ------- |
| `0x00`, `0x04` | state, reason of a disqualification ([values](#penalties)) |
| `0x08` | laps done |
| `0x0C` | has made a jump start |
| `0x10`, `0x14` | line crossings before the start and in the race |
| `0x1C`, `0x20` | rolling start: excess speed not yet penalised, and in all (km/h × s, `float`) |
| `0x24`, `0x28` | the same for too slow |
| `0x2C` | has finished |
| `0x30`, `0x34` | number of the best lap, of the lap with the best speed; `0` for none |
| `0x38` | numbers of the laps with the best sectors, `int[3]` |
| `0x48` | pointer to the laps, 24 bytes each |
| `0x50`, `0x54` | number of penalties; penalties, 20 bytes each: offence, lap (from 0), type, value, unused |

A lap: flags (bit 0: invalid), split 1, split 2, lap time, session time at its end (`float`, s), speed (`float`, m/s).

## Getters

Functions of the client that only read its struct. They return `0`, or `1` when there is nothing to tell; `out` are pointers. Read from the code; those of the first two rows were also called at runtime.

| Function | Arguments | Gives |
| -------- | --------- | ----- |
| `0x13ff10` | race number, out, out | [flags](#flags-and-lights) |
| `0x1409e0`, `0x140d90` | out | start lights, pit light |
| `0x144370` | out `int[5]` | session, group, two heat letters, state. The letters are only written for heats |
| `0x1444d0` | out | session time in ms. Time left: timed session in state `16`, race in states `256`, `128`, `32`. Time passed: timed session in state `32`, race in the other states, test session. Observed for a race in `256`, `32` and `16`. `0x1468c0` gives the time passed in a timed session (read); more in [result-exports.md](result-exports.md#session-time) |
| `0x144140`; `0x144180` | out; index, out | number of entries; race number of an entry |
| `0x144290` | race number, four out strings | driver, kart, short name, categories |
| `0x146d90`, `0x146e80` | session, group, out | length in minutes, in laps |
| `0x146810` | race number, session, group, out | laps done |
| `0x144ef0` | race number, session, group, out lap, out | last lap, and how many earlier laps were faster (`-1` without a time) |
| `0x1450f0` | race number, session, group, out lap, out | best lap and its number |
| `0x1473c0`, `0x1477d0` | session, group, position from 0, out | race number at a position of the classification; of the best-lap ranking (races only) |
| `0x1471d0` | race number, session, group, out | position, from 0 |
| `0x141660` | race number, session, group, out, out | state and reason |
| `0x141c10` | race number, session, group, out | number of penalties |
| `0x141d60` | race number, session, group, index, four out | offence, lap, type, value of a penalty |
| `0x1455c0` | race number, session, group, offset, out `float` | gap between the best laps, in s |
| `0x1458c0` | race number, session, group, offset, out `float`, out | race gap in s and in laps |

`offset` is `0` for the gap to the leader, `-1` to the kart ahead, `1` to the one behind.

The server's versions and further getters, such as any lap, ideal lap, best sectors, race time and the start of the current lap, are in [result-exports.md](result-exports.md#getters).

## Trying a race alone

A test session can be turned into a race, which helps to test scripts. The steps, on the main thread:

1. In both structs, set `0xC608` (session) to `0`, `0x00` (type) to `2`, `0x80` to the laps, `0x84` to `1`, `0x90` to `36`, `0x94` to `6`, `0x98` to `10`, and the other lengths and flags to `0`.
2. Fill the race's weather at `0x410168` (`int` conditions, then `float` air temperature, track temperature, air density, wind) from the test session's at `0x410120` ([layout](effects-and-weather.md#the-weather-record)). With the air density at `0`, the motor gives no power (observed). Fill the server's record for races at `0x562FD8` the same way (the test session's is at `0x562F90`); without it, the [live feed and the XML export](result-exports.md) show `0` for both temperatures (observed).
3. Place the kart in its grid stall with engine call 481 ([engine-calls.md](engine-calls.md#placing-a-vehicle)). The point it places is the middle of the front axle (observed). Stall 0 is at `0x5736A0`.
4. Call `0x139000(7, 0, t)`, with `t` from `0x562F80` (`int`, the server's time).

`0x139000` returns `0` when it starts the session, else `1`: with event types `1` and `4`, and for a session without a length. If a session is running, it ends that one and starts the new one 5 s later (observed).

The same works for a timed session (its minutes in step 1, its number in step 4), a warm-up lap (`0x88`) and a rolling start (`0x8C`). Weather for them: qualify `0x410138`, warmup `0x410150`, all races `0x410168`; on the server `0x562FA8`, `0x562FC0`, `0x562FD8`.

With `0xA0` set to `1` in both structs, the race starts in state `4096`. `0x13ea00(7, 0, -1, t, 0, 0, 0)` keeps the grid as it is and moves on to `8192`, then `256` follows (observed).

**Back to the test session**, also from the middle of a race: in both structs, write `1` to the type, the test session's own numbers to `0x68`–`0xAC`, and `0` to the session. The server starts testing on its next step; until then the client reports session `0` for one frame (observed). Also write `1` to the lap timing (`0x224`) of every [entry](#entry-576-bytes) of the server: the start of a test session (`0x1317d0`) doesn't, unlike that of other sessions (`0x1330e0`) (read). A lap that runs would go on while the session's time begins at 0 again, so its splits and its time come out negative (observed). After state `1024` there are 5 s of game time for it before the same session starts again.

A kart placed exactly in the middle of its stall when the race starts let state `256` end after 11 s in one run (observed; expected were 6 s of standing).

## Runtime check

Runtime check (2026-12-22, `release14`; the probe on the test track, nobody at the controls). Expected beforehand: the values the code predicts, as noted here.

- **Test session.** Five laps driven, one of them with the first checkpoint moved away in the server's struct. The struct fields marked "observed" were read from dumps of both structs and matched the `.rdf`.
- **Races.** The test session was turned into a race as above, several times: a kart outside its stall, a standing start, one to four laps, a start 2.8 s too early, a lap with a missed checkpoint, a race up to its restart, and `0x131790`.
- **A second, independent series** repeated the most important claims and added: a qualify session of 1 minute followed by the final, a warm-up lap, rolling starts (standing still, too fast, too slow, beside the lane), retiring, DNS, an away player, the penalty functions, and a challenge's practice and race.

Observed, besides the marks above:

- A lap with a missed checkpoint: `RunLap` `4, 0, 0, 0` in the test session (lap, invalid, time, rank); `1, 1, 49637, 1` in the race, just after `RaceCommunication` with offence `2` and time `5`.
- The early start: `RaceCommunication` with offence `1`, lap `0`, time `10`, at the green light. With both penalties, `RaceClassification` showed 15,000 ms.
- `RaceSplit`, `RaceSpeed` and `RaceLap` carried session `7`, group `0` in the final.
- `0x12fb40` with 4.2 s gave 5 s; the sixth penalty disqualified the kart with reason `1`. `0x141f30` then gave a sum of 20 s for four of them.
- The challenge's practice started by itself after session `0`, whose waiting time was `0` here.

Checked separately, in [result-exports.md](result-exports.md#runtime-check): the client's race gap with an added entry that has no kart (0.7191 s, then 1 lap), and grid editing with mode `-1`.

A race with two karts, with overtaking and the gap at the line, is in [two-drivers.md](two-drivers.md#plugin-callbacks).

Not covered: blue flags, lapped karts and the distance to the leader; groups; ordering the grid with mode `1`; a real server.

## Unknowns

- Everything listed as not covered; it is read from the code only.
- What the setting at `0x94` does.
- How a player sees and hears flags and lights; only a person can check that.
