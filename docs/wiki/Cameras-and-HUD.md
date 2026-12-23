A script can move the camera, show a second picture of the world such as a mirror, hide parts of the game's HUD, and save screenshots. Everything here is only for the player's own game, also on a server.

Most of it is a hold: one script has a thing at a time, and others get `Error::Taken`. All of it goes back when the script stops. See [How scripts work](How-Scripts-Work).

## Find out where the picture is seen from

`context.camera()` gives a `Camera`: where the last picture of the world was seen from. It is `None` if there is none.

| Field of `Camera` | Meaning |
| --- | --- |
| `pose` | The place and the direction |
| `field_of_view` | In degrees: how wide the picture would be on a 4:3 screen. A wider screen shows more at the sides. The game uses 75 behind the kart |

`Camera::looking_at(from, at, field_of_view)` makes an upright camera at one place that looks at another.

## Find a place of the world on the screen

`context.on_screen(point)` tells where a point of the world was in the last picture, in the units of the [overlay](Drawing-on-the-Screen). It is `None` if the point is behind the camera. A point beside the picture has a place outside the screen.

```rust
use krp_script_hook_sdk::{Color, Context, Vec3};

/// Writes a name over every kart that is on the track. Call it in `frame`.
fn name_karts(context: &Context) {
    for kart in context.karts() {
        let Some(state) = context.kart_state(kart.number) else {
            continue;
        };
        let above = state.pose.position + Vec3::new(0.0, 1.5, 0.0);
        if let Some(place) = context.on_screen(above) {
            context
                .draw()
                .text((place.x, place.y), 28.0, Color::WHITE, &kart.driver);
        }
    }
}
```

While your script holds the camera, use `camera.project(point, screen_width)` with that camera instead. `on_screen` is a frame behind then. `context.draw().width()` is the width of the screen.

## Move the camera yourself

`context.hold_camera(&camera)` shows the world from your camera, and the player hears it from there. Call it in every frame to move it. `release_camera` gives the camera back to the game.

```rust
use krp_script_hook_sdk::{Camera, Context, Result, Vec3};

/// Looks at the player's kart from above and from the side. Call it in `frame`.
fn film(context: &mut Context) -> Result<()> {
    let state = context
        .player_kart()
        .and_then(|kart| context.kart_state(kart.number));
    let Some(state) = state else {
        context.release_camera();
        return Ok(());
    };
    let kart = state.pose.position;
    let camera = Camera::looking_at(kart + Vec3::new(6.0, 3.0, 0.0), kart, 60.0);
    context.hold_camera(&camera)
}
```

- It fails outside an event. It ends with the event.
- The field of view goes from 1 to 170 degrees.
- The player's kart is shown from outside meanwhile.
- The game doesn't draw its sky below the horizon. So from high up the world ends in black.
- It also works in a [replay](Replays).

## Follow a kart

A `Viewpoint` is a place to see the world from. One on a kart follows it by itself, without a delay. `context.hold_viewpoint(&viewpoint)` needs only one call, and `release_camera` ends it.

| `Viewpoint` | What it shows |
| --- | --- |
| `World(camera)` | A camera at a place of the world. `Viewpoint::from(camera)` makes one too |
| `OnKart { kart, camera }` | A camera fixed to a kart. Its pose is seen from the kart: `Pose::upright` with a heading of 180 looks back |
| `Behind { kart }` | Behind a kart, as the game shows the player's own from outside |
| `Cockpit { kart }` | From the eyes of the driver, without the movements of the head. The driver's own helmet can be in the way: [hide it](#hide-the-driver-or-the-helmet) |
| `Game { kart, index }` | One of the cameras of the track or the kart, by its place in `kart_cameras`. Not for spawned karts |

`Viewpoint::looking_back(kart)` is a camera on a kart that looks back over the driver, for a mirror.

`kart` is the number of a kart. Karts of other players, [spawned karts](Spawned-Karts-and-Ghosts) and the karts of a replay work too.

```rust
use krp_script_hook_sdk::{Context, Result, Viewpoint};

/// Shows the race from behind the leader.
fn follow_leader(context: &mut Context) -> Result<()> {
    let Some(leader) = context.standings().first().map(|first| first.number) else {
        return Ok(());
    };
    context.hold_viewpoint(&Viewpoint::Behind { kart: leader })
}
```

