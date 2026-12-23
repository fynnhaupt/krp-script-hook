A server script hears what happens on the server, such as joins, laps and penalties, and can read every kart on the track. Drivers go by their race number. Players, who may only watch, go by their `PlayerId`.

## React to what happens

`Script::event` gets each [`server::Event`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/enum.Event.html). It runs before the next `frame`. The enum can get new variants, so a `match` needs a `_` arm.

```rust
use krp_script_hook_sdk::Result;
use krp_script_hook_sdk::server::{Context, Event, Script};
use krp_script_hook_sdk::server_script;

struct LapLog;

impl Script for LapLog {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self)
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        match event {
            Event::Lap(lap) if lap.is_valid => {
                let seconds = f64::from(lap.time) / 1000.0;
                context
                    .log()
                    .info(format!("#{} lap {}: {seconds:.3} s", lap.number, lap.lap));
            }
            Event::PlayerLeft { player, reason } => {
                context
                    .log()
                    .info(format!("{} has left: {reason:?}", player.name));
            }
            _ => {}
        }
    }
}

server_script!(LapLog);
```

A script hears only what happens after it has started. What was before, ask the [context](Server-Sessions-and-Races) for.

### Players

| Event | When |
| --- | --- |
| `PlayerJoined(Player)` | A player has finished loading and is there. The chat reaches the player from now on |
| `PlayerLeft { player, reason }` | A player isn't there any more. Comes exactly once after each `PlayerJoined`. Who leaves while loading is never told of. `player` is as last seen, `reason` is a [`LeaveReason`](#why-somebody-has-left) |
| `BecameDriver(Player)` | A spectator has become a driver, and has a race number from now on |
| `DroveOut(Player)` | A driver has left the pit and is on the track |
| `WentToPit(Player)` | A driver's kart isn't on the track any more: back in the pit, disqualified in a race, taken off as another session began, or gone, and then `PlayerLeft` follows. Comes exactly once after each `DroveOut`, unless the server ends before |
| `SetupChanged { number }` | A driver's setup is known, or another one than before. [`context.setup`](Server-Sessions-and-Races#read-the-setup-of-a-driver) has it. Comes after `PlayerJoined`, when the driver changed something in the garage, and when a session begins for which the driver has another setup |
| `HookReady(Player)` | A server script can [act on this player's game](Server-Acting-on-Players) from now on. Comes a moment after `PlayerJoined`, or never |

The fields of `Player` are on [Players and chat](Server-Players-and-Chat#list-the-players).

### Event and sessions

| Event | When |
| --- | --- |
| `EventStarted` | The event has started again, maybe on another track or in other weather. A script, an admin or the server's own settings did that. Nobody has joined yet, and the results are empty |
| `SessionStarted { kind, group }` | Another session runs now, or the same one began again, which clears its laps. `kind` is a [`SessionKind`](Server-Sessions-and-Races#the-kinds-of-sessions), `group` tells which one of several of its kind, from 0. With `WAITING` the server waits, for example since the last player left |
| `SessionState(SessionState)` | The session went on to [another state](Server-Sessions-and-Races#the-states-of-a-session). A session that is ended early skips some: a race goes to `COMPLETED` without `OVER` |

### Laps and penalties

| Event | When |
| --- | --- |
| `Lap(Lap)` | A driver completed a lap. The fields are [below](#the-fields-of-a-lap) |
| `Split { number, lap, split, time }` | A driver passed a split. `lap` counts from 1, `split` from 0. `time` is since the start of the lap, in milliseconds |
| `Out { number, state, reason }` | A driver is out of the race. `state` is a [`DriverState`](Server-Sessions-and-Races#read-the-standings), `reason` a [`Disqualification`](Server-Sessions-and-Races#disqualify-a-driver), which counts only if the driver was disqualified |
| `Penalty { number, lap, offence, time }` | A driver got a penalty, from the game or from a script. `lap` counts from 1, `offence` is an [`Offence`](Server-Sessions-and-Races#give-a-penalty). `time` is added to the race time, in milliseconds. `0` means that the driver was put to the last place instead |

### Chat and orders

| Event | When |
| --- | --- |
| `Chat(ChatMessage)` | A player wrote to everybody. See [Hear what players write](Server-Players-and-Chat#hear-what-players-write) |
| `OperatorLine(Text<300>)` | The operator has typed a line into the server's window, or sent it through the remote admin. See [Commands for the operator](Server-Commands-and-Polls#commands-for-the-operator) |
| `AdminOrder { player, order }` | An admin orders something. The game does it at the same moment, or ignores it if it isn't possible. See [Hear what admins order](Server-Players-and-Chat#hear-what-admins-order) |
| `PollEnded(PollState)` | The [poll of this script](Server-Commands-and-Polls#ask-all-players-a-question) has ended. Comes only to this script |
| `GamePollStarted { player, order }` | A player has started one of the [game's own polls](Server-Commands-and-Polls#watch-the-games-own-polls) |
| `GamePollEnded { order, yes, no, is_approved }` | One of the game's own polls has ended |

### Other scripts

| Event | When |
| --- | --- |
| `CounterpartStarted(Player)` | A player runs the script of the same name from now on, so [messages](Messages-and-Shared-State) reach it. Comes after `PlayerJoined`, and only to this script |
| `CounterpartStopped(Player)` | The player's counterpart doesn't run any more: it crashed, or the player isn't there any more, and then `PlayerLeft` follows. Comes exactly once after each `CounterpartStarted` |
| `ScriptStarted { name }` | Another script on this server has started, whichever of the two was first. Script messages can go to it, and all of its own come after this |
| `ScriptStopped { name }` | Another script on this server has crashed and is switched off. Its last messages came before this. Doesn't come when all scripts stop together, as the server ends |

### Why somebody has left

`LeaveReason` has these values:

| Value | Meaning |
| --- | --- |
| `LEFT` | Left |
| `TIMED_OUT` | The connection broke |
| `ERROR` | An error of the game |
| `DIFFERENT_DATA` | The player's track or karts differ from the server's |
| `KICKED` | Kicked by a script or an admin |
| `KICKED_BY_POLL` | Kicked by one of the game's own polls |
| `BANNED` | Banned by a script or an admin |
| `BANNED_BY_POLL` | Banned by one of the game's own polls |
| `PING` | The ping was too high |
| `FAILED_CHECK` | A check of the player's data failed |
| `RESTART` | The event starts again. The player is still connected and joins once more, with the same `PlayerId`, after pressing "Start" |

After a restart of the event everybody joins again. If your script greets players or counts visits, remember who left with `RESTART`:

```rust
use std::collections::BTreeSet;

use krp_script_hook_sdk::server::{Context, Event, LeaveReason, PlayerId};

/// Greets those who are new, and not those who only load the event again.
fn greet(context: &mut Context, returning: &mut BTreeSet<PlayerId>, event: &Event) {
    match event {
        Event::PlayerLeft { player, reason } => {
            if *reason == LeaveReason::RESTART {
                returning.insert(player.id);
            } else {
                returning.remove(&player.id);
            }
        }
        Event::PlayerJoined(player) => {
            if !returning.remove(&player.id)
                && let Err(error) = context.send_chat_to(player.id, "Welcome!")
            {
                context.log().warning(error.to_string());
            }
        }
        _ => {}
    }
}
```

### The fields of a lap

`Event::Lap`, `context.laps` and `context.laps_of` give a `Lap`:

| Field | Meaning |
| --- | --- |
| `number` | The race number |
| `lap` | Which lap, from 1 |
| `is_valid` | It counts. A lap with a missed checkpoint doesn't |
| `time` | In milliseconds. An invalid lap has a time only in a race |
| `splits` | The two splits, from the start of the lap, in milliseconds. `0` if it wasn't timed |
| `speed` | At the speed trap, in metres per second |

## Find the karts on the track

`context.karts()` lists the karts on the track, each with these fields:

| Field | Meaning |
| --- | --- |
| `number` | The race number |
| `pose` | Where the kart is and how it is turned |
| `velocity` | In the world, in metres per second |
| `speed` | In metres per second |

They move about 33 times per second, less often than frames come. A kart is missing in the first moment after driving out, until the server knows where it is.

This finds the driver ahead of a kart that is closest along the track:

```rust
use krp_script_hook_sdk::server::Context;

/// The race number of the next kart ahead, and how far away it is in metres.
fn next_ahead(context: &Context, number: i32) -> Option<(i32, f32)> {
    let length = context.track()?.length;
    let karts = context.karts();
    let own = karts.iter().find(|kart| kart.number == number)?;
    let own = context.track_position(own.pose.position)?.along;
    karts
        .iter()
        .filter(|kart| kart.number != number)
        .filter_map(|kart| {
            let along = context.track_position(kart.pose.position)?.along;
            Some((kart.number, (along - own).rem_euclid(length)))
        })
        .min_by(|(_, one), (_, other)| one.total_cmp(other))
}
```

## Read the full state of a kart

`context.kart_state(number)` gives the same [`KartState`](Reading-the-Game) as in a player's game: throttle, brake, gear, engine speed and the ground under each wheel. It is `None` if the kart isn't on the track. It is as new as `karts`.

```rust
use krp_script_hook_sdk::Surface;
use krp_script_hook_sdk::server::Context;

/// Whether all four wheels stand on grass, sand, soil or turf.
fn is_off_track(context: &Context, number: i32) -> bool {
    let beside = [Surface::GRASS, Surface::SAND, Surface::SOIL, Surface::TURF];
    context.kart_state(number).is_some_and(|state| {
        state
            .wheels
            .iter()
            .all(|wheel| wheel.on_ground && beside.contains(&wheel.surface))
    })
}
```

**Don't trust it.** It is what the player's own game says about the kart, and a changed game can say anything. The server doesn't check it. Use it for a display or as a hint to a marshal, not as a proof. Only the ground under the wheels is the server's own answer, for the place where the player's game says the kart is.

Players' games don't send everything. On a server these are always `0`:

| Of | Always `0` |
| --- | --- |
| `KartState` | `acceleration`, `fuel`, `cylinder_temperature`, `engine_temperature`, `water_temperature`, `engine_damage`, `distance`, `time`, `ride_height` |
| `Wheel` | `load`, `wear`, `tread_temperature`, `inner_temperature`, `pressure`, `camber`, `dirt` |

- The `radius` of a wheel is the one without load.
- Much of what is sent is rounded, such as the throttle to 0.01 and the engine speed to 45 revolutions per minute.
- The slip of a tyre ends at 10.

## See also

- [Players and chat](Server-Players-and-Chat), [Sessions and races](Server-Sessions-and-Races), [Weather and track](Server-Weather-and-Track)
- [Reading the game](Reading-the-Game) for the fields of `KartState`, `Wheel`, `Pose` and `Vec3`
- Examples: [`server_track_limits`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_track_limits.rs) warns drivers who leave the track, [`server_sprint_cup`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_sprint_cup.rs) follows a whole race
- [`server::Event`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/enum.Event.html) and [`server::Context`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/struct.Context.html) on docs.rs
