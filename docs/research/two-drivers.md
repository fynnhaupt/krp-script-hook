# Two and three drivers in one session

- Game version: `release14` (string returned by `0x3be60`). Addresses are RVAs.
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: a [runtime check](#runtime-check-2026-12-22-release14) with two games and two drivers on the track, and [a second one](#second-runtime-check-three-drivers-2026-12-22-release14) with three. Statements were observed there unless marked "read" (in the code), "derived" (from several places in the code) or "inferred" (a guess).

What a script sees of another player's kart, and what the other player sees of a script's changes. How client and server work is in [network.md](network.md), who decides what in [two-clients.md](two-clients.md#who-decides-what).

## What a script author can do with it

| Goal | How |
| ---- | --- |
| Find the other karts | Go through the [kart slots](network.md#karts-of-other-players): in use, and `0x858C` is `1`. The [player list](#player-list-and-slots) gives name and client id |
| Read where another kart is | Its slot, or `RaceTrackPosition`, which has all karts in both games. No visible [delay](#how-exact-the-shown-pose-is) on one PC |
| Read another kart's driving | Speed, inputs, engine speed, gear and wheels from its slot. `RaceVehicleData` comes for the own kart only, and [some fields stay `0`](#fields-of-a-remote-kart) |
| Notice that a driver left | Watch `0x8590` in the slot. It also tells of a driver who was [dropped](#when-a-driver-is-dropped). **`RaceRemoveEntry` does not come at once for a driver who has done a lap**, only when a new session starts, if at all ([leaving](#when-the-other-driver-leaves)) |
| Notice a kart-to-kart contact | [Hit records](#contact-between-two-karts) of world 1, in every game, also [between two others](#contact-between-two-others) |
| Chat | Engine call 822, public or private, reaches the [other client](#chat) |
| Change what others see | See the [table](#what-the-other-player-sees) |

## Player list and slots

- **Player list** (`0x672CA0`): one entry in each game, for the other driver. The player himself is not in it. It held in use, client id, name, loaded `1`, spectator `0`, kart slot `2`, ratings `0` and the name colour.
- **Slot numbers are each game's own.** The own kart was slot 1 and the other one slot 2, in both games. Use the client id, the entity id or the race number to name a kart to another client.

| Slot offset | Own kart | Other kart |
| ----------- | -------- | ---------- |
| `0x0004` vehicle | a handle | `0` |
| `0x0194` | `1` | `1` |
| `0x858C` remote | `0` | `1` |
| `0x8590` connected | not compared | `1` |
| `0x8594` entity id | own id | the other's id |
| `0x8598` body in world 1 | `0` | a handle |
| `0x9EBC` description for drawing | not compared | a handle |

- The ids of kart, bodywork and paint of the other driver are filled in.
- The guest's wished race number was taken, so the server gave him a random one.
- **With three drivers** each game had two entries in the list, and slots 1 to 3: its own kart first, then the others in the order of their client ids. The same driver was slot 2 in one game and slot 3 in another.
- **A driver who comes back** always gets a new client id. His entity id was the same as before. The rest depends on whether [his entry was kept](#when-the-other-driver-leaves):

| He left | Race number and laps | Slot in the other games |
| ------- | -------------------- | ----------------------- |
| with a lap | his old number, and his laps are back | his old slot, with its models |
| without a lap | a new random number, as his wished one was taken | a new slot; the old one stays in use at first, with `0x8590` `0`, and was free some minutes later |

- **A kart in a new slot is invisible at first.** If the driver joins while the player is on the track, his kart is there and has its label, but no models, until the player has been in the pit once ([joining](two-clients.md#joining-and-leaving), seen here with real drivers).
- Engine calls 843 (login data) and 856 (ping, away flag) work with the other's client id. For the player himself 856 takes `-1`; with the own client id it returned `1`.

## Fields of a remote kart

The [fields that are sent](network.md#what-is-sent-about-a-kart) followed the sender's own 512 struct, rounded as listed there: orientation, position, velocity, steering, throttle, engine speed, chassis flex, wheel contact, relative wheel load, wheel rotation and parts. The slip fields `0x168` and `0x16C` were `0`, because the karts hardly slid.

`0` for a remote kart, at these offsets of the 512 struct:

- `0x0`–`0x10`, `0x80`–`0x88` and `0xC0`–`0xD4`
- the wheel loads in newtons
- `0x1368`, `0x1394`, `0x139C`, `0x13A4`–`0x13C8`, `0x1424`–`0x1454`, `0x145C`–`0x1490`, and from `0x14C0` on

## How exact the shown pose is

Both games ran on one PC, so their poses could be compared with one clock.

| Sender and movement | Best fit | Distance at the same instant |
| ------------------- | -------- | ---------------------------- |
| Host drives and brakes, seen by the guest | 5 ms ahead | median 4 cm, at most 34 cm |
| Guest weaves, up to about 12 m/s, seen by the host | 0 ms | median 3 cm, at most 16 cm |

- **The game shows a remote kart where it should be now**, not where it was. It extrapolates past the newest sample. The error grows when the kart brakes: up to 26 cm.
- The network times of the two games differed by 3 to 4 ms.
- The other kart is shown 6 mm too low.
- **The pose doesn't change in every frame.** The network time moves about 33 times per second, and at 128 to 147 frames per second 6 to 7 % of the frames showed no movement.
- This was measured without a real network in between. Over a simulated slow network the extrapolation stayed nearly as good, but the two clocks can be a tick apart: [what to expect](connection-quality.md#what-a-script-author-can-expect).

## What the pictures show

- Both games draw the other kart with driver, race number and a label "place | name" above it. This is on the `mtrackm` screen; the `mtrack` screen of a test session draws only the own kart.
- A kart in the pit stands at its stall, without driver and label.
- A yellow flag shows when a kart ahead stands or drives the wrong way, a white one on the way to the line before the last lap ([flags](sessions.md#flags-and-lights)).

## Plugin callbacks

| Callback | With two drivers |
| -------- | ---------------- |
| `RaceAddEntry` | Once in every game already there when a driver joins. The one who joins gets one for each driver, himself included, and one more |
| `RaceCommunication` | In the guest while he joins, once per driver there, himself included |
| `RaceTrackPosition` | All karts in every game, the own one first (slot order) |
| `RaceVehicleData` | Only the own kart |
| `RaceClassification` | All entries, in the same order in every game; `+0x24` is `1` for a kart in the pit |
| `RaceSpeed`, `RaceSplit`, `RaceLap`, `RaceSessionState` | For all karts, at the same moment (within 0.1 s) in every game |
| `RunSplit`, `RunLap` | For the own kart |

**Gaps in a race** (`RaceClassification` `+0x18`) are set only at the line. In a race over two laps the leader finished lap 1 after 52.121 s and the other kart after 56.491 s. The gap of the second stayed `0` until he crossed the line, was then 4,369 ms, and went back to `0` when the leader finished the next lap.

With three drivers it was the same, in all three games. The gaps are to the leader, not to the kart in front:

| Moment | Gaps of places 1, 2, 3 in ms |
| ------ | ---------------------------- |
| All have finished lap 1 | `0`, `127`, `10476` |
| The leader finishes lap 2 | `0`, `0`, `0` |
| 0.2 s later the second does | `0`, `198`, `0` |
| 3.3 s after that the third does | `0`, `198`, `3513` |

`RunSplit` gave the difference to the own best lap at that split. In a test session the gap is the difference of the best laps; a driver without a valid lap had the leader's best lap as a negative number there (`-47460`). A script that wants a live gap has to work it out itself.

## When the other driver leaves

The guest left a race with `0x2fe460` after he had done two laps. In the host:

- **No callback came** when he left, neither `RaceRemoveEntry` nor another one. The driver stays in `RaceClassification`, marked as in the pit.
- His entry in the player list was cleared.
- His slot stayed in use, with its models. `0x8590`, `0x8594` and `0x8598` became `0`. It was still so 7 s later, and after the host had gone to the pit.
- The game frees the slot and the models only when the kart is no longer in the replay buffer (read, `0x93290`, `0x154c70`, `0x154d50`).

**When `RaceRemoveEntry` comes.** The server removes the entry of a driver who is gone only if no lap of his is stored, neither in the test session nor in any session of the race event, and he is not part of a resumed event (`0x130e00`, `0x130d70`; read). It checks this twice:

- **When he leaves or is dropped** (`0x131090`). Without a lap his entry goes at once. With a lap his results are kept, and nothing is reported.
- **When a session starts or is restarted** (`0x130fb0`, called by `0x132cf0` and `0x1330e0`). The laps of that session are cleared first, so a driver who left with laps can go then.

Observed:

| Case | Result |
| ---- | ------ |
| One game alone, its driver leaves without a lap | the server's entry count (`0x574C84`) went from `1` to `0`, and the live feed sent `ENTRYREMOVE` |
| The same after one lap | the count stayed `1`, no `ENTRYREMOVE` |
| Then the test session started anew with `0x1330e0` | the count went to `0`, and `ENTRYREMOVE` came |
| Two drivers: the guest left the race above, tried to join again and was refused; the race then started anew | `RaceRemoveEntry` with his race number came in the host, right after `RaceSession` |

**In the other players' games** the same rule shows (observed with three drivers): when a guest left without a lap, `RaceRemoveEntry` with his race number came at once in the host and in the third game. When he left with a lap, it did not come; it came in both games right after `RaceSession` when the test session started anew without him. If he had come back by then, it did not come at all. The line "<name> disconnected" appeared in red at the top left.

In the game of the driver who left, `RunDeinit` came.

### When a driver is dropped

A client that is silent for 100 s is dropped by the server. The game of one guest was put to sleep for 112 s, and the host and a third driver watched (observed, seven times in all, twice with a lap; the first time without the third driver):

| Time | In the other players' games |
| ---- | --------------------------- |
| up to about 0.9 s | the kart is still shown |
| then | no pose: `0x85B8` is `0`, the kart is gone from the picture. `0x8590` and `0x85A0` stay `1`, his player list entry stays |
| 100.1 to 100.3 s | "<name> Dropped" in red at the top left; list entry cleared; `0x8590`, `0x8594`, `0x8598` and `0x85A0` are `0`. The slot and its models stay |
| the same moment, **without a lap** | `RaceRemoveEntry` with his race number, in every other game. He is gone from `RaceClassification` |
| the same moment, **with a lap** | **no callback.** He stays in `RaceClassification` with his lap, marked as in the pit |

So for the other players it looks like a driver who left, 99 s late. A script that wants to know sooner has to watch `0x85B8`.

**The dropped player is not told.** After he woke up, his client state stayed `7`, call 828 gave `4` and no reason, no plugin callback came, and he could drive on, alone: the other karts had no pose any more. The server doesn't take him back by itself; he has to join again, which worked at once.

On the server his entry (`0x4104C0`, [layout](network.md#server-events)) stays in use and its `+0x4` becomes `1` (left), at the same moment and not when he wakes up. His client record (`0x9A26A0`) is cleared.

## Contact between two karts

A kart drove at 9.0 m/s into the back of a standing one. There were five such contacts with collisions unchanged.

- **Each game works out the contact for itself, and here they agreed.** The one that hit fell to about 3 m/s, the other got between 6 and 9 m/s. Around the contact the shown positions were up to 20 to 35 cm off.
- **Both games have a [hit record](physics-worlds.md#hit-records)** in world 1: kind `6` for the own kart, kind `7` for the other. The closing speeds were −9.00 and −9.02 m/s.
- **Each game writes one contact marker** (type `3`) into its [replay](replays.md), with the own race number, the other's, and a lead-in of 1,100 to 1,170 ms (1,420 to 1,520 ms when one game or both had [collisions off](#switching-collisions-off)).

### Contact between two others

A third driver stood next to the track while the same contact happened, six times at 9.0 m/s, some with [collisions off](#switching-collisions-off) in the other games:

- **His game has a hit record too**: kind `7` on both sides, with the speed −9.00 m/s. It also writes a contact marker with the race numbers of the two, and not his own.
- The two karts in his game are only pushed by the bodies there until the next network data. For about 0.1 to 0.2 s he saw a slightly different crash, not the same each time: for example the one that was hit leaping off with 7 or 8 m/s instead of 5 or 6. After 0.3 s all three games agreed within 20 cm.
- So a script that counts contacts by hit records or markers has to compare the race numbers or the kind with the own kart (`6`).

### Contacts on the server

The server's own records (world 2) and the live feed's `CONTACT` depend on when the hit records were switched on:

| Hit records of world 2 switched on | Server's record | `CONTACT` in the feed |
| ---------------------------------- | --------------- | --------------------- |
| after the guest had joined | none | none |
| before the guest joined | kind `7` on both sides, −9.01 m/s | time `75120`, both race numbers, speed `-9.0` |

The bodies get their collide bits when they are created: `0x300` with the mode at `0`, which doesn't match another player's body, else `0xF02` (read, `0x21b4a0`). One body with `0xF02` is enough. How to switch the records on: [result-exports.md](result-exports.md#messages).

### Switching collisions off

The [collide bits](physics-worlds.md#collision-bits) act in the own game only:

| Bits changed in game A | A's kart drives into B's kart |
| ---------------------- | ----------------------------- |
| Own kart's space without `0xC00`, and the other body without `0x300` | A drives through and has no hit record. **B is still pushed**, to 11 m/s, and records the hit |
| Only one of the two | Nothing changes, both games record the hit |
| Both, in A and in B | A drives through in both games, nobody is pushed. **A third game and the server still record a hit**, and the live feed sends `CONTACT` |
| Only one of the two, in A and in B | Nothing changes, both games record the hit |

The last two rows, and the first one again, were seen with three drivers. So both bits have to be cleared, and in the game of everyone who may touch another. With one side only, the other player is hit by a kart that feels nothing.

## Chat

- **Engine call 822 reaches the other client**, in both directions. With `-1` it is public, with a client id private.
- The receiver gets engine call 841, with `1` as private flag for a private message, and a line on the screen. A public line has the sender's name colour, a private one is grey with `[name]:`. A message of the server (802) is red and has no name.
- **A third player gets nothing of a private message**: neither call 841 nor a line on the screen (observed in both directions with three drivers).
- 822 alone does not show the line on the sender's own screen.

## What the other player sees

| One side does | The other side |
| ------------- | -------------- |
| Places its kart with 481 | sees the kart at the new place. The call returned `0`, nothing corrected it |
| Changes gravity in its own world | sees the result: the kart floated at 2.3 m. The gravity in the other game stays as it was |
| Changes its setup with 488 | nothing by itself. After engine call 860 with the entity id and the 708-byte record, the other game has it at slot `+0x9BF8` |
| Has engine damage | nothing, the value stays `0` |
| Damages a part, or breaks off the rear bumper | sees it, in the slot and in the picture |
| Repaints or hides its own model | nothing |
| Has a [spawned kart](spawning-karts.md) | nothing: no body, no slot. His kart drove through the place without a hit, while the spawned kart in the first game was pushed 22 m away |
| Blocks its main thread for 5 s while driving | sees the kart drive on for about 0.8 s, then vanish (`0x85B8` is `0`), and come back about 5.3 s after the block began, 79 m further on. The blocked game had made up for the time in one go |

### Changing how another player's kart looks

This changes the picture in the own game only. All on the remote kart's graphics object, slot `+0x198`:

| Call | Result |
| ---- | ------ |
| `0x65E60` with another number and flag `4` | the number plate changed, and stayed so when the other kart went to the pit, and when that driver changed his setup with 860. **When he left with a lap and joined again it was still there**, also after a pit visit: he gets his old slot, and nothing is loaded again. Without a lap he gets a new slot and his own look |
| `0x72DE0` with another number | nothing visible |
| `0x73570`, which hides a model | no effect on `mtrackm`, because the game sets it again in every frame with `0x735E0` (read, `0x125380`) |

## What the server knows about the watched point

The server keeps a list of karts per client at `0x994E60`, 32 bytes each, with the distance at `+0x14`. The distance is measured from the point that the client watches:

| Client watches | Distance to the other kart |
| -------------- | -------------------------- |
| its own kart | 12.45 m |
| a free point, with call 837 replaced by entity `0` and a position | 160.5 m, and the server's client record held that point |
| the other kart | 0 |

From the pit screen of a guest, the hook's `hold_watch_point` had the same effect on the record: the server counted him as [watching](server-scripting.md#who-watches-live) within a second, and as in the pit again after the release or once his kart drove out (observed 2026-12-23).

So a free camera has to change 837 to be sent the karts near it first. What the server does with the distances, and which karts it leaves out: [network.md](network.md#which-karts-the-server-sends).

## Traps

- **Away drivers.** After 300 s without real input the game marks a player as away; the flag showed in 856. When a race started then, both karts, which were in the pit, were disqualified for a jump start.
- **Packet log.** With the [log](network.md#packets) on (`0x663B10`), the host crashed at `0x2fa120` when the guest became away. Its table of names ends at packet `0x3A`, and the away flag of another client is `0x3B` (the table was read; the cause is derived). Leave the log off for longer sessions with others.
- **Joining again** failed after the host's test session had been turned into a race by script: the guest got reason 7 (game data differs), part 2. The cause was not looked for.
- **`ID_TOPIT` while already in the pit** leaves the session.

## Runtime check (2026-12-22, `release14`)

Method: two games from the probe on one PC and the test track, joined over `127.0.0.1` as in [two-clients.md](two-clients.md#repeating-the-setup), but with the host's driver staying in and room for two clients. The two games had the same license, so the host's check for that was switched off in memory for the test. Nothing was announced to the master server: the announce flag and the login state were `0` in every session. Both drivers had a `c_kf1`. The `mtrackm` screen was opened by the probe, also in the test session. Values were read once per frame in both games and matched with the system clock.

Observed: everything above without another mark. The contact was seen five times, the rest once or twice. A separate check read the recorded data again and ran the three cases with one game under [leaving](#when-the-other-driver-leaves); it did not run two drivers again.

Not covered: a real network with delay and lost packets; swaps of bodywork, helmet or the whole look on a remote kart; a remote kart in the replay; contact at an angle or at higher speed; voting.

## Second runtime check, three drivers (2026-12-22, `release14`)

Method: the same with three games on one PC, one host and two guests, and room for three clients. Values were read once per frame in all games and matched with the system clock. The two contacts had the server's hit records and the live feed on.

- **Repeated from the first check, with the same result:** the contact (twice, −9.00 and −9.02 m/s), collisions off with one and with both bits, placing with 481, gravity, setup through 860, engine damage, damaged and lost parts, the block of 5 s, the watched point.
- **The third driver saw the same as the second** in all of them: for example a kart floating at 2.6 m, the new tyres after 860, and after the block the kart gone 0.8 s after it began and back at 5.3 s.
- **Shown pose.** A kart that sped up to 8.8 m/s and weaved was 3 cm (median) off in one game and 13 cm in another, at most 11 and 27 cm. With a small [budget](network.md#which-karts-the-server-sends) the first one became 3 cm, at most 21 cm, when the kart came every 3rd or 4th tick, and 12 cm, at most 24 cm, when it came every 4th tick only.
- **New:** everything above that names a third driver.
- **Checked again** by a separate check with its own three games, the roles of the guests swapped: slots and lists, private chat, contact and collision bits, 481, gravity, setup, damage, the 5 s block, three drops (one with a lap), joining again with and without a lap, the plate, leaving with a lap and the new start of the session, and two races over two laps. Same results; the shown pose was 1.5 and 7 cm off (median), at most 8 and 20 cm.

Not repeated: the fields of a remote kart, repainting or hiding the own model, a spawned kart, away drivers.

Not covered: a real network; four or more drivers; a contact of three karts at once; joining again with another kart or paint.

## Unknowns

- How a real internet connection behaves. Delay, jitter and loss were [simulated](connection-quality.md); whether the movement looks smooth to a player only a person can judge.
- How a contact feels at the wheel. Only a person can judge that.
