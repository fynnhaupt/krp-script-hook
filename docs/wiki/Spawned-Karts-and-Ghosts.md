A script can add karts of its own. A **spawned kart** is simulated: the script drives it, and it can hit others and take part in a session. A **ghost** is only a picture of a kart that the script puts where it wants.

| | Spawned kart | Ghost |
| --- | --- | --- |
| Made with | `Context::spawn_kart` | `Context::create_ghost` |
| Moves by | Physics, with controls from the script | `Ghost::place` in every frame |
| Touches others | Yes | No |
| Makes a sound | Yes | No |
| Works in a replay | No | Yes |
| Can be faded | No | Yes |

Both exist on this computer only: other players neither see nor touch them. Dropping the value removes the kart, and it is also gone when the event closes or the script stops. So keep it in your script (see [Things that end when you drop them](How-Scripts-Work#things-that-end-when-you-drop-them)), and drop it on `Event::Closed`.

**Loading one stops the game for about half a second.** Do it in the pit or before the start.

## Choose how it looks

`KartLook` names the parts and paints of a kart and its driver, as the folders and files are called in the game. `Context::kart_look` gives the look of any kart by its number. Take one and change what you want:

```rust
use krp_script_hook_sdk::{Context, KartLook};

fn rival_look(context: &Context) -> Option<KartLook> {
    let kart = context.player_kart()?;
    let mut look = context.kart_look(kart.number)?;
    look.name = "Ada".into();
    look.plate_number = 42;
    Some(look)
}
```

All fields are in [The fields of a look](Content-and-Settings#the-fields-of-a-look). The same page shows how to [list what is installed](Content-and-Settings#list-what-is-installed), and how to change the look of karts that are there already.

## Spawn a kart

`spawn_kart` puts a kart with a driver on the ground at a place, with a heading in degrees.

```rust
use krp_script_hook_sdk::{Context, Pose, Result, SpawnedKart, TrackPosition};

/// Puts a copy of the player's kart 10 m ahead of him on the track.
fn spawn_ahead(context: &mut Context) -> Result<Option<SpawnedKart>> {
    let Some(player) = context.player_kart() else {
        return Ok(None);
    };
    let place: Option<Pose> = context
        .kart_state(player.number)
        .and_then(|state| context.track_position(state.pose.position))
        .and_then(|at| {
            context.track_pose(TrackPosition {
                along: at.along + 10.0,
                ..at
            })
        });
    let (Some(place), Some(look)) = (place, context.kart_look(player.number)) else {
        return Ok(None);
    };
    let kart = context.spawn_kart(&look, place.position, place.heading())?;
    Ok(Some(kart))
}
```

It fails

- without an event that the player drives in
- where there is no ground
- in `Script::telemetry`: spawn it in another callback

Up to ten karts or so cost no frame rate. With thirty the game can hang.

### Its number

`SpawnedKart::number` is negative and never used again. Everything that takes a kart's number works with it, such as `kart_state`, `place_kart`, `set_kart_value`, `hold_force` and `change_setup`. See [Changing Karts](Changing-Karts) and [Setups and Tyres](Setups-and-Tyres). The rules of the event for setups don't bind it.

A spawned kart isn't in `Context::karts`, and there is no `Event::DriverJoined` for it.

## Drive it

`drive` sets what the driver does. It stays until the script says something else.

| Field of `KartControls` | Range |
| --- | --- |
| `steer` | -1 (left) to 1 (right) |
| `throttle` | 0 to 1 |
| `brake` | 0 to 1 |
| `front_brakes` | 0 to 1, for karts with a lever of its own for the front |
| `clutch` | 0 to 1; `0` is engaged |

```rust
use krp_script_hook_sdk::{Context, KartControls, SpawnedKart, Vec3};

/// Drives towards a point at up to 10 m/s. Call it in every frame.
fn drive_to(context: &Context, kart: &mut SpawnedKart, goal: Vec3) {
    let Some(state) = context.kart_state(kart.number()) else {
        return;
    };
    let way = goal - state.pose.position;
    let side = way.dot(state.pose.right) / way.length().max(0.1);
    kart.drive(KartControls {
        steer: (2.0 * side).clamp(-1.0, 1.0),
        throttle: if state.speed < 10.0 { 0.5 } else { 0.0 },
        ..KartControls::default()
    });
}
```

The clutch, the gears and the idle work by themselves, thanks to the driving aids that a new kart has: `AUTO_IDLE`, and with a gearbox also `AUTO_SHIFT`, `SHIFT_HELP` and `AUTO_CLUTCH`. `set_aid` switches [an aid](Changing-Karts#switch-a-driving-aid) on or off. `AUTO_TYRE_CHANGE` can't be set. Without automatic shifting, `Context::shift` changes the gears.

`set_control` does one more thing:

| `Control` | Values |
| --- | --- |
| `STARTER` | `1` starts the engine, `-1` stops it |
| `TUCK` | `0` or `1` |
| `RAISE_ARM` | `1` keeps the arm up |
| `COMPLAIN`, `WIN_GESTURE`, `ANGRY_GESTURE`, `THUMBS_UP`, `VISOR_WIPE` | `1` does the gesture once |

`0` for any gesture ends the one that runs. A gesture that can't start at the moment, because the driver is tucked in or shifts, is left out.

```rust
use krp_script_hook_sdk::{Aid, Control, Result, SpawnedKart};

fn celebrate(kart: &mut SpawnedKart) -> Result<()> {
    kart.set_control(Control::TUCK, 0.0)?;
    kart.set_control(Control::WIN_GESTURE, 1.0)
}

fn help_in_corners(kart: &mut SpawnedKart) -> Result<()> {
    kart.set_aid(Aid::BRAKE_HELP, true)?;
    kart.set_aid(Aid::TRACTION_HELP, true)
}
```

## Let it take part in the session

The session doesn't know a spawned kart until `enter_session` gives it a name and a race number. From then on it is in `Context::standings` and `Context::drivers`. Its laps, splits and penalties count and come as events, like those of a player.

```rust
use krp_script_hook_sdk::{Context, Result, SpawnedKart};

/// Fills the grid of a race behind the player. Call it on `Event::SessionStarted`.
fn line_up(context: &mut Context) -> Result<Vec<SpawnedKart>> {
    let Some(player) = context.player_kart() else {
        return Ok(vec![]);
    };
    let Some(mut look) = context.kart_look(player.number) else {
        return Ok(vec![]);
    };
    let mut rivals = vec![];
    // The player has the first place
    for (index, place) in context.grid().iter().enumerate().skip(1).take(3) {
        let number = 900 + index as i32;
        let name = format!("Rival {index}");
        look.name = name.as_str().into();
        look.plate_number = number;
        let mut kart = context.spawn_kart(&look, place.position, place.heading())?;
        kart.enter_session(&name, number)?;
        rivals.push(kart);
    }
    Ok(rivals)
}
```

**What it needs**

- The player is alone (`Context::is_alone`), and the session isn't over.
- The name has at most 31 bytes in the code page of the player's Windows: one per character in most languages, two in Japanese, Chinese and Korean.
- The race number is from 1 to 999, and no other driver has it.
- A session has at most 50 drivers.

**Which number to use.** By its race number the kart is found only in the results. Everything about the kart itself, such as `kart_state`, still takes its negative number.

**Laps.** They go by the game's rules: a lap needs both splits, the speed trap and all checkpoints, and the kart must not have been off the track in between, as in the pit. In a race, a missed checkpoint brings a time penalty, and the lap keeps its time. If anything else is missing there, the lap doesn't count at all, and its time runs on into the next one. In other sessions, a lap that lacks any of these counts, but has no time.

**How long it lasts.** The kart takes part until `leave_session`, or until the session ends or starts again. For the next session, enter it again on `Event::SessionStarted`. `leave_session` takes its laps out too; the kart stays on the track.

**Races.** For a race started with [`Context::start_session`](Sessions-and-Chat):

- All karts are on the grid in the order in which they enter. Put each on the next place of `Context::grid` yourself.
- Nothing judges its start.
- The first to complete the laps wins. The others finish when they cross the line next.
- If the winner leaves the session before anybody else has finished, the race goes on.
- The game itself waits only for the player. Once he is out of the race, no lap counts any more. A timed session ends when he has finished his last lap, also for a kart that still drives one.

Nothing of it gets into the player's profile. The game also leaves out its automatic export of the results of a session in which such a kart took part.

## Show a ghost

`create_ghost` makes a kart that is only a picture. It needs an open event or a replay. It shows up when it is first placed, and stays there until the next `place`.

A `GhostPose` can be made from a `Pose`, or from the `KartState` of a real kart:

```rust
use krp_script_hook_sdk::{Context, Ghost, GhostPose, Result, Vec3};

fn create(context: &mut Context) -> Result<Option<Ghost>> {
    let Some(look) = context
        .player_kart()
        .and_then(|kart| context.kart_look(kart.number))
    else {
        return Ok(None);
    };
    let mut ghost = context.create_ghost(&look)?;
    ghost.set_opacity(0.4);
    Ok(Some(ghost))
}

/// Shows it 2 m to the right of the player. Call it in every frame.
fn follow(context: &Context, ghost: &mut Ghost) {
    let state = context
        .player_kart()
        .and_then(|kart| context.kart_state(kart.number));
    if let Some(state) = state {
        let mut pose = GhostPose::from(&state);
        pose.pose.position = state.pose.point(Vec3::new(2.0, 0.0, 0.0));
        ghost.place(&pose);
    }
}
```

`set_opacity` takes 0 (invisible) to 1.

| Field of `GhostPose` | What it is |
| --- | --- |
| `pose` | Where the kart is, the same point as `KartState::pose` |
| `steering` | -1 (left) to 1 (right) |
| `throttle`, `brake` | 0 to 1 |
| `front_wheels`, `rear_wheels` | How far the wheels have turned, in degrees |
| `wheel_speed` | How fast the wheels turn, in radians per second. Fast ones look blurred. |
| `driver` | What the driver does besides, a `DriverPose` |

A `KartState` doesn't know the angles of the wheels. Add them up from their speeds, or leave them.

### Pose the driver

| Field of `DriverPose` | What it is |
| --- | --- |
| `gesture` | What a hand does, a `Gesture` |
| `gesture_progress` | How far the gesture is, from 0 to 1. Let it run to 1 for the whole movement. |
| `look` | How far the head is turned, from -1 (left) to 1 (right) |
| `lean` | How far the head leans to the side, from -1 (left) to 1 (right) |
| `tuck` | How far the driver is tucked in, from 0 to 1 |
| `is_absent` | There is no driver, and the kart is empty |

| `Gesture` | What the driver does |
| --- | --- |
| `NONE` | Both hands are on the steering wheel |
| `RAISE_ARM` | Raises the right arm |
| `COMPLAIN` | Complains |
| `CHEER` | Cheers |
| `ANGRY` | Is angry |
| `THUMBS_UP` | Shows a thumb up |
| `TEAR_OFF` | Pulls a tear-off from the visor |
| `COVER_INTAKE` | Covers the air intake |

```rust
use krp_script_hook_sdk::{DriverPose, Gesture, Ghost, GhostPose, Pose};

/// A parked kart whose driver cheers. `seconds` is the time since he began.
fn cheer(ghost: &mut Ghost, place: Pose, seconds: f32) {
    ghost.place(&GhostPose {
        driver: DriverPose {
            gesture: Gesture::CHEER,
            gesture_progress: seconds.min(1.0),
            ..DriverPose::default()
        },
        ..GhostPose::from(place)
    });
}
```

## See also

- [Changing Karts](Changing-Karts): place, push and tune a spawned kart
- [Sessions and Chat](Sessions-and-Chat): start a race and give penalties
- [Objects in the World](Objects-in-the-World#fix-an-object-to-a-kart): put things on a kart
- Examples: [rivals](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/rivals.rs) (a race against karts of the script), [ghost](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/ghost.rs) (a ghost that repeats your lap)
- [API reference](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
