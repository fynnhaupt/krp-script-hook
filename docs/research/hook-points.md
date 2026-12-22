# Hook points

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays) and of an export of the same database, and runtime checks where marked. What a runtime check showed is marked "tried" or "observed"; everything else is read from the code.

Places where the hook can get control or watch the game. Terms and addresses as in [plugin-interface.md](plugin-interface.md) and [game-state.md](game-state.md).

In short: a `.dlo` plugin that replaces the engine dispatcher pointer can see and change every engine call without patching code. That was enough for all of this, each tried in the running game: a virtual controller, own camera, own 3D and 2D drawing, own panels, own sounds, chat, hotkeys, weather, moving the kart, and pausing. [Candidates](#candidates) has the entry points, [Without a hook](#without-a-hook) what a script can do with plain calls and writes.

## Main loop

`WinMain` (`0x1ab6e0`):

1. `0x1a8e00`: engine init; binds the game module and sends game event 0.
2. Loop until `WM_QUIT`: `PeekMessageA` / `DispatchMessageA`, then wait (`Sleep`) for the frame time, then the frame function `0x1aac80(int elapsedMs)`.
3. `0x1aaeb0`: shutdown. It sends game event 2 (`48` on a dedicated server), then shuts the plugins down (`0x1aac60` → `Plugins_Shutdown`), then closes the engine's parts.

The frame function `0x1aac80`, outside a dedicated server, in this order:

| Step | Function | What |
| ---- | -------- | ---- |
| 1 | `0x2f90a0` | Input update, see [input.md](input.md#update-order) |
| 2 | `0x2fb2b0` | Network tick: first the server's, if the game runs one, then the client's. In a session the client raises game event 24, where the game module sets the local kart's controls, and then steps physics world 1, which holds the session's karts. Each physics step raises game event 4 (telemetry tick) per vehicle every 10 ms; see [engine-calls.md](engine-calls.md#physics-step). The frame time has no upper limit: after a blocked frame, all missed steps run in this one, see [frame-order.md](frame-order.md#long-frames) |
| 3 | `0x1e8a30` | Physics world 3, the kart of the setup screen, in fixed 2 ms steps |
| 4 | `0x1a95f0` | Begins the picture: clears colour and depth |
| 5 | `0x262100`, `0x26ba60` | Update of the user interface: raises the events of its widgets |
| 6 | `0x197cb0` → `0x11eed0` | **Game event 1**, the game module's frame. It makes engine call 868 and then runs the frame function of the open screen. If it returns non-zero, steps 7–13 are skipped |
| 7 | `0x2ebe10` | Sound update |
| 8 | `0x16ebc0` | Video decoding |
| 9 | `0x2624b0` | Draws the user interface: first event 5 of every open panel, then the widgets. **On track and in the pit, the 3D world is drawn in here**, in event 5 of the game's own panel; on track the HUD and the plugins' `Draw` follow in the same event |
| 10 | `0x1a9830`, `0x1a9f20` | Frame rate, version and other statistics |
| 11 | `0x1a7610` | Screenshot, if `0x621A48` is set |
| 12 | `0x1ab100` | Buffer swap, which calls `SwapBuffers` through `0x2bc3a0` |
| 13 | `0x1aaf60` | Applies a waiting change of the display mode |
| 14 | `0x1aac60` | Only if the game module changed: plugin shutdown, then game event 0 again. In `release14` this never happens: the check, `0x197f90`, is `xor eax, eax; ret` |

The replay differs: its frame function draws the world and calls `Draw` in step 6, before the user interface. So a script must not count on the world being there or not at a given step; engine call 66 marks the moment on every screen. The order of the engine calls within a frame, with counts from the running game: [rendering.md](rendering.md#frame-order). Which point suits which task, and what each screen does: [frame-order.md](frame-order.md).

### Lifetime and threads

- **Plugins stay loaded for the whole run.** `Plugins_Shutdown` (`0x19b190`) has one caller, `0x1aac60`, which runs only at shutdown (`0x1aaeb0`) and in the reload step 14 above, which is dead code. So `Startup` runs once, at game event 0 during engine init, and `Shutdown` once, when the game closes (derived from the code; the runtime checks so far match it).
- **One thread.** `kart.exe` imports no thread functions (`CreateThread`, `_beginthread`, `_beginthreadex`), and its physics library, ODE 0.13, is built with its single-threaded implementation (`threading_fake_sync.h`). The window messages, the frame function, the physics steps, the game events and so every plugin callback run on the main thread (derived). DLLs the game loads, such as the sound library or graphics driver, may run threads of their own; none of them calls the game module.

## Candidates

### Points where the hook gets control

From the least to the most invasive.

| Hook point | How | Gives | Tried |
| ---------- | --- | ----- | ----- |
| Plugin `.dlo` | Put the hook's DLL in `plugins` as a `.dlo` with the exports from [plugin-interface.md](plugin-interface.md) | Load into the process without injection; all plugin callbacks; drawing quads and text through `Draw`, beneath all widgets | Yes. Supported by the game; `Startup` runs inside game event 0, after the engine has bound the game module |
| Callback of an own panel | Load a panel with `0x268a80(out handle, name, callback)`; see [ui.md](ui.md#an-own-panel) | Clicks, keys and other events of the panel, and two moments per frame while it is open: event 5 draws under the widgets, event 19 of a widget over them | Yes, without any hook |
| Input plugin `.dli` | Load a second DLL with the exports in [plugin-interface.md](plugin-interface.md#input-plugins-dli) from any folder with engine call 687, then bind it with 735 | A virtual game controller: axes, sliders, 32 buttons, two POV hats. The player does not have to bind anything | Yes: the kart drove. 687 alone does not connect bindings that are already stored, and the game never starts rumble: a script has to send 743 and 744. See [input.md](input.md#stored-bindings) |
| Engine dispatcher pointer `0x60BDB8` | Replace the pointer (in `.data`, writable) with a function that forwards to `0x16fd90` | Every call from the game module to the engine, with its id and arguments | Yes, see [Engine dispatcher pointer](#engine-dispatcher-pointer). One pointer write, no code patching. The forwarder must pass the variable arguments on unchanged. Calls that the engine makes itself do not pass here, such as the sounds of the user interface |
| Engine call 868 | In the forwarder, run code when 868 passes | A point once per frame, in menus and on track, before the current screen's frame function. Good for reading and for calls; on track, what is drawn here is painted over by the world. The vehicle object already has this frame's pose, while the kart slots are usually a frame old and the camera is the last frame's, see [frame-order.md](frame-order.md#what-each-point-sees) | Yes: a plugin switched screens there, see [launch.md](launch.md#where-to-call-from) |
| Engine call 494 | In the forwarder, run code when 494 passes | A point once per frame while a session is open and not paused, right before world 1 is stepped. Not a sign of driving: it also comes in the pit, the garage, the replay and a menu opened over the session | Yes, see [frame-order.md](frame-order.md#what-each-screen-does) |
| After engine call 66 | In the forwarder, pass 66 on and then draw | Own 3D that the world hides where it should, and 2D under the HUD | Yes. Load the camera's matrices and turn the depth test on first: what 66 leaves behind changes with rain and dirt on the visor. Not with HDR, where the depth buffer is empty, and not in VR, where it would go to the interface's panel (read). See [rendering.md](rendering.md#after-call-66) |
| OpenAL function pointers `0x978220`–`0x978378` | Replace one of them (in `.data`, writable) | Every sound, also the interface's sounds and the music, which do not pass the engine dispatcher | Yes, for `alSourcef`. See [game-sound.md](game-sound.md#openal) |
| Client callback pointer `0x12393D0` | Replace the pointer with a function that forwards to `0x16f970` | The client's events, and the steps of world 1 (indices 20 and 21): slow motion for the player's physics only | Yes: time scaled by 0.25 and 0.5. The game sets the pointer with each connection and clears it at the end. See [live-conditions.md](live-conditions.md#recipe-scale-only-the-players-physics) |
| Network tick `0x2fb2b0(int ms)` | Detour the function (58 bytes, called once per frame, only from `0x1aac80` at `0x1aad2f`) | Slow motion, fast motion and a smooth pause for physics, server and session clock together. Unless `0x663BDC` is set, it calls `0x2e6490`, `0x2fdbc0`, `0x2fc6e0`, `0x30c700` (server) and `0x302450` (client), each with the ms | Yes, scaled by 0 to 2. Needs a code patch. Only while alone. See [live-conditions.md](live-conditions.md#recipe-scale-the-whole-tick) |
| Game event entry `0x3beb0` | Detour the function | Every engine → game module event (init, frame, telemetry tick, …) | No. Needs a code patch (inline hook) |
| Collision callback `0x1e79d0` | Detour the function | Every contact of the physics worlds, before it acts; the return value decides whether it does | No. Needs a code patch. To only read contacts, see [physics-worlds.md](physics-worlds.md#contacts) |
| Input update `0x2f90a0` | Detour the function, or `DirectInput8Create` (`DINPUT8`, thunk at `0x30d88c`) | Read or override input before the game module's frame | No. Needs a code patch. What it does: [input.md](input.md#update-order) |
| `SwapBuffers` (`GDI32`) | Import or inline hook, or detour `0x2bc3a0` | A per-frame point with the OpenGL context current, for an overlay over everything, menus included | No. OpenGL 4.6 context (from `e3dlog.txt`) |
| Engine functions behind engine dispatcher cases | Detour the function a case calls | One engine feature, also when the engine calls it itself | No. Needs a code patch; addresses change with each game update |

### What to change in the forwarder

| Goal | Calls | Tried |
| ---- | ----- | ----- |
| Drive the local kart, without touching device input | Change the `float` of 494–498 (steer, throttle, brake, front brake, clutch), drop or add 499 and 500 (shift), and set 508 to `0` | Yes: the kart reacts within one frame, see [engine-calls.md](engine-calls.md#runtime-check-overriding-the-controls). All these calls come from game event 24 (`0x91b20`), once per frame |
| A script camera, on track and in replays | Replace the matrix of 177 and the field of view of 176 | Yes, see [engine-calls.md](engine-calls.md#runtime-check-overriding-the-camera). In the cockpit view the kart is drawn with its inside models: switch to the chase view first |

### Without a hook

Plain calls and writes on the main thread, at one of the points above. Calls go through the original engine dispatcher.

| Goal | How | Tried |
| ---- | --- | ----- |
| Move or reset the kart | Engine call 481 or 482 | Yes, alone on track: the kart moves in the same frame and stays, see [engine-calls.md](engine-calls.md#runtime-check-placing-the-kart) |
| Switch the view, change the field of view | Write the `int` at `0x408860` (cockpit or chase), the `float` at `0x66E040` (cockpit's field of view), the `int` at `0x56939C` (camera of the replay); see [camera.md](camera.md#what-a-script-can-do) | Yes |
| Write in the chat | `0x7e880(name, text, colour)` shows a line; 822 sends one | Yes. The server gets the message and does not send it back. See [engine-calls.md](engine-calls.md#chat) |
| Play a sound | Engine calls 651–686 | Yes: a WAV file from any path plays, see [engine-calls.md](engine-calls.md#runtime-check-playing-a-sound) |
| Hotkeys | Engine calls 703 and 704, or the tables at `0x663620`. Keys are DirectInput scan codes | Yes. They stay quiet while the player types in the chat or the window is in the background, see [engine-calls.md](engine-calls.md#runtime-check-keyboard) |
| Weather | Engine call 369 on a world, 337 on world 2 for the wetness, `0x1a1b0` and then `0x19cb0` for the sky; see [effects-and-weather.md](effects-and-weather.md) | Yes |
| Pause | Engine call 834, only while alone. It sets the flag `0x663BDC`, which stops the network tick and with it worlds 1 and 2 | Yes, see [physics-worlds.md](physics-worlds.md#time) |
| Ask what is between two points | The physics library's ray (`0x33a050`) and collision test (`0x30f6f0`); see [physics-worlds.md](physics-worlds.md#ray-casts) | Yes |

### Online

The server takes the pose that a client reports and does not correct it. So a kart that a script drives, moves or changes counts in the results and is seen by everyone. Offer controls, placement and physics only while the player is alone: `0x9954A4` is not `0` and `0x9A22A0` is `1`, the game's own test (`0x309a20`). With others, also respect what the server forbids: `0x67BA34`, `0x67BA38` (driving aids) and `0x67BA48` (tucking). See [network.md](network.md#what-the-server-checks).

## Engine dispatcher pointer

Statically, one instruction writes `0x60BDB8`: `0x15962a` in `0x159620`. It runs only when the engine binds the game module (`0x197e10`), which engine init `0x1a8e00` does once, from `WinMain`, before it sends game event 0 (`0x1a9540`) and so before plugins load. A game module reload in the frame function `0x1aac80` would send game event 0 again (`0x1aae71`) without binding again, but `release14` never reloads (see [Lifetime and threads](#lifetime-and-threads)).

Runtime check (2026-12-21, `release14`; Steam's `kart.exe`, not the unpacked executable). A test `.dlo` plugin did the following:

- In `Startup`, it read the pointer, then replaced it with a trampoline that counts the call and jumps to the original value with registers and stack untouched.
- A thread checked the pointer every 50 ms.
- In `Shutdown`, it restored the original pointer.

Observed:

- At `Startup`, the image base was `0x140000000` and the pointer held `0x14016fd90`, matching the RVAs `0x60BDB8` and `0x16fd90` from the unpacked executable.
- The game ran normally through the trampoline: about 27,000 engine calls per second in the main menu, 1.9 million in 76 s.
- Nothing overwrote the pointer between `Startup` and `Shutdown`. `Shutdown` ran when the window was closed and still found the trampoline.

A second run (same day, same plugin) covered driving on track:

- One event (`EventInit` … `EventDeinit`) with one session (`RunInit` … `RunDeinit`) and two runs on track (`RunStart` … `RunStop`, twice), about 62 s in all.
- At every one of these callbacks, at every 5 s check, and at `Shutdown`, the pointer was still the trampoline; nothing changed it.
- On track the game made about 110,000–120,000 engine calls per second through the trampoline, against 14,000–32,000 in the menus, and ran normally.

Covered: start, main menu, one event with one session and two runs on track, closing the game. Not covered: a second session.

Consequence for the hook (derived): the engine unloads the plugin DLL right after `Shutdown`, at the end of the run, and the pointer would still point into it. So `Shutdown` must restore the original pointer. A reload, where `Startup` would have to set it again, cannot happen in `release14`, but restoring in `Shutdown` keeps the hook safe should a later version reload.

## Suggested route

1. Load as a `.dlo` plugin. This is the supported route and gives all plugin callbacks.
2. In `Startup`, replace the pointer at `0x60BDB8`; restore it in `Shutdown`. This lets the hook see and change any game module → engine call, so scripts are not limited to the plugin API. Tried at runtime, see above.
3. Draw after engine call 66 and in own panels, and run scripts at engine calls 868 and 494.
4. Add inline hooks (`SwapBuffers`, game event entry, collision callback, network tick) only for what this does not cover. Of these, only the one on the network tick was tried.

## Unknowns

- Whether the inline hooks work as described. Only the one on the network tick `0x2fb2b0` was tried.
- Whether another plugin that also replaces the engine dispatcher pointer gets in the way, for example by restoring it in a different order.
