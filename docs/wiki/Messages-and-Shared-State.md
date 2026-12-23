Scripts can talk to each other: a script in a player's game with the server script of the same name, and scripts that run side by side. This page is for both kinds of script.

## Choose the right way

| | Message | Shared state | Script message |
| --- | --- | --- | --- |
| Between | A script and its counterpart | A server script and its counterparts | Scripts in the same game, or on the same server |
| Direction | Both ways | Only from the server to the players | To one script or to all others |
| What arrives | Every message, in order | Only the newest value of each key | Every message, in order |
| Who joins later | Gets nothing of before | Gets all values | Gets nothing of before |
| Good for | What happens once, such as a click | What holds until it changes, such as a score | Working together with other scripts |

All three carry a name or key and some bytes. What the bytes mean is up to the scripts. The other script can be newer or older than you expect, so check what comes.

## Set up counterparts

A server script and the script of the same name in a player's game are **counterparts**. The name of a script is that of its folder. So put both DLLs into folders of the same name:

```text
<game folder>\scripts\announcer\announcer.dll      the script for players
<server folder>\scripts\announcer\announcer.dll    the server script
```

- Upper and lower case count.
- The name may have at most 100 bytes.
- Scripts with other names never see the messages or the state.
- Where the server doesn't let players run scripts, nobody runs a counterpart. See [How scripts work](How-Scripts-Work).

## Know when the counterpart runs

The server script goes first. It is told when a player runs the counterpart:

| On the server | Meaning |
| --- | --- |
| `Event::CounterpartStarted(player)` | The player runs the counterpart from now on. Comes after `PlayerJoined` |
| `Event::CounterpartStopped(player)` | It doesn't run any more: it crashed, or the player isn't there any more. Comes exactly once after each `CounterpartStarted` |
| `context.runs_counterpart(player)` | Whether it runs right now |

In the player's game, sending is an error until the server has answered. That takes a moment after the player has joined. So let the server script send the first message, and answer it.

## Send messages between server and player

| Side | Function | Goes to |
| --- | --- | --- |
| Player | `send_message(name, data)` | The server script |
| Server | `send_message(name, data)` | Everybody who runs the counterpart |
| Server | `send_message_to(player, name, data)` | One player |

Both sides get them in `Script::message`, before the next `frame`. Other players don't see them.

This server script shows a text to everybody who joins, and hears when it was read:

```rust
use krp_script_hook_sdk::server::{Context, Event, Player, Script};
use krp_script_hook_sdk::{Result, server_script};

struct Notices;

impl Script for Notices {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self)
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        if let Event::CounterpartStarted(player) = event
            && let Err(error) = context.send_message_to(player.id, "show", b"Drive fair!")
        {
            context.log().warning(error.to_string());
        }
    }

    fn message(&mut self, context: &mut Context, player: &Player, name: &str, _data: &[u8]) {
        if name == "read" {
            context.log().info(format!("{} has read it", player.name));
        }
    }
}

server_script!(Notices);
```

And this is its counterpart in the player's game:

```rust
use krp_script_hook_sdk::{Color, Context, Hotkey, Key, Result, Script, script};

struct Notices {
    text: Option<String>,
}

impl Script for Notices {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F8)?;
        Ok(Self { text: None })
    }

    fn message(&mut self, _context: &mut Context, name: &str, data: &[u8]) {
        if name == "show" {
            self.text = Some(String::from_utf8_lossy(data).into_owned());
        }
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        if self.text.take().is_some()
            && let Err(error) = context.send_message("read", &[])
        {
            context.log().warning(error.to_string());
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if let Some(text) = &self.text {
            let text = format!("{text} (F8)");
            context.draw().text((40.0, 120.0), 40.0, Color::YELLOW, &text);
        }
    }
}

script!(Notices);
```

### What arrives

