# Scripting on a dedicated server

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of an IDA Pro export (Hex-Rays pseudocode), and [runs of a server with a hook inside](#runtime-check-2026-12-22-release14). Statements are observed in those runs unless marked "read", "derived" or "inferred".

How a hook on a [dedicated server](dedicated-server.md) reads players, laps and sessions, notices changes, and acts on them. How the hook gets there is in [A hook through a launcher](dedicated-server.md#a-hook-through-a-launcher).

## What a script can do

Everything here was done on the main thread, from the detour of the network tick `0x2fb2b0`.

| Goal | How | Watch out |
| ---- | --- | --------- |
| Know who is there | the [server's entries](#players) at `0x4104C0` | an entry stays after its player left |
| Read laps, standings, penalties, session | the server's [getters](#laps-and-standings) | not in session `0` of a race event |
| Notice changes | [events, messages, and one comparison per event 7](#noticing-changes) | the green light and going on track have no message |
| Greet a player | engine call 802 after game event 9 | [earlier messages are lost](#when-a-message-arrives) |
| Take commands | game event 16 | [texts with `!` or `@` don't come](#what-a-player-can-send) |
| Disqualify a driver | `0x131790(race number)` | [only in a race](#disqualifying) |
| Give a time penalty | `0x12fb40(0x572410, race number, offence, float seconds)` | only in a race; rounded up; the sixth [disqualifies](sessions.md#penalties) |
| Drop a driver to last | `0x12fe60(0x572410, race number, offence)` | only in a race, and only [before the first lap](sessions.md#penalties) does it change the order (read); counts as one of the five penalties |
| Refuse somebody before he loads | [a code from game event 8](network.md#refusing-somebody) | asked again after a restart of the event |
| Set the starting grid | [write it and send message 10](#the-starting-grid) | only before anybody is on the track |
| Ban a player | engine call 808 with `1`, and refuse his GUID in game event 8 | [the game's own ban](network.md#bans) misses who comes back from another port |
| Ask all players something | chat, and [commands](#hiding-a-line) as votes | the game's own [polls](network.md#polls) can't carry a question |
| Hear and stop the game's own polls | [the engine's record of the poll](network.md#polls), game event 15 | |
| See, make and unmake admins | [the client's record, engine call 810 and packet `0x0E`](network.md#orders-of-admins) | an admin can start the event again past all checks |
| See who is away | engine call 801 | the player's game reports it after 300 s without input |
| Read the server's name and places | engine calls 812 and 821 | |
| Start a session | `0x139000(session, 0, server time)` | [only in a race event](#starting-a-session) |
| Read the setup of a kart | the entry's copy at [`+0x1864`](#setups), after game event 18 | the player's game sends it, so it can be forged; the player's notes are in it too |
| Read a session that is over | the [getters](#laps-and-standings) with its session and group | [not every one is still there](#sessions-that-are-over) |
| Change the weather, make the track wet | [the four records, engine calls 369 and 337, and message 8](#weather-for-everybody) | a player's sky and air need a hook in his game, or the next session |
| Take rubber and marbles off the track | [engine calls 317 and 327](#the-ground) with world 2 | the wetness stays |
| Change track, weather, programme or rules | engine calls 775 and 772 | **crashes the game of everyone who is [on track](#starting-the-event-again) or [watches live](#who-watches-live), and with [some tracks](#a-track-without-linetga) of everyone connected**; an unknown track crashes the server |

## Players

`0x4104C0`, 100 entries of 13,872 bytes. Pose fields are those of [the 512 struct](vehicle.md#the-512-struct), which starts at `+0x210`.

| Offset | Content |
| ------ | ------- |
| `+0x0` | in use, from game event 8 on |
| `+0x4` | `0` connected, `1` left, `2` dropped for wrong data |
| `+0xC` | spectator |
| `+0x10`, `+0x50`, `+0x70` | name, kart, bodywork (the last one read) |
| `+0x1BC` | client id, as in the events and for engine calls 802 and 808. The first client had `11` |
| `+0x1C0` | GUID, 9 bytes. `0xe4b60(out text, GUID)` makes the text that the live feed and the log show: the bytes in hex, from the highest one that isn't `0` down to the first (read) |
| `+0x204` | entity id, the argument of game event 18; `0` for a spectator |
| `+0x208` | race number; `0` for a spectator |
| `+0x224` | the pose is valid |
| `+0x234`, `+0x244`, `+0x254` | position x, y, z |
| `+0x280` | speed in m/s |
| `+0x210`, 5,716 bytes | the whole 512 struct, see [the state of a kart](#the-state-of-a-kart) |
| `+0x1864` | the kart's [setup](#setups), 708 bytes |
| `+0x3114` | on track. Written in each event 7 for connected drivers only, so **for a spectator it is what the last driver with this entry left** (read) |

- **Test `+0x0`, `+0x4` and `+0x224` together.** After a driver had left a testing day, his entry was still in use, with "on track" at `1`; only the pose was no longer valid. After going off track, the last pose stays in place with "valid" at `0`.
- When the driver has no lap, the race number is set to `0` in game event 10. So read what you need before the game's own handler.
- **The pose is fresh**: at 14 m/s, positions read in the tick lay on the line between the live feed's `TRACKPOSITION` before and after. Read within 60 ms of a feed message, x was 76.12 against 75.70 m, the way of one 30 ms tick.
- The client's record is in `0x9A26A0` (4,568 bytes each, count at `0x9A22A0`): `+0x0` client id, `+0x30` state: `1` being dropped, `2` connected, `3` loading, `4` in the session. `0` is a free place between others. After a kick it stays in state `1` for 2 s. `+0xB28` and `+0xB2C` tell [what the player looks at](#who-watches-live).

**The entries of the timing** are a second list, at `0x572410 + 0x2878` (576 bytes each, count at `0x574C84`): `+0x0` name, `+0x28` kart, `+0xA8` GUID, `+0xC4` race number, `+0xC8` left, `+0xD0` in the pit. It holds drivers only, no spectators, and keeps those who left with a lap. The race number links both lists.

### The state of a kart

Event 7 (`0xad9b0`) fills the struct at `+0x210` with `0x27910`, the function that also does it for [remote karts in a client](vehicle.md#remote-karts): from the packet that the player's game sent, and from the kart's body in world 2. If the server has no packet or no body, it only sets `+0x224` to `0` (read).

Compared with the guest's own struct while he drove, with `c_kf1` and `b_kz1` (observed):

| Fields | On the server |
| ------ | ------------- |
| pose, velocity, speed, angular velocity | the same. The kart is about 10 ms of its way apart: 11 cm at 11 m/s |
| steering, throttle, brake, front brake, clutch, gear, stalled | the same, in steps of 0.01. Right after a change some go beyond the player's value for a moment, such as 0.72 for a front brake of 0.6 |
| engine speed | the same, a median of 13 to 25 revolutions per minute apart |
| wheel: ground contact, contact point, normal, surface, wetness | the same. They come from the server's body, not from the packet |
| wheel: slip | the same in steps of 0.1, but cut at ±10, where the player had up to 58 |
| wheel: angular speed | the same, for the rear wheels too, in steps of 1 |
| wheel: matrix | the same place and axis; engine call 526 makes it |
| wheel: radius | without load: 0.134 m in front and 0.14 m in the rear, where the player had 0.11 to 0.142 |
| acceleration, fuel, temperatures, engine damage, distance, time, wheel load, wear | `0` |

"Tucked" is in the packet as well (read), but was not observed: holding tuck with the probe never made the guest tuck, so it was `0` in his own struct too.

### Setups

A client sends the [setup record](setup.md#setup-record) with engine call 860 when the player leaves the garage with "Done" (`0xccba0`) and when a session begins (`0x84c20`). The server keeps it, raises event 18 with the entity id, and its handler (`0xb2950`) copies the 708 bytes to `+0x1864` of the entry (read).

All 51 numbers were the same as the guest's own at `0x66C8A0`: after joining, and after a change of the sixth one there and back (observed). The game doesn't compare a new setup with the one before (read); the server hook does, and tells scripts only of another one.

**The record holds the player's notes** behind the 51 numbers. They are his own: don't pass them on. What the numbers mean depends on the kart's file, which the server doesn't read, so it can't tell more than the indexes.

### The track

World 2 answers engine calls 312 to 315 and 346 and `0x1e54f0` on a dedicated server just as world 1 does in the guest's game: 1,120 places on `krptest` gave the same text to the last digit, and 2,296 on `essay` too but for the wetness, which had not reached the guest when he was asked. No event, `NaN`, infinite and far places gave no answer and no crash (observed).

- **The world points of a checkpoint have height `0`**, also on `essay`, where the track lies 2 to 10 m higher. Those of stalls have the ground's height (observed).
- Checkpoints, their penalties, stalls and grid agree with the `.rdf` of both tracks: distance, sides and angle (observed).
- A pit stall is 6 m long and a grid stall 2 m, and the distance along the track in the `.rdf` is the front end. A guest's kart stood with its front axle 0.1 m behind that (observed on `krptest`).

## Laps and standings

The server's versions of the [getters](result-exports.md#getters) work, called from the tick and also from inside a [session message](#noticing-changes): `0x13c4a0` session, `0x13c680` time, `0x13b7f0` laps, `0x13c020` last lap, `0x13c140` best lap, `0x13b500` and `0x13cfb0` standings, `0x13e730` race time, `0x13e960` finished, `0x13cd10` gap. These have no row there:

| Address | Arguments | Gives |
| ------- | --------- | ----- |
| `0x13b8a0` | race number, session, group, out, out | [state and reason](sessions.md#penalties): `3`, `6` is disqualified by the director |
| `0x1301d0` | race number, session, group, out | number of penalties |
| `0x130320` | race number, session, group, index, out ×4 | one penalty: offence, lap, type, value in s |

They agree with the live feed, which cuts to whole milliseconds:

| Value | Getter or message | Live feed |
| ----- | ----------------- | --------- |
| lap in practice: lap, two splits | 43.30468, 13.864971, 24.925762 | `LAP` 43304, 13864, 24925 |
| lap in a race: from the green, from the line, two splits, trap speed | 47.313942, 47.305943, 17.874147, 28.933393, 12.705671 | `LAP` 47313, 47305, 17874, 28933, 12.7 |
| penalty of 4.2 s | 5 | `PENALTY` `TIME` 5 `JUMPSTART` |
| race time | 52.313942: the lap and the 5 s | |
| order and gap with three drivers, two of them simulated | 110, 111, 2; 1.125 s | `CLASSIFICATION`: the same |
| name, kart, GUID, race number | | `ENTRY`: the same |

- **In session `0` of a race event, don't ask for karts**: that session has no data, and [some getters crash](result-exports.md#getters) (read).
- The standings are sorted by the next event 7, not at once: right after a disqualification the old order was still there.
- Each new session starts with empty results. The earlier ones stay readable under their session number (read).

### Sessions that are over

The records of earlier sessions stay in the event struct, so all getters answer for them too (observed: the qualifying during the prefinal and the final, the prefinal during the final).

- **Starting a session clears its own record and those of all later ones** (`0x1338b0` → `0x133510`; observed: a second qualifying emptied the prefinal and the final). A restart of the event clears everything.
- **Test that the record is in use** (`+0x0`). `0x149300`, which finds it, doesn't check the group, and ignores it for the sessions `5` to `7`; `0x13b500` crashes without a record (read).
- Practice, qualifying and warmup have the groups `0` and `1`. With 10 drivers and `series_maxdrivers=6`, the qualifying had two groups of 5: the second one started by itself 5 s after the first had ended, and both were there in the prefinal (observed).
- "In the pit" comes from the driver's entry, so it always tells about now.

`0x13de80(session, group, place, out number, out had left)` gives the starting grid of a race. Those who had left before the start come last, with the last value at `1` (read). `0x130320(number, session, group, index, out offence, out lap, out type, out value)` gives a penalty: the type is `0` for seconds, and `1` for a drop to last.

## Noticing changes

Game events come through `0x3beb0`; session messages are the engine calls 790 (to all) and 791 (to one client), see [network.md](network.md#session-messages).

| Change | Best sign | Notes |
| ------ | --------- | ----- |
| Player connects | event 8, first argument client id | the entry is filled when the handler returns `0`; another value refuses him (read) |
| Player is there | **event 9**, client id | 5 to 8 s later on this PC. Also for spectators |
| Driver's setup is known | event 18, **entity id** | 0.2 s after event 9, and again at each new session. **Never for a spectator** |
| Player leaves | event 10, client id and reason | `0` left, `1` timeout, `4` kicked. The feed's `ENTRYREMOVE` and 790 9/8 come only for a driver without a lap |
| First crossing of the line | 790 9/2 | at a standing start with the green |
| Split | 790 9/3: race number, session, group, lap, split from 0, `float` time | the last-lap getter still gives the lap before |
| Trap speed | 790 9/4 | |
| Lap | 790 9/1 | the getters already have this lap |
| New session | 790 9/5: session, group, …, state | the only sign for "waiting" as well |
| Session state | 790 9/6: session, group, state | **not for the green**, `32` to `16` in a race: compare the state yourself |
| Disqualified, retired, DNS, penalty | 790 9/7, see [below](#state-or-penalty) | the getters have it already |
| On or off the track | none; compare `+0x3114` | not for spectators. In a race a driver goes off as he is disqualified |
| A spectator becomes a driver | event 13, client id | his button `ID_JOIN` (engine call 852) is there only while no race session (`4` to `7`) runs (read). He keeps his client id and gets a race number |

**One comparison after each event 7 (every 30 ms) saw every change** of session, state, entries, client states and "on track" in all runs. It needs no message at all, but gives no split times. The messages with laps, penalties and removals can all be sent from inside event 7, or from a function that the script called itself: queue them, and run scripts in the network tick.

### State or penalty

The integers of message 790 9/7 (read; numbers 1, 4, 5, 7, 8 and 10 also observed):

| Index | Content |
| ----- | ------- |
| 0 | `1` a state, `2` a penalty |
| 1, 2, 3 | race number, session, group |
| 4, 5 | the state and its reason, which only a disqualification has |
| 7, 8, 9, 10 | the penalty's offence, lap from 0, type, seconds |

**Joining, step by step** (one player, race event): event 8 → in the next tick, the practice starts by itself (9/5) → event 11 about 15 to 30 ms later, client state `3` → the player loads → event 9, client state `4` → event 18.

**A player who joins during the race sessions (`4` to `7`) becomes a spectator**: race number and entity id `0`, no entry in the timing, no event 18. He can chat, and gets messages.

**When the last player leaves**, the session goes to `0`, `WAITING`, in the next tick. A driver with laps stays in the timing as "left".

### When a message arrives

Sent with 802 at each step of a join, private and to all:

| Sent at | Client state | Arrives |
| ------- | ------------ | ------- |
| event 8, and up to event 11 | `2` | **never**, although 802 returns `0` |
| event 11, and while he loads | `3` | when loading has ended, all together |
| event 9 or later | `4` | at once |

So greet after event 9. The reason: both ways of sending skip clients with a state below `3` (`0x3029c0`, `0x303d80`; read). After an [event restart](#starting-the-event-again) the steps come again, with the same client id.

**A text must not be longer than 99 bytes.** `0x305a50` copies it without a check into a buffer at `0xE066C4`, and 100 bytes later come the chat log's switch (`0xE06728`) and file pointer (`0xE06730`). 99 bytes worked with 802. A player's text of 140 bytes, sent by the test directly, arrived as 112 bytes and **crashed the server**, which wrote a chat log. The game's own text field allows 99, so only a changed game can send this; the server has no protection of its own. A hook can drop the line before that, see [Hiding a line](#hiding-a-line).

### What a player can send

Read with engine call 803 in event 16:

| Typed | Arrives |
| ----- | ------- |
| `/hello there`, `.hello`, `?x`, `hello`, leading spaces, 99 characters | yes, unchanged |
| `!hello`, `!start bogus` | no: the player's game takes every `!` for itself |
| `@#99 text` with no such driver | no |

Bytes above 127 pass unchanged. In which encoding the game's own text field gives them was not checked. With flag `1`, 803 gives what one player writes to another; it copies from `0xE066C4` without a limit (read). The server's own messages raise event 16 too, with client `-1`.

### Hiding a line

A line comes as client message `0x1D`: the type, then whom it is for, then the text with a zero at its end. `1` is for everybody; `2` is for one, whose client id stands before the text. The game does nothing with any other value (read).

The handler for client messages (`0x30A200`) reads the text into 112 bytes without a limit, sends it on as `0x1E` to the others (`0x3029C0`) or to the one (`0x303D80`), and then raises event 16 (`0x305A50`). So **event 16 is too late to hide a line**, and a hook in front of `0x30A200` can drop it whole (read; observed as below). With chat switched off (`0xE066B4`), the handler drops lines itself, but not those of a client with privilege level 2 (read).

Runtime check (2026-12-23, `release14`): a server hook on a dedicated server with a chat log, and one guest on the same PC who wrote with engine call 822 or through `0x7DBF0`, the function for what a player types.

- A dropped line raised no event 16 and wasn't in the server's chat log. The guest had his own line in his history as always. That others don't get it follows from the code: with one licence there was nobody else.
- The same worked for a private line.
- Lines of 140 and 1,300 bytes, dropped that way, left the server unharmed, and the next line arrived.
- 40 lines in one frame arrived together.

### Lines of the operator

What is typed into the server's window, or comes as `MSG` from the [remote admin](result-exports.md#remote-admin), goes through `0x1A7D30(1, text)`: it writes the line into the window and the log, copies it to `0x66BE80` without a limit, and raises event 47. The handler (`0x3BA90`) gets it with engine call 6 `(out text)`, into 112 bytes on its stack, so a longer line can crash the server (read). A line that starts with `!` and isn't a command of the game does nothing (observed with `!mine 1 2`); any other line goes to everybody.

Event 47 had the text of each line of a remote admin at `0x66BE80` (observed for three lines). Typing into the window itself was not tried; it takes the same way (read).

## Disqualifying

Three ways, one function: `0x131790(race number)` → `0x12f920(0x572410, race number, 3, 6)`.

| Way | Result |
| --- | ------ |
| `0x131790` from the network tick | returns `0` when it worked. **The best way for a hook** |
| console line `!black #<number>`, through `0x1a7d30(1, text)` | the same for connected drivers, but gives no answer |
| server event 17, command `3`, sent by an admin's game with 839 | the same; needs a client with admin rights |

| Session | Result |
| ------- | ------ |
| practice, qualify | **nothing happens**; `0x131790` returns `1`. In the practice all three ways were tried |
| warmup | the same (read) |
| testing day | the same (tried with `0x131790` and `!black`) |
| final, state `256`, `32`, `16` or `512` | disqualified |
| the other race sessions, `4` to `6` | disqualified (read) |

What follows in a race:

- State `3`, reason `6`; 790 9/7 goes out; the feed says `DRIVERSTATUS` `DSQ` `DIRECTOR`; the player reads "Disqualified - Director" in the chat, and his plugins get `RaceCommunication`.
- **His kart is off the track at once** (0.2 s) and in the pit. Driving out again put him back in the same frame (`RunStart`, then `RunDeinit`).
- He stays connected, and the next session starts with a clean state for him.
- If nobody is left in the race, it goes to `512` (race over) in the next tick; before the green, the start lights run first.
- It also works after the finish: a driver who had finished became `DSQ` in the result.
- **It checks nothing**: a second call sends everything again, and a kart that was out for another reason gets reason `6`. So ask `0x13b8a0` first. There is no function to take it back (none found).

To send someone out of a practice, only a kick is left (engine call 808).

A penalty with `0x12fb40` was also refused with `1` on a testing day; it works only in races (read).

## Starting a session

`0x139000(session, 0, [0x562F80])`, with the numbers `1` practice, `2` qualify, `3` warmup, `6` prefinal, `7` final. `!start <name>` does the same.

- `0`: accepted. The running session ends in the same call (state `32`, or `1024` in a race; the latter read), the new one starts 5 s later. From session `0` it starts at once (read). There the return value is `0` even when the start was refused (read).
- `1`: refused. On a testing day always (tried), and for a session whose length is `0` (read).
- **`pause_session` is a trap.** For a session after it, `0x139000` returns `0` all the same, but `0x1338b0` refuses the session (read). The last session allowed is at `0x572410 + 0x320`, `0` for all; compare it first.
- The sessions `4` and `5` also need enough drivers (read).
- It worked from practice to qualify, practice to final and qualify to final.
- **Drivers on the track are back in the pit at once.** Their game goes to the pit screen as soon as the session is over; six times out of six, driving and standing, from practice to qualify and final, and from qualify to practice.
- In a race a kart that is not in its grid stall [is disqualified after 5 s](sessions.md#race-step-by-step), and so was a guest whose kart crept 15 cm out of its stall with the brake off.
- A second start within the 5 s replaces the first: qualify and then final gave the final.
- Without any driver, the new session ends and the server waits again, see [dedicated-server.md](dedicated-server.md#console-remote-admin-and-log).

### The starting grid

`0x132cf0` makes the grid once, as the race starts, and message 5 brings it to the clients. From then on nobody works it out again (read): both sides look into the record of the session, at [`+0x24D0`](sessions.md#session-record-11528-bytes). For the stall of a kart, the check that it stands there, the lanes of a rolling start and the order before the first lap that is all they have.

To change it, write the server's `int[50]` and send message 10 with engine call 790 (`9`, `10`, data, `608`): session, group, the 50 race numbers, and the two lists of shifts, 50 `int` each, which are `0` without an admin's edit. The client's handler `0x142e20` writes them into its own record in any state of the race; the flag `grid_edit` is only for the admin's screen and state `4096` (read).

- Observed with a guest and three [simulated drivers](#simulated-drivers), four times in state `256`: server and guest had the same number on every place, and both had the new order in the standings. `0x141080` gave the guest his new stall in his own game.
- He drove out onto his new place, the second instead of the fourth, stood there for 110 s without a penalty, and the race started.
- **Not once a kart is on the track**: in state `256` whoever is out of his stall for 5 s is out ([step 1](sessions.md#race-step-by-step)). A driver who leaves the pit in the same moment as the server sends the grid can still be hit by that.
- `0x13ea00` with mode `1` does the same work in state `4096`, but its order doesn't follow the list in all cases (read).
- What the plugins of a client got in `RaceSession` keeps the old grid: no callback comes for message 10 (observed: none in the guest's log).

**Not possible: another length for a session that runs.** The remaining time goes to the clients only with message 5, and the laps of a race come from the client's own copy of the event settings, which he gets as he loads (read). Changed on the server alone, both sides would disagree about the last lap.

## Starting the event again

Engine call 775 reads the [settings](network.md#event-settings) (536 bytes), 772 starts again with changed ones. `!restart` is the same without a change. It takes 0.2 to 0.35 s, in which the server does nothing else.

1. Event 14 (first argument `1`; it is `0` when the server ends), then event 5, both inside the call. The feed sends `END`, then the new `SESSION`, `WEATHER` and `EVENT`.
2. All entries are gone, session `0`. The clients keep their connection and **their client id**, with state `2`. No event 10 comes.
3. The players' games show the choice of the kart (client state `5`). There **each player has to press "Start"** (`ID_START`). The server can't do that for him.
4. Then events 8, 11, 9 and 18 come as for a new player, 6 to 7 s in all, and the first session starts by itself.

Tried with the guest in the pit, one after the other in one server: rain and 12 °C on the same track, another track (`krptest` to `essay`) with clouds, `!restart`, and a second restart while the guest was still loading. He came back each time.

- **The temperature at `+0x1A4` is a whole number**, not a `float`. A `float` there gave 1,094,713,344 °C, without an error.
- Weather, track and the other settings stay for later restarts, not only for one event.

**A driver who is on track loses his game.** It crashed three times out of three (`0xC0000005` at `0x2a2a2a`), on two tracks, with a change of the weather and with a change of the track. From the pit screen nothing happened, also for a guest who had driven before. It is a bug of the game: client event 39 (`0x84230`) first frees the session with the racing line's strip set (`0x962f0` → `0x196e0`, which keeps the old handle), then leaves the track's screen, which hides that freed set (`0x125380`, event 4 → `0x1b7c0` → engine call 202; read). `!restart` takes the same way (derived), and so does the next event after `restart_delay`. So:

- Tell the drivers first, and call 772 only when no connected entry has "on track" at `1` and nobody [watches live](#who-watches-live).
- In a race, disqualifying brings them off the track (derived from the above). In other sessions starting a session does: 772 was called 1.7 s after `0x139000` had ended the practice of a driving guest, and his game lived on.
- Ending the server while the guest was on track did not crash him.

**An unknown track crashes the server.** Event 5 looks the track up with `0x13aa0` and does not test the result, so it goes on with a random index (read). 772 with `nosuchtrack` caused an access violation, after event 14; a handler caught it, but the event was gone, and the process ended with `0xC0000005` right after. At the start of a server the same mistake [gives the first track](dedicated-server.md#what-stops-the-start-and-what-doesnt). So compare the name with the list first, without regard to case as the game does: count at `0x8F1554`, pointer at `0x950158`, 1,204 bytes each, `+0` id, `+816` layout, `+32` display name. A track with several layouts has one record for each.

A track that has a `.key` file which doesn't fit the server ends the server: event 5 returns `1`, and 772 then stops it (read). The check is `0x96950`: the file is `<id>.key` in the track's folder, and an empty or missing one is fine. The folder is `<root>tracks\<group><id>\`, with root and group from the [track's record](track-files.md#track-list). The file can also be inside a `.pkz`, so don't look for it on the disk: engine call 44 `(out handle, path)` finds both and returns `0`; close the handle with 48.

### Who watches live

**A player who watches live in the pit loses his game too**, driver or spectator (`0xC0000005` at `0x148332`). The cause is the same event 39: it first clears the client's event (`0x5BC1A0`), then leaves the replay screen, which asks for a driver of that event and doesn't test for null (`0xfe110` → `0x1482f0` → `0x149300`; read). No message from the server takes a player off that screen, only a kick, which is safe while he watches (observed for a driver and a spectator).

No field tells the server that somebody watches, but his camera does. Each client sends 837 in every tick, with the entity he looks at and the camera, and the server keeps them in his record: `+0xB28` entity id, `+0xB2C` position (3 `float`), `+0xB38` direction. Only the pit screen (`0xb8300`), the track's screens and the live replay (`0xf7390`) write them (read).

- **On the pit screen the camera stands 4.50 m ahead and 1.20 m to the left of the middle of the driver's own stall**, 1.40 m up, on every track tried, also in the settings and the garage, and after coming back from the track. While he watched it was about 100 m away.
- The stalls are at `0x572410 + 0x47C`, 72 bytes each, count at `+0x478`: four corners from `+0xC`, direction at `+0x3C`. `+0xCC` of the timing's entry is the driver's stall.
- **A spectator can't be told apart**: his pit screen and the replay gave the same camera while nobody drove. So the hook takes every spectator for a watcher.
- The camera is `(0, 0, 0)` until the first report, right after event 9.
- The report is a moment old, so a player who opens the replay just before the restart can still crash.

### A track without `line.tga`

**A change from a track with `line.tga` to one without crashes the game of everybody who is connected**, once he comes back to the pit of the new track (`0xC0000005` at `0x2a253c`). `0x16d30` frees the strip set of the start lines but keeps its handle at `0x8F1684`; `0x16700` makes the new one only if the picture is there, so the game draws the freed one (read). Seen from `essay` to `ring_kartbahn` and to the test track. The other way is harmless. Of the game's own tracks only `ring_kartbahn` lacks the file.

**Leaving the server doesn't help**, as the old handle stays in the player's game until it is closed. A guest who was kicked on `essay` joined the same server again on `ring_kartbahn` and crashed at the same place. A fresh game joined `ring_kartbahn` without a crash, and the first game joined `essay` again without one (observed). So the hook refuses the change also with nobody connected. It can't help a player who comes from a track with the file on another server; that he crashes too follows from the above.

## Weather for everybody

A change without a new start of the event, on the server's main thread:

1. Write the [weather record](effects-and-weather.md#the-weather-record) into all four places of the block `0x562F90` (practice, qualifying, warmup, races). The game makes them at event 5 only and reads the one of the session at each session start (`0x9b2f0`), so this holds for the next sessions too (observed), also after the first session began again for an empty server (observed). A new start of the event makes them anew (observed).
2. Engine call 369 with world 2 and the record, and `0x13d900` for the session's record, as at a session start.
3. Engine call 337 with world 2 for the [wetness](effects-and-weather.md#whole-track-wetness), if it should change. The players' world 1 has it by itself, with and without the dynamic surface (observed).
4. Engine call 790 with kind `8` and the 100 bytes of the block. The players' games only copy it to `0x410120`. Who joins later gets it in event 11 anyway (read; a guest who joined then had it all, observed).

What a player has of it:

| | At once | From the next session on |
| - | ------- | ------------------------ |
| Wetness | yes | yes |
| Record of the session in `0x410120` | yes | yes |
| World 1 (temperatures, density, wind), sky, flags, session record | only if a hook makes the [complete switch](live-conditions.md#the-complete-weather-switch) in his game | yes |

All observed with a guest without a hook, and with one. The wetness goes on by itself on the server, and each change overwrites what a script in a player's game has set in world 1. So a script that wants its own wetness there has to set it again after every one (observed).

### The ground

`!track reset`, by an admin or a poll, is game event 17 with command `4`. It makes the engine calls 317, 327 and 349 with world 2 (`0xb27d0`, read): rubber, marbles and [deformation](effects-and-weather.md#wetness-rubber-marbles-and-deformation) go back to the loaded track. Rubber and marbles did on the server and on a guest (observed); the wetness stayed.

A guest got changes of rubber and marbles only while he was on the track. In the pit his grids kept `0` for 20 s; 6 s after a change on the track he had it (observed).

## Simulated drivers

For tests of standings with one license:

- `0x1309a0(out number, name, kart, short name, categories, GUID (9 bytes), extra, wanted number)` adds a driver to the timing. Not in a race session, and only while a pit stall is free.
- `0x12f220(0x572410, race number, session, group, float lap, float, 0)` adds a lap. No message is sent, so clients don't see it.
- **Add them before a real player joins**: he gets the list of drivers when he loads.
- A simulated driver keeps the first session running without any player. In a race he holds the grid for the full 120 s and then counts as DNS.

## Runtime check (2026-12-22, `release14`)

Method: thirteen starts of an own server through a launcher, with a neutral name, a random password, two places and own ports. One guest with the probe ran on the same PC, where he joined with the password and drove on the test track. One DLL kept all packets on the PC, as in [the check before](dedicated-server.md#runtime-check-a-hook-inside-2026-12-22-release14); the other was the hook, which logged game events, messages and the getters, compared the state after each event 7, and ran commands in the network tick. The live feed was recorded next to it. In all runs but one the hook dropped engine call 811.

| Part | Checked |
| ---- | ------- |
| joining | events, greetings at each step, chat texts, practice laps against the feed, leaving |
| race | sessions by `0x139000`, two simulated drivers, penalties, all three ways to disqualify, before the start, while driving and after the finish, kick, a race to its end |
| restart | 772 and `!restart` with weather and track, guest in the pit, on track and loading, unknown track |
| testing day | refusals of `0x131790`, `!black`, `0x139000` and `0x12fb40`, laps, without dropping 811 |
| spectator | joining while the final waits for the start |

Without the drop, the server had sent 44 packets to the stand-in for the master server after 98 s, the first one 8 s after the start. Joining, laps and leaving looked the same to the hook.

Not covered: two real players (one license allows one guest), so all statements on order and gaps rest on simulated drivers; prefinal, heats and warmup; challenge events; polls; a hook that acts inside an event handler instead of the tick.

### The finished hook (2026-12-22)

`krp_server_hook.dll` with test scripts and the examples, in eight more starts under the same conditions; in one of them the guest had the hook for players too.

- Events and answers agreed with the live feed for name, GUID, race number, splits, laps, penalties and order. Gaps differed by 1 ms, as the feed cuts. The hook for players gave the same laps and order.
- After the last player leaves, the server tells of session `0` in the next tick.
- Letters like ä sent with 802 in Windows-1252 arrive as the same bytes.
- Restarts worked from the tick and right after a chat message, on a testing day too, and always with the same client id.
- A disqualified driver keeps his place in the order in which `0x13b500` gives it, here the first of three, two of them simulated and not started.

### Watching, and pairs of tracks (2026-12-22)

More starts under the same conditions, while the hook's restart was reviewed and corrected. The review brought the two crashes above. Then the camera of a guest was read on `krptest`, `essay`, `genk`, `lonato`, `zuera`, `wackersdorf`, `valvibrata` and `hoddesdon`, with stalls 0 and 3, and the corrected hook was run with one guest:

- It refused to restart while he drove, watched live, or was a spectator, and to go from `essay` to the test track or `ring_kartbahn`, also while he chose his kart after a restart. His game lived on each time. Back in the pit the restart worked, and so did it 2 s after a start of a session.
- With nobody connected, `essay` to `ring_kartbahn` worked for the server. A later check found that a player who had been on `essay` then crashes when he joins again, so the hook now refuses this too. With that change the example kicked a guest who watched on `essay`, left out `ring_kartbahn` and went to `genk`, where the same game joined again without a crash.
- With `pause_session=qualify` it refused the final, and the session went on.
- A track in a `.pkz` with a `.key` was refused; the same one without it started.
- The example `server_track_rotation` went through four finals: it waited for a driver who had finished to come to the pit, left out `ring_kartbahn`, found its way in a list that has `essay` twice, and after 40 s kicked a player who watched, then changed the track. His game lived on.

Not covered: karts other than the guest's in the pit view, stalls that a mod places in another way, and several guests.

### Race control (2026-12-23, `release14`)

Six starts of a dedicated server with `--private`, the hook, a script with test commands and the example `server_marshal`; one guest with the probe and two [simulated drivers](#simulated-drivers), all on one PC.

- **Drop to last**, before the start of a final: whoever was dropped last stood last, with each of the three. The message has type `1` and time `0`.
- **Time penalties**: 20 s from four penalties and one drop, refused by the hook as the driver had five; the driver was still in the race. Two laps of 40 and 41 s: with 20 s for the slower one he was second, and with 40 s for the faster one the order turned.
- **While driving and after the end**: the guest got a penalty on the track before the start. When the final had been ended by the start of a practice and was `COMPLETED`, a penalty of 10 s still turned the order of the two with a lap.
- The guest's game got `RaceCommunication` as he and the others were penalized.
- **On and off the track**: one event each for driving out, for the way back, for the start of a final while he drove, and for leaving from the track, there before the event that he left.
- **From spectator to driver**: he joined during the final, and became a driver in the next practice, with number 2 instead of 0. Driving out then gave one event.
- **Away**: `0` while his game had run for less than 300 s without input, `1` after 310 s.
- **Bans** as in [network.md](network.md#bans). With the GUIDs kept in a file, the example also banned him after a new start of the server, 2 ms after he had joined.
- **Name, places, password** as in `server.ini`, also with ä in the name and with a password.
- **Ending the server** from a script: every script was unloaded, then the server closed and the launcher ended.

Not covered: a second real driver, penalties after a race that was driven to its end, and the race sessions `4` to `6`.

### Track and state of a kart (2026-12-23, `release14`)

Four starts of a dedicated server with `--private` and one guest, whose hook wrote down his own kart in every frame while a server script did the same with the server's; both on one PC, so with one clock. On `krptest` dry with `c_kf1` and `b_kz1`, and on `essay` in rain with both. The numbers are in [the state of a kart](#the-state-of-a-kart).

- One server script asked for everything in every frame, also while the event started again on another track. The answers changed to the new track in the call that started it, and the kart had none until the guest drove again.
- Without a kart on the track, and for the numbers 0, -1, 1 and 999, there was no state.
- The example `server_track_limits` told of the guest as he drove onto the grass.

Not covered: two real drivers, karts that are damaged, and a driver who tucks.

### Programme and results (2026-12-23, `release14`)

Ten starts of a dedicated server with `--private`, a script with test commands, and one guest, with simulated drivers and laps of `0x12f220`. The settings are in [network.md](network.md#runtime-check-event-settings-2026-12-23-release14).

- **Restarts** with another name, programme or rules on the same track: five with the guest in the pit or in the choice of the kart, whose game went on each time, and six with nobody there. One more changed the track and the programme together. With him on the track the server hook refused one that changed only the name and a rule, and the session went on.
- **Refused**, with the event going on: lengths and laps outside the range, an unknown start, a name of 100 bytes, no session at all, a practice or prefinal in a quick race, lengths on a testing day, a prefinal alone when the race is a share of the distance.
- **Results** of earlier sessions as [above](#sessions-that-are-over). Sessions that the event doesn't have, and groups `1`, `2` and `7` where there is none, gave nothing.
- **Starting grid**: in the order of the qualifying, 10 drivers with two groups too.
- **Penalties**: 5 s, 3 s, 4 s and a drop to last came back in this order, with lap 1.
- **The example `server_sprint_cup`** set its programme as it loaded, before a player was there. It gave 10 points for the final and one for the qualifying, and started a qualifying for an admin's `/sprint`.

The guest's game closed three times by the check's own doing: calls of `0xccba0` and of 823 with wrong arguments, and probably the pause menu's callback just as the game was going to the pit itself.

- **A change in the garage**: with one value of its working copy changed, "Done" brought `SetupChanged` within 2 s, and the value was in the setup.
- **Watching live**: with the guest in the live replay, a plan that changed only the name and the rules was refused.
- **Limited tyre sets**: as the guest opened the garage, his game sent engine call 268 for the button `ID_TYRESETRESET`, which exchanges a worn set for a new one. Without the rule it didn't.
- **Tucking**: the probe sent `1` with engine call 508, but the guest never tucked, as `+0x24AE8` of his kart was `1` ([a known obstacle](engine-calls.md#tucking)). So "tucked" was `0` on both sides here too.

Not covered: a second real driver.

### Starting grid and refusing (2026-12-23, `release14`)

Five starts of a dedicated server with `--private` on `krptest`, one guest, and three simulated drivers with a lap in the qualifying.

- **Grid**: as [above](#the-starting-grid). The hook refused a change in the qualifying, with an unknown and with a double number, with the guest on the track, and in the race. Each time server and guest kept the grid that they had. The example `server_sprint_cup` turned the first four round by itself.
- **Refusing**: by name, by GUID and by address, with five codes; the texts are in [network.md](network.md#refusing-somebody). After an event restart the guest was refused as he pressed "Start". Without the rule he got in.
- **A crash in the question**: the script was switched off, and the guest got in.
- **Bans**: the example `server_marshal` refused a GUID from its file after a new start of the server, and the hook refused a banned guest who came from another port.

Not covered: a second real driver, a grid for a rolling start, two groups, a player with IPv6, and a refusal while the game itself would refuse too.

### Weather for everybody (2026-12-23, `release14`)

Six runs of a dedicated server with `--private`: three with the new hook in the guest's game, one that forbids scripts of players, one with a guest without a hook, and one with the hook of the version before. Three of them were without the dynamic surface. One guest on the same PC, in the pit and driving. Read in the guest's game: wetness `0x95AEBC`, world 1 from `0x95D438`, sky `0x8F15B4`, and the block `0x410120`.

| Check | Result |
| ----- | ------ |
| Wetness 0.6 on the server | `0.6` in the guest's world 1 within 3 s |
| Rain, 12 °C, 5 m/s, with a hook in the guest's game | conditions `2`, 12 °C and density 1.2214 in world 1, sky `2`, all within 2 s |
| 30 changes one after the other while he drove | he drove on |
| The practice ended and the final started | both had the held weather |
| The guest left and came back | had the held weather when he was in the pit |
| Release, and a crash of the script | the weather of the settings, on both sides; the wetness too |
| `772` while the weather was held | the server had the weather of the settings again |
| A script in the guest's game holds a sky, a wetness and later a density | it kept them through changes on the server and 11 s of the server's drying, and at release had the server's newest weather. The density stayed until its own release |
| The server changes to exactly the wetness that the guest's script holds, 1 or 0 | after the release he had the server's |
| Another server script changes weather or wetness meanwhile | refused |
| The server forbids scripts of players | the same as with a hook |
| Guest without a hook, or with an older one | wetness and block at once, world 1 and sky as before; without a hook all after the next session start |
| 337 without the dynamic surface | works; 317, 327 and 349 do nothing and don't fail |

Not covered: a second real driver, ruts in soft ground, rain on a track with occluders.

### Acting on a player's game (2026-12-23, `release14`)

Five runs of a dedicated server with `--private`, one of them with `--no-player-scripts`, and one guest on the same PC: with the new hook, without a hook, and with the hook of the version before. What the guest had was read in his game: the engine's torque curve, the ballast, engine call 208 for the names, OpenAL's sources for the tones, and pictures.

| Check | Result |
| ----- | ------ |
| Held for all before anybody was there, scripts of players forbidden | the guest had it when he was in the pit: the text, half the torque, 20 kg, no names |
| Release, and a crash of the script | the old torque, ballast and names |
| Tones of 880 and 220 Hz | two looped sources with pitch `2.0` and `0.5`, gone after their time |
| The guest's own script holds the power, or shows the names | it kept them through a change on the server, and after its release the guest had the server's newest |
| The guest leaves, the server ends normally, the event starts again | all over within a second. After the restart he had what was held for all when he was back in the pit |
| **The server is killed** | the guest's game stays in state `7` and [notices nothing](network.md#client-states), so all of it stayed too, for 116 s until he left. Then it was over |
| 29 wrong packets and 3,000 of random bytes | changed nothing. The one valid value among the 29 was taken |
| 6,000 changes of the ballast, 500 tones and 5,000 texts in one frame | the last ballast, 16 texts, and the game ran on |
| Power and grip times 20, lift ±100, walls off, 500 kg, final drive 50, stiffness 5, engine off, frozen, 2 s each at full throttle | no crash. 399 kg in the hostile packets, and one of these values, tore bumpers off, which stay off after the release |
| Guest without a hook, or with the older one | an error for the script, and nothing in his game |

The test profile had the master volume at 0, so nobody has heard the tones. Not covered: a second real driver, and so ghost mode between two karts; the dash hidden on the HUD, as the view was the cockpit.

## Unknowns

- In which encoding the game's own text field gives letters like ä.
- What happens to several players who come back from a restart at different times. For one, the first session starts when he is there.
- Whether the crash on a restart also hits a driver who has the pause menu open.
