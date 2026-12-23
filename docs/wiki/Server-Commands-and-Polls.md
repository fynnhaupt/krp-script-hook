A server script can add commands that players write into the chat, such as `/penalty 7 5`, and ask all players a question that they vote on. Players need nothing for either.

## Add a command

Register the command with `context.register_command`, mostly in `load`. `Script::command` then runs when a player writes it. The help text goes to players who write `/help` and the name.

```rust
use krp_script_hook_sdk::server::{Argument, Command, CommandCall, Context, Script};
use krp_script_hook_sdk::{Result, server_script};

struct Gap;

impl Script for Gap {
    fn load(context: &mut Context) -> Result<Self> {
        let gap = Command::new("gap", "Tells how far a driver is behind the leader")
            .with(Argument::number("driver").optional());
        context.register_command(&gap)?;
        Ok(Self)
    }

    fn command(&mut self, context: &mut Context, call: &CommandCall) -> Result<()> {
        // Without a number, the own gap
        let number = call.number("driver").unwrap_or(call.player.number);
        let standings = context.standings();
        let standing = standings.iter().find(|standing| standing.number == number);
        let answer = match standing {
            Some(standing) => format!(
                "#{number}: place {}, {:.3} s behind",
                standing.position,
                f64::from(standing.gap) / 1000.0
            ),
            None => format!("#{number} isn't in the standings."),
        };
        context.send_chat_to(call.player.id, &answer)
    }
}

server_script!(Gap);
```

