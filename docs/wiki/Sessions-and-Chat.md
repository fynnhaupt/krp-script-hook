A script can turn a test session into a race or another session, give penalties, and read and write the chat.

To read what session runs and who is where, see [Reading the game](Reading-the-Game). To run the sessions of a server, see [Server sessions and races](Server-Sessions-and-Races).

## Start a session

`context.start_session(&plan)` turns a test session into another one, with the game's own rules, lights and times. For a race, the player's kart goes to its place on the grid.

```rust
use krp_script_hook_sdk::{Context, Result, SessionKind, SessionPlan};

/// A race over five laps with a warm-up lap.
fn race(context: &mut Context) -> Result<()> {
    context.start_session(&SessionPlan {
        has_warmup_lap: true,
        ..SessionPlan::race(5)
    })
}

/// Ten minutes of qualifying.
fn qualify(context: &mut Context) -> Result<()> {
    context.start_session(&SessionPlan::timed(SessionKind::QUALIFYING, 10))
}
```

| Field of `SessionPlan` | Meaning |
| --- | --- |
| `kind` | `SessionKind::PRACTICE`, `QUALIFYING`, `WARMUP`, `PREFINAL` or `FINAL` |
| `length` | Laps of a race, minutes of the others: 1 to 999 |
| `has_warmup_lap` | A race starts with a warm-up lap |
| `has_rolling_start` | A race starts from a rolling start instead of the lights |

`SessionPlan::race(laps)` is a final that is started by the lights. `SessionPlan::timed(kind, minutes)` is a session of some minutes.

- It works only in a test session, while the player is alone (`context.is_alone()`) and on the track.
- Another script that has started a session keeps it, and you get `Error::Taken`. Starting another one in place of your own is fine.
- `Event::SessionStarted` tells when it has begun.

## Go back to the test session

`context.end_session()` goes back to the test session, if this script has started another one. The test session is also back by itself after the end, and when the script stops. After a race the results stay for a minute first, after other sessions for a few seconds.

## Find the grid

`context.grid()` gives the places where the karts stand for the start of a race, the first place first. It is empty if the player isn't alone. Use it to put [spawned karts](Spawned-Karts-and-Ghosts) behind the player, who has the first place in a race that a script has started.

```rust
use krp_script_hook_sdk::{Context, KartLook, Result, SpawnedKart};

/// Puts a rival on the second place of the grid. Keep what it returns.
fn line_up(context: &mut Context, look: &KartLook) -> Result<Option<SpawnedKart>> {
    let Some(place) = context.grid().get(1).copied() else {
        return Ok(None);
    };
    let mut rival = context.spawn_kart(look, place.position, place.heading())?;
    rival.enter_session("Ada Apex", 901)?;
    Ok(Some(rival))
}
```

## Give a penalty

| Function | What it does |
| --- | --- |
| `give_penalty(number, offence, seconds)` | Adds whole seconds to the race time, from 1 to 86,400. They are in `Standing::penalty` |
| `drop_to_last(number, offence)` | Puts a driver to the last place. It counts only among drivers without a completed lap |

`number` is a race number: the player's, or that of a spawned kart that takes part in the session. The game shows a penalty in the chat, and `Event::Penalty` tells of it. Neither can be taken back.

```rust
use krp_script_hook_sdk::{Context, Offence};

/// Five seconds for cutting the track.
fn punish(context: &mut Context, number: i32) {
    if let Err(error) = context.give_penalty(number, Offence::CUTTING, 5) {
        // As for a driver who has finished
        context.log().info(format!("no penalty: {error}"));
    }
}
```

| `Offence` | What the penalty is for |
| --- | --- |
| `JUMP_START` | A jump start |
| `CUTTING` | Cut the track |
| `TOO_FAST` | Too fast in the rolling start |
| `TOO_SLOW` | Too slow in the rolling start |
| `LEFT_CORRIDOR` | Left the corridor in the rolling start |
| `OVERTAKING` | Overtook in the rolling start |

Both work only in a race, while the player is alone. They fail for a driver who has finished or is out. They also fail for one with five penalties already: the game would disqualify for the sixth.

`drop_to_last` also fails for a driver who has completed a lap. From then on the game goes by laps and times, so use `give_penalty` later. Of several drivers that were dropped, the one dropped later is behind.

## Read the chat

`Event::Chat` tells of each new line. Lines that scripts write or send don't come. `context.chat()` gives the last 100 lines, the oldest first.

| Field of `ChatLine` | Meaning |
| --- | --- |
| `name` | Who wrote it, in brackets if it is only for the player. Empty for messages of the server and the game |
| `text` | What it says |
| `color` | The colour the game shows it in |

```rust
use krp_script_hook_sdk::{Context, Event};

/// Logs what others write. Call it in `event`.
fn log_chat(context: &Context, event: &Event) {
    if let Event::Chat(line) = event
        && !line.name.is_empty()
    {
        context.log().info(format!("{}: {}", line.name, line.text));
    }
}
```

## Write into the chat

| Function | Who sees it |
| --- | --- |
| `show_chat(name, text, color)` | Only this player. The name stands in front and can be empty |
| `send_chat(text)` | Everybody or one player, as if the player had typed it |

```rust
use krp_script_hook_sdk::{Color, Context, Result};

/// A note that only this player reads.
fn note(context: &mut Context, text: &str) -> Result<()> {
    context.show_chat("Coach", text, Color::YELLOW)
}
```

`send_chat` works like the game's own chat:

| Start of the text | What happens |
| --- | --- |
| Nothing special | Goes to everybody |
| `@name` or `@#number` | Goes to one player |
| `!` | Is a command of the game for the server, such as `!start final` |
| `/` | Is a [command](Server-Commands-and-Polls) of a server script, if the server has some |

**Others see it as written by the player.** So write only what the player would want, and rarely.

- A text has at most 151 bytes, and a name 99, in the code page of the player's Windows. That is one byte per character in most languages, and two in Japanese, Chinese and Korean. Neither has line breaks.
- Both functions fail without a session.
- The game shows its chat only in sessions with others.

To send data to a script on the server, use a [message](Messages-and-Shared-State) and not the chat.

## See also

- [Events and telemetry](Events-and-Telemetry)
- [Spawned karts and ghosts](Spawned-Karts-and-Ghosts)
- [Server players and chat](Server-Players-and-Chat)
- Examples: [rivals](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/rivals.rs), [day_and_night](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/day_and_night.rs)
- [API reference on docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
