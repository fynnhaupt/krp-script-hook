# Launch and unattended runs

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays; later an export of it), and [runtime checks](#runtime-check).

How to start the game, get on track, and close it again without a player. Terms as in [game-events.md](game-events.md) and [hook-points.md](hook-points.md). The settings files are in [profile-and-config.md](profile-and-config.md).

## Command line

`WinMain` splits the command line (`0x1ab400`; double quotes keep spaces together, at most 127 arguments) and sets the current folder to the one of the running executable. Engine init (`0x1a8e00`) then parses the options (`0x1a87a0`), ignoring case:

| Option | Does |
| ------ | ---- |
| `-testing` | Start mode `1`: straight into a local test session, see [Test session](#test-session) |
| `-directconnect <address>` | Start mode `2`: join the server at this address, without the master server. See [Joining a server](#joining-a-server) |
| `-connect <url>` | Start mode `3`: join through a `krp://` URL |
| `-connect2 <url>` | Start mode `4`: the same for a challenge server |
| `-dedicated <port>` | [Dedicated server](dedicated-server.md) on this port (`0x66B9D0`); `0` means the default, 54410. It always announces itself to the master server (`0x37dd0` ends with engine call 811), unless [a hook drops that call](dedicated-server.md#a-hook-through-a-launcher) |
| `-clientport <port>` | The client's own UDP port (`0x66B9FC`, used by engine call 823; observed with `-directconnect`); `0` means 54410. Take one below 49152, see [two-clients.md](two-clients.md#repeating-the-setup) |
| `-set <name> <value>` | Sets a named value, up to five; read with engine call 3 |
| `-vr` | Looks for an Oculus headset (`Oculus.dll`, `0x2bca90`), then for one through SteamVR (`OpenVR.dll`, `0x2bc4d0`) |
| `-vro`, `-vrs` | Only Oculus, only SteamVR. Without a headset, all three go on in 2D |
| `-mod <name>` | No effect: the name goes to `0x621F90` and on to `0x197f00`, which does not use it |
| `-restrictlog <file>` | No effect: the file (`0x6229C0`) is where engine call 762 (`0x1bdc20`) would write its list of archives and their checksums, but the game module never makes that call |

The parser does not check lengths: `-set` has 100 bytes each for name and value.

The start mode (`0x621A14`) is the argument of game event 0, which keeps it in `0x66C4A4`. Without an option it is `0`, and the game opens the menu.

Two names for `-set` are read in game event 0:

- `profile`: the profile to use, instead of `lastprofile` from `global.ini`. The folder `profiles\<name>` must hold a `profile.ini` with a `name` in `[info]`; otherwise the game falls back to creating `unnamedProfile`.
- `params`: the file to read in start mode `1`, instead of `testing.ini`; for the dedicated server, instead of `server.ini`.

A script can take values of its own this way: start the game with `-set myname value` and make engine call 3 with `("myname", out)`, `out` being 100 bytes. It returns `0`, or `1` if the name was not given (observed for a given and a missing name).

With a start mode other than `0`, the shutdown (`0x11f300`) does not write `lastprofile` back to `global.ini`. It still writes `showfps` to the `profile.ini` in use (observed). Engine call 63 returns the VR mode: `0` none, `1` Oculus, `2` SteamVR.

### Joining a server

Read from the code unless marked "observed". `-directconnect` was used to join a second game on the same PC; of `-connect` only the URL parser was tried.

- **`-directconnect`** takes `a.b.c.d:port` or `[IPv6]:port`; without a port it is 54410. Host names do not work (`0x2e72f0`). There is no way to give a password. With an invalid address the game closes at once. The kart is the profile's `[info] kartid` (observed), because the parameter file is read in start mode `1` only.
- **From the main menu** a probe can join too: write the address to `0x66C1E0` (a byte `0`, the 4 bytes of the IPv4 address, the port with the high byte first, the rest `0`) and call `0x11ad70("race", "connection", 0)` (observed). Leaving a session fills the address with `0xFF`, so write it anew each time (observed).
- **`-connect`** takes a URL, parsed by `0x11cfd0`:

  ```text
  krp://<address>/<local address>/<server name>/<password>/<track>/<layout>/<category>
  ```

  | Part | Content |
  | ---- | ------- |
  | address, local address | both as for `-directconnect`. The second is the server's address in its own network; the client tries both (inferred) |
  | server name | `%20` or a space for spaces |
  | password | `1` if the server has one; the game then asks for it |
  | track, layout | ids; the layout may be empty |
  | category | the kart category, or `open` |

  All seven parts must be there, with six `/` between them. Quotes around the whole URL are allowed. A URL with parts missing, or with host names, is refused (observed for the parser). The game then opens an error page and stays there.
- After the URL, the player chooses a kart if the current one is not in the category. The game then logs in to the master server and joins.
- **`-connect2`** has the same syntax. It is for a challenge server (`[server] type` in `server.ini` not `0`): the game starts a local server of its own that is tied to the remote one, as the menu's challenge screen does (`0x119ca0`).

### Steam

Engine init calls `0x1a36b0`, which checks the size (250,656 bytes) and checksum of `steam_api64.dll`, calls `SteamAPI_RestartAppIfNecessary(415600)` and `SteamAPI_Init`, and asks whether the account owns the game. If the restart call returns true, the process ends and Steam starts the game anew. The options survive that restart (observed).

With the environment variable `SteamAppId` set to `415600`, the call returns false and the process goes on (observed). Steam must still be running; it does not have to be online, because the game passes over the check for that.

What else the game uses Steam for (`0x1a38f0`–`0x1a3f30`):

| Engine call | Function | Does |
| ----------- | -------- | ---- |
| 9 | `0x1a38f0` | The GUID: the Steam id of the account that **owns** the game (`GetAppOwner`), 8 bytes, then `0xFF`. With family sharing that is the lender's |
| 10 | `0x1a3ee0` | The player's Steam name; characters outside the game's character set become `?` |
| 11 | `0x1a3a90` | An encrypted ticket for the master server. Blocks the main thread until Steam answers |

There are no achievements, statistics, Workshop, cloud saves or rich presence: the game fetches those interfaces with all the others (`0x1a4140`) but calls none of them. The overlay is Steam's own. The game runs `SteamAPI_RunCallbacks` only while it waits for the ticket, so a script that wants Steam callbacks has to run it itself (derived).

## Normal start

Without an option, game event 0 (`0x11d400`) loads the profile and opens the group `ui` with the screen `splash`, or `home/main_menu` when the profile has `[misc] skip_intro=1`. The splash screen opens the main menu after 3 s, or earlier on a key (`0x10f150`; the key is inferred). Only after such a start does the end of the game write `lastprofile` to `global.ini`.

The start itself was not tried at runtime, but its screens were: `0x11ad70("ui", "splash", 0)` from the pit of a test session opened the splash screen, and the main menu followed 3.5 s later. From there, `0x11a5d0("home/settings", 0)` opened the options (observed).

A menu opened this way lies over the session, which stays alive beneath it and goes on recording (observed). To get from the pit to the menu **without** the session, make these calls in one frame (observed; see [replays.md](replays.md#opening-a-file)):

1. `0x11aa10()` leaves the session. `0x112790(0, 7, 0, null)` does the same and saves a new best lap to `records.ini` first (read).
2. Write `0` to `0x5722E0`. Otherwise the game closes, see [Closing](#closing).
3. `0x11ad70("ui", "home/main_menu", 0)`.

## Failed starts

If engine init or game event 0 fails, the process ends with exit code `0` and without a message or `Shutdown` for the plugins. A launcher can only see that the process is gone. The causes:

- Steam is not running, the account does not own the game, or `steam_api64.dll` is not the game's own.
- `SteamAPI_RestartAppIfNecessary` hands the start to Steam. This looks the same, but a second process follows.
- `-testing` with an unknown kart or track (observed for both), or its local server does not start.
- `-directconnect` with an invalid address.
- No karts were found, the profile could not be created, or `ui.ui` could not be loaded.

The only message boxes: `Dummy window: …` when Windows gives no OpenGL context (`0x2bb940`; the game goes on after it), and `ODE INTERNAL ERROR` from the physics library, which then ends the game (`0x3209f0`).

The exit code says nothing after a good start either: it is left over from the last window message (`0x1ab6e0`). It was `0` after closing the window and `2` after leaving the session (observed).

## Logs

| File | Content |
| ---- | ------- |
| `e3dlog.txt` (game folder, `0x26b890`) | graphics: vendor, version, renderer, extensions |
| `sllog.txt` (game folder, `0x2e95c0`) | sound: devices, version, extensions, EFX, channels |

Each start writes both anew, also that of a second game. They hold nothing about scripts, files or the network. The dedicated server has its own logs, set in `server.ini` (`[log] file`, `[chat] log`).

## Test session

In start mode `1`, game event 0 reads the parameter file, starts a local server (`0x162080`) and opens the `connection` screen. Without `-set params`, the file is `testing.ini` in the game folder.

| Section | Keys |
| ------- | ---- |
| `[kart]` | `kart_id` (required), `bodywork`, `paint`, `intake`, `intake_paint`, `helmet`, `helmet_paint`, `suit_paint`, `suit_font`, `dash`, `dash_paint` |
| `[track]` | `track_id` (required), `track_layout` (empty if missing) |
| `[settings]` | `damage` (`0`), `weather_realistic` (`1`), `weather_conditions` (`0`), `temperature` (`20`), `wind_direction` (`0`), `wind_speed` (`0`), `track_conditions` (`0`, a `float`); defaults in brackets, meaning below |
| `[dynamicsurface]` | `disable` (`0`): `1` leaves out the grids for rubber, marbles, water and deformation. The track as a whole still gets wet and dries |

The weather keys (`0x96cf0`; more in [effects-and-weather.md](effects-and-weather.md#how-the-server-makes-the-weather)):

- **With `weather_realistic=1`, the default, all the others have no effect.** The game then rolls the weather from the track's own `.ini`, and the track starts wet in rain, else dry.
- `weather_conditions`: `0` clear, `1` cloudy, `2` rainy.
- `temperature` in °C, `wind_speed` in m/s, `wind_direction` in steps of 45° (`2` is 90°).
- `track_conditions`: how wet the track is at the start, from `0` to `1`.

Conditions `2`, temperature `30`, wind direction `2` and speed `5` arrived in the session's weather as `2`, 30, 90° and 5 (observed).

- An unknown `kart_id` (`0x15220`) or track (`0x13aa0`) makes game event 0 return `1`, so the game closes at once. Observed for an unknown kart: gone after about 2 s, exit code `0`, no message, and no `Shutdown` call for the plugin. An unknown track closed it too, without `Shutdown` (observed).
- Ids are the folder names in `karts.pkz` and `tracks.pkz`; tried with `c_kf1` on `essay` and `b_kz1` on `lonato`. Karts and tracks in the mods folder work the same way (observed for both); see [content-files.md](content-files.md#adding-content) and [track-files.md](track-files.md).

Ids are at most 31 characters long.

A minimal file (tried):

```ini
[kart]
kart_id=c_kf1

[track]
track_id=essay
```

Once it runs, a script can turn a test session into a timed session, a race or a challenge (observed): see [sessions.md](sessions.md#trying-a-race-alone).

## From the start to the track

1. The `connection` screen's callback `0xc5700` waits until the client's state (engine call 828) is `4`, then opens `pit/time_trial`. If the connection fails, it shows a message and stays.
2. The pit panel `testing_pit` has the callback `0x111bc0`. Its button `ID_START` calls `0x11a5d0("mtrack", 1)`.
3. Entering `mtrack` (`0x1243d0`) places the kart and sends `RunInit` and `RunStart`.

UI callbacks take `(panel, event, value, widget name)`. Event `9` is a click on a button, event `7` the accept key (Enter); all events are in [ui.md](ui.md#events). A plugin can call them itself, on the main thread:

| Step | Call | Screen it needs |
| ---- | ---- | --------------- |
| Drive out | `0x111bc0(0, 9, 0, "ID_START")` | `time_trial` |
| Back to the pit | `0x11fcd0(0, 7, 0, null)`, the path of the button `ID_TOPIT` | `mtrack` |
| Leave the session | `0x112790(0, 7, 0, null)`, the path of `ID_YES` in the exit dialog | `time_trial` |

45 round trips in a row between pit and track, with the hook's scripts running, went well: the kart stood in its stall each time, and the game's memory stayed the same after the first ones (observed). None of these paths uses the panel argument. Leaving the session this way also writes a new best lap to the profile folder: the time to `records.ini` (`0x112550`, observed), and the lap itself as a [trainer](replays.md#trainers) to `trainers\<track>_<kart>.trn` (`0x36810`, observed). So test runs should use a profile of their own (`-set profile`).

### Current screen

The open screens are a stack at `0x66E300`, 596 bytes per entry; `0x5722D8` holds the depth. The top entry is the current one:

| Offset | Content |
| ------ | ------- |
| `0x00` | group (1-based; table at `0x3e9ea0`): `1` `ui`, `2` `race`, `3` `spectate` |
| `0x04` | number of screens in the path |
| `0x08` | up to four screen numbers; the last one is the screen itself, e.g. `4`, `13` for `pit/time_trial` |
| `0x18` | level of the last screen, from the [screen table](ui.md#screens) |
| `0x1C` | argument the screen was entered with |
| `0x20` | number of paths to go back to, at most 20 |
| `0x24` | those paths, 28 bytes each: number of screens, four screen numbers, level, argument |

Screen functions:

| Function | Does |
| -------- | ---- |
| `0x11a5d0(path, arg)` | Opens another path in the current group and remembers the old one, unless its level is negative |
| `0x11ad70(group, path, arg)` | Pushes a new group with its own path. The group is given by name: `"ui"`, `"race"` or `"spectate"` |
| `0x11aa10()` | Goes back to the latest remembered path whose level is not below the current one; leaves the group when there is none |

Two traps on the track (`mtrack`):

- **Don't leave it with `0x11aa10()` alone.** The button's callback `0x11fcd0` first releases the force feedback, sends `RunDeinit` and releases the kart's resources (engine calls 727, 754, 928 and 484). Without that the pit opened while the kart was still on the track (observed). Use the call in the table above.
- **Opening another path and coming back enters `mtrack` anew.** After `0x11a5d0("replay", 0)` and back, the kart stood at its start again, with a new `RunInit` and `RunStart` (observed). While the game is paused, `mtrack` skips that part (`0x1243d0`), so the pause panel's own replay button does not reset the kart (read).

### Where to call from

Game event 1 (`0x11eed0`) makes engine call 868 once per frame, right before it runs the current screen's frame function. 868 has no other caller. A forwarder on the engine dispatcher pointer can switch screens at that call: no screen function is on the stack then (derived; tried at runtime for the three steps above).

## Closing

- **Window message.** The game window's procedure (`0x1a6d10`) answers `WM_CLOSE` by setting `0x621B68` to `2`. The main loop then ends and runs the normal shutdown, with `Shutdown` for the plugins. There is no confirmation.
- **Engine call 35** (`0x1a7ac0`) sets `0x621B68` to `1`, with the same effect.
- **Leaving the session.** In start mode `1` the stack holds only the `race` group. Leaving it empties the stack, which sets `0x5722E0`; the next game event 1 sends engine call 35. So leaving the pit closes the game.

## Running in the background

- Nothing in the main loop or the frame function waits for the window to be active, so the game runs on in the background, even minimized (observed).
- The game follows the window state it is started with. Started with `SW_SHOWMINNOACTIVE` (7), it stays minimized and the window in front keeps the focus; with `SW_SHOWMINIMIZED` (2) it is minimized but takes the focus (observed).
- The profile's `[gfx]` section sets the window: `x` and `y` are its width and height, `fullscreen=0` makes it a window.
- The keyboard does not reach the game in the background (see [engine-calls.md](engine-calls.md#keyboard)). A plugin that sets the controls through the engine dispatcher does not need it.
- `[framerate] cap` in `core.ini` limits the frame rate, `10`–`1000`, default `200`. It is kept in whole milliseconds per frame, and can be [changed live](profile-and-config.md#kartini-and-coreini).

## Several games at once

Runtime check (2026-12-22, `release14`): two games ran at once in test sessions.

- While one game runs, `steam.exe -applaunch` does not start another, and neither does `kart.exe` alone, which hands itself back to Steam. `kart.exe` with `SteamAppId` set does start a second one.
- `kart.exe` imports nothing commonly used to keep a second instance out: no mutex, no window search.
- Both drove at the same time on different tracks, each with its own profile and parameter file, and gained speed alike. Closing one left the other running.
- Only the first game held UDP port 54410. The test session's own server opens it (`0x302a60`), but its client reaches that server through memory (`0x2fe4c0`), so the second game ran its session without the port. See [network.md](network.md#ports).
- A second game can join the first one's session with `-directconnect 127.0.0.1:<port> -clientport <other port>` (observed), after a few steps in the first game. Only one driver per license can be connected, so the first game's own driver has to leave before. How to do it: [two-clients.md](two-clients.md#repeating-the-setup).

`probe.ps1 -Name` runs games this way.

## Screenshots

- F11 (scan code `0x57`) sends engine call 29 with the folder `scrshots` in the user data folder. The picture is saved at the end of the frame, before the buffer swap (`0x1aac80`, `0x1a7610`), as `screenNNN.jpg` in the window's size. Any folder works. If the window was shown at the start and minimized later, the picture is black (observed). `[screenshot] format` in `core.ini` picks `jpeg` (default) or `tga`.
- **Don't send engine call 29 in a game that was started minimized**: it ends the game at once, without `Shutdown` for the plugins (observed). The picture size at `0x66B9C8` is `0` then and stays so after the window is restored (observed), so check it first. The picture stays black then too; how to repair both: [frame-order.md](frame-order.md#minimised-and-in-the-background).
- The game makes the last folder of the path, not those above it, and picks the first free number. With 1,000 pictures in the folder it saves nothing and says nothing (read, `0x1a7610`).
- In a game started minimized, the hook refused a picture in the pit and on the track by the size at `0x66B9C8`, and the game went on (observed 2026-12-23). In a shown one the pictures were saved, also into a folder in a folder that was missing before.
- Only one picture a frame: the call notes the folder (`0x621A50`, 272 bytes for the whole path) and sets `0x621A48`, so a second call in the same frame replaces the first (read). The picture has the world, the HUD and what plugins draw, but not what a hook draws over it at the buffer swap.
- F10 (`0x44`) sends engine call 30 (`0x1a7860`) with `hrsshots`: a TGA in the size from `[hrs]` in `core.ini`, rendered at once.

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

A later check (same day) covered `-set`, the URL parser, an unknown track, the exit codes and `records.ini`, all with the probe. Another one covered the menu's screens. The later checks marked "observed" above, on the weather keys, the ways out of the track and the pit, trainers, mods, joining with `-directconnect` and screenshots of a minimized game, come from the research on the topics linked there.

Not covered: sessions with several drivers at once, a normal start, and starting with `-connect` or `-connect2`. `-vrs` was tried with a [simulated headset](rendering.md#runtime-check-of-vr-2026-12-22-release14), `-vr` and `-vro` were not. `-dedicated` was tried in [dedicated-server.md](dedicated-server.md).

## Unknowns

- What the password in the menu's dialog does with `-connect2`: the code that starts the challenge passes on the URL's password part instead (derived).
