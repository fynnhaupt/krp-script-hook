A script can list the karts, tracks, gear and paints that are installed, read what the player has chosen in the options, and change how karts look.

## List what is installed

These functions give what the game has found when it started, in its own order: the game's own content and mods. They work in the menus too.

| Function | Gives |
| --- | --- |
| `installed_karts()` | `Vec<InstalledKart>` |
| `installed_tracks()` | `Vec<InstalledTrack>`. Each layout is one of its own |
| `installed_bodyworks()` | `Vec<InstalledBodywork>` |
| `installed_helmets()` | `Vec<InstalledHelmet>` |
| `installed_paints()` | `Vec<InstalledPaint>`: the paints of karts, bodyworks, helmets and suits |

```rust
use krp_script_hook_sdk::Context;

/// Logs all tracks that don't come with the game.
fn log_track_mods(context: &Context) {
    for track in context.installed_tracks() {
        if track.is_mod {
            context
                .log()
                .info(format!("{} ({}), {} m", track.name, track.id, track.length));
        }
    }
}
```

All of them have these fields:

| Field | Meaning |
| --- | --- |
| `id` | The name of its folder, or for a paint of its file. A [look](#change-how-karts-look) uses the same ids |
| `name` | Its name for players |
| `is_mod` | It doesn't come with the game |

And these besides:

| Struct | Field | Meaning |
| --- | --- | --- |
| `InstalledKart` | `short_name` | A shorter name |
| | `categories` | The up to three categories it belongs to. The unused ones are empty |
| | `bodywork` | The type of the bodyworks that fit it |
| | `driver` | The type of the helmets of its driver, such as `senior` |
| `InstalledTrack` | `layout` | The layout, empty for the main one |
| | `short_name` | A shorter name |
| | `location` | Where it is |
| | `length` | The length of a lap in metres, as its maker has given it |
| `InstalledBodywork` | `kind` | Its type. It fits the karts whose `bodywork` is the same |
| `InstalledHelmet` | `driver` | The type of driver it is for. It fits the karts whose `driver` is the same |
| `InstalledPaint` | `kind` | What it is for, see below |
| | `owner` | The id of the kart, bodywork or helmet it is for. Empty for a suit, as all drivers can wear it |

The `id` of a paint has a `*` in front if it is for a bodywork. The game knows a suit only by its paint.

| `PaintKind` | What it is for | Field of `KartLook` |
| --- | --- | --- |
| `KART` | A kart | `paint` |
| `BODYWORK` | A bodywork, whatever kart it is on | `paint` |
| `HELMET` | A helmet | `helmet_paint` |
| `SUIT` | The driver's suit | `suit_paint` |

## Read the player's settings

`context.settings()` gives what the player has chosen in the game's options, also in the menus. The player can change it at any time, so ask again when you need it. A script can't change it here.

```rust
use krp_script_hook_sdk::{Context, Units};

/// A speed in metres per second, as the player wants to read it.
fn speed_text(context: &Context, speed: f32) -> String {
    match context.settings().units {
        Units::US | Units::UK => format!("{:.0} mph", speed * 2.23694),
        _ => format!("{:.0} km/h", speed * 3.6),
    }
}
```

| Field of `Settings` | Meaning |
| --- | --- |
| `units` | The units in which the player wants to read values. The SDK itself always has metric ones |
| `language` | The game's name of its language, such as `english` |
| `race_number` | The race number that the player wants. A server may give another one |
| `aids` | The driving aids that are switched on |
| `volumes` | The volumes, from 0 to 1 |

| `Units` | Meaning |
| --- | --- |
| `METRIC` | km/h, kPa, °C, millimetres, litres, kilograms |
| `US` | mph, psi, °F, inches, gallons, pounds |
| `UK` | mph, psi and bhp, the rest metric |

| Field of `Aids` | Driving aid |
| --- | --- |
| `auto_shift` | `Aid::AUTO_SHIFT` |
| `brake_help` | `Aid::BRAKE_HELP` |
| `traction_help` | `Aid::TRACTION_HELP` |
| `shift_help` | `Aid::SHIFT_HELP` |
| `auto_clutch` | `Aid::AUTO_CLUTCH` |
| `auto_idle` | `Aid::AUTO_IDLE` |
| `auto_tyre_change` | `Aid::AUTO_TYRE_CHANGE` |
| `auto_brake` | Brakes a kart that stands on a slope before the start |
| `racing_line` | Shows the racing line |

An event can forbid the aids, and a script can hold them. Neither changes what is here. [Changing karts](Changing-Karts) explains the aids and how to hold them.

| Field of `Volumes` | Volume of |
| --- | --- |
| `master` | Everything |
| `ui` | The user interface |
| `music` | The music in the menus |
| `brakes` | The brakes |
| `aero` | The wind |
| `other_karts` | The karts of others |

To change how loud the game is, see [Sound](Sound#make-the-games-sounds-louder-or-quieter).

## Change how karts look

A script can give a kart other parts and paints. That is only a picture on this computer: what the kart drives like and what other players see stays as it is.

Start from the kart's own look, and change what you want:

```rust
use krp_script_hook_sdk::{Context, Error, Result};

/// Gives a kart a helmet that fits its driver, if there is one with this name for players.
fn wear_helmet(context: &mut Context, kart: i32, name: &str) -> Result<()> {
    let mut look = context
        .kart_look(kart)
        .ok_or_else(|| Error::new("there is no such kart"))?;
    let karts = context.installed_karts();
    let driver = karts
        .iter()
        .find(|installed| *installed.id == *look.kart)
        .map(|installed| installed.driver)
        .unwrap_or_default();
    let helmet = context
        .installed_helmets()
        .into_iter()
        .find(|helmet| helmet.driver == driver && *helmet.name == *name)
        .ok_or_else(|| Error::new(format!("there is no helmet {name} for this driver")))?;
    look.helmet = (&*helmet.id).into();
    // Leaves it white
    look.helmet_paint = "".into();
    context.hold_look(kart, &look)
}
```

| Function | What it does |
| --- | --- |
| `kart_look(kart)` | The parts and paints of a kart. It goes on telling the kart's own while a script holds another look |
| `hold_look(kart, &look)` | Gives a kart other parts and paints, even those of another kart |
| `release_look(kart)` | Gives them back. Paints from `hold_paints` stay |
| `hold_paints(kart, &files)` | Puts paint files on a kart and its driver, over their own paints |
| `release_paints(kart)` | Takes the paint files off again |

- The first script that holds a kart's look or paints keeps both. Others get `Error::Taken`.
- When the driver leaves or the event closes, they are gone. When the script stops, the kart has its own look again.
- They don't work on a [spawned kart or a ghost](Spawned-Karts-and-Ghosts). Those get their look when they are made.
- `hold_look` loads the kart anew after the scripts of this frame. The game stands still for about a second. `release_look` and `release_paints` load it anew too.

### The fields of a look

`KartLook` has the names of folders and files, as the game knows them.

| Field | Meaning |
| --- | --- |
| `kart` | The kart, such as `c_kf1`. It must be installed |
| `bodywork` | The bodywork |
| `paint` | The kart's paint. One that starts with `*` belongs to the bodywork |
| `intake`, `intake_paint` | The intake silencer and its paint |
| `helmet`, `helmet_paint` | The helmet and its paint |
| `suit_paint` | The suit's paint |
| `suit_font` | The font of the name on the suit |
| `dash`, `dash_paint` | The dash and its paint |
| `name` | The name on the suit |
| `plate_number` | The number on the plates |
| `has_colored_plates` | The plates have the colour of the kart's class instead of white |

- A bodywork or helmet that is empty or doesn't fit the kart is replaced by one that does. A bodywork that isn't installed is an error.
- An empty paint leaves a part white.
- Each name has at most 31 bytes in the code page of the player's Windows: one per character in most languages, two in Japanese, Chinese and Korean. A longer one is an error.

### Put paint files on a kart

If it is only about paint, `hold_paints` is quicker than `hold_look`. It takes 1 to 10 paint files (`.pnt`). A relative path starts at the script's folder.

```rust
use krp_script_hook_sdk::{Context, Result};

/// Puts the team's colours on a kart and on its driver's helmet.
fn paint_team(context: &mut Context, kart: i32) -> Result<()> {
    context.hold_paints(kart, &["paints/team_body.pnt", "paints/team_helmet.pnt"])
}
```

- The files replace the ones that this script put on before.
- Each texture in a file goes wherever the kart has one with its name. So one file can paint the bodywork and another one the helmet.
- The game takes textures with the same name, size and key for the same. So new pixels need a new key.
- This takes some milliseconds for each part. If the files before had a texture that the new ones lack, the kart is loaded anew, as with `hold_look`.

## See also

- [Reading the game](Reading-the-Game), for the rules of an event
- [Changing karts](Changing-Karts), for how a kart drives
- [Spawned karts and ghosts](Spawned-Karts-and-Ghosts)
- Examples: [highlights](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/highlights.rs), [inspector](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/inspector.rs), [dashboard](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/dashboard.rs)
- [API reference on docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
