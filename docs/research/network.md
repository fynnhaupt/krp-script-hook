# Network: client, server and other players

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of an IDA Pro export (Hex-Rays pseudocode and disassembly), and two runtime checks in local test sessions ([Runtime check](#runtime-check)). Everything without a mark was read from the code. "Inferred" and "observed" are marked. Two games over UDP were checked in [two-clients.md](two-clients.md). Two drivers at once were checked in [two-drivers.md](two-drivers.md). Other drivers were also [simulated](two-clients.md#simulating-other-drivers) by feeding the client made-up packets. A dedicated server was checked in [dedicated-server.md](dedicated-server.md).

How Kart Racing Pro runs a session. Every session has a game **server** and a game **client**, also a test session with nobody else in it.

## What a script can do with this

| Want | Use | Section |
| ---- | --- | ------- |
| Know whether the player is alone | server state `0x9954A4` not `0` and maximum clients `0x9A22A0` equal to `1` | [Alone or online](#alone-or-online) |
| Know the client's state | engine call 828, or `0xE07124` | [Client states](#client-states) |
| List the other players | player list `0x672CA0` | [Player list](#player-list) |
| Read where the other karts are and what they do | the state struct in each kart slot | [Karts of other players](#karts-of-other-players) |
| Read a player's ping | engine call 856 | [Client calls](#client-calls) |
| Send or receive chat | engine calls 822 and 841, game event 29 | [Chat and commands](#chat-and-commands) |
| Send data between a server script and a script of a player | engine calls 790, 791 and 840 with a kind of your own | [Data of a script](#data-of-a-script) |
| Know what the event forbids | cockpit only `0x67BA34`, no aids `0x67BA38`, no tucking `0x67BA48` | [Event settings](#event-settings) |
| Pause the session, only when alone | engine call 834 | [Client calls](#client-calls) |
| React to joins, leaves, polls, session changes | game events 24–44 | [Client events](#client-events) |

**Fair play.** The server takes the kart's pose from the player's own game and does not correct it. The hook runs scripts on a server only if [the server allows them](../decisions/0007-let-the-server-allow-scripts.md), but where they run it holds them only to a fixed setup, so a script that wants to be fair changes controls, physics and pose only while the player is [alone](#alone-or-online).

## Alone or online

- A test session, a time trial or any other single-player session starts a server through engine call 767 and connects a client to it, all inside the game's own process (read; observed for a test session).
- The game's own test for "alone" is `0x309a20`: a server runs here (`0x9954A4` is not `0`) and it allows one client (`0x9A22A0` is `1`). The game allows its pause (engine calls 834 and 835) only then. A script should use the same test.
- The client reaches a server in its own process through memory, not through a socket. The address family at `0xE06E40` is then `21`. For a server reached over UDP it is `0` (observed in a joined game); `23` is only the socket type passed to `0x2e61e0`. A player who hosts a session for others also has `21`, so this value alone does not mean "alone".

| Address | Type | Content | In a test session (observed) |
| ------- | ---- | ------- | ---------------------------- |
| `0x9954A4` | `int` | server state: `0` none or stopped, `1` starting, or the start failed, `3` running. `2` is compared with, but never set | `3` |
| `0x9A22A0` | `int` | maximum clients, at most 50 | `1` |
| `0x9A14D0` | `int` | the server announces itself to the master server | `0` |
| `0xE06E40` | `int` | address family of the server the client uses: `21` in the own process, `0` over UDP | `21` |
| `0xE07124` | `int` | client state | `7` |
| `0x67BA4C` | `int` | session mode, see below | `0` |

Session modes, as the `connection` screen (`0xc5700`) uses them:

| Mode | Opens | Meaning |
| ---- | ----- | ------- |
| 0 | `pit/time_trial` | test session, time trial |
| 1 | `pit/multi_pit` | inferred: race without chat |
| 2 | `chat/pit/multi_pit` | race event |
| 3 | `chat/pit/testing…` | testing day |
| 4 | `chat/pit/challenge…` | challenge |

## Network tick

The engine's frame calls `0x2fb2b0(ms)`, which runs the master server connection (`0x2fc6e0`), the server list (`0x2fdbc0`), the server (`0x30c700`) and the client (`0x302450`). Nothing runs while the pause flag `0x663BDC` is set (observed: the tick stands still and the kart does not move).

- The client and the server work in ticks of 30 ms, about 33 per second (observed: 33 to 34).
- `0xE07010` counts the client's ticks. `0xE0700C` is the network time in ms, `0xE07008` the client's clock.
- When the server's clock is behind the client's, the client holds `0xE0700C` until the server has caught up. `0xE07014`, the ticks still to do, is negative for that time and counts up to `0`. The kart's pose at the server (`+0x224` of its [entry](#server-events)) is invalid until then (observed, see [two-clients.md](two-clients.md#what-a-client-notices)).

Engine call ids by part:

| Ids | Part |
| --- | ---- |
| 767–821 | game server |
| 822–876 | game client |
| 877–887 | master server: login, server list, lap data |

## Client states

| State `0xE07124` | Meaning | Value of call 828 |
| ---------------- | ------- | ----------------- |
| 0, 1 | none, or ended | 0 |
| 2 | asks the server for a challenge number, once per second | 1 |
| 3 | sends its login data, once per second | 1 |
| 5 | the server is changing the event | 2 |
| 6 | loading | 3 |
| 7 | in the session | 4 |

State 4 maps to `2` in call 828, but no code was found that sets it. A connection attempt over UDP gives up after 5 s without an answer.

Once connected (state 7), the code read has no time limit for a silent server: the state stayed `7` for 150 s (observed). After a removal (808) or a server stop (771) the state is `1`, the client's tick ends and the kart stands still, but the screen does not change. Call 828 then gives all `0`; the reason for a removal is at `0x1239F24` (observed: `4`). More in [two-clients.md](two-clients.md#what-a-client-notices).

### Why a connection ends

Engine call 828 also returns a reason and a code. The `connection` screen shows a text for them:

| Reason | Meaning |
| ------ | ------- |
| 1 | refused by the game, see the table below for the code |
| 2 | server full |
| 3 | wrong password |
| 4 | banned; code `6` by an admin, `7` by a poll, `8` for the ping |
| 5 | no answer in time |
| 6 | the server does not know the challenge number (inferred: it expired). No text of its own was found |
| 7 | the game data differs (screen `data_mismatch`) |

The code of reason 1 is what game events 8 and 12 return on the server:

| Code | Meaning | Code | Meaning |
| ---- | ------- | ---- | ------- |
| 1 | error | 8 | pit lane full |
| 2 | license already in use | 9 | internal error 2 |
| 3 | license banned (no text, see [Refusing somebody](#refusing-somebody)) | 10 | wrong rating |
| 4 | internal error 1 | 11 | not on the whitelist |
| 5 | kart unknown to the server | 12 | on the blacklist |
| 6 | wrong category | 13 | all slots booked |
| 7 | race already started | | |

## Client events

The client's callback `0x16f970` turns a callback index into a game event. `a` and `b` are the event's two arguments.

| Event | Index | `a` | `b` | Meaning |
| ----- | ----- | --- | --- | ------- |
| 24 | 19 | elapsed ms | | set the local kart's controls; only in client state 7 |
| 25 | 20 | `30` | network time in ms | tick, after world 1 was stepped by 30 ms; updates the remote karts and issues `RaceClassification` |
| 26 | 0 | | | the server has sent everything needed for loading |
| 27 | 1 | client id | `1` if the client was there before | a client connects; loads its kart and sends `RaceAddEntry` |
| 28 | 2 | client id | as for 27 | a client has finished loading |
| 29 | 9 | message number | | chat message; read it with call 841 |
| 30 | 10 | message number | | data from another client: a shared setup; read it with call 842 |
| 31 | 11 | poll id | `1` started, `0` ended | poll |
| 32 | 12 | reason | detail | a poll was refused: `1` another one runs, `2` wait, `3` polls are off, `4` not allowed for (`1`) spectators or (`2`) during races |
| 33 | 3 | client id, `-1` for the server | reason | a client left, or the server went away |
| 34 | 4 | `0` accepted, else a code from the table above | | answer to the player's wish to change from spectator to driver (852). With `0` the game creates the kart |
| 35 | 5 | | | the server has checked the new driver's files, the change is done: clears `0x67AD0C` |
| 36 | 6 | client id | | another client changed from spectator to driver: loads the kart and sends `RaceAddEntry` |
| 37 | 7 | | | warning: ping above the server's limit |
| 38 | 8 | reason | | the player was ejected or banned |
| 39 | 13 | | | the server starts another event: leave the session, back to `home/bike_choose` |
| 40 | 14 | entity id | | a kart's static data (its setup part) changed; read it with call 858 |
| 41 | 15 | layer, and sublayer shifted left by 8 | block | a block of the track surface changed |
| 42 | 16 | | | request for a data check; the game module has no case for it. The server sends it only to clients marked by call 782, which nothing calls |
| 43 | 17 | | | session data; read it with call 853 ([Session messages](#session-messages)) |
| 44 | 18 | | | leave the session |

Indices 20 and 21 also step physics world 1. While the game loads, `0x410184` is `1` and events 27–31, 33, 36, 37, 40, 41 and most kinds of 43 are queued. `0x87260` works the queue off from the `connection` screen, so a hook sees such an event before the game module acts on it. Event 38 is dropped in that time.

A player who joins as a driver gets no event 34: `0x87260` creates his kart.

Reasons in events 33 and 38:

| Reason | Meaning | Reason | Meaning |
| ------ | ------- | ------ | ------- |
| 0 | left | 5 | ejected by a poll |
| 1 | timed out | 6 | banned by an admin |
| 2 | internal error | 7 | banned by a poll |
| 3 | game data differs | 8 | banned for the ping |
| 4 | ejected by an admin | 9 | data check failed |

## Server events

The server's callback `0x16f6f0` does the same for the server. These events run in the player's own game as well, whenever the server is there.

| Event | Index | `a` | `b` | Meaning |
| ----- | ----- | --- | --- | ------- |
| 5 | 0 | server time in ms | | event start: loads the track into world 2, sets weather and session lengths, lists the data clients must match |
| 6 | 12 | `30` | | before the physics step: moves the collision body of every kart in world 2 to the pose its client reported |
| 7 | 13, 20 | `30` | server time in ms | tick: reads every kart's state, feeds the timing, advances the session, writes the live feed, contacts and replay. Index 13 steps world 2 first; index 20 does not |
| 8 | 2 | client id | | a client wants in: checks lists, kart, category and rating, then creates the entry. Returns `0` or a code from [the table](#why-a-connection-ends) |
| 9 | 6 | client id | | compares the client's list of karts and bodyworks with the server's. `0` lets the client in |
| 10 | 7 | client id | reason | a client left or was dropped |
| 11 | 3 | client id | | a client starts loading: sends it the whole state of the event |
| 12 | 4 | client id | | a spectator wants to drive. Same checks and codes as event 8 |
| 13 | 5 | client id | | that change is done: sends the setup rules and used tyres, tells the others about the entry |
| 14 | 8 | | | event end: writes the results, frees the karts, saves the track surface of a test session into the profile |
| 15 | 9 | | | may this poll run, and who may vote. `0` allows it, `1` and `2` refuse it for spectators and during races |
| 16 | 10 | | | chat message, read with call 803; written to the chat log |
| 17 | 11 | client id, `-1` after a poll | | command: `1` start a session, `2` grid order, `3` disqualify, `4` reset the track surface (call 799) |
| 18 | 14 | entity id | | a kart's static data changed |
| 19 | 15 | layer and sublayer as in 41 | block | a client sent a block of the track surface |
| 20 | 16 | client id | | data from a client: tyre wear of a set (`1`), or a challenge result (`2`, `3`) |
| 21 | 17 | | | the live feed starts: writes the event, entries, session and laps so far |
| 22 | 18 | as in 41 | block | block of the track surface from the server this one mirrors (inferred) |
| 23 | 19 | | | session message from the server this one mirrors (inferred): `8`, `17` and `19` are handled |

The server's entries are at `0x4104C0`: 100 of 13,872 bytes. The first fields: `+0x0` in use, `+0x4` `0` connected, `1` left, `2` dropped for wrong data, `+0xC` spectator, `+0x10` name, `+0x1BC` client id, `+0x204` entity id, `+0x208` race number, `+0x20C` vehicle in world 2, `+0x210` the kart's state in the layout of [the 512 struct](engine-calls.md#the-512-struct).

## Player list

`0x672CA0` holds the **other** clients: 100 entries of 64 bytes. The player is not in it (observed). The fields up to `0x30` and the name colour were observed with [simulated drivers](two-clients.md#runtime-check-simulated-drivers-2026-12-22-release14).

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x00` | `int` | in use |
| `0x04` | `int` | client id (not the race number) |
| `0x08` | `char[32]` | name |
| `0x28` | `int` | has finished loading |
| `0x2C` | `int` | spectator |
| `0x30` | `int` | kart slot, counted from `1`; `0` for none |
| `0x34`, `0x38` | `int` | rating values from the login data; the server compares the first with 850, 950, 1050 and 1150 for its classes and the second with 10 |
| `0x3C` | `u32` | name colour |

The player's own values:

| Address | Content |
| ------- | ------- |
| `0x67ACE0` | in use |
| `0x67ACE4` | client id (observed: `11`, the first id a server gives) |
| `0x67ACE8` | name |
| `0x67AD0C` | spectator |
| `0x67AD10` | kart slot, counted from `1` |
| `0x67AD14`, `0x67AD18` | rating values |
| `0x67AD1C` | name colour |

The race number of a player is in the kart slot, not in the player list.

## Karts of other players

Every kart, local or remote, has a kart slot (`0x6F8540 + i * 0x9ED8`, see [game-state.md](game-state.md#kart-slots)). `0x28ef0` refreshes all slots in game event 25 and when a screen draws.

| Slot offset | Type | Content |
| ----------- | ---- | ------- |
| `0x0000` | `int` | in use |
| `0x0004` | `int` | engine vehicle, for the local kart only |
| `0x000C` | `int` | race number |
| `0x0010` | `char[32]` | name on the suit (`suit_name` in the profile) |
| `0x0030`, `0x0050`, `0x0070` | `char[32]` each | kart, bodywork, paint |
| `0x0090` | `int` | background of the number plate (`plate_background` in the profile) |
| `0x0094` … `0x0174` | `char[32]` each | intake, intake paint, helmet, helmet paint, suit paint, suit font, dash, dash paint |
| `0x858C` | `int` | `1` for a remote kart, `0` for the local one (observed) |
| `0x8590` | `int` | the kart's client is connected |
| `0x8594` | `int` | entity id: what the network calls the kart |
| `0x8598` | `int` | handle of the body that stands for a remote kart in world 1 (engine calls 529–534, see [vehicle.md](vehicle.md#vehicle-pools)) |
| `0x85A0` | `int` | the kart is on track (observed for the own kart: `1` on track, `0` in the pit). A remote kart can have `1` here without a pose: test `0x85B8` |
| `0x85A4` | 5,716 bytes | the kart's state in the layout of [the 512 struct](engine-calls.md#the-512-struct) |
| `0x85B8` | `int` | the state above is valid; part of it, at `0x14`. For a remote kart it goes to `0` when no data comes, while `0x85A0` stays `1` (observed). Use this one to test for a pose |
| `0x9BF8` | | the kart's static data (setup part) |
| `0x9EBC` | `int` | handle of the vehicle description used to draw a remote or replayed kart (engine calls 524–528) |

So the fields at `0x85BC`, `0x85FC` and so on that [game-state.md](game-state.md#kart-slots) lists are fields `0x18`, `0x58`, … of the struct at `0x85A4`. For the local kart the engine fills the struct (call 512). For a remote kart `0x27910` fills it from three sources:

- the network: the fields [below](#what-is-sent-about-a-kart);
- worked out from them: speed `0x70`;
- the player's own physics world 1, where a body stands for the kart: the wheels' contact with the ground (`0xF4`, `0xF8`, `0xFC`, `0x104`–`0x118` and `0x174`–`0x17C`, + 188 · wheel). Orientation, position and velocity are replaced with that body's.

**All other fields are `0`**, such as fuel and temperatures (observed, see [two-drivers.md](two-drivers.md#fields-of-a-remote-kart)).

### What is sent about a kart

`0x26130` describes the format, `0x28280` writes it, `0x27910` reads it. Offsets are in the 512 struct.

| Offset | Content | Range and step |
| ------ | ------- | -------------- |
| `0x18` | orientation (matrix; position in its last column at `0x24`, `0x34`, `0x44`) | 0.05° |
| `0x24`, `0x34`, `0x44` | position x, y, z | the track's bounds, 1 mm |
| `0x58` | steering | −1 … 1, 0.01 |
| `0x64`–`0x6C` | velocity | up to 78 m/s, 0.0012 |
| `0x74`–`0x7C` | angular velocity | −10 … 10, 0.001 |
| `0x8C`, `0x90`, `0x94`, `0x98` | throttle, brake, front brake, clutch | 0 … 1, 0.01 |
| `0x9C` | shift lever | −1 … 1, 0.01 |
| `0xA0` | throttle that makes torque, after limiter and idle | 0 … 1, 0.01 |
| `0xAC` | how far the rev limiter cuts in | 0 … 1, 0.01 |
| `0xA4` | engine speed in revolutions per second | 0 … 380, 0.75 |
| `0xA8` | flag: the engine does not run | |
| `0xB8` | gear | 0 … 6 |
| `0xBC` | last shift: `1` up, `2` down, `3` failed | 0 … 3 |
| `0xE4` + 4 · wheel | flex of the chassis at each corner, an angle (inferred) | −0.1 … 0.02, 0.001 |
| `0x168`, `0x16C` + 188 · wheel | slip of the tyre in two directions, relative to a constant of the tyre (inferred) | ±10, 0.1 |
| `0x170` + 188 · wheel | load on the wheel, relative to a quarter of the kart's weight | 0 … 2, 0.01 |
| `0x184`, `0x180` + 188 · wheel, wheels 0 and 1 | rotation angle in degrees, and rate | 0.1°; −100 … 360, 1 |
| `0x480`, `0x47C` | the same for the rear axle | as above |
| `0x12DC` | position of a movable wing | |
| `0x1364`, `0x1368` | tucked, and how far | |
| `0x136C`–`0x1398`, `0x13B4` | hands of the driver: shifting, gestures (inferred) | |
| `0x4F4` + 244 · part, up to 15 parts | inferred: loose parts, with position at `+0x18`, `+0x28`, `+0x38` and orientation at `+0xC` | 1 mm, 0.1° |

### How fresh the values are

- A client sends its kart once per tick, so about 33 times per second.
- The server sends every client the other karts, the near ones first. When the bandwidth does not cover all karts, far ones come less often and the farthest not at all: see [Which karts the server sends](#which-karts-the-server-sends).
- The client keeps up to 8 samples per kart, interpolates between them, and extrapolates past the newest. It stops showing a kart when the network time is more than 800 ms away from the samples (observed), or the two samples are more than 300 ms apart.
- It shows the kart at the present network time, so the picture doesn't lag. But the network times of two games can differ by a tick, more if the delay isn't the same both ways: [slow and lossy connections](connection-quality.md#the-clock-matters-more-than-the-delay). With simulated data up to 170 ms old, a steadily driving kart was 2 to 3 cm off, and one braking at 8 m/s² up to about 10 cm (observed): [numbers](two-clients.md#smoothing).
- With two games on one PC, the shown pose had no visible delay and was a few centimetres off, more when braking (observed, see [two-drivers.md](two-drivers.md#how-exact-the-shown-pose-is)).
- Between two samples a remote kart's values are therefore an estimate. Don't use them for exact timing: lap and split times come from the server ([Session messages](#session-messages)).

### Which karts the server sends

Once per tick the server (`0x307780`) makes one datagram of kart data per client:

1. **Order.** It lists all karts on the track except the client's own, sorted by distance. The distance is measured from the kart the client watches, or from the reported camera position when he watches none, or one that is not on the track (call 837).
2. **Budget.** Each client has a number at `+0x48` of its record (`0x9A26A0`, 4,568 bytes each): kart states per second, in effect. `0` means no limit. It is the smaller of the server's `bandwidth` and the client's own setting, or the other one if one of them is `0`. The client in the server's own process always has `0`. **In the game itself the setting counts only when call 880 gives `2`** (logged in, inferred): else both the hosting screen (`0xDAA60`) and the joining client (`0x842D0`, `0x84550`) use `-1`, no limit (read). A dedicated server takes it from its ini file. In the test sessions, without a login, all budgets were `0` (observed).
3. **Shares.** The budget is split into places that are filled in the order of distance: first some karts in every tick, then some in every 2nd, every 3rd and every 4th tick (table). **A kart beyond the last place is not sent at all.**
4. **Size.** What is due goes into one datagram of at most 1,400 bytes. It ends at the first kart that does not fit; that one is still due in the next tick. An intact kart takes 64 to 66 bytes (10 more than its packed state), so about 21 fit; a damaged one took 79 or 80.

| `bandwidth` | Budget (`0xDA9D0`) | Places in every tick | Every 2nd | Every 3rd | Every 4th | Karts in all |
| ----------- | ------ | -- | -- | -- | -- | -- |
| `-1` | 0 | all | | | | all |
| `0` very low | 56 | 0 | 1 | 2 | 2 | 5 |
| `1` low | 64 | 0 | 1 | 2 | 3 | 6 |
| `2` medium | 128 | 1 | 1 | 3 | 5 | 10 |
| `3` high | 192 | 1 | 3 | 4 | 7 | 15 |
| `4` very high | 384 | 3 | 5 | 8 | 13 | 29 |

The places are worked out from the code. With three drivers, the host lowered the budget of one guest in its own memory, and the ticks between two samples were counted (observed, and again in a separate check with the other guest; "near" was 12 m away, "far" 24 or 36 m):

| Budget | Near kart | Far kart |
| ------ | --------- | -------- |
| 0, 384 | every tick | every tick |
| 192, 128 | every tick | every 2nd |
| 64, 56, 40 | every 2nd | every 3rd |
| 20 | every 3rd | every 4th |
| 17 | every 3rd | **never** |
| 10 | every 4th | **never** |
| 5 | never | never |

That is what the code gives for two karts. A kart that is not sent is gone in that client's game (slot `0x85B8` is `0`). When the guest's call 837 named a point next to the far kart, the two karts changed places at once, and with a budget of 10 or 17 the near kart was the one that vanished (observed).

**For a script:** on a server with the default `2` a client gets the 10 nearest karts only (read). A camera at another place of the track needs call 837 to name that place, else the karts there can be missing.

## Client calls

Arguments follow the id. All return `0` on success unless noted.

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 822 | `0x2ffb50` | `(text, client id)` | sends chat, to everyone with `-1` |
| 823 | `0x2fe4c0` | | connects a client and registers its callback |
| 828 | `0x3004d0` | `(out state, out reason, out part, out code)` | state of the client. `part` counts only for reason 7. All four pointers are needed |
| 829 | `0x2fee00` | | copies the client's part of the event's settings (336 bytes), see [Event settings](#event-settings) |
| 830 | `0x300560` | `(out id)` | the player's client id |
| 831 | `0x300570` | `(out level)` | the player's privilege level |
| 834, 835 | `0x300ac0`, `0x300af0` | `(pause)`; none | sets and reads the pause, only when alone (observed) |
| 837 | `0x2fe0b0` | `(entity id, position, direction, away)` | tells the server what the player watches, and whether he is away: no input for 300 s |
| 838 | `0x2ffcd0` | `(client id, ban)` | admin: remove a client (read) |
| 839 | `0x2ffd70` | `(command, data, size)` | admin: command, raises server event 17 (observed with `4`) |
| 841 | in the case (`0x1927cb`) | `(message, out client id, out private, out text)` | reads a chat message. `-1` is the server |
| 842 | in the case (`0x19294d`) | | reads data from another client |
| 843 | `0x300460` | `(client id, out data)` | a client's login data |
| 853 | `0x2fedc0` | `(out kind, out sub, out data)` | reads a session message |
| 852 | `0x300930` | `(login data, 464)` | asks to change from spectator to driver; the answer is event 34. From a client that already drives, server event 12 came and returned `4` (observed) |
| 855 | `0x2fee50` | `(out polls off, out chat off)` | both are `1` in a test session (observed) |
| 856 | `0x300010` | `(client id, out ping, out away)` | ping in ms; `-1` is the player |
| 857 | `0x300200` | `(entity id, out active, out valid, out, out state, out float[3], out float[3])` | a remote kart's current state, unpacked from the network format. The slots are easier to use |
| 858 | `0x300320` | | a kart's static data |
| 859 | `0x2fe130` | `(entity id, active, 0, state)` | hands the player's own kart to the network, once per tick |
| 862 | `0x300b10` | `(kind, client id or command, percent, data, size)` | starts a poll: `1` ban, `2` kick, `10` command. `percent` is the share of yes votes it needs. Observed with `!track reset`: the one who starts it has voted yes already |
| 863 | `0x300c00` | `(answer)` | votes: `1` no, `2` yes |
| 864 | `0x300cb0` | `(out may vote, out vote)` | the player's own vote as for 863, `0` for none. Returns `1` without a poll (observed) |
| 865 | `0x300ce0` | `(out poll id, out running)` | the last poll, `1` while it runs. Returns `1` if there was none yet (observed) |
| 866 | `0x300d00` | `(poll id, out client id, out kind, out command, out data)` | content of the poll: `11`, `10`, `4` for a track reset by client 11 (observed) |

Server calls a script may meet: 767 starts a server, 771 stops it, 772 restarts it with new settings, 793 reads a kart's state, 791 sends a session message to one client and 790 to all, 811 makes the server [announce itself](#master-server).

### Bans

**The game bans an address with its port, not a player.** `0x304100`, behind engine call 808 with `1`, notes the network address of the client (40 bytes at `+0x8` of his record) through `0x303e60`, in a ring of 1,024 at `0x989E60` with the count at `0x989E40`. Then it removes him, and game event 10 with reason `6` comes within the call. At the login `0x304340` looks for the address with `0x303df0`, which compares IP address and port (read). The list is gone when the server ends.

Runtime check (2026-12-23, `release14`, a dedicated server with `--private` and one guest on the same PC, `-clientport` 44611): after 808 with `1` the guest didn't get in again from the same port, but did from port 44612 with the same licence.

So a ban that should hold needs the GUID: it is in the login data of 778 at offset 428, 9 bytes, while game event 8 runs, and a handler that returns a code there refuses the client. With that, the same licence didn't get in from port 44613 either.

### Refusing somebody

Game event 8 comes before the client loads anything, and what it returns other than `0` is the code of reason 1. It is raised in three places (read), and asks again each time:

| From | When | `b` | On a refusal |
| ---- | ---- | --- | ------------ |
| `0x304340` | the first login | `0` | the client's record is cleared |
| `0x304c90` | a client who is there already comes again | `1` | event 10, then the record is cleared |
| `0x30a200` | he presses "Start" after an event restart (observed) | | packet `47` to him, and event 10 |

What is known in there:

- **The login data**, from engine call 778 with room for 656 bytes: the name at `0` (32 bytes), the GUID at `428` (9 bytes), the wish to only watch at `456`.
- **The address.** 40 bytes that begin like Windows' `sockaddr`: the family (`2` for IPv4, `23` for IPv6), the port with the high byte first, then the IPv4 address at `+0x4` or the IPv6 address at `+0x8`; at `+0x20` an `int` for the type of the socket, `21` for the one inside the process. The client's record has it at `+0x8`, but at the first login only after event 8 (read). Until then `0x2e6420(socket, out 40 bytes)` gives the sender of the last packet that the socket read, and returns `1`. The server's socket is the `int` at `0x9954B0`; the one at `0x9954AC` is for a server in the player's own game. Observed: `127.0.0.1` at the first login and after a restart.

What the player reads (observed for the five codes, in a game in English):

| Code | Text on the `connection` screen |
| ---- | ---- |
| 3 | **none: "Connecting…" stays** until he gives up, though 828 has the code. The game asks for a text `CC_licensebanned` that its `ui/english.str` doesn't have |
| 7 | Race Already Started |
| 11 | Not Whitelisted |
| 12 | Blacklisted, also after an event restart |
| 13 | All slots booked |

There is no way to send a text of one's own: the chat reaches a client only from [event 9](#server-events) on.

Server calls for chat and rights, all used in the running game ([two-clients.md](two-clients.md#commands-for-checks)):

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 802 | `0x309c00` | `(text, client id)` | sends chat from the server, to everyone with `-1` |
| 803 | `0x305ab0` | `(out client id, out private, out text)` | reads the last chat message that reached the server; `1` if there is none |
| 808 | `0x304170` | `(client id, ban)` | removes a client, with `1` also [bans](#bans) him. Returns `1` for the client in the server's own process |
| 810 | `0x304190` | `(client id)` | gives a client privilege level 2 |

The login data (843) is 464 bytes: name at `0`, then 32 bytes each for kart (`32`), bodywork (`64`) and paint (`96`); further looks from `132` to `387` in the order of the kart slot; race number at `388`; entity id at `424`; rating values at `448` and `452`; spectator at `456`; name colour at `460`. The license ids at `428` (18 bytes) are cleared by the server before it passes the data on, so other players' ids are not in it.

## Session messages

The server decides everything about the session: state, laps, splits, penalties and results ([sessions.md](sessions.md)). It sends them as messages, which game event 43 (`0x91430`) turns into plugin callbacks. Read one with call 853.

| Kind | Sub | Size | Content | Callback |
| ---- | --- | ---- | ------- | -------- |
| 1 | | 176 | event | |
| 2 | | 452 | a session of the event | |
| 3 | | 8 | current session | |
| 4, 5 | | | entry, and its status | |
| 6, 7 | | | an entry's laps, and its penalties | |
| 8 | | 100 | weather | |
| 9 | 1 | 40 | lap | `RaceLap`, `RunLap` |
| 9 | 2 | 16 | a kart starts its timed run: race number, session, heat, session time in s (`float`) (observed) | none |
| 9 | 3 | 24 | split | `RaceSplit`, `RunSplit` |
| 9 | 4 | 20 | speed trap | `RaceSpeed` |
| 9 | 5 | 452 | session | `RaceSession` |
| 9 | 6 | 28 | session state | `RaceSessionState` |
| 9 | 7 | 44 | status change or penalty | `RaceCommunication` |
| 9 | 8 | 4 | entry removed; only for a driver who is gone and has [no lap stored](two-drivers.md#when-the-other-driver-leaves) | `RaceRemoveEntry` |
| 9 | 9 | 12 | an entry joins the running session: session, heat, race number | none |
| 9 | 10 | 608 | grid order | |
| 10 | | 604 | grid and pit places (inferred) | |
| 11 | | 8 | race number of an entry that now drives, and a value | |
| 12, 13, 14 | | 48, 404, 12 | track data for the timing (inferred) | |
| 15 | set | 124 | wear of a tyre set | |
| 16 | | 808 | the server's fixed setup | |
| 17 | | 8 | challenge data | |
| 18, 19 | | | transfer of a challenge result starts, ends (inferred) | |
| 20 | | 40 | one difference in the game data | |

The server's timing gets, once per tick, the positions of the four wheels, the kart's direction and its horizontal speed, all from the state the client sent (game event 7, `0x1316d0`). Lap times and cuts follow from these.

## Chat and commands

What the player types goes to `0x7dbf0` (see [engine-calls.md](engine-calls.md#chat)). The player's own line is added on his side at once; the server passes a message to everyone **but** the sender.

- `@name text` and `@#number text` send a private message. The name may be cut short if only one player fits; the number is the race number.
- The third result of call 841 is `1` for a private message.
- When the server has turned chat off, only admins of level 2 can chat. The client of a server in the same process counts as level 2 (observed: call 831 gives `2`).

| Command | Does | Without admin rights |
| ------- | ---- | -------------------- |
| `!start practice`, `qualify`, `warmup`, `qualifyheat`, `secondchance`, `prefinal`, `final` | starts a session of a race event | poll |
| `!track reset` | resets the track surface | poll |
| `!eject <player>` | removes and bans a player | poll |
| `!kick <player>` | removes a player | poll |
| `!black <player>` | disqualifies a player | poll |
| `!yes`, `!no` | votes | |

`<player>` is a name or `#` and a race number. Privilege levels: `0` none, `1` commands, `2` full admin; nobody ever gets level 1 ([Orders of admins](#orders-of-admins)). The admin password in place of the server's password gives level 2.

A poll lasts 15 s, and the next one can start 60 s after the last one started. Yes votes needed: 50 % for a session start and the track reset, 60 % for the others. Bans last until the server stops.

### Polls

The engine keeps one poll at a time, in static data of the server. It stays there after the end (read).

| Address | Content |
| ------- | ------- |
| `0xE062A8` | polls are off |
| `0xE062AC`, `0xE062B0` | runs; its number, counted from 1 |
| `0xE062B4` | when it began, in the engine's time (`0x9A14BC`, ms) |
| `0xE062B8` | client id of who began it |
| `0xE062BC`, `0xE062C0` | kind (`1` ban, `2` kick, `10` command); the client id to remove, or the command |
| `0xE062C4` | share of yes votes it needs, in percent |
| `0xE062C8`, `0xE062CC` | size and data of the command |

- **Start.** Packet `0x35` from a client. Game event 15 (`0xb2430`) decides, and only after a `0` the number goes up and the poll runs. The players get packet `0x36`, or the one who asked `0x37` if it was refused.
- **Votes.** Packet `0x38`; the voter gets `0x39` back. They lie in the [client's record](#client-records).
- **End.** `0x306430`, once per turn: 15,000 ms after the start it counts. It is approved with at least `percent * (yes + no) / 100 + 1` yes votes, in whole numbers. Then the engine bans or kicks the player, or raises game event 17 with client `-1`. A restart of the event (`0x309E90`) only clears "runs".
- **A server script can't ask its own question with it.** The player's game writes the text itself, from the kind and the command (`0x7ee50`). For a command that it doesn't know it prints a buffer that nobody has filled.
- **Stopping one** from outside: percent `100` and a start 15,000 ms ago. The engine then ends it as rejected and tells all players, as always.

### Orders of admins

What an admin's game sends, and what the server does with it in `0x30A200` (read). There is no question to the server's game events before it, so a hook can only watch.

| Packet | Content after the id | Needs level | Does |
| ------ | -------------------- | ----------- | ---- |
| `0x30` | client id, ban | 1 | removes the client |
| `0x32` | size, settings of the event | 2 | starts the event again at once, with `0x309E90` |
| `0x34` | command, data | | game event 17 |

| Command | Data | Does |
| ------- | ---- | ---- |
| 1 | `1` practice, `2` qualify, `3` warmup, `4` qualify heat, `5` second chance heat, `6` prefinal, `7` final | starts the session |
| 2 | the grid | changes the grid |
| 3 | race number | disqualifies |
| 4 | | resets the track surface |

The level lies in the [client's record](#client-records). The code sets only `0` and `2`, although it compares with `1` (read).

- **Giving the right.** A login with the admin password sets level 2 (`0x304340`). Engine call 810 (`0x304190`) does it later: it sets the level, sends the lists for the admin's screens (`0x0C`) and then `0x0E` with the level.
- **Taking it.** No engine call does. Writing `0` into the record and sending `0x0E` with `0` by `0x2FA800(delivery, data, size)` does: the client only stores what `0x0E` says, for call 831.
- **Giving it again.** The client adds the lists of `0x0C` to those it has (`0x3007b0`) and empties them only at a restart of the event. So send only `0x0E` the second time, not 810.
- **It survives a restart of the event**, which keeps the connection (observed, [Runtime check](#runtime-check-polls-and-admins-2026-12-23-release14)).
- **While a player loads the event again**, the server already takes his orders and polls, although his [entry](server-scripting.md#players) is empty (observed).

### Client records

The server's connections: `0x9A26A0`, 4,568 bytes each, `0x9A22A0` of them (read).

| Offset | Content |
| ------ | ------- |
| `+0x0`, `+0x8`, `+0x30` | client id, address, state (`4` in the session) |
| `+0x4C` | level of the rights |
| `+0x10E4`, `+0x10E8` | may vote in the poll; the vote: `1` no, `2` yes |
| `+0x10F0` | state of the reliable delivery to this client |

## Data of a script

The game's own connection carries data of a script in both directions (observed, [Runtime check](#runtime-check-data-of-a-script-2026-12-22-release14)). It needs no port and no login of its own, and a game or server without the hook ignores it.

| | Server to client | Client to server |
| --- | --- | --- |
| Send | engine call 791 `(client id, kind, sub, data, size)`, or 790 `(kind, sub, data, size)` to all | engine call 840 `(kind, data, size, 0)` |
| Packet | `0x33`, a [session message](#session-messages) | `0x1F`, handled by the server when the target is `0` |
| Arrives with | game event 43 | game event 20, whose first argument is the client id |
| Read | engine call 853 `(out kind, out sub, out data)`; the size is the `int` at `0x1239950` minus 8 | engine call 800 `(client id, out kind, out size, out data)` |
| Kinds the game uses | 1 to 20 | 0 to 3 |
| Any other kind | the game's handler (`0x91430`) does nothing (read; observed with 1000 to 1003) | the game's handler (`0xb2b30`) does nothing (read; observed with 1000, 1001 and 2001 to 2060) |
| Largest data | 1,372 bytes (observed; the limit is derived) | 1,000 bytes (observed), see below |

- **Read it in the event.** Both sides keep only the last message, and raise the event once for each (60 of 60 observed).
- **The sender is certain.** The server takes the client id from the connection the packet came through, not from its content (read).
- **It is reliable and in order**, like [chat](connection-quality.md#chat-and-other-reliable-messages): the same delivery, which shares its queue with laps, splits and session states. A lost packet holds up all of them (derived).
- **How much.** Each side sends at most 50,000 bytes per second to the other (observed at `+0x4C` of the delivery struct: `0x9A3790` for the server's first client, `0xE06F88` in the client). What isn't used adds up without a limit (read), so 60 messages of 1,000 bytes, sent in one frame, arrived within about 5 ms. Whether the `bandwidth` of a dedicated server changes the value was not checked.
- **After an outage everything comes at once.** A guest's network tick was stopped for 15 s (`0x663BDC`), while scripts on both sides went on sending 16 KiB per second. Both sides then got all 400 messages of 800 bytes, in order, within about 2.5 s, and the client stayed in state `7` (observed). So a limit on what a side takes must allow for the whole time that a server waits for a silent client, 100 s.
- **How early.** The server's sending skips clients with a state below `3` (read). From game event 11 on it works: a message sent right after the first session message of a join was in the client about 25 ms after that one, before it had loaded (observed). So a server can tell the hook something before the player gets to the pit. A client can send from state `7` on, which it reaches with the first kart packet `0x29`. The server sends that only to clients whose game event 9 returned `0`, so data comes only from players who are already let in (read; the first data came 0.11 s after event 9, observed).
- **The same on a dedicated server.** A server hook sent 791 with 8 bytes right after the game's handler of event 11. The guest's call 853 for it came 0.17 to 0.24 s after his game had started to connect and about 5.8 s before he was in the pit, so the game reads an unknown kind also while it loads (observed). After an event restart event 11 comes again, so the server hook sends it again.
- **Not more than 1,372 bytes.** The packet buffers hold 1,400 bytes. With more, first the end mark of the delivery's packet is lost, and from 1,389 on the data itself, without an error (read). 840 with 1,384 bytes, sent by a guest, crashed a dedicated server (observed, three times): the client's packet then gives sizes that don't add up, and the receiver of the delivery (`0x2FA940`, taken apart later by `0x2FAD10`) trusts them (read).
- **Not more than 1,000 bytes to the server.** Nothing checks the size that the packet gives (read), so a changed client could crash any server (derived). The handler of a client's messages, `0x30A200(client record, reader)`, copies the data for packet `0x1F` into 2,000 bytes on its stack (`0x30AE98`), then into the client's record, where 1,112 bytes are free (`+0xC98` to `+0x10F0`); behind them lies the delivery struct. Only then it raises event 20, whose handler copies the data into 1,008 bytes on its stack, also for an unknown kind. So a check in event 20 comes too late for more than 1,112 bytes.
- **Not 0 bytes to the server.** Call 800 returns `1` then, and the game's handler of event 20 goes on with a kind that nobody has set (read).
- **What a server hook must check** is the packet in front of `0x2FA940` (type `0x3001`: number, then size and bytes of each message, then `-1`) and the message in front of `0x30A200` (`0x1F`: target, kind, size, data). The start of `0x30A200` holds a relative call to `__alloca_probe` (`0x381690`), which a moved copy must replace. The game itself sends only 32 (kind 1) and 840 bytes (kind 0) (read).

**Between clients** there is packet `0x20`: 840 with another client id as target, read with 842 in game event 30. The server passes it on without looking at it, and the receiver ignores kinds other than `0` (read, not tried). For scripts the way through the server is better, since a server script can check it there.

## Dedicated server

`-dedicated <port>` runs the game as a server without graphics; `0` keeps the default port 54410. Game event 45 (`0x37dd0`) reads the settings from `server.ini`, or from the file in `-set params <file>`.

**It always announces itself to the master server:** `0x37dd0` ends with engine call 811, and no key turns that off. So a dedicated server is not a way to test alone, unless [a hook drops 811](dedicated-server.md#a-hook-through-a-launcher) (observed). How it behaves, what it sends and why plugins don't run there: [dedicated-server.md](dedicated-server.md).

| Section | Keys (defaults in brackets) |
| ------- | --------------------------- |
| `[server]` | `type` (`0`; other values run a "super server" for challenges), `id` |
| `[log]` | `file` |
| `[export]` | `results` (`html`, `xml` or `both`), `directory`, `prefix`, `incremental`, `units`, `contacts` |
| `[replay]` | `save` (`0`), `directory`, `prefix` |
| `[connection]` | `name`, `maxclient` (`20`, at most 50), `password`, `admin_password`, `bandwidth` (`2`), `max_ping` (`0`: no limit), `polls_disable`, `location`, `whitelist`, `blacklist`, `motd` (`/r` starts a new line) |
| `[chat]` | `disable`, `log` (file) |
| `[live]` | `enable` (`1` over UDP, `2` into a file), `port`, `password`, `file`, `track_position`, `contacts` |
| `[remote_admin]` | `enable`, `port`, `password` |
| `[rating]` | `class` (`A`, `B`, `C`, `D`) |
| `[event]` | `name`, `track`, `track_layout`, `track_paint`, the same with `track2` … `track10`, `tracks_shuffle`, `category` and `allowed_karts` (several separated by `/`) |
| `[dynamicsurface]` | `disable`, `persistent` |
| `[weather]` | `realistic` (`1`), `conditions`, `temperature` (`20`), `wind_direction`, `wind_speed`, `track_conditions` |
| `[settings]` | `force_cockpit`, `no_aids`, `limited_tyre_sets`, `no_tucking` |
| `[kart_setup]` | `fixed`, `file_name`, `dir`, `allow_fuel_change`, `allow_tyres_change`, `allow_finalratio_change` |
| `[polls]` | `disable_during_races` |
| `[race]` | `testing_day`, `quick_race`, `practice_length` (`20`), `qualify_length` (`20`), `warmup_length` (`20`), `series_maxdrivers`, `grid_edit`, `start` (`0` by category, `1` standing, `2` rolling), `warmup_lap` (`1`), `qualifyheats_length`, `secondchance_length`, `prefinal_length` (`-1`: from the race length), `race_length` (`10`), `race_use_laps`, `raceover_length` (`3`), `force_start`, `force_quit`, `restart_delay` (`300` s), `resume`, `pause`, `pause_session`, `save`, `save_session`, `save_directory` |
| `[challenge]` | `type`, `length` (`20`), `start`, `warmup_lap` (`1`), `laps` (`20`), `max_tries`, `max_time`; for a super server |

- `bandwidth` is a class: `-1` no limit, `0` very low, `1` low, `2` medium, `3` high, `4` very high. What each one gives: [Which karts the server sends](#which-karts-the-server-sends).
- With `race_use_laps` off, `race_length` is a percentage of the kart's race distance, and the laps follow from the track's length.
- `qualifyheats_length` and `secondchance_length` have no effect in `release14`: game event 5 (`0xa8de0`) sets both to `0`.
- The whitelist file has `[booking] enable` and sections `[entry0]`, `[entry1]`, … with `guid` or `steamid`, `race_number`, `name`, `name_prefix`, `kart_id`, `spectator` and `extra`. The blacklist file has the same sections with `guid` or `steamid`. With `booking` on, listed players keep a place and others may join; off, only listed players may.
- After an event the server starts the next track after `restart_delay`, but with a driver there a delay of 15 s never ran out, one of 3 s did (observed, see [dedicated-server.md](dedicated-server.md#an-event-from-start-to-end)). With `force_quit` it ends.

Console commands (game event 47): the chat commands above except `!yes` and `!no`, and also `!admin <player>` (gives level 2), `!restart`, `!whitelist update`, `!blacklist update`, `!keygen server` and `!keygen track`. `@` sends a private message, any other line goes to everyone. The `add` and `remove` forms of the lists are accepted but do nothing.

### Live feed and remote admin

A tool outside the game can follow a server through `[live]`, and control it through `[remote_admin]`. Both are text over UDP, on ports 54420 and 54430 by default, also when `-dedicated` names another server port.

- **Not only on a dedicated server.** Engine calls 813 (live feed) and 817 (remote admin) start them in the local server of a test session too (observed).
- One tool at a time can connect to each, and it has to send something at least once a minute.
- The remote admin confirms a command only with `ACK` and its number, without any output (observed). Commands count from 1: number `0` gets an `ACK` too (observed) but is not run.
- Its `QUIT` ends the whole game, not only the server (observed).

The protocol, the messages with their fields, and the traps: [live feed](result-exports.md#live-feed) and [remote admin](result-exports.md#remote-admin).

## Master server

- A server announces itself only after engine call 811 (`0x303680`, sets `0x9A14D0`). Starting a server clears the flag. The callers are the dedicated server (`0x37dd0`) and the two hosting screens (`0xbb860`, `0x150380`), the latter only when call 880 gives `2` (inferred: logged in).
- The test session (`0x11d400`) never makes this call (read, and observed: no 811 in the call counts and `0x9A14D0` is `0`).
- The announcement (`HOSTDATA`) is repeated every 30 s.
- The addresses come from `[master]` in `kart.ini`.

## Ports

| Port | Used by |
| ---- | ------- |
| 54410 | server, unless `-dedicated` names another. A test session's server opens it too |
| 54420, 54430 | [live feed and remote admin](#live-feed-and-remote-admin), once started, also in a test session |
| 54410, or the one given by `-clientport` | client, only when it connects over UDP |

If the port is taken, a test session runs all the same (observed), since its client does not use it.

### Start options for a connection

| Option | Value |
| ------ | ----- |
| `-directconnect` | address of a server; opens the `connection` screen (start mode 2, see [launch.md](launch.md)) |
| `-connect`, `-connect2` | `krp://address/address2/name/password needed/track/layout/category`; `1` for a needed password. The second also fills the server info of the `connection` screen |

## Packets

A datagram has up to 1,400 bytes and is encrypted. A script should not read or build packets; the calls and events above carry the same content. The kinds, for reading the packet log:

| Id | Packet | Id | Packet |
| -- | ------ | -- | ------ |
| `0x00`, `0x01` | request for server info, answer | `0x21` | the server starts another event |
| `0x02`, `0x03` | challenge | `0x22` | answer to `0x08` |
| `0x04`, `0x05` | login, answer | `0x23`, `0x24` | clock, every 2 s |
| `0x06`, `0x07` | the same between two servers | `0x25`, `0x26` | ping, every 2 s |
| `0x08`, `0x09`, `0x0A` | login data again after an event change, ready for the download, end of the download | `0x27` | ping warning |
| `0x0B`, `0x0C` | lists of data to match, and of tracks and categories for admins | `0x28` | client's kart, view and camera, every 30 ms |
| `0x0D`, `0x11`, `0x1C` | client's checksums, and its entering | `0x29` | server's karts, every 30 ms |
| `0x0E` | new privilege level | `0x2A`, `0x2B` | blocks of the track surface |
| `0x0F`, `0x10`, `0x12`, `0x13` | from spectator to driver | `0x2C`–`0x2F` | leaving and dropping |
| `0x14` | clients already there | `0x30`, `0x31` | removing a client |
| `0x15` | keep-alive while loading, every 500 ms | `0x32` | admin: restart |
| `0x16`, `0x17` | data check | `0x33` | session message |
| `0x18`, `0x19`, `0x1A` | a kart appears, goes, changes its setup part | `0x34` | command |
| `0x1B` | a client connects | `0x35`–`0x39` | polls and votes |
| `0x1D`, `0x1E` | chat to and from the server | `0x3A`, `0x3B` | away flag |
| `0x1F`, `0x20` | [data](#data-of-a-script) from a client to the server or another client, the same passed on | `0x3001`, `0x3002` | reliable delivery, confirmation |

### Layouts of some packets

What the client's handler `0x300DB0` takes for these. All values are 4-byte `int`s, low byte first, unless noted, and each packet starts with its id. Fed by hand, all of them did what the table says (observed, see [Simulating other drivers](two-clients.md#simulating-other-drivers)).

| Id | Content after the id |
| -- | -------------------- |
| `0x18` | entity id, size `708`, setup record |
| `0x19` | entity id |
| `0x1B` | client id, size `464`, login data |
| `0x1C` | client id |
| `0x1E` | client id (`-1` for the server), private, text ending with `0` |
| `0x29` | server tick, a byte `0`, a byte with the number of karts. Per kart: entity id, the sample's tick minus the server tick, a byte `0`, a byte with the size, the packed state. Then the entity ids of karts off the track, ended by `-1`. The packet marks every kart that is not in this list as on the track, also one without data. If the first byte isn't `0`, another `int` follows it (read). A tick is 30 ms of network time |
| `0x2D` | client id, reason |
| `0x33` | kind, sub kind, content ([Session messages](#session-messages)) |

Sizes and content of three messages of kind `9`:

| Sub | Content |
| --- | ------- |
| 1 | race number, session, heat, flags (bit 0: invalid), session time, lap time, split 1 and split 2 in s (`float`), a value not looked at, lap number |
| 3 | race number, session, heat, lap, number of the split, time in s (`float`) |
| 8 | race number |

### Delivery and log

- Kart data, clock, ping, `0x00`–`0x07`, `0x15`, `0x2C` and `0x2E` are sent once. Everything else goes through the reliable delivery, which sends again after 800 ms.
- A client that is silent for 100 s is dropped (observed), or 300 s while it loads (`0x306060`). What the others and the dropped player see: [two-drivers.md](two-drivers.md#when-a-driver-is-dropped).
- Closing the game window of a joined client sends no leave packet, so the server keeps the driver for those 100 s (observed). `0x2fe460` leaves properly: it sends the packet and closes the socket. Engine call 836 (`0x300090`) does this too, then raises event 44 and clears the client.
- A `max_ping` limit is checked every 20 s. After three warnings the client is banned.

**Packet log.** Setting `0x663B10` to `1` makes the engine record packets, except the kart data `0x28` and `0x29`. `0x663B14` is the number of records and `0x663B20` points to them. A record has 188 bytes: `+0x0` client (`0`), server (`1`), reliable delivery (`2`) or live feed (`5`), `+0x4` received (`0`) or sent (`1`), `+0x8` packet id, `+0xC` name, `+0x70` size, `+0x74` address of the other end (19 bytes: type `1` for IPv6 or `0` for IPv4, the address, then the port, high byte first; observed). The names from `0x16` to `0x1C` are off by two: they are an older list. The game never clears the log, so it grows as long as it is on. `[debug] netcode` in `global.ini` turns it on and draws a display of the traffic. With another client in the session, the log [crashed the game](two-drivers.md#traps) (observed).

## Event settings

The server has all settings of the event at `0x4101F0`, 536 bytes:

| Offset | Content | Offset | Content |
| ------ | ------- | ------ | ------- |
| `0x000` | name, 100 bytes | `0x1C8` | no polls during races |
| `0x064`, `0x084`, `0x0A4` | track, layout, track paint, 32 bytes each | `0x1CC` | session mode |
| `0x0C4`, `0x128` | categories, allowed karts, 100 bytes each | `0x1D0` | quick race |
| `0x190`, `0x194` | dynamic surface off, persistent | `0x1D4`, `0x1D8`, `0x1DC` | practice, qualify, warmup length |
| `0x198`, `0x19C` | realistic weather, conditions | `0x1E0` | drivers per series |
| `0x1A0` | track condition (`float`) | `0x1E4`, `0x1E8` | warmup lap, start |
| `0x1A4` | temperature in °C (`int`, observed) | `0x1EC`, `0x1F0`, `0x1F4` | heats, second chance, prefinal length |
| `0x1A8`, `0x1AC` | wind direction, speed | `0x1F8`, `0x1FC` | race length, in laps |
| `0x1B0`, `0x1B4`, `0x1B8` | cockpit only, no aids, limited tyre sets | `0x200`, `0x204`, `0x208` | race-over length, force start, grid edit |
| `0x1BC`, `0x1C0`, `0x1C4` | fixed setup, allowed changes (bits: fuel, tyres, final ratio), no tucking | `0x20C`, `0x210`, `0x214` | challenge type, tries, time |

The client gets only a part, 336 bytes in another order (packed by `0x97f10`, call 829). On a remote server this copy is the only one, so a script should read it:

| Address | Content | Address | Content |
| ------- | ------- | ------- | ------- |
| `0x67B900`, `0x67B920`, `0x67B940` | track, layout, track paint | `0x67BA3C` | limited tyre sets |
| `0x67B960`, `0x67B9C4` | categories, allowed karts | `0x67BA40`, `0x67BA44` | fixed setup, allowed changes |
| `0x67BA2C`, `0x67BA30` | dynamic surface off, realistic weather | `0x67BA48` | no tucking |
| `0x67BA34`, `0x67BA38` | cockpit only, no aids | `0x67BA4C` | session mode |

A script that changes what the player sees or does should respect `0x67BA34`, `0x67BA38` and `0x67BA48`.

### What the game makes of the settings

Event 5 (`0xa8de0`) turns them into the [event struct](sessions.md#event-struct), and checks next to nothing: 772 (`0x309e90`) copies any 536 bytes (read).

| Setting | What the game does |
| ------- | ------------------ |
| name | copied up to a zero, so it needs one within its 100 bytes |
| session mode `0x1CC` | `1` and `2` race event, `0` and `3` testing day, `4` challenge. A testing day ignores lengths and start |
| length in minutes | × 60,000 in 32 bits, which more than 35,791 minutes overflow |
| in laps `0x1FC` set | race and prefinal are laps. A prefinal of `-1` gets race ÷ 1.5, rounded up (observed: 6 laps gave 4); other negative ones count as `0` |
| in laps `0` | the race is a share of the usual distance, at least one lap. The prefinal is always laps ÷ 1.5, rounded up, whatever its setting says |
| quick race `0x1D0` | practice, warmup and prefinal are `0`, whatever their settings say (observed) |
| start `0x1E8` | `0` by the kart's category, `1` standing, `2` rolling |
| drivers per series `0x1E0` | `0` gives 36. With more drivers, the timed sessions have two groups |
| race-over length `0x200` | `0` or less gives 3 |
| heats, second chance | always `0` |

An event whose sessions all have the length `0` has nothing to start (read).

## What the server checks

So that a hook does not get a player dropped, it has to leave these alone:

- **Game data, when a client enters.** Checksums of the track and of every kart and bodywork the event allows. The client compares them first, with the server's records (`0x87260`). On a difference it leaves by itself with engine call 870, which gives reason 7. Only then does the server compare the totals in game event 9 (`0xa39d0`). The `data_mismatch` screen lists what differs. For a **missing** kart or bodywork that the client found itself, the list can name the wrong item. What counts, and the codes: [content-files.md](content-files.md#matching-between-players).
- **Who may enter.** License, whitelist and blacklist, rating, category, race already started.
- **Rights.** Each command needs its privilege level on the server, whatever the client shows.
- **Ping and silence**, see [Packets](#packets).
- **Input.** After 300 s without input the client reports the player as away (call 837), and the server notes it in the session's entry at `0x154`. Before a race (session state `256`, `0x134830`), an away player's kart in the pit does not hold up the start. But it can be disqualified for a jump start there, even in the pit (observed). See [sessions.md](sessions.md#race-step-by-step). The time comes from the engine's input update (`0x663618`, read with call 714), so controls that a hook sets through the engine dispatcher do not count as input (inferred).

What was **not** found in the server's tick (game events 6 and 7): a comparison of the reported pose with its own physics, or a correction sent back. The server puts the kart's collision body where the client says it is and times it there. What a hook does to its own kart is therefore seen by all others and counts in the results.

## Runtime check

Runtime check (2026-12-22, `release14`). The method:

- The probe started a test session on the test track, drove out, accelerated on the straight and went back to the pit. It read memory, traced and counted engine calls.
- It sent one chat message with 822 and recorded packets for 4.7 s through the packet log.
- Call 828 with three pointers instead of four closed the game.
- A second session drove one and a half laps while the last session message (`0x12393D8`) was read every 30 ms, used the pause for 3 s, and sent the admin command `4` with 839.

Observed:

- **States.** Client `7`, server `3`, one client allowed, no announcement, address family `21`. Call 828 gave `4`, 830 gave `11`, 831 gave `2`, and 856 for the player gave ping `0`.
- **Player list.** Empty; the player's own values were at `0x67ACE0`.
- **Tick.** `0xE07010` rose by 33 or 34 per second. 837 and 859 came 365 times each, once per tick. 857 did not come at all, as there was no remote kart.
- **Slot.** `0x858C` was `0`, `0x85A0` and `0x85B8` were `1` on track and `0` in the pit. The position and throttle in the slot matched the probe's own.
- **Server's copy.** The server's entry held the same kart 0.3 mm (x), 5.5 mm (y) and 0.1 mm (z) from the client's values, on a standing kart.
- **Event settings.** `0x4101F0` held temperature `20`, realistic weather `1` and mode `0`, at the offsets above. The client's copy held the track `krptest`, realistic weather `1` and mode `0`.
- **Pause.** 834 returned `0`, 835 gave `1`, and `0xE07010` and the kart's position stood still until 834 was called with `0`.
- **Admin command.** 839 with `4` was read by server event 17 (call 799) 40 ms later.
- **Session messages.** They came in the order `9`/`2` (time 53.186), `9`/`4`, `9`/`3`, `9`/`3`, `9`/`1`. The lap message had session time 107.268 and lap time 54.082, and 53.186 + 54.082 = 107.268. Each came with the plugin callback in the table; `9`/`2` with none.
- **Chat.** The message raised call 803 once, so the server got it. Call 841 did not come: the sender gets no copy.
- **Packets.** Clock and ping came about every 2 s, session messages (`0x33`) and surface blocks (`0x2A`, `0x2B`) through the reliable delivery.
- **Port.** `0x664248` was 54410. Another game on the PC held that port, and the session ran without a socket.

Not covered: two or three drivers at once (see [two-drivers.md](two-drivers.md)), the other admin commands (checked [later](#runtime-check-polls-and-admins-2026-12-23-release14)). A poll was checked [on a dedicated server](engine-calls.md#runtime-check-server-and-client-calls). Joining over UDP, chat to and from the server, rights and leaving were checked with two games, see [two-clients.md](two-clients.md#runtime-check-2026-12-22-release14).

## Runtime check: data of a script (2026-12-22, `release14`)

Two games as in [Repeating the setup](two-clients.md#repeating-the-setup), both without the hook, over UDP on `127.0.0.1`. The calls were made with the probe. The data was the game's own code from `0x300db0`, and what arrived was compared by its SHA-256.

- **Server to client.** 791 with 22 bytes, 790 with 1,000 and 1,372 bytes: event 43 made call 853 once for each. Kind, sub kind, size and data were right.
- **Client to server.** 840 with 22 and 1,000 bytes: event 20 made call 800 once for each, with the guest's client id 12. Kind, size and data were right.
- **Many at once.** 60 messages of 1,000 bytes in one frame, in each direction: 60 events, the last message last.
- **During a join.** The host sent a message of 777 bytes after its own session messages. A freshly started guest got to the pit as usual. The time of arrival is from a guest that left and connected again with `0x842d0`. That guest then stayed in client state `6`, but it did so without the messages too.
- Both games ran on, and the guest's state stayed `4` in call 828.

Not covered: data from a client to a dedicated server, whose code for this is the same (derived), a real connection with losses, and sizes above the limits. From a dedicated server to a client, see [the next check](#runtime-check-permission-for-scripts-2026-12-23-release14).

## Runtime check: permission for scripts (2026-12-23, `release14`)

`krp-server.exe --private` with the server hook, and a guest with the hook on the same PC, over `127.0.0.1`. The hook read the client state (`0xE07124`), the address family (`0xE06E40`), the server state and the maximum of clients in every frame.

- **Joining** began in state `2` or `3`, and the message of the server hook was there 0.17 to 0.24 s later. A guest without the hook joined the same server, drove and left as usual.
- **The message comes after the plugin callback `RaceEvent`**, by about 50 ms in the join whose times were compared, so a script that starts with the permission has missed that callback. The hook tells it of the open event itself. With a server hook changed to send 9 s late, the guest's script started in the pit and got the event, the session and the driver at once.
- **A refused join** (reason 1, code 2) and one without an answer (reason 5, after 5 s) went to state `1` with no event open.
- **A removal** with engine call 808, by a server script and by a player's host, left state `1` with the pit screen and the event still open.
- **An event restart** gave state `5` on `home/bike_choose` and `7` when the guest was back. In between, the hook never saw a state below `2`.
- **A replay file** has state `0`, also after a session in the same game.
- **A test session** had family `21` and one client at most. With the maximum set to 4 in memory, it counted as a session for others at once.

Not covered: a session opened from the game's own hosting screen, which announces itself when logged in.

## Runtime check: messages between scripts (2026-12-23, `release14`)

A dedicated server with the server hook, started with `--private`, and a guest on the same PC with the hook.

- **Both ways at once.** 100 messages of 864 bytes (name and data) in each direction, at most 16 KiB at once and 16 KiB per second: all arrived unchanged and in order, in about 4.6 s.
- **Too large.** The guest sent kind 1 with 1,001, 1,112 and 1,372 bytes through 840. With the check in front of `0x30A200` the server dropped them and went on. With 1,384 bytes that check wasn't reached and the server crashed: in the copy of `0x2FAD10`, or later through a destroyed stack. With a check in front of `0x2FA940` as well it went on. What the unchanged game does with 1,001 to 1,372 bytes was not tried.
- **The guest's side of it.** A packet that the check refuses is not confirmed, so everything the guest sends reliably after it should wait behind it (derived). He could still leave normally (observed).
- **Event restart.** The server got event 10 for the guest. After he had pressed Start again, messages worked in both directions.
- **Without a server hook.** In a session [hosted by another game](two-clients.md#repeating-the-setup) the guest's scripts stayed off, so nothing was sent.

## Runtime check: shared state and large messages (2026-12-23, `release14`)

A dedicated server with the server hook, started with `--private`, and a guest on the same PC with the hook.

- **Large messages.** Messages of 262,144 bytes went in both directions at once, in parts of 960 bytes, at 16 KiB per second each way. All arrived unchanged, one every 16.7 s. The guest drove two laps meanwhile, of 54.059 and 54.129 s, whose splits and times came as usual.
- **Small messages meanwhile.** 45 of another script in each direction took 52 ms to the guest and 35 ms to the server (median), at most 61 ms. That is from writing a script's command file to the line in the other side's log.
- **A script that crashes in between.** The server script crashed 5 s into its large message: its state was gone in the guest, and the large message of another script still arrived.
- **Versions.** A server hook and a hook from before this, each with a new other side: 100 messages of 800 bytes went both ways, a larger one gave an error, and there was no state.
- **Joining.** 20,000 bytes of state were there before the first message that the server script sent when it heard of the guest, 1.1 s after the pit screen. The same after an event restart.
- **Forged data.** A guest sent 300 beginnings of a message of 256 KiB, 250 parts, 220 other wrong packets, and 400 times in turn that a script had stopped and begun, all in one frame. The server's memory stayed at 61 MB, and messages still went both ways.
- **The clocks don't agree at first.** The server's clock `0x9A14BC` and the guest's network time `0xE0700C`, read from outside at the same moment: for the first seconds after joining the guest was 150 ms behind (median, at most 180 ms). Later, and after an event restart, they were equal or one tick of 30 ms apart. The copy of the server's clock in the game module, `0x562F80`, is one more tick behind. So scripts get no common time: right after a join it would be wrong, and on a real connection it [can be off as well](connection-quality.md#the-clock-matters-more-than-the-delay).

## Runtime check: event settings (2026-12-23, `release14`)

A dedicated server with `--private` on `krptest` and one guest on the same PC. A server script restarted the event with other settings (775, 772), and the probe read the guest's copy after he had come back.

| Set on the server | In the guest's game |
| ----------------- | ------------------- |
| a name; 7, 6 and 5 minutes; 4 and 5 laps; warm-up lap; rolling start | the same name at `0x5BC1A4`, the same numbers at `0x5BC1A0` + `0x68` to `0x80`, and `1` at `+0x88` and `+0x8C` |
| all four rules | `1` at `0x67BA34`, `0x67BA38`, `0x67BA3C` and `0x67BA48` |
| cockpit only and limited tyre sets; standing start without a warm-up lap | `1` only at `0x67BA34` and `0x67BA3C`; `0` at `+0x88` and `+0x8C` |
| cockpit only and no aids; start by category | `1` only at `0x67BA34` and `0x67BA38`; a rolling start for a KF1 kart |

A testing day took a name and a rule. A quick race with 4 minutes of qualifying and 3 laps kept a practice of 9 minutes in its settings and had none.

What the rules then do: limited tyre sets take away the garage's button for a new set ([observed](server-scripting.md#programme-and-results-2026-12-23-release14)). For the others see [camera.md](camera.md) and [input.md](input.md).

## Runtime check: polls and admins (2026-12-23, `release14`)

A dedicated server with `--private` and test scripts, and one guest on the same PC, both bound to `127.0.0.1`. The guest's orders and most of his polls were made with engine calls 838, 839, 832 and 862 in his game, the others by writing the line. One license, so there was never a second voter or admin.

| Check | Result |
| ----- | ------ |
| `!track reset` of a player without rights | the poll ran 15 s; one yes, approved, track reset ordered |
| The same, then percent `100` and an earlier start | ended in the same turn; for a kick poll the guest read "Yes: 1 No: 0; Rejected" and stayed |
| A poll to kick the guest himself, not stopped | approved with one yes; he left with reason 5 |
| Another poll within 60 s | refused: "Wait before starting a new poll" |
| Engine call 810 | call 831 in the guest's game gave `2` instead of `0`, call 850 gave 25 instead of 0 |
| Level `0` in the record, and `0x0E` with `0` | 831 gave `0`; 839 no longer came to the server |
| Level `2` and `0x0E` with `2` after that | 831 gave `2`, 850 still 25 |
| Joining with the admin password | an admin when the scripts heard of him; the right could be taken and given back |
| Orders 1 to 4, a kick, a ban, a restart | each was heard once. The session, the ban and the restart followed at once; what orders 2 and 3 did was not looked at |
| Restart | the connection kept its id and level 2 |
| Right after the restart, at the kart choice (client state `5`) | the server's entry was empty, and the record had state `2`, but the server took a poll, order 4 and a kick. Such a player's own vote doesn't count |
| Restart with settings that were all zeros, so without a track | the server crashed (`0xC0000005`). With its own settings it did not |

Not covered: more than one voter, a second admin, orders during a race, the admin's screens.

## Unknowns

- For [data of a script](#data-of-a-script): whether `bandwidth` changes how much fits.
- The fields of a remote kart marked as inferred. The smoothing was checked with a [simulated network](connection-quality.md), not over the internet.
- When a server mirrors another one (events 22 and 23, packets `0x06` and `0x07`), and what a "super server" does beyond collecting challenge results.
- What client state 4 is for.
- What the smoothing looks like to a player in motion. The [numbers](two-clients.md#smoothing) are known; only a person can judge the picture.
