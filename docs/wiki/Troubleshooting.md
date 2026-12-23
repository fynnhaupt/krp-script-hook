This page helps when a script doesn't load, stops, or doesn't do what it should. Start with the log: the hook writes there what went wrong.

## Where the logs are

| Log | Where | What is in it |
| --- | --- | --- |
| Of the hook | `Documents\PiBoSo\Kart Racing Pro\krp-script-hook\log.txt` | The hook and all scripts in a player's game |
| Of the server hook | `krp-server.log` in the server folder | The server hook and all server scripts |

Each line has the seconds since the start, who wrote it, and `WARNING` or `ERROR` if something is wrong:

```text
    0.000 [hook] krp-script-hook 0.1.2
    0.018 [hook] started hello
    0.019 [hook] ERROR my-horn is no script: scripts\my-horn\my-horn.dll is missing
   12.402 [hello] ERROR panicked at src\lib.rs:21:14: index out of bounds: the len is 4 but the index is 4
   12.402 [hook] ERROR hello is switched off after a panic
```

`[hook]` is the hook itself, on a server the server hook. All other names are scripts. Both files begin anew with each start, so copy one before you start again if you want to keep it.

## The hook doesn't run

**There is no `log.txt`, or it is an old one.** The game didn't load the hook. `krp_script_hook.dlo` must lie in the `plugins` folder in the game's folder, the one with `kart.exe`.