- `hold_viewpoint` fails if the place can't be worked out at the moment, such as for a kart in the pit.
- If the kart leaves the track later, the picture stays where it was last.
- `context.viewpoint(&viewpoint)` tells where a viewpoint is right now, without showing it. It is `None` if its kart isn't on the track.

## Use the cameras of the game

The game has cameras along the track and on each kart, with names such as `Trackside` and `Nose`. The first one in each list picks a camera along the track by itself. Those along the track pan and zoom.

| Function | What it gives |
| --- | --- |
| `game_cameras()` | The names of the cameras for the player's kart |
| `game_camera(index)` | Where one of them is right now. `None` if the player's kart isn't on the track |
| `kart_cameras(kart)` | The names for any kart, for `Viewpoint::Game`. Empty for a spawned kart |

```rust
use krp_script_hook_sdk::{Context, Error, Result, Viewpoint};

/// Shows a kart from the camera with this name.
fn show_from(context: &mut Context, kart: i32, name: &str) -> Result<()> {
    let index = context
        .kart_cameras(kart)
        .iter()
        .position(|camera| camera == name)
        .ok_or_else(|| Error::new(format!("there is no camera {name}")))?;
    context.hold_viewpoint(&Viewpoint::Game {
        kart,
        index: index as i32,
    })
}
```

The cameras in the game's replay screen are another list, see [Replays](Replays#choose-the-kart-and-the-camera).

## Show a second picture

`context.create_inset(&picture)` shows a second picture of the world in a rectangle of the screen. It returns an `Inset`. Keep it: dropping it removes the picture. It is also gone when the event closes.

| Field of `Picture` | Meaning |
| --- | --- |
| `corner` | The top left corner, in the units of the overlay |
| `width`, `height` | The size, at least 1 each. The picture ends at the edges of the screen |
| `from` | The `Viewpoint` it is seen from. A rectangle wider than 4:3 shows more at the sides |
| `is_mirrored` | Left and right are swapped, as in a mirror. Only texts and pictures that scripts draw into the world, and that always face the camera, stay readable |

```rust
use krp_script_hook_sdk::{Context, Inset, Picture, Point, Result, Viewpoint};

/// Hangs a mirror at the top of the screen. Keep what it returns.
fn hang_mirror(context: &mut Context, kart: i32) -> Result<Inset> {
    let (width, height) = (640.0, 160.0);
    let x = (context.draw().width() - width) / 2.0;
    context.create_inset(&Picture {
        corner: Point { x, y: 30.0 },
        width,
        height,
        from: Viewpoint::looking_back(kart),
        is_mirrored: true,
    })
}
```

`inset.set(&picture)` moves it and changes what it shows. That fails if the event has closed.

- **Each inset makes every frame take about half as long again**, also a small one. The game draws the whole world once more for it.
- All scripts together have four.
- They don't work with a VR headset.
- They lie over the main picture, and below the HUD and what scripts [draw](Drawing-on-the-Screen).
- They stay in the pit, behind the menu. Drop yours at `Event::Left` if it shouldn't.
- `create_inset` fails outside an event, and for a kart that isn't on the track.

## Show or hide parts of the HUD

`context.hold_hud(part, is_shown)` shows or hides a part of what the game draws over the world. `release_hud(part)` leaves it to the player's choice again.

| `HudPart` | What it is |
| --- | --- |
| `DASH` | The dash in the corner. The game shows it behind the kart, and in the cockpit only if the player has chosen so. The dash on the steering wheel isn't part of it |
| `NAMES` | Place and name above the other karts, in a session with others |
| `FLAGS` | The flags, in a session with others. Shown, they are always on the HUD and not in the hands of the marshals. Hidden, they are only with the marshals |
| `FRAME_RATE` | The frame rate, on every screen |

```rust
use krp_script_hook_sdk::{Context, HudPart, Result};

/// Clears the screen for a dashboard of the script's own.
fn hide_dash(context: &mut Context) -> Result<()> {
    context.hold_hud(HudPart::DASH, false)?;
    context.hold_hud(HudPart::NAMES, false)
}
```

- It holds on every track, until you release it. The player's own choice comes back unchanged.
- It has nothing to do with what scripts and other plugins draw.
- If you hide the flags, show the player some other way what they say. `context.flags` tells all but the blue flag, see [Reading the game](Reading-the-Game).

