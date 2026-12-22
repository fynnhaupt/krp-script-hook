# Two games in one local session

Findings for `release14` (the string returned by the function at `0x3be60`), from the unpacked executable with SHA-256 `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`, read from an offline export of its code, and from runtime checks with two games on one PC. Addresses are RVAs. "Observed" was seen in the running game, "derived" follows from several places in the code, "inferred" is a guess.

How the client and server work is in [network.md](network.md). This file covers how to check a script over a real network connection without a public server, and what a script can change for other players.

## What a script author can do with it

- **Test over UDP with one PC.** A second game can join the test session of a first one over `127.0.0.1`. Nothing is announced to the master server. See [Repeating the setup](#repeating-the-setup).
- **Only one driver at a time.** The server refuses a second driver with the same license, and all games on one Steam account have the same license. So the host's own driver has to leave before the second game joins.
- **What can be checked this way:** joining, refusal, chat, rights, commands, laps timed by a remote server, plugin callbacks after joining, leaving, a silent or stopped server.
- **What can't:** anything that needs two drivers at once, such as remote karts and collisions. That takes two people who each own the game.
- **Stay harmless for others.** The server trusts most of what a client says about its own kart. See [Who decides what](#who-decides-what).

## Why nothing leaves the PC

The game has a single place that sends UDP packets (`sendto` in `0x2e6d50`), reached only through `0x2e6000` and, with a delay switched on for debugging, `0x2e6490`. All callers of `0x2e6000` were read (derived):

| Sender | Goes to | Sends only when | In this setup |
| ------ | ------- | --------------- | ------------- |
| Master server connection (`0x2fc6e0`, `0x2fd7f0`, `0x2fd950`) | master server | login state `0x663C60` is at least `2`. Engine calls 878 (never called) and 879 (menu screens, `0x0dfba0` and `0x11a120`) start the login | state `0` |
| Host announcement (`0x303240`, `0x3034e0`, `0x303530`, `0x309380`) | master server | announce flag `0x9A14D0` is set. Only engine call 811 (`0x303680`) sets it | flag `0` |
| Server that mirrors another one (`0x308700`, part of `0x30c700`) | the other server | mirror flag `0x9A15A8` is set | not set by a test session |
| Search in the local network (`0x2fdbc0`) | the local network | engine call 872 ran (server list screen, `0x0dda90`) | not called |
| Answer to a ping (`0x30c020`) | whoever asked | someone asked | nobody knows the port |
| Client | its server's address `0xE06EF0` | connecting or connected | `127.0.0.1` |
| Server | connected clients | connected | `127.0.0.1` |

A test session (start modes 1 and 2, see [launch.md](launch.md)) calls neither 811, 872 nor 879. As a second safety the setup sets the number of master server addresses (`0x663C44`) to `0`; every loop that sends to the master server runs over that number.

What still happens, as at every start of the game:

- The game looks up the master server's host name (DNS), and Steam does its usual work. No game packet follows.
- The server's socket listens on all addresses of the PC, not only on `127.0.0.1`. Use the setup in a network you trust.
- A server whose maximum number of clients (`0x9A22A0`) is not `1` answers a search in the local network (`0x30bbe0`). The search asks ports 54410 to 54413 only. The setup uses another port and leaves the maximum at `1`.

**A dedicated server is no alternative.** Its start (`0x37dd0`) always ends with call 811, so it always announces itself. It was not started.

## Repeating the setup

`<host>` and `<guest>` are any two names for the probe. The profile's `[info] kartid` picks the guest's kart (observed); the probe's `-Kart` had no effect together with `-Join`.

1. Start the host in a test session: `probe.ps1 start -Name <host> -Track krptest -Minimized`.
2. Send the host:

   | Command | Purpose |
   | ------- | ------- |
   | `poke 0x663C44 i32 0` | no master server address |
   | `peek 0x9A14D0 i32`, `peek 0x663C60 i32` | must both be `0`, or stop here |
   | `poke 0x663B10 i32 1` | optional: record packets, see [Packet log](#packet-log) |
   | `call 0x2e61e0 54510 23` | open a UDP socket on port 54510; returns its handle |
   | `poke 0x9954B0 i32 <handle>` | the server's socket |
   | `poke 0x9954B4 i16 -11026` | the server's port (54510 as a signed value) |
   | `call 0x2fe460` | the host's own driver leaves; the server keeps running |

3. Start the guest: `probe.ps1 start -Name <guest> -Track krptest -Minimized -Timeout 60 -Join '127.0.0.1:54510 -clientport 54511'`. It reached the pit after 2.6 s. The guest needs its own `-clientport`, or it takes 54410.
4. Send the guest `poke 0x663C44 i32 0`.
5. Stop the guest first, then the host.

An own port is needed because only the first game on a PC gets 54410; in others `0x9954B0` is `-1` (observed). Whether the setup also works with the test session's own socket on 54410 was not tried.

If the guest is refused, `probe.ps1 start` reports that it did not reach the pit, but the game keeps running. `call 0x842d0` makes it connect again as a driver.

Useful for checks, on the host:

| Call | Function | Purpose |
| ---- | -------- | ------- |
| 771 | | stop the server |
| 802 | `0x309c00 (text, client id or -1)` | chat message from the server |
| 803 | | last chat message: `0xE066B8` valid, `0xE066BC` client id, `0xE066C0` private, `0xE066C4` text |
| 808 | `0x304170 (client id, ban)` | remove a client |
| 810 | `0x304190 (client id)` | give a client privilege level 2 |

Setting the host's `0x663BDC` to `1` stops its whole network tick: the guest then has a silent server.

### Packet log

[network.md](network.md#packets) describes the log (switch `0x663B10`, count `0x663B14`, records at `0x663B20`). The other end's address is at `+0x74` of a record, 19 bytes: a type (`1` IPv6, `0` IPv4), then 16 or 4 bytes of address, then the port, high byte first. It means nothing for the connection through memory. The log never holds kart data (`0x28`, `0x29`), so it can't show their destination; they go to the same address as the client's other packets (derived).

## One license, one driver

Server event 8 (`0xa01f0`) compares a new driver's license id with all its entries (`0x4104C0`, 13,872 bytes each, id at `+0x1C0`) and with the spectators:

| The entry with that license | Result |
| --------------------------- | ------ |
| is connected (state `0`) | refused, code 2 "license already in use" (observed) |
| has left (state `1`), same kart | gets its old entry and race number back (observed) |
| has left, other kart | gets a new entry (observed) |
| was dropped for wrong game data (state `2`) | refused, code 3 |

The license id comes from the Steam account that owns the game, so with Steam Family Sharing it is the lender's (derived). The server keeps the entry of a driver who left for the rest of the session.

If the wished race number is taken, the server draws a random one from 2 to 998 (`0x1309a0`); an entry that has left still holds its number (observed). A server has room for 50 entries.

## Who decides what

### Each client decides itself

The server uses these values as they come. It only checks that a kart belongs to the client that sends it.

| What | How it travels |
| ---- | -------------- |
| Own kart: pose, speeds, inputs, engine, gear, wheel slip | every 30 ms (`0x28`), passed on to the others |
| Own kart's setup as others see it | `0x1A` |
| Own changes to the track surface (rubber, marbles, wetness, deformation; see [physics-worlds.md](physics-worlds.md)) | `0x2A`, one sweep over the surface every 6 s (`0x2ff150`). Server event 19 (`0xb2a30`) writes the blocks into its own surface and passes them on as `0x2B` |
| Tyre wear of its sets, challenge results | `0x1F`, server event 20 (`0xb2b30`) |
| Name, look, wished race number | login data |
| What it watches | with the kart in `0x28`, set by call 837; the server sends the karts near that point first |
| Whether the player is away | `0x3A` |

**Collisions (derived).** No packet carries a collision. Each client moves bodies for the other karts to where the network data puts them, and works out only what a contact does to its own kart. The server has bodies of its own for its contact log, and sends no result back. Two players can therefore see the same contact differently.

### The server decides

- Who enters, the race number, and which session runs in which state
- Laps, splits, speed trap and cuts, from the wheel positions the clients report (`0x1316d0`)
- Penalties and the classification
- Weather, setup rules and privilege levels

### The server checks

| What | Rule |
| ---- | ---- |
| Entry | license, whitelist, blacklist, rating, category, kart |
| Game data | checksums (event 9, `0xa39d0`) |
| Chat | dropped when chat is off (`0xE066B4`), except from privilege level 2 or the server's own process |
| Kick (`0x30`), commands (`0x34`) | privilege level 1 or higher |
| Restart (`0x32`) | privilege level 2 |
| Polls | one at a time, 60 s apart |
| Ping | every 20 s; three warnings, then a ban |
| Silence | dropped after 100 s, or 300 s while loading (`0x306060`) |

### The server only passes on

- Private chat, and data one client sends to another (`0x1F` with a target)

A comparison of a reported pose or speed with the server's own physics was not found, nor a correction sent back.

### Rules for harmless scripts

Because of this, what a script does to the player's own kart is real for everyone else in the session.

- **Change physics, pose, speed or fuel only when alone.** Use the game's own test, the function `0x309a20` ([network.md](network.md#alone-or-online)). In a joined session it gives `0`, also when nobody else is there (observed). In this setup it still gives `1` in the host while the guest is in, because the maximum of clients stays `1` (derived); that can't happen to a player.
- **Leave the track surface alone in a session with others.** The client's changes end up on everybody's track.
- **Reading, drawing and sound stay in the own game** (derived: no packet carries them).
- **Don't send much.** Chat, commands and polls reach every player.
- **Trust the server's times.** Laps, splits and the classification come from the server; values computed from a remote kart's pose are estimates.

## What a client notices

| What happens | Client state (call 828) | Screen and callbacks |
| ------------ | ----------------------- | -------------------- |
| Refused | `0xE07124` = `1`, 828 gives reason 1 and the code | the `connection` screen shows the reason |
| Removed with 808 | state `1`, 828 all `0` | stays where it is |
| Server stopped with 771 | state `1`, 828 all `0` | stays on track, the kart goes on, no plugin callback |
| Server silent for 46 s | stays `7` | the tick and the kart go on, no plugin callback |
| Host's window closed | still `7` after 1.5 s | nothing told |

All observed, except the text on the `connection` screen (see [network.md](network.md#why-a-connection-ends)). Once connected, no time limit for a silent server was found in the client's code (`0x302450`, `0x301ea0`, `0x2ff640`); the 5 s limit applies while connecting only. The reason for a removal comes with game events 33 and 38, which only write a chat line (`0x846f0`, `0x84ac0`).

A script that has to know whether the server is still there can't rely on state `7`. It can watch whether something from the server still arrives, such as new session messages (inferred).

## Runtime check (2026-12-22, `release14`)

Method: two games from the probe on the test track, both minimized, with the setup above. The setup was done twice from scratch. Memory was read in both games, and packets and engine calls were recorded.

Observed, traffic:

- **Only this PC.** In 1,925 records of the host every packet over the network went to `127.0.0.1:54511`; the others belong to its connection through memory. No record came from the master server connection or the server list. The guest sent to `127.0.0.1:54510`, except for one connection request to `0.0.0.0:54410`, its unset second server address.
- **No announcement.** Calls 811, 872, 878 and 879 never came in the host. The announce flag and the login state stayed `0` to the end. Windows listed only UDP 54510 and 54511 for the two games, and no TCP connection.

Observed, session:

- **Refusal.** With the host's own driver still in, and the maximum of clients raised to 4 so that only the license could decide, the guest got reason 1, code 2. The host kept one entry.
- **Joining.** After the host's driver had left, the guest reached client state `7` in about 2 s. `0xE06E40` was `0` in the guest, not `23`, and `21` in the host. The maximum of clients could stay `1`.
- **Player list.** Empty in the guest: it does not hold the player himself, and nobody else was there.
- **Own slot.** Slot 1 was the guest's own kart (`0x858C` = `0`), with entity id 1.
- **Pose.** The host's copy of the kart followed the guest's slot. Compared at the same network time: 2.8 cm apart on average and 11 cm at most while starting and braking (60 samples), 6 cm and 13 cm over 100 s of driving (970 samples). Both were read every 100 ms and interpolated, so part of this is the measurement.
- **Timing.** `RaceSpeed`, `RunSplit`, `RaceSplit`, `RunLap` and `RaceLap` came in the guest, from laps timed by the host (54.082 s, splits 17.352 s and 31.154 s).
- **Chat, guest to host.** Call 822 returned `0` both times. With chat off the message did not reach call 803; with chat on it did, with the guest's client id.
- **Chat, host to guest.** A message sent with 802 raised call 841 in the guest.
- **Rights.** Command `4` (call 839) was ignored at privilege level 0. After 810 the guest read level 2, and the same command reached the host's call 799.
- **Alone.** In the guest `0x309a20` gave `0` and call 834 refused the pause with `1`.
- **Leaving.** Going to the pit cleared the kart's valid flag in the host's entry (`+0x224`). Removal, server stop, a silent server and a closed host went as in [What a client notices](#what-a-client-notices); the guest could still go to the pit and close normally.
- **After silence.** 3 s after the host's network tick ran again, the guest was still connected, but its pose in the host's entry was marked invalid (inferred: the host's clock was behind the guest's samples).

Observed, callbacks in the guest when a second driver is in the entry list. The first driver had driven a lap and left; the guest came back with another kart and so as a second entry:

- **On joining:** `RaceAddEntry` three times, `RaceCommunication` twice, and `RaceLap` for the best lap of the driver who had left.
- **`RaceClassification`** had two entries. The driver who left stays listed with his best lap. The guest had no lap yet, and his gap (`+0x18`) was `-54082`: minus the leader's best time. `+0x24` was `1` in the pit and `0` on track.
- **`RaceTrackPosition`** had only the kart on track.

Not covered: two drivers connected at once, polls, kick, ping limits, a password, a dedicated server.

## Unknowns

These need two people who each own the game, on a server of their own:

- Remote karts: their slots, the smoothing, and what `RaceTrackPosition` and `RaceVehicleData` hold with several karts on track.
- The player list with someone in it, and `RaceRemoveEntry`.
- Chat between two clients, and private chat.
- How a collision between two karts looks and feels on both sides.

Others:

- What the player sees when the server falls silent, and whether the game ends the session at some point. 46 s were tried.
- How long the kart's pose stays invalid at the server after a pause of its network tick.
- Whether the connection request to `0.0.0.0:54410` goes anywhere. It is no valid destination, so Windows probably refuses it (inferred).
