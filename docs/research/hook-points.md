# Hook points

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays) and of an export of the same database, and runtime checks where marked. What a runtime check showed is marked "tried" or "observed"; everything else is read from the code.

Places where the hook can get control or watch the game. Terms and addresses as in [plugin-interface.md](plugin-interface.md) and [game-state.md](game-state.md).

In short: a `.dlo` plugin that replaces the engine dispatcher pointer can see and change every engine call without patching code. That was enough for all of this, each tried in the running game: a virtual controller, own camera, own 3D and 2D drawing, own panels, own sounds, chat, hotkeys, weather, moving the kart, and pausing. [Candidates](#candidates) has the entry points, [Without a hook](#without-a-hook) what a script can do with plain calls and writes.

**Which version runs**, without an address of the game's own: the time stamp in the PE header of `kart.exe` is `0x68E27CCB` for `release14`, the same in the unpacked executable. It can be read in memory at the image base.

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
| Own launcher | Start `kart.exe` suspended and load a DLL into it, see [dedicated-server.md](dedicated-server.md#a-hook-through-a-launcher) | The only way into a dedicated server; in the normal game all engine calls from the first one | Yes, both. The code is still encrypted when the DLL is loaded |
| Input plugin `.dli` | Load a second DLL with the exports in [plugin-interface.md](plugin-interface.md#input-plugins-dli) from any folder with engine call 687, then bind it with 735 | A virtual game controller: axes, sliders, 32 buttons, two POV hats. The player does not have to bind anything | Yes: the kart drove. 687 alone does not connect bindings that are already stored, and the game never starts rumble: a script has to send 743 and 744. See [input.md](input.md#stored-bindings) |
| Engine dispatcher pointer `0x60BDB8` | Replace the pointer (in `.data`, writable) with a function that forwards to `0x16fd90` | Every call from the game module to the engine, with its id and arguments | Yes, see [Engine dispatcher pointer](#engine-dispatcher-pointer). One pointer write, no code patching. The forwarder must pass the variable arguments on unchanged. Calls that the engine makes itself do not pass here, such as the sounds of the user interface |
| Engine call 868 | In the forwarder, run code when 868 passes | A point once per frame, in menus and on track, before the current screen's frame function. Good for reading and for calls; on track, what is drawn here is painted over by the world. The vehicle object already has this frame's pose, while the kart slots are usually a frame old and the camera is the last frame's, see [frame-order.md](frame-order.md#what-each-point-sees) | Yes: a plugin switched screens there, see [launch.md](launch.md#where-to-call-from) |
| Engine call 494 | In the forwarder, run code when 494 passes | A point once per frame while a session is open and not paused, right before world 1 is stepped. Not a sign of driving: it also comes in the pit, the garage, the replay and a menu opened over the session | Yes, see [frame-order.md](frame-order.md#what-each-screen-does) |
| After engine call 66 | In the forwarder, pass 66 on and then draw | Own 3D that the world hides where it should, and 2D under the HUD | Yes. Load the camera's matrices and turn the depth test on first: what 66 leaves behind changes with rain and dirt on the visor. Not with HDR, where the depth buffer is empty, and not in VR, where it would go to the interface's panel (read). See [rendering.md](rendering.md#after-call-66) |
| OpenAL function pointers `0x978220`–`0x978378` | Replace one of them (in `.data`, writable) | Every sound, also the interface's sounds and the music, which do not pass the engine dispatcher | Yes, for `alSourcef`. See [game-sound.md](game-sound.md#openal) |
| Client callback pointer `0x12393D0` | Replace the pointer with a function that forwards to `0x16f970` | The client's events, and the steps of world 1 (indices 20 and 21): slow motion for the player's physics only | Yes: time scaled by 0.25 and 0.5. The game sets the pointer with each connection and clears it at the end. See [live-conditions.md](live-conditions.md#recipe-scale-only-the-players-physics) |
| Network tick `0x2fb2b0(int ms)` | Detour the function (58 bytes, called once per frame, only from `0x1aac80` at `0x1aad2f`) | Slow motion, fast motion and a smooth pause for physics, server and session clock together. Unless `0x663BDC` is set, it calls `0x2e6490`, `0x2fdbc0`, `0x2fc6e0`, `0x30c700` (server) and `0x302450` (client), each with the ms | Yes, scaled by 0 to 2. Needs a code patch. Only while alone. See [live-conditions.md](live-conditions.md#recipe-scale-the-whole-tick) |
| Game event entry `0x3beb0` | Detour the function | Every engine → game module event (init, frame, telemetry tick, …) | Yes, also dropping one. Needs a code patch, see [Inline hooks](#inline-hooks) |
| Physics step `0x1e8530(int world, float seconds)` | Detour the function | A point before every 2 ms step, to [push karts](physics.md#pushing-in-every-step) | Yes: a held force gave force / mass at every frame rate. Needs a code patch |
| Collision callback `0x1e79d0` | Detour the function | Every contact of the physics worlds, before it acts; the return value decides whether it does | Yes: with all contacts dropped the kart went through a wall, with a high bounce it was thrown back. Needs a code patch, see [Inline hooks](#inline-hooks). To only read contacts, see [physics-worlds.md](physics-worlds.md#contacts) |
| Input update `0x2f90a0` | Detour the function, or `DirectInput8Create` (`DINPUT8`, thunk at `0x30d88c`) | Read or override input before the game module's frame | Yes for `0x2f90a0`: a key pressed by the hook. Needs a code patch, see [Inline hooks](#inline-hooks). What it does: [input.md](input.md#update-order) |
| `SwapBuffers` (`GDI32`) | Replace the import pointer at `0x383070`, or detour `0x2bc3a0` or `0x1ab100` | A per-frame point with the OpenGL context current, for an overlay over everything, menus included | Yes, drawing from all three shows, see [Overlay before the swap](#overlay-before-the-swap). OpenGL 4.6 context (from `e3dlog.txt`) |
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

The server takes the pose that a client reports and does not correct it. So a kart that a script drives, moves or changes counts in the results and is seen by everyone. The hook runs scripts on a server only if [the server allows them](../decisions/0007-let-the-server-allow-scripts.md), but where they run it holds them only to a fixed setup; a script that wants to be fair changes controls, placement and physics only while the player is alone: `0x9954A4` is not `0` and `0x9A22A0` is `1`, the game's own test (`0x309a20`). With others, also respect what the server forbids: `0x67BA34`, `0x67BA38` (driving aids) and `0x67BA48` (tucking). See [network.md](network.md#what-the-server-checks).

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

Consequence for the hook: the engine unloads the plugin DLLs after the last `Shutdown`, at the end of the run, and the pointer would still point into one. That did no harm, as no engine call follows (observed), but `Shutdown` should restore the original pointer, if it is still the hook's own; see [Two plugins on the dispatcher pointer](#two-plugins-on-the-dispatcher-pointer). A reload, where `Startup` would have to set it again, cannot happen in `release14`, but restoring in `Shutdown` keeps the hook safe should a later version reload.

## Suggested route

1. Load as a `.dlo` plugin. This is the supported route and gives all plugin callbacks.
2. In `Startup`, replace the pointer at `0x60BDB8`; restore it in `Shutdown`. This lets the hook see and change any game module → engine call, so scripts are not limited to the plugin API. Tried at runtime, see above.
3. Draw after engine call 66 and in own panels, and run scripts at engine calls 868 and 494.
4. For an overlay over everything, replace the import pointer of `SwapBuffers`; see [Overlay before the swap](#overlay-before-the-swap).
5. Add inline hooks (game event entry, collision callback, network tick) only for what this does not cover.
6. Call every script through a structured handler around a `catch_unwind`; see [When script code crashes](#when-script-code-crashes).

## Inline hooks

A script does not need these; the [suggested route](#suggested-route) does without. All below but the physics step ran together in one game, on the pit, track, pause and replay screens, and were taken out again. The game went on.

| Function | Signature | Bytes to move | Calls seen |
| -------- | --------- | ------------- | ---------- |
| Game event entry `0x3beb0` | `int (int id, int a, int b)` | 17: `44 89 44 24 18 89 54 24 10 89 4C 24 08 48 83 EC 38` | per frame: event 1 and 24 once each, event 3 four times in the pit and twice on track; event 4 every 10 ms, 25, 6 and 7 every 30 ms |
| Collision callback `0x1e79d0` | `int (void* world, void* geom1, void* geom2, void* contact, float out[4])` | 22: `4C 89 44 24 18 48 89 54 24 10 53 55 56 41 54 48 81 EC 68 01 00 00` | none while the kart rolls freely; thousands per second while it pushes against a wall |
| Physics step `0x1e8530` | `int64 (int world, float seconds)` | 16: `40 55 48 83 EC 50 FF C9 0F 29 74 24 30 0F 28 F1` | every 2 ms of simulated time and world; put in later, on its own (2026-12-23) |
| Input update `0x2f90a0` | `int (int ms)` | 17: `40 55 57 48 83 EC 68 33 ED 44 0F 29 44 24 30 8B F9` | once per frame |
| Swap `0x2bc3a0` | `int (HDC dc)` | 6: `40 53 48 83 EC 40` | once per frame |
| Swap wrapper `0x1ab100` | `int ()` | 11: `48 83 EC 38 48 8B 0D 55 0D 4C 00`; the last 4 bytes are an offset from the next instruction and must be adjusted to the new place | once per frame |

All use the normal x64 calling convention.

Recipe, as tried:

1. Compare the bytes with the table first. If they differ, the game was updated or somebody else has hooked the function: moving a jump that is already there would break it (derived).
2. Copy the bytes into executable memory of your own, and put a 14-byte jump behind them: `FF 25 00 00 00 00` and the 8-byte address of the first instruction not copied. Calling this copy calls the original.
3. With 14 bytes or more, write the same kind of jump to your function over the start, and fill up with `90`. With fewer, write `E9` and a 32-bit distance to a 14-byte jump that lies within 2 GB. `VirtualAlloc` found such a place right behind the image, from RVA `0x1300000` on.
4. The code pages are `0x20` (execute, read). Make them writable with `VirtualProtect` for the write, set the old value back, call `FlushInstructionCache`. One hook took 10 to 32 µs.
5. Do it on the main thread, for example at engine call 868. Game event 1 is running then, so `0x3beb0` is on the stack; that did no harm, because its first bytes have long run.
6. To unhook, write the old bytes back, also on the main thread. The hook's DLL must stay loaded until no call is inside it.

A stack trace from inside the collision detour reached `WinMain` through all 22 frames, so exceptions can pass a hooked function.

What changing the result does (observed):

- **Event 4 dropped** (return `0` without calling the original): engine calls 952 and 933 stopped, so no `RunTelemetry`; the kart drove on.
- **All contacts dropped** (return `-1`): the kart, held by a wall at x = 199.07 m for seconds, was at 199.64 m and still speeding up 0.7 s later. It stayed on the ground, because the wheels don't use these contacts.
- **Contact changed**: `out` holds friction, bounce, ERP and CFM when the original returns `0`, which it did for each of over 100,000 contacts with a wall: `100, 0.2, 0.0087, 0.00021`. Changing them after the original works. The kart hit the wall head on at about 17 m/s, one run per row, position read every frame:

  | Changed | Fastest speed back from the wall |
  | ------- | -------------------------------- |
  | nothing | 3.2–3.9 m/s in 4 of 5 runs, 6.7 in one |
  | bounce `0`, `1`, `2`, `3` | 3.9, 3.4–3.8 (2 runs), 1.5, 4.4 m/s: no clear difference |
  | bounce `5` | 15.5 and 16.0 m/s; a third run is left out, as its samples show no hit |
  | bounce `10` | 51 m/s |
  | CFM `0.5` | none: the kart went through the wall (2 runs) |

  So a bouncy wall needs a bounce of about 5, far more than the `0` to `1` one would expect.
- **A key pressed by the hook**: after the original, `1` written at `0x663620`, `0x663820` and `0x663920` + 1 (Esc) opened the pause menu, and a second time closed it. The next frame's update clears it.

### Overlay before the swap

What is drawn here lies over everything, on every screen: panels, HUD and the mouse pointer are in the picture already. Seen in the pit, on track, with the pause menu open, in the replay and in the main menu. The proof is a picture read with `glReadPixels` from the back buffer before the swap, and in the pit, menu and replay also from the front buffer after it. The game's own screenshot is taken earlier and does not show the overlay.

Three places were called once per frame: detours of `0x2bc3a0` and `0x1ab100`, and a function put in place of the import pointer of `SwapBuffers` at `0x383070`. A rectangle drawn from any of them was in the back buffer before the swap and in the front buffer after it. With drawing switched off it was gone. The import pointer is the simplest: one 8-byte write, after `VirtualProtect`, as its page is read-only (`0x2`). It gets the `HDC`, and nothing else in `kart.exe` calls `SwapBuffers`. A small frame rate counter in the corner was only in the picture after the swap, so Steam's overlay draws later still (inferred).

State at the swap, in 11 samples on these screens:

| Always the same | Differs |
| --------------- | ------- |
| program `0`, framebuffer `0`, client texture unit 7 (`0x84C7`), an array and an element buffer bound, vertex array on, depth test on without depth writes, face culling on, fog on, blending on (`770`, `771`), scissor off, viewport the whole picture, attribute stack empty with room for 16 | active texture unit (0 or 7), `GL_TEXTURE_2D`, the texture and buffers bound, colour array, projection and modelview: identity in the pit and the main menu, the camera's on track and in the replay |

So set everything you rely on.

- **Drawing without setting state shows nothing** (observed). Turn off texture, depth test and culling at least.
- **Clear the error first.** `glGetError` already returned `0x501` from the game.
- **Save and restore**, as tried: program, framebuffer and texture unit by `glGet`; `glPushAttrib` and `glPushClientAttrib` with all bits; `glPushMatrix` for projection and modelview. Then program `0`, framebuffer `0`, no texture on units 0–3, no depth, cull, scissor, stencil, alpha test, lighting, fog; own viewport and `glOrtho`. Of 48 values compared before and after, none differed. If you use buffers, save the buffer bindings too.
- **Or an own context**: `wglCreateContext` on the same `HDC` (0.3 ms), `wglMakeCurrent` to it, draw, and back. The game's state was unchanged and needs no saving.
- **Cost** for three rectangles: 19 to 28 µs per frame with saved state, 94 µs with an own context. In two samples in the main menu, saved state took about 0.3 ms.
- Take the size from `GetClientRect` of the window at `0x66BE60`. A change of the display mode makes a new window and context (`0x1aaf60`), so look up window, `HDC` and own objects again; see [lifetimes.md](lifetimes.md).

## When script code crashes

The game has no protection of its own: its unhandled exception filter is the C runtime's (`0x30d52c`). Tried in calls from the main thread, in Rust built with `panic = "unwind"`:

| What the script does | Nothing done | `catch_unwind` | Structured handler | Both: `catch_unwind` inside, structured handler outside |
| -------------------- | ------------ | -------------- | ------------------ | ------------------------------------------------------- |
| Panic | game ends, `0xC0000409`, when it leaves an `extern "C"` function | **survives**, destructors run | game ends, `0xC0000409` | **survives**, destructors run |
| Access violation in own code | game ends, `0xC0000005` | game ends, `0xC0000005` | **survives**, no destructors | **survives**, no destructors |
| Access violation inside an engine call (512 with a bad pointer) | not tried | not tried | **survives** | **survives** |
| Stack overflow | not tried | not tried | survives once; the second one ends the game | **survives** any number (3 tried) with `_resetstkoflw()` after each |

- **Use both.** Every call from the hook into a script goes through a structured handler (`__C_specific_handler`, what `__try` makes) around a `catch_unwind`. The outer one returns the exception code. Rust has no `__try`: it takes a few lines of assembly with `.seh_handler` or a C file.
- **Why a structured handler alone fails for a panic:** `__C_specific_handler` destroys the C++ exception that carries the panic, and Rust then aborts with "Rust panics must be rethrown". A small program outside the game with `__try` in C printed that message and ended with `0xC0000409`; that the same happens in the game is inferred from the same exit code.
- Catching costs 0.07 to 0.7 ms per crash. Afterwards the game ran on, and later crashes were caught too.
- After an access violation nothing was cleaned up: locks stay locked, memory stays allocated, and an engine call may have stopped halfway. So switch that script off; don't call it again.
- A vectored handler sees every one of these first. It is good for logging the address, but it also sees exceptions that are handled later, so let it only log.
- The same works in a thread of the script's own.

## Threads of your own

- **Reading memory from another thread did not crash, but the values can be half written.** A thread read the pose of the kart (12 `float`s from vehicle object `0x24CC0`) as fast as it could for 4 s while driving at up to 22 m/s. Of the 2,839 and 3,626 different poses it saw in two runs, only 15 and 17 % were ones that a frame ended with; the rest came from the middle of the physics steps. In one run 837 of 3,626 were not even a rotation: the game sets the matrix to identity and then fills it in, so an element read `1` instead of `0`.
- So copy what a script needs on the main thread, once per frame at 868 or the swap, and hand the copy over under a lock.
- Another thread has no OpenGL context: `wglGetCurrentContext` and `glGetString` return null there (observed).
- **Don't call the game from another thread.** Some calls survive it, others end the game, and a handler around the call doesn't help: the crash comes on the main thread and somewhere else (38), or the heap is damaged although the faults in the script's threads were caught (822, faults at `0x2fa834`). Tried on track in a test session, unless marked, with calls from up to four threads at once and as fast as they could, while the game ran on:

  | Call | Threads × calls | Result |
  | ---- | --------------- | ------ |
  | 38 (read an ini file) | 4 × 2,000 | **the game crashed** in 5 of 5 runs, at different places on the main thread: sound, drawing, physics |
  | 38 | 1 × 5,000 | no crash in 2 games |
  | 822 (send chat) | 4 × 500 | **the game crashed** in 5 of 5 runs |
  | 822 | 1 × 500 | no crash in 3 rounds in two games |
  | 802 (chat from the server) | 4 × 500 without a guest, 2 × 300 with one on a dedicated server | no crash in 4 rounds. Server event 16 then ran in the script's thread as well (derived: it is called directly) |
  | 512 (state of the kart) | 4 × 20,000 | no crash; whether each copy is whole was not checked, see above |
  | 489, 495, 703, 835, 868, 17, 176, 257, 312 | 4 × 20,000 to 100,000 | no crash |
  | 775, 821, 793, 312 on a dedicated server with a guest | 4 × 20,000 to 200,000 | no crash |
  | 481 (place the kart) | 1 × 200 | no crash in 2 rounds in one game |
  | 66 (draw the world) | 1 × 3 | returned; the thread has no OpenGL context, so it draws nothing (derived) |

  No crash in a few rounds is no promise. Do the work in the thread, hand the result over, and make the calls on the main thread.
- A pointer to a kart or slot is only good while its session is open, see [lifetimes.md](lifetimes.md).

## Two plugins on the dispatcher pointer

Two DLLs A and then B replaced the pointer, each remembering what it found. While both were in, every call passed both.

| Order of removal | What happened |
| ---------------- | ------------- |
| B, then A | Correct |
| A, then B, each writing back what it found | A's write also cuts off B, without a sign. B's write puts A back in, and calls run through A again although it is "removed". With A unloaded, the game **crashed at the next engine call** (`0xC0000005` at A's old address) |
| A, then B, each first checking whether the pointer is still its own | A finds B, leaves the pointer alone and stays loaded, only passing calls on. B removes itself. Correct |

- **Rule:** write the old pointer back only if the current one is your own. Otherwise become a pure pass-through and keep your DLL loaded with `GetModuleHandleExA` and the flags `5` (pin, from address). After that, `FreeLibrary` left it loaded and the game ran on (observed).
- **When the game closes, the order does no harm.** `Plugins_Shutdown` calls every `Shutdown` in load order, which is the wrong order, and unloads the DLLs only after that. The pointer then led into an unloaded DLL in the careless version, but no engine call follows: exit code `0` with both versions (observed).

## Runtime check: own code

Runtime check (2026-12-22, `release14`; the [probe](../../crates/probe/src/lib.rs), kart `c_kf1`, alone on the test track, several starts, shown and minimised). A test DLL was loaded into the running game with `LoadLibraryA`, called through the import at `0x383170`; its functions ran on the main thread, from engine call 868. It counted the calls of each detour, logged to a file, and saved pictures. For the crashes the exit code of the game was read.

A second checker wrote another DLL and repeated in five more games: the five hooks and their removal, the overlay from all three places, dropping event 4 and contacts, the Esc key, the order of two plugins, and the crashes, with C's `__try` as the structured handler and a valid kart handle for call 512. The changed contacts and the last crash cases come from that run. The threads reading the pose, the own OpenGL context, the panic in an `extern "C"` function and the timings were not repeated.

Not covered: other players, fullscreen, VR (a dedicated server was checked [later](dedicated-server.md#a-hook-through-a-launcher)); hooks on engine functions other than those above; inline hooks by two plugins on the same function.

## Unknowns

- Why a bounce of up to 3 from the collision callback changes nothing clear, while 5 does.
- Whether engine functions other than those under [Inline hooks](#inline-hooks) can be detoured: each needs its first bytes checked.
