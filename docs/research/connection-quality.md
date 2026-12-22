# Slow and lossy connections

- Game version: `release14` (string returned by `0x3be60`). Addresses are RVAs.
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: a [runtime check](#runtime-check-2026-12-22-release14) with two drivers and a **simulated network**, and the decompiled code. Statements were observed there unless marked "read" (in the code), "derived" (from several places in the code) or "inferred" (a guess).

How delay, jitter and lost packets change what a script sees of another player. Everything ran on one PC: a small relay between the two games held packets back, dropped them or mixed up their order. A real connection can do things the relay didn't.

## What a script author can expect

Karts driving up to 12.5 m/s, weaving on one straight, braking to 6 m/s four times per lap. The error is the distance between where a kart is in its driver's game and where the other game shows it at the same moment.

| Connection | Median | 95 % | Largest |
| ---------- | ------ | ---- | ------- |
| No delay, clocks in step | 2 cm | 6 cm | 15 cm |
| Round trip 150 to 200 ms, clocks in step | 2 cm | 7 cm | 25 cm |
| Round trip 180 to 220 ms, 5 % lost, clocks in step | 2 cm | 7 cm | 26 cm |
| Any of these, [clocks 17 ms apart](#the-clock-matters-more-than-the-delay) | 15 to 21 cm | 22 to 30 cm | 43 cm |
| Any of these, clocks 29 ms apart | 33 cm | 40 cm | 62 cm |
| 150 ms more delay in one direction than in the other | 0.5 to 1.3 m | 0.6 to 1.5 m | 2.1 m |
| Just after a [contact](#contacts), no delay | | | 0.6 m |
| Just after a contact, round trip 200 ms | | | 1.9 m |
| Silence of up to about 0.75 s | | | 2.0 m, then the kart vanishes |

Being in step is luck, also without any delay: each session gets its own offset of up to a tick.

So:

- **Treat another kart's place as right to about half a metre**, and to about 2 m for the first second after a contact. Errors from the clock grow with speed: 30 ms are 0.36 m at 12.5 m/s, 0.9 m at 30 m/s.
- **Don't derive times from another kart's pose.** Use the official [splits and laps](#laps-and-splits).
- **A lap time of `0` or a penalty for cutting can come from the connection**, not from the driver: [gaps at a line](#laps-and-splits).
- **Test `0x85B8` of the [kart slot](network.md#karts-of-other-players) in every frame.** A kart without data is gone after about 0.8 s and comes back by itself. That is no sign that the driver left.
- **Leave room when judging contacts or overtaking.** Two karts can touch in one game and not in the other when they are closer than the error.
- **Chat arrives, but maybe seconds late.** Don't send anything by chat that has to act at once.
- **The ping doesn't tell how exact the picture is.** It doesn't show a clock that is off, nor lost packets.

## The clock matters more than the delay

The receiver shows a kart where it should be at the present **network time**. With a delay it extrapolates further, which costs little as long as the kart drives smoothly. But both games must agree on the network time, and they do so only roughly:

- The client asks for the server's clock every 2 s (packets `0x23`, `0x24`) and adds half of the round trip, cut down to whole ticks. It averages the lowest 80 % of the last 10 answers and then moves its clock by whole ticks of 30 ms (`0x300db0`, `0x302450`; read).
- **An error of less than a tick is not corrected** (derived). In one session the clocks agreed to 1 or 2 ms in some runs, and in others the guest was 29 ms behind, for minutes and at the same setting. The step from one to the other came at a change of the delay, or by itself with jitter and loss. In a second session the guest was 15 to 18 ms behind from the start, with no delay, with 150 and 200 ms and with loss; one-sided delay moved him by whole ticks from there.
- **Half of the round trip is a guess.** With 150 ms in one direction only, the clocks were 60 ms apart in one case and about 90 to 115 ms in the other; in the second session 44 and 107 ms, which is 60 and 90 ms from its usual 17 ms. The expected value is 75 ms, in whole ticks. With 150 ms of jitter the clock wandered by up to 48 ms, and the shown pose was up to 0.8 m off.

- **A PC that can't keep up can move the clock.** In a run in which both games fell to about 90 frames per second, with many frames of 60 to 800 ms, the clocks were up to 166 ms apart for some seconds, and the shown pose up to 2.3 m off. The cause wasn't isolated: single stalls made on purpose (0.8 s in either game, 0.15 s in the guest) moved nothing.

At the same network time instead of the same moment, the errors were back at a median of 2 to 3 cm in all runs with a steady clock. So nearly all of the larger error is the clock. A script can't measure this offset from inside one game.

## How the pose is worked out

- **Position** = newest sample + velocity × age + ½ × acceleration × age². The velocity comes with the sample. The acceleration is the average over all kept samples, up to 8, so about the last 0.2 s (`0x2fba10`, read).
- **Late packets are sorted in** by their time, and a second copy is ignored (`0x2fb800`, read). Swapping the order of a fifth of the packets changed nothing.
- **Lost packets hardly matter.** At 10 % the errors were those of the same clock without loss. The next sample is only 30 ms away.
- **It looks as smooth as without delay, by the numbers.** At 165 frames per second, 6 to 7 % of the frames showed no movement, with and without delay and loss. The longest standstill of a moving kart was 8 ms, in three runs 14 to 29 ms. Over 30 ms the shown movement differed from the true one by 1 cm (median), 4 to 5 cm (95 %) and at most 17 cm. Larger steps, up to 40 cm, came only when a clock was moved, once or twice per run.

## Short outages

All packets in both directions were dropped, 12 times for 1 s and 8 times for 3 s, with a round trip of 40 ms. A repetition with 6 and 3 more gave the same.

| Moment | What the other game shows |
| ------ | ------------------------- |
| First 0.3 s | the kart drives on, 1 to 33 cm off |
| Until it vanishes | the error depends on what the driver does: 5 to 40 cm if he goes on as before, up to 2.0 m if he brakes or turns in |
| 0.75 to 0.80 s | the kart vanishes, `0x85B8` is `0` |
| 60 to 130 ms after the end | the kart is back, at once at the right place (at most 14 cm off) |

- The kart doesn't slide from the old place to the new one. No plugin callback was looked at for this.
- Two samples less than 300 ms apart are enough to show it again (`0x2fbec0`, read).
- Neither player was dropped, and no driver was told. The server's limit is [100 s](network.md#delivery-and-log).

## Laps and splits

The server times every kart, from the pose that belongs to its own network time. The official times were compared with the moment at which the kart crossed the line in its driver's own game.

| Connection | Guest's laps and splits differ by |
| ---------- | --------------------------------- |
| No delay | −4 to +5 ms |
| Round trip 200 ms | −4 to +3 ms |
| Round trip 180 to 220 ms, 5 % lost | −2 to +3 ms, one lap −29 ms |
| Round trip 40 ms, 10 % lost | −1 to +2 ms, one lap −35 ms |

- **Delay does not change a lap time.** The differences are as large for the host's own kart (−7 to +6 ms), so they are the check's own error.
- **A step of the clock does.** Both odd laps are those in which the guest's clock moved by one tick. All other laps, before and after, were right.
- **The message comes later.** With a round trip of 200 ms the guest got a split or lap about 0.1 s after the line. With 10 % loss, single ones came 0.5 to 1.7 s after it, because the message had to be sent again.
- **A gap at a line costs the driver.** The server judges a kart by the pose it has. While it has none, the kart crosses nothing. The guest's connection was cut for 1.5 to 3 s before such lines:

| Missed in the gap | Test session | Race |
| ----------------- | ------------ | ---- |
| Checkpoint | the lap comes with time `0`, not marked invalid | lap time kept, `invalid` is `1`, and `RaceCommunication` with offence `2` (cutting) and 5 s penalty, the checkpoint's value |
| Split | no split, and the lap comes with time `0` | no split, and the lap is not counted: the old lap goes on, 97.3 s for two real laps |
| Finish line | the old lap goes on: 75.0 s in a clean case; two in a row and a missed split made it 234.5 s, four real laps | not tried |

These are the usual [rules for laps](sessions.md#laps); the server doesn't know that the driver was on the track. The next full lap was right again. Each case of the race and the checkpoint was seen once.

- **The first 0.75 s of a gap are safe.** The server extrapolates the kart, and a line that it crosses in that time counts: twice in the race, at a checkpoint and at a split 5 to 10 m ahead.

## Contacts

A kart at 8 m/s into the back of a standing one, both ways, and two karts head-on at 8 m/s each. Three times each per setting, and two more at 0 and 200 ms in a second session.

| Round trip | Struck kart gets | Error just after the contact | Under 0.3 m again after |
| ---------- | ---------------- | ---------------------------- | ----------------------- |
| 0 | 5.6 to 7.2 m/s | 0.1 to 0.4 m, head-on up to 0.6 m | 0 to 0.4 s |
| 100 ms | 6.7 to 8.5 m/s | 0.3 to 0.7 m, head-on up to 1.1 m | 0.2 to 0.6 s |
| 200 ms | 8.5 to 9.6 m/s | 0.8 to 1.2 m, head-on up to 1.9 m | 0.5 to 1.8 s |

- **Both games saw every contact**, about 30 ms apart. The clocks were a tick apart in nearly all of these runs, and that explains it: in the two runs with equal clocks it was 2 and 5 ms, and in the second session with 17 ms between the clocks 12 to 22 ms.
- **A longer way makes the hit harder.** The other game doesn't know yet that the kart was stopped by the contact, extrapolates it onward, and pushes the struck kart for longer. At 200 ms the struck kart got more speed than the other one had. The one that hit fell to almost 0.
- **Head-on the karts sink into each other**: the closest distance of their centres fell from about 2.0 m to between 1.5 and 1.7 m.
- With jitter of 20 ms and 5 % loss on top the results were much the same (struck kart up to 10.2 m/s).

## Chat and other reliable messages

40 public messages per run, one every 150 ms, in both directions.

| Connection | Arrived | Order | Twice | Delay: median, 95 %, largest |
| ---------- | ------- | ----- | ----- | ---------------------------- |
| Round trip 40 ms | all | right | none | 0.12 s, 0.15 s, 0.15 s |
| 40 ms, 10 % lost | all | right | none | 0.11 to 0.19 s, 0.96 s, 0.98 s |
| 200 ms, 5 % lost | all | right | none | 0.19 to 0.42 s, 0.8 to 1.7 s, 1.8 s |
| 40 ms, 30 % lost | all | right | none | 0.8 to 1.6 s, 1.7 to 3.2 s, 3.4 s |
| 40 to 340 ms, order mixed up | all | right | none | 0.23 s, 0.39 s, 0.40 s |

The delay includes about 0.1 s of the test's own way into and out of the game.

- **A message is sent again after 800 ms** without a confirmation, until one comes (`0x2fae00`, read). It has a number. The receiver keeps later ones back until the missing one is there, and ignores a number it already had (`0x2fa940`, `0x2fad10`, read).
- **So one lost packet holds up everything after it.** Laps, splits, session states, setups and kart entries share the same queue (derived from the [packet kinds](network.md#delivery-and-log)).
- Nothing is sent again while more than 1 s has passed since the last sign of life from the other side (`0x2fae00`, read).

## Ping

Engine call 856 gives the average of the lowest 80 % of the last 10 round trips.

| Set round trip | Guest about himself (`-1`) | Host about the guest |
| -------------- | -------------------------- | -------------------- |
| 0 | 0 | 0 |
| 40 ms | 38 to 39 | 30 |
| 100 ms | 99 | 90 |
| 200 ms | 200 | 180 |

- The host's value comes in steps of 30 ms, because the server's clock does (observed, and read in `0x30a200`).
- **It is slow.** One round trip is measured every 2 s, so a change shows fully only after about 20 s.
- **Lost packets don't show in it.**
- For the host's player the guest got `0`.
- A server with `max_ping` compares its own average with the limit every 20 s. The fourth time above it is a ban (`0x306300`, read).

## Joining, and a changed address

With a round trip of 80 ms, the time from the `connection` screen to the pit:

| Lost | Result |
| ---- | ------ |
| 0 % | 3.7 s |
| 10 %, twice | 3.8 s and 5.8 s |
| 30 %, twice | 5.9 s; the other time still loading (state `6`) after 60 s, and then ended by the test. No reason was given |

**When the guest's address changes** in mid-session, as a router can do it, the session is lost and nobody tells the guest. The relay was given another port towards the host. From then on the host sent nothing at all to the new address. Both kept each other's entry; the host's kart vanished for the guest after about 1 s. After about 100 s (100.1 and 100.3 s) the host dropped him, with `RaceRemoveEntry`. The guest's state stayed `7`, without a reason or a callback, and his ping kept its last value. A script can notice this only by the missing data, for example when all remote karts lose their pose at once.

## Does the server check a changed kart?

**No check was found, and nothing happened on trying.** In the code, the server's copy of a guest's setup (entry `+0x1864`) goes only into working out his kart's parts (`0x27910`), the replay (`0x1555f0`) and the call that fetches it (`0xb2950`). No place was found in the server's tick (`0xac7e0`, `0xad9b0`) that compares setup, engine or damage with a rule (read). Movement is judged only by the rules of the session: lines, jump start and speed limits, see [sessions.md](sessions.md).

Tried by the guest on the own host, without delay:

| Change | Result |
| ------ | ------ |
| Setup record with nonsense in the four tyre pressures, sent with engine call 860 | stored by the server and shown in the host's slot, still there 20 s later |
| Grip `3` instead of `0.94` on all surfaces, motor damage 50 % | official splits and laps came as usual, 38.9 s and 41.4 s. No penalty or message. The damage is `0` in the host's slot and in the server's entry |
| Moved 150 m along the straight with 481 | the host shows it there 0.8 s later |

The guest stayed in the session each time. The laps were not faster than a stock kart can drive, so a limit for impossible speeds was only looked for in the code. Other servers may have rules and people of their own: [change the kart only when alone](two-clients.md#rules-for-harmless-scripts).

## Runtime check (2026-12-22, `release14`)

Method: two games from the probe on one PC and the test track, set up as in [two-drivers.md](two-drivers.md#runtime-check-2026-12-22-release14), with the same license check switched off in memory for the test, and no contact with the master server. The guest joined the port of a relay on `127.0.0.1`, and the relay passed everything to the host from one port of its own. Each packet was held for the set delay, plus an even random part for jitter, and dropped with the set chance, in both directions. The relay kept its times to about 0.03 ms (median) and 0.4 ms (99.9 %). In two of the 60 s runs single packets were up to 14 ms late.

- **Poses.** Both games logged both karts in every frame, about 165 per second, with the system clock. The own pose was interpolated to the moment of the other game's frame. Ten settings ran for 60 s each, four for 175 s, five for 45 s.
- **Order matters.** The clock offset stays from one setting to the next. So the table at the top is split by the offset, not only by the setting. The rows in step are from the runs of 45 and 175 s.
- **Traffic.** 33 packets per second in each direction, about 4.0 kB/s from the guest and 3.4 kB/s to him, with one other kart in the session.

A second, separate check in a session of its own, with another relay and other evaluation scripts, repeated the poses (eight settings of 30 s), the clock, 9 outages, 12 contacts, chat, ping, the tyre pressures and the changed address, and added the gaps at checkpoints and splits, two short races and the stalls. It did not repeat joining with loss, the grip and the motor damage.

Not covered: a real connection, with its own patterns of delay and loss; more than two karts, where the bandwidth can leave some out; speeds above 13 m/s; slides, spins and crashes into walls seen from outside; IPv6; how it looks and feels to a player.

## Unknowns

- Why one of two joins with 30 % loss didn't finish loading.
- How often the clock is off by a tick on real connections. It can't be read from inside one game.
- How the movement and the harder contacts look and feel. Only a person can judge that.
- What happens with a full field of karts on a slow line, where the server [leaves some out](network.md#which-karts-the-server-sends).
