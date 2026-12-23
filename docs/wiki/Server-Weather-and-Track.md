A server script can change the weather and the wetness of the track while drivers are on it. It can also ask where the track goes, what the ground is like, and where the checkpoints, pit stalls and grid places are.

All of this works while the server has an event. The lists are empty and the answers `None` otherwise.

## Change the weather

`context.hold_weather(&weather)` changes the weather of the running event, also for its next sessions, until `release_weather`. Every part can be changed again at any time.

```rust
use krp_script_hook_sdk::server::Context;
use krp_script_hook_sdk::{Conditions, Result, Weather};

/// Light rain with wind on a track that is only damp at first.
fn start_drizzle(context: &mut Context) -> Result<()> {
    context.hold_weather(&Weather {
        air_temperature: 12.0,
        wind_speed: 4.0,
        wind_direction: 90.0,
        wetness: 0.2,
        ..Weather::new(Conditions::RAIN)
    })?;
    context.send_chat("It begins to rain.")
}
```

`Weather::new(conditions)` gives what the game would make of this sky: 20 °C and dry, a bit colder with clouds, and 14 °C on a wet track in rain, all without wind.

| Field | Meaning and range |
| --- | --- |
| `conditions` | The sky, with its light and fog: `Conditions::CLEAR`, `CLOUDY` or `RAIN` |
| `air_temperature` | -50 to 60 °C |
| `track_temperature` | -50 to 100 °C |
| `wind_speed` | 0 to 50 metres per second |
| `wind_direction` | Where the wind comes from, in degrees from -360 to 360: `0` is +z, `90` is +x |
| `wetness` | How wet the track is, from `0` to `1` |