**The screen and the log say `krp-script-hook ... works only with release14 of Kart Racing Pro. No scripts are loaded`.** The game has another version than the hook was made for. Look for a new version of the hook in the [releases](https://github.com/fynnhaupt/krp-script-hook/releases).

**`nothing can be drawn over the picture: the game doesn't import SwapBuffers`.** Scripts run, but their drawings and panels don't show. Please [report it](https://github.com/fynnhaupt/krp-script-hook/issues).

**`... failed, this is a bug in the hook: ...`.** It is not your script. Please [report it](https://github.com/fynnhaupt/krp-script-hook/issues) with the log.

## A script doesn't start

**The log doesn't name the script at all.** The hook looks only at folders inside `scripts` in the game's folder. A DLL that lies directly in `scripts` is ignored, and so is a `scripts` folder in another place. The right place is `scripts\<name>\<name>.dll`.

For everything else there is a line in the log. `hello` stands for the script's name:

| The log says | Cause | Fix |
| --- | --- | --- |
| `hello is no script: scripts\hello\hello.dll is missing` | The folder and the DLL have different names, or the folder has no DLL. | Give both the same name. Cargo turns dashes into underscores: `my-horn` becomes `my_horn.dll`. See [Build and install](Getting-Started#build-and-install). |
| `hello can't be loaded: ...` with `(os error 126)` | Windows doesn't find a DLL that the script needs. Mostly it is the Visual C++ runtime. | Add [`.cargo/config.toml`](Getting-Started#make-the-project) and build again. Other DLLs that the script needs can lie in its folder. |
| `hello can't be loaded: ...` with `(os error 193)` | The DLL isn't a 64-bit one, or it is damaged. | Build for `x86_64-pc-windows-msvc`, and copy it again. |
| `hello can't be loaded: access violation at ...` | The DLL crashed while it was loaded. | Look for code that runs before `load`, for example in a C library. |
| `hello is not a script: it doesn't use the SDK's macro` | The DLL doesn't have `script!(...)`. | Add `script!(YourType);` once. |
| `hello is a script for a dedicated server: put it into the scripts folder of that server` | It was made with `server_script!`. | Put it into the server folder. |
| `hello is a script for players: it belongs into the scripts folder of a player's game` | The other way round, in the server's log. | Put it into the game's folder. |
| `hello was built for version 0.21 of the interface, the hook has 0.22: the script needs a new build` | The script is older than the hook. | Build it with the newest SDK: set its version in `Cargo.toml`, or run `cargo update`. As a player, look for a new version of the script. |
| `hello was built for version 0.23 of the interface, the hook has 0.22: update the hook` | The script is newer than the hook. | Install the newest hook. On a server the line says `update krp-server`. |
| `hello did not start` | `load` returned an error or panicked. The line before, from the script, has the reason; after a panic it begins with `panicked at`. | For an error see below, for a panic see [A script is switched off](#a-script-is-switched-off). |
| `hello did not start: access violation at ...` | `load` crashed. | See [A script is switched off](#a-script-is-switched-off). |

The text in front of `(os error ...)` comes from Windows, in the language of the PC.

**`already taken by the script horn`, then `hello did not start`.** `load` passed on an [error](How-Scripts-Work#errors) with `?`: another script has the hotkey or whatever else the script wanted. Choose another one, or handle the error so that the script starts without it.

**The new build changes nothing.** Scripts are loaded only when the game starts. Close it, copy the DLL and start it again. While the game runs, Windows refuses to replace the DLL, so also check that the copy worked.

## Scripts are off on a server

The hook shows one of these texts on the screen for 20 seconds, and writes it into the log:

| Text | Meaning |
| --- | --- |
| `Scripts are off on this server: it runs without the server hook of krp-script-hook.` | The server wasn't started with `krp-server.exe`. This includes sessions that players host from inside the game. It also comes when the server runs without scripts because its version of the game is another one. |
| `Scripts are off on this server: the server forbids them.` | The operator started it with `--no-player-scripts`. |

Only the operator of the server can change that. The scripts start anew when you leave.

`joining a server: scripts are off until it allows them` is normal. It comes each time you join, and `started ...` follows when the server allows scripts.

**A script has forgotten everything after joining a server.** It was stopped and started anew. Keep what has to last in a file. If a `static` has an old value, set it in `load`. See [Starting and stopping](How-Scripts-Work#starting-and-stopping).

## A script is switched off

`hello is switched off after ...` means that the script crashed. The game goes on without it. The script stays off until you start the game again.

| Reason | What to do |
| --- | --- |
| `a panic` | The line before it, from the script, has the file, the line and the message. Common ones are `unwrap()` on a `None` outside a session, and an index that is too large. |
| `access violation at ...` | The script read or wrote memory it must not. Look at your `unsafe` code and at C libraries. |
| `stack overflow at ...` | A function calls itself without end, or a very large value lies on the stack. |

**The whole game closes instead.** The hook catches only what happens in a callback. A bad memory access in a thread of your own ends the game, and so does a panic if the script was built with `panic = "abort"`. See [Crashes](How-Scripts-Work#crashes).

**The game stutters or freezes.** The game waits for each callback. Move slow work to a [thread](How-Scripts-Work#threads).

## A hotkey does nothing

- **Another script has it.** Then `register_hotkey` fails with `already taken by the script ...`.
- **The player types into a text field of the game.** Hotkeys rest meanwhile.
- **Another script has taken all input**, for example for a free camera, or while the player types into its panel. Then only that script gets its hotkeys.
- **A hotkey with more keys fits too.** With F6 and Ctrl+F6 registered, Ctrl+F6 calls only the second.

**The key also does something in the game.** The log says it with a warning such as `F9 is also used for the next song`, or `... is also used for the control ...`. Both happen. Choose another key; F1 and F6 are free by default. The warning doesn't know keys that count only on some of the game's screens, such as the number keys in the replay. More on this is in [Input](Input).

## A function does nothing or fails

- **Look at the error.** `let _ = context.hold_...` hides the reason. Log it instead: `context.log().warning(error.to_string())`.
- **Something disappears at once.** You dropped its handle. Keep it in a field. See [Things that end when you drop them](How-Scripts-Work#things-that-end-when-you-drop-them).
- **A drawing flickers or shows for one frame.** Draw it in every `frame`.
- **A drawing isn't there in the headset.** What scripts draw over the picture shows only on the monitor.
- **An answer is `None` or empty.** There is no session, or the kart isn't on the track. See [Asking and listening](How-Scripts-Work#asking-and-listening).
- **It works in a test session, but not on a server.** Some functions need the player to be alone. The page of the function says so.
- **`elapsed()` is `0`.** It has a value only in `frame`.

## Messages don't arrive

| Error or line in the log | Meaning |
| --- | --- |
| `the player is not on a server` | There is nobody to send to. |
| `the server doesn't run hello` | The server has no script of the same name, or hasn't answered yet, which takes a moment after joining. Both folders need the same name, and upper and lower case count. |
| `the scripts have sent too much to the server: try again later` | The limit is reached. See [Messages and shared state](Messages-and-Shared-State). |
| `no script horn runs` | No script of this name runs in the same game. |
| `this server has an older version of krp-server: ...` | There is no shared state, and large messages can't be sent. The operator should update `krp-server`. |
| `the player with the number ... has an older version of krp-script-hook: ...` | The same the other way round, in the server's log. The player should update the hook. |

## The server doesn't start

`krp-server.exe` writes the reason into its window:

| Text | Fix |
| --- | --- |
| `There is no server.ini in ...` | Give the server folder, the one with the file `server.ini`. |
| `The game can't read ...: the path may have at most 99 characters, and only plain ones` | Use a folder with a short path and without umlauts. |
| `Kart Racing Pro is not installed through Steam: give its folder with --game.` | Add `--game <folder>` with the folder of `kart.exe`. |
| `There is no kart.exe in ...` | The folder after `--game` is the wrong one. |
| `... krp_server_hook.dll is missing.` | Keep `krp-server.exe` and `krp_server_hook.dll` together in one folder. |
| `krp-server.exe and krp_server_hook.dll are from different releases` | Unpack both from the same `krp-server.zip`. |
| `The UDP port 54410 is not free: ...` | Another server uses it. Take another one with `--port`. |
| `Another server runs from ...` | Each server needs a server folder of its own. |
| `Windows didn't load ...; a virus scanner may have blocked it` | Allow the file in the virus scanner. It objects because the launcher loads a DLL into another program. |
| `The server ended before it was ready. ...` | Steam must run, with an account that owns the game. A track may also have a key that doesn't fit the server. |
| `krp-server ... works only with release14 of Kart Racing Pro, and this is another version` | Look for a new `krp-server`. Until then the server runs without scripts, and with `--private` it doesn't start. |

Errors of single server scripts are in `krp-server.log`, with the same texts as [above](#a-script-doesnt-start).

## Nothing helps

[Open an issue](https://github.com/fynnhaupt/krp-script-hook/issues) with the log, the versions of the hook and the SDK, and the shortest script that shows the problem.

## See also

- [Getting started](Getting-Started) and [Server scripts: getting started](Server-Getting-Started)
- [How scripts work](How-Scripts-Work)
- Example: [`inspector`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/inspector.rs) logs every event and what a script can know
- [API reference on docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
