A script can change the weather and the light, let time go slower or faster, and pause the game. All of it is for the player's own game.

The first script that holds the weather, the light, the time or the pause keeps it. Others get `Error::Taken`. It goes back when the script releases it or stops, or when the event closes.

| What | Alone | On a server |
| --- | --- | --- |
| Weather | yes | only for the player's own game |
| Light | yes | yes |
| Time and pause | yes | no |

"Alone" means that `context.is_alone()` is true: nobody else can join the session, as in testing.

## Change the weather

`context.weather()` gives the weather of now. It is `None` while no event with sessions is open. `hold_weather` changes it, and `release_weather` gives it back.

```rust
use krp_script_hook_sdk::{Conditions, Context, Result, Weather};

/// Lets it rain, with some wind.
fn rain(context: &mut Context) -> Result<()> {
    context.hold_weather(&Weather {
        wind_speed: 5.0,
        wind_direction: 90.0,
        ..Weather::new(Conditions::RAIN)
    })
}
```

| Field of `Weather` | Unit and range | Meaning |
| --- | --- | --- |
| `conditions` | `Conditions` | The sky, with its light and fog. In rain the track gets wet by itself, otherwise it dries |
| `air_temperature` | °C, -50 to 60 | Cools the engine and the tyres. The engine gets more out of cold air |
| `track_temperature` | °C, -50 to 100 | Counts for the tyres on a wet track |
| `wind_speed` | m/s, 0 to 50 | How strong the wind is |
| `wind_direction` | degrees, -360 to 360 | Where the wind comes from: `0` is +z, `90` is +x |
| `wetness` | 0 to 1 | How wet the track is |

`Conditions` is `CLEAR`, `CLOUDY` or `RAIN`.

`Weather::new(conditions)` is what the game would make of this sky by itself, without wind:

| Conditions | Air | Track | Wetness |
| --- | --- | --- | --- |
| `CLEAR` | 20 °C | 33 °C | 0 |
| `CLOUDY` | 16 °C | about 18.5 °C | 0 |
| `RAIN` | 14 °C | about 16 °C | 1 |

- You can call `hold_weather` again at any time to change any part.
- Another sky makes the game stand still for about 0.1 seconds.
- The track is as wet as you say within two seconds. From then on it dries or gets wetter by itself.

### On somebody else's server

It changes only the player's own game: the sky, the light, and what the player's own kart feels. The track stays as wet as you say there. If a script on the server changes the weather meanwhile, the player has that one after your release. To change the weather for all, use a server script, see [Server weather and track](Server-Weather-and-Track).

## Change the light

`context.light()` gives the light of the world, while a track is open. `hold_light` changes it, and `release_light` gives it back. The light can change on every frame.

`Light::at_hour(hour)` is a believable light for an hour of the day, from 0 to 24. The sun rises at 6 and sets at 18. Nights are blue, so that one can still drive. `Light::default()` is noon.

```rust
use krp_script_hook_sdk::{Context, Light, Result};

/// Lets a day pass in two minutes. Call it in `frame`.
fn pass_day(context: &mut Context, hour: &mut f32) -> Result<()> {
    *hour = (*hour + 24.0 * context.elapsed() / 120.0) % 24.0;
    context.hold_light(&Light::at_hour(*hour))
}
```

| Field of `Light` | Meaning |
| --- | --- |
| `sun` | The direction towards the sun, of any length but not zero |
| `sun_color` | The colour of the sunlight, black for none |
| `ambient` | The light that comes from everywhere |
| `fog_density` | How thick the fog is, from 0 to 1: `0.002` is a slight haze |
| `fog` | The colour of the fog |
| `sky` | What the picture of the sky is multiplied with. White leaves it as it is |

Of the colours, alpha doesn't count. Their parts can go from 0 to 10.

Karts, the sky and most of the ground follow at once. Some things are marked as fixed by the track's maker, such as walls, trees and on some tracks the paddock. For these the game stands still for about 15 ms. So they follow once the light stands still, and every 3 seconds while it changes.

For single lights in the world, see lamps in [Objects in the world](Objects-in-the-World).

## Slow time down or speed it up

`context.hold_time(speed)` changes how fast time goes: `0` is standing still, `1` normal and `2` the most. `release_time` ends it.

```rust
use krp_script_hook_sdk::{Context, Key};

/// Slow motion while N is down. Call it in `frame`.
fn slow_motion(context: &mut Context) {
    let key = context.key(Key::N);
    if key.was_pressed {
        if let Err(error) = context.hold_time(0.5) {
            context.log().info(error.to_string());
        }
    } else if !key.is_down {
        context.release_time();
    }
}
```

- It works only while the player is alone.
- The karts, the session clock and the lap times go along. So a lap keeps its normal time.
- The camera, the menus and `context.elapsed()` don't.
- Below about `0.2` it looks jerky, as the game simulates in steps of 2 ms.

## Pause the game

`context.hold_pause()` pauses the game without its pause menu. Scripts, camera and drawing go on. `release_pause` lets the game go on. If the player has the pause menu open, it stays paused.

```rust
use krp_script_hook_sdk::{Context, Result};

/// Stops the game to show something, or lets it go on.
fn show_help(context: &mut Context, is_shown: bool) -> Result<()> {
    if is_shown {
        context.hold_pause()
    } else {
        context.release_pause();
        Ok(())
    }
}
```

It works only while the player is alone, and not while the session is still loading. `context.is_paused()` tells whether the game is paused.

## See also

- [Server weather and track](Server-Weather-and-Track)
- [Sessions and chat](Sessions-and-Chat)
- [Particles and trails](Particles-and-Trails)
- Example: [day_and_night](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/day_and_night.rs)
- [API reference on docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
