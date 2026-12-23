Events tell a script what happens in the game, such as a completed lap, a crash or a new session. Telemetry gives it the state of the player's kart 100 times per second.

To ask how things are right now instead, see [Reading the game](Reading-the-Game). When each callback runs is on [How scripts work](How-Scripts-Work).

## React to events

Implement `Script::event`. The hook calls it for each event, before the `frame` that shows it. This script logs laps and penalties:

```rust
use krp_script_hook_sdk::{Context, Event, Result, Script, script};

struct Reporter;

impl Script for Reporter {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self)
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        let log = context.log();
        match event {
            Event::Lap(lap) if lap.is_valid => {
                let seconds = f64::from(lap.time) / 1000.0;
                log.info(format!("kart {} did lap {} in {seconds:.3} s", lap.number, lap.lap));
            }
            Event::Penalty { number, time: 0, offence, .. } => {
                log.info(format!("kart {number}: {offence:?}, put to the last place"));
            }
            Event::Penalty { number, time, offence, .. } => {
                log.info(format!("kart {number}: {offence:?}, {} s", time / 1000));
            }
            _ => {}
        }
    }
}

script!(Reporter);
```

- `Event` can get new variants, so a `match` always needs a `_` arm.
- `number` is the race number of the kart that the event is about. It may be the player's. Compare it with [`context.player_kart()`](Reading-the-Game#list-the-karts).
- A script that starts during an event of the game gets `Opened` first, then the session and the drivers, as if it had been there from the beginning.
- Laps and penalties from before the player joined don't come. Ask [`context.standings()`](Reading-the-Game#read-the-standings) for them.
- A replay file has no session and no drivers who join or leave. Contacts and lost parts of its karts aren't told either.

## Follow the event and its sessions

