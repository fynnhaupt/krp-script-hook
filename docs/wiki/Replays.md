A script can save what the game has recorded, open replays, and steer them.

The game records every session in memory, up to a size that the player sets. In a replay, the karts are where they were then. `context.karts()` and `context.kart_state()` tell about them, but with less detail, see [Reading the game](Reading-the-Game).

## Find out what is recorded

`context.recording()` gives a `TimeSpan`: what the game has recorded of the running session, or what an open file has. It is `None` if there is nothing. The oldest part goes when the memory is full.

| Field of `TimeSpan` | Meaning |
| --- | --- |
| `start` | Where it begins, in seconds since the player joined the session |
| `end` | Where it ends, in seconds since the player joined the session |

## Save a replay

`context.save_replay(path, part)` saves the recording, or with a `TimeSpan` only a part of it.

```rust
use krp_script_hook_sdk::{Context, Error, Result, TimeSpan};

/// Saves the last 30 seconds.
fn save_highlight(context: &Context, name: &str) -> Result<()> {
    let recorded = context
        .recording()
        .ok_or_else(|| Error::new("nothing is recorded"))?;
    let part = TimeSpan {
        start: recorded.end - 30.0,
        ..recorded
    };
    context.save_replay(format!("{name}.rpy"), Some(part))
}
```

- A relative path starts at the game's folder for replays. The player finds the file in the menu if it ends in `.rpy`.
- **An existing file is replaced.** Give each one a name of its own.
- A part that begins before the recording or ends after it is cut. It fails if nothing of the part is recorded.

## Open and close a replay

| Function | What it opens | Where it works |
| --- | --- | --- |
| `open_replay()` | The running session, 10 seconds before its end | In the pit. On the track only while the player is alone |
| `open_replay_file(path)` | A file, standing still at its beginning | Only in the menu, not in an event, and only if the file's track is installed |
| `close_replay()` | Closes it and goes back to where it was opened | In a replay |

They happen after the scripts of this frame. So wait until `context.replay()` gives something before you steer it:

```rust
use krp_script_hook_sdk::{Context, Hotkey, Key, Result, Script, script};

struct SlowMotion {
    is_opening: bool,
}

impl Script for SlowMotion {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F7)?;
        Ok(Self { is_opening: false })
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        let result = if context.replay().is_some() {
            context.close_replay()
        } else {
            context.open_replay().map(|()| self.is_opening = true)
        };
        if let Err(error) = result {
            context.log().warning(error.to_string());
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if self.is_opening && context.replay().is_some() {
            self.is_opening = false;
            if let Err(error) = context.set_replay_speed(0.5) {
                context.log().warning(error.to_string());
            }
        }
    }
}

script!(SlowMotion);
```

From the track, the game is paused while the replay is open. Afterwards its pause menu is open, as with the player's own key for it.

A relative path for `open_replay_file` starts at the game's folder for replays too.

## Read the open replay

`context.replay()` gives a `Replay`, or `None` if none is open.

| Field of `Replay` | Meaning |
| --- | --- |
| `source` | What it shows, see below |
| `span` | What there is to show, as a `TimeSpan` |
| `position` | The moment it shows now, in seconds |
| `speed` | `1` is normal, `0` stands still, below zero it goes backwards |
| `is_live` | It follows the running session, whose end is always now |
| `kart` | The number of the watched kart, or `-1` |
| `camera` | The camera, as a place in `replay_cameras()` |

| `ReplaySource` | Meaning |
| --- | --- |
| `SESSION` | The running session, opened from the pit |
| `FILE` | A file |
| `LIVE` | The running session, live: spectating |
| `INTRO` | The game's intro |
| `INSTANT` | The running session, opened from the track. It closes by itself at the end of the recording |

## Go to a moment and set the speed

| Function | What it does |
| --- | --- |
| `seek_replay(position)` | Shows another moment, in seconds as in `Replay::span`. One outside the span becomes its beginning or end |
| `set_replay_speed(speed)` | Sets the speed, from `-16` to `16`. `0` stops it |

The game knows whole speeds, and slow ones that are a half, a third and so on down to a sixteenth. Others are rounded to one of these. If the replay follows the running session live, both functions end that.

## Choose the kart and the camera

| Function | What it does |
| --- | --- |
| `watch_kart(kart)` | Watches another kart, by its number |
| `replay_cameras()` | The names of the cameras, in the player's language: first the automatic one, then those on the watched kart, then those the player steers |
| `set_replay_camera(index)` | Chooses one by its place in that list |

```rust
use krp_script_hook_sdk::{Context, Result};

/// Shows the last ten seconds of a kart with the automatic camera.
fn show_finish(context: &mut Context, kart: i32) -> Result<()> {
    let Some(replay) = context.replay() else {
        return Ok(());
    };
    context.watch_kart(kart)?;
    context.set_replay_camera(0)?;
    context.seek_replay(replay.span.end - 10.0)?;
    context.set_replay_speed(1.0)
}
```

For a camera of your own, use `hold_camera` or `hold_viewpoint`, see [Cameras and HUD](Cameras-and-HUD). They work in a replay too.

## Errors

All functions that steer a replay fail if none is open. `watch_kart` fails for a kart that isn't there, and `set_replay_camera` for a place that isn't in the list.

## See also

- [Cameras and HUD](Cameras-and-HUD)
- [Spawned karts and ghosts](Spawned-Karts-and-Ghosts): a ghost can be shown in a replay too
- Example: [highlights](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/highlights.rs)
- [API reference on docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