- The first script that holds the weather keeps it. For others `hold_weather` fails with `Error::Taken`.
- `release_weather()` brings the server's own weather back, and makes the track as wet as it was before. The same happens when the script stops.
- **An event that starts again gets the weather of its settings.** Hold it anew at `Event::EventStarted` if it should stay.
- The track is as wet as `wetness` says at first, and then goes on by itself, as described [below](#change-how-wet-the-track-is). It is set again only when that number changes.
- Who joins later has the weather of that moment.

### What players get of it

- **With the hook** in the player's game, all of it is there within about two seconds: sky, light, temperatures, wind and the density of the air. That works with `--no-player-scripts` too. Another sky makes the game stand still for about 0.1 seconds.
- **Without the hook**, or with a version that doesn't know this yet, only the wet track is there at once. The sky, the wind and the air stay as they were until the next session begins.

So for a fair race, change the weather between two sessions, or change only the wetness.

A script in a player's game can hold a [weather of its own](Weather-Light-and-Time) there, which goes first.

## Change how wet the track is

| Function | What it does |
| --- | --- |
| `track_wetness()` | How wet the track is as a whole, from `0` to `1` |
| `set_track_wetness(wetness)` | Makes the whole track as wet as this, from `0` to `1`. The dry line that the karts have made is gone with it |

From then on the game goes on by itself: in rain the track gets wetter, from dry to wet in about 20 minutes. Otherwise it dries, in some hours. So a script that wants a track to dry within minutes has to do it in steps:

```rust
use krp_script_hook_sdk::Result;
use krp_script_hook_sdk::server::Context;

/// Dries the track in about ten minutes. Call it every 30 seconds.
fn dry_a_bit(context: &mut Context) -> Result<()> {
    match context.track_wetness() {
        Some(wetness) if wetness > 0.0 => context.set_track_wetness((wetness - 0.05).max(0.0)),
        _ => Ok(()),
    }
}
```

- Water changes the grip at once, but not the tyres, which each driver has to choose in the pit.
- Each call removes the dry line, so don't call it in every frame.
- While another script holds the weather, it fails with `Error::Taken`.
- `ground` tells the wetness of one place, which karts may have driven dry.

## Clean the track

`context.reset_track_surface()` puts the ground back to what the track came with: the rubber on the line and the marbles beside it go. The track stays as wet as it is, and soft ground stays as it was driven.

If `[dynamicsurface]` in `server.ini` has `disable=1`, the track has neither rubber nor marbles, so nothing happens.

Changes to the ground reach a driver within seconds. Rubber and marbles arrive as soon as the driver is on the track.

```rust
use krp_script_hook_sdk::server::{Context, Event};

/// Each race begins on a clean track.
fn clean_before_race(context: &mut Context, event: &Event) {
    if let Event::SessionStarted { kind, .. } = event
        && kind.is_race()
        && let Err(error) = context.reset_track_surface()
    {
        context.log().warning(error.to_string());
    }
}
```

## Ask where something is on the track

These work as in a [player's game](Reading-the-Game), where the fields of `Segment`, `Ground` and `TrackPosition` are described.

| Function | What it gives |
| --- | --- |
| `centre_line()` | The pieces of the track's centre line, as `Segment`, in driving direction |
| `ground(below)` | The highest ground below a point, or up to half a metre above it, as `Ground`: the surface, rubber, marbles and wetness. Walls and objects don't count. `None` without ground |
| `track_position(point)` | Where a point is along the track, as `TrackPosition`: `along` in metres from the start of the centre line, `beside` in metres to the right of it, negative to the left. `None` without ground |
| `track_pose(position)` | The place on the ground of such a position, facing in driving direction |

`along` doesn't start at the finish line. [`track()`](Server-Sessions-and-Races#ask-for-the-track-and-the-tracks-of-the-server) has `finish`, the place of the finish line in the same metres.

This looks how wet the line is in steps of 50 metres:

```rust
use krp_script_hook_sdk::TrackPosition;
use krp_script_hook_sdk::server::Context;

/// The wettest place on the middle of the track: metres along it, and the wetness.
fn wettest_place(context: &Context) -> Option<(f32, f32)> {
    let length = context.track()?.length;
    (0..(length / 50.0) as i32)
        .filter_map(|step| {
            let along = step as f32 * 50.0;
            let position = TrackPosition { along, beside: 0.0 };
            let place = context.track_pose(position)?.position;
            Some((along, context.ground(place)?.wetness))
        })
        .max_by(|(_, one), (_, other)| one.total_cmp(other))
}
```

## Find places on the track

| Function | What it gives |
| --- | --- |
| `checkpoints()` | The lines that a kart must cross on every lap, in the order of the track's file |
| `pit_stalls()` | The middle of each pit stall, facing as its kart does. The game puts a kart ahead of the middle, with its front wheels at the front end of the stall |
| `grid()` | The middle of each place of the starting grid, the pole first, facing as its kart does. Who starts there tells [`starting_grid()`](Server-Sessions-and-Races#order-the-starting-grid) |

**Checkpoints are the game's only track limits**: whoever misses one has cut. A `Checkpoint` has these fields:

| Field | Meaning |
| --- | --- |
| `left`, `right` | The ends of the line, seen in driving direction, on the ground. Without ground they have the height of the centre line |
| `along` | Where it is along the centre line, in metres |
| `penalty` | What it costs in a race to miss it, in milliseconds. The game adds up what was missed in a lap and rounds that up to whole seconds |

A script can look for karts at such a place:

```rust
use krp_script_hook_sdk::server::Context;

/// The race numbers of the karts within two metres of the middle of a grid place.
fn on_the_pole(context: &Context) -> Vec<i32> {
    let Some(pole) = context.grid().first().copied() else {
        return vec![];
    };
    context
        .karts()
        .iter()
        .filter(|kart| (kart.pose.position - pole.position).length() < 2.0)
        .map(|kart| kart.number)
        .collect()
}
```

Where a kart is comes from the player's own game, so it is [no proof](Server-Events-and-Karts#read-the-full-state-of-a-kart).

## See also

- [Sessions and races](Server-Sessions-and-Races) for the weather of a whole new event, [Events and karts](Server-Events-and-Karts)
- [Reading the game](Reading-the-Game) and [Weather, light and time](Weather-Light-and-Time) for the same in a player's game
- Examples: [`server_showers`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_showers.rs) lets showers pass over the track, [`server_track_limits`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_track_limits.rs) finds karts beside the track
- [`server::Context`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/struct.Context.html) on docs.rs