## Change the player's view

`context.hold_view_value(value, amount)` holds something about how the player sees the world while driving. `release_view_value(value)` leaves it to the player again.

| `ViewValue` | Amount |
| --- | --- |
| `VIEW` | `0` the cockpit, `1` the view from behind. On a server that allows only the cockpit it stays that. A held camera goes before it |
| `FIELD_OF_VIEW` | The field of view in the cockpit, 1 to 170 degrees. Behind the kart it can't be changed |
| `HEAD_MOVEMENT` | How much the head moves in the cockpit when the kart speeds up, brakes and turns: `1` is normal, `0` keeps it still, at most `10`. The game limits the way it moves |
| `CORNER_LOOK` | Where the player looks in corners in the cockpit: `0` straight ahead, `1` along the track, `2` where the kart steers |
| `DRIVER` | `0` hides the driver's body in the cockpit. `1` shows it, but only with the steering wheel |
| `STEERING_WHEEL` | `0` hides the steering wheel in the cockpit, and with it the driver. `1` shows it |

```rust
use krp_script_hook_sdk::{Context, Result, ViewValue};

/// A calm view from the cockpit.
fn calm_cockpit(context: &mut Context) -> Result<()> {
    context.hold_view_value(ViewValue::VIEW, 0.0)?;
    context.hold_view_value(ViewValue::HEAD_MOVEMENT, 0.0)?;
    context.hold_view_value(ViewValue::FIELD_OF_VIEW, 80.0)
}
```

A value outside its range is an error. The values hold on every track, and the player's own come back unchanged.

## Hide the driver or the helmet

`context.hold_hidden(kart, part)` hides a part of a kart in every view. `release_hidden(kart, part)` shows it again.

| `KartPart` | What it is |
| --- | --- |
| `DRIVER` | The driver's body, without the helmet |
| `HELMET` | The helmet |

```rust
use krp_script_hook_sdk::{Context, KartPart, Result, Viewpoint};

/// Looks through the eyes of another driver.
fn ride_along(context: &mut Context, kart: i32) -> Result<()> {
    context.hold_viewpoint(&Viewpoint::Cockpit { kart })?;
    context.hold_hidden(kart, KartPart::HELMET)
}
```

Only this game shows it so. It ends when the driver leaves or the event ends. It doesn't work for spawned karts.

## Save a screenshot

`context.take_screenshot(folder)` saves a picture of the screen at the end of this frame. A relative path starts at the script's folder, and a missing folder is made. The game names the files `screen000.jpg` and on. A player can set the format to `.tga`.

```rust
use krp_script_hook_sdk::{Context, Key};

/// P saves a screenshot. Call it in `frame`.
fn watch_key(context: &mut Context) {
    if context.key(Key::P).was_pressed
        && let Err(error) = context.take_screenshot("pictures")
    {
        context.log().warning(error.to_string());
    }
}
```

- The HUD is in the picture, and so is what scripts draw into the world. What they draw over the picture isn't.
- It is black while the window is minimized.
- It fails if the game was started minimized, if a picture is already saved in this frame, and if the folder has 1000 of them.

## See karts far away on a full server

On a full server, karts far from what the game itself shows can be missing. If your camera is somewhere else, `context.hold_watch_point(point)` asks the server for the karts around that point. Call it in every frame to move the point. `release_watch_point` goes back to the game's own camera.

```rust
use krp_script_hook_sdk::{Camera, Context, Result};

/// Moves a camera, with the karts around it. Call it in `frame`.
fn fly_to(context: &mut Context, camera: &Camera) -> Result<()> {
    context.hold_camera(camera)?;
    let drives = context.player_kart().is_some_and(|kart| kart.on_track);
    if !drives {
        context.hold_watch_point(camera.pose.position)?;
    }
    Ok(())
}
```

- It works only while the player's own kart is off the track. It ends when the kart drives out.
- The server takes the player for one who watches the race. A server script sees that in `Player::may_watch`, see [Server players and chat](Server-Players-and-Chat).

## See also

- [Drawing on the screen](Drawing-on-the-Screen) and [Objects in the world](Objects-in-the-World)
- [Replays](Replays)
- [Server: acting on players](Server-Acting-on-Players), for hiding the HUD from a server
- Examples: [free_camera](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/free_camera.rs), [mirror](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/mirror.rs)
- [API reference on docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
