krp-script-hook loads into [Kart Racing Pro](https://www.kartracing-pro.com) and runs scripts that you write in Rust. This wiki explains its SDK, the crate [`krp-script-hook-sdk`](https://crates.io/crates/krp-script-hook-sdk).

```rust
use krp_script_hook_sdk::{Color, Context, Result, Script, script};

struct Hello;

impl Script for Hello {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self)
    }

    fn frame(&mut self, context: &mut Context) {
        context.draw().text((40.0, 40.0), 60.0, Color::WHITE, "Hello!");
    }
}

script!(Hello);
```

New here? Build this script with [Getting started](Getting-Started), then read [How scripts work](How-Scripts-Work).

If you only want to use scripts or run a server, see the [README](https://github.com/fynnhaupt/krp-script-hook#readme).

## Two kinds of script

| | Script | Server script |
| --- | --- | --- |
| Runs in | The game of a player who has the hook | A dedicated server started with `krp-server.exe` |
| Is made with | `script!` and `krp_script_hook_sdk::Script` | `server_script!` and `krp_script_hook_sdk::server::Script` |
| Is for | What one player sees, hears and drives | What holds for everybody: rules, commands, sessions, weather |
| Starts with | [Getting started](Getting-Started) | [Server scripts: getting started](Server-Getting-Started) |

The two can [work together](Messages-and-Shared-State): a server script and the script of the same name in the players' games send each other messages.

## What do you want to do?

| In a player's game | Page |
| --- | --- |
| Hear about laps, flags, crashes and sessions | [Events and telemetry](Events-and-Telemetry) |
| Read karts, standings and the track | [Reading the game](Reading-the-Game) |
| React to keys, the mouse, wheels and pads | [Input](Input) |
| Draw texts, shapes and images over the picture | [Drawing on the screen](Drawing-on-the-Screen) |
| Show a window with buttons and sliders | [Panels](Panels) |
| Put models, shapes and lamps into the world | [Objects in the world](Objects-in-the-World) |
| Make smoke, sparks, confetti and trails | [Particles and trails](Particles-and-Trails) |
| Move the camera, add a mirror, hide the HUD | [Cameras and HUD](Cameras-and-HUD) |
| Play sounds and music, or change the game's | [Sound](Sound) |
| Steer, push and move karts, or change power and grip | [Changing karts](Changing-Karts) |
| Load and change setups and tyres | [Setups and tyres](Setups-and-Tyres) |
| Add karts that the script drives, or ghosts | [Spawned karts and ghosts](Spawned-Karts-and-Ghosts) |
| Change the weather, the light and the speed of time | [Weather, light and time](Weather-Light-and-Time) |
| Start sessions, give penalties, use the chat | [Sessions and chat](Sessions-and-Chat) |
| Open, steer and save replays | [Replays](Replays) |
| List installed karts and tracks, change how karts look | [Content and settings](Content-and-Settings) |

| On a dedicated server | Page |
| --- | --- |
| Follow drivers, laps and karts | [Events and karts](Server-Events-and-Karts) |
| Greet, mute, kick, ban or refuse players | [Players and chat](Server-Players-and-Chat) |
| Add commands for the chat and let players vote | [Commands and polls](Server-Commands-and-Polls) |
| Run a race evening: grids, penalties, tracks | [Sessions and races](Server-Sessions-and-Races) |
| Change the weather and the wetness of the track | [Weather and track](Server-Weather-and-Track) |
| Show texts and change karts in the players' games | [Acting on players](Server-Acting-on-Players) |

## More

- [Examples](Examples): complete scripts to start from.
- [Troubleshooting](Troubleshooting): when a script doesn't load or doesn't do what it should.
- [docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/): every type and function with its exact signature.
- [Changelog](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/CHANGELOG.md) of the SDK. The wiki describes the newest state of the repository, which can be a little ahead of the released version.
- [Issues](https://github.com/fynnhaupt/krp-script-hook/issues): report a bug or ask for something.
