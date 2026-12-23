# krp-script-hook

<div>
  <a href="https://github.com/fynnhaupt/krp-script-hook/actions/workflows/audit.yaml">
    <img src="https://github.com/fynnhaupt/krp-script-hook/actions/workflows/audit.yaml/badge.svg" alt="Audit">
  </a>
</div>

## What is this?

A script hook for [Kart Racing Pro](https://www.kartracing-pro.com): it loads into the game and runs scripts that other people write against its SDK, in the spirit of Script Hook V for GTA V.

## Install

1. Download `krp_script_hook.dlo` from the [releases](https://github.com/fynnhaupt/krp-script-hook/releases) and put it into the `plugins` folder of Kart Racing Pro.
2. Put each script into a folder of its own: `scripts\<name>\<name>.dll` in the game's folder. Only use scripts you trust: a script can do anything a program can.
3. Start the game. All scripts start with it.

On a server, the server decides about your scripts. They are off from the moment you join until the server has allowed them:

- With `krp-server.exe` they run, unless the server forbids them.
- On every other server they stay off, also in a session that a player hosts from inside the game.

If they stay off, the hook says why on the screen and in the log. After you leave, they start anew. Alone, as in a test session, and in the menus they always run. This is no protection against cheating: a changed hook can ignore the server.

While you are on a server with `krp-server.exe`, its scripts can show texts on your screen, play tones, change values of your kart such as power and grip, and hide parts of the game's HUD. Nothing else: no files, no code, no steering, and nothing of your profile changes. The hook's log says what the server does, and all of it ends when you leave.

What the hook and the scripts report is in `Documents\PiBoSo\Kart Racing Pro\krp-script-hook\log.txt`. The hook works with version `release14` of the game. With another one it loads nothing and says so on the screen, if the game still accepts the plugin.

## Run scripts on a dedicated server

`krp-server.exe` starts the game's own dedicated server and loads server scripts into it. Players need nothing for it, and those who have the hook can use their own scripts there unless you forbid it. Steam must run on the PC, with an account that owns the game.

1. Download `krp-server.zip` from the [releases](https://github.com/fynnhaupt/krp-script-hook/releases) and unpack it anywhere, but not into the game's folder. Keep the two files together.
2. Make a folder for the server and put its `server.ini` there. Its full path may have at most 99 characters. The paths inside the file should be full ones.
3. Put each server script into a folder of its own in there: `scripts\<name>\<name>.dll`.
4. Start the server:

```text
krp-server.exe <server folder> [--port <port>] [--private] [--no-player-scripts] [--game <folder>]
```

| Option                | What it does                                                         |
| --------------------- | -------------------------------------------------------------------- |
| `--port <port>`       | The UDP port, 54410 by default                                       |
| `--private`           | Keeps the server out of the public list; players join by its address |
| `--no-player-scripts` | Forbids the scripts that players run in their own game               |
| `--game <folder>`     | The folder of `kart.exe`, if it isn't the one that Steam knows       |

- The launcher waits until the server ends. Ctrl+C ends the server, and so do its `Quit` button and the remote admin. If the launcher is killed, the server goes on. The exit code is `0` after a normal end and `1` if the server didn't start, crashed, or had to be stopped by force.
- What the server hook and the scripts report is in `krp-server.log` in the server's folder.
- Several servers can run at once, each with a folder, a port, and ports for the live feed and the remote admin of its own.
- With another version of the game than `release14` the server runs without scripts, and the launcher and the log say so. Scripts of players are off there too. With `--private` it doesn't start then, because only the server hook keeps it out of the list.
- A virus scanner may object to the launcher, because it loads a DLL into another program.

## Write a script

The [wiki](https://github.com/fynnhaupt/krp-script-hook/wiki) explains the whole SDK, from the first script to races on a server.

```rust
use krp_script_hook_sdk::{Color, Context, Result, Script, script};

struct Hello;

impl Script for Hello {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self)
    }

    fn frame(&mut self, context: &mut Context) {
        context.draw().text((40.0, 40.0), 60.0, Color::WHITE, "Hello!");
    }
}

script!(Hello);
```

Make a library crate with `crate-type = ["cdylib"]` that depends on `krp-script-hook-sdk`, and add this as `.cargo/config.toml`, or the script loads only on PCs that have the Visual C++ runtime:

```toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
```

If a script crashes, the hook switches it off and the game goes on. The [examples](crates/sdk/examples) show what scripts can do. [`free_camera`](crates/sdk/examples/free_camera.rs), for example, flies around the track, hides the game's dash and names meanwhile, and saves screenshots. [`boosts`](crates/sdk/examples/boosts.rs) lays boost strips and soft areas on the track that push and brake the kart, and [`tuning`](crates/sdk/examples/tuning.rs) changes its power, grip and gravity and lets it drive through walls and other karts. [`inspector`](crates/sdk/examples/inspector.rs) logs what a script can know, such as what the karts touch, which parts come off, and the state of the tyres. [`dashboard`](crates/sdk/examples/dashboard.rs) shows speed, gear, lap time, flags and start lights while driving. [`mascot`](crates/sdk/examples/mascot.rs) puts a cone on the driver's helmet, a blinking lamp on the kart and a marshal beside the track. [`rough_ground`](crates/sdk/examples/rough_ground.rs) lets a wheel with force feedback shake on kerbs, grass and sand, and a button of the wheel switches it. [`party`](crates/sdk/examples/party.rs) lets it rain confetti, puts a coloured trail behind the kart and turns the tyre smoke pink. [`garage`](crates/sdk/examples/garage.rs) loads and saves setups in the pit and changes the tyre set. [`mirror`](crates/sdk/examples/mirror.rs) shows a rear mirror and the race from behind other karts. [`rivals`](crates/sdk/examples/rivals.rs) starts a race against three karts that the script drives, with laps, standings and penalties.

A script for a dedicated server uses the SDK's module `server` and the macro `server_script!` instead. It hears who joins, leaves, chats, drives out and comes back to the pit, and follows sessions, laps, penalties, standings, setups and karts, down to the throttle and the ground under each wheel. It knows the track with its centre line, checkpoints, pit stalls and grid. It can write to players, take commands from them, let them vote, mute, kick or ban them, make them admins and hear what admins order, refuse them before they join, give a driver a time penalty, drop one to the last place or disqualify him, start a session, set the starting grid of a race, change the weather and the wetness of the track while drivers are on it, restart the event on another track, in other weather or with other sessions and rules, and end the server. The results of a session stay readable while the event goes on.

A server script can register commands that players write into the chat, such as `/penalty 7 5`:

```rust
context.register_command(
    &Command::new("penalty", "Gives a driver a time penalty")
        .with(Argument::number("driver"))
        .with(Argument::number("seconds")),
)?;
```

Nobody else sees such a line. The server tells the player when he has written it wrong, and `/help` lists the commands of all scripts.

It can also ask all players something. They vote with `/vote 1` in the chat, and the script gets the result:

```rust
context.start_poll(&Poll::new("Rain in the final?", 30).with("Yes").with("No"))?;
```

**An admin can crash the games of all players**, because he can start the event again while others drive, and no script can prevent that. So give the right only to people you would hand the server itself; for all else, a command of a script is enough.

A server script and a script of the same name in the players' games can send each other messages, for example to show a text of the server on the players' screens. Both have to lie in a folder with that name, one in the server's `scripts` folder and one in the game's:

```rust
// In the server script
context.send_message_to(player.id, "show", b"Welcome!")?;

// In the players' script
fn message(&mut self, context: &mut Context, name: &str, data: &[u8]) { /* ... */ }
```

A message has a name of up to 64 bytes and up to 256 KiB of data. Large ones are sent bit by bit, 16 KiB per second. Messages arrive once each and in order while the player stays connected, and what can't be sent gives an error. What a player's game sends can be forged, so a server script has to check it. That goes for the state of a kart too.

A weather that a server script changes shows at once for players who have the hook, also with `--no-player-scripts`. The others drive on the wet track at once too, but see the new sky from the next session on.

A server script can also act on the game of a player who has the hook, without any script there and also with `--no-player-scripts`:

```rust
// For everybody, also who joins later. `Some(player.id)` instead of `None` is for one player
context.show_text(None, "title", &ScreenText::new("Handicap race"))?;
context.play_tone(None, &Tone::new(660.0, 0.2))?;
context.hold_kart_value(None, KartValue::POWER, 0.8)?;
context.hide_hud(None, HudPart::NAMES)?;
```

All of it ends when the script releases it or stops and when the player leaves, and the player's own settings are back then. A value that a player's own script holds stays with that one. Players without the hook can't be reached; `can_act_on` tells who can.

For what holds until it changes, such as a score, a server script shares a value. Who joins later gets it too:

```rust
// In the server script
context.set_state("score", b"3:1")?;

// In the players' script
fn event(&mut self, context: &mut Context, event: &Event) {
    if let Event::StateChanged { key } = event {
        let value = context.state(key);
        /* ... */
    }
}
```

Examples:

- [`server_hello`](crates/sdk/examples/server_hello.rs): the smallest one
- [`server_greeter`](crates/sdk/examples/server_greeter.rs): greets players and answers the command `/best` with their best lap
- [`server_track_rotation`](crates/sdk/examples/server_track_rotation.rs): goes on to the next track after each final, once nobody drives or watches
- [`server_sprint_cup`](crates/sdk/examples/server_sprint_cup.rs): gives the event a short qualifying and a short race whose first four start in reverse order, and keeps the points of an evening
- [`server_votes`](crates/sdk/examples/server_votes.rs): lets the players vote on starting the session once more, and stops the game's own polls to remove somebody
- [`server_marshal`](crates/sdk/examples/server_marshal.rs): lets marshals give penalties, mute and ban with commands in the chat, and keeps a list of the banned
- [`server_track_limits`](crates/sdk/examples/server_track_limits.rs): warns drivers who leave the track with all four wheels
- [`server_showers`](crates/sdk/examples/server_showers.rs): lets a shower pass over the track every quarter of an hour
- [`server_ghost_start`](crates/sdk/examples/server_ghost_start.rs): lets everybody drive through the others for the first seconds of a race
- [`server_announcer`](crates/sdk/examples/server_announcer.rs) and [`announcer`](crates/sdk/examples/announcer.rs): show the server's texts and the best lap on the players' screens and tell the server who has seen them

### Scripts that work together

Scripts in the same game, and server scripts on the same server, can send each other script messages by name. Both hear when the other one starts, and a script message arrives with the next frame:

```rust
// In one script
context.send_script_message_to("horn", "sound", b"")?;

// In the script `horn`
fn script_message(&mut self, context: &mut Context, script: &str, name: &str, data: &[u8]) { /* ... */ }
```

[`menu`](crates/sdk/examples/menu.rs) sounds the horn of [`horn`](crates/sdk/examples/horn.rs) that way. Its panel also shows tabs, a list to choose from and a colour.

## Crates

The repository is a Cargo workspace; every crate lives in `crates/`:

| Crate                                     | What it is                                                                          |
| ----------------------------------------- | ----------------------------------------------------------------------------------- |
| [`krp-script-hook`](crates/hook)          | The DLL that Kart Racing Pro loads: it hooks into the game and loads the scripts    |
| [`krp-script-hook-server`](crates/server) | The launcher for dedicated servers, and the DLL that it loads into them             |
| [`krp-script-hook-host`](crates/host)     | What both hooks share: loading and calling scripts, and the way into the game       |
| [`krp-script-hook-sdk`](crates/sdk)       | The library that scripts build against: a safe Rust API over the hook's C interface |

## Development

Requires [Rust](https://www.rust-lang.org/tools/install) (stable) with `rustfmt` and `clippy`. Kart Racing Pro runs on Windows, so build and test the hook on Windows.

Run these from the root to cover every crate:

| Command                                                      | What it does                        |
| ------------------------------------------------------------ | ----------------------------------- |
| `cargo build --workspace`                                    | Build every crate                   |
| `cargo test --workspace`                                     | Run the tests                       |
| `cargo fmt --all --check`                                    | Check formatting with rustfmt       |
| `cargo fmt --all`                                            | Fix formatting with rustfmt         |
| `cargo clippy --workspace --all-targets -- -D warnings`      | Lint with Clippy, no warnings       |
| `cargo audit`                                                | Check dependencies against RustSec  |

To run a command for one crate, use `-p <crate>` instead of `--workspace`. `cargo audit` needs `cargo install cargo-audit` first.

## Workflow

Work is planned as GitHub issues: a spec per outcome, split into tasks. The skills in [`.agents/skills`](.agents/skills) take it from there (`/scope`, `/to-spec`, `/to-tasks`, `/to-pr`), and the Agent workflow builds ready tasks on its own. See [docs/conventions/git.md](docs/conventions/git.md) for branches, PRs and labels.

## License

[MIT](LICENSE)
