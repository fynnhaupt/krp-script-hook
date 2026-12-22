# Shipped plugins

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of the plugins in the game's `plugins` folder (IDA Pro, Hex-Rays; hashes [below](#the-files)), PiBoSo's [public files](#pibosos-public-files), and [runtime checks](#runtime-check-the-plugins-on-their-own) of the plugins alone and in the game.

Addresses are RVAs. Those in a section on a plugin belong to that plugin's file; all others to the unpacked executable.

What a script author can do with this:

- **Read the local kart from another process**, without writing a plugin: `proxy64.dlo` keeps the latest event, session, lap, split and telemetry data in [shared memory](#proxy64dlo-shared-memory). It is on by default.
- **Receive the same data over the network**: `proxy_udp64.dlo` sends it as [UDP packets](#proxy_udp64dlo-udp), up to 100 times a second. It is off by default.
- **Get a log of every run**: `telemetry64.dlo` writes a [CSV file](#telemetry64dlo-csv-log) each time the player leaves the track. It is on by default.
- **Look up official field names and units**: PiBoSo publishes the plugin interface as C source. It answers most of what [plugin-data.md](plugin-data.md) and [plugin-interface.md](plugin-interface.md) leave open, but [differs from `release14` in a few places](#where-the-public-example-and-release14-differ).

All of this covers only the player's own kart. For the other karts a plugin has to export the `Race*` callbacks, which none of the shipped plugins does.

## The files

| File | Size | Linked (UTC) | SHA-256 |
| ---- | ---- | ------------ | ------- |
| `proxy64.dlo` | 10,752 | 2019-03-15 | `c2b508bdc3f627b546999027091f72c8ed91229cdea3bed6f09686aa8b1f273f` |
| `proxy_udp64.dlo` | 13,824 | 2019-03-15 | `0faed477d70e7537ac5382f978ece6c9e618a731d286de5c4227e5e6468e5f43` |
| `telemetry64.dlo` | 96,768 | 2019-03-15 | `40bfd6811e7628ea758b7a65190a54357415a87e9a920b0fe092da7bd0b5564f` |

`xinput64.dli` is an input plugin; see [plugin-interface.md](plugin-interface.md#input-plugins-dli).

A `vertest64.dlo` in the `plugins` folder is not part of the game. The one examined was a Rust test plugin linked on 2026-12-21, which logs facts about the loaded executable to a temporary folder. It exports `RunStart`, `RunStop`, `Startup` and `Shutdown` besides the version functions.

All three shipped plugins return `9` from `GetInterfaceVersion`, `"krp"` from `GetModID` and `6` from `GetModDataVersion`, as the loader demands. They export:

| Callback | `proxy64` | `proxy_udp64` | `telemetry64` |
| -------- | --------- | ------------- | ------------- |
| `Startup`, `Shutdown`, `EventInit`, `RunInit`, `RunDeinit`, `RunStart`, `RunStop`, `RunTelemetry` | yes | yes | yes |
| `RunLap`, `RunSplit` | yes | yes | no |

`RunStart` does nothing in any of them. None exports `EventDeinit`, `Draw` or a `Race*` callback.

### Settings

Each plugin reads an `.ini` file from the process's working directory (`_getcwd`), which is the game folder when the game is started normally, with `GetPrivateProfileInt` and `GetPrivateProfileString`, section `[params]`. It reads the file once, in `Startup`, so a change needs a restart of the game. Only `proxy_udp.ini` comes with the game; for the other two, create the file, or go without and get the defaults.

A plugin that is turned off returns `-1` from `Startup`, so the game unloads it.

## `proxy64.dlo`: shared memory

`Startup` (`0x1030`) creates a named file mapping, `Local\KRPProxyObject`, of 1,112 bytes. PiBoSo [introduced it](https://forum.kartracing-pro.com/index.php?topic=620.0) for external programs and publishes the [source](http://www.kartracing-pro.com/downloads/krp_proxy.c), which matches the shipped file in every function read.

A reader opens it with `OpenFileMapping(FILE_MAP_READ, …)` and `MapViewOfFile`. `Local\` limits it to the same Windows session. It exists from the game's start until the game and all readers have closed it.

Settings in `proxy.ini`:

| Key | Default | Meaning |
| --- | ------- | ------- |
| `disable` | `0` | anything but `0` turns the plugin off |
| `sample_rate` | `10` | updates per second while driving: `10`, `20` or `50`. **Any other value means 100** |

Layout:

| Offset | Size | Content |
| ------ | ---- | ------- |
| `0x000` | 4 | layout version (`int`): `1` |
| `0x004` | 4 | state (`int`), see below |
| `0x008` | 748 | the last `EventInit` data ([layout](plugin-data.md#eventinit-748-bytes)) |
| `0x2F4` | 120 | the last `RunInit` data ([layout](plugin-data.md#runinit-120-bytes)) |
| `0x36C` | 16 | the last `RunLap` data ([layout](plugin-data.md#runlap-16-bytes-and-racelap-40-bytes)); zeroed by `RunInit` |
| `0x37C` | 4 | which line was crossed last (`int`): `0` start/finish, `1` a split |
| `0x380` | 12 | the last `RunSplit` data ([layout](plugin-data.md#runsplit-12-bytes-and-racesplit-24-bytes)); **not** zeroed by `RunInit` |
| `0x38C` | 176 | the last `RunTelemetry` data ([layout](plugin-interface.md#runtelemetry-data-176-bytes)) |
| `0x43C` | 4 | `RunTelemetry`'s `time` (`float`, seconds on track) |
| `0x440` | 4 | `RunTelemetry`'s `pos` (`float`, `0` to `1` along the centre line) |
| `0x444` | 4 | time in the current lap (`float`, seconds) |
| `0x448` | 4 | lowest engine speed of the last lap (`int`, RPM) |
| `0x44C` | 4 | highest engine speed of the last lap (`int`, RPM) |
| `0x450` | 4 | lowest engine temperature of the last lap (`float`, °C) |
| `0x454` | 4 | highest engine temperature of the last lap (`float`, °C) |

State:

| Value | Set by | Meaning |
| ----- | ------ | ------- |
| `0` | `Startup`, `RunDeinit` | the game runs, not on track |
| `2` | every `RunTelemetry` | on track and running |
| `1` | `RunStop` | on track, paused |
| `-1` | `Shutdown` | the game has closed |

`RunInit` and `RunStart` do not touch the state: it turns `2` with the first telemetry.

The values from `0x444` on are the plugin's own (`0x1450`):

- It takes the kart to cross the line when `pos` falls from above `0.5` to below `0.5` between two updates, and computes the moment by interpolating between the two. The time is therefore close to the game's lap time, not equal to it.
- Before the first crossing, the "current lap" counts from the moment the kart went on track.
- The temperature is the water's if `EventInit` `0x140` is set (water-cooled), else the cylinder head's.
- **The minima of the run's first, incomplete lap are always `0`**: the plugin starts them at `0` and only lowers them. They are right from the first full lap on.

What to watch for:

- There is no lock and no counter. The plugin copies all 1,112 bytes on each callback, so a reader can catch half of an update (read; not seen happening). Read twice and compare, or check that `time` at `0x43C` is the same before and after.
- **All running games write into the same mapping.** With several games, the content flips between them, and the first one to close leaves `-1` there until another one writes (observed). Tell them apart by the kart id at `0x06C`.
- The setup name in the `RunInit` data has leftovers from the stack after its terminating zero (observed). Read it only up to the zero.

## `proxy_udp64.dlo`: UDP

Sends from a thread of its own, once `enable` is set in `proxy_udp.ini`. PiBoSo's [description](https://forum.kartracing-pro.com/index.php?topic=6404.0) of the packets agrees with the code, except that strings are shortened (see `evnt`). It only sends; it reads nothing from the socket.

| Key | Default in the code | Shipped | Meaning |
| --- | ------------------- | ------- | ------- |
| `enable` | `0` | `0` | `1` turns the plugin on |
| `port` | `30000` | `30000` | port the packets come from, bound on all network interfaces |
| `ip` | `127.0.0.1:30001` | `127.0.0.1:30001` | receiver. An IPv4 address, no host name (at most 21 characters are read). Without a port, `port` is used |
| `delay` | `1` | `1` | hundredths of a second between `data` packets, at least `1` |
| `info` | `0` | not listed | anything but `0` also sends the four other packets |

`Startup` (`0x1c00`) fails, and the game unloads the plugin, if `port` is taken. So of several games with the same `proxy_udp.ini`, only the first one sends (read).

Every packet starts with a tag of four characters and a zero. All numbers are little-endian, 4 bytes, and follow without padding, so they are **not aligned**.

| Packet | Sent | Content after the tag | Size |
| ------ | ---- | --------------------- | ---- |
| `data` | every `delay` | not on track: state `0` | 9 |
| | | on track: state (`1` paused, `2` running), `time` in ms (`int`), the 176 bytes of `RunTelemetry` | 189 |
| `evnt` | every second | the `EventInit` data, strings shortened | varies |
| `sesn` | every second | the first five fields of the `RunInit` data, then the setup name, shortened | 26 or more |
| `lap ` (with a space) | 5 times a second | the last `RunLap` data | 21 |
| `splt` | 5 times a second | which line was crossed last (`0` start/finish, `1` split), then the last `RunSplit` data | 21 |

- **Strings are sent up to and including their zero**, not as 100 bytes. An `evnt` packet has to be read field by field: driver name, kart id, kart name, ten numbers (`0x12C` to `0x150` of `EventInit`), categories, dash, track id, track name, track length (`float`), event type (`int`). It is at most 1,024 bytes long.
- The packets come all the time, also in the menus. Before the first event, `evnt` and the others hold zeros and empty strings (observed).
- The `data` thread has its own clock and does not wait for new telemetry: it can send the same values twice, or skip some. `time` tells them apart. It reads the data without a lock, so one packet can mix two updates (read).
- The plugin always asks the game for 100 updates per second, whatever `delay` says. `delay` only sets how often it sends.
- `RunInit` zeroes the lap and split data. `pos` is not sent; the lap position has to come from elsewhere, such as the shared memory.

## `telemetry64.dlo`: CSV log

Collects samples in memory from `RunInit` on and writes them to a file at `RunDeinit`, on a thread of its own (`0x1570`). `RunInit` and `Shutdown` wait until the file is written, and with them the game.

Settings in `telemetry.ini`:

| Key | Default | Meaning |
| --- | ------- | ------- |
| `disable` | `0` | anything but `0` turns the plugin off |
| `sample_rate` | `10` | samples per second: `20`, `50`, `100`; any other value means 10 |
| `unique_filename` | `0` | `0`: always `logdata.csv`, **which the next run overwrites**. Otherwise the date and time the run started: `2026-12-22_02-00-02.csv` |
| `log_folder` | the user data folder | put in front of the file name as it is, so it needs a trailing `\` |
| `min_time` | `0` | runs whose samples cover fewer seconds are not written |
| `delay` | `0` | seconds on track before the first sample |
| `data_maxsize` | `8000000` | memory for samples in bytes, 88 per sample. When it is full, the rest of the run is not recorded: after 2.5 hours at 10 samples per second, 15 minutes at 100 (derived) |

By default this means: `Documents\PiBoSo\Kart Racing Pro\logdata.csv` holds the last run (observed).

The file has twelve lines of `"name","value"`, an empty line, the column names, their units, an empty line, then one line per sample, every value in quotes. Most header lines are fixed. The ones with content:

| Line | Content |
| ---- | ------- |
| `Venue`, `Vehicle`, `User` | track name, kart name, driver name, from `EventInit` |
| `Date`, `Time` | when the run started, local time, `MM/DD/YY` and `HH:MM:SS` |
| `Sample Rate` | samples per second |
| `Duration` | seconds from the first to the last sample |
| `Beacon Markers` | the times the kart crossed the start/finish line, in seconds on track, separated by `, `; found the same way as in `proxy64.dlo` |

| Column | Unit | From `RunTelemetry` |
| ------ | ---- | ------------------- |
| `Time` | s | `time` |
| `Distance` | m | `pos` × track length, so it starts again at the line |
| `Engine` | rpm | `0x00` |
| `CylHeadTemp`, `WaterTemp` | C | `0x04`, `0x08` |
| `Gear` | | `0x0C` |
| `Speed` | km/h | `0x14` × 3.6 |
| `LatAcc`, `LonAcc` | G | `0x30`, `0x38` |
| `Steer` | deg | `0x78` |
| `Throttle`, `Brake`, `FrontBrakes`, `Clutch` | % | `0x7C` to `0x88`, × 100 |
| `YawVel` | deg/s | `0x6C` |
| `PosX`, `PosY` | m | `0x18`, `0x20`: `PosY` is the game's **z** |

The plugin also collects fuel and the four wheel speeds, but does not write them.

## PiBoSo's public files

| File | Content |
| ---- | ------- |
| [`krp_example.c`](http://www.kartracing-pro.com/downloads/krp_example.c) | the whole `.dlo` interface: every struct with field names and units, every callback. For interface version 9 and data version 6, the ones `release14` demands |
| [`krp_proxy.c`](http://www.kartracing-pro.com/downloads/krp_proxy.c) | source of `proxy64.dlo` |
| [`input_int.c`](http://www.kartracing-pro.com/downloads/input_int.c) | the `.dli` interface, version 3, without the rumble that version 4 adds |

The first and the last are linked on the [downloads page](https://www.kartracing-pro.com/?page=downloads), the second in the forum. The forum threads: [output plugins](https://forum.kartracing-pro.com/index.php?topic=6.0), [proxy plugin](https://forum.kartracing-pro.com/index.php?topic=620.0), [UDP proxy](https://forum.kartracing-pro.com/index.php?topic=6404.0), [input plugins](https://forum.kartracing-pro.com/index.php?topic=2078.0). The server dates the first two files 2024-02-08. No source for `proxy_udp64.dlo` or `telemetry64.dlo` was found.

Every struct size in the example equals the size the game passes (see [plugin-interface.md](plugin-interface.md#callbacks)). `RaceHoleshot`, which the loader looks up but nothing calls, is not in it.

### What they settle

Each row was "inferred" or "not known" from the code alone. The meaning is PiBoSo's; the last column says what else speaks for it.

| Callback | Offset | Meaning | Confirmed by |
| -------- | ------ | ------- | ------------ |
| `Startup` | return value | `0` 100 Hz, `1` 50 Hz, `2` 20 Hz, `3` 10 Hz, `-1` off | the divisors in `0x19a970`, and how the shipped plugins map their `sample_rate` |
| `EventInit` | `0x12C` | drive: `0` direct, `1` clutch, `2` gearbox | |
| | `0x130` | number of gears | |
| | `0x134`, `0x138`, `0x13C` | maximum, limiter and shift RPM | |
| | `0x140` | cooling: `0` air, `1` water | `proxy64.dlo` picks the temperature by it |
| | `0x144`; `0x148`, `0x14C` | best engine temperature; lower and upper alarm limit, °C | |
| | `0x150` | fuel capacity in litres | |
| | `0x1B8` | dash | |
| `RunInit`, `RaceSession` | conditions | `0` sunny, `1` cloudy, `2` rainy | |
| | the two `float` after it | air and track temperature in °C | |
| `RunTelemetry` | `0x04`, `0x08` | cylinder head and water temperature, °C | the CSV columns |
| | `0x0C` | gear, `0` neutral | |
| | `0x10` | fuel in litres | |
| | `0x14` | speed in m/s | CSV factor 3.6; observed |
| | `0x18` | position of a reference point on the chassis, not of the centre of gravity | |
| | `0x24` | velocity of the centre of gravity in world coordinates, m/s | observed |
| | `0x30` | acceleration of the centre of gravity, along the kart's axes (right, up, forward), in G, averaged over 10 ms. Without gravity: `0` at rest | CSV unit; observed |
| | `0x3C` | rotation matrix, kart to world: its columns are the kart's right, up and forward directions in the world | observed |
| | `0x78` | steering angle in degrees, negative to the left | CSV unit; observed |
| | `0x7C`–`0x88` | throttle, brake, front brake, clutch, `0` to `1`; clutch `0` is engaged | CSV factor 100 |
| | `0x8C` | wheel speeds in m/s: front left, front right, rear left, rear right | observed |
| | `0xAC` | steering torque in Nm | |
| `RunSplit` | `0x08` | difference to the best lap, ms | observed |
| `TrackCenterline` | segment `0x08` | radius, negative for a left turn | [observed](plugin-data.md#trackcenterline) |
| | segment `0x18` | height at the start, in metres | |
| | race data | positions along the centre line of the start/finish line, split 1, split 2 and the speed trap | the code keeps one, two and one positions (`0x13fc30`) |
| `RaceEvent` | `0x00` | `-1` for a replay | `0xef5a0` sends `-1` |
| `RaceAddEntry` | `0x194` | `1`: the driver has left the event, and the fields after it are not set | `0x87260` sends it so |
| `RaceSession` | `0x008`, `0x00C` | qualify heat: the two groups, `0` for A | |
| | `0x0E8` | race numbers in grid order | `0x147480`: `-1` in a testing event |
| Session state | | race sessions: `16` in progress, `32` start lights, `64` sighting lap, `128` warm-up lap, `256` before the start, `512` race over, `1024` completed, `2048` rolling start. Practice, qualify, warm-up: `16` in progress, `32` completed | the code compares the state with these values, all but `64` (such as `0x144d10`, `0x12c060`) |
| Session | | with event type `4`: `0` waiting, `1` practice, `2` race. With event type `2`, session `0` is most likely waiting too (inferred: same record) | `0x149300` |
| `RaceSpeed`, `RaceLap` | speed | m/s | observed |
| `RaceCommunication` | `0x10` | `1` did not start, `2` retired, `3` disqualified | the last two: `0x86580` |
| | `0x1C` | lap index | results export `0x47610` |
| `RaceClassification` | entry `0x24` | `0` on track, `1` in the pits | |
| `RaceVehicleData` | `0x04` | `0`: not on track, and the fields after it are not set | |
| | `0x0C`–`0x1C` | gear, speed in m/s, steering from `-1` (left) to `1`, throttle, brake | |
| `SpectateVehicles` | arguments | number of karts; an array of 104 bytes each (race number, `char[100]` name); index of the selected one, `-1` for none; where to write the index to select. Return `1` after writing it | `0xf7390` |
| `SpectateCameras` | arguments | number of cameras; their names one after the other, zero-terminated; index of the selected one; where to write the new index. Return `1` after writing it | `0xf7390` |

The camera list (`0xf7390`): `0` is automatic. For a kart on track, the kart's own cameras follow, then orbit, free and free roaming; otherwise only free roaming. The names are in the player's language.

The world's axes: x right, y up, z forward (north), as in [track-files.md](track-files.md#conventions).

### Where the public example and `release14` differ

| What | Example | `release14` |
| ---- | ------- | ----------- |
| Session in a testing event | always `0` | `1`, in `RunInit`, `RaceLap`, `RaceSplit` and `RaceSpeed` (observed) |
| `RaceLap` `0x24` | `1` personal best, `2` overall best | **Wrong lap.** The code (`0x85db0`) sets it when exactly one earlier lap was faster, so on the driver's second-best lap, and never on a best one. `RunLap` `0x0C` adds 1 to the same count and is right. Observed twice: laps of 46.3 s and 52.7 s gave `0` and `2` here, `1` and `2` in `RunLap` |
| `RaceCommunication` `0x14`, reason of a disqualification | `0` jump start, `1` too many offences, then `3`–`6` rolling start, `7` race director | without a gap: `0`, `1`, `2` speeding, `3` too slow, `4` left the corridor, `5` overtaking, `6` race director (`0x86580`) |
| `RaceCommunication` `0x18`, offence | `1` jump start, `3` cutting, `4`–`7` rolling start | without a gap: `1`, `2` cutting, `3` speeding, `4` too slow, `5` left the corridor, `6` overtaking (`0x86580`; the results export `0x47610` reads them the same way) |
| `RaceCommunication` `0x20`, kind of penalty | `1` time, `2` position | `0` time, `1` position (`0x86580`) |
| `RaceCommunication` `0x24`, penalty time | milliseconds | whole seconds: `0x14a400` adds them up as seconds, and only `RaceClassification` turns the sum into milliseconds (`0x93290`) |
| Session group in `RaceSplit` | | not set in a testing event: `313` in both laps, where `RaceLap` had `0` (observed; inferred: leftover memory) |
| Session state `32` in a race | start lights | `RaceSessionState` reports `16` instead (`0x857d0`); `RaceClassification` shows `32` |

`TrackCenterline`'s race data also needs care: on joining, `0x87260` sends the callback in its first step, but takes the positions from a server message that it reads in a later one. So they are `0` after the first join, as [observed](plugin-data.md#trackcenterline), and those of the previous event after another (read). For a replay (`0xef5a0`), they are read from the replay before the call.

### Input plugins

`input_int.c` gives the same offsets as [plugin-interface.md](plugin-interface.md#input-plugins-dli) and names the rest:

| Struct | Offset | Content |
| ------ | ------ | ------- |
| Info | `0x64` | the controller's UUID, `char[37]`, by which the engine tells controllers apart; the display name is at `0x00`, `char[100]` |
| | `0x90`, `0xB6`, `0xC4`, `0xC5`, `0xC6` | number of axes, sliders, buttons, POV hats and dials (`char` each) |
| | `0x92` | six axes, each minimum, maximum, centre |
| | `0xB8` | largest value of each slider |
| | `0xC7` | largest value of each of eight dials (`char`) |
| Data | `0x3C` | eight dials (`char`) |

## Runtime check: the plugins on their own

Runtime check (2026-12-22). A Python script loaded copies of the three plugins into its own process, called their callbacks as the game does, with a different value in every field, and read the shared memory, the UDP packets and the CSV files. The game did not run.

Observed:

- `Startup` returned `3`, `2`, `1`, `0` for sample rates of 10, 20, 50 and 100. For 25, `proxy64` returned `0` (100 Hz) and `telemetry64` returned `3` (10 Hz). `disable = 1` and `enable = 0` returned `-1`.
- Shared memory: every field where the table says, all four states, the lap time by interpolation, `0` as the minima of the first lap, and water or cylinder head temperature depending on `EventInit` `0x140`.
- UDP: packet sizes, rates and contents as in the table; with `delay = 5`, 20 `data` packets per second; paused, the packets went on with state `1` and the last values.
- CSV: columns, units and factors as in the table. A `data_maxsize` of 440 kept five samples, `delay = 2` dropped the first two seconds, `min_time` kept a short run from being written.

## Runtime check: the plugins in the game

Runtime check (2026-12-22, `release14`), with the probe on the test track, kart `ms_kf1`, in a testing event. A Python script read the shared memory every millisecond while the probe drove two laps at 13 and 11 m/s; the probe logged the callbacks. Up to three other games ran at the same time.

Observed:

- The shared memory changed every 0.1 s of track time, 10 times a second, and its lap and split data equalled the logged `RunLap` and `RunSplit`.
- Its last lap time before the line was 46.28 s at a game lap time of 46.344 s. The CSV's `Beacon Markers` gave laps of 46.325 s and 52.637 s, where the game gave 46.344 s and 52.658 s.
- The other games' data appeared in the same mapping, in turns, and `-1` whenever one of them closed.
- `logdata.csv` had the run after the kart went back to the pit, with the kart's name.
- Velocity turned by the transposed rotation matrix came out as `(0, 0, speed)` on the straights, for headings of 90° and −90°. In a left turn at 12.7 m/s, the steering was −18°, the sideways acceleration −0.67 G (speed × yaw rate gives −0.62 G), and the left front wheel slower than the right one.
- `RaceSpeed` came 2 to 3 s after each crossing, 30 m behind the line, and once before the first full lap.

Not covered: `proxy_udp64.dlo` inside the game (its settings lie in the game folder, which was left as it was), pausing in the game, and any race session.

## Unknowns

- Whether the public example's numbers for `RaceCommunication` belong to another version of the game. `release14` was only read here; no penalty was provoked.
- The unit of the positions in `TrackCenterline`'s race data: likely metres along the centre line, as in the track's `.rdf` (inferred).
- How often a reader of the shared memory really catches half an update.
- Everything in [What they settle](#what-they-settle) without an entry in the last column rests on PiBoSo's word alone.
