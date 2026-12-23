A script can put models, shapes, solid boxes and lamps into the world, fix them to karts, and move or hide the cones and barriers of the track. It can also draw lines, texts and pictures at places in the world.

| You want | Use |
| --- | --- |
| Something for one frame, such as a line or a name above a kart | [`draw_in_world`](#draw-for-one-frame) |
| Something that stays until you remove it | [A world object](#put-an-object-into-the-world) |
| Something that karts run into | [A solid box](#make-a-solid-box) |
| Light for karts | [A lamp](#put-up-a-lamp) |
| To move or hide a cone that is there already | [A track object](#move-and-hide-objects-of-the-track) |

All of it exists in the player's own game only. Other players see it only if their own script does the same.

Lengths are in metres. A `Pose` has a position and three axes; `Pose::upright(position, heading)` makes an upright one with a heading in degrees. See [Places, axes and units](How-Scripts-Work#places-axes-and-units).

## Draw for one frame

`Context::draw_in_world` gives a `WorldDraw`. What it draws is there for one frame, so draw again in every `frame`. A script can draw at most 50,000 shapes in the world in a frame. What comes after them is left out.

```rust
use krp_script_hook_sdk::{Color, Context, Vec3};

/// Shows the name of each driver above his kart.
fn draw_names(context: &Context) {
    for kart in context.karts() {
        if let Some(state) = context.kart_state(kart.number) {
            let above = state.pose.position + Vec3::new(0.0, 1.5, 0.0);
            context
                .draw_in_world()
                .through_walls()
                .text(above, 0.3, Color::WHITE, &kart.driver);
        }
    }
}
```

| Function | What it draws |
| --- | --- |
| `line(from, to, width, color)` | A line that is as wide from every side |
| `triangle([a, b, c], color)` | A filled triangle that shows from both sides |
| `surface([a, b, c, d], color)` | A filled surface with four corners, in order around it. It shows from both sides. |
| `box_edges(&middle, size, width, color)` | The edges of a box, by its middle, its axes and its size along them |
| `text(at, height, color, text)` | A line of text that always faces the camera, with its middle at the place |
| `sprite(&image, at, width, height, tint)` | A picture that always faces the camera |
| `image(&image, corners, tint)` | A picture on a surface: top left at the first corner, then bottom left, bottom right and top right |

- `through_walls()` gives a `WorldDraw` whose drawings also show through walls and karts. Else, what stands in front hides them.
- With the game's HDR option on, nothing hides them.
- Only what `Script::frame` and `Script::hotkey` draw shows up, and nothing in the main menu.
- An `Image` comes from `Context::load_image`; see [Drawing on the Screen](Drawing-on-the-Screen). The tint `Color::WHITE` leaves its colours as they are.

## Put an object into the world

These functions give a `WorldObject`. It stays until you drop it or the script stops, so keep it in your script.

| Function | What it makes | `ObjectShape` |
| --- | --- | --- |
| `create_box(&pose, size, color)` | A box with its middle at the pose | `Box` |
| `create_ball(at, radius, color)` | A ball | `Ball` |
| `create_cylinder(&pose, radius, height, color)` | An upright cylinder with its middle at the pose | `Cylinder` |
| `load_model(path, &pose)` | A model from a file | `Model` |
| `create_solid_box(&pose, size)` | An invisible box that karts run into | `SolidBox` |

You don't need the enums `ObjectShape` and `WorldShape` yourself: they are how these functions talk to the hook.

What is visible has no effect on karts. It stays when the track closes, also in the menus. If it belongs to a track, drop it on `Event::Closed`.

Each length of a shape is from 0.001 to 10,000 m. The alpha of the colour is the opacity. All scripts together can have 5,000 objects.

```rust
use krp_script_hook_sdk::{Color, Context, Pose, Result, Vec3, WorldObject};

/// A red ball that floats 3 m above the player's kart.
fn mark_place(context: &mut Context) -> Result<Option<WorldObject>> {
    let state = context
        .player_kart()
        .and_then(|kart| context.kart_state(kart.number));
    let Some(state) = state else {
        return Ok(None);
    };
    let above = state.pose.point(Vec3::new(0.0, 3.0, 0.0));
    let ball = context.create_ball(above, 0.3, Color::RED)?;
    Ok(Some(ball))
}

/// Turns an object about the upright axis.
fn turn(object: &mut WorldObject, position: Vec3, seconds: f32) {
    object.place(&Pose::upright(position, seconds * 90.0 % 360.0));
}
```

- `place(&pose)` moves and turns the object. One that is on a kart comes off it.
- `set_opacity(opacity)` says how much of it is visible, from 0 to 1.

### Load a model

`load_model` takes `.edf`, `.hrc` and `.map` files. A relative path starts at the script's folder, and then at the game's, such as `misc\objs\cone.edf`.

```rust
use krp_script_hook_sdk::{Context, Pose, Result, WorldObject};

fn put_cone(context: &mut Context, place: &Pose) -> Result<WorldObject> {
    context.load_model(r"misc\objs\cone.edf", place)
}
```

- Loading a large model stops the game for a moment, so do it in the pit or before the start.
- A texture whose name in the file contains `MIRROR` is a mirror.

## Make a solid box

`create_solid_box` makes an invisible box that karts run into. Put a visible box there too:

```rust
use krp_script_hook_sdk::{Color, Context, Pose, Result, Vec3, WorldObject};

/// A wall that leads karts along. Keep both objects.
fn build_wall(context: &mut Context, middle: &Pose) -> Result<[WorldObject; 2]> {
    let size = Vec3::new(0.3, 1.0, 10.0);
    let shown = context.create_box(middle, size, Color::YELLOW)?;
    let mut solid = context.create_solid_box(middle, size)?;
    solid.set_friction(0.0)?;
    Ok([shown, solid])
}
```

- It needs an open track, and it is gone for good when the track closes.
- Only karts simulated on this computer run into it: the player's and [spawned ones](Spawned-Karts-and-Ghosts).
- Moving it with `place` doesn't push karts.
- `set_friction` says how strongly it holds back a kart that slides along it, in newtons at each place where they touch, from 0 to 10,000. A new box has 300, which can turn a kart towards it and stop it. At 0 the kart slides along as on ice.
- `Context::contacts` doesn't tell of it. A [ray](Reading-the-Game#look-for-obstacles) finds it.
- It has no parts and can't be faded or attached.

## Move parts of a model and play animations

A model can have named parts and animations. A model of a track has none.

```rust
use krp_script_hook_sdk::{Context, Pose, Result, Vec3, WorldObject};

fn put_marshal(context: &mut Context, place: &Pose) -> Result<WorldObject> {
    let mut marshal = context.load_model(r"misc\marshals\flagman_right.edf", place)?;
    marshal.load_animation(r"misc\marshals\flagman_right.anm")?;
    Ok(marshal)
}

/// Waves the flag once in 1.5 seconds. Call it in every frame.
fn wave(marshal: &mut WorldObject, seconds: f32) -> Result<()> {
    marshal.set_animation("waving", seconds / 1.5 % 1.0)
}

/// Opens the lid of a model of your own, by 10 cm.
fn open_lid(chest: &WorldObject) {
    if let Some(mut lid) = chest.part("lid") {
        lid.set_pose(&Pose::upright(Vec3::new(0.0, 0.1, 0.0), 0.0));
    }
}
```

| Function | What it does |
| --- | --- |
| `part(name)` | Finds a `Part` by its name in the model file, in capitals or not. `None` if there is none. |
| `Part::set_visible(is_visible)` | Shows or hides the part, with the parts that belong to it |
| `Part::set_pose(&pose)` | Moves and turns it, with the parts that belong to it, away from where it is in the model or its animation. `Pose::default()` puts it back. |
| `load_animation(path)` | Adds the animations of an `.anm` file. The path works as for `load_model`. |
| `set_animation(name, position)` | Shows a moment of an animation, from `0`, its start, to `1`, its end |

- The position in `Part::set_pose` is along the axes of the part that it belongs to. The part turns about its own origin.
- A `Part` does nothing any more once its object is gone.
- The parts in an `.anm` file go by their names, which must be those of the model.
- An animation stays where you set it, so go on with it in every frame.
- One animation shows at a time. What another one moved and this one doesn't stays where it was.

## Change textures

| Function | What it does |
| --- | --- |
| `set_texture_frame(texture, frame)` | Shows another picture of a texture that has several. `0` is the main one. A number that is too high shows the last. |
| `set_glow(texture, color)` | Adds light of its own to a texture, so that it shows in the dark. `Color::BLACK` is none. |
| `set_paint(path)` | Puts a `.pnt` file on the model. A relative path starts at the script's folder. |

Textures go by their name in the model file. A name that the model doesn't have is an error.

```rust
use krp_script_hook_sdk::{Color, Result, WorldObject};

/// Switches the light of a sign of your own.
fn switch_sign(sign: &mut WorldObject, is_on: bool) -> Result<()> {
    let color = if is_on {
        Color::rgb(3.0, 0.5, 0.0)
    } else {
        Color::BLACK
    };
    sign.set_glow("lamp", color)
}
```

**Glow**

- It doesn't light anything else: add a [lamp](#put-up-a-lamp) for that. It adds nothing to what the sun already lights fully.
- Only plain textures glow. Those with layers for gloss, reflections or bumps don't, such as on the game's cone and helmets.
- The parts of the colour may go up to 10. Alpha has no effect.

**Paint**

- It replaces the textures of the same names, of which there must be at least one. The others stay as they are, also from a paint before it.

## Fix an object to a kart

`attach` fixes an object to a **mount**, a place on a kart. From then on it moves with the kart, without a delay.

```rust
use krp_script_hook_sdk::{Context, Mount, Pose, Result, Vec3, WorldObject};

/// Puts a cone on the driver's helmet.
fn put_hat_on(context: &mut Context, kart: i32) -> Result<WorldObject> {
    let mut cone = context.load_model(r"misc\objs\cone.edf", &Pose::default())?;
    let on_top = Pose::upright(Vec3::new(0.0, 0.23, 0.0), 0.0);
    cone.attach(kart, Mount::HELMET, &on_top)?;
    Ok(cone)
}
```

The pose is seen from the mount: with `Pose::default()`, the object's origin is on it.

| `Mount` | Where it is |
| --- | --- |
| `CHASSIS` | The kart itself, at `KartState::pose` |
| `FRONT_LEFT_WHEEL`, `FRONT_RIGHT_WHEEL`, `REAR_LEFT_WHEEL`, `REAR_RIGHT_WHEEL` | The middle of the wheel. It turns about the axle, which is `right` for all four. |
| `STEERING_WHEEL` | The middle of the steering wheel, which it turns with. `up` is its top, and `forward` is away from the driver. In the electric kart `r_ekart` its axes lie differently, and may do so in karts from mods. |
| `HELMET` | The driver's helmet, and the head with it. The crown is 0.24 m above. What is on it doesn't show in the driver's own view. |

- It takes the number of any kart: also those of other players, of spawned karts and in a replay.
- While the kart doesn't show, neither does the object.
- When the kart is gone for good, because its driver has left or the event closes, the object is no longer attached. It stays hidden until you attach, detach or place it again.
- `detach()` takes it off the kart. It stays where it is. `place` takes it off too.

[Particles and trails](Particles-and-Trails) use the same mounts.

## Put up a lamp

`create_lamp` puts a light into the world, and `Lamp::set` changes and moves it. Dropping the `Lamp` switches it off. It has no body: give it one with a world object that [glows](#change-textures).

**The ground of the game's own tracks takes no light from lamps**, and neither do walls, fences and trees. A lamp lights karts and other models. So lamps can't make a track drivable at night.

```rust
use krp_script_hook_sdk::{Color, Context, Lamp, LampLight, Result, Vec3};

/// Lights a place from 4 m above, with a beam of 60°.
fn light_place(context: &mut Context, place: Vec3) -> Result<Lamp> {
    context.create_lamp(&LampLight {
        position: place + Vec3::new(0.0, 4.0, 0.0),
        color: Color::rgb(4.0, 4.0, 3.5),
        radius: 3.0,
        direction: Vec3::new(0.0, -1.0, 0.0),
        angle: 60.0,
    })
}
```

| Field of `LampLight` | What it is |
| --- | --- |
| `position` | Where it is |
| `color` | Its colour and strength. The parts may go up to 100. A lamp at night that lights a kart well has about 4. Alpha has no effect. |
| `radius` | How far it has its full strength, from 0.01 to 1,000 m. Beyond, it gets weaker. At 16 times as far nothing is left. |
| `direction` | Where it shines, if it has an angle. A lamp with an angle and a direction of zero is an error |
| `angle` | How wide its beam is, in degrees up to 180. With `0` it shines to all sides. |

- `LampLight::default()` has a radius of 0, which isn't allowed: always set one.
- `Lamp::set` returns nothing. If a value is wrong, the lamp stays as it was.
- A lamp needs an open event or a replay, and is gone when that closes.
- All scripts together have 64 lamps.
- Each model gets the light as a whole, by its distance.

## Move and hide objects of the track

`track_objects` lists the cones, barriers, marshals and other single objects that the track's layout has put there. Buildings, fences and trees are part of the track itself and aren't in the list.

| Field of `TrackObject` | What it is |
| --- | --- |
| `index` | Its place in the list, which stays the same as long as the event is open. A [`Contact`](Reading-the-Game#see-what-a-kart-touches) with an object has it as `other`. |
| `name` | What it is, such as `cone`, `haybale red` or `tyre stack`. A track can bring its own. |
| `pose` | Where it is now |
| `is_solid` | Karts run into it |
| `is_soft` | Karts drive through it, and it slows them down. A cone is so. |
| `is_hidden` | A script has hidden it |

```rust
use krp_script_hook_sdk::{Context, Result};

/// Takes all cones off the track.
fn hide_cones(context: &mut Context) -> Result<()> {
    for object in context.track_objects() {
        if &*object.name == "cone" {
            context.hide_track_object(object.index)?;
        }
    }
    Ok(())
}
```

- `hold_track_object(index, &pose)` moves an object. Call it in every frame to keep it moving.
- `hide_track_object(index)` takes it off the track: nobody sees it here, and karts drive through its place.
- `release_track_object(index)` puts it back to where it belongs. That also happens when the script stops or the event closes.
- One script has an object at a time. For others this fails with `Error::Taken`.
- Karts that are simulated on this computer run into the object where it is now. It doesn't push them when it moves into them.

**Only this computer knows of it.** Other players see the object where it was, and their karts run into it there.

## See also

- [Particles and Trails](Particles-and-Trails)
- [Drawing on the Screen](Drawing-on-the-Screen)
- [Cameras and HUD](Cameras-and-HUD)
- Examples: [mascot](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/mascot.rs) (objects on a kart, a lamp and a marshal), [ghost](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/ghost.rs) (a text in the world), [boosts](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/boosts.rs) (box edges)
- [API reference](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
