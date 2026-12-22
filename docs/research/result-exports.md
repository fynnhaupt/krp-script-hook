# Result exports, live feed and lap data

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of an IDA Pro export (Hex-Rays pseudocode and disassembly), and a [runtime check](#runtime-check). Statements are read from the code unless marked "inferred" or "observed".

What the game writes about a session (HTML, XML, CSV), how it reports a running session to another program (live feed), how a server is controlled from outside (remote admin), and which functions give a script lap times, positions and gaps. The structs and the race logic behind it are in [sessions.md](sessions.md), the dedicated server's settings in [network.md](network.md#dedicated-server).

## What a script can do with it

| Goal | How | Tried |
| ---- | --- | ----- |
| Save the current session as CSV, at any time | Call `0x48230(session, group, path)` | yes, test session and race |
| Save any table as HTML | Call one of the [HTML writers](#html-writers) with a full path | yes, all but the challenge's |
| Save everything as XML | Call `0x4f040(path, contacts)`. Needs the server's data, so only offline or on the server | yes |
| Write a report or XML file of its own | [Engine calls 49–60](#own-reports-through-the-engine) | yes |
| Read laps, splits, positions, gaps | The [getters](#getters) | yes |
| Record a session as text | Engine call 813 with kind `1`: the [live feed](#live-feed) into a file | yes, in a test session |
| Let another program follow a session | Engine call 813 with kind `0`: the live feed over UDP | yes, in a test session |
| Send that program messages of the script's own | Engine calls 815 and 816 | yes |
| Control the server from another program | Engine call 817: the [remote admin](#remote-admin) | yes, on the local server |

Neither the feed nor the remote admin needs a dedicated server: they start in the local server of a test session, which doesn't [announce itself](network.md#master-server). On someone else's server a script has the client's getters and the client's writers, but no feed.

Call all of this on the main thread. The writers return when the file is written.

## Client and server versions

The event struct exists twice, for the client (`0x5BC1A0`) and the server (`0x572410`). Most getters and writers exist twice as well, with the same arguments. The client's work everywhere, the server's only where the server runs: offline, or on the server itself.

Arguments used below:

- `session` and `group` as in [sessions.md](sessions.md#event-types-and-sessions). For a test session they are `1` and `0`.
- `path` is the full path of the file. The folder must exist; the writers don't create it.
- `units`: `0` metres, km/h, °C; `1` miles, mph, °F; `2` only speeds in mph.

## CSV

`0x48230(session, group, path)` returns `0`, or `1` if it can't open the file (both observed). It reads the client's struct.

**Automatic.** With `[export] auto` in `profile.ini` (`0x66E0A0`, can be switched while running; observed) the client writes a file when a session ends: at state `32` for practice, qualify and warmup, at state `512` for the races. The place is the client's handler for session states, `0x857d0`; don't call that one, it changes the client's state. Test sessions write none.

File: `<user data>\exports\<YYYYMMDD-HHMMSS>-<track>-<session>.csv`, with the session as `practice1`, `qualify1`, `warmup1`, `qualifyheat` and two letters, `secondchanceheat`, `prefinal` or `final` (`final` observed).

Every value is in double quotes, separated by commas. Quotes inside a name are not escaped. Times are in seconds, speeds in m/s, both with six decimals. A block starts with its name, an empty line ends it:

| Block | Columns | When |
| ----- | ------- | ---- |
| header, one pair per line | `Format` (`PiBoSo CSV Export`), `Data Source`, `Venue`, `Length` (m), `Event` (`TestingDay`, `Race`), `Name` (if there is one), `Date` (dd/mm/yy), `Time`, `Session`, `Length` (minutes) or `Laps`, `Conditions`, `AirTemperature`, `GroundTemperature` | always |
| `Entries` | `Num`, `RaceNum`, `Name`, `Kart`, `Category` | always |
| `StartingGrid` | `Pos`, `RaceNum`, `NotClassified` | race |
| `Classification` | `Pos`, `RaceNum`, `LapTime`, `Lap`, `Total`, `Gap`, `Speed` | timed session |
| `Classification` | `Pos`, `RaceNum`, `Status`, `Reason`, `RaceTime`, `Laps`, `Lapped`, `Gap`, `Penalty` | race |
| `FastestLap` | `Pos`, `RaceNum`, `LapTime`, `Lap`, `Gap`, `Speed` | race |
| `Analysis`, race number | `LapNum`, `LapTime`, `T1`, `T2`, `Speed`, `Invalid` | per kart |
| `Penalties`, race number | `Num`, `Offence`, `Lap`, `Type`, `Penalty` | race, per kart |

- `T1` and `T2` count from the start of the lap, so the second sector is `T2 − T1`.
- `RaceTime` already includes the penalties (observed: 90.717 s and a 5 s penalty give 95.717).
- `LapNum` counts from 1, but `Lap` under `Penalties` counts from 0: a penalty in the second lap is `1` (observed).
- `-` stands for no value.

In a challenge the event and session names are not set before they are written, so expect garbage there (inferred).

## HTML writers

All give `0`. The file is HTML 4.01 in ISO-8859-1.

| Table | Client | Server | Arguments | Columns |
| ----- | ------ | ------ | --------- | ------- |
| Entry list | `0x3cab0` | `0x48ad0` | `(path, units)` | number, driver, kart |
| Classification of a timed session, or fastest laps of a race | `0x3cf60` | `0x48fa0` | `(session, group, path, units)` | position, number, driver, kart, time, lap (best/total), gap, speed; conditions |
| Starting grid | `0x3fa40` | `0x4b860` | the same | position or `NC`, number, driver, kart |
| Race classification | `0x400e0` | `0x4bf10` | the same | position, number, driver, kart, laps, total time, gap, penalty; conditions |
| Lap analysis | `0x3e210` | `0x4a0e0` | client: `(session, group, test session 0 or 1, path, units)`; server: as above | per kart: lap, lap time, three sectors, speed; `*` before an invalid lap |
| Ideal laps | `0x3eda0` | `0x4abf0` | as above | position, number, driver, ideal time, best time; ranking of each sector |
| Penalties | `0x411c0` | `0x4cf50` | as above | number, driver, lap, penalty, offence |
| Own best laps | `0x3c280` | | `(path)` | track, time, date, and kart |

All of these were called with a path of the script's own and wrote their file (observed). The client's lap analysis was called with `0` as its third argument only. `Kart` is the short name in the client's files; CSV and XML have the full one (observed).

- `0x3c280` reads `profiles\<profile>\records.ini`. `0x6B0FE4` picks the kart, `0` for all.
- With a folder that doesn't exist, `0x3cf60` still returns `0` and writes nothing (observed). Check for the file.

**The game's own dialog.** The "export" buttons in the pit and best lap screens open the dialog `idd_export_save` (`0x41eb0`). It ends in `0x41b00(kind, session, group, name, units)`, which creates `<user data>\exports` and writes `<name>.html` there. Kinds: `0` best laps, `1` analysis of a test session, `2` entries, `3` classification or fastest laps, `4` grid, `5` race classification, `6` analysis, `7` ideal laps, `8` penalties; `9` (summary) writes nothing. `0x41e30(name)` returns `1` if that file exists. Both were called, with kind `6` (observed).

The export of a kart setup is separate, see [setup.md](setup.md#sharing-and-exporting).

## XML

`0x4f040(path, contacts)` writes the whole event from the server's struct (observed in a test session and in a race). `contacts` other than `0` adds the contacts.

```
PiBoSoXML version="1.0"
  Source                 Kart Racing Pro
  Results
    Track                Name, Length
    Event                Type, Name, Date (Unix time)
    Entries / Entry      RaceNum, Name, Kart, Category, GUID, Extra
    <session>            TestingDay, Practice0, Qualify0, Warmup0, QualifyHeat.., SecondChanceHeat, PreFinal, Final
      Length or Laps
      Weather            Conditions, AirTemperature, GroundTemperature
      StartingGrid       Entry Num="0": RaceNum, Pos, NotClassified
      Classification     Entry Num="0": as in the CSV file
      FastestLap         Entry Num="0": RaceNum, Pos, LapTime, Lap, Gap, Speed
      Analysis           Entry Num="0": RaceNum, then Lap Num="0": LapTime, T1, T2, Speed, Invalid
      Penalties          Entry Num="0": RaceNum, then Penalty Num="0": Offence, Lap, Type, Penalty
      Contacts           Contact Num="0": Time, RaceNum1, RaceNum2, RelSpeed
```

`StartingGrid`, `FastestLap` and `Penalties` are for races only. Every `Num` counts from 0, and so does the number in `Practice0`; `Pos` and the laps in `Classification` and `FastestLap` count from 1. Special characters such as `&` in a name are not escaped (read), so such a file is not valid XML.

## What a dedicated server writes

`0x995d0(end of event)` does it, called with `0` after each reported session state and with `1` at the end of the event. It only acts if the flag at `0x6F7468` is set, which `-dedicated` does. The settings of `server.ini`:

| Key | Global | Meaning |
| --- | ------ | ------- |
| `[export] results` | `0x6F78E4` | `1` html, `2` xml, `3` both |
| `[export] directory` | `0x6F7480` | default `<user data>\exports`; the text in memory ends with a slash |
| `[export] prefix` | `0x6F7A20` | goes before the date |
| `[export] incremental` | `0x6F76A4` | HTML after each session, instead of all at the end of the event |
| `[export] units` | `0x6B1184` | as above |
| `[export] contacts` | `0x6F7A04` | contacts in the XML file |

- HTML: `<prefix><YYYYMMDD-HHMMSS>-<track>-<session>_<table>.html`. The track name is `<track>` or `<track>_<layout>`.
- XML: `<prefix><YYYYMMDD-HHMMSS>-<track>.xml`, one for the event.

| Session | Tables |
| ------- | ------ |
| `testingday` | `entries`, `classification`, `analysis`, `ideallaptime` |
| `practice1`, `qualify1`, `warmup1` | `classification`, `analysis`, `ideallaptime`; the entries are called `practice_entries` and so on |
| races, such as `final` | `startinggrid`, `classification`, `fastestlap`, `analysis`, `penalties`, and `entries` with `incremental` |

Without `incremental`, a race event gets one `<prefix><date>-<track>-entries.html` for all sessions.

A script can use this offline: fill the globals, set `0x6F7468` to `1`, call `0x995d0`, and set the flag back to `0` before the next frame, since other code reads it. Observed: with `1` in a test session it wrote the four `testingday` tables and the XML file; in a finished race, one call with `0` and one with `1`, with `incremental` on, gave the six tables of `final` and the XML file.

A super server (see [network.md](network.md#dedicated-server)) uses `0xb0ab0` instead, with `…-challengepractice_<table>.html` or `…-challengerace_<table>.html`, or one `.xml`. It ignores the prefix, and writes nothing with `results = both`, because it only compares with `1` and `2`. Not tried.

Two more settings save files on a dedicated server: `[replay] save` (`<prefix><date>-<session>-<track>.rpy`), and `[race] save`, which writes the state of the event for `[race] resume` (`<date>-<track>.ini` and files beside it).

## Own reports through the engine

The writers use these calls of the engine dispatcher. All return `0` when they work.

| Id | Arguments | Does |
| -- | --------- | ---- |
| 49 | `(out handle, path, title)` | Starts an HTML file |
| 50 | `(handle, size in %, bold, text)` | A paragraph |
| 51 | `(handle)` | Blank space (not tried) |
| 52 | `(out table, handle, columns, widths, alignments, head size, body size, border style)` | A table. `widths` (in %) and `alignments` (`0` left, `1` centre, `2` right) are `int` arrays |
| 53 | `(handle, table, row, column, bold, text)` | A cell; row `-1` is the head |
| 54 | `(handle, table, text, size, alignment)` | A caption (not tried) |
| 55 | `(handle)` | Writes the file and closes it |
| 56 | `(path)` | Starts an XML file. Only one can be open; a second call returns `1` (observed) |
| 57 | `(name, attributes)` | Opens an element |
| 58 | `(name)` | Closes it |
| 59 | `(name, attributes, values)` | A whole element with one child per value |
| 60 | none | Closes the file |

`attributes` and `values` are lists in the form `"key","value","key","value"`. `Count="1"` instead gives a broken `Count=1=""` (observed). An own table and an own XML file were written this way.

## Live feed

A text report of the running session, made by the server: into a file, or over UDP to one other program.

| Id | Arguments | Does |
| -- | --------- | ---- |
| 813 | `(0, port, password)` | Starts it over UDP. Port `0` means 54420 (the default server port at `0x664248` plus 10) |
| 813 | `(1, flags, path)` | Starts it into a file. Flags: `1` track positions, `2` contacts |
| 814 | `(out state, out flags)` | `1` if the feed is off. State `1`: waiting for a program or for its `START`; `2`: sending. A file is always `2` |
| 815 | `(text, size)` | Sends a message that must arrive (`MSG`) |
| 816 | `(text, size)` | Sends a message that may be lost (`DATA`) |

- 813 returns `1` if the feed is already on. No call to stop it was found; it ends with the server (`0x3095c0`). A file is complete only then.
- 815 and 816 add their text as it is, so end it with an empty line. A script's own `MYSCRIPT` message arrived in the file and over UDP (observed).
- The file has only the messages, without `MSG` and `DATA`.

### Protocol

Plain text without encryption; the password too. Every line ends with `\n`.

| Program sends | Server answers |
| ------------- | -------------- |
| `CONNECT`, password | `OK`, `krp`, `7681` (name and version of the network protocol, inferred); or `WRONGPASSWORD`; or `FULL` if another program is connected |
| `START`, positions `0`/`1`, contacts level | first the state so far, then everything new. Works once per connection |
| `ACK`, number | the next `MSG` |
| `KEEPALIVE` | `ALIVE` |
| `DISCONNECT` | nothing |

- **`MSG`**: a number from 0, then one or more messages. It is sent again every 2 s until its `ACK` comes (observed), and no other `MSG` goes out before that.
- **`DATA`**: one or more messages, no number, no `ACK`.
- Before `CONNECT` nothing else is answered (observed for `KEEPALIVE`).
- A program that sends nothing for 60 s loses its place. Another one got in after about 65 s of asking every 5 s (observed).
- A packet has at most 1,400 bytes. Each message is built in 1,000 bytes and what doesn't fit is left out, so `CLASSIFICATION` may be cut short with many karts (inferred).

### Messages

A message is its name, its fields one per line, and an empty line. **Don't split at empty lines:** an empty field is an empty line too. In a test session the event's name is empty, and so is the last field of `ENTRY` (observed). Read each message by its number of fields.

Times are whole milliseconds, speeds m/s. "Observed" means seen in the file or over UDP.

| Message | Fields | Observed |
| ------- | ------ | -------- |
| `EVENT` | `TESTINGDAY`, `RACE` or `CHALLENGE`; name; track; track length (m); categories and karts, or `OPEN`. A challenge adds its kind, length and tries | test session |
| `ENTRY` | race number, driver, kart, kart's short name, categories, GUID, extra | yes |
| `ENTRYREMOVE` | race number | |
| `SESSION` | session; state, `--` in a test session; minutes or laps | yes |
| `SESSIONSTATUS` | session, state | yes |
| `SESSIONENTRY` | race number | yes |
| `WEATHER` | `CLEAR`, `CLOUDY` or `RAIN`; air, track temperature (°C) | yes |
| `BESTLAP`, `LASTLAP` | race number, session time at the lap's end, lap time, lap number (`LASTLAP`: laps done), split 1, split 2, speed. Only in the state after `START` | yes |
| `TRACKDATA` | finish line, split 1, split 2, speed trap (m along the centreline), number of segments. Only with positions on | yes |
| `TRACKSEGMENT` | index; `0` straight or `1` curve; length; radius, negative to the left; heading in degrees; x; z; height | yes |
| `SPLIT` | race number; `0` or `1`; time since the start of the lap | yes |
| `SPEED` | race number, speed | yes |
| `LAP` | race number, invalid `0`/`1`, session time at its end, lap time, split 1, split 2, speed | yes |
| `PENALTY` | race number, index, `TIME` or `POS`, value (s), offence such as `CUTTING` or `JUMPSTART` | `TIME` |
| `DRIVERSTATUS` | race number; `DNS`, `RET` or `DSQ`; reason | |
| `CONTACT` | time, race number 1, race number 2 (`-1`: not a kart), relative speed. Needs contacts on, see below | |
| `CHALLENGEDATA` | name, kart, short name, GUID, extra, tries and result of a driver | |
| `END` | none; the event is over | |
| `CLASSIFICATION` | session, state, session time, minutes, laps of the leader, laps of the race, then the karts in order; every 2 s as `DATA` | yes |
| `TRACKPOSITION` | race number, x, y, z (m); every second as `DATA` | yes |

Karts in `CLASSIFICATION`:

- **Timed session**: race number; best lap; if it isn't `0`: lap number, laps, gap (`--` for the first), speed; then `PIT` or `TRK`.
- **Race**: race number; `DNS`, `DSQ` or the total time with penalties; if it isn't `0`: laps, gap (time, `L` and a number of laps, or `--`); then the sum of penalties in s, or `--`.

Seen in the file, after one lap of a race: `2`, `52280`, `1`, `--`, `5`, for a lap that ended at 47.280 s with a 5 s penalty.

Names of sessions: `WAITING`, `TESTINGDAY`, `PRACTICE n`, `QUALIFY n`, `WARMUP n`, `QUALIFYHEAT a-b`, `SECONDCHANCEHEAT`, `PREFINAL`, `FINAL`. States seen in a race: `PRESTART`, `STARTSEQUENCE`, `INPROGRESS`, `RACEOVER`; the others are in [sessions.md](sessions.md#session-states).

**Contacts** also need engine call 419 `(2, level)`, which the game makes at the start of the event only and which works only while the level is still `0`. A script that wants them must call it itself; the call returned `0`, but no contact happened in the check.

`SESSIONSTATUS`, `PENALTY` and `DRIVERSTATUS` come in race events only. If a script turned a test session into a race, the feed gets no new `EVENT`, and its `WEATHER` had zeros, as had the XML file (observed): both use the [server's weather](effects-and-weather.md#where-it-is-kept), which that recipe doesn't fill. For races it is at `0x562FD8`, laid out like the client's at `0x410168`; fill it before the session starts (read, not tried).

## Remote admin

Engine call 817 `(port, password)` opens it; port `0` means 54430. **Call it once only**: it always returns `0`, but on a port that is already open it replaces the working socket with `-1`, and from then on nothing is answered (observed). A connected program stays registered until its 60 s are over.

`CONNECT`, `KEEPALIVE` and the 60 s work as in the live feed. Commands:

| Program sends | Does |
| ------------- | ---- |
| `CMD`, number, `MSG`, line | Runs a console line |
| `CMD`, number, `QUIT` | Ends the game, not only the server (observed) |
| `CMD`, number, `DISCONNECT` | Ends the connection (not tried) |

- The answer is `ACK` and the number. A command whose number isn't higher than the last one gets its `ACK` but isn't run again (observed), so repeat a command with the same number until the `ACK` comes.
- No text comes back; the `ACK` doesn't say if the command worked.
- A line that isn't a command goes to everyone as chat (observed as engine call 802). The commands are in [network.md](network.md#dedicated-server). `!start final` started a race on the local server, after the event had been changed to a race as in [sessions.md](sessions.md#trying-a-race-alone) and `0x4103BC` set to `2` (observed). In a plain test session `!start` does nothing, as it asks for event type `2`.

The password goes over the network unencrypted, and `QUIT` closes the game: a script that opens this port should use a password.

## Getters

They return `0` if they worked, else `1`, except where noted, and write results through pointers. `lap` is a [lap record](#lap-record). "yes" means that every version in the row was called, and that they gave the same, correct result.

| Client | Server | Arguments | Gives | Tried |
| ------ | ------ | --------- | ----- | ----- |
| `0x142d20` | `0x13ac70` | out 176 bytes | the event: the first 176 bytes of the struct | client |
| `0x147c80`, `0x147cc0` | `0x13cc90`, `0x13ccd0` | out text; out `float` | track name; length in m | client |
| `0x144180` | `0x13b4b0` | index, out | race number of an entry | yes |
| `0x144290` | `0x13c2f0` | race number, out texts | names; the server's also gives GUID and extra | |
| `0x1441d0` | `0x13b500` | session, group, out | number of karts in the session | yes |
| `0x144230` | `0x13b560` | session, group, index, out | race number of one of them | yes |
| `0x144370` | `0x13c4a0` | out `int[5]` | current session, group, two heat letters, state | yes |
| `0x1444d0` | `0x13c680` | out | session time in ms: left in a timed session, passed in a race or test session | yes |
| `0x146d90`, `0x146e80` | `0x13d6f0`, `0x13d7e0` | session, group, out | length in minutes; in laps. `1` in a test session | yes; in a race only the client's laps |
| `0x1482f0` | `0x13ddc0` | session, group, out `int`, four out `float` | conditions, air, track temperature, wind speed, direction | yes |
| `0x146810` | `0x13b7f0` | race number, session, group, out | laps done | yes |
| `0x146fa0` | `0x13b5c0` | race number, session, group, lap from 0, out lap, out `int[5]` | any lap, and `1` for each of lap time, three sectors and speed that is the kart's best | yes |
| `0x144ef0` | `0x13c020` | race number, session, group, out lap, (client only) out | last lap, and how many laps were faster | yes |
| `0x1450f0` | `0x13c140` | race number, session, group, out lap, out | best lap and its number from 1 | yes |
| `0x1451e0` | `0x13c190` | race number, session, group, out lap | ideal lap: best sectors put together | yes |
| `0x145230` | `0x13c1e0` | race number, session, group, sector 0–2, out `float` | best time in one sector alone | yes |
| `0x1473c0` | `0x13cfb0` | session, group, position from 0, out | race number at that position | yes |
| `0x1471d0` | | race number, session, group, out | position from 0 | yes |
| `0x1477d0` | `0x13d030` | session, group, position, out | ranking of the best laps, races only | client |
| `0x1478b0` | `0x13d110` | session, group, position, out | ranking of the ideal laps | yes |
| `0x147930` | `0x13d190` | session, group, sector, position, out | ranking of one sector | yes |
| `0x147480` | `0x13de80` | session, group, position, out, out | starting grid: race number, not classified | yes |
| `0x1455c0` | `0x13cd10` | race number, session, group, offset, out `float` | gap between the best laps in s | client |
| `0x1458c0` | `0x13e2d0` | race number, session, group, offset, out `float`, out | race gap in s, or in laps | client |
| `0x145280` | `0x13e730` | race number, session, group, out `float`, out | race time with penalties, laps | client |
| `0x145440` | `0x13e150` | race number, session, group, lap from 0, out `float` | race time at the end of a lap, without penalties; `0` if it isn't driven yet. `1` outside races | client |
| `0x148710` | | race number, out `float` | session time at which the current lap began; `1` in the pit | client |
| `0x141f30` | `0x130180` | race number, session, group, out `float` | sum of the time penalties; `1` if there are none | client |
| `0x148600` | `0x13e8f0` | race number, out | in the pit | yes, on the track |
| `0x148670` | `0x13e960` | race number, session, group, out | has finished | yes |
| `0x148940` | | race number, session, group | returns `1` if the kart is in the session | yes |
| `0x144d10` | | session, group | returns `1` while the session runs | test session |
| `0x146730`, `0x141080` | | race number, out `float[3]` | pit stall, grid stall: position along the track, sideways, angle | |
| | `0x13f6b0` | session, group, out | number of contacts | `0` |
| | `0x13f720` | session, group, index, out time, out, out, out `float` | a contact: two race numbers and the speed | |

`offset` is `0` for the gap to the leader, `-1` to the kart ahead, `1` to the one behind ([sessions.md](sessions.md#getters)). For the leader both gap functions return `1` with `0` as the gap (observed).

**The time in the current lap** is the session time minus the result of `0x148710`.

Take care:

- There is no check of positions and most indexes. Ask for the number of karts first.
- A session that the event doesn't have crashes some of them, such as `0x1441d0`, `0x144230` and `0x1482f0`: the pointer to its data is null and not checked. In a test session `session` and `group` are ignored.
- `0x148670` looks up the result with the kart's index among the entries, not among the session's karts. When not every entry takes part in the session, it may answer for another kart (inferred).

### Lap record

24 bytes: `int` flags (bit 0: invalid), `float` split 1, split 2, lap time, session time at the end of the lap, speed at the speed trap. Splits count from the start of the lap; the ideal lap has `0` as its end.

## Functions that change something

These work on the session itself. On the client's struct they only change what this player sees; the server doesn't know.

| Function | Arguments | Does | Tried |
| -------- | --------- | ---- | ----- |
| `0x1412e0` | race number, driver, kart, short name, categories, pit stall | Client: adds an entry | yes |
| `0x1487d0` | session, group, race number | Client: adds it to a session | yes |
| `0x145dd0` | race number, session, group, `float` lap time, `float` session time at its end, `float[2]` splits, `float` speed, flags | Client: adds a lap, updates bests, leader and classification. `1` for an unknown entry or a kart that has finished | yes |
| `0x141570` | race number | Client: removes an entry (`0x14d280` with the client's struct) and sorts again | yes |
| `0x13d900` | session, conditions, `float` air, track temperature, wind speed, wind direction | Server: the weather that the getter `0x13ddc0` and the server's exports show. Doesn't change the weather itself | yes, for `0x13ddc0` |
| `0x13ea00` | session, group, mode, `int` time, three `int[50]`: order as race numbers, two lists of place shifts | Server: edits the starting grid of a race. Mode `-1` resets, `0` previews, `1` applies. With `-1` and `1` it also continues the event, if its state is `4096`; else it returns `1`, though the grid has already changed | mode `0` |

With the first three a script can show a **ghost driver** in the game's own tables. Observed: an entry 99 with a lap 1.5 s faster than the player's best was first in the classification, the player's gap was `1.5`, the HTML and CSV files had both; the server still had one entry. In a race its lap that ended 0.72 s after the player's gave the gap `0.7191`, and `1` lap once the player had finished a lap more. It has no kart on the track, and other drivers don't see it.

Not for scripts, but part of the same code:

| Function | What it is |
| -------- | ---------- |
| `0x143010(message)` | Client: applies a session start from the server; clears the data of that session and later ones |
| `0x14b810(out int[50], out int[3][50], struct, session, group)` | Works out the rankings by ideal lap and by sector. Safe to call (observed), but the getters above give the same |
| `0x149b00(struct, race number)`, client `0x1485b0(race number)` | Lane check at a rolling start: `0` in the lane; `2`, `3`, `4` more than 0.5, 1 and 1.5 m outside; `1` when it doesn't apply (observed outside a start) |
| `0x1494a0(struct)` | Every tick: sets a kart's flags for "slow or in trouble" and for "lapping, less than 100 m ahead" |
| `0x14deb0(struct, 4)` | Points table of the qualify heats |
| `0x14d280(struct, race number)` | Removes an entry and sorts all sessions again. The server uses it when a player leaves |
| `0x1543a0(handle, skip, state)` | Not about sessions: packs a kart's state and hands it to engine call 910, every tick. Inferred: for the [replay recorder](replays.md) |

## Runtime check

Runtime check (2026-12-22, `release14`; the probe on the test track, driven by a script, two runs of the game). Expected beforehand: the values and files that the code predicts, as described above.

- **First run.** The feed into a file; three laps in the test session (the third not finished); each getter marked "yes" on both sides, compared with the callbacks `RunLap`, `RunSplit` and `RaceSpeed`; all writers; the ghost driver; the dedicated server's export. Then a race over two laps, started as in [sessions.md](sessions.md#trying-a-race-alone), with a 5 s penalty through `0x12fb40`, the automatic CSV file, the race writers, and the ghost driver again.
- **Second run.** The feed over UDP and the remote admin, with a program on the same PC: wrong password, second program, missing `ACK`, 60 s of silence, own messages, repeated command numbers, `!start final`, `QUIT`.

Observed:

- The first lap: `RunLap` gave 43,299 ms, the getters 43.2996 s with splits 13.8652 and 24.9254; the feed's `LAP` had `56722`, `43299`, `13865`, `24925`, `14.0`.
- 813 returned `0`, and `1` when called again; the server port was 54410 and the feed's 54420.
- The first `MSG` came four times, 2 s apart, until it was confirmed; `DATA` went on meanwhile.
- `0x48230` returned `1` for a folder that doesn't exist.

Not covered: a second real kart, a dedicated or remote server, challenges, groups, contacts, `DRIVERSTATUS`, `ENTRYREMOVE`, `CHALLENGEDATA`, `END`, and the grid editing modes `1` and `-1`.

## Unknowns

- Everything listed as not covered; it is read from the code only.
- Whether `CLASSIFICATION` is really cut short with a full grid.
- Whether contacts reach the feed in a test session after a script's own call of 419.
- A way to stop the feed without stopping the server.
- How the ghost driver looks in the game's own screens; only its data and the files were checked.
