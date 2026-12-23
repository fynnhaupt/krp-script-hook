This page takes you from nothing to a script that runs in the game. It is about scripts for a player's game. For a dedicated server, read [Server scripts: getting started](Server-Getting-Started).

A script is a DLL written in Rust. It lies in a folder of its own in the game's `scripts` folder, and the hook loads it when the game starts.

## What you need

- Windows, with Kart Racing Pro in version `release14`. The hook works with no other version.
- [Rust](https://www.rust-lang.org/tools/install), the stable version, for the target `x86_64-pc-windows-msvc`. That is the default on Windows. If you have an older Rust, run `rustup update`: the SDK uses edition 2024.
- The C++ build tools of Visual Studio, which Rust needs for linking. Rust's installer offers to install them if they are missing. Without them the build ends with ``linker `link.exe` not found``.

## Install the hook

1. Download `krp_script_hook.dlo` from the [releases](https://github.com/fynnhaupt/krp-script-hook/releases).
2. Put it into the `plugins` folder in the game's folder. The game's folder is the one with `kart.exe`.
3. Start the game once. The hook now writes its log to `Documents\PiBoSo\Kart Racing Pro\krp-script-hook\log.txt`, and the first line has its version.

## Make the project

```powershell
cargo new --lib hello
cd hello
```

Write this into `Cargo.toml`:

```toml
[package]
name = "hello"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
krp-script-hook-sdk = "0.1.2"
```

`cdylib` makes Cargo build a DLL that the hook can load. The newest version of the SDK is on [crates.io](https://crates.io/crates/krp-script-hook-sdk). It must [fit the hook](How-Scripts-Work#versions), so use the newest of both.

Then make the file `.cargo/config.toml` in the project:

```toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
```

This puts the C runtime into your DLL. Without it, the script loads only on PCs that have the Visual C++ runtime. It would work on yours and fail for some players.

Don't set `panic = "abort"` in a profile. The hook can only [survive a panic](How-Scripts-Work#crashes) with the default, `panic = "unwind"`.

## Write the script

Replace all of `src/lib.rs` with this. F6 shows and hides a text over the picture.

```rust
use krp_script_hook_sdk::{Color, Context, Hotkey, Key, Result, Script, script};

struct Hello {
    is_shown: bool,
}

impl Script for Hello {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F6)?;
        context.log().info("Press F6");
        Ok(Self { is_shown: true })
    }

    fn hotkey(&mut self, _context: &mut Context, _hotkey: Hotkey) {
        self.is_shown = !self.is_shown;
    }

    fn frame(&mut self, context: &mut Context) {
        if self.is_shown {
            context.draw().text((40.0, 40.0), 60.0, Color::WHITE, "Hello!");
        }
    }
}

script!(Hello);
```

- `struct Hello` holds what the script has to remember.
- `load` starts the script and returns that struct. If it returns an error, the script doesn't run, and the error is in the log.
- `hotkey` runs when the player presses F6.
- `frame` runs once per frame. A drawing is there for one frame only, so draw it anew each time.
- `script!(Hello);` makes this type the script of the DLL. Use it once per crate.

## Build and install

Build the DLL:

```powershell
cargo build --release
```

It is now at `target\release\hello.dll`. Copy it to `scripts\hello\hello.dll` in the game's folder. Set `$game` to the folder with `kart.exe`:

```powershell
$game = "C:\path\to\Kart Racing Pro"
New-Item -ItemType Directory -Force "$game\scripts\hello"
Copy-Item target\release\hello.dll "$game\scripts\hello\hello.dll"
```

**The folder and the DLL must have the same name.** That name is the script's name.

Cargo turns dashes into underscores: a crate called `my-horn` becomes `my_horn.dll`. So either name the folder `my_horn` too, or rename the DLL when you copy it:

| Folder | DLL | Works |
| --- | --- | --- |
| `scripts\my_horn` | `my_horn.dll` | Yes |
| `scripts\my-horn` | `my-horn.dll`, renamed | Yes |
| `scripts\my-horn` | `my_horn.dll` | No |

## Start it and read the log

Start the game. The text shows in the menus already. In `Documents\PiBoSo\Kart Racing Pro\krp-script-hook\log.txt` you find lines like these:

```text
    0.000 [hook] krp-script-hook 0.1.2
    0.021 [hello] Press F6
    0.021 [hook] started hello
```

Each line has the seconds since the hook started, and who wrote it. The file begins anew with each start of the game. If your script isn't in it or has an `ERROR`, look at [Troubleshooting](Troubleshooting).

## Change it

There is no way to load a script again while the game runs. For each new build:

1. Close the game. While it runs, Windows doesn't let you replace the DLL.
2. Build, and copy the DLL again.
3. Start the game.

## Try it on a server

Alone, as in a test session, and in the menus your script always runs. On a server it runs only if the server was started with `krp-server.exe` and doesn't forbid scripts. On all other servers it is off, also in a session that a player hosts from inside the game. See [On a server](How-Scripts-Work#on-a-server).

## Read next

1. [How scripts work](How-Scripts-Work): all callbacks, errors, units and what happens when scripts share something.
2. [Examples](Examples): complete scripts to start from.
3. The page for what you want to do. [Home](Home#what-do-you-want-to-do) lists them all.

## See also

- [Events and telemetry](Events-and-Telemetry), [Drawing on the screen](Drawing-on-the-Screen) and [Input](Input): what most scripts need first
- [Troubleshooting](Troubleshooting)
- Example: [`hello`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/hello.rs)
- [API reference on docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
