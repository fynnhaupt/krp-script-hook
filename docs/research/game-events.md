# Game events and screens

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays). Nothing here was observed at runtime.

How the engine drives the game module: the game events (`0x3beb0`, see [game-state.md](game-state.md)), where they come from, and the game module's screens, which issue most plugin callbacks.

## Sources of game events

The game events come in groups, by what raises them:

| Events | Raised by | Through |
| ------ | --------- | ------- |
| 0, 1, 2, 45, 46, 47, 48 | the engine's main loop | `0x197c60` … `0x197d60`, one small function per event |
| 3 | the engine's user interface | callbacks `0x16f420` and `0x16f530`, which the game module registers through engine calls 260 and 248 |
| 4 | the physics step | callback `0x16f600`, registered in engine init (see [engine-calls.md](engine-calls.md#physics-step)) |
| 5–23 | the game server | callback `0x16f6f0`, registered through engine call 767 |
| 24–44 | the game client | callback `0x16f970`, registered through engine call 823 |

The server and client callbacks receive a callback index from the network code and translate it to a game event (server index `0` → event 5, …; client index `19` → event 24, …). A few indices raise no event and step a physics world instead: server index `13` steps world 2, and client indices `20` and `21` step world 1.

Only the client raises game event 24, and it ran in the runtime check (see [engine-calls.md](engine-calls.md#runtime-check-overriding-the-controls)). If that session was a single-player one, single-player sessions run through the same client, and most likely through a local server too (inferred; not checked).

## Game events

Meanings are read from what the handler does and from the strings it uses. Those marked "inferred" have no other confirmation; a blank means not yet known.

| Event | Handler | Meaning |
| ----- | ------- | ------- |
| 0 | `0x11d400` | Init of the game module: reads `core` settings, loads `.dli` and `.dlo` plugins |
| 1 | `0x11eed0` | Frame of the game module: runs the current screen's frame function |
| 2 | `0x11f300` | Shutdown: leaves the open screens |
| 3 | `0x11f460` | User interface event: with argument `1` it updates the menu input mode, otherwise it calls the callback registered for the UI panel the event names (see [UI panels](#ui-panels)) |
| 4 | `0x11f7c0` | Telemetry tick for one vehicle: builds `RunTelemetry`'s data |
| 5 | `0xa8de0` | Server: loads the track (`tracks\…\*.roc`, `.lyt`, …) (inferred: event start) |
| 6 | `0xac7e0` | Server |
| 7 | `0xad9b0` | Server: session state (`WAITING`, `PRACTICE %d`, `QUALIFY %d`, `CLASSIFICATION`, …) |
| 8 | `0xa01f0` | Server: a client connects (`Connection: %s GUID: %s`), its entry and kart are loaded |
| 9 | `0xa39d0` | Server |
| 10 | `0xa7300` | Server: a client disconnects or is dropped (`Drop (Connection Timeout)`, …) |
| 11 | `0xa8130` | Server |
| 12 | `0xa4280` | Server: an entry's kart, chassis, engine and tyres are loaded (inferred: entry update) |
| 13 | `0xa6bf0` | Server |
| 14 | `0xb1b90` | Server: writes the results (`…-entries.html`, `.xml`, `.ini`) and frees the event's karts (inferred: event end) |
| 15 | `0xb2430` | Server |
| 16 | `0xad610` | Server: chat message (`> %s (%s):`) |
| 17–20, 22, 23 | `0xb27d0` … `0xb5de0` | Server |
| 21 | `0xb3d80` | Server: event or challenge data (`EVENT`, `CHALLENGE`, `RACE`, `PRACTICE`) |
| 24 | `0x91b20` | Client: sets the local kart's controls, once per frame (see [engine-calls.md](engine-calls.md#where-the-controls-are-set)) |
| 25 | `0x93290` | Client: tick, every 30 ms of network time, after world 1 has been stepped; issues `RaceClassification` |
| 26 | `0x8e2b0` | Client |
| 27, 28, 36 | `0x8e3c0`, `0x8e410`, `0x8e460` | Client: loads an entry's kart files (`karts\…`, `chassis\…`, `engines\…`, `tyres\…`) |
| 29–33, 37, 38 | `0x8e2d0` … `0x8e540` | Client: messages shown to the player: chat (29, see [engine-calls.md](engine-calls.md#chat)), polls, shared setups, disconnects, ejections, bans, ping warnings (`CC_…` strings) |
| 34 | `0x8f2d0` | Client: session start. Creates the karts in physics world 1 (engine call 479) and one vehicle in world 3, and sends `EventInit` and `RaceAddEntry` |
| 35, 40, 41 | `0x91370`, `0x91390`, `0x913e0` | Client |
| 39 | `0x84230` | Client: back to the kart selection (`home/bike_choose`) |
| 43 | `0x91430` | Client: session data (`practice%d`, `qualify%d`, `prefinal`, …); from here come `RaceSession`, `RaceSessionState`, `RaceLap`, `RaceSplit`, `RaceSpeed`, `RaceCommunication`, `RaceRemoveEntry`, `RunLap` and `RunSplit` |
| 44 | `0x962f0` | Client: leaves the session. Destroys the karts (engine call 480), saves trainers, sends `RaceDeinit` and `EventDeinit` |
| 45 | `0x37dd0` | Engine init, before game event 0: reads `global.ini`, `kart.ini`, `usage.ini`, the `mods` folder |
| 46 | `0x3b2d0` | Frame on a dedicated server |
| 47 | `0x3ba90` | Dedicated server settings (`restart`, `whitelist`, `booking`, `entry%d`), from `0x1a7d30` and `0x1a7dc0` |
| 48 | `0x3bd70` | Shutdown: writes `usage.ini` |

Event 42 has no case in `0x3beb0` and returns `1`.

## Screens

The game module's screens are a table of 35 entries at `0x3e98e0`, 40 bytes each:

| Offset | Content |
| ------ | ------- |
| `0x00` | name (string pointer) |
| `0x08` | enter function, called with one argument |
| `0x10` | frame function, called from game event 1 (`0x11a390`) |
| `0x18` | leave function |
| `0x20`, `0x24` | two flags (`int`) |

Screens are numbered from `1` in table order and found by name (`0x11a220`). `0x11a420`, `0x11aa10`, `0x11ad70` and `0x11b080` switch screens: they call the old screen's leave function and the new one's enter function. The names: `splash`, `home`, `viewer`, `pit`, `background`, `chat`, `main_menu`, `settings`, `multisetup`, `world_connection`, `multi_world`, `hostsetup`, `time_trial`, `profiles`, `view_replay`, `best_laps`, `multi_pit`, `testing_setup`, `setup`, `replay`, `connection`, `data_mismatch`, `mtrack`, `mtrackm`, `multi_racesetup`, `bike_choose`, `bike_info`, `challenge_world`, `challenge_pit`, `server_connection`, `password`, `photo`, `credits`, `testingday_pit`, `errorpage`.

The screens that matter for plugins:

| Screen | Enter | Frame | Leave | Plugin callbacks |
| ------ | ----- | ----- | ----- | ---------------- |
| `mtrack` (on track, testing) | `0x1243d0` | `0x123cd0` | `0x1249e0` | enter: `RunInit`, `RunStart`; frame: `RunStop` |
| `mtrackm` (on track, race session; inferred) | `0x12c880` | `0x12c060` | `0x12d130` | enter: `RunInit`, `RunStart`; frame: `RunDeinit` |
| `replay` | `0xf6d40` | `0xf7390` | `0xfe110` | frame: `RaceTrackPosition`, `RaceVehicleData`, `Draw`, `SpectateVehicles`, `SpectateCameras` |
| `setup` | `0xda5b0` | `0xda8c0` | `0xda920` | |

## UI panels

`0x11f640(out handle, panel name, callback)` loads a UI panel (a `uidef`) and records its callback in a table of 50 entries at `0x66C4E0` (handle, callback; 16 bytes each). Game event 3 calls the callback of the panel the UI event belongs to.

The track screens register these panels:

| Screen | Panel | Callback | Plugin callbacks |
| ------ | ----- | -------- | ---------------- |
| `mtrack` | `testing_hud` | `0x121100` | `RaceTrackPosition`, `RaceVehicleData`, `Draw` |
| `mtrack` | `test_panel` | `0x11fcd0` | `RunStart`, `RunStop`, `RunDeinit` (inferred: the pit panel's buttons) |
| `mtrackm` | `idd_multi_hud` | `0x125380` | `RaceTrackPosition`, `RaceVehicleData`, `Draw` |
| `mtrackm` | `test_panel` | `0x124b00` | `RunDeinit` |

So the HUD callbacks (`Draw` and the two before it) run while the engine draws the HUD panel, through game event 3 (inferred).

## Unknowns

- The meaning of the server and client events marked blank.
- Which UI events reach game event 3, and how often a HUD panel's callback runs.
- Where the screen switches come from in each case. Traced from the start to the track for a test session: see [launch.md](launch.md#from-the-start-to-the-track).
- `EventInit`, `RaceEvent` and `TrackCenterline` are also sent from `0x87260` and `0xef5a0`, which belong to the `connection` and `replay` screens; when those run is not traced.
