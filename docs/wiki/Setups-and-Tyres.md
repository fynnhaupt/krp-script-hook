A script can read and change the setup of a kart, load and save the player's setups, and put on or renew tyre sets.

## What works where

| Task | Kart | When |
| --- | --- | --- |
| `setup_item`, `setup_choice` | The player's and [spawned karts](Spawned-Karts-and-Ghosts) | In the pit and on the track |
| `change_setup` | The player's and spawned karts | In the pit and on the track |
| `saved_setups`, `tyre_sets` | The player's | In a session |
| `save_setup`, `overwrite_setup` | The player's | In the pit and on the track, but not while the player has the garage open |
| `load_setup`, `load_default_setup`, `fit_tyre_set`, `renew_tyre_set` | The player's | Only in the pit, and not while the player has the garage open |

The functions for single items take the kart's race number. For the karts of other players, reading gives `None` and changing an error.

All of this works online too, within the rules of the event; see [Fixed setups](#fixed-setups-and-limited-tyres). A changed setup is not held: it stays when the script stops.

## Read an item of the setup

Each item of the setup is a **choice**: an index into what the kart offers, from 0. `setup_item` tells what there is to choose. It returns `None` if the kart doesn't have the item.

| Field of `SetupChoices` | What it is |
| --- | --- |
| `index` | The chosen index |
| `count` | How many choices there are |
| `minimum` | For items with numbers: the value of index `0` |
| `step` | For items with numbers: how far the choices are apart. `0` for items with names. |

- `SetupChoices::value(index)` gives the number behind an index.
- `SetupChoices::closest(value)` gives the index whose number is closest.
- Both return `None` for items with names.
- `Context::setup_choice(kart, item, index)` gives the name of a choice, such as `Medium`, or its number as text.

```rust
use krp_script_hook_sdk::{Context, SetupItem};

/// Writes the whole setup of a kart into the log.
fn log_setup(context: &Context, kart: i32) {
    for item in SetupItem::ALL {
        let Some(choices) = context.setup_item(kart, *item) else {
            continue;
        };
        let name = context
            .setup_choice(kart, *item, choices.index)
            .unwrap_or_default();
        context.log().info(format!("{item:?}: {name}"));
    }
}
```

## Change the setup

`change_setup` takes a list of `SetupChange`, each with an `item` and the `index` to choose. It makes all changes or none. The garage shows them, and the games of other players get them.

```rust
use krp_script_hook_sdk::{Context, Result, SetupChange, SetupItem};

/// Sets the pressure of all four tyres, in kPa.
fn set_pressures(context: &mut Context, kart: i32, pressure: f32) -> Result<()> {
    let items = [
        SetupItem::PRESSURE_FRONT_LEFT,
        SetupItem::PRESSURE_FRONT_RIGHT,
        SetupItem::PRESSURE_REAR_LEFT,
        SetupItem::PRESSURE_REAR_RIGHT,
    ];
    let changes: Vec<_> = items
        .into_iter()
        .filter_map(|item| {
            let index = context.setup_item(kart, item)?.closest(pressure)?;
            Some(SetupChange { item, index })
        })
        .collect();
    context.change_setup(kart, &changes)
}
```

- It counts at once, even while driving. Only the gears, part of the brake leverage and what a new kart starts with wait until the kart is next [placed](Changing-Karts#put-a-kart-somewhere).
- Another `TYRE_TYPE` without a `TYRE_SET` takes the first set of that type. A set of another type than the chosen one is an error.
- With another `TYRE_TYPE`, give the four pressures too: each type has its own range for them, and the chosen indexes stay. [`fit_tyre_set`](#change-tyres) does that for you.
- It fails if the list is empty, if the kart doesn't have an item, or if an index isn't one of its choices.
- While the player has the garage open, the garage works on its own copy of the setup and writes it back when he leaves it. Your change is lost then.

### All items

| `SetupItem` | What it is | Choices are |
| --- | --- | --- |
| `FUEL` | Fuel in litres | numbers |
| `BRAKE_BIAS` | Brake bias | numbers |
| `BRAKE_LEVERAGE` | Brake leverage | names |
| `STEER_RATIO` | Steer ratio | names |
| `ACKERMANN` | Ackermann | names |
| `CASTER_LEFT`, `CASTER_RIGHT` | Caster in degrees | numbers |
| `TOE` | Toe | numbers |
| `CAMBER_LEFT`, `CAMBER_RIGHT` | Camber in degrees | numbers |
| `FRONT_RIDE_HEIGHT`, `REAR_RIDE_HEIGHT` | Ride height in metres | numbers |
| `FRONT_SPACERS`, `REAR_SPACERS` | Track width spacers in metres | numbers |
| `GEAR_1`, `GEAR_2`, `GEAR_3`, `GEAR_4`, `GEAR_5`, `GEAR_6`, `GEAR_7`, `GEAR_8`, `GEAR_9`, `GEAR_10` | The ratios of the gears. They count when the kart is next placed. | names, two numbers of teeth with `/` between them |
| `FRONT_SPROCKET`, `REAR_SPROCKET` | Teeth of the sprockets | names, the number of teeth |
| `TYRE_TYPE` | Tyre type | names |
| `TYRE_SET` | Tyre set, which must be of the chosen type | names |
| `PRESSURE_FRONT_LEFT`, `PRESSURE_FRONT_RIGHT`, `PRESSURE_REAR_LEFT`, `PRESSURE_REAR_RIGHT` | Tyre pressure in kPa | numbers |
| `FRONT_HUBS`, `REAR_HUBS` | Hubs | names |
| `AXLE` | Rear axle | names |
| `FRONT_BAR`, `MIDDLE_BAR`, `REAR_BAR` | Bars | names |
| `FRONT_CRASH_BAR`, `REAR_CRASH_BAR` | Crash bars | `tight`, `loose` |
| `SIDEPOD_BARS` | Sidepod bars | `tight`, `loose` |
| `FLOOR_PAN` | Floor pan | `tight`, `loose` |
| `SEAT_MOUNT` | Seat mount | `tight`, `loose` |
| `SEAT_HORIZONTAL` | Seat position to the front, in metres | numbers |
| `SEAT_VERTICAL` | Seat height in metres | numbers |
| `SEAT_STAYS` | Seat stays | names |
| `IDLE` | Idle screw | numbers |
| `CARBURETTOR` | Carburettor | numbers |
| `RADIATOR_COVER` | Radiator cover | numbers |

"Names" also means that `value` and `closest` return `None`: use `setup_choice` for these.

To change fuel, pressures or the final drive for the moment only, without the setup, see [Changing Karts](Changing-Karts#read-and-set-the-state-of-a-kart).

## Load and save the player's setups

`saved_setups` lists what the player has saved for this kart on this track, sorted by name. The setups that come with a kart aren't among them, nor those whose name a script can't use.

| Field of `SavedSetup` | What it is |
| --- | --- |
| `name` | Its name |
| `is_loaded` | It was the last one loaded or saved. The kart's setup may have changed since then. |

```rust
use krp_script_hook_sdk::{Context, Result};

/// Loads the player's setup for rain if there is one, else the kart's own.
fn prepare_for_rain(context: &mut Context) -> Result<()> {
    let setups = context.saved_setups();
    match setups.iter().find(|setup| setup.name.contains("rain")) {
        Some(setup) => context.load_setup(&setup.name),
        None => context.load_default_setup(),
    }
}
```

| Function | What it does |
| --- | --- |
| `load_setup(name)` | Puts a saved setup on the kart, as the garage does |
| `load_default_setup()` | Puts the setup on that the kart has when it is new |
| `save_setup(name)` | Saves the present setup with the player's notes. Fails if there is one of this name, in capital or small letters. |
| `overwrite_setup(name)` | The same, but replaces it. **What the player had saved there is lost.** |

**Loading.** A loaded setup counts from when the kart next leaves the pit. The next session begins with the one that the player has chosen in the garage. Loading fails and changes nothing if there is no such setup, or if it is for another kart, damaged, or has something that the kart doesn't offer.

**Saving.** The garage lists the new setup and shows it as the loaded one. Use `overwrite_setup` only after you have asked the player, or for names that your script has given.

A name

- takes up to 95 bytes
- can't have any of `<>:"/\|?*`, or characters that the system's code page doesn't have
- can't end with a dot, or begin or end with a space
- can't be one that Windows or the garage uses for something else, such as `NUL` or `-Default-`

## Change tyres

`tyre_sets` lists the sets of the player's kart, of all types. A set's number is its place in this list, from 0. It is also the index for `SetupItem::TYRE_SET`.

| Field of `TyreSet` | What it is |
| --- | --- |
| `name` | Its name, such as `Medium 1` |
| `tyre_type` | Its type, as the index for `SetupItem::TYRE_TYPE` |
| `is_fitted` | It is on the kart |
| `wear` | The wear of each tyre's three zones, from 0 (new) to 1. The tyres are front left, front right, rear left, rear right. |

- `fit_tyre_set(set)` puts another set on. If it is of another type, the pressures become those that this type has at first.
- `renew_tyre_set(set)` takes the wear and heat of a set away.

```rust
use krp_script_hook_sdk::{Context, Result, TyreSet};

fn wear(set: &TyreSet) -> f32 {
    let zones = set.wear.as_flattened();
    zones.iter().sum::<f32>() / zones.len() as f32
}

/// Puts on the freshest set of the type that is on the kart.
fn fit_freshest(context: &mut Context) -> Result<()> {
    let sets = context.tyre_sets();
    let Some(fitted) = sets.iter().find(|set| set.is_fitted) else {
        return Ok(());
    };
    let same_type = sets
        .iter()
        .enumerate()
        .filter(|(_, set)| set.tyre_type == fitted.tyre_type);
    let freshest = same_type.min_by(|(_, a), (_, b)| wear(a).total_cmp(&wear(b)));
    match freshest {
        Some((number, set)) if !set.is_fitted => context.fit_tyre_set(number),
        _ => Ok(()),
    }
}
```

Where the sets aren't limited, the set on the kart also becomes new whenever it leaves the pit, unless the player has switched the aid `Aid::AUTO_TYRE_CHANGE` off. A script can [hold that aid](Changing-Karts#switch-a-driving-aid).

## Fixed setups and limited tyres

An event can give every kart the same setup. [`Context::rules`](Reading-the-Game#read-the-rules) tells it with `has_fixed_setup`, and says what the server leaves free. This binds the player's kart; spawned karts take everything.

| With a fixed setup, this works | If the event has |
| --- | --- |
| `FUEL` | `can_change_fuel` |
| `TYRE_TYPE` and the four pressures, `fit_tyre_set` with another type | `can_change_tyres` |
| `FRONT_SPROCKET`, `REAR_SPROCKET` | `can_change_final_ratio` |
| `TYRE_SET` and `fit_tyre_set` with a set of the same type | always |
| All other items | never |

- `change_setup` fails if any of the changes isn't allowed.
- `load_setup` takes only what is free from the saved setup. The rest stays as it is.
- `renew_tyre_set` fails where the tyre sets are limited: `Rules::limited_tyre_sets`.

```rust
use krp_script_hook_sdk::Context;

fn can_change_pressures(context: &Context) -> bool {
    context
        .rules()
        .is_none_or(|event| !event.has_fixed_setup || event.can_change_tyres)
}
```

## See also

- [Changing Karts](Changing-Karts)
- [Reading the Game](Reading-the-Game)
- [Panels](Panels): a window to choose from
- Example: [garage](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/garage.rs)
- [API reference](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