- Nobody else sees a command, no script gets it as `Event::Chat`, and it isn't in the server's chat log.
- An error from `Script::command` goes to the player as a line in the chat, and only to that player. It is cut to 99 bytes. After a success the player reads nothing but what the script writes itself.
- Everybody can write every command and sees it in the list. [Check who it is](#let-only-some-players-use-a-command) if not everybody may use it.
- All commands of a script go when it stops.

### Choose the arguments

A `Command` begins with `Command::new(name, help)`, and `with` adds one argument after the other.

| Argument | What the player writes |
| --- | --- |
| `Argument::word(name)` | One word |
| `Argument::number(name)` | A whole number, such as a race number |
| `Argument::text(name)` | Everything up to the end of the line. Only the last argument can be one |
| `.optional()` | The same, but it can be left out. All arguments behind it have to be optional too |

The server checks the arguments before it calls the script. If one is missing, too many or not a number, the script isn't called, and the player reads how it is written, such as `Write /penalty <driver> <seconds>`. Optional ones stand in `[ ]`.

The script gets a `CommandCall`:

| | |
| --- | --- |
| `player` | Who has written it, as a [`Player`](Server-Players-and-Chat#list-the-players) |
| `name` | The name of the command, in lower case and without the `/`. Useful if the script has several |
| `text(argument)` | What was written for the argument with this name. An error if it was left out or doesn't exist |
| `number(argument)` | The same as a number. Also an error if it isn't one |

The text comes from a player, and a changed game can send any text. The server keeps to what fits in a line of the chat and takes out control characters. Check the rest yourself, such as whether a race number exists.

### Rules for commands

- The names of commands and arguments have 1 to 20 characters: letters from `a` to `z` in either case, digits, `-` and `_`. The names of the arguments are all different. Upper and lower case don't count in the name of a command.
- A command has at most 8 arguments.
- The line that tells how to write the command, and the help text, must each fit into a [line of the chat](Server-Players-and-Chat#write-to-the-players).
- The first script that registers a name keeps it. For others `register_command` fails with `Error::Taken`. Scripts start in the order of their names.
- If a script registers its own name again, the new command takes the place of the old one.
- `help` and `vote` belong to krp-server itself.

### What players see

- `/help` lists the commands of all scripts, and `/help penalty` tells how one is used.
- As long as any script has a command, all other text that starts with `/` is answered with "There is no command" and not shown to the others. So a command with a typing error stays secret too. The same holds once a script has held a poll.
- Each player can write five commands at once, and then one per second. What is more is dropped, and the player is told so.
- If `[chat]` in `server.ini` has `disable=1`, there are no commands: the players' games don't send them.

## Let only some players use a command

Check the GUID, not the name: a name is free to choose. This script reads the GUIDs of the marshals from a file in its folder, one per line:

```rust
use std::fs;

use krp_script_hook_sdk::server::{Argument, Command, CommandCall, Context, Script};
use krp_script_hook_sdk::{Error, Offence, Result, server_script};

struct Judge {
    marshals: Vec<String>,
}

impl Script for Judge {
    fn load(context: &mut Context) -> Result<Self> {
        let penalty = Command::new("penalty", "Gives a driver a time penalty, for marshals")
            .with(Argument::number("driver"))
            .with(Argument::number("seconds"));
        context.register_command(&penalty)?;
        let marshals = fs::read_to_string(context.folder().join("marshals.txt"))?;
        Ok(Self {
            marshals: marshals.split_whitespace().map(str::to_owned).collect(),
        })
    }

    fn command(&mut self, context: &mut Context, call: &CommandCall) -> Result<()> {
        let mut marshals = self.marshals.iter();
        if !marshals.any(|guid| call.player.guid == guid.as_str()) {
            return Err(Error::new("Only for marshals"));
        }
        let seconds = u32::try_from(call.number("seconds")?)
            .map_err(|_| Error::new("A penalty can't take time away"))?;
        context.give_penalty(call.number("driver")?, Offence::CUTTING, seconds)?;
        context.send_chat_to(call.player.id, "Done.")
    }
}

server_script!(Judge);
```

This is safer than making the marshals [admins](Server-Players-and-Chat#admins), who can crash the games of all players.

## Commands for the operator

`Event::OperatorLine` has each line that the operator types into the server's window or sends through the remote admin. The game goes on to handle it as always: it writes a plain line to everybody and `@` and a name to one player, and takes what starts with `!` as a command of its own. With `!` it ignores what it doesn't know. So let a line that is only for scripts start with that:

```rust
use krp_script_hook_sdk::server::{Context, Event};

fn hear_operator(context: &mut Context, event: &Event) {
    if let Event::OperatorLine(line) = event
        && line.trim() == "!closing"
        && let Err(error) = context.send_chat("The server closes in five minutes.")
    {
        context.log().warning(error.to_string());
    }
}
```

## Ask all players a question

`context.start_poll` asks everybody, and lets them vote until the time is up. The script gets the result with `Event::PollEnded`.

```rust
use krp_script_hook_sdk::server::{Command, CommandCall, Context, Event, Poll, Script};
use krp_script_hook_sdk::{Conditions, Result, Weather, server_script};

struct RainVote;

impl Script for RainVote {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_command(&Command::new("rain", "Lets all vote on rain"))?;
        Ok(Self)
    }

    fn command(&mut self, context: &mut Context, _call: &CommandCall) -> Result<()> {
        let poll = Poll::new("Shall it rain?", 30).with("Yes").with("No");
        context.start_poll(&poll)
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        // The answers count from 0, so this is "Yes"
        if let Event::PollEnded(result) = event
            && result.winner() == Some(0)
            && let Err(error) = context.hold_weather(&Weather::new(Conditions::RAIN))
        {
            context.log().warning(error.to_string());
        }
    }
}

server_script!(RainVote);
```

The players read the question and the answers in the chat and vote with `/vote 1`. Nobody else sees a vote. `/vote` alone tells how the poll stands. At the end everybody reads the result.

| Function | What it does |
| --- | --- |
| `Poll::new(question, seconds)` | A question without answers, open for 5 to 3,600 seconds |
| `Poll::with(answer)` | Adds an answer. A poll has 2 to 8 of them (`Poll::MOST_ANSWERS`), all different |
| `start_poll(&poll)` | Asks all players |
| `poll()` | How the poll of this script stands, as a `PollState`. `None` if it has none |
| `end_poll()` | Ends it now. The votes so far count, and `Event::PollEnded` comes as always |
| `cancel_poll()` | Ends it without a result, which the players are told. If its time ran out just before, `Event::PollEnded` still comes |

The parts of a `PollState`:

| | |
| --- | --- |
| `votes()` | The votes for each answer, in the order of the answers |
| `winner()` | The place of the answer with the most votes, from `0`. `None` if nobody has voted, or if two answers share the most votes |
| `players` | How many players are there and could vote |
| `seconds_left` | How long it still runs. `0` once it has ended |

Who can vote, and what counts:

- Everybody who is there has one vote, spectators and muted players too. Who votes again changes the vote.
- Only the votes of those who are still there at the end count. Who leaves takes the vote along, and can vote again after coming back.
- A restart of the event counts as leaving, so all votes are gone then, but the poll goes on.
- Who joins during a poll is asked too.
- It goes by connection and not by licence, so a player with two licences and two games has two votes.

`start_poll` fails with `Error::Taken` while another script has a poll: there is one at a time on the server. It also fails while this script has one itself. The question and each answer must fit into a [line of the chat](Server-Players-and-Chat#write-to-the-players), to which the server adds up to 20 bytes. A script that stops cancels its poll.

## Watch the game's own polls

The game has polls of its own, which have nothing to do with those above. A player without rights starts one by writing `!kick`, `!eject`, `!black`, `!start` or `!track reset`, and the others vote. If enough are for it, the game does it at the same moment.

| | |
| --- | --- |
| `Event::GamePollStarted { player, order }` | Who has started it, and what happens if it is approved, as an [`Order`](Server-Players-and-Chat#hear-what-admins-order). Also comes from a player who still loads, and then before `Event::PlayerJoined` |
| `Event::GamePollEnded { order, yes, no, is_approved }` | `order` is what it was about, with the players as they were at its start. `yes` and `no` are the votes. `is_approved` is always `false` if the event started again during the poll or a script stopped it. Comes exactly once after each start, unless the server ends before |
| `stop_game_poll()` | Stops the one that runs. The players read that it was rejected, and `GamePollEnded` comes with the votes so far. An error if none runs |

The game allows the next poll 60 seconds after the start of the last one, also if that was stopped.

```rust
use krp_script_hook_sdk::Result;
use krp_script_hook_sdk::server::{Context, Event, Order};

/// Players can't vote others off this server.
fn protect_players(context: &mut Context, event: &Event) -> Result<()> {
    if let Event::GamePollStarted {
        order: Order::Kick(_) | Order::Ban(_),
        ..
    } = event
    {
        context.stop_game_poll()?;
        context.send_chat("Players aren't removed by vote here.")?;
    }
    Ok(())
}
```

To have none of them at all, set `polls_disable=1` in the section `[connection]` of `server.ini`. Polls of scripts still work then.

## See also

- [Players and chat](Server-Players-and-Chat), [Sessions and races](Server-Sessions-and-Races), [Weather and track](Server-Weather-and-Track)
- Examples: [`server_votes`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_votes.rs) lets players vote on starting a session again, [`server_marshal`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_marshal.rs) has commands for marshals, [`server_greeter`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_greeter.rs) has a simple one
- [`Command`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/struct.Command.html), [`Poll`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/struct.Poll.html) and [the `server` module](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/index.html#commands) on docs.rs
