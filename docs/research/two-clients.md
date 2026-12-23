# Two games in one local session

Findings for `release14` (the string returned by the function at `0x3be60`), from the unpacked executable with SHA-256 `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`, read from an offline export of its code, and from runtime checks: with two games on one PC, and with one game that was fed made-up drivers. Addresses are RVAs. "Observed" was seen in the running game, "derived" follows from several places in the code, "inferred" is a guess.

How the client and server work is in [network.md](network.md). This file covers how to check a script over a real network connection without a public server, and what a script can change for other players.

## What a script author can do with it

- **Test over UDP with one PC.** A second game can join the test session of a first one over `127.0.0.1`. Nothing is announced to the master server. See [Repeating the setup](#repeating-the-setup).
- **Only one driver at a time.** The server refuses a second driver with the same license, and all games on one Steam account have the same license. So the host's own driver has to leave before the second game joins.
- **What can be checked this way:** joining, refusal, chat, rights, commands, laps timed by a remote server, plugin callbacks after joining, leaving, a silent or stopped server.
- **Several drivers at once, in one game.** A script can hand the client made-up packets for other drivers in its own memory. That shows remote karts, player list, chat, callbacks and contacts as this client handles them. See [Simulating other drivers](#simulating-other-drivers).
- **What neither shows:** two real drivers at the same time, see [What the simulation can't prove](#what-the-simulation-cant-prove). What was seen with two drivers is in [two-drivers.md](two-drivers.md).
- **Stay harmless for others.** The server trusts most of what a client says about its own kart. See [Who decides what](#who-decides-what).

## Why nothing leaves the PC

The game has a single place that sends UDP packets (`sendto` in `0x2e6d50`), and it imports no function for TCP connections or HTTP. The way there leads through `0x2e6000` and, with a delay switched on for debugging, `0x2e6490`. These are all callers of `0x2e6000` (derived):

| Sender | Goes to | Sends only when | In this setup |
| ------ | ------- | --------------- | ------------- |
| Master server connection (`0x2fc6e0`, `0x2fd7f0`, `0x2fd950`) | master server | login state `0x663C60` is at least `2`. Only engine calls 878 (never called) and 879 (menu screens, `0x0dfba0` and `0x11a120`) start the login | state `0` |
| Host announcement (`0x303240`, `0x3034e0`, `0x309380`; `0x303530` queues data that `0x2fa4f0` sends) | master server | announce flag `0x9A14D0` is set. Only engine call 811 (`0x303680`) sets it | flag `0` |
| Host announcement in `0x30c700` | master server | server state `0x9954A4` is `2`, which nothing sets | state `3` |
| Server that mirrors another one (`0x308700`, `0x30c700`) | the other server | mirror flag `0x9A15A8` is set | flag `0` |
| Search in the local network (`0x2fdbc0`) | the local network | engine call 872 ran (server list screen, `0x0dda90`) | not called |
| Live feed and remote control (`0x306e90`, `0x3072b0`) | whoever connected to them | engine call 813 or 817 opened them (dedicated server only) | not called |
| Answers to single packets (`0x30bbe0`, `0x30c020`) | whoever asked, or the addresses named in the packet | a packet came | only the guest knows the port |
| Client | its server's address `0xE06EF0`, before that the two addresses it was given | connecting or connected | `127.0.0.1` |
| Server | connected clients | connected | `127.0.0.1` |

A test session (start modes 1 and 2, see [launch.md](launch.md)) calls neither 811, 872 nor 879. As a second safety the setup sets the number of master server addresses (`0x663C44`) to `0`; every loop that sends to the master server runs over that number.

What still happens, as at every start of the game:

- The game looks up the master server's host name (DNS), and Steam does its usual work. No game packet follows.
- The server's socket listens on all addresses of the PC, not only on `127.0.0.1`. Use the setup in a network you trust.
- A server whose maximum number of clients (`0x9A22A0`) is not `1` answers a search in the local network (`0x30bbe0`). The search asks ports 54410 to 54413 only. The setup uses another port and leaves the maximum at `1`.

**A dedicated server is no alternative.** Its start (`0x37dd0`) always ends with call 811, so it always announces itself, and it reports laps to the master server. Only a hook loaded by a launcher can stop that (observed). See [dedicated-server.md](dedicated-server.md).

## Repeating the setup

`<host>` and `<guest>` are any two names for the probe. The commands were run as written here.

1. Start the host in a test session: `probe.ps1 start -Name <host> -Track krptest -Minimized`.
2. Send the host:

   | Command | Purpose |
   | ------- | ------- |
   | `poke 0x663C44 i32 0` | no master server address |
   | `peek 0x9A14D0 i32`, `peek 0x663C60 i32` | must both be `0`, or stop here |
   | `poke 0x663B10 i32 1` | optional: record packets, see [Packet log](#packet-log) |
   | `call 0x2e61e0 44510 23` | open a UDP socket on port 44510. The result is its handle, `-1` if the port is taken |
   | `poke 0x9954B0 i32 <handle>` | make it the server's socket |
   | `call 0x2fe460` | the host's own driver leaves; the server keeps running |

3. Start the guest: `probe.ps1 start -Name <guest> -Track krptest -Minimized -Timeout 60 -Join '127.0.0.1:44510 -clientport 44511'`. It is in the pit after less than 3 s. Without `-clientport` it takes 54410.
4. Send the guest `poke 0x663C44 i32 0`.
5. At the end send the guest `call 0x2fe460`, so that it leaves, then stop the guest and the host.

Traps:

- **Ports.** Take two free ones below 49152. Windows hands out the higher ones to any program, and a port that is taken doesn't always give an error: another program held 54511, the guest opened it as well, and the server's answers went to the other program. The guest then ended with reason 5, no answer (observed).
- **An own port for the server is needed** because only the first game on a PC gets 54410; in others `0x9954B0` is `-1` (observed). Whether the setup also works with the test session's own socket on 54410 was not tried.
- **Closing the guest's window tells the server nothing.** The server keeps the driver as connected for 100 s. A guest that comes back from the same port in that time hangs while loading, in client state `6` (observed). Step 5 avoids that. If it happened, send the guest `call 0x2fe460` and then `call 0x842d0`.
- **Refused guest.** `probe.ps1 start` reports that it did not reach the pit, but the game keeps running. `call 0x842d0` makes it connect again as a driver (observed). After a [removal or a server stop](#what-a-client-notices) this did not work (observed; the client's old socket is then still open, derived): start the guest anew.
- **The guest's kart** is `kartid` under `[info]` in the `profile.ini` of the profile `krptest-<guest>` (observed). The probe's `-Kart` has no effect with `-Join`: its parameter file is read for a test session only.

### Commands for checks

| Send to | Command | Does |
| ------- | ------- | ---- |
| host | `poke 0xE066B4 i32 0` | turns chat on; it is off in a test session |
| guest | `engine 822 s:hello -1` | sends a chat message |
| host | `engine 803 out:4 out:4 out:256` | last message that reached the server: client id, private, text |
| host | `engine 802 s:hello -1` | sends a message from the server, to all clients or to one client id |
| host | `peek 0x9A26A0 i32` | the guest's client id |
| host | `engine 810 <client id>` | gives the client privilege level 2; the guest reads it with `engine 831 out:4` |
| host | `engine 808 <client id> 0` | removes the client; `1` also bans it |
| host | `poke 0x9A22A0 i32 4` | makes room for a second client, to see a refusal for the license; put `1` back afterwards |
| host | `engine 771` | stops the server |
| host | `poke 0x663BDC i32 1` | stops the host's whole network tick, so the guest has a silent server; `0` goes on |
| guest | `engine 828 out:4 out:4 out:4 out:4` | state, reason, part and code of the client |

### Packet log

[network.md](network.md#packets) describes the log (switch `0x663B10`, count `0x663B14`, records at `0x663B20`). The other end's address is at `+0x74` of a record, 19 bytes: a type (`1` IPv6, `0` IPv4), then 16 or 4 bytes of address, then the port, high byte first. `127.0.0.1` stands there as the IPv6 address `::ffff:127.0.0.1`. The field means nothing for the connection through memory. The log never holds kart data (`0x28`, `0x29`), so it can't show their destination; they go to the same address as the client's other packets (derived).

## One license, one driver

Server event 8 (`0xa01f0`) compares a new driver's license id with all its entries, spectators included (`0x4104C0`, 13,872 bytes each, id at `+0x1C0`):

| The entry with that license | Result |
| --------------------------- | ------ |
| is connected (state `0`) | refused, code 2 "license already in use" (observed) |
| has left (state `1`), same kart | gets its old entry and race number back (observed) |
| has left, other kart | gets a new entry (observed) |
| was dropped for wrong game data (state `2`) | refused, code 3 |

The license id comes from the Steam account that owns the game, so with Steam Family Sharing it is the lender's (derived). The server keeps the entry of a driver who left for the rest of the session.

If the wished race number is taken, the server draws a random one from 2 to 998 (`0x1309a0`); an entry that has left still holds its number (observed). A session takes at most 50 drivers, those who left included.

## Who decides what

### Each client decides itself

The server uses these values as they come. For the kart and its setup it only checks that the kart belongs to the client that sends it.

| What | How it travels |
| ---- | -------------- |
| Own kart: pose, speeds, inputs, engine, gear, wheel slip | every 30 ms (`0x28`), passed on to the others |
| Own kart's setup as others see it | `0x1A` |
| Own changes to the track surface (rubber, marbles, wetness, deformation; see [physics-worlds.md](physics-worlds.md)) | `0x2A`, one sweep over the surface every 6 s (`0x2ff150`). Server event 19 (`0xb2a30`) writes the blocks into the server's own surface, and `0x308800` sends its changes to all clients as `0x2B` |
| Tyre wear of its sets, challenge results | `0x1F`, server event 20 (`0xb2b30`) |
| Name, look, wished race number | login data; a whitelist can replace name, race number and kart |
| What it watches | with the kart in `0x28`, set by call 837; the server sends the karts near that point first |
| Whether the player is away | `0x3A` |

**Collisions.** No packet carries a collision (derived). Each client moves bodies for the other karts to where the network data puts them, and works out only what a contact does to its own kart: a simulated kart pushed the own one away and was itself back on its network path within about 0.5 s (observed, see [Contacts](#contacts)). The server has bodies of its own for its contact log, and sends no result back (derived). Two players can therefore see the same contact differently (derived). With two games on one PC they agreed, see [two-drivers.md](two-drivers.md#contact-between-two-karts).

### The server decides

- Who enters, the race number, and which session runs in which state
- Laps, splits, speed trap and cuts, from the wheel positions the clients report (`0x1316d0`)
- Penalties and the classification
- Weather, setup rules and privilege levels

### The server checks

The client in the server's own process passes the checks of rights and of chat.

| What | Rule |
| ---- | ---- |
| Entry | password, free place, license, whitelist, blacklist, rating, category, kart |
| Game data | checksums (event 9, `0xa39d0`) |
| Chat | dropped when chat is off (`0xE066B4`), except from privilege level 2 |
| Kick (`0x30`), commands (`0x34`) | privilege level 1 or higher |
| Restart (`0x32`) | privilege level 2 |
| Polls | one at a time, 60 s apart |
| Ping, if the server has a limit | every 20 s; three warnings, then a ban |
| Silence | dropped after 100 s (observed), or 300 s while loading (`0x306060`) |

### The server only passes on

- Private chat, and data one client sends to another (`0x1F` with a target)

A comparison of a reported pose or speed with the server's own physics was not found, nor a correction sent back.

### Rules for harmless scripts

Because of this, what a script does to the player's own kart is real for everyone else in the session.

- **Change physics, pose, speed or fuel only when alone.** Use the game's own test, the function `0x309a20` ([network.md](network.md#alone-or-online)). In a joined session it gives `0`, also when nobody else is there (observed). In this setup it still gives `1` in the host while the guest is in, because the maximum of clients stays `1` (observed); a player's own session with others has a higher maximum.
- **Leave the track surface alone in a session with others.** The client's changes end up on everybody's track.
- **Reading, drawing and sound stay in the own game** (derived: no packet carries them).
- **Don't send much.** Chat, commands and polls reach every player.
- **Trust the server's times.** Laps, splits and the classification come from the server; values computed from a remote kart's pose are estimates.

## What a client notices

| What happens | Client state `0xE07124` | Engine call 828 | Screen and kart |
| ------------ | ----------------------- | --------------- | -------- |
| Refused | `1` | the reason and the code | not there yet; the `connection` screen shows the reason |
| Removed with 808 | `1` | all `0`; the reason is at `0x1239F24` (`4`) | the screen stays, the kart stands still |
| Server stopped with 771 | `1` | all `0` | the screen stays, the kart stands still, no plugin callback |
| Server silent for 150 s | stays `7` | as before | the kart drives on, the picture shows nothing of it, no plugin callback |
| Host's window closed | still `7` after 1.5 s | as before | nothing told |

All observed, except the text on the `connection` screen (see [network.md](network.md#why-a-connection-ends)).

- **State `1` ends the client's tick** (`0x302450`), and with it the kart's physics. The player can still go to the pit and close the game (observed). The reason also comes with game events 33 and 38, which only write a chat line (`0x846f0`, `0x84ac0`).
- **A silent server is not noticed.** No time limit was found in the client's code once it is connected (`0x302450`, `0x301ea0`, `0x2ff640`); the 5 s limit applies while connecting only. So state `7` doesn't tell a script that the server is still there. It can watch whether something from the server still arrives, such as new session messages (inferred).
- **When the server's tick goes on after a pause,** its clock is behind. The client then holds its network time `0xE0700C` until the server has caught up, which takes about as long as the pause was. The kart drives on, but its pose at the server is invalid (entry `+0x224` = `0`) for that time and becomes valid when the server's clock reaches the client's (observed, for pauses of 150 s and 12 s in a row).

## Simulating other drivers

The client hands every packet, once decrypted, to one function: `0x300DB0`. A script that calls it with buffers of its own gets the same result as a packet from the server, without a server, a license or a socket being involved. Use it **only alone, in a test session**.

What it needs is code in the game that runs in every frame. The probe's commands alone are too slow for it, since kart data has to come every 30 ms.

### Recipe

1. Start a test session. Check that `0x9A14D0` and `0x663C60` are `0`, and set `0x663C44` to `0`.
2. Replace the client's callback pointer `0x12393D0` (normally `0x16F970`) with an own function `(int index, int64 a, int64 b)` that calls the old one. Feed the packets when the index is `19`: this comes once per frame, after the client has received its packets and before its ticks (read).
3. The handler's only argument points to a reader: pointer to the packet, then the `int`s size, size, and `0` for the read position. The packets' layouts are in [network.md](network.md#layouts-of-some-packets).
4. Add a driver. Take a free client id, entity id and race number; the check used 21, 11 and 77.

   | Packet | Content |
   | ------ | ------- |
   | `0x18` | the entity, with the own slot's setup record (`+0x9BF8`, 708 bytes) |
   | `0x1B` | the client, with a copy of the own login data (`0xE07558`, 464 bytes): change name, race number, entity id and kart, and clear the license ids |
   | `0x1C` | the client has finished loading |
   | `0x33`, `9`/`9` | the entry joins the running session. Without it, `RaceClassification` still counts the driver, but his record has race number `0` and no values (observed) |

5. Drive it. Every 30 ms send `0x29` with the kart's state. Fill a [512 struct](vehicle.md#the-512-struct) (a copy of the own kart's, with new matrix, velocity and inputs), and let the game encode it: `0x28280(bits, struct)` writes 788 bytes, then `0x1C4B00(0xE0FD54, int* size, out, bits)` packs them, to 55 bytes for a standing kart. A sample's time is a multiple of 30 ms of the network time `0xE0700C`; make it older to imitate a slow connection.
6. Take it off the track with its entity id in the second list of `0x29`, and stop sending its state. Remove the driver with `0x2D`. `0x33` `9`/`8` removes its entry.
7. Put the old pointer back.

To see the karts, use the screen `mtrackm`: `call 0x11a5d0 s:mtrackm 1` in the pit, and `call 0x124b00 0 7 0 0` to go back. The test session's own screen `mtrack` draws only the player's kart (observed).

### What the simulation can't prove

It runs the client's real code from the decrypted packet on. Everything before that is made up:

- the server's side: in which order and when it really sends these packets, how it thins out kart data when the bandwidth is short (now [measured](network.md#which-karts-the-server-sends)), and its contact log;
- how late and how irregular packets are on a real connection, and whether the clocks of client and server drift;
- what the other player sees of a contact;
- admission: license, passwords, checksums;
- how it feels to race someone.

## What the client does with other drivers

From the [runtime check with simulated drivers](#runtime-check-simulated-drivers-2026-12-22-release14); everything here was observed there unless marked.

### Joining and leaving

| Moment | What happens |
| ------ | ------------ |
| Driver joins, player on the track | `RaceAddEntry` once, player list entry, kart slot in use. The slot has a body (`0x8598`) and the id strings, but **no models**: all handles from `+0x198` are `0`, and `0x8290` is `2`. Until the player goes to the pit the other kart is solid but invisible |
| Player goes to the pit | the models are there within 2 s |
| Driver joins, player in the pit | models at once. The game stands still for 0.6 to 1 s per driver, also when the same kart is already loaded |
| Kart data comes | `0x85B8` becomes `1`. `0x85A0` is `1` already, before any data |
| Kart goes off the track | gone from `RaceTrackPosition` at once, `0x85B8` is `0`. `0x85A0` was still `1` here: every `0x29` sets it for all karts that are not in its list, and the test session's own server goes on sending `0x29` without the simulated kart. A real server would list it each time (inferred) |
| Kart data stops | the kart drives on for 800 ms after the newest sample, then `0x85B8` and the live block are `0`. `0x85A0` stays `1`: **test `0x85B8`** before you use a pose |
| Driver leaves (`0x2D`) | player list entry cleared; `0x8590`, `0x8594` and `0x8598` are `0`. The slot stays in use, and so do its models. **No plugin callback** |
| Entry removed (`9`/`8`) | `RaceRemoveEntry`; slot `+0x8` becomes `1`, the slot stays |
| Later, once the [instant replay](replays.md) no longer reaches back to the driver's last moment | models and slot are freed: engine call 395, in the same frame or 30 ms later 528 with the slot's `0x9EBC`, then the slot is `0`. **No plugin callback.** With about ten karts it took 262 s in one run and 72 s in another. The replay's memory is fixed in size, and [how fast it fills](replays.md#recording) depends on the karts and their smoke. So don't rely on a time: the kart can go once his last moment lies before the start that `0x155ae0(&start, &end)` returns |
| Same race number joins again before that | gets its old slot back, with a new body; `RaceAddEntry` again |

A real server sends `9`/`8` right after a driver left only if he has no result (`0x131090`, read). So a script that waits for `RaceRemoveEntry` misses drivers who have done a lap: watch `0x8590` or the player list instead.

A spectator gets a player list entry with slot `0` and no `RaceAddEntry`.

### Smoothing

The game shows a remote kart where it should be **now**, not in the past: it extrapolates over the whole age of the newest sample. The switch `0x664244` would make it lag instead; the game sets it to `0` at its start (`0x1A8E00`, read).

Drawn position minus true position, along the driving direction; a kart at 15 m/s in a straight line unless noted:

| Data | Mean | Range |
| ---- | ---- | ----- |
| 20 ms old on average | +0.023 m | 0.015 to 0.032 |
| 80 ms old | +0.024 m | 0.015 to 0.058 |
| 170 ms old | +0.023 m | |
| 60 ms delay plus 0 to 60 ms at random | +0.023 m | |
| 60 ms delay, every third sample missing | +0.029 m | 0.015 to 0.157 |
| 80 ms old, circle of 12 m radius at 8 m/s | 0.029 m apart, 0.06° turned | |
| 60 ms delay, braking at 8 m/s² | up to about +0.10 m | |
| 60 ms delay, stops dead from 15 m/s (impossible for a real kart) | overshoots by 1.32 m, swings back to −1.24 m, still after 0.8 s | |
| 60 ms delay, `0x664244` set to `1` | −0.095 m | |
| 150 ms delay, `0x664244` set to `1` | −0.127 m | |

So steady driving is shown to within a few centimetres whatever the delay, and errors come from changes of speed that the client can't know yet. The slot's pose is that of the physics body, which follows the network pose within about 3 cm; when a kart jumped from rest to 4 m/s, the body was up to 0.28 m behind for 0.3 s. The same with two games and a relay that delays and drops packets: [connection-quality.md](connection-quality.md).

### Contacts

- **The own kart is pushed, the other one is not.** A remote kart that drove into the standing own kart at 4 m/s set it moving at 4.5 m/s within 0.2 s; at 15 m/s, at 17.1 m/s. In the 4 m/s hit the remote body slowed to 2.7 m/s and fell at most 0.09 m behind; in the 15 m/s hit it slowed to 10 m/s and fell 0.34 m behind. Both times it was back on its path within about 0.5 s.
- **Records.** The contact has kinds `0x1000` and `0x4000`. The [hit record](physics-worlds.md#hit-records) reads `6` against `7` with the closing speed (−3.998 and −14.970). The replay gets its marker with both race numbers (engine calls 913 and 914).
- **Two remote karts drive through each other**, but a hit record of `7` against `7` is written all the same.
- **Switching contacts off** works, but only with the bits of both karts: see [Collision bits](physics-worlds.md#collision-bits).

### Chat

On `mtrackm`: a public message shows as `SimOne: hello everyone` with the name in its colour, a private one as `[SimOne]: secret hello` in grey, one from the server without a name in red. On `mtrack` nothing shows, though the message is stored.

### Cost

Frame time without a frame limit, with four games running on the PC:

| Remote karts | Mean | Median |
| ------------ | ---- | ------ |
| 0 | 1.08 ms | 1.01 ms |
| 5 | 1.80 ms | 1.75 ms |
| 10 | 2.84 ms | 2.76 ms |

About 0.2 ms per kart, including the time the test DLL took to make up the data. With one and with two karts nothing was measurable; whether those were in view was not checked.

## Runtime check: simulated drivers (2026-12-22, `release14`)

Method: one game from the probe in a test session on `krptest`, own kart `c_kf1`, and a DLL that followed the [recipe](#recipe). It fed up to ten drivers and a spectator. It logged the drawn pose of a kart in every frame beside the pose it had made up for the same network time. Screenshots showed karts, name tags, chat and swapped looks. No second license and no server check was involved, and the own server knew nothing of these drivers.

Observed, besides the section above:

- **Player list entry** of the first driver: client id, name, `+0x28` = `1` after `0x1C`, `+0x2C` = `0`, `+0x30` = `2`, name colour.
- **Name tags** show place and name, for example `2 | SimOne`.
- **`RaceTrackPosition`** had one entry per kart on the track, in the order of the slots. **`RaceVehicleData`** stayed with the player's own kart.
- **Made-up laps** of 54.000 s for the other driver and 55.500 s for the player gave `RaceSplit` and `RaceLap`, the order 77, 2 and a gap of `1500` ms in `RaceClassification`.
- **An own camera** at engine call 177 followed the remote kart.
- **Swapped looks:** helmet, and the whole look of another kart, see [live-swaps.md](live-swaps.md#the-whole-look-0x737f0-and-0x64380).

- **A driver who left** at 445.7 s with his entry removed: `RaceRemoveEntry` at once, slot unchanged until 707.3 s, then freed within one second. The replay's start had by then moved past the time he left.

A second check with a DLL written from scratch after the [packet layouts](network.md#layouts-of-some-packets) repeated the main points with other ids and speeds:

- **Drawn position** at 12 m/s: +0.018 m with data 21 ms old and +0.017 m with data 141 ms old; −0.089 m with `0x664244` set to `1`. `0x85B8` went to `0` when the newest sample was 804 ms old.
- **Contact** at 5 m/s: the own kart reached 5.7 m/s. The [collision bits](physics-worlds.md#collision-bits) were tried in all four combinations.
- **Chat**, models after going to the pit, `RaceSplit`, `RaceLap`, `RaceRemoveEntry` and the freed slot came as described.
- **Counter-checks:** `0x1C`, `0x1E`, `0x2D`, `0x19` and `0x29` for a client or entity that was never added changed nothing. Neither did `0x18` alone. A chat message from a driver who had left was dropped.

Not covered: polls, remote karts in the rain or on another track, more than ten karts, a slot table that is full, a remote driver changing the kart, sound (nobody listened).

## Runtime check (2026-12-22, `release14`)

Method: two games from the probe on the test track, with the setup above. The setup was done from scratch three times, the last time in a separate check that repeated all of it. Memory was read in both games, and packets and engine calls were recorded.

Observed, traffic:

- **Only this PC.** In 3,671 records of the host from two runs, every packet over the network went to or came from the guest's port on `127.0.0.1`; the others belong to the host's connection through memory. No record came from the master server connection or the server list.
- **The guest** sent to the host's port on `127.0.0.1`. While it asks for a connection, it also sends each request to its unset second server address, `0.0.0.0:54410`. Windows refuses that address with error 10049 (tried with a small program of its own).
- **No announcement.** Calls 811, 872, 878 and 879 never came in the host, from its start on. The announce flag and the login state stayed `0` to the end. Windows listed only the two chosen UDP ports for the two games, and no TCP connection.

Observed, session:

- **Refusal.** With the host's own driver still in, the guest got reason 2 (server full). With the maximum of clients raised to 4, so that only the license could decide, it got reason 1, code 2.
- **Joining.** After the host's driver had left, the guest reached client state `7`. `0xE06E40` was `0` in the guest, not `23`, and `21` in the host.
- **Player list.** Empty in the guest: it does not hold the player himself, and nobody else was there.
- **Own slot.** Slot 1 was the guest's own kart (`0x858C` = `0`), with entity id 1.
- **Pose.** The host's copy of the kart followed the guest's slot: 6 to 8 cm apart on average over a lap at 11 m/s, compared at the same network time. Both were read every 100 ms and interpolated, so part of this is the measurement.
- **Timing.** `RaceSpeed`, `RunSplit`, `RaceSplit`, `RunLap` and `RaceLap` came in the guest, from laps timed by the host (54.070 s, splits 17.337 s and 31.140 s).
- **Chat, guest to host.** Call 822 returned `0` both times. With chat off the message did not reach call 803; with chat on it did, with the guest's client id.
- **Chat, host to guest.** A message sent with 802 raised call 841 in the guest.
- **Rights.** Command `4` (`engine 839 4 0 0`) was ignored at privilege level 0. After 810 the guest read level 2, and the same command reached the host's call 799.
- **Alone.** In the guest `0x309a20` gave `0` and call 834 refused the pause with `1`.
- **Pit.** Going to the pit cleared the kart's valid flag in the host's entry (`+0x224`).

Observed, callbacks in the guest when a second driver is in the entry list. The first driver had driven a lap and left; the guest came back with another kart and so as a second entry:

- **On joining:** `RaceAddEntry` three times, `RaceCommunication` twice, and `RaceLap` for the best lap of the driver who had left.
- **`RaceClassification`** had two entries. The driver who left stays listed with his best lap. The guest had no lap yet, and his gap (`+0x18`) was minus the leader's best time. `+0x24` was `1` in the pit and `0` on track.
- **`RaceTrackPosition`** had only the kart on track.

Not covered: two drivers connected at once (see [two-drivers.md](two-drivers.md)), polls, ping limits. A ban was checked [later](network.md#bans). A password and private chat from the server were checked with a [dedicated server](dedicated-server.md#joining-it).

## Unknowns

What needed two drivers was checked in [two-drivers.md](two-drivers.md); its [unknowns](two-drivers.md#unknowns) list what is left.
