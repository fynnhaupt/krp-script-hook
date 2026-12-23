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
| Write an HTML or XML file of its own | [Engine calls 49–60](#own-reports-through-the-engine) | yes |
| Read laps, splits, positions, gaps | The [getters](#getters) | yes |
| Record a session as text | Engine call 813 with kind `1`: the [live feed](#live-feed) into a file | yes, test session and race |
| Let another program follow a session | Engine call 813 with kind `0`: the live feed over UDP | yes, in a test session |
| Send that program messages of the script's own | Engine calls 815 and 816, [at most 1,300 bytes each](#messages-of-your-own) | yes |
| Control the server from another program | Engine call 817: the [remote admin](#remote-admin) | yes, on the local server |

Neither the feed nor the remote admin needs a dedicated server: they work in the local server of a test session, which doesn't [announce itself](network.md#master-server). On someone else's server a script has the client's getters and the client's writers, but no feed.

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
| Lap analysis | `0x3e210` | `0x4a0e0` | client: `(session, group, heading, path, units)`, heading `1` in a test session, else `0`; server: as above | per kart: lap, lap time, three sectors, speed; `*` before an invalid lap |
| Ideal laps | `0x3eda0` | `0x4abf0` | as above | position, number, driver, ideal time, best time; ranking of each sector |
| Penalties | `0x411c0` | `0x4cf50` | as above | number, driver, lap, penalty, offence |
| Own best laps | `0x3c280` | | `(path)` | track, time, date, and kart |

All of these were called with a path of the script's own and wrote their file (observed). `Kart` is the short name in the client's files; CSV and XML have the full one (observed).

- `0x3c280` reads `profiles\<profile>\records.ini`. `0x6B0FE4` picks the kart, `0` for all.
- With a folder that doesn't exist, `0x3cf60` still returns `0` and writes nothing (observed), though the engine reports the failure. Check for the file.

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

`0x995d0(end of test)` does it. It only acts if the flag at `0x6F7468` is set, which `-dedicated` does. The settings of `server.ini`:

| Key | Global | Meaning |
| --- | ------ | ------- |
| `[export] results` | `0x6F78E4` | `1` html, `2` xml, `3` both |
| `[export] directory` | `0x6F7480` | default `<user data>\exports`; the text in memory ends with a slash |
| `[export] prefix` | `0x6F7A20` | goes before the date |
| `[export] incremental` | `0x6F76A4` | write after each session, instead of once at the end of the event |
| `[export] units` | `0x6B1184` | as above |
| `[export] contacts` | `0x6F7A04` | contacts in the XML file |

When it writes:

| Event | Argument | `incremental` | Writes |
| ----- | -------- | ------------- | ------ |
| test session | `1` | either | the tables and the XML file (observed). With `0` nothing |
| race event | `0` | on | the tables of the current session and the XML file so far, once that session is over: state `32` in a timed session, `512` in a race (observed for a race; while it ran, nothing) |
| race event | `0` | off | everything, once `0x139b00()` returns `1`: the last session of the event is over, for a race in state `1024`. In state `512` it wrote nothing (observed) |
| race event | `1` | either | nothing (observed) |

- HTML: `<prefix><YYYYMMDD-HHMMSS>-<track>-<session>_<table>.html`. The track name is `<track>` or `<track>_<layout>`.
- XML: `<prefix><YYYYMMDD-HHMMSS>-<track>.xml`, always with the whole event so far.

| Session | Tables |
| ------- | ------ |
| `testingday` | `entries`, `classification`, `analysis`, `ideallaptime` |
| `practice1`, `qualify1`, `warmup1` | `classification`, `analysis`, `ideallaptime`; with `incremental` also the entries, called `practice_entries` and so on |
| races, such as `final` | `startinggrid`, `classification`, `fastestlap`, `analysis`, `penalties`, and `entries` with `incremental` |

Without `incremental`, a race event gets one `<prefix><date>-<track>-entries.html` for all sessions.

A script can use this offline: fill the globals, set `0x6F7468` to `1`, call `0x995d0` as in the table, and set the flag back to `0` before the next frame, since other code reads it. In a finished race, one call with `0` and `incremental` on gave the six tables of `final` and the XML file (observed).

A super server (see [network.md](network.md#dedicated-server)) uses `0xb0ab0` instead, with `…-challengepractice_<table>.html` or `…-challengerace_<table>.html`, or one `.xml`. It ignores the prefix, and writes nothing with `results = both`, because it only compares with `1` and `2`. Not tried.

Two more settings save files on a dedicated server: `[replay] save` (`<prefix><date>-<session>-<track>.rpy`), and `[race] save`, which writes the state of the event for `[race] resume` at the end of the session it names (`<date>-<track>.ini`, with the tyre sets and the [state of the track](effects-and-weather.md) in files beside it).

## Own reports through the engine

The writers use engine calls 49–55 (HTML) and 56–60 (XML). A script can use them too; the arguments are in [content-files.md](content-files.md#report-writers). All were called and wrote their files (observed). What matters beyond that table:

- Order for a page: 49, then any of 50 (paragraph), 51 (blank line) and 52 (table) with 53 (cells) and 54 (caption), then 55. The file is written by 55.
- The column widths of 52 are **pixels** (`<COL width="30">`, observed), not percent; the font sizes are percent. Head size, body size and border style come last, as in `(out table, handle, 2, widths, alignments, 100, 100, 4)`.
- Rows that are skipped are written as empty rows (observed).
- 49 and 56 return `1` if the file can't be opened (observed with a missing folder). 56 also returns `1` while another XML file is open (observed).
- An element of 57 or 59 gets **one attribute at most**: of `"A","1","B","2"` only `A="1"` was written (observed).
- Names and values are separated by commas, not by `=`: `"Num","0"`. The text `Num="0"` gives `Num="0"=""`, which is not valid XML (observed). A value with a comma works if it is in double quotes (observed).

## Live feed

A text report of the running session, made by the server: into a file, or over UDP to one other program.

| Id | Arguments | Does |
| -- | --------- | ---- |
| 813 | `(0, port, password)` | Starts it over UDP. Port `0` means 54420 (the default server port at `0x664248` plus 10). Password: at most 33 characters, not checked |
| 813 | `(1, flags, path)` | Starts it into a file. Flags: `1` track positions, `2` contacts between karts, `4` (with `2`) also with walls |
| 814 | `(out state, out flags)` | `1` if the feed is off. State `1`: waiting for a program or for its `START`; `2`: sending. A file is always `2` |
| 815 | `(text, size)` | Sends a message that must arrive (`MSG`) |
| 816 | `(text, size)` | Sends a message that may be lost (`DATA`) |

- 813 returns `1` if the feed is already on, or if the file can't be opened. It returns `0` even if the UDP port is taken (read).
- Port 54420 is the same for every game on the PC. Give a port of your own when several games run.
- The file has only the messages, without `MSG` and `DATA`. It is complete only when the server ends (`0x3095c0`), with `END` as its last message (observed). To read it earlier, call `0x30cefe` (`fflush`) with the `FILE*` at `0xE06DA8` (observed).

**Stopping it.** There is no engine call for that. This worked for UDP: call `0x2e6210` with the `int` at `0xE067A4` (closes the socket), then set the `int`s at `0xE067A0`, `0xE067CC` and `0xE067D0` to `0`. After that 813 started a new feed, also into a file (observed). For a file, `fclose` (`0x30cde0`) with the `FILE*` at `0xE06DA8` takes the place of the first call (read, not tried). Messages not confirmed by then stay in the queue and go to the next program.

### Messages of your own

815 and 816 add their text as it is. End it with an empty line, and give it a name that the game doesn't use. They return `0` when the feed is sending, and `1` while it is off or before `START` (observed). A script's own message arrived in the file and over UDP (observed).

**Keep a text at 1,300 bytes or less.** The engine doesn't check the size, and over UDP one that doesn't fit into a packet does harm (observed with 1,450 bytes; a file has no such limit, read):

- 815: the message never goes out and blocks all later ones. The program gets only empty `MSG` packets, hundreds per second. Restarting the feed doesn't help, as the queue stays.
- 816: the game hangs for good.

### Protocol

Plain text without encryption; the password too. Every line ends with `\n`.

| Program sends | Server answers |
| ------------- | -------------- |
| `CONNECT`, password | `OK`, `krp`, `7681` (name and version of the network protocol, inferred); or `WRONGPASSWORD`; or `FULL` if another program is connected |
| `START`, positions `0`/`1`, contacts `0`, `1` or `3` | first the state so far, then everything new. Works once per connection |
| `ACK`, number | the next `MSG` |
| `KEEPALIVE` | `ALIVE` |
| `DISCONNECT` | nothing |

- **`MSG`**: a number, then one or more messages. It is sent again every 2 s until its `ACK` comes (observed), and no other `MSG` goes out before that. The numbers start at 0 and go on over connections and restarts of the feed: after a new `CONNECT` the first one was 5 (observed). So confirm any number, and only skip one that you have already read.
- **`DATA`**: one or more messages, no number, no `ACK`.
- Every packet of both kinds ends with one more empty line after its last message (observed). Skip it.
- Before `CONNECT` nothing else is answered (observed for `KEEPALIVE`). After `START`, another `CONNECT` from the same program isn't either (observed); send `DISCONNECT` first.
- What `START` asked for stays on for later programs until the feed ends (read).
- Contacts `1` means between karts, `3` also with walls. `2` gives none: it sets only the flag for walls (814 gave flags `5`; the rest read).
- A program that sends nothing for 60 s loses its place. Another one got in after about 65 s of asking every 5 s (observed).
- A packet has at most 1,400 bytes. Each message is built in 1,000 bytes and what doesn't fit is left out, so `CLASSIFICATION` is cut short with many karts: with 36 that all had a lap it ended in the middle of the 35th, at 1,000 bytes. 36 without a lap needed 399 bytes (observed).

### Messages

A message is its name, its fields one per line, and an empty line. **Don't split at empty lines:** an empty field is an empty line too. In a test session the event's name is empty, and so is the last field of `ENTRY` (observed). Read each message by its number of fields. A reader written that way from the table below read a whole test session and a race (observed).

Times are whole milliseconds, speeds m/s. "Observed" means seen in the file or over UDP.

| Message | Fields | Observed |
| ------- | ------ | -------- |
| `EVENT` | `TESTINGDAY`, `RACE` or `CHALLENGE`; name; track; track length (m); categories and karts, or `OPEN`. A challenge adds its kind, length and tries | test session |
| `ENTRY` | race number, driver, kart, kart's short name, categories, GUID, extra | yes |
| `ENTRYREMOVE` | race number; when a driver leaves (`0x131090`) who has no lap in any session. One with a lap stays in the lists, only marked as gone, and no message comes then. It comes later if the driver's laps are cleared: each start of a session removes such drivers (`0x130fb0`; called directly, observed; at a session's start, read). In a race event it stays away as long as the race number is in the list at `0x5724C4` (read) | yes, also on a [dedicated server](dedicated-server.md#live-feed) |
| `SESSION` | session; state, `--` in a test session and in `WAITING`; minutes or laps | yes |
| `SESSIONSTATUS` | session; state, **empty** for the two grid editing states | yes |
| `SESSIONENTRY` | race number | yes |
| `WEATHER` | `CLEAR`, `CLOUDY` or `RAIN`; air, track temperature (°C) | yes |
| `BESTLAP`, `LASTLAP` | race number, session time at the lap's end, lap time, lap number (`LASTLAP`: laps done), split 1, split 2, speed. Only in the state after `START` | yes |
| `TRACKDATA` | finish line, split 1, split 2, speed trap (m along the centreline), number of segments. Only with positions on | yes |
| `TRACKSEGMENT` | index; `0` straight or `1` curve; length; radius, negative to the left; heading in degrees; x; z; height | yes |
| `SPLIT` | race number; `0` or `1`; time since the start of the lap | yes |
| `SPEED` | race number, speed at the speed trap | yes |
| `LAP` | race number, invalid `0`/`1`, session time at its end, lap time, split 1, split 2, speed | yes |
| `PENALTY` | race number, index, `TIME` or `POS`, value (s), offence such as `CUTTING` or `JUMPSTART` | `TIME` |
| `DRIVERSTATUS` | race number; `DNS`, `RET` or `DSQ`. After `DSQ` one more field, the reason, such as `JUMPSTART` or `DIRECTOR` | `DSQ` |
| `CONTACT` | time, race number 1, race number 2 (`-1`: not a kart), relative speed. Needs contacts on, see below | yes |
| `CHALLENGEDATA` | name, kart, short name, GUID, extra, tries and result of a driver | no |
| `END` | none; the server stops, or [the event changes or restarts](dedicated-server.md#live-feed) | yes |
| `CLASSIFICATION` | session, state, session time, minutes, laps of the leader, laps of the race, then the karts in order; every 2 s as `DATA`, not in `WAITING` | yes |
| `TRACKPOSITION` | race number, x, y, z (m) for **every** kart on the track, one after the other in one message; none if nobody is on it. Every second as `DATA`. Only with positions on | one kart |

The last fields of `CLASSIFICATION` and `TRACKPOSITION` repeat, so these two do end at the first empty line; none of their fields is empty.

Karts in `CLASSIFICATION`:

- **Timed session**: race number; best lap; if it isn't `0`: lap number, laps, gap (`--` for the first), speed; then `PIT` or `TRK`.
- **Race**: race number; then `DNS` or `DSQ`, and nothing more; or the total time with penalties. If that isn't `0`: laps, gap (a time, `L 2` in one line for two laps, or `--`). Then, also with `0`: the sum of penalties in s, or `--`.

Seen: `2`, `0`, `--` before the first lap; `2`, `52280`, `1`, `--`, `5` for a lap that ended at 47.280 s with a 5 s penalty; `2`, `DSQ`.

Names of sessions: `WAITING`, `TESTINGDAY`, `PRACTICE n`, `QUALIFY n`, `WARMUP n`, `QUALIFYHEAT a-b`, `SECONDCHANCEHEAT`, `PREFINAL`, `FINAL`. States seen in a race: `GRIDEDITING`, `GRIDEDITINGCOMPLETE`, `PRESTART`, `STARTSEQUENCE`, `INPROGRESS`, `RACEOVER`; `WARMUPLAP`, `ROLLINGSTART` and `COMPLETE` are read. Their numbers are in [sessions.md](sessions.md#session-states).

**Contacts** also need the server's [hit records](physics-worlds.md#hit-records). The game switches them on only at the start of an event, for a feed that has asked for contacts by then (or for the export settings). Later a script must do it: engine call 419 `(2, level)`, which works only while the level is still `0`, and the level into the `int` at `0x41040C`. Without the second step the records are never marked as read, and each is sent again every tick (read). A contact comes about 1 s after the last touch. Two karts gave a `CONTACT` only when the records were switched on before the second driver joined, see [two-drivers.md](two-drivers.md#contacts-on-the-server) (observed). A kart driven into a wall in a test session with level `3` left no hit record (observed).

`SESSIONSTATUS`, `PENALTY` and `DRIVERSTATUS` come in race events only. If a script turned a test session into a race as in [sessions.md](sessions.md#trying-a-race-alone), the feed gets no new `EVENT`, and its `WEATHER` had zeros, as had the XML file (observed): both use the [server's weather](effects-and-weather.md#where-it-is-kept). For races it is at `0x562FD8`, laid out like the client's at `0x410168`. Filled before the session starts, `WEATHER` was right (observed: `CLEAR`, `20.0`, `33.1`).

## Remote admin

Engine call 817 `(port, password)` opens it; port `0` means 54430, the same for every game on the PC. **Don't call it twice with the same port**: it always returns `0`, but replaces the working socket with `-1`, and from then on nothing is answered (observed). Another call with a different port repairs that; the program stays connected and only has to change the port (observed).

`CONNECT`, `KEEPALIVE` and the 60 s work as in the live feed. Commands:

| Program sends | Does |
| ------------- | ---- |
| `CMD`, number, `MSG`, line | Runs a console line. More pairs of `MSG` and line may follow in the same packet (read; the `ACK` observed) |
| `CMD`, number, `QUIT` | Ends the game, not only the server (observed) |
| `CMD`, number, `DISCONNECT` | Ends the connection (observed) |

- Count the commands from **1**. The answer is `ACK` and the number. Number `0` is confirmed but not run (read; the `ACK` observed), and after a new `CONNECT` the count starts at 1 again (read).
- A command whose number isn't higher than the last one gets its `ACK` but isn't run again (observed), so repeat a command with the same number until the `ACK` comes.
- No text comes back; the `ACK` doesn't say if the command worked.
- A line that isn't a command goes to everyone as chat (observed as engine call 802). The commands are in [network.md](network.md#dedicated-server). `!start final` started a race on the local server, after the event had been changed to a race as in [sessions.md](sessions.md#trying-a-race-alone) and `0x4103BC` set to `2` (observed). In a plain test session `!start` does nothing, as it asks for event type `2`.

The password goes over the network unencrypted, and `QUIT` closes the game: a script that opens this port should use a password.

## Getters

The client's basic ones are also in [sessions.md](sessions.md#getters); here are the server's versions and the rest. They return `0` if they worked, else `1`, except where noted, and write results through pointers. `lap` is a [lap record](#lap-record). "yes" means that every version in the row was called, and that they gave the same, correct result.

| Client | Server | Arguments | Gives | Tried |
| ------ | ------ | --------- | ----- | ----- |
| `0x142d20` | `0x13ac70` | out 176 bytes | the event: the first 176 bytes of the struct | client |
| `0x147c80`, `0x147cc0` | `0x13cc90`, `0x13ccd0` | out text; out `float` | track name; length in m | client |
| `0x144180` | `0x13b4b0` | index, out | race number of an entry | yes |
| `0x144290` | `0x13c2f0` | race number, out texts | driver, kart, short name, categories (up to 40, 64, 32, 60 bytes); the server's two more: GUID (9 bytes, not text) and extra | yes |
| `0x1441d0` | `0x13b500` | session, group, out | number of karts in the session | yes |
| `0x144230` | `0x13b560` | session, group, index, out | race number of one of them | yes |
| `0x144370` | `0x13c4a0` | out `int[5]` | current session, group, two heat letters, state | yes |
| `0x1444d0` | `0x13c680` | out | session time in ms, see [below](#session-time) | yes |
| `0x1468c0` | `0x13d220` | session, group, out | time passed in a timed session in ms, at most its length | |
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
| `0x1478b0` | `0x13d110` | session, group, position, out | ranking of the ideal laps, timed and test sessions only | yes |
| `0x147930` | `0x13d190` | session, group, sector, position, out | ranking of one sector, timed and test sessions only | yes |
| `0x147480` | `0x13de80` | session, group, position, out, out | starting grid: race number, not classified | yes |
| `0x1455c0` | `0x13cd10` | race number, session, group, offset, out `float` | gap between the best laps in s | client |
| `0x1458c0` | `0x13e2d0` | race number, session, group, offset, out `float`, out | race gap in s, or in laps | client |
| `0x145280` | `0x13e730` | race number, session, group, out `float`, out | race time with penalties, laps | client |
| `0x145440` | `0x13e150` | race number, session, group, lap from 0, out `float` | race time at the end of a lap, without penalties; `0` if it isn't driven yet. `1` outside races | client |
| `0x148710` | | race number, out `float` | session time in s at which the current lap began. Returns `1` in the pit, before the first crossing of the line, and in a lap with a pit visit (the last one read) | client |
| `0x141f30` | `0x130180` | race number, session, group, out `float` | sum of the time penalties; `1` if there are none | client |
| `0x148600` | `0x13e8f0` | race number, out | in the pit | yes, on the track |
| `0x148670` | `0x13e960` | race number, session, group, out | has finished | yes |
| `0x148940` | | race number, session, group | returns `1` if the kart is in the session | yes |
| `0x144d10` | | session, group | returns `1` while the session runs; always in a test session | yes |
| `0x146730`, `0x141080` | | race number, out `float[3]` | pit stall, grid stall: position along the track, sideways, angle | |
| | `0x13f6b0` | session, group, out | number of contacts | `0` |
| | `0x13f720` | session, group, index, out time, out, out, out `float` | a contact: two race numbers and the speed | |

`offset` is `0` for the gap to the leader, `-1` to the kart ahead, `1` to the one behind ([sessions.md](sessions.md#getters)). For the leader both gap functions return `1` with `0` as the gap (observed).

Take care:

- There is no check of positions and most indexes. Ask for the number of karts first.
- A session that the event doesn't have crashes some of them, such as `0x1441d0`, `0x144230` and `0x1482f0`: the pointer to its data is null and not checked. In a test session `session` and `group` are ignored.
- `0x148670` looks up the result with the kart's index among the entries, not among the session's karts. When not every entry takes part in the session, it may answer for another kart (inferred).

### Session time

What `0x1444d0` and `0x13c680` give depends on the session:

| Session | Value |
| ------- | ----- |
| test session | time passed |
| timed session, state `16` | time left |
| timed session, state `32` | time passed since its end (read) |
| race, states `256`, `32` and `128` | time left in that state (observed for `256` and `32`) |
| race, state `16` and later | time passed in that state (observed for `16`) |

**The time in the current lap** in seconds is that value / 1000 minus the result of `0x148710`, but only in a test session and in a race in state `16` (observed in a test session). In a timed session use `0x1468c0` instead of `0x1444d0` (read).

Simpler for all of them: the time in the state at `+0x282C` of the session's [record](sessions.md#event-struct), in ms, minus the result of `0x148710`. It goes on when the time of a timed session is over (all observed: at the line it was within 18 ms of the completed lap in a test session, a race and a qualifying whose time ran out in the middle of the lap). In a race `0x148710` gives `0` from the start, so the first lap counts from there (observed).

### Lap record

24 bytes: `int` flags (bit 0: invalid), `float` split 1, split 2, lap time, session time at the end of the lap, speed at the speed trap. Splits count from the start of the lap; the ideal lap has `0` as its end.

## Functions that change something

These work on the session itself. On the client's struct they only change what this player sees; the server doesn't know.

| Function | Arguments | Does | Tried |
| -------- | --------- | ---- | ----- |
| `0x1412e0` | race number, driver, kart, short name, categories, `int` whether it has left | Client: adds an entry, in the pit and without a stall. The last number goes to `+0xC8` of the entry; give `0`. If the race number exists, only that changes, and it is in the pit (read). It checks neither the lengths (name 40 bytes, kart 64, short name 32, categories 60) nor the limit of 50 entries (read) | yes |
| `0x1487d0` | session, group, race number | Client: adds it to a session. Call it once: it doesn't check for a double (read) | yes |
| `0x145dd0` | race number, session, group, `float` lap time, `float` session time at its end, `float[2]` splits, `float` speed, flags | Client: adds a lap, updates bests, leader and classification. `1` for an unknown entry or a kart that has finished | yes |
| `0x141570` | race number | Client: removes an entry (`0x14d280` with the client's struct) and sorts again. Crashes if a session that has begun lacks the number: `0x14d100` then frees a wild pointer (read), so take a script's driver out [step by step](#karts-of-scripts-in-a-session) | yes |
| `0x13d900` | session, conditions, `float` air, track temperature, wind speed, wind direction | Server: the weather that the getter `0x13ddc0` and the server's exports show. Doesn't change the weather itself | yes, for `0x13ddc0` |
| `0x13ea00` | session, group, mode, `int` time, three `int[50]`: order as race numbers, two lists of place shifts | Server: edits the starting grid of a race. Mode `-1` resets, `0` previews, `1` applies. `1` doesn't take the order as it is: it sorts by it together with the shifts, in two passes that mix up indexes (read). [Writing the grid](server-scripting.md#the-starting-grid) is simpler. With `-1` and `1` it also ends the grid editing (state `4096` to `8192`, observed for `-1`). In any other state these return `1`, though the grid has already changed. State `4096` comes only if `+0xA0` in both event structs is `1` when the session starts (observed) | modes `0` and `-1` |

With the first three a script can show a **ghost driver** in the game's own tables. Observed: an entry 99 with a lap 1.5 s faster than the player's best was first in the classification, the player's gap was `1.5`, the HTML and CSV files had both; the server still had one entry. In a race its lap that ended 0.72 s after the player's gave the gap `0.7191`, and `1` lap once the player had finished a lap more. It has no kart on the track, and other drivers don't see it. A new session starts with the server's list, so add it again then (read).

### Karts of scripts in a session

With more than the first three functions, a [spawned kart](spawning-karts.md) takes part in a session of a player who is alone, with laps, a finish and penalties. The local server never knows of it: so it doesn't wait for the kart at the start, and doesn't judge it. All of it was tried in the runs of 23 December 2026 unless marked "read".

**In.** `0x1412e0`, then `0x1487d0`. In a race also write the number to the next free place of the grid in the record (`+0x24D0`, `int[50]`): the game orders karts without a lap by it. Then sort: `0x14c590(struct, session, group)` for testing and timed sessions, `0x14c800` for races. For plugins, `0x164b80(data, 0x1A0)` tells of a new driver (`RaceAddEntry`).

**Out.** For each session of the event that has begun and has the number: `0x14d100(struct, number, session, group)`. Then take the entry out of the list (576 bytes each from `+0x2878`, count at `+0x2874`) and the number out of the grid, sort again, and tell plugins with `0x164bb0(&number, 4)`. Do it before the kind of the event changes, because the sessions lie elsewhere then.

**Place.** Once per step of the server: `0x142c20(number, kind, f32[4][3] wheels, f32[3] direction, f32 speed, 0)`. Kind `0` is on the track, `1` in the pit (with zeros for the rest), `2` without a place. The gaps and flags come from it (read).

**Reports.** The client's own handlers of what a server reports. They update the results, write the chat line and tell the plugins. What is only for the player's own kart (`RunLap`, the trainer, the best lap of the profile) they do only for the player's number (read).

| Handler | Numbers, 4 bytes each |
| ------- | --------------------- |
| `0x85c80` a kart's first lap begins | race number, session, group, `float` session time |
| `0x86300` split | race number, session, group, laps done, split `0` or `1`, `float` time |
| `0x864d0` speed trap | race number, session, group, laps done, `float` m/s |
| `0x85db0` lap | race number, session, group, flags (`1` invalid), `float` session time at the end, `float` lap time, two `float` splits, `float` speed, laps done with this one |
| `0x86580` penalty | `2`, race number, session, group, two unused, how many it had, offence, laps done, `0` time or `1` last place, seconds or the count of last places. No check of the limit of 5 (read) |
| `0x86580` out | `1`, race number, session, group, state (`3` disqualified), reason |

Count the last places in the server's record (`+0x2818`), or two drivers may get the same place.

**Timing.** The lines lie only in the server's struct, `0x572410`: finish `+0x394`, splits `+0x3B8` and `+0x3DC`, speed trap `+0x400`, 36 bytes each, with the left end at `+0xC` and the right one at `+0x18`. Checkpoints: count `+0x20A0`, 40 bytes each from `+0x20A4`, penalty in seconds at `+0x24`. The game crosses them with the way of the middle of the front axle between two steps of 30 ms, seen from above. The time of a crossing is the time in the state plus the part of the step. In testing and timed sessions that is the time before the step (`0x1319f0`, `0x138370`; the second one read), in a race the time after it (`0x134830`), so a race's first lap is a step longer than one would think. It begins at the time in the state of the first step after the green light, a part of a step and not `0`.

Compared with the game's own times for the player's kart at normal speed: a lap in the test session `73.344` against `73.34416`, its splits within 1 ms; in the first lap of a race a split of `42.031` against `42.0332`. With the time at double speed, up to 8 ms. The speed at the trap is up to 0.1 m/s lower than the game's; why is unknown.

**The end of a race.**

- If the script's kart wins, the client marks the player as finished at the next crossing of the line, but the server lets him drive all laps. With `1` at `+0x2808` of the server's record it ends his race at the next crossing too, as after any other winner. Observed with a player who was a lap behind. If the kart then leaves the session, set `+0x2808` and the time since then, `+0x280C`, back to `0` on both sides, or the race ends without its winner.
- If the player is out, the server goes to `512` as well, but without a winner: `+0x2808` stays `0`. A timed session goes to its end 10 s after the player has finished his last lap, whoever else still drives (`0x138370`, read).
- If the player wins, the server has nobody left to wait for and goes to state `512` at once. The client then marks everybody as finished (`0x142040`) and takes no lap any more. Clear `+0x2C` of the kart's result right before the report of its last lap. Its session time goes on from the length of the race, `+0x281C`. Both were observed: gaps and order were right.

**What the game saves.** Nothing with these karts. All files of the user data folder were compared before and after: no replay driver was written. The best lap and the trainer are written when the player leaves a test session from the pit. With a kart at `74.393` and the player at `100.458`, `records.ini` and the `.trn` file in his profile had `100.4584`, and nothing of the kart. With a lap of the kart and none of the player, no record was written. `0x112550` asks for the best lap of the player's own number (read). One exception is taken care of: with [`[export] auto`](#csv) the game would write the session's CSV. `0x857d0` looks at the setting right after the callback `RaceSessionState`, so the hook clears it there and gives it back in the next frame. A race with such karts then wrote none, and the next one without them did.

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

Runtime check (2026-12-22, `release14`; the probe on the test track, driven by a script, four runs of the game). Expected beforehand: the values and files that the code predicts, as described above.

- **First run.** The feed into a file; three laps in the test session (the third not finished); each getter marked "yes" on both sides, compared with the callbacks `RunLap`, `RunSplit` and `RaceSpeed`; all writers; the ghost driver; the dedicated server's export. Then a race over two laps, started as in [sessions.md](sessions.md#trying-a-race-alone), with a 5 s penalty through `0x12fb40`, the automatic CSV file, the race writers, and the ghost driver again.
- **Second run.** The feed over UDP and the remote admin, with a program on the same PC: wrong password, second program, missing `ACK`, 60 s of silence, own messages, repeated command numbers, `!start final`, `QUIT`.

Observed:

- The first lap: `RunLap` gave 43,299 ms, the getters 43.2996 s with splits 13.8652 and 24.9254; the feed's `LAP` had `56722`, `43299`, `13865`, `24925`, `14.0`.
- 813 returned `0`, and `1` when called again; the server port was 54410 and the feed's 54420.
- The first `MSG` came four times, 2 s apart, until it was confirmed; `DATA` went on meanwhile.
- `0x48230` returned `1` for a folder that doesn't exist.

A second, independent check followed this file step by step in two more runs. What it found different is corrected above:

- **Third run.** In the test session: a feed reader written from the message table, reconnecting, stopping and restarting the feed, a wall hit, own HTML and XML files, seven writers, the remote admin. The first lap had `59577`, `43297`, `13863`, `24923`, `14.0` in the feed's `LAP`, and `RunLap` gave 43,297. Then a race with weather and grid editing on, up to the driver's disqualification through `0x131790` and the end of the server.
- **Fourth run.** Own messages of 1,300 and 1,450 bytes. The second size blocked the feed with 815 and hung the game with 816.
- **Fifth run (`essay`).** 35 made-up drivers were added to the server's own list with `0x1309a0`, after raising the number of pit stalls at `0x572888`: without a free stall it returns `3`. Then `CLASSIFICATION` was read without and with a lap for each, and `0x131090` called for one of each kind. Two such removals in a row crashed the game in `MSVCR90` when the drivers were made up only on the server: the client removes them too (`0x14d280`) and doesn't check that it knows them (read). With each driver also added to the client, by `0x1412e0` and `0x1487d0(session, group, race number)`, three removals ran without a crash, and plugins got `RaceRemoveEntry` for each (observed).

- **Sixth run (`essay`, 23 December 2026).** [Karts of scripts](#karts-of-scripts-in-a-session) in the test session, in qualifying and in ten races over one to three laps: entering, leaving, refusals of a taken number and of 1000, laps, both ends of a race, a missed checkpoint (5 s and an invalid lap; for a kart with five penalties, disqualification with reason `1`), time penalties and last places for the player and the karts, a dropped kart, a script that panicked, the end of the session, and closing the game in the middle of a race. The hook timed the player's kart as well, for the comparison above. Then a winner who left the session while the player was a lap behind (the race went on, and the next kart won), a race that went on after the player had retired (no lap and no penalty counted any more), and leaving the test session from the pit with laps of a kart, with and without one of the player.

Not covered: a second real kart, a remote server, warmup, challenges, groups, contacts between karts, `CHALLENGEDATA`, `DNS` and `RET`, and mode `1` of the grid editing in state `4096`.

## Unknowns

- Everything listed as not covered; it is read from the code only.
- Whether contacts between karts reach the feed, and why the wall hit left no hit record in world 2.
- Which action offline leads to `0x131090`, and so to `ENTRYREMOVE`: the client's own disconnect (`0x2fe460`) didn't cause it within a second (observed).
- How the ghost driver and the karts of scripts look in the tables of the game's own screens; only their data, the chat and the files were checked. A player alone in a test session doesn't get to the screens for races.
