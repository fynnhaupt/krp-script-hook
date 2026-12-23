A server script can do a few things in the games of the players: show texts, play tones, change values of their karts and hide parts of the game's HUD. The players need krp-script-hook, but no script of their own.

It works also where the server forbids scripts of players with `--no-player-scripts`. Nothing else is possible this way: no files, no code, no steering, and nothing of a player's profile changes.

## Find out who can be reached

`Event::HookReady(player)` tells that a player can be reached, a moment after `Event::PlayerJoined`. `context.can_act_on(id)` asks for it. Without krp-script-hook, or with a version from before this, a player never can.

```rust
use krp_script_hook_sdk::server::Context;

/// The names of all drivers whose karts can't be changed.
fn unreachable(context: &Context) -> Vec<String> {
    context
        .players()
        .iter()
        .filter(|player| !player.is_spectator && !context.can_act_on(player.id))
        .map(|player| player.name.to_string())
        .collect()
}
```

**For a fair race, look at who can't be reached before you change the karts of the others.**

To know whether a function below works, use `can_act_on`. Which version of krp-script-hook a player has is what `context.hook_version(id)` tells, see [Versions](Messages-and-Shared-State#versions).

## Choose one player or all

The first argument of each function is `to`:

- `Some(player.id)` is one player. It is an error if that player isn't there or can't be reached.
- `None` is everybody, also those who join later. It works also while nobody can be reached, except for tones.

What is for one player goes before what is for all. If another server script holds the same kart value or HUD part for this player or for all, the function fails with `Error::Taken`. With `None` it fails even if the other script holds it for only one player.

## Show a text

`context.show_text(to, name, &text)` shows a line of text until its time is over or `hide_text(to, name)` takes it away. The name is only for this script. The same name again changes the text, its place or its time.

```rust
use krp_script_hook_sdk::server::{Context, Event, ScreenText};
use krp_script_hook_sdk::{Color, Result, SessionState};

fn show_race_control(context: &mut Context, event: &Event) -> Result<()> {
    match event {
        Event::SessionState(SessionState::LIGHTS) => {
            let text = ScreenText {
                color: Color::YELLOW,
                size: 72.0,
                ..ScreenText::new("Get ready")
            };
            context.show_text(None, "start", &text)
        }
        Event::SessionState(SessionState::RUNNING) => {
            context.hide_text(None, "start");
            Ok(())
        }
        Event::Penalty { number, time, .. } => {
            let player = context.player_with_number(*number);
            let Some(player) = player.filter(|player| context.can_act_on(player.id)) else {
                return Ok(());
            };
            // 0 stands for the last place
            let line = if *time == 0 {
                "Penalty: last place".to_owned()
            } else {
                format!("Penalty: {} s", time / 1000)
            };
            let text = ScreenText {
                color: Color::RED,
                seconds: Some(5.0),
                ..ScreenText::new(&line)
            };
            context.show_text(Some(player.id), "penalty", &text)
        }
        _ => Ok(()),
    }
}
```

`ScreenText::new(text)` is white and bold in the middle of the upper half, and stays until it is taken away. Its fields:

| Field | Meaning | `new` gives |
| --- | --- | --- |
| `text` | One line, with at most 200 bytes. Not empty | |
| `at` | Where it is, from `(0, 0)` at the top left to `(1, 1)` at the bottom right, as screens differ in width | `(0.5, 0.2)` |
| `size` | The height of the line, from 10 to 200. The screen is 1080 high | `48` |
| `font` | A `Font`: `NORMAL`, `BOLD` or `MONO` | `BOLD` |
| `align` | Which part of the text is at the place, an `Align`: `LEFT`, `CENTER` or `RIGHT` | `CENTER` |
| `color` | A [`Color`](Drawing-on-the-Screen) | `WHITE` |
| `seconds` | After how many seconds it goes, up to a day. `None`: it stays | `None` |

- A player can have 16 texts at a time from all server scripts together. More give an error.
- The name has at most 64 bytes.
- The texts lie below what the player's own scripts draw. They aren't visible in a headset.

## Play a tone

`context.play_tone(to, &tone)` plays a tone. `Tone::new(frequency, seconds)` makes one at full volume.

| Field of `Tone` | Range |
| --- | --- |
| `frequency` | 50 to 5000 Hz |
| `seconds` | 0.02 to 5 seconds |
| `volume` | 0 to 1. The player's own volume applies to it too |

```rust
use krp_script_hook_sdk::server::{Context, Tone};

/// A short, quiet signal for everybody.
fn beep(context: &mut Context) {
    let tone = Tone {
        volume: 0.5,
        ..Tone::new(880.0, 0.2)
    };
    // Also fails if nobody has the hook
    if let Err(error) = context.play_tone(None, &tone) {
        context.log().info(error.to_string());
    }
}
```

- Up to 8 tones play at a time for each player.
- How soon a tone is heard depends on the connection. So tones one after the other can come closer together or further apart.
- A tone ends early if the script stops.
- It fails if too much plays or was sent already, and for all, if nobody can be reached. For all it still goes to everybody else, and the error names who doesn't hear it. Players who can't be reached don't count.

## Change values of a kart

`context.hold_kart_value(to, value, amount)` holds a value of the player's own kart until `release_kart_value(to, value)`. It stays also when the kart is back in the pit or another one.

```rust
use krp_script_hook_sdk::server::{Context, PlayerId};
use krp_script_hook_sdk::{KartValue, Result};

/// 10 kg more for the winner of the last race.
fn give_success_ballast(context: &mut Context, winner: PlayerId) -> Result<()> {
    context.hold_kart_value(Some(winner), KartValue::BALLAST, 10.0)?;
    context.send_chat_to(winner, "You drive with 10 kg of ballast now.")
}
```

These values can be held:

| `KartValue` | Meaning | Range |
| --- | --- | --- |
| `DRAG` | The drag coefficient, about 0.8 | 0 to 100 |
| `LIFT` | The lift coefficient. Less than zero presses the kart down | -100 to 100 |
| `POWER` | The engine's torque as a multiple of its own | 0 to 20 |
| `REV_LIMIT` | The engine speed where the limiter cuts in, in revolutions per minute | 0 to 30,000 |
| `FRONT_GRIP`, `REAR_GRIP` | The grip of these tyres on every ground, as a multiple of their own | 0 to 20 |
| `WALLS` | `0` lets the kart drive through walls and objects | 0 or 1 |
| `IGNITION` | `0` stops the engine and keeps it off | 0 or 1 |
| `FROZEN` | `1` keeps the kart where it is | 0 or 1 |
| `KARTS` | `0` lets the kart drive through all other karts: ghost mode | 0 or 1 |
| `BALLAST` | Extra weight in kg | 0 to 500 |
| `FINAL_DRIVE` | Teeth of the rear sprocket for each of the front one. More makes the kart quicker and lowers its top speed | 1 to 50 |
| `CLUTCH_TORQUE` | The most torque that the clutch carries, in Nm. Only for karts with a clutch | 0 to 1000 |
| `FRONT_STIFFNESS` | The stiffness of the chassis at both front wheels, as a multiple of its own | 0.1 to 5 |
| `WHEEL_DRAG` | The friction of the wheel bearings, about 0.5. More brakes the kart | 0 to 100 |
| `SLIPSTREAM` | `1` gives karts behind this one a slipstream. Only karts that are simulated on the same computer get it | 0 or 1 |

The other values of [`KartValue`](Changing-Karts), such as the fuel, can only be set once by a script in the player's game. A server can't change them.

- A value that the player's kart doesn't have, such as the clutch of one without, changes nothing.
- A fixed setup in `server.ini` doesn't limit this.
- **Values far from the usual ones can damage the kart.** Much ballast, for example, can tear its bumpers off, and those don't come back with the release.
- After `IGNITION` or no `POWER` the engine may stand still, and the player has to start it.

### Let karts drive through each other

Everybody drives with a held value in the own game only. So ghost mode is for all: hold `KARTS` at `0` with `None`. A player for whom it isn't held can still be pushed, and the server still records the hits.

```rust
use krp_script_hook_sdk::server::Context;
use krp_script_hook_sdk::{Error, KartValue, Result};

fn set_ghost_mode(context: &mut Context, is_on: bool) -> Result<()> {
    if !is_on {
        context.release_kart_value(None, KartValue::KARTS);
        return Ok(());
    }
    let is_missing = context
        .players()
        .iter()
        .any(|player| !player.is_spectator && !context.can_act_on(player.id));
    if is_missing {
        return Err(Error::new("Not every driver has the hook"));
    }
    context.hold_kart_value(None, KartValue::KARTS, 0.0)
}
```

## Hide parts of the HUD

`context.hide_hud(to, part)` hides a part of the game's own HUD, whatever the player has chosen, until `release_hud(to, part)`. The player's choice comes back unchanged.

| `HudPart` | What it is |
| --- | --- |
| `DASH` | The dash in the corner. Not the one on the steering wheel |
| `NAMES` | Place and name above the other karts |
| `FLAGS` | The flags. If you hide them, tell the drivers in another way what they say |
| `FRAME_RATE` | The frame rate |

```rust
use krp_script_hook_sdk::server::Context;
use krp_script_hook_sdk::{HudPart, Result};

/// Nobody sees who is around.
fn start_blind_race(context: &mut Context) -> Result<()> {
    context.hide_hud(None, HudPart::NAMES)
}
```

## How long it lasts

- What is held for all stays until the script releases it or stops, also when [the event starts again](Server-Sessions-and-Races#start-the-event-again).
- What is held for one player ends too when the player leaves. A restart of the event counts as that, so hold it anew at `Event::HookReady`.
- The player's own settings are back then, and when the connection ends.
- If the server is killed or its network fails, the player's game doesn't notice, and all of it stays until the player leaves.
- Only the newest state counts. At most 4 KiB per second go to each player, so if something changes faster than that, the player doesn't see all steps.

## Who goes first

**The player's own scripts go first.** A kart value or a part of the HUD that one of them holds stays with it, and the server script isn't told. As soon as that one lets go, the server's counts.

Where it matters, start the server with [`--no-player-scripts`](Server-Getting-Started#start-the-server). Even then a changed hook can leave out everything, so this is no protection against cheating.

The player's hook checks everything again, and the player's log says what the server does.

## See also

- [Messages and shared state](Messages-and-Shared-State) to do more, with a script of your own in the players' games
- [Changing karts](Changing-Karts), [Drawing on the screen](Drawing-on-the-Screen) and [Cameras and HUD](Cameras-and-HUD) for the same in a player's game
- Example: [`server_ghost_start`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_ghost_start.rs) switches ghost mode on for the start of a race, with a countdown and tones
- [Acting on a player's game](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/index.html#acting-on-a-players-game) on docs.rs
