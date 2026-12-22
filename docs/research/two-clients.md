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

**A dedicated server is no alternative.** Its start (`0x37dd0`) always ends with call 811, so it always announces itself, and it reports laps to the master server. See [dedicated-server.md](dedicated-server.md).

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

**Collisions (derived).** No packet carries a collision. Each client moves bodies for the other karts to where the network data puts them, and works out only what a contact does to its own kart. The server has bodies of its own for its contact log, and sends no result back. Two players can therefore see the same contact differently.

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

Not covered: two drivers connected at once, polls, a ban, ping limits. A password and private chat from the server were checked with a [dedicated server](dedicated-server.md#joining-it).

## Unknowns

These need two people who each own the game, on a server of their own:

- Remote karts: their slots, the smoothing, and what `RaceTrackPosition` and `RaceVehicleData` hold with several karts on track.
- The player list with someone in it, and `RaceRemoveEntry`.
- Chat between two clients, also private.
- How a collision between two karts looks and feels on both sides.
