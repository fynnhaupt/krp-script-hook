# Hook points

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays), and one runtime check where marked. Hooks not marked as tried have not been tried.

Places where the hook could get control or watch the game, from the least to the most invasive. Terms and addresses as in [plugin-interface.md](plugin-interface.md) and [game-state.md](game-state.md).

## Main loop

`WinMain` (`0x1ab6e0`):

1. `0x1a8e00`: engine init; binds the game module and sends game event 0.
2. Loop until `WM_QUIT`: `PeekMessageA` / `DispatchMessageA`, then wait (`Sleep`) for the frame time, then the frame function `0x1aac80(int elapsedMs)`.
3. `0x1aaeb0`: shutdown. It sends game event 2 (`48` on a dedicated server), then shuts the plugins down (`0x1aac60` → `Plugins_Shutdown`), then closes the engine's parts.

The frame function `0x1aac80`, outside a dedicated server, in this order:

1. Input update (`0x2f90a0`).
2. Network tick (`0x2fb2b0`). In a session the client raises game event 24, where the game module sets the local kart's controls, and then steps physics world 1, which holds the session's karts. Each physics step raises game event 4 (telemetry tick) per vehicle every 10 ms; see [engine-calls.md](engine-calls.md#physics-step).
3. Physics world 3 (`0x1e8a30`), in fixed 2 ms steps.
4. Game event 1, the game module's frame (`0x197cb0` → `0x11eed0`).
5. Unless that returns non-zero: rendering (`0x2ebe10`, `0x16ebc0`, …) and the buffer swap `0x1ab100`, which calls `SwapBuffers` through `0x2bc3a0`.
6. If the game module changed: plugin shutdown (`0x1aac60`) and game event 0 again. In `release14` this never happens: the check, `0x197f90`, is `xor eax, eax; ret`.

### Lifetime and threads

- **Plugins stay loaded for the whole run.** `Plugins_Shutdown` (`0x19b190`) has one caller, `0x1aac60`, which runs only at shutdown (`0x1aaeb0`) and in the reload step above, which is dead code. So `Startup` runs once, at game event 0 during engine init, and `Shutdown` once, when the game closes (derived from the code; the runtime checks so far match it).
- **One thread.** `kart.exe` imports no thread functions (`CreateThread`, `_beginthread`, `_beginthreadex`), and its physics library, ODE 0.13, is built with its single-threaded implementation (`threading_fake_sync.h`). The window messages, the frame function, the physics steps, the game events and so every plugin callback run on the main thread (derived). DLLs the game loads, such as the sound library or graphics driver, may run threads of their own; none of them calls the game module.

## Candidates

| Hook point | How | Gives | Notes |
| ---------- | --- | ----- | ----- |
| Plugin `.dlo` | Put the hook's DLL in `plugins` as a `.dlo` with the exports from [plugin-interface.md](plugin-interface.md) | Load into the process without injection; all plugin callbacks; drawing quads and text through `Draw` | Supported by the game; `Startup` runs inside game event 0, after the engine has bound the game module |
| Engine dispatcher pointer `0x60BDB8` | Replace the pointer (in `.data`, writable) with a function that forwards to `0x16fd90` | Every call from the game module to the engine, with its id and arguments: physics queries, rendering, sound, plugin calls | One pointer write, no code patching. The forwarder must pass the variable arguments on unchanged. Tried at runtime: see [Engine dispatcher pointer](#engine-dispatcher-pointer) |
| Game event entry `0x3beb0` | Detour the function | Every engine → game module event (init, frame, telemetry tick, …) | Needs a code patch (inline hook) |
| Engine functions behind engine dispatcher cases | Detour the function a case calls | One engine feature, also when the engine calls it itself | Needs a code patch; addresses change with each game update |
| Kart controls through the engine dispatcher pointer | In the forwarder, change the `float` of engine calls 494–498 (steer, throttle, brake, front brake, clutch) and drop or add 499/500 (shift) | Drive the local kart from a script, without touching device input | No code patch beyond the pointer. All these calls come from game event 24 (`0x91b20`), once per frame; see [engine-calls.md](engine-calls.md#where-the-controls-are-set). Tried at runtime: the kart reacts within one frame, see [engine-calls.md](engine-calls.md#runtime-check-overriding-the-controls) |
| Kart placement through engine call 481 | Call the engine function `0x1da1d0` (handle, x, z, yaw, y) on the main thread, or send 481 through the original dispatcher | Teleport or reset the local kart from a script | Tried at runtime, alone on track: the kart moves in the same frame and stays; see [engine-calls.md](engine-calls.md#runtime-check-placing-the-kart). Not tried with other players |
| Camera through the engine dispatcher pointer | In the forwarder, replace the matrix of engine call 177 and the field of view of 176 | A script camera, on track and in replays | No code patch beyond the pointer. Tried at runtime: the engine draws the replaced camera, see [engine-calls.md](engine-calls.md#runtime-check-overriding-the-camera) |
| Chat through `0x7e880` and engine call 822 | Call `0x7e880(name, text, colour)` on the main thread to show a line; send with 822 through the original dispatcher | Script output in the chat, locally or to the server | Tried at runtime: a local line shows; a sent message is not echoed back, and whether the server gets it was not checked. See [engine-calls.md](engine-calls.md#chat) |
| Sound through engine calls 651–674 | Send buffer and source calls through the original dispatcher on the main thread | Scripts play their own WAV files, positioned or not | Tried at runtime: a WAV file from any path plays; see [engine-calls.md](engine-calls.md#runtime-check-playing-a-sound) |
| Keys through engine calls 703 and 704 | Call them, or read the tables at `0x663620`, on the main thread | Hotkeys for scripts that stay quiet while the player types in the chat or the window is in the background | Tried at runtime, see [engine-calls.md](engine-calls.md#runtime-check-keyboard). Keys are DirectInput scan codes |
| Engine call 868 | In the forwarder, run code when 868 passes | A point once per frame, in menus and on track, before the current screen's frame function | Only game event 1 makes this call. Tried at runtime: a plugin switched screens there; see [launch.md](launch.md#runtime-check) |
| `SwapBuffers` (`GDI32`) | Import or inline hook, or detour `0x2bc3a0` | A per-frame point with the OpenGL context current, for an overlay | OpenGL 4.6 context (from `e3dlog.txt`) |
| Input plugin `.dli` | Put a second DLL in `plugins` as a `.dli` (exports in [plugin-interface.md](plugin-interface.md#input-plugins-dli)) | A virtual game controller: axes, sliders, 32 buttons, two POV hats, rumble | Supported by the game, which ships `xinput64.dli`. The player has to bind the controller in the controls menu. Not tried |
| Input | Detour `0x2f90a0`, or `DirectInput8Create` (`DINPUT8`, thunk at `0x30d88c`) | Read or override input before the game module's frame | Not analyzed in depth; `0x2f90a0` also polls the `.dli` plugins (`0x2f1b90`) |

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
3. Add inline hooks (game event entry, `SwapBuffers`, input) only for what neither route covers. Not yet tried.

## Unknowns

- The meaning of most engine calls outside the kart, input and system blocks (see [engine-calls.md](engine-calls.md)).
- Whether the render path offers a better per-frame hook than `SwapBuffers`.
