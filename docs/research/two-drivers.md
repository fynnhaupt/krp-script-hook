# Two drivers in one session

- Game version: `release14` (string returned by `0x3be60`). Addresses are RVAs.
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: a [runtime check](#runtime-check-2026-12-22-release14) with two games and two drivers on the track. Statements were observed there unless marked "read" (in the code), "derived" (from several places in the code) or "inferred" (a guess).

What a script sees of another player's kart, and what the other player sees of a script's changes. How client and server work is in [network.md](network.md), who decides what in [two-clients.md](two-clients.md#who-decides-what).

## What a script author can do with it

| Goal | How |
| ---- | --- |
| Find the other karts | Go through the [kart slots](network.md#karts-of-other-players): in use, and `0x858C` is `1`. The [player list](#player-list-and-slots) gives name and client id |
| Read where another kart is | Its slot, or `RaceTrackPosition`, which has all karts in both games. No visible [delay](#how-exact-the-shown-pose-is) on one PC |
| Read another kart's driving | Speed, inputs, engine speed, gear and wheels from its slot. `RaceVehicleData` comes for the own kart only, and [some fields stay `0`](#fields-of-a-remote-kart) |
| Notice that a driver left | Watch `0x8590` in the slot. **`RaceRemoveEntry` does not come at once for a driver who has done a lap**, only when a new session starts, if at all ([leaving](#when-the-other-driver-leaves)) |
| Notice a kart-to-kart contact | [Hit records](#contact-between-two-karts) of world 1, in both games |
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
| `RaceAddEntry` | Once in the host when the guest joins, three times in the guest while he joins |
| `RaceCommunication` | Twice in the guest while he joins |
| `RaceTrackPosition` | Both karts in both games, the own one first (slot order) |
| `RaceVehicleData` | Only the own kart |
| `RaceClassification` | Both entries; `+0x24` is `1` for a kart in the pit |
| `RaceSpeed`, `RaceSplit`, `RaceLap` | For both karts |
| `RunSplit`, `RunLap` | For the own kart |

**Gaps in a race** (`RaceClassification` `+0x18`) are set only at the line. In a race over two laps the leader finished lap 1 after 52.121 s and the other kart after 56.491 s. The gap of the second stayed `0` until he crossed the line, was then 4,369 ms, and went back to `0` when the leader finished the next lap. A script that wants a live gap has to work it out itself.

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

So the callback at the moment of leaving, for a driver without a lap, was seen in the server's data and the feed, but not as a plugin callback in another player's game.

In the game of the driver who left, `RunDeinit` came.

## Contact between two karts

A kart drove at 9.0 m/s into the back of a standing one. There were five such contacts with collisions unchanged.

- **Each game works out the contact for itself, and here they agreed.** The one that hit fell to about 3 m/s, the other got between 6 and 9 m/s. Around the contact the shown positions were up to 20 to 35 cm off.
- **Both games have a [hit record](physics-worlds.md#hit-records)** in world 1: kind `6` for the own kart, kind `7` for the other. The closing speeds were −9.00 and −9.02 m/s.
- **Each game writes one contact marker** (type `3`) into its [replay](replays.md), with the own race number, the other's, and a lead-in of 1,110 to 1,140 ms.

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

So both bits have to be cleared, and in every player's game. With one side only, the other player is hit by a kart that feels nothing.

## Chat

- **Engine call 822 reaches the other client**, in both directions. With `-1` it is public, with a client id private.
- The receiver gets engine call 841, with `1` as private flag for a private message, and a line on the screen. A public line has the sender's name colour, a private one is grey with `[name]:`. A message of the server (802) is red and has no name.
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
| `0x65E60` with another number and flag `4` | the number plate changed, and stayed so when the other kart went to the pit |
| `0x72DE0` with another number | nothing visible |
| `0x73570`, which hides a model | no effect on `mtrackm`, because the game sets it again in every frame with `0x735E0` (read, `0x125380`) |

## What the server knows about the watched point

The server keeps a list of karts per client at `0x994E60`, 32 bytes each, with the distance at `+0x14`. The distance is measured from the point that the client watches:

| Client watches | Distance to the other kart |
| -------------- | -------------------------- |
| its own kart | 12.45 m |
| a free point, with call 837 replaced by entity `0` and a position | 160.5 m, and the server's client record held that point |
| the other kart | 0 |

So a free camera has to change 837 to be sent the karts near it first. Two karts are too few to see the order or what is left out.

## Traps

- **Away drivers.** After 300 s without real input the game marks a player as away; the flag showed in 856. When a race started then, both karts, which were in the pit, were disqualified for a jump start.
- **Packet log.** With the [log](network.md#packets) on (`0x663B10`), the host crashed at `0x2fa120` when the guest became away. Its table of names ends at packet `0x3A`, and the away flag of another client is `0x3B` (the table was read; the cause is derived). Leave the log off for longer sessions with others.
- **Joining again** failed after the host's test session had been turned into a race by script: the guest got reason 7 (game data differs), part 2. The cause was not looked for.
- **`ID_TOPIT` while already in the pit** leaves the session.

## Runtime check (2026-12-22, `release14`)

Method: two games from the probe on one PC and the test track, joined over `127.0.0.1` as in [two-clients.md](two-clients.md#repeating-the-setup), but with the host's driver staying in and room for two clients. The two games had the same license, so the host's check for that was switched off in memory for the test. Nothing was announced to the master server: the announce flag and the login state were `0` in every session. Both drivers had a `c_kf1`. The `mtrackm` screen was opened by the probe, also in the test session. Values were read once per frame in both games and matched with the system clock.

Observed: everything above without another mark. The contact was seen five times, the rest once or twice. A separate check read the recorded data again and ran the three cases with one game under [leaving](#when-the-other-driver-leaves); it did not run two drivers again.

Not covered: a real network with delay and lost packets; more than two karts; a client that is silent until it is dropped, seen by another player; withholding a private message from a third player; swaps of bodywork, helmet or the whole look on a remote kart; a remote kart in the replay; contact at an angle or at higher speed; voting.

## Unknowns

- How a real internet connection behaves. Delay, jitter and loss were [simulated](connection-quality.md); whether the movement looks smooth to a player only a person can judge.
- What the other players see when a client is dropped after 100 s of silence. The check was planned, but not run.
- Whether `RaceRemoveEntry` comes in another player's game at the moment a driver without a lap leaves. Only the server's side was seen.
- The server's order and choice of karts when there are too many for the bandwidth.
- How a contact feels at the wheel. Only a person can judge that.
