# Launch and unattended runs

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays), and one [runtime check](#runtime-check).

How to start the game, get on track, and close it again without a player. Terms as in [game-events.md](game-events.md) and [hook-points.md](hook-points.md).

## Command line

`WinMain` splits the command line (`0x1ab400`; double quotes keep spaces together) and sets the current folder to the one of the running executable. Engine init (`0x1a8e00`) then parses the options (`0x1a87a0`), ignoring case:

| Option | Does |
| ------ | ---- |
| `-testing` | Start mode `1`: straight into a local test session, see [Test session](#test-session) |
| `-directconnect <address>` | Start mode `2`: join the server at this address |
| `-connect <url>` | Start mode `3`: join through a URL (parsed by `0x11cfd0`) |
| `-connect2 <url>` | Start mode `4`: like `3`, with a second address and more session data. Not traced |
| `-dedicated <number>` | Dedicated server; the number goes to `0x66B9D0` (inferred: the port) |
| `-clientport <number>` | Goes to `0x66B9FC` (inferred: the client's port) |
| `-set <name> <value>` | Sets a named value, up to five; the game module reads it with engine call 3 |
| `-mod <name>` | Goes to `0x621F90`. Not traced |
| `-vr`, `-vro`, `-vrs` | VR modes |
| `-restrictlog <value>` | Not traced |

The start mode (`0x621A14`) is the argument of game event 0, which keeps it in `0x66C4A4`. Without an option it is `0`, and the game opens the menu.

Two names for `-set` are read in game event 0:

- `profile`: the profile to use, instead of `lastprofile` from `global.ini`. The folder `profiles\<name>` must hold a `profile.ini` with a `name` in `[info]`; otherwise the game falls back to creating `unnamedProfile`.
- `params`: the file to read in start mode `1`, instead of `testing.ini`.

With a start mode other than `0`, the shutdown (`0x11f300`) does not write `lastprofile` back to `global.ini`. It still writes to the `profile.ini` in use.

### Steam

Engine init calls `0x1a36b0`, which checks the size and checksum of `steam_api64.dll` and then calls `SteamAPI_RestartAppIfNecessary(415600)`. If that returns true, the process ends and Steam starts the game anew. The options survive that restart (observed).

With the environment variable `SteamAppId` set to `415600`, the call returns false and the process goes on (observed). Steam must still be running.

## Test session

In start mode `1`, game event 0 reads the parameter file, starts a local server (`0x162080`) and opens the `connection` screen. Without `-set params`, the file is `testing.ini` in the game folder.

| Section | Keys |
| ------- | ---- |
| `[kart]` | `kart_id` (required), `bodywork`, `paint`, `intake`, `intake_paint`, `helmet`, `helmet_paint`, `suit_paint`, `suit_font`, `dash`, `dash_paint` |
| `[track]` | `track_id` (required), `track_layout` (empty if missing) |
| `[settings]` | `damage` (`0`), `weather_realistic` (`1`), `weather_conditions` (`0`), `temperature` (`20`), `wind_direction` (`0`), `wind_speed` (`0`), `track_conditions` (`0`); defaults in brackets |
| `[dynamicsurface]` | `disable` (`0`) |

- An unknown `kart_id` (`0x15220`) or track (`0x13aa0`) makes game event 0 return `1`, so the game closes at once. Observed for an unknown kart: gone after about 2 s, exit code `0`, no message, and no `Shutdown` call for the plugin.
- Ids are the folder names in `karts.pkz` and `tracks.pkz`; tried with `c_kf1` on `essay` and `b_kz1` on `lonato`. A track of one's own in `mods\tracks\<id>\` of the user data folder works the same way; see [track-files.md](track-files.md).

A minimal file (tried):

```ini
[kart]
kart_id=c_kf1

[track]
track_id=essay
```

## From the start to the track

1. The `connection` screen's callback `0xc5700` waits until the client's state (engine call 828) is `4`, then opens `pit/time_trial`. If the connection fails, it shows a message and stays.
2. The pit panel `testing_pit` has the callback `0x111bc0`. Its button `ID_START` calls `0x11a5d0("mtrack", 1)`.
3. Entering `mtrack` (`0x1243d0`) places the kart and sends `RunInit` and `RunStart`.

UI callbacks take `(panel, event, value, widget name)`. Event `9` is a button (inferred from the `ID_…` names compared there). A plugin can call them itself, on the main thread:

| Step | Call | Screen it needs |
| ---- | ---- | --------------- |
| Drive out | `0x111bc0(0, 9, 0, "ID_START")` | `time_trial` |
| Back to the pit | `0x11fcd0(0, 7, 0, null)`, the path of the button `ID_TOPIT` | `mtrack` |
| Leave the session | `0x112790(0, 7, 0, null)`, the path of `ID_YES` in the exit dialog | `time_trial` |

None of these paths uses the panel argument. Leaving the session also writes a new best lap to `records.ini` in the profile folder (`0x112550`), so test runs should use a profile of their own (`-set profile`).

### Current screen

The open screens are a stack at `0x66E300`, 596 bytes per entry; `0x5722D8` holds the depth. The top entry is the current one:

| Offset | Content |
| ------ | ------- |
| `0x00` | group (1-based; table at `0x3e9ea0`): `1` `ui`, `2` `race`, `3` `spectate` |
| `0x04` | number of screens in the path |
| `0x08` | up to four screen numbers; the last one is the screen itself, e.g. `4`, `13` for `pit/time_trial` |
| `0x1C` | argument the screen was entered with |
| `0x20` | number of paths to go back to, which follow from `0x24` |

Screen functions:

| Function | Does |
| -------- | ---- |
| `0x11a5d0(path, arg)` | Opens another path in the current group and remembers the old one |
| `0x11ad70(group, path, arg)` | Pushes a new group with its own path |
| `0x11aa10()` | Goes back one path; leaves the group when there is none |

### Where to call from

Game event 1 (`0x11eed0`) makes engine call 868 once per frame, right before it runs the current screen's frame function. 868 has no other caller. A forwarder on the engine dispatcher pointer can switch screens at that call: no screen function is on the stack then (derived; tried at runtime for the three steps above).

## Closing

- **Window message.** The game window's procedure (`0x1a6d10`) answers `WM_CLOSE` by setting `0x621B68` to `2`. The main loop then ends and runs the normal shutdown, with `Shutdown` for the plugins. There is no confirmation.
- **Engine call 35** (`0x1a7ac0`) sets `0x621B68` to `1`, with the same effect.
- **Leaving the session.** In start mode `1` the stack holds only the `race` group. Leaving it empties the stack, which sets `0x5722E0`; the next game event 1 sends engine call 35. So leaving the pit closes the game.

## Running in the background

- Nothing in the main loop or the frame function waits for the window to be active, so the game runs on in the background, even minimized (observed).
- The game follows the window state it is started with. Started with `SW_SHOWMINNOACTIVE` (7), it stays minimized and the window in front keeps the focus; with `SW_SHOWMINIMIZED` (2) it is minimized but takes the focus (observed).
- The profile's `[gfx]` section sets the window: `x`, `y`, `fullscreen=0`.
- The keyboard does not reach the game in the background (see [engine-calls.md](engine-calls.md#keyboard)). A plugin that sets the controls through the engine dispatcher does not need it.
- `[framerate] cap` in `core.ini` limits the frame rate, `10`–`1000`, default `200`.

## Several games at once

Runtime check (2026-12-22, `release14`): two games ran at once in test sessions.

- While one game runs, `steam.exe -applaunch` does not start another, and neither does `kart.exe` alone, which hands itself back to Steam. `kart.exe` with `SteamAppId` set does start a second one.
- `kart.exe` imports nothing commonly used to keep a second instance out: no mutex, no window search.
- Both drove at the same time on different tracks, each with its own profile and parameter file, and gained speed alike. Closing one left the other running.
- Only the first game held a UDP port (54410). The second ran its test session without one; whether two games can meet on one server was not tried.

`probe.ps1 -Name` runs games this way.

## Screenshots

- F11 (scan code `0x57`) sends engine call 29 with the folder `scrshots` in the user data folder. The picture is saved at the end of the frame, before the buffer swap (`0x1a7610`, inferred), as `screenNNN.jpg` in the window's size. Any folder works. While the window is minimized, the picture is black (observed). `[screenshot] format` in `core.ini` picks `jpeg` (default) or `tga`.
- F10 sends engine call 30 with `hrsshots`: a TGA in the size from `[hrs]` in `core.ini`, rendered at once.

## Runtime check

Runtime check (2026-12-22, `release14`; Steam's `kart.exe`). The method:

- A test `.dlo` plugin replaced the engine dispatcher pointer with a trampoline. On every engine call 868 it looked for a command file, ran the commands and logged the screen.
- It overrode the controls (494–496) as in [engine-calls.md](engine-calls.md#runtime-check-overriding-the-controls).
- A script started the game with `-testing -set profile krptest`, sent the commands and waited for the log. Nobody touched the game.
- Four runs: three through `steam.exe -applaunch 415600 …` (one with an unknown kart), one through `kart.exe` itself.

Observed:

- **Start.** The pit screen was open 9–11 s after the start command. Started directly, `kart.exe` ended and Steam started a second process with the same options.
- **Pit and track.** `ID_START` sent `RunInit` and `RunStart` and opened `mtrack` within 0.4 s. `ID_TOPIT` sent `RunDeinit` and opened the pit again. Driving out a second time worked too.
- **Driving.** With throttle `1.0` and steering `0` the kart drove straight for about 13 m, up to the barrier opposite the pit.
- **Steering must be overridden from the start.** Without an override the steering stood at `-1.0`, and the kart turned into a wall (inferred: from the player's controller settings in the copied profile).
- **Background.** With the window minimized, the frames, the physics and the commands went on.
- **Closing.** All three ways ended the game with `Shutdown`: leaving the session from the pit, `WM_CLOSE` on track, engine call 35 on track.
- **The player's files.** `global.ini` and the player's own profile were unchanged after the runs.

The plugin is now [`crates/probe`](../../crates/probe/src/lib.rs). That version, with its script `probe.ps1`, passed the same round once: start, pit, track, driving, screenshot, pit, close.

Not covered: replays, sessions with other players, `-directconnect`, `-connect` and `-dedicated`.

## Unknowns

- What other failed starts look like from outside. The engine shows a message box when it cannot create its OpenGL context (`0x2bb940`).
- Whether two clients on the same PC can join one server, and whether a dedicated server can run next to the game.
