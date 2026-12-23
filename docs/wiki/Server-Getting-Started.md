A server script runs inside a dedicated server of Kart Racing Pro. It can follow a race, talk to the players, judge drivers, change the weather and move the event to another track. This page takes you from an empty folder to a server that runs your script.

A server script is a kind of its own: it uses the SDK's module `server` and the macro `server_script!`. The hook in a player's game doesn't load server scripts, and a server doesn't load scripts for players.

## Set up the server

You need a Windows PC on which Steam runs, with an account that owns the game.

1. Download `krp-server.zip` from the [releases](https://github.com/fynnhaupt/krp-script-hook/releases) and unpack it anywhere, but not into the game's folder. It has two files, the launcher `krp-server.exe` and the server hook `krp_server_hook.dll`. Keep them together, and always from the same release.
2. Make a folder for the server. This is the server folder.
3. Put a file `server.ini` into it.
4. Put each server script into a folder of its own in there: `scripts\<name>\<name>.dll`.

```text
C:\servers\club\
    server.ini
    krp-server.log          written by the server hook
    scripts\
        greeter\
            greeter.dll
```

The path of `server.ini` may have at most 99 characters, and only plain ones, such as no umlauts. Paths inside the file should be full ones.

### server.ini

This is the game's own settings file. A small one:

```text
[connection]
name=Club evening
maxclient=20

[event]
name=Club evening
track=essay

[race]
practice_length=10
qualify_length=5
warmup_length=0
race_use_laps=1
prefinal_length=0
race_length=8
```

- A key that is missing gets the game's default. Without a name, the server is called "dedicatedSession".
- If the game doesn't know the track, it starts with the first one of its list and says nothing. Look at [`context.track()`](Server-Sessions-and-Races#ask-for-the-track-and-the-tracks-of-the-server) or join once to check it.

These keys matter for scripts:

| Section | Key | What it means for scripts |
| --- | --- | --- |
| `[connection]` | `maxclient` | How many can be connected, 20 if not set |
| `[connection]` | `admin_password` | Who joins with it is an [admin](Server-Players-and-Chat#admins) |
| `[connection]` | `polls_disable` | `1` switches the game's own polls off. [Polls of scripts](Server-Commands-and-Polls#ask-all-players-a-question) still work |
| `[chat]` | `disable` | `1` switches the chat off, so there are no commands of scripts either |
| `[race]` | `testing_day` | A testing day has one session, no races and no lengths |
| `[race]` | `quick_race` | The event has only a qualifying and a final |
| `[race]` | `practice_length`, `qualify_length`, `warmup_length` | Minutes, `0` to leave the session out |
| `[race]` | `race_length` | Laps with `race_use_laps=1`. Without it, a percentage of the usual distance |
| `[race]` | `prefinal_length` | Laps of the prefinal, `0` to leave it out. If not set, or without `race_use_laps=1`, it gets two thirds of the race's laps, rounded up |
| `[race]` | `pause_session` | Later sessions than this one can't be started |
| `[race]` | `series_maxdrivers` | With more drivers than this, timed sessions get a second group. 36 if not set |
| `[race]` | `raceover_length` | How many minutes a race stays `OVER`, 3 if not set |
| `[settings]` | `force_cockpit`, `no_aids`, `limited_tyre_sets`, `no_tucking` | The [rules](Server-Sessions-and-Races#read-the-programme-and-the-rules) of the event |
| `[dynamicsurface]` | `disable` | `1`: the track gets neither rubber nor marbles |

## Write the script

You need Rust, as for a script in the game: see [Getting started](Getting-Started). Make a library crate, here `greeter`, with this `Cargo.toml`:

```toml
[package]
name = "greeter"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]
```

Then add the SDK:

```powershell
cargo add krp-script-hook-sdk
```

Add `.cargo/config.toml`, so that the DLL also loads on PCs without the Visual C++ runtime:

```toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
```

And this is `src/lib.rs`:

```rust
use krp_script_hook_sdk::server::{Context, Event, Script};
use krp_script_hook_sdk::{Result, server_script};

struct Greeter;

impl Script for Greeter {
    fn load(context: &mut Context) -> Result<Self> {
        context.log().info("Hello from the server!");
        Ok(Self)
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        if let Event::PlayerJoined(player) = event
            && let Err(error) = context.send_chat_to(player.id, "Welcome!")
        {
            context.log().warning(error.to_string());
        }
    }
}

server_script!(Greeter);
```

`server_script!` makes the type the script of the crate. Use it once per crate.

Build it and copy the DLL into the server folder. The folder and the DLL need the same name, which is the script's name:

```powershell
cargo build --release
New-Item -ItemType Directory -Force C:\servers\club\scripts\greeter
Copy-Item target\release\greeter.dll C:\servers\club\scripts\greeter\
```

All scripts start with the server, in the order of their names. So stop the server before you copy a new build, and start it again.

## Start the server

```text
krp-server.exe <server folder> [--port <port>] [--private] [--no-player-scripts] [--game <folder>]
```

| Option | What it does |
| --- | --- |
| `--port <port>` | The UDP port, 54410 by default. Each server on a PC needs its own |
| `--private` | Keeps the server out of the public list. Players join by its address |
| `--no-player-scripts` | Forbids the scripts that players run in their own game |
| `--game <folder>` | The folder of `kart.exe`, if it isn't the one that Steam knows |
| `--help`, `-h`, `/?` | Prints the options and ends |

Options can stand before or after the folder. Put a path with spaces in quotes.

```powershell
.\krp-server.exe "C:\servers\club" --port 44500 --private
```

The launcher prints the port, the scripts that run and the place of the log. Then it waits until the server ends.

- **Without `--private` the server is in the public list** from the start.
- Several servers can run at once. Each needs its own server folder, its own port, and its own ports for the live feed and the remote admin if it uses them.
- A virus scanner may object to the launcher, because it loads a DLL into another program.
- If the game isn't version `release14`, the server runs without scripts, and scripts of players are off there too. The launcher and the log say so. With `--private` it doesn't start at all then, because only the server hook keeps it out of the list.

## Stop the server

The server ends with Ctrl+C in the launcher, with the `Quit` button in the server's window, through the remote admin, or when a script calls [`close_server`](Server-Players-and-Chat#read-about-the-server-and-end-it). After Ctrl+C the server has 10 seconds. If it doesn't answer, the launcher stops it by force.

If the launcher itself is killed, the server goes on.

| Exit code | Meaning |
| --- | --- |
| `0` | The server has ended normally, or only the options were asked for |
| `1` | A wrong option or folder, the server didn't start, it crashed, or it had to be stopped by force. The launcher prints the reason |

## Read the log

The server hook and all scripts write into `krp-server.log` in the server folder. Each start of the server begins it anew. A line has the seconds since the start, who wrote it, and the text:

```text
    1.412 [greeter] Hello from the server!
    1.413 [hook] started greeter
```

`context.log()` gives a [`Log`](How-Scripts-Work) with `info`, `warning` and `error`. Warnings and errors have `WARNING` or `ERROR` in front of the text. The log can be copied and used in other threads.

When something doesn't work, look into the launcher's window and this log first. [Troubleshooting](Troubleshooting#the-server-doesnt-start) explains what the launcher says, and [A script doesn't start](Troubleshooting#a-script-doesnt-start) what the log says about scripts.

## The callbacks

A server script implements [`server::Script`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/trait.Script.html). Only `load` is required.

| Function | When it runs |
| --- | --- |
| `load(context) -> Result<Self>` | Once, when the server is ready. With an error the script isn't started, and the error is in the log |
| `frame(context)` | Once per turn of the server's main loop, also while nobody is on the server |
| `event(context, event)` | [Something happened](Server-Events-and-Karts) on the server. Before the next `frame` |
| `refuses(context, applicant) -> Option<Refusal>` | Somebody wants to join. See [Refuse somebody](Server-Players-and-Chat#refuse-somebody-who-wants-to-join) |
| `command(context, call) -> Result<()>` | A player wrote a [command](Server-Commands-and-Polls#add-a-command) of this script. Before the next `frame`, in order with the events |
| `message(context, player, name, data)` | The script of the same name in a player's game sent a [message](Messages-and-Shared-State). Before the next `frame`, in order with the events |
| `script_message(context, script, name, data)` | Another script on this server sent a [script message](Messages-and-Shared-State). Before the next `frame`, after the events |
| `unload(context)` | The server closes. Isn't called after a crash |

**The server stands still for everybody while a callback runs.** Do slow work, such as a request to a website, in a thread of your own. All callbacks run on the server's main thread, and only there can the server be called. What [How scripts work](How-Scripts-Work) says about threads and crashes holds here too.

What a script does in `event` is told one frame later. For example, after a `restart_event` in there, one `frame` comes with the new event before `Event::EventStarted` does.

## The context

Every callback gets a [`server::Context`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/struct.Context.html). It answers questions about the server as it is right now, and acts on it.

| Function | What it gives |
| --- | --- |
| `log()` | The log |
| `name()` | The script's name, which is that of its folder |
| `folder()` | The script's folder, for files of its own |
| `elapsed()` | The seconds since the last frame. `0` outside `frame` |

Frames come 60 to 180 times per second, depending on the PC. So measure time with `elapsed`, and don't count the calls. This script writes a line into the chat every ten minutes. The text comes from a file in the script's folder:

```rust
use std::fs;

use krp_script_hook_sdk::server::{Context, Script};
use krp_script_hook_sdk::{Result, server_script};

const PAUSE: f32 = 600.0;

struct Notice {
    text: String,
    /// In seconds
    waited: f32,
}

impl Script for Notice {
    fn load(context: &mut Context) -> Result<Self> {
        let text = fs::read_to_string(context.folder().join("notice.txt"))?;
        Ok(Self {
            text: text.trim().to_owned(),
            waited: 0.0,
        })
    }

    fn frame(&mut self, context: &mut Context) {
        self.waited += context.elapsed();
        if self.waited >= PAUSE {
            self.waited = 0.0;
            if let Err(error) = context.send_chat(&self.text) {
                context.log().warning(error.to_string());
            }
        }
    }
}

server_script!(Notice);
```

What isn't there is empty or `None`, not an error. What can't be done gives an [`Error`](How-Scripts-Work): `Error::Taken` names the other script that has the thing, and `Error::Failed` has the reason as text.

When a script crashes or the server ends, its commands, mutes, poll, weather and everything it holds in the players' games go by themselves. Penalties, bans and admin rights stay.

## Test alone

Start the server with `--private`, and leave `password` out of `server.ini`. Then start the game on the same PC and let it join directly:

```powershell
$env:SteamAppId = "415600"
Set-Location "C:\Program Files (x86)\Steam\steamapps\common\Kart Racing Pro"
.\kart.exe -directconnect 127.0.0.1:54410 -clientport 44411
```

- Change the path if your game is somewhere else.
- The first port is that of the server. `-clientport` is the port of the game itself: it has to be another one, because both use 54410 by default. Take one below 49152: Windows gives the higher ones to other programs too.
- `-directconnect` takes an IP address, not a name, and can't give a password.
- `SteamAppId` lets the game start directly, without a detour through Steam.
- Only one driver per licence can be on a server, so you can't join twice with the same Steam account.

## What players need

Players need nothing to join. This depends on the hook, `krp_script_hook.dlo`, in the player's game:

| What the server script does | Without the hook | With the hook |
| --- | --- | --- |
| Chat, commands, polls, kicks, bans | Works | Works |
| Sessions, penalties, grid, restarts | Works | Works |
| [Weather](Server-Weather-and-Track#change-the-weather) | The wet track at once, the sky from the next session on | All of it within about two seconds |
| [Texts, tones, kart values, HUD](Server-Acting-on-Players) | Not possible | Works, also with `--no-player-scripts` |
| [Messages and shared state](Messages-and-Shared-State) | Not possible | Needs the script of the same name in the player's game, and doesn't work with `--no-player-scripts` |

`--no-player-scripts` is no protection against cheating: a changed hook can ignore the server.

## See also

- [Events and karts](Server-Events-and-Karts), [Players and chat](Server-Players-and-Chat), [Commands and polls](Server-Commands-and-Polls)
- [Sessions and races](Server-Sessions-and-Races), [Weather and track](Server-Weather-and-Track), [Acting on players](Server-Acting-on-Players)
- [Messages and shared state](Messages-and-Shared-State)
- Examples: [`server_hello`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_hello.rs) is the smallest one, [`server_greeter`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_greeter.rs) greets players and has a command
- [`server` on docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/index.html)
