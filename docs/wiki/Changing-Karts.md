A script can steer, push, place and move karts, and change what they are made of, such as their power, grip and weight. It can also change gravity and the density of the air.

For setups and tyre sets, see [Setups and Tyres](Setups-and-Tyres). For karts of your own, see [Spawned Karts and Ghosts](Spawned-Karts-and-Ghosts).

## Which karts you can change

The functions here take a kart's race number. They work for karts that are simulated on this computer:

- the player's own kart, from `Context::player_kart`
- [spawned karts](Spawned-Karts-and-Ghosts), by their negative number

The karts of other players and those in a replay are not simulated here. For them you get an error, and `kart_value` returns `None`.

`hold_control` and `hold_aid` have no kart number: they always act on the player's kart.

## Set once or hold

There are two ways to change something:

| | What happens | Examples |
| --- | --- | --- |
| **Set once** | The simulation goes on from the new value. Nothing goes back by itself. | fuel, engine speed, position, velocity |
| **Hold** | It stays as the script sets it, until the script releases it or stops. Then it goes back. | controls, aids, power, grip, gravity |

- What a script holds belongs to it. Another script that wants the same gets `Error::Taken` with the name of the owner.
- Call the function again to change what you hold.
- Forces and torques are held too, but they have no single owner: those of all scripts add up.
- If the player changes to another kart and keeps the race number, a held kart value applies to the new kart too.
- A [server script](Server-Acting-on-Players) can hold values of the player's kart as well. It gives way to the scripts in the player's game: you get the value, and the server has it again after your release.

## Online: your changes are real for everybody

