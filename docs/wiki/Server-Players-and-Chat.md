A server script can list the players, write to them, keep them quiet, remove them, and refuse them before they join. It can also make admins and hear what they order.

## List the players

`context.players()` gives everybody who has joined and not left, spectators too. Who is still loading isn't in it.

```rust
use krp_script_hook_sdk::server::Context;

/// Writes into the log who drives and who watches.
fn log_players(context: &Context) {
    for player in context.players() {
        let role = if player.is_spectator {
            "watches".to_owned()
        } else {
            format!("drives number {}", player.number)
        };
        context
            .log()
            .info(format!("{} ({}) {role}", player.name, player.guid));
    }
}
```

| Function | What it gives |
| --- | --- |
| `players()` | All players |
| `player(id)` | The player with this `PlayerId`, if still there |
| `player_with_number(number)` | The player who drives with this race number |

The fields of `Player`:

| Field | Meaning |
| --- | --- |
| `id` | The `PlayerId` |
| `name` | The name. Players choose it freely |
| `guid` | Names the player's licence. It is the same on every visit |
| `number` | The race number, `0` for a spectator |
| `is_spectator` | Watches and doesn't drive. Who joins during a race is a spectator at first, and can become a driver later: `Event::BecameDriver` tells of that |
| `on_track` | The kart is on the track and not in the pit |
| `may_watch` | May be watching the track live, with the pit's button "Replay". See below |

