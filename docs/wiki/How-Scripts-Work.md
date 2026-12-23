This page explains what all scripts have in common: when they are called, what they may do then, how errors and handles work, and which units the SDK uses. The other pages build on it.

It is written for scripts in a player's game. Most of it holds for [server scripts](Server-Getting-Started) too; they have their own `Script` and `Context` in the module `server`.

- [The parts of a script](#the-parts-of-a-script)
- [Callbacks](#callbacks)
- [The context](#the-context)
- [The log](#the-log)
- [Errors](#errors)
- [Asking and listening](#asking-and-listening)
- [Setting, holding and releasing](#setting-holding-and-releasing)
- [Things that end when you drop them](#things-that-end-when-you-drop-them)
- [Starting and stopping](#starting-and-stopping)
- [On a server](#on-a-server)
- [Threads](#threads)
- [Crashes](#crashes)
- [Race numbers](#race-numbers)
- [Places, axes and units](#places-axes-and-units)
- [Texts from the game](#texts-from-the-game)
- [Codes: numbers with names](#codes-numbers-with-names)
- [Versions](#versions)

## The parts of a script

A script is a type that implements `Script`. The macro `script!` registers it. Use the macro once per crate.

```rust
use krp_script_hook_sdk::{Context, Event, Result, Script, script};

struct LapCounter {
    laps: u32,
}

impl Script for LapCounter {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self { laps: 0 })
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        if let Event::Lap(lap) = event {
            self.laps += 1;
            context.log().info(format!("kart {} did a lap", lap.number));
        }
    }

    fn unload(&mut self, context: &mut Context) {
        context.log().info(format!("{} laps in all", self.laps));
    }
}

script!(LapCounter);
```

Only `load` is required. The type is the script's memory: what it has to remember between two calls is a field of it.

The script's name is the name of its folder: `scripts\horn\horn.dll` is the script `horn`.

## Callbacks

The hook calls these functions of `Script`:

| Function | When it runs |
| --- | --- |
| `load(context)` | The script starts. Returns the script, or an error: then it isn't started, and the error is logged. |
| `frame(&mut self, context)` | Once per frame, on every screen of the game, also while it is paused or loading. |
| `event(&mut self, context, event)` | Something happened in the game. Runs before the `frame` that shows it. See [Events and telemetry](Events-and-Telemetry). |
| `telemetry(&mut self, context, telemetry)` | The player's kart was simulated for another 10 ms: 100 times per second while it is on the track. Several times in a frame if the frame is long, and not at all during a pause. |
| `hotkey(&mut self, context, hotkey)` | A hotkey of this script was pressed. See [Input](Input). |
| `controller_hotkey(&mut self, context, input)` | An input of a controller that this script registered as a hotkey was pressed. See [Input](Input). |
| `message(&mut self, context, name, data)` | The server script of the same name has sent a message. See [Messages and shared state](Messages-and-Shared-State). |
| `script_message(&mut self, context, script, name, data)` | Another script in the same game has sent a message. `script` is its name. |
| `unload(&mut self, context)` | The script ends. Isn't called after a crash. |

### The order in a frame

At the start of each frame the hook calls the scripts in this order:

1. `hotkey`
2. `controller_hotkey`
3. `event`, for what the hook has noticed since the last frame, such as a new session or a driver who joined
4. `message`, and `event` for what had to wait, in the order it came
5. `event` with `ScriptStarted` and `ScriptStopped`, and `script_message`, in the order it came
6. `frame`

`telemetry` and some events, such as `Event::Lap`, come from the game itself. They run when the game reports them, between two frames.

Scripts are called one after another, in the order they started. A script is never called twice at a time: if you do something in a callback that causes an event, that event comes in the next frame.

### Be quick

The game stands still while a callback runs. Do slow work, such as a download, in a [thread](#threads).

## The context

Every callback gets a `Context`. It is the way to the game: nearly everything in this wiki is a function of it.

The game can only be called on its main thread, and only while the hook calls the script. That is why a `Context` exists only inside a callback. You can't keep it in a field or send it to a thread.

These functions belong to every script:

| Function | Returns |
| --- | --- |
| `context.log()` | A `Log`, which writes into the log file. It can be kept, copied and used in every thread. |
| `context.name()` | The script's name as a `String`. |
| `context.folder()` | The script's folder as a `PathBuf`, for files of its own. |
| `context.elapsed()` | The seconds since the last frame, as `f32`. It is `0` outside `frame`. |

`elapsed` can be long: loading a track takes a second or more. Use it for everything that moves or runs out, so that the script does the same at every frame rate.

### Keep a file in the script's folder

```rust
use std::fs;

use krp_script_hook_sdk::{Context, Result};

fn read_name(context: &Context) -> String {
    let file = context.folder().join("name.txt");
    fs::read_to_string(file).unwrap_or_else(|_| "nobody".to_owned())
}

fn save_name(context: &Context, name: &str) -> Result<()> {
    fs::write(context.folder().join("name.txt"), name)?;
    Ok(())
}
```

The `?` works because an `std::io::Error` turns into the SDK's `Error`.

## The log

`Log` has three functions. Each takes a text and writes a line:

| Function | For |
| --- | --- |
| `info` | Normal output. |
| `warning` | Something is off, but the script goes on. The line has `WARNING` in it. |
| `error` | Something failed. The line has `ERROR` in it. |

A text with several lines becomes several lines in the log. The file is `Documents\PiBoSo\Kart Racing Pro\krp-script-hook\log.txt`. Each line has the seconds since the hook started and the script's name. For the errors that the hook itself writes, see [Troubleshooting](Troubleshooting).

## Errors

What can fail returns a `Result<T>`, which is `std::result::Result<T, Error>`. `Error` has these variants, and later versions may add more, so a `match` needs a `_` arm:

| Variant | Meaning |
| --- | --- |
| `Error::Taken { by }` | Only one script can have this at a time, and the script with the name `by` has it. |
| `Error::Failed(text)` | It didn't work, for the reason in the text. |

`Error::new(text)` makes an error of your own, for example to end `load`. `to_string()` gives a text for the log or the player.

In `load`, pass errors on with `?` if the script makes no sense without the thing. In the other callbacks, log them:

```rust
use krp_script_hook_sdk::{Context, Error, GameEffect, EffectLook, Result};

fn more_smoke(context: &mut Context) -> Result<()> {
    let look = EffectLook {
        amount: 2.0,
        ..EffectLook::default()
    };
    context.hold_effect(GameEffect::SMOKE, &look)
}

fn try_it(context: &mut Context) {
    match more_smoke(context) {
        Ok(()) => {}
        Err(Error::Taken { by }) => context.log().info(format!("{by} has the smoke already")),
        Err(error) => context.log().warning(error.to_string()),
    }
}
```

An error in `frame` can come again in every frame and fill the log. Stop trying after the first one, as the examples do.

## Asking and listening

There are two ways to know about the game:

- **Ask.** A `Context` answers questions about the game as it is right now, such as `context.karts()`. Outside a session the answers are empty: `None` or an empty list. See [Reading the game](Reading-the-Game).
- **Listen.** `event` tells what happens, once. See [Events and telemetry](Events-and-Telemetry).

Ask in `frame` for what you show. Listen for what you react to.

## Setting, holding and releasing

Some changes happen once: a kart is moved, or its fuel is set. The game goes on from there.

Others are **held**. A script holds something, such as gravity, the camera or a driving control, and it stays as the script set it. Most of these functions are called `hold_...` and `release_...`. An exception is `set_kart_value`: it sets some values of a kart once, such as the fuel, and holds others, such as the power, until `release_kart_value`. See [Changing karts](Changing-Karts).

- What is held goes back when the script releases it, stops or crashes. You don't have to clean up in `unload`.
- The script that holds something can call `hold_...` again with another value.
- Most things have one owner at a time. The first script gets it, and all others get `Error::Taken` until it is released. The same goes for hotkeys and for the player's input.
- Releasing something that another script holds does nothing.
- Some things end by themselves when the event closes. The page of each thing says so.

Not everything has one owner:

| What | With several scripts |
| --- | --- |
| Forces and torques on a kart | Those of all scripts add up. |
| Drawings on the screen | All show. Those of scripts that started later cover the others. |
| Events, telemetry and frames | Every script gets them. |

A server script can hold some things in a player's game too. The player's own scripts go first: they get what the server holds, and the server has it again after their release. See [Acting on players](Server-Acting-on-Players).

## Things that end when you drop them

Some functions return a handle for something that the hook keeps for your script. **When the handle is dropped, the thing is gone.** So keep it in a field as long as you need it.

| Handle | Page |
| --- | --- |
| `Image` | [Drawing on the screen](Drawing-on-the-Screen) |
| `WorldObject`, `Lamp` | [Objects in the world](Objects-in-the-World) |
| `Particles`, `Trail` | [Particles and trails](Particles-and-Trails) |
| `Inset` | [Cameras and HUD](Cameras-and-HUD) |
| `SpawnedKart`, `Ghost` | [Spawned karts and ghosts](Spawned-Karts-and-Ghosts) |
| `Sound` | [Sound](Sound) |

`PlayingSound` is an exception: the sound goes on without it.

```rust
use krp_script_hook_sdk::{Color, Context, Result, Vec3, WorldObject};

#[derive(Default)]
struct Marker {
    ball: Option<WorldObject>,
}

impl Marker {
    fn show(&mut self, context: &mut Context, at: Vec3) -> Result<()> {
        // An old ball is dropped here, and so it disappears
        self.ball = Some(context.create_ball(at, 0.5, Color::RED)?);
        Ok(())
    }

    fn hide(&mut self) {
        self.ball = None;
    }
}
```

A mistake that is easy to make: `context.create_ball(at, 0.5, Color::RED)?;` alone drops the ball at once, and nothing shows.

Handles stay on the game's main thread, like the `Context`.

## Starting and stopping

All scripts start with the game, one after another in the order of their names. In `load` some of the others don't run yet: wait for `Event::ScriptStarted` before you send one a message.

Scripts stop when the game closes, and when the player joins [a server](#on-a-server). They can then start again while the game still runs. So `load` can run several times:

- The old value of your type is dropped after `unload`, and `load` makes a new one. What has to last goes into a file in `context.folder()`.
- The DLL stays in memory. **A `static` still has its old value** when the script starts anew. Set it in `load`.
- A script that starts during an event gets `Event::Opened` first, then the session and the drivers, as if it had been there from the beginning.
- A script whose `load` returned an error is tried again the next time that scripts start. One that crashed is not: it stays off until the game is started again.

```rust
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use krp_script_hook_sdk::{Context, Result, Script, script};

static FRAMES: AtomicU32 = AtomicU32::new(0);

struct Counter;

impl Script for Counter {
    fn load(_context: &mut Context) -> Result<Self> {
        // It may still have the count from before the player joined a server
        FRAMES.store(0, Relaxed);
        Ok(Self)
    }

    fn frame(&mut self, _context: &mut Context) {
        FRAMES.fetch_add(1, Relaxed);
    }
}

script!(Counter);
```

`unload` is the place to end your threads and save files. What the script registered, held or created goes by itself.

## On a server

The server decides whether scripts of players run.

| Where the player is | Scripts |
| --- | --- |
| In the menus | Run |
| Alone, as in a test session | Run |
| On a server started with `krp-server.exe` | Run, unless the server forbids them |
| On any other server | Off |
| In a session that another player hosts from inside the game, or that this player hosts for others | Off |

All scripts stop when the player joins a server. They start anew once it has allowed them, usually before the player has loaded. If they were off, they start anew after the player has left. If they stay off, the hook says why on the screen and in the log.

This is no protection against cheating: a changed hook can ignore the server.

Some functions work only while the player is alone. `context.is_alone()` tells whether that is so, and the pages say which functions need it.

## Threads

The hook calls a script on the game's main thread, and only there can the game be called. Do slow work in a thread of your own, hand the result over, and use it in the next `frame`. End the thread in `unload`.

This script looks at a file every second without holding up the game:

```rust
use std::fs;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use krp_script_hook_sdk::{Color, Context, Result, Script, script};

struct Notes {
    text: String,
    texts: Receiver<String>,
    /// The thread ends when this is dropped
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Script for Notes {
    fn load(context: &mut Context) -> Result<Self> {
        let file = context.folder().join("notes.txt");
        let log = context.log();
        let (sender, texts) = mpsc::channel();
        let (stop, is_stopped) = mpsc::channel::<()>();
        let thread = thread::spawn(move || {
            while is_stopped.recv_timeout(Duration::from_secs(1)) == Err(RecvTimeoutError::Timeout) {
                match fs::read_to_string(&file) {
                    Ok(text) => {
                        let _ = sender.send(text);
                    }
                    Err(error) => {
                        log.warning(format!("{}: {error}", file.display()));
                        return;
                    }
                }
            }
        });
        Ok(Self {
            text: String::new(),
            texts,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    fn frame(&mut self, context: &mut Context) {
        if let Some(text) = self.texts.try_iter().last() {
            self.text = text;
        }
        context.draw().text((40.0, 40.0), 30.0, Color::WHITE, &self.text);
    }

    fn unload(&mut self, _context: &mut Context) {
        self.stop = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

script!(Notes);
```

`Log` works in every thread. `Context` and the handles don't, and the compiler tells you so.

## Crashes

If a script panics, accesses memory it must not, or overflows the stack, the hook switches it off and removes what it registered, held and created. The game and the other scripts go on. The log says where a panic came from.

- `unload` isn't called after a crash, and the script stays off until the game is started again. So a thread of a crashed script goes on.
- It needs the default `panic = "unwind"`. Don't set `panic = "abort"`.
- It covers only what the hook calls. **A bad memory access in a thread of your own still ends the game.**

## Race numbers

Karts and drivers go by their race number, an `i32`. `Kart`, `Driver`, `Standing`, `Lap` and most events have it as `number`, and functions such as `context.kart_state(number)` take it.

- A driver's number can change when he leaves and comes back. Don't keep it for longer.
- A [spawned kart](Spawned-Karts-and-Ghosts) has a negative number.
- `Player` also has an `id`, the number that the server knows a player by. That is not the race number.

This is how to get the state of the player's own kart:

```rust
use krp_script_hook_sdk::{Context, KartState};

fn own_state(context: &Context) -> Option<KartState> {
    let kart = context.player_kart()?;
    context.kart_state(kart.number)
}
```

It is `None` if the player only watches, or if the kart isn't on the track.

## Places, axes and units

Unless a page says something else, the SDK uses these units:

| What | Unit |
| --- | --- |
| Places, lengths | Metres |
| Speed | Metres per second. Times 3.6 is km/h, times 2.237 is mph. |
| Headings | Degrees |
| Turning speed | Radians per second |
| Temperature | °C |
| Pressure | kPa |
| Force | Newtons |
| Lap times, splits and penalties that you read | Milliseconds |
| `elapsed` and `Telemetry::time` | Seconds |
| Drawings on the screen | Units of which the screen is always 1080 high. See [Drawing on the screen](Drawing-on-the-Screen). |

### Vec3: a point or a direction

`Vec3` has the fields `x`, `y` and `z`. **`y` is up.** The ground lies in `x` and `z`. Heading 0° looks along `+z`, and 90° along `+x`.

| Use | Result |
| --- | --- |
| `Vec3::new(x, y, z)` | A new one, also in a `const` |
| `Vec3::default()` | All zeros |
| `a + b`, `a - b` | Sum and difference |
| `a * 2.0` | Longer or shorter |
| `a.dot(b)` | The dot product |
| `a.length()` | The length. `(a - b).length()` is the distance between two points. |

### Pose: a place and how it is turned

| Field | Meaning |
| --- | --- |
| `right` | Where the right side points |
| `up` | Where the top points |
| `forward` | Where the front points |
| `position` | Where it is |

| Use | Result |
| --- | --- |
| `Pose::upright(position, heading)` | Upright at a place, with a heading in degrees |
| `Pose::default()` | Upright in the origin, facing `+z` |
| `pose.heading()` | The heading in degrees, from -180 to 180 |
| `pose.point(local)` | A point given in the thing's own axes (right, up, forward) as a point in the world |

With `point` you place something relative to a kart:

```rust
use krp_script_hook_sdk::{Context, Pose, Vec3};

/// A place 5 m in front of the player's kart and 1 m to its right, with the same heading.
fn ahead(context: &Context) -> Option<Pose> {
    let kart = context.player_kart()?;
    let pose = context.kart_state(kart.number)?.pose;
    let place = pose.point(Vec3::new(1.0, 0.0, 5.0));
    Some(Pose::upright(place, pose.heading()))
}
```

Places along the track, in metres from the start of the centre line, are a `TrackPosition`. See [Reading the game](Reading-the-Game).

## Texts from the game

Names in the SDK's structs are a `Text<N>`: a short UTF-8 text with room for `N` bytes. Use it like a `&str`.

- All functions of `str` work on it, such as `kart.driver.len()`.
- `to_string()` makes a `String`, `{}` prints it, and `==` compares it with a `&str` or another `Text` of the same size.
- `"text".into()` makes one. What doesn't fit is cut off, always between two characters. At most `N - 1` bytes fit.
- `Text::default()` is empty.

```rust
use krp_script_hook_sdk::{Context, KartLook};

fn is_max_here(context: &Context) -> bool {
    context.karts().iter().any(|kart| kart.driver == "Max")
}

fn yellow_helmet(mut look: KartLook) -> KartLook {
    look.helmet_paint = "yellow".into();
    look
}
```

To compare the text behind a reference with a literal, write `*name == "horn"`.

## Codes: numbers with names

Kinds of things, such as `Surface`, `SessionKind` or `Key`, are not a Rust `enum`. They are a number with named constants, because a newer hook may know more values than your script.

- Compare with the constants: `surface == Surface::GRASS`. They work in a `match` too, which always needs a `_` arm.
- `.0` is the number, an `i32`. `Surface(4)` makes a value from a number.
- `Surface::ALL` is a list of all values that your version of the SDK knows.
- `{:?}` prints the name of the constant, such as `GRASS`. For a value that this version doesn't know, it prints the number: `Surface(12)`.

```rust
use krp_script_hook_sdk::Surface;

fn is_beside_the_track(surface: Surface) -> bool {
    match surface {
        Surface::GRASS | Surface::SAND | Surface::SOIL | Surface::TURF => true,
        // Also a kind that a newer hook may know
        _ => false,
    }
}

fn names() -> Vec<String> {
    Surface::ALL.iter().map(|surface| format!("{surface:?}")).collect()
}
```

The constants of each type are on the page of what it is for. `Error` and `Event` are real enums, but may get more variants, so a `match` over them needs a `_` arm too.

## Versions

The hook and a script talk through a C interface with a version of its own, `abi::VERSION`. The hook checks it when it loads a script.

- **Before version 1.0 of the interface, both must have the same version.** If not, the script isn't loaded, and the log says whether to update the hook or to build the script anew. It happens after an update of the hook or of the SDK that changes the interface.
- A small step of the SDK, such as from 0.1.0 to 0.1.1, can bring a new version of the interface, and `cargo update` takes such a step. Update the SDK on purpose, together with the hook.
- From 1.0 on, a newer hook will run older scripts with the same major version.

So tell players which version of the hook your script needs, and build it anew when the interface changes. The interface for scripts of players and that for server scripts have separate versions.

The SDK's changes are in its [changelog](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/CHANGELOG.md), which also says when scripts have to be built again.

The modules `abi` and `server::abi` are that C interface itself. A script written with the SDK doesn't need them.

## See also

- [Getting started](Getting-Started), [Examples](Examples) and [Troubleshooting](Troubleshooting)
- [Events and telemetry](Events-and-Telemetry), [Reading the game](Reading-the-Game) and [Input](Input)
- [Messages and shared state](Messages-and-Shared-State): working with other scripts and with a server
- Examples: [`hello`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/hello.rs), [`inspector`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/inspector.rs), [`rough_ground`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/rough_ground.rs) for a file in the script's folder
- [API reference on docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
