A script can ask the [`Context`](How-Scripts-Work) at any time how things are right now: karts, the session, the drivers and the track. Asking changes nothing in the game.

To hear when something happens instead, see [Events and telemetry](Events-and-Telemetry).

Outside an event the answers about karts, sessions and tracks are empty: `None`, an empty list or `false`. This works alone and on servers. The few answers that exist only while the player is alone say so below. Units are metres, seconds, m/s and °C unless a table says otherwise. Times of laps and sessions are in milliseconds.

## List the karts

`context.karts()` gives all karts, also those in the pit and, in a replay, those in the replay. `context.player_kart()` gives the player's own, or `None` if the player only watches.

Every other question about a kart takes its race number, `Kart::number`.

```rust
use krp_script_hook_sdk::Context;

fn log_karts(context: &mut Context) {
    for kart in context.karts() {
        let place = if kart.on_track { "on" } else { "off" };
        let line = format!("{} {} drives {}, {place} the track", kart.number, kart.driver, kart.kart);
        context.log().info(line);
    }
}
```

The fields of `Kart`:

| Field | Meaning |
| --- | --- |
| `number` | The race number, which names a kart everywhere in the SDK. It can change when a driver leaves and comes back. |
| `is_player` | It is the player's own. Nobody is the player in a replay file. |
| `is_connected` | Its driver is connected. A driver who left can stay in the list for the replay. |
| `on_track` | It is on the track and has a `KartState`. |
| `driver` | The driver's name. |
| `suit_name` | The name on the driver's suit. |
| `kart` | The kart's folder name. |
| `bodywork` | The bodywork. |
| `paint` | The paint. One that starts with `*` belongs to the bodywork. |
| `helmet`, `helmet_paint` | The helmet and its paint. |
| `suit_paint` | The suit's paint. |

To change how a kart looks, see [Content and settings](Content-and-Settings).

## Read the state of a kart

`context.kart_state(number)` gives a `KartState`, or `None` if the kart isn't on the track. It also works for [spawned karts](Spawned-Karts-and-Ghosts), by their negative numbers.

```rust
use krp_script_hook_sdk::{Color, Context, Surface};

/// Call this in `frame`.
fn show_speed(context: &mut Context) {
    let Some(kart) = context.player_kart() else {
        return;
    };
    let Some(state) = context.kart_state(kart.number) else {
        return;
    };
    let on_grass = state.wheels.iter().any(|wheel| wheel.surface == Surface::GRASS);
    let color = if on_grass { Color::RED } else { Color::WHITE };
    let text = format!("{:.0} km/h, {:.0} rpm", state.speed * 3.6, state.rpm);
    context.draw().text((40.0, 40.0), 40.0, color, &text);
}
```

**The game knows less about the karts of other players and karts in a replay.** Fields marked with "own" are `0` for them. The player's kart has them all, and so has a spawned kart.

The fields of `KartState`:

| Field | Own | Meaning |
| --- | --- | --- |
| `pose` | | Where it is, as a [`Pose`](How-Scripts-Work#pose-a-place-and-how-it-is-turned): a point on the chassis a few centimetres above the ground, not the centre of gravity. |
| `velocity` | | Velocity in the world, in m/s. |
| `speed` | | Speed in m/s. |
| `angular_velocity` | | How fast it turns about its axes (right, up, forward), in radians per second. `0` in a replay. |
| `acceleration` | own | Acceleration along its axes (right, up, forward) in g, without gravity. |
| `steering` | | From -1 (left) to 1 (right). |
| `throttle` | | 0 to 1, after the driving aids. |
| `brake`, `front_brake` | | 0 to 1. |
| `clutch` | | 0 to 1; `0` is engaged. |
| `rpm` | | Engine speed in revolutions per minute. |
| `gear` | | The gear; `0` is neutral, or a kart without a gearbox. |
| `is_stalled` | | The engine doesn't run. |
| `is_tucked` | | The driver is tucked in, see below. |
| `fuel` | own | In litres. |
| `cylinder_temperature`, `engine_temperature`, `water_temperature` | own | In °C. |
| `engine_damage` | own | In percent. |
| `distance` | own | Driven since it went on the track, in metres. |
| `time` | own | Simulated time since it went on the track, in milliseconds. |
| `wheels` | | Four `Wheel`s: front left, front right, rear left, rear right. |
| `ride_height` | own | How high the chassis is above the ground at the front and at the rear, in metres. |
| `flex` | | How far the chassis bends at each corner, as an angle in radians. In the order of the wheels. |

The driver tucks in while [`Control::TUCK`](Input#read-the-driving-controls) is on. He starts only with the wheel almost straight, the head turned to neither side and no gesture going on. He never does where the server forbids tucking.

The fields of `Wheel`:

| Field | Own | Meaning |
| --- | --- | --- |
| `on_ground` | | It touches the ground. |
| `surface` | | What it stands on, a [`Surface`](#surfaces). |
| `wetness` | | How wet the ground is there, 0 to 1. |
| `load` | own | The load on it, in newtons. |
| `relative_load` | | The load on it as a multiple of a quarter of the kart's weight. |
| `contact` | | Where it touches the ground. |
| `normal` | | Where the ground's surface points there. |
| `pose` | | Its place and direction. |
| `slip_ratio` | | Slip along the wheel, as a multiple of where the tyre grips best. |
| `slip_angle` | | Slip to the side, as a multiple of where the tyre grips best. |
| `angular_speed` | | How fast it turns, in radians per second. |
| `radius` | | Its radius under load, in metres. For the karts of other players the one without load. |
| `wear` | | Wear of the tread's three zones. `0` for the karts of other players. |
| `tread_temperature` | own | Temperature of the tread's three zones, in °C. |
| `inner_temperature` | own | Temperature inside the tyre, in °C. |
| `pressure` | own | The pressure as it is now, in kPa. With a warm tyre it is more than in the setup. |
| `camber` | own | How far it leans against the ground, in degrees; negative if its top leans towards the kart. |
| `dirt` | own | What sticks to it, 0 to 1 each: dust, grass and sand. |

To change such values, see [Changing karts](Changing-Karts) and [Setups and tyres](Setups-and-Tyres).

### Surfaces

A kart's wheels report every kind of asphalt and the painted lines as `ASPHALT`. [`context.ground`](#find-the-ground) tells them apart.

| `Surface` | Meaning |
| --- | --- |
| `ASPHALT` | Asphalt. |
| `ASPHALT_2` | A second kind, with slightly less grip. |
| `ASPHALT_3` | A third kind, with a bit less again. |
| `CONCRETE` | Concrete. |
| `GRASS` | Grass. |
| `SAND` | Sand. |
| `KERB` | A kerb. |
| `SOIL` | Soil. |
| `PAINT` | A painted line. |
| `TURF` | Artificial turf. |

## Know what a kart is built for

`context.kart_info(number)` tells what a kart is built for, whatever its setup. `context.torque_curve(number)` gives the torque of its engine as a list of `TorquePoint`s, the lowest engine speed first.

```rust
use krp_script_hook_sdk::Context;

/// Whether the driver should shift up now.
fn should_shift(context: &Context, number: i32) -> bool {
    let (Some(info), Some(state)) = (context.kart_info(number), context.kart_state(number)) else {
        return false;
    };
    info.gears > 0 && state.gear < info.gears && state.rpm >= info.shift_rpm
}

/// The engine speed with the most torque.
fn best_rpm(context: &Context, number: i32) -> Option<f32> {
    let curve = context.torque_curve(number);
    let best = curve.iter().max_by(|a, b| a.torque.total_cmp(&b.torque))?;
    Some(best.rpm)
}
```

The fields of `KartInfo`. Engine speeds are in revolutions per minute.

| Field | Meaning |
| --- | --- |
| `is_electric` | It has an electric motor. |
| `has_clutch` | It has a clutch, which can also work on its own. |
| `gears` | How many gears it has, `0` without a gearbox. |
| `idle_rpm` | The engine speed at idle. |
| `shift_rpm` | The engine speed at which the driver should shift. |
| `max_rpm` | The highest engine speed. |
| `limiter_rpm` | The engine speed at which the rev limiter cuts in, `0` without one. |
| `best_temperature` | The engine temperature with the most power, in °C. |
| `alarm_temperatures` | Below the first and above the second the dash warns, in °C. |
| `tank` | How much fuel fits into the tank, in litres. `0` for an electric kart. |

A `TorquePoint` has `rpm`, the engine speed in revolutions per minute, and `torque`, the torque at full throttle in Nm.

A spawned kart has the limiter and the power that a script [sets](Changing-Karts).

## See what a kart touches

`context.contacts(number)` lists what a kart touches right now. To hear when it begins and ends, use the [events](Events-and-Telemetry#notice-crashes).

```rust
use krp_script_hook_sdk::{Context, HitKind};

fn scrapes_a_wall(context: &Context, number: i32) -> bool {
    context
        .contacts(number)
        .iter()
        .any(|contact| contact.kind == HitKind::WALL)
}
```

The fields of `Contact`:

| Field | Meaning |
| --- | --- |
| `number` | The kart's race number. |
| `kind` | What it touches: `HitKind::WALL`, `OBJECT` or `KART`. |
| `other` | Which one: the number of the other kart, or the place of the object in the track's list, from 0. `0` for a wall. |
| `point` | Where they touch. |
| `normal` | The direction in which the kart is pushed away. |
| `closing_speed` | How fast they moved towards each other along `normal`, in m/s. Negative while they part. |

- A wall, an object or another kart comes several times if several parts of the kart touch it, such as the body and a wheel.
- The ground and cones don't count, nor do the [solid boxes](Objects-in-the-World) of scripts: the game doesn't keep contacts with them.
- A part that has come off no longer belongs to the kart.
- The game keeps at most 20 contacts of all karts together.
- The list is empty while the player watches a replay.

**Karts of other players** are where the network says, so what they touch here can differ from what happens in their own game. Between two of them the game notes only when they first hit and how fast. `point` is then the middle between the two, `closing_speed` stays that of the hit, and the contact ends one second after they last touched.

### Kinds of hits

`HitKind` is used by contacts and by [rays](#look-for-obstacles).

| Constant | Meaning |
| --- | --- |
| `GROUND` | The ground. |
| `WALL` | A wall of the track. |
| `OBJECT` | A cone, a tyre stack or another object on the track. |
| `SOLID_BOX` | A solid box of a script. |
| `KART` | A kart. |
| `OTHER` | Something else. |

## Check the bodywork

`context.bodywork_parts(number)` lists the parts of a kart's bodywork that can be damaged. It is empty if the kart isn't on the track.

```rust
use krp_script_hook_sdk::Context;

fn has_lost_the_nassau_panel(context: &Context, number: i32) -> bool {
    let parts = context.bodywork_parts(number);
    parts.iter().any(|part| part.name == "nassau" && part.came_off)
}
```

The fields of `BodyworkPart`:

| Field | Meaning |
| --- | --- |
| `name` | Its name in the bodywork's files, such as `fbumper`, `nassau`, `sidepodleft` or `rbumper`. |
| `damage` | How badly it is damaged: from 0 up to at most 3. |
| `came_off` | It has come off the kart. |
| `pose` | Where it is: on the kart, or where it flies or lies after it came off. |

## Read the session

`context.session()` gives the session that runs. There is none in the menus and in a replay file.

The fields of `Session`:

| Field | Meaning |
| --- | --- |
| `event` | The kind of the event it belongs to, an [`EventKind`](Events-and-Telemetry#kinds-of-events). |
| `kind` | The kind of the session. |
| `group` | Which one of several of its kind, from 0. |
| `state` | How far it is. |
| `time` | In milliseconds, see below. |
| `minutes` | Its length in minutes, `0` if it is given in laps or has none. |
| `laps` | Its length in laps, `0` if it is given in minutes or has none. |
| `conditions` | The sky: `Conditions::CLEAR`, `CLOUDY` or `RAIN`. |
| `air_temperature`, `track_temperature` | In °C. |
| `wind_speed` | In m/s. |
| `wind_direction` | The wind's direction in degrees. |

What `time` counts depends on the session:

| Session | `time` |
| --- | --- |
| Test session | Time passed |
| Timed session that runs | Time left |
| States before a race | Time left |
| Race that runs | Time passed |
| Every state after the end | Time passed |

### Kinds of sessions

`SessionKind::is_race()` tells whether a kind is a race and not run against the clock.

| `SessionKind` | Meaning | Race |
| --- | --- | --- |
| `WAITING` | Before the first session. | |
| `TESTING` | Testing. | |
| `PRACTICE` | Practice. | |
| `QUALIFYING` | Qualifying. | |
| `WARMUP` | The warmup. | |
| `HEAT` | A qualifying heat. | yes |
| `SECOND_CHANCE` | A second-chance heat. | yes |
| `PREFINAL` | The prefinal. | yes |
| `FINAL` | The final, or a challenge's race. | yes |

### States of a session

A test session has `NONE` all the time.

| `SessionState` | Meaning |
| --- | --- |
| `NONE` | There are no states, or it hasn't begun. |
| `RUNNING` | It runs. |
| `LIGHTS` | The start lights of a race. |
| `WARMUP_LAP` | The warm-up lap. |
| `PRE_START` | The karts go to the grid. |
| `OVER` | It is over, but the karts may still be on the track. |
| `COMPLETED` | It is completed, and the next one follows. |
| `ROLLING_START` | The rolling start. |
| `GRID_EDIT` | An admin orders the grid. |
| `GRID_DONE` | The admin is done with the grid. |

To start sessions yourself, see [Sessions and chat](Sessions-and-Chat). To change the weather, see [Weather, light and time](Weather-Light-and-Time).

## Read the standings

`context.standings()` lists the places in the session, the leader first. Drivers who left stay in it. `context.has_finished(number)` tells whether a driver has finished the session.

```rust
use krp_script_hook_sdk::{Color, Context, DriverState};

/// Call this in `frame`.
fn show_standings(context: &mut Context) {
    let drivers = context.drivers();
    let draw = context.draw();
    for (row, standing) in context.standings().iter().take(10).enumerate() {
        let driver = drivers.iter().find(|driver| driver.number == standing.number);
        let name = driver.map_or("?", |driver| &*driver.name);
        let gap = match standing.state {
            DriverState::RACING if standing.gap_laps > 0 => format!("+{} laps", standing.gap_laps),
            DriverState::RACING => format!("+{:.3}", f64::from(standing.gap) / 1000.0),
            _ => "out".to_owned(),
        };
        let text = format!("{} {name} {gap}", standing.position);
        draw.text((40.0, 200.0 + 32.0 * row as f32), 28.0, Color::WHITE, &text);
    }
}
```

The fields of `Standing`:

| Field | Meaning |
| --- | --- |
| `number` | The kart's race number. |
| `position` | The place, from 1. |
| `state` | Whether the driver is still in the race, a `DriverState`. |
| `laps` | Completed laps. |
| `best_lap` | The best lap in milliseconds, `0` without one. |
| `best_lap_number` | The number of the best lap, from 1. |
| `gap` | Behind the leader in milliseconds: in a race at the last crossing of the line, else between the best laps. `0` without a lap. |
| `gap_laps` | Behind the leader in laps, in a race. |
| `penalty` | Time penalties in a race, in milliseconds. |
| `in_pit` | In the pit. |

| `DriverState` | Meaning |
| --- | --- |
| `RACING` | Racing, or not a race. |
| `DID_NOT_START` | Did not start. |
| `RETIRED` | Retired. |
| `DISQUALIFIED` | Disqualified. |

## Read completed laps

`context.laps(number)` lists the laps that a driver has completed in the session. The fields of `Lap`:

| Field | Meaning |
| --- | --- |
| `number` | The kart's race number. |
| `lap` | Which lap, from 1. |
| `is_valid` | It counts. A lap with a missed checkpoint doesn't. |
| `time` | In milliseconds. An invalid lap has one only in a race. |
| `splits` | The two splits, from the start of the lap, in milliseconds; `0` if it wasn't timed. |
| `speed` | At the speed trap, in m/s. |

## Time the current lap

`context.lap_time(number)` tells how long a driver has been driving the current lap, in milliseconds.

In a race the first lap begins with the start. In other sessions the answer is `None`

- before the driver has crossed the finish line for the first time,
- after a visit to the pit until the next crossing.

It is also `None` while no lap counts, such as after the end of a session.

```rust
use krp_script_hook_sdk::Context;

fn lap_clock(context: &Context, number: i32) -> String {
    match context.lap_time(number) {
        Some(time) => format!("{}:{:06.3}", time / 60_000, f64::from(time % 60_000) / 1000.0),
        None => "-:--.---".to_owned(),
    }
}
```

## Find drivers and players

- `context.drivers()` lists the drivers in the event.
- `context.players()` lists everybody on the server, spectators and the player too.

| `Driver` | Meaning |
| --- | --- |
| `number` | The kart's race number. |
| `name` | The driver's name. |
| `kart` | The kart's name. |
| `kart_short` | The kart's short name. |
| `categories` | The kart's categories. |

| `Player` | Meaning |
| --- | --- |
| `id` | The number the server knows the player by. Not the race number. |
| `name` | The player's name. |
| `is_me` | It is the player at this computer. |
| `is_spectator` | Watches and doesn't drive. |
| `number` | The race number of the player's kart, `0` without one. |

## Watch the flags and lights

- `context.flags(number)` gives the flags that a driver is shown. In the pit there are none.
- `context.start_lights()` gives the lights that start a race. Outside a race all are off.
- `context.pit_light()` gives the light at the exit of the pit.

```rust
use krp_script_hook_sdk::{Context, PitLight};

fn warning(context: &Context, number: i32) -> Option<&'static str> {
    if context.flags(number).yellow {
        return Some("Slow kart ahead");
    }
    let is_in_pit = context.kart_state(number).is_none();
    (is_in_pit && context.pit_light() == PitLight::RED).then_some("The pit exit is closed")
}
```

| `Flags` | Meaning |
| --- | --- |
| `yellow` | A kart is slower than 10 m/s on the track, at most 200 m ahead. In a race only after its first 10 seconds. |
| `green` | Such a kart is at most 150 m behind, and none ahead. Also in the first 20 seconds of a warm-up lap. |
| `white` | The last lap is about to start or has just started. |
| `chequered` | The session is over for the driver, or will be at the finish line. |

White and chequered show only near the finish line, from 200 m before to 100 m after it. The blue flag isn't told.

| `StartLights` | Meaning |
| --- | --- |
| `red` | How many red lights are on, from 0 to 4. All 4 are on before a warm-up lap too. |
| `is_green` | The race has been started, in its first 20 seconds. |

| `PitLight` | Meaning |
| --- | --- |
| `OFF` | No session runs, or the race is over. |
| `RED` | Nobody may drive out. |
| `GREEN` | The track is open. |

## Read the rules

`context.rules()` gives what the running event asks of the players, as an `EventRules`. It is `None` without a session, as in a replay file.

| `EventRules` | Meaning |
| --- | --- |
| `rules` | What players may not do, a `Rules`. |
| `has_fixed_setup` | Every kart has the setup of the event. |
| `can_change_fuel` | The fuel can be changed in spite of the fixed setup. |
| `can_change_tyres` | The tyres can be changed in spite of the fixed setup. |
| `can_change_final_ratio` | The final ratio can be changed in spite of the fixed setup. |
| `categories` | The categories of karts that may take part, with `/` between them. |
| `karts` | The ids of karts that may take part besides, with `/` between them. |

The three `can_change` fields say nothing without a fixed setup. If both `categories` and `karts` are empty, all karts may take part.

The players' own games keep to these `Rules`. The names in brackets are those in the server's settings.

| `Rules` | Meaning |
| --- | --- |
| `cockpit_only` | Only the view from the seat (`force_cockpit`). |
| `no_aids` | No driving aids (`no_aids`). |
| `no_tucking` | No tucking in on the straight (`no_tucking`). |
| `limited_tyre_sets` | Worn tyres can't be exchanged for fresh ones (`limited_tyre_sets`). |

## Read the track

`context.track()` gives the track while an event or a replay file is open.

| `TrackInfo` | Meaning |
| --- | --- |
| `id` | The folder's name. |
| `layout` | The layout's folder, empty for the main one. |
| `name` | The name. |
| `length` | The length of the centre line in metres. |
| `finish` | The finish line, in metres along the centre line. |
| `splits` | The two splits, in metres along the centre line. |
| `speed_trap` | The speed trap, in metres along the centre line. |

`context.centre_line()` gives the pieces of the centre line, in driving direction. The fields of `Segment`:

| Field | Meaning |
| --- | --- |
| `length` | In metres. |
| `radius` | In metres, positive for a curve to the right, negative to the left, `0` for a straight. |
| `heading` | The heading at its start, in degrees. |
| `start` | Where it starts. `y` is the height of the centre line there. |

`context.racing_line()` gives the fastest way around the track as a list of `TrackPosition`s, in driving direction. The track's maker has recorded it, and the game shows it with the driving aid for it. The tracks of the game have a point every 4 m. The list is empty if the track has none.

## Find a place along the track

A `TrackPosition` says where something is in terms of the track:

| Field | Meaning |
| --- | --- |
| `along` | Metres from the start of the centre line, which is not the finish line. |
| `beside` | Metres to the right of the centre line; negative to the left. |

- `context.track_position(point)` turns a point in the world into one, or gives `None` if there is no ground.
- `context.track_pose(position)` turns it back into a place on the ground, facing in driving direction. It gives a `Pose` or `None`.

```rust
use krp_script_hook_sdk::{Context, Pose, TrackPosition};

/// A place on the centre line, some metres ahead of a kart.
fn ahead_of(context: &Context, number: i32, metres: f32) -> Option<Pose> {
    let state = context.kart_state(number)?;
    let here = context.track_position(state.pose.position)?;
    let length = context.track()?.length;
    context.track_pose(TrackPosition {
        along: (here.along + metres).rem_euclid(length),
        beside: 0.0,
    })
}

/// How far a kart is past the finish line, in metres.
fn since_finish(context: &Context, number: i32) -> Option<f32> {
    let track = context.track()?;
    let state = context.kart_state(number)?;
    let here = context.track_position(state.pose.position)?;
    Some((here.along - track.finish).rem_euclid(track.length))
}
```

## Find the ground

`context.ground(point)` gives the highest ground below a point, or up to half a metre above it. Walls and objects don't count. Without ground it is `None`.

| `Ground` | Meaning |
| --- | --- |
| `position` | The place. |
| `normal` | Where its surface points. |
| `surface` | What it is made of, a [`Surface`](#surfaces). |
| `rubber` | Rubber on it, 0 to 1. |
| `marbles` | Marbles on it, 0 to 1. |
| `wetness` | How wet it is, 0 to 1. |

## Look for obstacles

`context.cast_ray(from, direction, length)` lists everything solid on a straight way, the nearest first: ground, walls, objects, solid boxes and karts. Each kart is there once, with its nearest part. The direction can have any length but zero.

```rust
use krp_script_hook_sdk::{Context, HitKind, Vec3};

/// How far it is to the next wall or kart in front of a kart, in metres.
fn free_way(context: &Context, number: i32) -> Option<f32> {
    let pose = context.kart_state(number)?.pose;
    let from = pose.point(Vec3::new(0.0, 0.3, 0.0));
    let hits = context.cast_ray(from, pose.forward, 50.0);
    let hit = hits.iter().find(|hit| {
        let is_itself = hit.kind == HitKind::KART && hit.kart == number;
        hit.kind != HitKind::GROUND && !is_itself
    })?;
    Some(hit.distance)
}
```

| `RayHit` | Meaning |
| --- | --- |
| `distance` | How far from the start, in metres. |
| `point` | The place. |
| `normal` | Where the surface points there. |
| `kind` | What it is, a [`HitKind`](#kinds-of-hits). |
| `kart` | The kart's number, if it is one. |

A ray is at most 10,000 m long. For the ground below a point, `context.ground` is cheaper.

## Find pit stalls, the grid and checkpoints

| Function | Gives | Where |
| --- | --- | --- |
| `pit_stalls()` | A `Pose` for the middle of each pit stall, facing as its kart does. The game puts a kart ahead of the middle, with its front wheels at the front end of the stall. | In every event with sessions |
| `grid()` | A `Pose` for each place where the karts stand for the start of a race, the first place first. | Only while the player [is alone](#know-where-the-player-is) |
| `checkpoints()` | The lines that a kart must cross on every lap. | Only while the player is alone: other servers don't send them |

The fields of `Checkpoint`:

| Field | Meaning |
| --- | --- |
| `left` | Its left end, seen in driving direction, on the ground. If there is no ground, it has the height of the centre line. |
| `right` | Its right end. |
| `along` | Where it is along the centre line, in metres, as in `TrackPosition::along`. |
| `penalty` | What it costs in a race to miss it, in milliseconds. The game adds up what was missed in a lap and rounds that up to whole seconds. |

The single cones, barriers and marshals of a track are [track objects](Objects-in-the-World).

## Know where the player is

| Function | Answer |
| --- | --- |
| `screen()` | The path of the open screen, such as `pit/time_trial`. `mtrack` and `mtrackm` are the track, `replay` is a replay. |
| `is_paused()` | Whether the game is paused. It can only be while the player is alone. |
| `is_alone()` | Whether the player is in a session that nobody else can join, such as testing. |

Look at the last part of the path: a replay that is opened from the pit of a server is `chat/replay`.

```rust
use krp_script_hook_sdk::Context;

fn is_driving(context: &Context) -> bool {
    let screen = context.screen();
    let is_track = matches!(screen.rsplit('/').next(), Some("mtrack" | "mtrackm"));
    is_track && !context.is_paused()
}
```

To drive out of the pit or go back to it, see [Changing karts](Changing-Karts#drive-out-of-the-pit-and-back).

## Work with places and directions

`Vec3`, a point or a direction, and `Pose`, a place and how it is turned, are explained on [How scripts work](How-Scripts-Work#places-axes-and-units). So are the [names](How-Scripts-Work#texts-from-the-game) in these structs and the types with [named constants](How-Scripts-Work#codes-numbers-with-names), such as `Surface`.

With them a script can tell where one kart is, seen from another:

```rust
use krp_script_hook_sdk::{Context, Vec3};

/// How far one kart is ahead of another and to its right, in metres.
fn seen_from(context: &Context, me: i32, other: i32) -> Option<(f32, f32)> {
    let me = context.kart_state(me)?.pose;
    let other = context.kart_state(other)?.pose;
    let away: Vec3 = other.position - me.position;
    Some((away.dot(me.forward), away.dot(me.right)))
}
```

## See also

- [Events and telemetry](Events-and-Telemetry), [Changing karts](Changing-Karts), [Sessions and chat](Sessions-and-Chat), [Content and settings](Content-and-Settings)
- Server scripts read karts and sessions [in their own way](Server-Events-and-Karts).
- Examples: [`inspector`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/inspector.rs) writes nearly all of this into the log, [`dashboard`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/dashboard.rs) shows speed, flags and lights, [`rivals`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/rivals.rs) drives along the racing line.
- docs.rs: [`Context`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/struct.Context.html), [`KartState`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/struct.KartState.html)