`may_watch` matters before a [restart of the event](Server-Sessions-and-Races#start-the-event-again), which would crash the game of somebody who watches. The server only knows where a player looks from. So it is always `true` for a spectator, and for everybody in the first moment after joining.

## Tell players apart

There are three ways to name somebody:

- **`PlayerId`** is the number from joining until leaving. The next player gets another one, so a script can keep it. Use it to act on somebody who is there now. It isn't the race number.
- **The race number** names a driver in the results, laps and karts.
- **The GUID** names the licence. Use it for everything that has to last, such as lists of marshals or bans. The game checks the licence, but a name is free to choose.

GUIDs are written as in the server's log and the live feed. A player can have an empty GUID, so don't take two empty ones for the same person.

## Write to the players

`send_chat` writes to everybody, as the server. `send_chat_to` writes to one player, and nobody else sees it.

```rust
use krp_script_hook_sdk::Result;
use krp_script_hook_sdk::server::{Context, Player};

fn welcome(context: &mut Context, player: &Player) -> Result<()> {
    // A name of the game has up to 31 characters, so this fits
    context.send_chat(&format!("{} has joined.", player.name))?;
    context.send_chat_to(player.id, "Welcome! Write /help to see the commands.")
}
```

- A text is one line without line breaks and has at most 99 bytes in the code page of the server's Windows. That is one byte per character in most languages, and two in Japanese, Chinese and Korean. A longer text is an error, and nothing is sent.
- A character that the code page doesn't have arrives as a question mark.
- An empty text is an error, and so is a player who isn't there.

For a text in the middle of the screen, see [Acting on players](Server-Acting-on-Players#show-a-text).

## Hear what players write

`Event::Chat` comes with a `ChatMessage`: `player` is who wrote it, `text` what it says. It comes only for lines to everybody. These never arrive:

- What the server and its scripts write.
- What one player writes to another.
- Text that starts with `!`: the player's game takes it as a command for the server.
- [Commands](Server-Commands-and-Polls) and everything else that starts with `/`, while any script has commands or once one has held a poll.
- What a muted player writes.

```rust
use krp_script_hook_sdk::server::{Context, Event};

/// Answers a question that comes up often.
fn answer(context: &mut Context, event: &Event) {
    if let Event::Chat(message) = event
        && message.text.to_lowercase().contains("which track")
        && let Some(track) = context.track()
        && let Err(error) = context.send_chat(&format!("This is {}.", track.name))
    {
        context.log().warning(error.to_string());
    }
}
```

A script can't change or stop a single line. It can only [mute](#mute-a-player) a player.

## Mute a player

`context.mute(id)` keeps a player quiet: nobody gets what the player writes, neither to all nor to one player. The player is told so when trying. [Commands](Server-Commands-and-Polls) of a muted player still work, and so do votes in polls of scripts.

- It goes by the licence, so it holds when the player leaves and comes back. For a player with an empty GUID it ends when the player leaves.
- It ends with `context.unmute(id)`, or when this script or the server stops. A script can only end it while the player is there.
- If several scripts have muted a player, each has to end it. `unmute` does nothing if this script hasn't muted the player, and fails if the player isn't there.
- `context.is_muted(id)` tells whether any script has.

## Kick or ban a player

| Function | What it does |
| --- | --- |
| `kick(id)` | Removes a player, who may come back |
| `ban(id)` | Removes a player, who can't come back until the server has ended. A restart of the event doesn't end the ban, and nothing else lifts it |

Both give an error if the player isn't there. `ban` goes by the licence too, so another connection doesn't help. Only for a player with an empty GUID it goes by the network address and port alone, so that player can come back from another one. A ban that lasts longer needs a list of your own, see the next section.

## Refuse somebody who wants to join

`Script::refuses` runs when somebody wants to join, before the player loads anything. Return a `Refusal` to keep the player out, or `None` to let the player in.

This script keeps its bans in a file, one GUID per line:

```rust
use std::fs::{self, OpenOptions};
use std::io::Write;

use krp_script_hook_sdk::server::{Applicant, Context, Player, Refusal, Script};
use krp_script_hook_sdk::{Result, server_script};

struct Bans {
    guids: Vec<String>,
}

impl Bans {
    /// Bans somebody for good. Call it from a command, for example.
    #[allow(dead_code)]
    fn ban(&mut self, context: &mut Context, player: &Player) -> Result<()> {
        context.ban(player.id)?;
        if player.guid.is_empty() {
            return Ok(());
        }
        self.guids.push(player.guid.to_string());
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(context.folder().join("banned.txt"))?;
        writeln!(file, "{}", player.guid)?;
        Ok(())
    }
}

impl Script for Bans {
    fn load(context: &mut Context) -> Result<Self> {
        // The file isn't there until somebody is banned
        let text = fs::read_to_string(context.folder().join("banned.txt")).unwrap_or_default();
        Ok(Self {
            guids: text.lines().map(str::to_owned).collect(),
        })
    }

    fn refuses(&mut self, _context: &Context, applicant: &Applicant) -> Option<Refusal> {
        let is_banned = self
            .guids
            .iter()
            .any(|guid| applicant.guid == guid.as_str());
        is_banned.then_some(Refusal::BLACKLISTED)
    }
}

server_script!(Bans);
```

The fields of `Applicant`:

| Field | Meaning |
| --- | --- |
| `id` | Is the `PlayerId` later, if nobody refuses |
| `name` | The name. A player can choose any |
| `guid` | The licence, as in `Player` |
| `address` | The network address without the port, such as `192.0.2.7` or `2001:db8::7`. Empty if the server can't tell. Players of one household share one, and most get another one from time to time |
| `is_spectator` | Wants only to watch |

A `Refusal` is one of the game's own reasons. The player's game shows it, and there is no place for another text:

| Value | The player reads |
| --- | --- |
| `RACE_STARTED` | "Race Already Started" |
| `NOT_LISTED` | "Not Whitelisted" |
| `BLACKLISTED` | "Blacklisted" |
| `SLOTS_BOOKED` | "All slots booked" |

- **Be quick.** The player's game waits for the answer, so the context can only be asked here.
- The first script that refuses decides, and the others aren't asked. A script that crashes here is switched off and refuses nobody any more.
- Who isn't refused can still fail at the game's own checks. The player is only there with `Event::PlayerJoined`.
- After a restart of the event all players join again and are asked about again.
- A spectator who becomes a driver later isn't asked about again.
- Who was banned with `context.ban` reads "Blacklisted". Scripts aren't asked about that player.

## Find out who is away

`context.is_away(id)` tells whether the game counts a player as away: no input for 300 seconds. A race doesn't wait for such a driver.

## Admins

An admin is a player with the game's full rights on the server. Somebody becomes one by joining with the `admin_password` of `server.ini`, by the operator's `!admin` in the server's window, or by a script.

> **Warning: an admin can crash the games of all players.** An admin can start the event again at any time, from the own game. The game does that at once. The checks of `restart_event` don't apply, and no script can prevent it. Whoever is on the track or watches live loses the game then, and a wrong track can end the server. An admin can also kick and ban everybody, other admins and script authors included.
>
> So give the right only to people you would hand the server itself. For all else, let a [command](Server-Commands-and-Polls#let-only-some-players-use-a-command) of a script do just the one thing.

| Function | What it does |
| --- | --- |
| `is_admin(id)` | Whether a player is an admin |
| `set_admin(id, is_admin)` | Makes a player an admin, or takes the right away, also from somebody who came with the password. Does nothing if it is so already |

- Nobody tells the player about it.
- The right holds until the player leaves, also when the event starts again or the script stops.
- Who knows the password is an admin again after coming back. To keep somebody out, use `ban`.

## Hear what admins order

`Event::AdminOrder { player, order }` tells what an admin orders from the game. It comes after the fact, so a script can only write it down or react to it. It also comes from an admin who still loads, and then before `Event::PlayerJoined`.

| `Order` | What the admin does |
| --- | --- |
| `Kick(Player)` | Removes this player, who may come back |
| `Ban(Player)` | Removes and bans this player |
| `StartSession(SessionKind)` | Starts a session |
| `ChangeGrid` | Changes the starting grid of a race |
| `Disqualify { number }` | Disqualifies a driver |
| `ResetTrackSurface` | Puts the ground back to what the track came with, soft ground too |
| `RestartEvent` | Starts the event again, with the settings that the admin has chosen. `Event::EventStarted` follows, and whoever was on the track or watching has lost the game |

The [game's own polls](Server-Commands-and-Polls#watch-the-games-own-polls) use the same type. It can get new variants, so a `match` needs a `_` arm.

```rust
use krp_script_hook_sdk::server::{Context, Event, Order};

/// Keeps a record of who was removed by whom.
fn log_order(context: &Context, event: &Event) {
    if let Event::AdminOrder { player, order } = event {
        let text = match order {
            Order::Kick(other) => format!("{} kicks {}", player.name, other.name),
            Order::Ban(other) => format!("{} bans {}", player.name, other.name),
            Order::Disqualify { number } => format!("{} disqualifies #{number}", player.name),
            other => format!("{} orders {other:?}", player.name),
        };
        context.log().info(text);
    }
}
```

## Read about the server, and end it

`context.server()` gives a `ServerInfo`:

| Field | Meaning |
| --- | --- |
| `name` | The name, as in the list of servers |
| `players` | How many are connected, spectators too. Unlike `context.players()` this counts those who are still loading |
| `places` | How many can be connected, `maxclient` in `server.ini` |
| `has_password` | Players need a password |
| `is_private` | The server was started with `--private`, so it isn't in the public list |

`context.close_server()` ends the server, as its button "Quit" does. A moment later all players are disconnected, and every script gets `unload`. Nothing starts the server again by itself.

```rust
use krp_script_hook_sdk::Result;
use krp_script_hook_sdk::server::Context;

/// Ends the server if nobody is connected, not even somebody who loads.
fn close_if_empty(context: &mut Context) -> Result<()> {
    if context.server().is_some_and(|server| server.players == 0) {
        context.log().info("nobody is here, closing");
        context.close_server()?;
    }
    Ok(())
}
```

## See also

- [Commands and polls](Server-Commands-and-Polls), [Events and karts](Server-Events-and-Karts), [Acting on players](Server-Acting-on-Players)
- Examples: [`server_marshal`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_marshal.rs) mutes and bans by command and keeps the bans, [`server_greeter`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_greeter.rs) greets players
- [`server::Context`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/struct.Context.html) on docs.rs