- Messages arrive complete, once each, and in the order they were sent, also on a bad connection.
- What is still waiting or on its way is lost without an error when the player leaves, loses the connection or loads again for a restart of the event, or when one of the two scripts stops. If something must not get lost, let the counterpart answer it.
- **On the server, don't trust what comes from a player.** The player's hook or script can be a changed one. Only whom it is from is certain. So check it, and don't log or answer all of it.

### When sending fails

Sending to the server or to one player fails in these cases, and nothing is sent then:

- the other side doesn't run the script, or hasn't said so yet,
- the name or the data is too long,
- the scripts have sent too much in a short time,
- the other side is too old for more than 800 bytes, see [Versions](#versions).

`send_message` on the server fails if nobody runs the counterpart, or if the name or the data is too long. It also fails if only some players can't get it. The error names those then, and **all others get the message**. So don't send it to all again. If you have to know who gets it, use `send_message_to` for each.

## Share state with players

For what holds until it changes, a server script sets a value under a key. Its counterparts read it. Who joins later gets all values by itself.

| Side | Function | What it does |
| --- | --- | --- |
| Server | `set_state(key, value)` | Sets a value for all players. Nothing happens if it is there already |
| Server | `clear_state(key)` | Takes it away |
| Server | `set_player_state(player, key, value)` | Sets a value for one player. It goes before the one for all |
| Server | `clear_player_state(player, key)` | Takes it away. The player has the one for all again, if there is one |
| Player | `state(key)` | Reads a value, or `None` if there is none |
| Player | `Event::StateChanged { key }` | A value is another one now, or gone |

On the server:

```rust
use krp_script_hook_sdk::server::{Context, PlayerId};
use krp_script_hook_sdk::Result;

/// Shares the score of a match with all, and with one player that it is his turn.
fn share(context: &mut Context, score: [u16; 2], next: PlayerId) -> Result<()> {
    let bytes = score.map(u16::to_le_bytes).concat();
    context.set_state("score", &bytes)?;
    context.set_player_state(next, "turn", b"yes")
}
```

In the player's game:

```rust
use krp_script_hook_sdk::{Context, Event};

/// Reads the score when it has changed. Call it in `event`.
fn read_score(context: &Context, event: &Event, score: &mut Option<[u16; 2]>) {
    if let Event::StateChanged { key } = event
        && *key == "score"
    {
        *score = context
            .state(key)
            .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
            .map(|[a, b, c, d]| [u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])]);
    }
}
```

- If a value changes faster than it can be sent, the player never sees those in between. Use messages for what has to arrive each time.
- When a message arrives, all values are at least as new as when it was sent. That includes the first message after `CounterpartStarted`.
- Players can't change the state. Let them send a message instead.
- `set_player_state` works before the player runs the counterpart. It fails if the player isn't there.

### How long a value stays

| Value | Ends when |
| --- | --- |
| For all | The script clears it or stops. A restart of the event doesn't end it |
| For one player | The script clears it or stops, or the player leaves. A restart of the event counts as leaving |

In the player's game there is no state until the player has joined and for a moment after that. It is gone once the player has left or the server script has stopped. When the event starts again, the server sends the values anew. `StateChanged` comes for each value that was set before the player joined, too. It also comes for all values when they go.

## Talk to scripts beside yours

Scripts in one player's game, or on one server, can send each other script messages. That works the same for both kinds of script, and needs no connection.

| Function | What it does |
| --- | --- |
| `send_script_message_to(script, name, data)` | Sends to the script with this name |
| `send_script_message(name, data)` | Sends to all others. It is no error if there are none |
| `runs_script(script)` | Whether a script with this name runs here. Upper and lower case count |

`Script::script_message` gets them, with the name of the sender. `send_message` and `message` have nothing to do with it: those are for the counterpart.

```rust
use krp_script_hook_sdk::{Context, Event, Result, Script, script};

struct Lights {
    are_on: bool,
}

impl Script for Lights {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self { are_on: false })
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        if let Event::ScriptStarted { name } = event
            && *name == "dashboard"
            && let Err(error) = context.send_script_message_to("dashboard", "lights", b"off")
        {
            context.log().warning(error.to_string());
        }
    }

    fn script_message(&mut self, _context: &mut Context, script: &str, name: &str, data: &[u8]) {
        if script == "dashboard" && name == "switch" {
            self.are_on = data == b"on";
        }
    }
}

script!(Lights);
```

| Event | Meaning |
| --- | --- |
| `ScriptStarted { name }` | Another script has started, whichever of the two was first. Messages can go to it, and all of its own come after this |
| `ScriptStopped { name }` | Another script has crashed and is switched off. Its last messages came before this. It doesn't come when all scripts stop together |

- All scripts start one after another. In `load`, some of the others don't run yet. Wait for `ScriptStarted` before you send to one.
- Script messages arrive with the next frame, before `frame`, once each and in the order they were sent.
- Hotkeys come before their frame. What a script sends in `hotkey` arrives with that frame.
- The answer to a message arrives one frame after it at the earliest.
- `send_script_message_to` fails if no such script runs, and if it is your script itself.
- Messages that still wait are lost when all scripts stop, or when the script they are for crashes.

## Limits

| | Message | Shared state | Script message |
| --- | --- | --- | --- |
| Name or key | 64 bytes | 64 bytes, without a zero in it | 64 bytes |
| Data | 256 KiB | 64 KiB for all values together | 256 KiB |
| Rate | 16 KiB at once, then 16 KiB per second | Shares the rate of the messages | 256 messages and 4 MiB per frame and script |
| Too much | An error, and nothing is sent | Waits | An error, and nothing is sent |

**Messages**

- The rate is for all scripts together, to each player. The connection is shared with laps and session states. A player's scripts have the same to the server.
- A message counts with its data, both names and about 40 bytes more.
- A message of up to 800 bytes goes at once.
- A larger one goes bit by bit and keeps to the rate by itself. 256 KiB take about 17 seconds, or some minutes while other scripts send as much as they can.
- What the script sends after a large message waits behind it. It also waits behind shared state that is not sent yet. Other scripts can still send, but only one large message at a time goes to each player.
- Each script can have two of the largest messages waiting for each player.

**Shared state**

- A script has 64 KiB for all players, and 64 KiB more for each player. Each value counts with its key and 64 bytes more.
- A value that doesn't fit is an error, and the value is as before.
- 64 KiB take about 4 seconds if nothing else is sent.

**Script messages**

- A message to all counts once.

## Versions

A player's krp-script-hook can be older or newer than the server's krp-server. What both know goes on working.

If one side is from before there were shared state and large messages:

- sending more than 800 bytes gives an error,
- the counterpart has no state,
- the log has a warning.

`context.hook_version(player)` tells a server script which version a player has, whether or not a counterpart runs there. `HookVersion` has the fields `major`, `minor` and `patch`. Later versions are greater.

```rust
use krp_script_hook_sdk::server::{Context, HookVersion, PlayerId};

/// Whether a player has at least this version.
fn is_new_enough(context: &Context, player: PlayerId) -> bool {
    let needed = HookVersion {
        major: 1,
        minor: 0,
        patch: 0,
    };
    context
        .hook_version(player)
        .is_some_and(|version| version >= needed)
}
```

- The player's hook tells it a moment after `PlayerJoined`. If there is still none after a second or two, the player has no hook, or an older one that doesn't tell it.
- The first versions that told it did so only where scripts of players are allowed.
- Like all that comes from a player, it can be made up.

## See also

- [Server: acting on players](Server-Acting-on-Players), for what a server script can do without a counterpart
- [Events and telemetry](Events-and-Telemetry) and [Server events and karts](Server-Events-and-Karts)
- Examples: [announcer](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/announcer.rs) with [server_announcer](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_announcer.rs), [menu](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/menu.rs) with [horn](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/horn.rs)
- API reference on docs.rs: [for scripts](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/), [for server scripts](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/)
