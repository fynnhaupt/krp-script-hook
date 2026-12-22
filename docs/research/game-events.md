# Game events and screens

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (Hex-Rays). What was seen in the running game is marked "observed"; the checks are described in [network.md](network.md#runtime-check), [ui.md](ui.md#runtime-check), [replays.md](replays.md#runtime-check) and [setup.md](setup.md#runtime-check).

How the engine drives the game module: the game events (`0x3beb0`, see [game-state.md](game-state.md)), where they come from, and the game module's screens, which issue most plugin callbacks.

## Sources of game events

The game events come in groups, by what raises them:

| Events | Raised by | Through |
| ------ | --------- | ------- |
| 0, 1, 2 | the engine's init, frame and shutdown | `0x197c60` … `0x197d60`, one small function per event |
| 45–48 | a dedicated server (`0x621B88` is not `0`): its init, frame, console and shutdown. Events 0, 1 and 2 don't come there | as above |
| 3 | the engine's user interface | callbacks `0x16f420` (registered per panel through engine call 260) and `0x16f530` (through 248) |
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
| 1 | `0x11eed0` | Frame of the game module: runs the current screen's frame function. In the engine's frame (`0x1aac80`) it comes after the UI update and before the UI is drawn |
| 2 | `0x11f300` | Shutdown: leaves the open screens, writes [usage.ini](profile-and-config.md#usageini) (`0x15110`) |
| 3 | `0x11f460` | User interface: with argument `0` an event of a UI panel, with `1` a question for the menu keys (see [UI panels](#ui-panels)) |
| 4 | `0x11f7c0` | Telemetry tick for one vehicle, every 10 ms of simulated time: builds `RunTelemetry`'s data. Comes only for vehicles in the simulation (`0x37F90` not `0`) whose `0x37F9C` is not `0` (`0x1e8a30`), see [spawning-karts.md](spawning-karts.md#telemetry) |
| 5 | `0xa8de0` | Server: event start. Fills the event settings, loads the track and its `.rdf` (`0x139f10`) |
| 6 | `0xac7e0` | Server: before each physics step, moves the karts' collision bodies in world 2 to the poses the clients reported |
| 7 | `0xad9b0` | Server: tick, every 30 ms. Reads the karts' states, feeds the timing, runs the [race logic](sessions.md#server-and-client) (`0x13ad60`), writes the live feed (`CLASSIFICATION`, `TRACKPOSITION`, `CONTACT`) and the replay |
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
| 21 | `0xb3d80` | Server: the live feed starts; writes the event, entries, session and laps so far (`EVENT`, `ENTRY`, `BESTLAP`, …). Also comes when the feed goes to a file, right after engine call 813 (`0x3065f0`; observed). The messages: [result-exports.md](result-exports.md#messages) |
| 22 | `0xb5eb0` | Server: a block of the track surface from the server it mirrors (inferred) |
| 23 | `0xb5de0` | Server: a session message from the server it mirrors (inferred) |
| 24 | `0x91b20` | Client: sets the local kart's controls, once per frame (see [engine-calls.md](engine-calls.md#where-the-controls-are-set)). Also comes in the pit, the garage, the replay and the last loading frame, but not while paused (observed, see [frame-order.md](frame-order.md#what-each-screen-does)) |
| 25 | `0x93290` | Client: tick, every 30 ms of network time, after world 1 has been stepped. Runs the client's side of the session (`0x142040`) and issues `RaceClassification`. While `0x66D150` is set and the player's kart is not on track, it also loads [the setup for the session](setup.md#which-setup-a-session-uses) (`0x85040`) |
| 26 | `0x8e2b0` | Client: the server has sent everything needed for loading |
| 27, 28, 36 | `0x8e3c0`, `0x8e410`, `0x8e460` | Client: a client connects (27), has finished loading (28), changes from spectator to driver (36). 27 and 36 load the kart's files |
| 29 | `0x8e2d0` | Client: chat message (see [engine-calls.md](engine-calls.md#chat)) |
| 30 | `0x8e320` | Client: another player shared a setup; `0x7eb90` keeps it if it is for the player's kart (see [setup.md](setup.md#sharing-and-exporting)) |
| 31, 32 | `0x8e370`, `0x7f910` | Client: a poll starts or ends (31), a poll was refused (32) |
| 33 | `0x8e4b0` | Client: a player left, or the server went away (`0x846f0`) |
| 37, 38 | `0x8e500`, `0x8e540` | Client: ping warning (37), the player was ejected or banned (38) |
| 34 | `0x8f2d0` | Client: the server's answer when the player, a spectator, wants to drive; the handler runs only for `0`, accepted. Creates the kart in physics world 1 (engine call 479) and the garage's [preview kart](setup.md#garage-screen) in world 3, and sends `EventInit` and `RaceAddEntry`. A player who joins as a driver gets his karts from `0x87260` instead, also in a test session |
| 35 | `0x91370` | Client: the player's change from spectator to driver is done; clears `0x67AD0C` |
| 39 | `0x84230` | Client: the server starts another event; back to the kart selection (`home/bike_choose`) |
| 40 | `0x91390` | Client: a kart's static data (its setup part) changed |
| 41 | `0x913e0` | Client: a block of the track surface changed |
| 42 | | Client: request for a data check. No case in `0x3beb0`, which returns `1` |
| 43 | `0x91430` | Client: session data (`practice%d`, `qualify%d`, `prefinal`, …); from here come `RaceSession`, `RaceSessionState`, `RaceLap`, `RaceSplit`, `RaceSpeed`, `RaceCommunication`, `RaceRemoveEntry`, `RunLap` and `RunSplit`. The race logic's ten reports are listed in [sessions.md](sessions.md#server-and-client) |
| 44 | `0x962f0` | Client: leaves the session. Destroys the karts (engine call 480), saves trainers, sends `RaceDeinit` and `EventDeinit` |
| 45 | `0x37dd0` | Dedicated server: init. Reads `global.ini`, `kart.ini`, and `server.ini` or the file given with `-set params`, starts the server and announces it to the master server. See [dedicated-server.md](dedicated-server.md) |
| 46 | `0x3b2d0` | Frame on a dedicated server |
| 47 | `0x3ba90` | Dedicated server: a line typed in the console, or sent by a remote admin; from `0x1a7d30` and `0x1a7dc0`. See [network.md](network.md#dedicated-server) |
| 48 | `0x3bd70` | Dedicated server: shutdown. Stops the server (engine call 771) and frees the content lists; does not write `usage.ini` |

## Screens

The game module's screens are a table of 35 entries at `0x3e98e0`, 40 bytes each:

| Offset | Content |
| ------ | ------- |
| `0x00` | name (string pointer) |
| `0x08` | enter function, called with one argument |
| `0x10` | frame function, called from game event 1 (`0x11a390`) |
| `0x18` | leave function |
| `0x20` | level (`int`): going back skips noted paths with a lower level than the current one; a path with `-1` is never noted |
| `0x24` | menu music (`int`): `1` on, `-1` off, `0` as before |

Screens are numbered from `1` in table order and found by name (`0x11a220`). `0x11a420`, `0x11aa10`, `0x11ad70` and `0x11b080` switch screens: they call the old screen's leave function and the new one's enter function. The names: `splash`, `home`, `viewer`, `pit`, `background`, `chat`, `main_menu`, `settings`, `multisetup`, `world_connection`, `multi_world`, `hostsetup`, `time_trial`, `profiles`, `view_replay`, `best_laps`, `multi_pit`, `testing_setup`, `setup`, `replay`, `connection`, `data_mismatch`, `mtrack`, `mtrackm`, `multi_racesetup`, `bike_choose`, `bike_info`, `challenge_world`, `challenge_pit`, `server_connection`, `password`, `photo`, `credits`, `testingday_pit`, `errorpage`. Each screen's functions, level, music and panels, and how going back works: [ui.md](ui.md#screens).

The screens that matter for plugins:

| Screen | Enter | Frame | Leave | Plugin callbacks |
| ------ | ----- | ----- | ----- | ---------------- |
| `mtrack` (on track, testing) | `0x1243d0` | `0x123cd0` | `0x1249e0` | enter: `RunInit`, `RunStart`; frame: `RunStop` |
| `mtrackm` (on track, opened from the pits of race events, testing days and challenges) | `0x12c880` | `0x12c060` | `0x12d130` | enter: `RunInit`, `RunStart`; frame: `RunDeinit` |
| `replay` | `0xf6d40` | `0xf7390` | `0xfe110` | frame: `RaceTrackPosition`, `RaceVehicleData`, `Draw` (state `1` live, else `2`), `SpectateVehicles`, `SpectateCameras`. What it plays depends on its argument, see [replays.md](replays.md#playback) |
| `setup` (the garage, opened with `ID_GARAGE` in the pit; see [setup.md](setup.md#garage-screen)) | `0xda5b0` | `0xda8c0` | `0xda920` | |

### Callbacks around the screens

Four callbacks are sent when a session is set up or a replay file is opened, from these functions:

| Function | When | `EventInit` | `RaceEvent` | `TrackCenterline` | `RaceAddEntry` |
| -------- | ---- | ----------- | ----------- | ----------------- | -------------- |
| `0x87260` | the `connection` screen while the client loads (engine call 828 gives `3`); it creates the player's own kart, and works off the events queued in that time, see [network.md](network.md#client-events) | yes | yes | yes | yes |
| `0x8f2d0` | game event 34: the player changes from spectator to driver | yes | | | yes |
| `0x7fc00`, `0x820d0` | game events 27 and 36: another client connects, or changes from spectator to driver | | | | yes |
| `0xef5a0` | the `replay` screen opens a file (`0xf6d40` with argument `1`, `2` or `4`); not for a replay of the running session or when live | | yes | yes | yes |

At the start of a test session they came in the order `RaceEvent`, `RaceSession`, `EventInit`, `RaceAddEntry` twice, `RaceCommunication`, all while the `connection` screen was open (observed).

## UI panels

`0x11f640(out handle, panel name, callback)` loads a UI panel (a `uidef`) and records its callback in a table of 50 entries at `0x66C4E0` (handle, callback; 16 bytes each). Game event 3 calls the callback of the panel the UI event belongs to. All 20 kinds of UI event come this way; [ui.md](ui.md#events) lists them.

The track screens register these panels:

| Screen | Panel | Callback | Plugin callbacks |
| ------ | ----- | -------- | ---------------- |
| `mtrack` | `testing_hud` | `0x121100` | `RaceTrackPosition`, `RaceVehicleData`, `Draw` |
| `mtrack` | `test_panel` | `0x11fcd0` | opening it: `RunStop`; "Continue" or Esc: `RunStart`; "Return To Pit": `RunDeinit` |
| `mtrackm` | `idd_multi_hud` | `0x125380` | `RaceTrackPosition`, `RaceVehicleData`, `Draw` |
| `mtrackm` | `test_panel` | `0x124b00` | "Return To Pit": `RunDeinit` |

`test_panel` is the pause menu, with "Continue", "Return To Pit", "Replay" and "Settings" (observed in a test session). Esc opens it, through UI event 6 of the HUD panel.

The HUD callbacks (`Draw` and the two before it) are sent in UI event 5 of the HUD panel, which comes once per frame for every open panel (observed). The engine raises it while it draws the UI (`0x2624b0`), so after the screen's frame function in game event 1. In the `replay` screen the frame function itself sends them.

Game event 3 has two sources, and its argument tells them apart (`0x11f460`):

- `0`, from `0x16f420`: an event of a panel. The callback reads panel, event, value and widget name from the engine, looks the panel up in the table and calls its callback with these four.
- `1`, from `0x16f530`: the UI update (`0x261b30`) asks which menu keys are pressed. The game module answers with engine call 247: back, a constant `1`, accept and third key, from the [controls](ui.md#keys) at `0x6F7B60`, `0x6F7B64` and `0x6F7B68`. The engine keeps them at `0x96D91C`–`0x96D928`.

## Unknowns

- Where the screen switches come from in each case. Traced from the start to the track for a test session: see [launch.md](launch.md#from-the-start-to-the-track).
