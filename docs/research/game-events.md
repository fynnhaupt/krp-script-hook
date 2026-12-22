# Game events and screens

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (Hex-Rays). What the runtime checks in [network.md](network.md#runtime-check) saw is marked "observed".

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

The server and client callbacks receive a callback index from the network code and translate it to a game event (server index `0` → event 5, …; client index `19` → event 24, …). Some indices also step a physics world: server index `13` steps world 2 and then raises event 7, client index `20` steps world 1 and then raises event 25, and client index `21` only steps world 1. [network.md](network.md#client-events) lists every index with the event's arguments.

Single-player sessions run through the same client and a server in the same process, so events 5–44 also come when nobody else is there (read; observed for a test session). See [network.md](network.md#alone-or-online).

## Game events

Meanings are read from what the handler does and from the strings it uses. Those marked "inferred" have no other confirmation. Arguments and return values of events 5–44: see [network.md](network.md#client-events).

| Event | Handler | Meaning |
| ----- | ------- | ------- |
| 0 | `0x11d400` | Init of the game module: reads `core` settings, loads `.dli` and `.dlo` plugins |
| 1 | `0x11eed0` | Frame of the game module: runs the current screen's frame function |
| 2 | `0x11f300` | Shutdown: leaves the open screens |
| 3 | `0x11f460` | User interface event: with argument `1` it updates the menu input mode, otherwise it calls the callback registered for the UI panel the event names (see [UI panels](#ui-panels)) |
| 4 | `0x11f7c0` | Telemetry tick for one vehicle: builds `RunTelemetry`'s data |
| 5 | `0xa8de0` | Server: loads the track (`tracks\…\*.roc`, `.lyt`, …) (inferred: event start) |
| 6 | `0xac7e0` | Server: before each physics step, moves the karts' collision bodies in world 2 to the poses the clients reported |
| 7 | `0xad9b0` | Server: tick, every 30 ms. Reads the karts' states, feeds the timing, advances the session, writes the live feed (`CLASSIFICATION`, `TRACKPOSITION`, `CONTACT`) and the replay |
| 8 | `0xa01f0` | Server: a client wants in (`Connection: %s GUID: %s`). Checks it, creates its entry and loads its kart |
| 9 | `0xa39d0` | Server: compares the client's karts and bodyworks with its own |
| 10 | `0xa7300` | Server: a client disconnects or is dropped (`Drop (Connection Timeout)`, …) |
| 11 | `0xa8130` | Server: sends a loading client the whole state of the event |
| 12 | `0xa4280` | Server: a spectator wants to drive. Checks it and loads its kart (`Spectator Join: …`) |
| 13 | `0xa6bf0` | Server: that change is done; sends the setup rules and used tyres |
| 14 | `0xb1b90` | Server: writes the results (`…-entries.html`, `.xml`, `.ini`) and frees the event's karts (inferred: event end) |
| 15 | `0xb2430` | Server: decides whether a poll may run and who may vote |
| 16 | `0xad610` | Server: chat message (`> %s (%s):`) |
| 17 | `0xb27d0` | Server: a command from an admin or a passed poll: start a session, grid order, disqualify, reset the track surface |
| 18 | `0xb2950` | Server: a kart's static data (its setup part) changed |
| 19 | `0xb2a30` | Server: a client sent a block of the track surface |
| 20 | `0xb2b30` | Server: data from a client: tyre wear, or a challenge result (`CHALLENGEDATA`) |
| 21 | `0xb3d80` | Server: the live feed starts; writes the event, entries, session and laps so far (`EVENT`, `ENTRY`, `BESTLAP`, …) |
| 22 | `0xb5eb0` | Server: a block of the track surface from the server it mirrors (inferred) |
| 23 | `0xb5de0` | Server: a session message from the server it mirrors (inferred) |
| 24 | `0x91b20` | Client: sets the local kart's controls, once per frame (see [engine-calls.md](engine-calls.md#where-the-controls-are-set)) |
| 25 | `0x93290` | Client: tick, every 30 ms of network time, after world 1 has been stepped; issues `RaceClassification` |
| 26 | `0x8e2b0` | Client: the server has sent everything needed for loading |
| 27, 28, 36 | `0x8e3c0`, `0x8e410`, `0x8e460` | Client: a client connects (27), has finished loading (28), changes from spectator to driver (36). 27 and 36 load the kart's files |
| 29–33, 37, 38 | `0x8e2d0` … `0x8e540` | Client: messages shown to the player: chat (29, see [engine-calls.md](engine-calls.md#chat)), polls, shared setups, disconnects, ejections, bans, ping warnings (`CC_…` strings) |
| 34 | `0x8f2d0` | Client: the server's answer when the player, a spectator, wants to drive; the handler runs only for `0`, accepted. Creates the kart in physics world 1 (engine call 479) and one vehicle in world 3, and sends `EventInit` and `RaceAddEntry` |
| 35 | `0x91370` | Client: the player's change from spectator to driver is done; clears `0x67AD0C` |
| 39 | `0x84230` | Client: the server starts another event; back to the kart selection (`home/bike_choose`) |
| 40 | `0x91390` | Client: a kart's static data (its setup part) changed |
| 41 | `0x913e0` | Client: a block of the track surface changed |
| 42 | | Client: request for a data check. No case in `0x3beb0`, which returns `1` |
| 43 | `0x91430` | Client: session data (`practice%d`, `qualify%d`, `prefinal`, …); from here come `RaceSession`, `RaceSessionState`, `RaceLap`, `RaceSplit`, `RaceSpeed`, `RaceCommunication`, `RaceRemoveEntry`, `RunLap` and `RunSplit` |
| 44 | `0x962f0` | Client: leaves the session. Destroys the karts (engine call 480), saves trainers, sends `RaceDeinit` and `EventDeinit` |
| 45 | `0x37dd0` | Dedicated server: init. Reads `server.ini`, starts the server and announces it to the master server. See [network.md](network.md#dedicated-server) |
| 46 | `0x3b2d0` | Frame on a dedicated server |
| 47 | `0x3ba90` | Dedicated server: a line typed in the console, or sent by a remote admin; from `0x1a7d30` and `0x1a7dc0`. See [network.md](network.md#dedicated-server) |
| 48 | `0x3bd70` | Dedicated server: shutdown. Stops the server (engine call 771) and frees the content lists |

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

### Callbacks around the screens

Four callbacks are sent when a session is set up, from these functions:

| Function | When | `EventInit` | `RaceEvent` | `TrackCenterline` | `RaceAddEntry` |
| -------- | ---- | ----------- | ----------- | ----------------- | -------------- |
| `0x87260` | the `connection` screen while the client loads (engine call 828 gives `3`); it creates the player's own kart, and works off the events queued in that time, see [network.md](network.md#client-events) | yes | yes | yes | yes |
| `0x8f2d0` | game event 34: the player changes from spectator to driver | yes | | | yes |
| `0x7fc00`, `0x820d0` | game events 27 and 36: another client connects, or changes from spectator to driver | | | | yes |
| `0xef5a0` | entering the `replay` screen (`0xf6d40`) | | yes | yes | yes |

At the start of a test session they came in the order `RaceEvent`, `RaceSession`, `EventInit`, `RaceAddEntry` twice, `RaceCommunication`, all while the `connection` screen was open (observed).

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

Game event 3 has two sources, and its argument tells them apart (`0x11f460`):

- `0`, from `0x16f420`: an event of a panel. The callback reads panel, event, value and widget name from the engine, looks the panel up in the table and calls its callback with these four.
- `1`, from `0x16f530`: the engine asks for the state of the menu input. The answer goes back as four values.

## Unknowns

- How often a HUD panel's callback runs, and what each UI event number means.
- Where the screen switches come from in each case. Traced from the start to the track for a test session: see [launch.md](launch.md#from-the-start-to-the-track).
