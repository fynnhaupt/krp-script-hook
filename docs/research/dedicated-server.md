# Dedicated server

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of an IDA Pro export (Hex-Rays pseudocode and disassembly), five [runs of a server of our own](#runtime-check-2026-12-22-release14), and more runs with [a hook inside](#runtime-check-a-hook-inside-2026-12-22-release14). Statements are read from the code unless marked "observed", "derived" or "inferred".

What runs when the game is started with `-dedicated`, whether a script hook can live there, and what the server tells the outside. How a hook there reads players and laps, disqualifies and changes the track is in [server-scripting.md](server-scripting.md). All settings are in [network.md](network.md#dedicated-server) and [profile-and-config.md](profile-and-config.md#serverini), the live feed and the remote admin in [result-exports.md](result-exports.md#live-feed).

## What a script author can do with it

- **A hook works on a dedicated server, if a launcher loads it** (observed): chat commands from players, messages, kicking, sessions, weather and keeping the server off the public list. See [A hook through a launcher](#a-hook-through-a-launcher).
- **No `.dlo` plugin runs there by itself.** The game never loads the `plugins` folder on a dedicated server, so a hook that comes as a `.dlo` gets no `Startup` and no callback. See [Plugins and hooks](#plugins-and-hooks).
- **Scripts for a server also work from outside**, through two UDP ports: the [live feed](result-exports.md#live-feed) to follow a session, the [remote admin](result-exports.md#remote-admin) to give commands (both observed). The hook isn't needed for that.
- **Scripts of a player** work on a dedicated server as on any other server: the plugin in the guest's game got its callbacks (observed).
- **It is public,** unless a hook drops engine call 811 (observed). It announces itself to the master server from the start and reports the drivers' laps there. See [What it sends to the master server](#what-it-sends-to-the-master-server). To test a script alone, use [two games](two-clients.md) instead.
- It runs next to normal games on the same PC (observed) and needs little: 0.3 % of one processor core while empty (observed).

## Starting it

```text
kart.exe -dedicated <port> -set params <file>
```

- `0` as the port means 54410. Without `-set params` the file is `server.ini` in the game folder, which the game doesn't come with.
- The file may be a full path (observed), at most 99 characters long. So nothing has to be put into the game folder.
- The path may have only ASCII characters: from a folder with an umlaut the server reads nothing, though the code page has the letter, and so runs without its password, without a message (observed). The short name of the same folder works (observed). Why is not known. Paths inside the file may have umlauts (observed for `[log] file`).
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
| The port is taken | it starts, but without a socket (`0x9954B0` is `-1`), without a message (observed). Nobody can join. It binds one socket for IPv6 and IPv4 (observed), so a test with an IPv4 socket doesn't notice another server |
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

**Rate.** The main loop waits until 5 ms have passed; how many turns that gives depends on how fine the timer of Windows is at that moment: 64 to 67 per second in some runs, 85 to 98 in others, 170 to 180 in later ones on the same PC (observed; the reason is derived from the call of `Sleep` in `0x1ab6e0`). The server works in ticks of 30 ms, 33.3 per second (observed), like [everywhere](network.md#network-tick).

### Plugins and hooks

- Only game event 0 (`0x11d400`) loads plugins, with engine call 924, and that event doesn't run here. Observed: the plugin count `0x6219F0` was `0` and none of the `.dlo` files in the `plugins` folder was in the process. Input plugins (`.dli`) weren't either.
- The engine dispatcher is there: `0x60BDB8` points to `0x16fd90` as in the game (observed), and the game module makes its engine calls through it.
- **The calls a hook uses as its frame don't come:** 868 is made by game event 1 only, 494–496 by game event 24 only (derived). In their place a hook can use these (all observed with [a hook inside](#a-hook-through-a-launcher)):

| Point | Comes | Good for |
| ----- | ----- | -------- |
| the network tick `0x2fb2b0` | every turn of the loop | a frame for scripts |
| engine call 12 | for every line of the console | session changes, joins, leaves and chat as text |
| engine calls 790 and 791 | with every [session message](network.md#session-messages) | laps, splits, penalties, states |

- Someone has to load the hook, though: a launcher, as described next. A DLL that the game imports by name was not tried.

### A hook through a launcher

Tried with a launcher and a DLL of our own, both in Rust (observed, unless marked). Nothing goes into the game folder.

**Launcher**

1. Set `SteamAppId` to `415600` and start `kart.exe -dedicated …` with `CreateProcess` and the flag `CREATE_SUSPENDED`, in the game folder.
2. `VirtualAllocEx` and `WriteProcessMemory` for the path of the DLL, then `CreateRemoteThread` on `LoadLibraryW`.
3. A second remote thread calls an exported init function of the DLL. It should return a value of its own: if it doesn't, end the process, which has not run an instruction yet. Looking up the DLL's address with a module snapshot failed once in this early state, so try again.
4. `ResumeThread`. All this took 11 to 18 ms.

**The code is still encrypted then.** The imports are resolved while the process is suspended, but the game's code is not readable: SteamStub unpacks it 0.17 to 0.19 s after the start. So the init function must not patch code. Do this instead:

1. In init, replace only the import pointer of `timeGetTime` at `0x383950`. SteamStub does not write the imports again.
2. The first call of it on the main thread comes from engine init (`0x1a8e00`), with the code unpacked and before the game module is bound. Compare the bytes of a function, then place all hooks there.
3. The engine dispatcher pointer `0x60BDB8` is still `0` at that moment. Detour `0x159620`, which writes it (20 bytes, room for a 14-byte jump), and store your forwarder instead. This way the hook sees every engine call, also those of game event 45, which reads the settings.

**One detour is enough** (observed, in the server hook of this repository). Of the hooks above it needs only the game event entry `0x3beb0`, placed at the first `timeGetTime`:

- At the entry of event 45 the dispatcher pointer is set, and 811 comes only at the end of that event. So the pointer can be replaced there, without a detour of `0x159620`.
- Event 46 comes every turn of the loop, right after the network tick: 64 per second in one run, about 170 in another, as under [What runs](#what-runs). It serves as the frame, without a detour of `0x2fb2b0`.
- Event 48 comes before anything is closed, so scripts can still use the server.

The version is known before the game has run: the time stamp in the header is readable while the code is still encrypted. SteamStub needs that header: with another time stamp in memory the server ended by itself (observed).

The main loop calls `timeGetTime` too. So the same init works in a server that already runs: started by a remote thread, it placed the hooks on the main thread within 13 ms, and took the dispatcher pointer in the next network tick.

**The same launcher works for the normal game** (`-testing`, with a full path for `-set params`): the hook had all engine calls from the first one on, and the plugins of the `plugins` folder ran next to it. For the player's game it has no advantage over a `.dlo` but the earlier start, and needs the launcher every time.

**What the hook can do inside**

| Goal | How | Result |
| ---- | --- | ------ |
| Run scripts regularly | detour of the network tick `0x2fb2b0`: move the first 6 bytes, `40 53 48 83 EC 20` | called on the main thread every turn of the loop, 64 to 180 times per second, see [What runs](#what-runs). Measure the time, don't count calls. The kart data moves in ticks of 30 ms |
| Follow joins, leaves and sessions | detour of the game event entry `0x3beb0`, see [hook-points.md](hook-points.md#inline-hooks) | events 5, 8 to 12 and 14 to 20 with their arguments and return value, see [network.md](network.md#server-events) |
| Read what a player writes | engine call 803, which the game makes in game event 16: call it yourself in the forwarder and look at the result | a player's `/time` was answered in the next tick. Texts with `!` are taken by the player's own game, so use another sign. **The server's own messages raise event 16 too**, with client `-1`: skip them, or the script answers itself |
| Write to a player or to all | engine call 802, at most 99 bytes | arrives, private ones too, but [not before the player loads](server-scripting.md#when-a-message-arrives). Returns `0` also for a client that isn't there |
| Kick | engine call 808 | the player's game has reason `4` (engine call 871), the server raises event 10 with `4`. In the same tick 809 still gives the reason |
| Run a console command | `0x1a7d30(1, text)`, the way of the remote admin; `(0, text)` ends the server | `!start qualify` ended the practice; the qualify began 5 s later |
| Change the weather now | write the server's block `0x562F90`, engine call 369 with world 2, then 790 with kind `8` and the 100 bytes | the server's world and the player's weather block have it. The player's own world 1 and his sky keep the old weather until the next session, unless a hook in his game switches them: see [Weather for everybody](server-scripting.md#weather-for-everybody). A session reads the block's record of its own kind, so all four must be written: with only the first, the next session had the weather of the settings again |
| Change weather or track for good | read the settings with 775, change them, start again with 772 (536 bytes, [layout](network.md#event-settings)) | tried with the weather; for the track see `!restart` [below](#console-remote-admin-and-log). The event starts anew, and connected players are sent back to the choice of the kart, from where they come back with "Start". **Whoever is on track then loses his game, and an unknown track crashes the server**: see [server-scripting.md](server-scripting.md#starting-the-event-again). A player who joined after that had the rain in world 1 as well |
| Keep the server private | drop engine call 811 in the forwarder, from the start | no packet at all in 25 and 30 s (without the drop the first one came after 11 s), and `0x9A14D0` stays `0`. Joining by address works as before. 792 then returns `1` and sends nothing |
| Load `.dlo` plugins | engine call 924 `(folder, "krp", 6, user data folder)` | `Startup` ran and the count `0x6219F0` was `1`; `Shutdown` came at the end. **The game makes none of the callbacks on a server**, so the hook has to: calls 925, 936, 938 and 940 reached the plugin with the size given. The plugin had no `DrawInit`; one that loads pictures or fonts was not tried, as there is no OpenGL |
| Survive a bad script | a structured or vectored handler around a `catch_unwind`, see [hook-points.md](hook-points.md#when-script-code-crashes) | a panic and an access violation in a script, and one inside an engine call, were caught. The server and its player went on |
| Leave a running server | put back the pointer, the import and the code bytes at the end of a tick, and free the DLL half a second later from a thread | the code was the same as in the file, the DLL was gone, the server ran on. Another version of the hook was then loaded into the same server |

**Cost.** The hook's own work was 15 to 26 µs per tick, with a file looked up every fourth tick. The empty server needed less than 1 % of a processor core. The value changed more between runs (0.08 to 0.8 %) than between a server with the hook and one without, so the hook's share could not be measured this way.

**Trap:** a buffer that is too small for an engine call ends the server within a second (`0xC0000374` or an access violation elsewhere), and no handler catches that. It happened with 778, see [engine-calls.md](engine-calls.md#runtime-check-server-and-client-calls).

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

**`restart_delay` above 5 s didn't bring the next track** while a driver was there. The server counts the delay (ms in `0x40F284`) only while the event is over (`0x139b00`), and that lasted the 5 s of `COMPLETE`; then the final began again and the count went back to `0` (observed). With the delay at 15 the final was repeated, after a disqualification and also after a race that the driver had finished; with 3, written into `0x40F288`, the next event came 3.3 s after `COMPLETE`. That the default of 300 s never gets there either is derived. `!start` and `!restart` work at any time, but [a restart crashes the game of everyone on track](server-scripting.md#starting-the-event-again), and `!start` needs a race event. `restart_delay` and `force_quit` are read only for a race event, not with `testing_day=1`.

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
| `Quit` button (window message `WM_COMMAND` 1), or `QUIT` through the remote admin | the normal end: engine shutdown with game event 48, `CLOSE` to the master server, ports free. Gone after 0.1 s (both observed). The button is the child with id 1 of the server's window, so a program can find it without an address (observed) |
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

## Runtime check: a hook inside (2026-12-22, `release14`)

Method: seven starts of an own server through the launcher, with random passwords, two places and a neutral name, one guest with the probe on the same PC, and nine starts of a normal test session through the same launcher. Two DLLs went into the suspended process. The first kept the server on the PC: it replaced three imports of `kart.exe`, `sendto` (`0x3839a0`, the only function for sending that `kart.exe` imports), `getaddrinfo` (`0x3839b0`) and `bind` (`0x3839d0`). Names got a loopback address as the answer, sockets were bound to `127.0.0.1`, and a packet to any other address would have ended the process before it was sent. That never happened. All packets for the master server, 34 of them recorded, went to a socket on the same PC; the first one came 10 s after the start, or when the guest joined. The second DLL was the hook.

An independent check repeated this with its own test scripts and copies of the same launcher and DLLs: nine more starts of a server, two of them without the hook, and eight test sessions. It repeated the start, 811 with and without the drop, chat, the crash guard, poll, rights, kicking, weather, 772, the plugin, leaving and loading the hook again. It corrected the turns per second, the processor use and what 809 gives after 808.

Predicted before and confirmed: the code is encrypted at the injection, no callbacks reach a plugin, dropping 811 stops all announcements, the weather message changes the block but not world 1.

Not covered: more than one player, a real race with the hook, a run of hours, plugins with pictures, a server that is really public.

## Unknowns

- How a hook behaves on a server with many players or over days: the runs lasted up to nine minutes, with one guest.
- How the server looks in the game's public list, and how long a listing stays without `CLOSE`. The list was not queried.
- Whether a player who is logged in to the master server is listed with his id in `HOSTDATA`.
