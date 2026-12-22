# Dedicated server

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of an IDA Pro export (Hex-Rays pseudocode and disassembly), and five [runs of a server of our own](#runtime-check-2026-12-22-release14). Statements are read from the code unless marked "observed", "derived" or "inferred".

What runs when the game is started with `-dedicated`, whether a script hook can live there, and what the server tells the outside. All settings are in [network.md](network.md#dedicated-server) and [profile-and-config.md](profile-and-config.md#serverini), the live feed and the remote admin in [result-exports.md](result-exports.md#live-feed).

## What a script author can do with it

- **No `.dlo` plugin runs on a dedicated server.** The game never loads the `plugins` folder there, so a hook that comes as a `.dlo` gets no `Startup` and no callback. See [Plugins and hooks](#plugins-and-hooks).
- **Scripts for a server work from outside**, through two UDP ports: the [live feed](result-exports.md#live-feed) to follow a session, the [remote admin](result-exports.md#remote-admin) to give commands (both observed). The hook isn't needed for that.
- **Scripts of a player** work on a dedicated server as on any other server: the plugin in the guest's game got its callbacks (observed).
- **It is public.** It announces itself to the master server from the start and reports the drivers' laps there. See [What it sends to the master server](#what-it-sends-to-the-master-server). To test a script alone, use [two games](two-clients.md) instead.
- It runs next to normal games on the same PC (observed) and needs little: 0.3 % of one processor core while empty (observed).

## Starting it

```text
kart.exe -dedicated <port> -set params <file>
```

- `0` as the port means 54410. Without `-set params` the file is `server.ini` in the game folder, which the game doesn't come with.
- The file may be a full path (observed), at most 99 characters long. So nothing has to be put into the game folder.
- Steam must run, as for the game. With the environment variable `SteamAppId` set to `415600` the process starts directly, also while other games run (observed); see [launch.md](launch.md#steam).
- It was ready 1.3 to 1.7 s after the start (observed).

A small file that was used (parts of it left out):

```ini
[log]
file=<path>
[connection]
name=test
maxclient=2
password=<text>
[live]
enable=1
port=44562
password=<text>
[remote_admin]
enable=1
port=44563
password=<text>
[event]
name=test
track=essay
[race]
testing_day=1
```

**No key is required** (read, not tried). A missing file or key gives the defaults: a public server called "dedicatedSession" without a password and with 20 places. So set at least `name`, `password` and `maxclient`.

### What stops the start, and what doesn't

| Case | Result |
| ---- | ------ |
| Steam doesn't run, or the account doesn't own the game | the process ends, as in [launch.md](launch.md#failed-starts) |
| The window can't be made | the process ends |
| The event can't start: a track with a `.key` file that doesn't fit the `[server] id` (`0x96950`) | the process ends |
| Unknown track in `[event] track` | it starts with the first track of the list, without a message (observed: `essay`) |
| The port is taken | it starts, but without a socket (`0x9954B0` is `-1`), without a message (observed). Nobody can join |
| A wrong path for the feed's file | the feed stays off |

So check after a start that the log names the right track, and that the port belongs to the server.

## What runs

| Part | On a dedicated server |
| ---- | --------------------- |
| Window | a small one of its own (`0x1a8190`) with a text field for the console, an input line and a `Quit` button. It follows the window state it is started with (observed: minimized) |
| Graphics, sound, input devices, VR | not started (`0x1a8e00`). `opengl32.dll` and `dinput8.dll` are in the process because the game imports them, but no graphics driver was loaded (observed). `e3dlog.txt` and `sllog.txt` are not written |
| Content | lists of tracks, karts, chassis, engines, tyres and bodyworks from the game and the mods folder (observed: a track from the mods folder); the track into [physics world](physics-worlds.md) 2 |
| Game events | 45 at the start, 46 every frame, 47 for a console line, 48 at the end, and the [server events](network.md#server-events) 5–23. Events 0, 1, 2 and the client's 24–44 don't come |
| Karts | no kart slot, no client, no screen (observed: slot 1, client state and screen stack all `0`) |

**Rate.** The main loop waits until 5 ms have passed; it made about 85 to 98 turns per second (observed in two runs, sampled from outside). The server works in ticks of 30 ms, 33.3 per second (observed), like [everywhere](network.md#network-tick).

### Plugins and hooks

- Only game event 0 (`0x11d400`) loads plugins, with engine call 924, and that event doesn't run here. Observed: the plugin count `0x6219F0` was `0` and none of the `.dlo` files in the `plugins` folder was in the process. Input plugins (`.dli`) weren't either.
- The engine dispatcher is there: `0x60BDB8` points to `0x16fd90` as in the game (observed), and the game module makes its engine calls through it.
- **The calls a hook uses as its frame don't come:** 868 is made by game event 1 only, 494–496 by game event 24 only (derived). In their place a hook could use:

| Point | Comes | Good for |
| ----- | ----- | -------- |
| the network tick `0x2fb2b0` | every turn of the loop | a frame for scripts |
| engine call 12 | for every line of the console | session changes, joins, leaves and chat as text |
| engine calls 790 and 791 | with every [session message](network.md#session-messages) | laps, splits, penalties, states |

- Someone has to load the hook, though: a launcher that starts the server and loads a DLL into it, or a DLL that the game imports by name. None of this was tried.

## Console, remote admin and log

A line typed into the window and a `MSG` of the remote admin take the same way (game event 47). The commands are in [network.md](network.md#dedicated-server). Observed, all through the remote admin:

| Line | Effect |
| ---- | ------ |
| `!restart` | starts the event anew; players have to load again. The settings come from memory (`0x9A22B0`, 536 bytes, laid out as in [Event settings](network.md#event-settings)), not from the file: a track written there from outside was the new track |
| `!start practice`, `!start final` | starts the session. On an empty server it ends at once, and the server waits again |
| `hello all` | chat to everyone; the guest read it with engine call 841, client id `-1`, private `0` |
| `@#2 text` | chat to race number 2 only; the same with private `1` |
| `QUIT` (own command of the remote admin) | ends the server |

`[log] file` gets everything the window shows: settings **with the passwords**, sessions, weather, joins and leaves with name, race number and GUID, and commands. `[chat] log` gets the chat: `! text` from the server, `> name (GUID):` and the text from a player (observed). Don't pass these files on.

**The log calls a starting practice "Qualify 1"** (observed): `0x9b2f0` writes "Practice 1" and then goes on into the next case. Only "Practice 1: Complete" is right. A tool should follow the live feed, which said `PRACTICE 1`.

### Live feed

As described in [result-exports.md](result-exports.md#live-feed), with these additions (all observed):

- `END` comes also when the event changes or restarts. `SESSION`, `WEATHER` and `EVENT` of the new event follow in the same packet, so the program should go on listening.
- `ENTRYREMOVE` came 1 to 2 s after the only driver had left a testing day, then `SESSION` with `WAITING`.
- Everything came in a real race event: `EVENT` with `RACE` and its name, `PRACTICE 1`, laps, `DRIVERSTATUS`, `CLASSIFICATION`.

## An event from start to end

Observed with one driver, first with these lengths: practice 4 min, qualify 1 min, no warmup, no prefinal, final 1 lap.

1. The server waits until a driver has loaded, then starts the practice by itself.
2. The practice ends, and the qualify starts 5 s later.
3. `!start final` ended the running qualify at once, and the final began 5 s later.
4. After the race: `RACEOVER` for 60 s with `raceover_length=1`, `COMPLETE` for 5 s, **then the final starts again**.

**`restart_delay` above 5 s didn't bring the next track** while a driver was there. The server counts the delay (ms in `0x40F284`) only while the event is over (`0x139b00`), and that lasted the 5 s of `COMPLETE`; then the final began again and the count went back to `0` (observed). With the delay at 15 the final was repeated, after a disqualification and also after a race that the driver had finished; with 3, written into `0x40F288`, the next event came 3.3 s after `COMPLETE`. That the default of 300 s never gets there either is derived. `!start` and `!restart` work at any time. `restart_delay` and `force_quit` are read only for a race event, not with `testing_day=1`.

An event with all lengths but the final at `0` stays in `WAITING` with a driver there, until `!start final` (observed).

When the next event starts, the guest's plugin gets `EventDeinit` and `RaceDeinit`, and his game goes to `home/bike_choose` (observed).

## Files it writes

Only where the settings point, and the folders must exist (derived). Observed for one event, with `incremental=1`, `results=both`, `[replay] save=1` and `[race] save=1`, `save_session=practice`:

| Setting | Files |
| ------- | ----- |
| `[export]` | at the end of each session: `practice1`, `qualify1` and `final` tables as HTML, one XML file; names in [result-exports.md](result-exports.md#what-a-dedicated-server-writes). An event without drivers left none |
| `[replay]` | one `.rpy` per session, 0.7 to 2.3 MB for 0.5 to 5 min with one kart |
| `[race] save` | `<date>-<track>.ini` with track, last session and entries (GUID, race number, name, kart). It names files for rubber, marbles, water, deformation and tyre sets too; with `[dynamicsurface] disable=1` those files weren't there |
| `[log]`, `[chat]` | the logs |

The defaults of the folders are in the user data folder. The server reads `global.ini` and `kart.ini`, but wrote nothing into the game folder, a profile or `global.ini` (observed by comparing the files).

## Joining it

A guest on the same PC joined with `-directconnect 127.0.0.1:<port> -clientport <other port>` (observed). A dedicated server has no driver of its own, so the [license rule](two-clients.md#one-license-one-driver) leaves room for one guest.

- **Password.** `-directconnect` can't carry one, so the first try ends with reason 3. Then write the password as text to `0x66D180` in the guest and call `0x842d0()`; it connects again (observed).
- **Admin password.** Given in the same place, it lets the player in with privilege level 2 (observed with engine call 831).
- **Screens.** A race event opens `chat/pit/multi_pit`, a testing day `chat/pit/testingday_pit` (observed). Drive out of the first with `0xedd50(0, 9, 0, "ID_TOTRACK")`, which opens `mtrackm` (observed). The probe's `start` knows only the pit of a test session.
- **Callbacks.** `RaceEvent`, `RaceSession`, `EventInit`, `RaceAddEntry`, then on track `RunSplit`, `RaceSplit`, `RunLap`, `RaceLap` and `RaceSpeed` came in the guest. The lap of 43.572 s was the same in the live feed.
- **Leaving.** After `0x2fe460()` in the guest the log had the leave at once, and the server went back to waiting.
- **Alone.** `0x309a20()` gives `0` in the guest (observed), so scripts can tell that this isn't their own session.

## What it sends to the master server

Its start always ends with engine call 811, and no setting turns that off. The packets, in the packet log of the server ([network.md](network.md#packets)):

| Packet | When | Content |
| ------ | ---- | ------- |
| `HOSTDATA` | the first 10 s after the start, then every 30 s, and at once whenever the event, the session or the entries change (the last one observed) | see below |
| `ECHO` | answers a `PING` of the master server (observed) | the text of the `PING` |
| `LAPDATA` | after each valid lap (observed: 52 bytes) | an id of the player (9 bytes), kart and bodywork, each with a number (inferred: a checksum), lap time, splits, speed, and whether aids and outside views were allowed |
| `RACEDATA` | when a final goes to `RACEOVER` | length, weather and the result |
| `CLOSE` | at a clean end (observed: 7 bytes) | the listing ends (inferred) |

`HOSTDATA` in order; the sizes add up to the 108 bytes in the packet log (observed; 112 with `krptest`, whose name is in it twice). On the wire the packet is [encrypted](network.md#packets):

| Field | Form |
| ----- | ---- |
| `HOSTDATA`, `39`, `krp`, `7681` | text lines |
| the PC's address in its own network, and the port | 19 bytes |
| super server | 1 byte |
| name | text line |
| clients, maximum, password needed | 1 byte each |
| location | text line |
| rating class | 4 bytes |
| event: dedicated, track, layout, categories, karts, session mode, lengths, race options, weather, `[settings]`, current session | size in 2 bytes, then up to 300 bytes |
| join data: track, layout, three checksums, number of drivers, 9 bytes of id for each | up to 300 bytes |

The passwords are not in it, only that there is one. The list of drivers stayed empty with a guest who joined through `-directconnect` (observed); that it needs a player who is logged in to the master server is inferred.

## Ending it

| Way | Result |
| --- | ------ |
| `Quit` button (window message `WM_COMMAND` 1), or `QUIT` through the remote admin | the normal end: engine shutdown with game event 48, `CLOSE` to the master server, ports free. Gone after 0.1 s (both observed) |
| `WM_CLOSE`, the X of the window | **doesn't end it**: the window hides (observed) behind an icon in the notification area |
| `[race] force_quit=1` | ends by itself once the event is over |
| Killing the process | no `CLOSE`, so the listing stays until the master server drops it (inferred) |

The exit code says nothing: `2` after the remote admin's `QUIT`, `1` after the button (observed).

## Runtime check (2026-12-22, `release14`)

Method: five runs of a server with a neutral name, a random password, two places and ports of its own, on a PC where other games ran. A script outside read its memory, switched the packet log `0x663B10` on, followed the live feed and gave commands through the remote admin. In the first run the real announcement was watched for about a minute. Before any guest joined, the master server's address in the server's memory was pointed to a port on the same PC, so that no lap or driver was reported; in runs 2 to 4 already within the first 10 s. The guest was a game with the probe.

| Run | Checked |
| --- | ------- |
| 1 | start, modules, rates, announcement, commands on an empty server, `QUIT` |
| 2 | race event: password, joining, chat, one lap, qualify, final, next event, files |
| 3 | unknown track, port taken, `testing_day` with `force_start`, feed into a file, `Quit` button |
| 4 | testing day: admin password, chat to all and private, leaving |
| 5 | race event with only a final: a race finished by the driver, the final repeating with `restart_delay=15`, `WM_CLOSE` |

Run 5 was an independent check with its own scripts. There the first announcement, the `PING` and the `ECHO` went to the real master server before the address was changed, and the guest joined after that. It also repeated the plugin count (`0` on the server, `4` in the guest at the same address), the modules, joining with the password, chat both ways, leaving and `QUIT`.

The guest read the track surface setting at `0x67BA2C`: `1` with `[dynamicsurface] disable=1` (runs 2 and 5; `0` before joining), `0` without (run 4).

Not covered: the content of `RACEDATA`, two drivers, whitelist and blacklist, `resume`, polls, a super server, fixed setups, IPv6, joining over the internet.

## Unknowns

- Whether a hook loaded by a launcher works on a server: the points above were read, but no code of our own was put into the server.
- How the server looks in the game's public list, and how long a listing stays without `CLOSE`. The list was not queried.
- Whether a player who is logged in to the master server is listed with his id in `HOSTDATA`.
