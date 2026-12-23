A script can make smoke, sparks, confetti and other particles, lay coloured trails behind karts, and change how the game's own smoke and dust look.

All of this needs an open event or a replay, and is gone when that closes. It isn't recorded in replays. Other players see it only if their own script does the same.

## Make particles

A **source** gives off particles until you drop it. `create_particles` takes a picture, a look and a pose. Start from a ready look and change what you want:

```rust
use krp_script_hook_sdk::{
    Color, Context, ParticleImage, ParticleLook, Particles, Pose, Result, Vec3,
};

/// Red smoke that rises at a place. Keep the source, or the smoke is gone.
fn light_flare(context: &mut Context, place: Vec3) -> Result<Particles> {
    let look = ParticleLook {
        start_color: Color::rgb(1.0, 0.3, 0.3),
        end_color: Color::rgb(1.0, 0.3, 0.3).alpha(0.0),
        ..ParticleLook::SMOKE
    };
    context.create_particles(ParticleImage::SMOKE, &look, &Pose::upright(place, 0.0))
}
```

| Function of `Particles` | What it does |
| --- | --- |
| `set(&look)` | Changes how the particles look and fly, also those that are there already |
| `burst(count)` | Makes this many at once, as far as there is room. None come while what the source is on doesn't show. |
| `place(&pose)` | Moves and turns the source. The particles that are there fly on. A source on a kart or an object comes off it. |
| `attach(kart, mount, &pose)` | [Fixes the source to a kart](#fix-a-source-to-a-kart-or-an-object) |
| `attach_to(&object, &pose)` | Fixes the source to a world object |

Dropping the `Particles` removes the source with all its particles at once. To let them end, set a `rate` of `0` first:

```rust
use krp_script_hook_sdk::{ParticleLook, Particles, Result};

/// Lets no more smoke come. Drop the source after `ParticleLook::SMOKE.life` seconds.
fn fade_out(source: &mut Particles) -> Result<()> {
    source.set(&ParticleLook {
        rate: 0.0,
        ..ParticleLook::SMOKE
    })
}
```

Karts, walls and the ground hide particles but don't stop them.

### Choose the look

| Field of `ParticleLook` | Unit and range | What it is |
| --- | --- | --- |
| `rate` | per second, 0 to 1,000 | How many come. With `0` only bursts do. |
| `life` | seconds, 0.05 to 60 | How long each is there. Some are gone a fifth earlier. |
| `start_size`, `end_size` | metres, 0 to 20 | How wide and high each is at first and in the end |
| `start_color`, `end_color` | each part 0 to 1 | The colour at first and in the end. It tints a picture. Alpha is how much it covers; with an `end_color` of alpha `0` the particle fades out. |
| `velocity` | m/s, each part up to 200 | Where they fly and how fast, along the axes of the source's pose. `(0, 1, 0)` is up for one that stands upright. Some are up to a fifth slower. |
| `spread` | degrees, 0 to 180 | How far they fly to the sides of that. `0` is a straight jet, `180` all directions. |
| `area` | metres, each part 0 to 1,000 | The box in which they start, along the axes of the source's pose, which is in its middle. Zero is a point. |
| `gravity` | m/s², -100 to 100 | How much faster they fall in each second. 9.81 is that of the earth. Below `0` they rise. |
| `drag` | per second, 0 to 100 | How much the air holds them back. Falling ones end up with a speed of `gravity` divided by this. |
| `streak` | seconds, 0 to 1 | Draws each as a streak, as long as it flies in this time. `0` is none. |

These looks are ready to use:

| `ParticleLook` | What it is | Goes with |
| --- | --- | --- |
| `SMOKE` | Light smoke that rises slowly and spreads | `ParticleImage::SMOKE` |
| `DUST` | Dust that is thrown up and stays above the ground | `ParticleImage::DUST` |
| `SPARKS` | Sparks that fly up and to all sides, and fall | `ParticleImage::GLOWING` |
| `CONFETTI` | Confetti that falls from an area of 6 by 6 metres, so put it some metres up. Make a source for each colour. | `ParticleImage::PLAIN` |

### Choose the picture

| `ParticleImage` | What it is |
| --- | --- |
| `PLAIN` | No picture: plain squares, such as confetti |
| `GLOWING` | No picture and full colour in the dark, such as for sparks |
| `SMOKE` | The game's tyre smoke, which is faint: it takes many to be thick |
| `EXHAUST` | The game's exhaust smoke, in four pictures |
| `DUST` | The game's dust, which is brown |
| `SAND` | The game's sand |
| `WATER` | The game's spray on a wet track |

For a picture of your own, fill the fields:

| Field | What it is |
| --- | --- |
| `path` | A `.tga` file with alpha. A relative path starts at the script's folder, and then at the game's. An empty one is no picture: each particle is a plain square, or a line if it is a streak. |
| `frames` | How many pictures lie side by side in the file: 1, 2, 4 and so on up to 256. Each particle gets one of them by chance. |
| `glows` | The particles have their full colour also in the dark, as sparks and fire do. They light nothing else. |

```rust
use krp_script_hook_sdk::{Context, ParticleImage, ParticleLook, Particles, Pose, Result};

/// `leaves.tga` lies in the script's folder and has four leaves side by side.
fn drop_leaves(context: &mut Context, above: &Pose) -> Result<Particles> {
    let leaves = ParticleImage {
        path: "leaves.tga",
        frames: 4,
        glows: false,
    };
    let look = ParticleLook {
        start_size: 0.1,
        end_size: 0.1,
        ..ParticleLook::CONFETTI
    };
    context.create_particles(leaves, &look, above)
}
```

You don't need the struct `ParticleFile` yourself: it is how `create_particles` hands the picture to the hook.

### How many there can be

- All scripts together have 64 sources.
- A source has room for 1,000 particles at a time. All of them together cover at most 2,000 square metres, so there is room for fewer large ones: 320 of 2.5 metres, or 5 of 20. A streak counts with its length.
- `rate` times `life` may be at most what there is room for. More is an error.
- What costs time is not the number of particles but the part of the picture they cover, one over the other.

## Make a burst

With a `rate` of `0`, particles come only when you ask for them:

```rust
use krp_script_hook_sdk::{Context, ParticleImage, ParticleLook, Particles, Pose, Result};

fn throw_sparks(context: &mut Context, place: &Pose) -> Result<Particles> {
    let look = ParticleLook {
        rate: 0.0,
        ..ParticleLook::SPARKS
    };
    let mut sparks = context.create_particles(ParticleImage::GLOWING, &look, place)?;
    sparks.burst(300);
    Ok(sparks)
}
```

Keep the source and call `burst` again for the next one.

## Fix a source to a kart or an object

`attach` fixes a source to a [mount](Objects-in-the-World#fix-an-object-to-a-kart), a place on a kart, by the kart's number. The pose is seen from the mount.

```rust
use krp_script_hook_sdk::{
    Context, Mount, ParticleImage, ParticleLook, Particles, Pose, Result, Vec3,
};

/// Smoke from behind the seat, for a kart with a broken engine.
fn smoke_from_engine(context: &mut Context, kart: i32) -> Result<Particles> {
    let behind = Pose::upright(Vec3::new(0.0, 0.4, -0.6), 0.0);
    let mut smoke = context.create_particles(ParticleImage::SMOKE, &ParticleLook::SMOKE, &behind)?;
    smoke.attach(kart, Mount::CHASSIS, &behind)?;
    Ok(smoke)
}
```

- While the kart doesn't show, no new particles come.
- When the kart is gone for good, none come until the source is attached or placed again.

`attach_to` fixes it to a [world object](Objects-in-the-World#put-an-object-into-the-world) of your script, which may be on a kart itself. The pose is seen from the object. Once the object is dropped, no new particles come. A solid box can't have a source.

## Lay a trail

A **trail** is a coloured band through the world that fades after a while. `create_trail` makes one without points. Then let a kart draw it, or lay it yourself.

```rust
use krp_script_hook_sdk::{Color, Context, Mount, Pose, Result, Trail, TrailLook, Vec3};

/// A blue band behind a kart, between its rear wheels.
fn draw_behind(context: &mut Context, kart: i32) -> Result<Trail> {
    let mut trail = context.create_trail(&TrailLook {
        color: Color::BLUE.alpha(0.7),
        width: 0.3,
        life: 10.0,
    })?;
    let tail = Pose::upright(Vec3::new(0.0, 0.04, -0.5), 0.0);
    trail.attach(kart, Mount::CHASSIS, &tail)?;
    Ok(trail)
}
```

| Field of `TrailLook` | Range | What it is |
| --- | --- | --- |
| `color` | each part 0 to 1 | The colour. Alpha is how much it covers. |
| `width` | 0.001 to 20 m | How wide it is |
| `life` | 0.05 to 600 seconds | How long a piece of it is there. It fades meanwhile. |

| Function of `Trail` | What it does |
| --- | --- |
| `set(&look)` | Changes how it looks, all of it |
| `attach(kart, mount, &pose)` | Lets a place on a kart draw it from now on, with a point every half metre |
| `extend(point, up)` | Lays it on to a point. The first one only begins it. |
| `end()` | Ends the band here: the next point begins a new piece. It also comes off its kart. |

- A trail shows only from one side: that of `up`, or of the `up` of the pose. Light and shadows fall on it.
- On the ground, keep it 4 cm above, or it flickers.
- For a trail on the ground take `Mount::CHASSIS`, which is on the ground. Wheels turn, and the trail would turn with them.
- It breaks off while the kart doesn't show or when it is put elsewhere.
- It has room for 500 points; more take away the oldest. A kart that has drawn 250 m takes the oldest away earlier than `life` says.
- All scripts together have 16 trails. They share one of ten places that the game has for bands on the ground, and `create_trail` fails if the game needs them itself.
- Dropping the `Trail` removes it.

With `extend` a script draws along places of its own:

```rust
use krp_script_hook_sdk::{Color, Context, Result, Trail, TrailLook, Vec3};

/// Shows a part of the racing line on the ground for a minute.
fn show_line(context: &mut Context) -> Result<Trail> {
    let up = Vec3::new(0.0, 1.0, 0.0);
    let mut trail = context.create_trail(&TrailLook {
        color: Color::GREEN.alpha(0.5),
        width: 0.2,
        life: 60.0,
    })?;
    for at in context.racing_line().into_iter().take(100) {
        if let Some(pose) = context.track_pose(at) {
            trail.extend(pose.position + up * 0.04, up);
        }
    }
    Ok(trail)
}
```

## Change the game's own smoke and dust

`hold_effect` changes how one kind of the game's own particles looks, for all karts, until `release_effect`, the end of the event or the stop of the script. It can't change where they come from.

```rust
use krp_script_hook_sdk::{Color, Context, EffectLook, GameEffect, Result};

fn make_smoke_pink(context: &mut Context) -> Result<()> {
    context.hold_effect(
        GameEffect::SMOKE,
        &EffectLook {
            amount: 2.0,
            color: Color::rgb(1.0, 0.3, 0.7),
            ..EffectLook::default()
        },
    )
}
```

| `GameEffect` | What it is |
| --- | --- |
| `SMOKE` | The smoke of sliding tyres |
| `DUST` | Dust from grass, soil and turf |
| `SAND` | Sand |
| `WATER` | Spray from a wet track |
| `SPARKS` | Sparks from walls and other karts |
| `EXHAUST` | The smoke of the exhaust |

| Field of `EffectLook` | Range | What it is |
| --- | --- | --- |
| `amount` | 0 to 10 | How many there are: `0` is none, `1` is normal. The game never has more than 1,000 of a kind, for all karts. |
| `size` | 0 to 10 | How large they are, `1` is normal |
| `life` | 0 to 10 | How long they last, `1` is normal |
| `color` | each part 0 to 1 | Tints them; white is normal. Parts of the colour can only get darker, so tinted smoke is a bit bluish, as its picture is. Alpha makes them fainter. |

- `EffectLook::default()` is normal.
- One script has a kind at a time. For others this fails with `Error::Taken`.
- It doesn't change what a replay shows, which was recorded.

## See also

- [Objects in the World](Objects-in-the-World): models, lamps and mounts
- [Weather, Light and Time](Weather-Light-and-Time)
- Example: [party](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/party.rs) (confetti, a trail, pink smoke and sparks)
- [API reference](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