| Event | Fields | When |
| --- | --- | --- |
| `Opened` | [`EventKind`](#kinds-of-events) | The player joined an event or opened a replay file. The session and the karts follow. |
| `Closed` | | The event or the replay file was closed. |
| `SessionStarted` | `kind`: [`SessionKind`](Reading-the-Game#kinds-of-sessions)<br>`group`: which one of several of its kind, from 0 | Another session runs now, or the same one began again, which clears its laps. Also comes for the first one after `Opened`. |
| `SessionState` | [`SessionState`](Reading-the-Game#states-of-a-session) | The session went on to another state. |

What a script keeps for one track or one session belongs to these events. Forget it on `Closed`, and start anew on `SessionStarted`:

```rust
use krp_script_hook_sdk::{Context, Event, SessionState};

#[derive(Default)]
struct Race {
    is_running: bool,
    crashes: u32,
}

fn follow(race: &mut Race, context: &mut Context, event: &Event) {
    match event {
        Event::SessionStarted { kind, .. } => {
            *race = Race::default();
            context.log().info(format!("{kind:?} begins"));
        }
        Event::SessionState(state) => race.is_running = *state == SessionState::RUNNING,
        Event::Contact(_) if race.is_running => race.crashes += 1,
        Event::Closed => *race = Race::default(),
        _ => {}
    }
}
```

### Kinds of events

`EventKind` is also in [`Session::event`](Reading-the-Game#read-the-session).

| Constant | Meaning |
| --- | --- |
| `NONE` | None. |
| `REPLAY` | A replay from a file. |
| `TESTING` | Testing: alone, or a server's testing day. |
| `RACE` | A race event. |
| `CHALLENGE` | A challenge. |

## Know when the player drives

These have no fields.

| Event | When |
| --- | --- |
| `Entered` | The player's kart was put on the track. |
| `Started` | The player can drive: after `Entered`, and after a pause. |
| `Stopped` | The game was paused while the player was on the track. |
| `Left` | The player's kart left the track. |

## Follow the drivers

| Event | Fields | When |
| --- | --- | --- |
| `DriverJoined` | `number` | A driver is there. Also comes for the player, and for those who were there before the player. |
| `DriverLeft` | `number` | A driver has left. |
| `Lap` | [`Lap`](Reading-the-Game#read-completed-laps) | A driver completed a lap. |
| `Split` | `number`<br>`lap`: which lap, from 1<br>`split`: which split, from 0<br>`time`: since the start of the lap, in milliseconds | A driver passed a split. |
| `Speed` | `number`<br>`lap`: which lap, from 1<br>`speed`: in metres per second | A driver passed the speed trap. |
| `Out` | `number`<br>`state`: how, a [`DriverState`](Reading-the-Game#read-the-standings)<br>`reason`: why, if disqualified, a [`Disqualification`](#reasons-for-a-disqualification) | A driver is out of the race. |
| `Penalty` | `number`<br>`lap`: in which lap, from 1<br>`offence`: what for, an [`Offence`](#offences)<br>`time`: added to the race time, in milliseconds; `0` if the driver was put to the last place instead | A driver got a penalty. |

A race number can change when a driver leaves and comes back.

### Reasons for a disqualification

The constants of `Disqualification`:

| Constant | Meaning |
| --- | --- |
| `JUMP_START` | A jump start. A driver who was not disqualified has this value too, so check first that `state` is `DriverState::DISQUALIFIED`. |
| `TOO_MANY_OFFENCES` | Too many offences. |
| `TOO_FAST` | Too fast in the rolling start. |
| `TOO_SLOW` | Too slow in the rolling start. |
| `LEFT_CORRIDOR` | Left the corridor in the rolling start. |
| `OVERTAKING` | Overtook in the rolling start. |
| `RACE_DIRECTOR` | By the race director. |

### Offences

The constants of `Offence`. A script can [give penalties](Sessions-and-Chat) with them too.

| Constant | Meaning |
| --- | --- |
| `JUMP_START` | A jump start. |
| `CUTTING` | Cut the track. |
| `TOO_FAST` | Too fast in the rolling start. |
| `TOO_SLOW` | Too slow in the rolling start. |
| `LEFT_CORRIDOR` | Left the corridor in the rolling start. |
| `OVERTAKING` | Overtook in the rolling start. |

## Notice crashes

| Event | Fields | When |
| --- | --- | --- |
| `Contact` | [`Contact`](Reading-the-Game#see-what-a-kart-touches) | A kart has begun to touch a wall, an object or another kart, however short it was. |
| `ContactEnded` | `number`<br>`kind`: what it touched, a [`HitKind`](Reading-the-Game#kinds-of-hits)<br>`other`: which one, as in `Contact::other` | A kart has stopped touching something, also because one of them has left the track. |
| `PartLost` | `number`<br>`name`: the part's name | A part has come off a kart. See [the parts of a kart](Reading-the-Game#check-the-bodywork). |

```rust
use krp_script_hook_sdk::{Context, Event, HitKind};

/// In metres per second.
const HARD: f32 = 5.0;

fn report_crash(context: &mut Context, event: &Event) {
    let Event::Contact(contact) = event else {
        return;
    };
    if contact.closing_speed < HARD {
        return;
    }
    let what = match contact.kind {
        HitKind::KART => format!("kart {}", contact.other),
        HitKind::WALL => "a wall".to_owned(),
        _ => "an object".to_owned(),
    };
    context.log().info(format!("kart {} hit {what}", contact.number));
}
```

- Between two karts, `Contact` comes once. If one of them is the player's, its number is in `number` and the other one's in `other`.
- `ContactEnded` always follows a `Contact`, with the same numbers. It doesn't come if the event closes meanwhile.
- A kart that slides along a wall can bounce off it, and touches it anew each time. To count crashes, ignore what comes shortly after the last one.
- While a kart still touches the same thing with one part, hits with another part aren't told.
- While the game draws no track, as in the pit, a hit shorter than a frame isn't told if the same two hit each other before.
- While the player watches a replay, contacts and lost parts aren't told.
- The ground, cones and the solid boxes of scripts [don't count](Reading-the-Game#see-what-a-kart-touches).

## Hear from the chat and other scripts

| Event | Fields | When |
| --- | --- | --- |
| `Chat` | [`ChatLine`](Sessions-and-Chat) | A line appeared in the chat. Lines that scripts write or send don't come. |
| `StateChanged` | `key`: the name of the value | A value of the server script's [shared state](Messages-and-Shared-State) is another one now, or gone. `context.state(key)` gives it. |
| `ScriptStarted` | `name` | Another script in the player's game has started, whichever of the two was first. Script messages can go to it, and all of its own come after this. |
| `ScriptStopped` | `name` | Another script in the player's game has crashed and is switched off. Its last script messages came before this. |

- Only the counterpart of the server script gets `StateChanged`. It also comes for each value that the server had set before the player joined, and for all of them when the server script stops, the event starts again or the player leaves.
- `ScriptStopped` doesn't come when all scripts stop together, as when the player joins a server.

## Read telemetry

`Script::telemetry` runs each time the player's kart was simulated for another 10 ms. That is 100 times per second while it is on the track. If a frame is long, it runs several times in it. During a pause it doesn't run at all.

Use it for what must not depend on the frame rate, such as recording a lap or finding a peak. For a display, asking [`kart_state`](Reading-the-Game#read-the-state-of-a-kart) in `frame` is enough.

```rust
use krp_script_hook_sdk::{Context, Event, Result, Script, Telemetry, script};

#[derive(Default)]
struct TopSpeed {
    /// In metres per second
    fastest: f32,
    /// Where on the lap that was, from 0 to 1
    place: f32,
}

impl Script for TopSpeed {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self::default())
    }

    fn telemetry(&mut self, _context: &mut Context, telemetry: &Telemetry) {
        if telemetry.state.speed > self.fastest {
            self.fastest = telemetry.state.speed;
            self.place = telemetry.lap_position;
        }
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        if let Event::Left = event {
            let (speed, place) = (self.fastest * 3.6, self.place * 100.0);
            context.log().info(format!("{speed:.1} km/h at {place:.0} % of the lap"));
            *self = Self::default();
        }
    }
}

script!(TopSpeed);
```

The fields of `Telemetry`:

| Field | Meaning |
| --- | --- |
| `time` | Simulated time since the kart went on the track, in seconds. |
| `lap_position` | The part of the lap that is done, 0 to 1 from the finish line. |
| `steering_torque` | Torque that the front tyres put on the steering, in Nm, averaged since the last telemetry. |
| `state` | Everything else, as a [`KartState`](Reading-the-Game#read-the-state-of-a-kart). |

There is telemetry only for the player's own kart. For other karts ask `kart_state` in every frame. The game waits while `telemetry` runs, so keep it short.

## See also

- [Reading the game](Reading-the-Game), [Sessions and chat](Sessions-and-Chat), [Messages and shared state](Messages-and-Shared-State)
- Server scripts have [events of their own](Server-Events-and-Karts).
- Examples: [`inspector`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/inspector.rs) logs every event, [`rivals`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/rivals.rs) uses contacts for penalties, [`boosts`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/boosts.rs) uses telemetry.
- docs.rs: [`Event`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/enum.Event.html), [`Telemetry`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/struct.Telemetry.html), [`Script`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/trait.Script.html)