On a server, scripts run only if the server allows them; see [How Scripts Work](How-Scripts-Work#on-a-server). If they run, almost everything on this page works there too. **The other players see what the kart does, and it counts in the results. The server does not check it.** So a careless script can spoil a race. Ask `Context::is_alone` if your script should only work offline:

```rust
use krp_script_hook_sdk::{Context, Error, KartValue, Result};

fn more_power(context: &mut Context) -> Result<()> {
    if !context.is_alone() {
        return Err(Error::new("more power is only for test sessions"));
    }
    if let Some(kart) = context.player_kart() {
        context.set_kart_value(kart.number, KartValue::POWER, 1.5)?;
    }
    Ok(())
}
```

The [rules of the event](Reading-the-Game#read-the-rules) also count for scripts. These things are refused:

| What | When |
| --- | --- |
| `hold_aid` for `AUTO_SHIFT`, `BRAKE_HELP`, `TRACTION_HELP` and `SHIFT_HELP` | The server allows no driving aids |
| `FUEL` of the player's kart | The event has a fixed setup, and the server doesn't leave the fuel free |
| `PRESSURE_...` of the player's kart | The event has a fixed setup, and the server doesn't leave the tyres free |
| `FINAL_DRIVE` of the player's kart | The event has a fixed setup, and the server doesn't leave the final ratio free |
| `drive_out` and `go_to_pit` | Everywhere but in a test session alone |

A `FINAL_DRIVE` that you hold already has no effect while such a rule applies. Spawned karts take everything.

## Hold a driving control

`hold_control` sets a control of the player's kart. The player's own input for it no longer counts, until `release_control`.

```rust
use krp_script_hook_sdk::{Context, Control, Result};

/// Lets the kart roll to a stop, or gives the pedals back.
fn set_safety_stop(context: &mut Context, is_on: bool) -> Result<()> {
    if is_on {
        context.hold_control(Control::THROTTLE, 0.0)?;
        context.hold_control(Control::BRAKE, 0.3)?;
    } else {
        context.release_control(Control::THROTTLE);
        context.release_control(Control::BRAKE);
    }
    Ok(())
}
```

| Control | Values |
| --- | --- |
| `STEER` | -1 (left) to 1 (right) |
| `THROTTLE`, `BRAKE`, `FRONT_BRAKES`, `CLUTCH` | 0 to 1 |
| `STARTER` | `1` starts the engine, `-1` stops it |
| `TUCK`, `PUSH`, `AIR_CHOKE`, `RADIATOR_ARM_COVER` | `0` or `1` |
| `RAISE_ARM`, `COMPLAIN`, `WIN_GESTURE`, `ANGRY_GESTURE`, `THUMBS_UP`, `VISOR_WIPE` | `0` or `1` |

A value outside its range is an error, and so is any other control. To shift, use [`shift`](#shift-gears).

The last row are gestures:

- A raised arm stays up as long as it is held. The others begin again and again.
- The driver does one gesture at a time, and none while he is tucked in or has the hand somewhere else.
- If several are held, the first one counts. The player's own gestures don't count then.

To read what the player does, see [Input](Input).

## Switch a driving aid

`hold_aid` switches an aid of the player's kart on or off, whatever the player has chosen in the game's settings. `release_aid` leaves it to those settings again.

```rust
use krp_script_hook_sdk::{Aid, Context, Result};

/// Automatic shifting, but the driver handles throttle and clutch himself.
fn only_shift(context: &mut Context) -> Result<()> {
    context.hold_aid(Aid::AUTO_SHIFT, true)?;
    context.hold_aid(Aid::SHIFT_HELP, false)
}
```

| `Aid` | What it does |
| --- | --- |
| `AUTO_SHIFT` | Shifts by itself. The game then also switches `SHIFT_HELP` on; hold both to have one without the other. |
| `BRAKE_HELP` | Keeps the wheels from locking |
| `TRACTION_HELP` | Keeps the rear wheels from spinning |
| `SHIFT_HELP` | Handles throttle and clutch while shifting |
| `AUTO_CLUTCH` | Handles the clutch when the engine is slow |
| `AUTO_IDLE` | Keeps the engine running without throttle |
| `AUTO_TYRE_CHANGE` | Fresh tyres when the kart leaves the pit |

For a spawned kart, use [`SpawnedKart::set_aid`](Spawned-Karts-and-Ghosts#drive-it).

## Shift gears

`shift(kart, up)` shifts up or down, as the player would. `KartValue::GEAR` puts a gear in at once. Both need a kart with a gearbox that is on the track.

```rust
use krp_script_hook_sdk::{Context, KartValue, Result};

/// Shifts up, but never from neutral.
fn shift_up(context: &mut Context, kart: i32) -> Result<()> {
    match context.kart_value(kart, KartValue::GEAR) {
        Some(gear) if gear >= 1.0 => context.shift(kart, true),
        _ => Ok(()),
    }
}
```

## Put a kart somewhere

| Function | What it does |
| --- | --- |
| `place_kart(kart, position, heading)` | Puts the kart on the ground, standing. Fuel, temperatures, wear and damage stay. |
| `reset_kart(kart, position, heading)` | The same, but the kart is as new: fuel, temperatures and tyres as when it leaves the pit, no damage, all parts on. |
| `move_kart(kart, &pose)` | Moves and turns the kart. Its speed stays and turns with it, so this works while it drives or flies. |

The heading is in degrees, as in `Pose::upright`: 0 looks along `+z`, 90 along `+x`. See [Places, axes and units](How-Scripts-Work#places-axes-and-units).

The height of the position only says from where to look for the ground. A metre above is fine. All three fail where there is no ground.

A kart that isn't on the track yet is put there as new, also by `place_kart`. `move_kart` needs a kart on the track.

```rust
use krp_script_hook_sdk::{Context, Result, Vec3};

/// Repairs the player's kart where it stands.
fn repair(context: &mut Context) -> Result<()> {
    let Some(kart) = context.player_kart().map(|kart| kart.number) else {
        return Ok(());
    };
    let Some(state) = context.kart_state(kart) else {
        return Ok(());
    };
    let above = state.pose.position + Vec3::new(0.0, 1.0, 0.0);
    context.reset_kart(kart, above, state.pose.heading())
}
```

## Change its velocity

| Function | Unit | Axes | Most in each part |
| --- | --- | --- | --- |
| `set_velocity(kart, velocity)` | metres per second | of the world | 300 |
| `set_angular_velocity(kart, velocity)` | radians per second | of the kart: right, up, forward | 50 |

Both need a kart on the track. `set_velocity` turns the wheels along. A turn from `set_angular_velocity` only lasts in the air: on the ground the tyres stop it.

To hit a kart once, add to the velocity it has. Upwards, it jumps:

```rust
use krp_script_hook_sdk::{Context, Result, Vec3};

fn jump(context: &mut Context, kart: i32) -> Result<()> {
    let Some(state) = context.kart_state(kart) else {
        return Ok(());
    };
    context.set_velocity(kart, state.velocity + Vec3::new(0.0, 5.0, 0.0))
}
```

## Push and turn a kart

A held force pushes the kart in every step of the simulation, whatever the frame rate. It lasts until `release_force`.

| Function | Unit | Axes | Most in each part | Has no more effect beyond |
| --- | --- | --- | --- | --- |
| `hold_force(kart, force)` | newtons | of the world | 20,000 | 300 m/s |
| `hold_torque(kart, torque)` | newton metres | of the kart: right, up, forward | 5,000 | 50 rad/s |

- A force acts on the whole kart with its driver, so it neither turns nor bends it. For a push at a point, add the torque that it causes.
- The kart speeds up by force / mass. With its driver it has about 170 kg, so 1700 N push it as strongly as gravity.
- On the ground, the tyres work against a torque.
- A [frozen](#hold-a-kart-value) kart isn't pushed or turned until it is free again.
- `release_torque` ends a torque.

```rust
use krp_script_hook_sdk::{Context, Result};

/// Pushes the kart forward while `is_on`. Call it in every frame, as the kart turns.
fn boost(context: &mut Context, kart: i32, is_on: bool) -> Result<()> {
    match context.kart_state(kart) {
        Some(state) if is_on => context.hold_force(kart, state.pose.forward * 1500.0),
        _ => {
            context.release_force(kart);
            Ok(())
        }
    }
}
```

The example [boosts](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/boosts.rs) does this in `telemetry`, which comes 100 times per second, so that the kart misses no boost strip.

## Read and set the state of a kart

`kart_value` reads a value and `set_kart_value` changes it. The values in this section are the kart's **state**: they are set once, and the simulation goes on from there. They can only be set while the kart is on the track.

`kart_value` returns `None` if the kart doesn't have the value, such as a gear without a gearbox. A number outside the range is an error.

```rust
use krp_script_hook_sdk::{Context, KartValue, Result};

/// Adds fuel, and starts the engine again if it ran dry.
fn refuel(context: &mut Context, kart: i32, litres: f32) -> Result<()> {
    let Some(fuel) = context.kart_value(kart, KartValue::FUEL) else {
        return Ok(());
    };
    let Some(info) = context.kart_info(kart).filter(|info| !info.is_electric) else {
        return Ok(());
    };
    context.set_kart_value(kart, KartValue::FUEL, (fuel + litres).min(info.tank))?;
    if fuel <= 0.0 {
        context.set_kart_value(kart, KartValue::RPM, 4000.0)?;
    }
    Ok(())
}
```

| `KartValue` | Unit and range | Notes |
| --- | --- | --- |
| `FUEL` | litres, 0 to what fits into the tank | An engine that ran dry doesn't start again by itself: set `RPM` too. |
| `RPM` | revolutions per minute, 0 to 30,000 | Below the speed where it stalls, the engine dies. Above it, a dead one runs again. |
| `GEAR` | whole number, `0` is neutral | Only with a gearbox. The driving aids shift on. |
| `ENGINE_TEMPERATURE` | °C, -50 to 500 | The three temperatures pull each other. |
| `WATER_TEMPERATURE` | °C, -50 to 500 | |
| `CYLINDER_TEMPERATURE` | °C, -50 to 500 | |
| `ENGINE_DAMAGE` | percent, 0 to 100 | `100` breaks the engine. Less repairs a broken one, which then needs an `RPM` to run. |
| `BRAKE_BIAS` | 0 to 1 | Only for karts that have one. The setup's value comes back when the kart is next placed. |
| `RADIATOR_COVER` | 0 to 1: how far the radiator is covered | Within the kart's limits, only with a radiator. The setup's value comes back when the kart is next placed. |
| `PRESSURE_FRONT_LEFT`, `PRESSURE_FRONT_RIGHT`, `PRESSURE_REAR_LEFT`, `PRESSURE_REAR_RIGHT` | kPa, 10 to 400 | The pressure of the cold tyre |
| `TYRE_TEMPERATURE_FRONT_LEFT`, `TYRE_TEMPERATURE_FRONT_RIGHT`, `TYRE_TEMPERATURE_REAR_LEFT`, `TYRE_TEMPERATURE_REAR_RIGHT` | °C, -50 to 300 | The temperature of the tread. Reading gives the average of its three zones, setting changes all three. |
| `TYRE_WEAR_FRONT_LEFT`, `TYRE_WEAR_FRONT_RIGHT`, `TYRE_WEAR_REAR_LEFT`, `TYRE_WEAR_REAR_RIGHT` | 0 (new) to 1 | The wear of the tread, with the three zones as above |

## Hold a kart value

The values in this section are **held**. `set_kart_value` holds them until `release_kart_value`, also while the kart is in the pit.

```rust
use krp_script_hook_sdk::{Context, KartValue, Result};

fn set_rain_feeling(context: &mut Context, kart: i32, is_on: bool) -> Result<()> {
    for value in [KartValue::FRONT_GRIP, KartValue::REAR_GRIP] {
        if is_on {
            context.set_kart_value(kart, value, 0.6)?;
        } else {
            context.release_kart_value(kart, value);
        }
    }
    Ok(())
}
```

| `KartValue` | Range | What it is |
| --- | --- | --- |
| `DRAG` | 0 to 100 | The drag coefficient, about 0.8 |
| `LIFT` | -100 to 100 | The lift coefficient. Less than zero presses the kart down. |
| `POWER` | 0 to 20 | The engine's torque as a multiple of its own. `1` changes nothing. |
| `REV_LIMIT` | 0 to 30,000 | The engine speed in revolutions per minute where the limiter cuts in |
| `FRONT_GRIP`, `REAR_GRIP` | 0 to 20 | The grip of the front or rear tyres on every ground, as a multiple of their own |
| `WALLS` | `0` or `1` | `0` lets the kart drive through walls and objects. |
| `IGNITION` | `0` or `1` | `0` stops the engine and keeps it off. After it is `1` again, the engine needs an `RPM` or its starter. |
| `FROZEN` | `0` or `1` | `1` keeps the kart where it is. |
| `KARTS` | `0` or `1` | `0` is [ghost mode](#drive-through-other-karts). |
| `BALLAST` | 0 to 500 | Extra weight in kg. Most karts have a little of their own. |
| `FINAL_DRIVE` | 1 to 50 | The teeth of the rear sprocket for each of the front one. More makes the kart quicker and lowers its top speed. |
| `CLUTCH_TORQUE` | 0 to 1000 | The most torque in Nm that the clutch carries. `0` lets the engine turn freely. Only with a clutch. |
| `FRONT_STIFFNESS` | 0.1 to 5 | The stiffness of the chassis at both front wheels, as a multiple of its own |
| `WHEEL_DRAG` | 0 to 100 | The friction of the wheel bearings, about 0.5. More brakes the kart. |
| `SLIPSTREAM` | `0` or `1` | `1` gives karts behind this one a slipstream. The game leaves it off for the player's kart, and spawned karts have it. Only karts that are simulated on this computer get it. |

For `POWER`, `FRONT_GRIP`, `REAR_GRIP`, `FRONT_STIFFNESS`, `WALLS`, `KARTS` and `IGNITION`, `kart_value` tells what a script holds, or `1` if none does. For `FROZEN` it is `0` then.

### Drive through other karts

`KartValue::KARTS` at `0` is ghost mode: the kart drives through all other karts.

**It acts only in the player's own game.** In everybody else's game the kart is as solid as before. If it drives through another player's kart, that one is pushed away there, and the server records the hit.

For nobody to be pushed, ghost mode has to be on in the games of both. A [server script](Server-Acting-on-Players) can do that for all players. The server and the games of everybody else still record a hit then.

## Change gravity and air

`hold_world_value` holds a value of the world that the player drives in, and `release_world_value` lets it go back. `world_value` reads it. It returns `None` while there is no such world.

```rust
use krp_script_hook_sdk::{Context, Result, WorldValue};

fn drive_on_the_moon(context: &mut Context) -> Result<()> {
    context.hold_world_value(WorldValue::GRAVITY, 1.62)
}
```

| `WorldValue` | Unit and range | Notes |
| --- | --- | --- |
| `GRAVITY` | m/s², -100 to 100 | 9.81 on earth. Less than zero lifts the karts up. |
| `AIR_DENSITY` | kg/m³, 0.5 to 2.5 | About 1.2. Thin air brakes less, but also takes power: far from the usual, the engine gets the wrong mixture and may stop. It wins over the density of [held weather](Weather-Light-and-Time). |

The world changes only in the player's own game. But the player's kart drives with it: online, the others see the result and it counts.

## Drive out of the pit and back

`drive_out` leaves the pit, as the button there does. `go_to_pit` takes the player's kart from the track into the pit.

Both work only in a test session while the player is alone and the game isn't paused. The screen changes at the end of the frame.

```rust
use krp_script_hook_sdk::{Context, Result};

fn switch_place(context: &mut Context) -> Result<()> {
    let is_on_track = context.player_kart().is_some_and(|kart| kart.on_track);
    if is_on_track {
        context.go_to_pit()
    } else {
        context.drive_out()
    }
}
```

## See also

- [Reading the Game](Reading-the-Game): positions, speeds and what a kart is built for
- [Setups and Tyres](Setups-and-Tyres)
- [Spawned Karts and Ghosts](Spawned-Karts-and-Ghosts)
- [Acting on Players](Server-Acting-on-Players): the same kart values from a server script
- Examples: [tuning](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/tuning.rs), [boosts](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/boosts.rs)
- [API reference](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
