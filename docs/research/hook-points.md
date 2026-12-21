# Hook points

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays). Nothing here was observed at runtime; no hook below has been tried.

Places where the hook could get control or watch the game, from the least to the most invasive. Terms and addresses as in [plugin-interface.md](plugin-interface.md) and [game-state.md](game-state.md).

## Main loop

`WinMain` (`0x1ab6e0`):

1. `0x1a8e00`: engine init; binds the game module and sends game event 0.
2. Loop until `WM_QUIT`: `PeekMessageA` / `DispatchMessageA`, then wait (`Sleep`) for the frame time, then the frame function `0x1aac80(int elapsedMs)`.
3. `0x1aaeb0`: shutdown.

The frame function `0x1aac80`, outside a dedicated server, in this order:

1. Input update (`0x2f90a0`).
2. Physics or simulation step (`0x1e8a30`, inferred).
3. Game event 1, the game module's frame (`0x197cb0` → `0x11eed0`).
4. Unless that returns non-zero: rendering (`0x2ebe10`, `0x16ebc0`, …) and the buffer swap `0x1ab100`, which calls `SwapBuffers` through `0x2bc3a0`.
5. If the game module changed: plugin shutdown (`0x1aac60`) and game event 0 again.

## Candidates

| Hook point | How | Gives | Notes |
| ---------- | --- | ----- | ----- |
| Plugin `.dlo` | Put the hook's DLL in `plugins` as a `.dlo` with the exports from [plugin-interface.md](plugin-interface.md) | Load into the process without injection; all plugin callbacks; drawing quads and text through `Draw` | Supported by the game; `Startup` runs inside game event 0, after the engine has bound the game module |
| Engine dispatcher pointer `0x60BDB8` | Replace the pointer (in `.data`, writable) with a function that forwards to `0x16fd90` | Every call from the game module to the engine, with its id and arguments: physics queries, rendering, sound, plugin calls | One pointer write, no code patching. The forwarder must pass the variable arguments on unchanged. Setting it from `Startup` works if the pointer is not reset later (it is set in `0x159620`, called from the binding in `0x197e10`) |
| Game event entry `0x3beb0` | Detour the function | Every engine → game module event (init, frame, telemetry tick, …) | Needs a code patch (inline hook) |
| Engine functions behind engine dispatcher cases | Detour the function a case calls | One engine feature, also when the engine calls it itself | Needs a code patch; addresses change with each game update |
| `SwapBuffers` (`GDI32`) | Import or inline hook, or detour `0x2bc3a0` | A per-frame point with the OpenGL context current, for an overlay | OpenGL 4.6 context (from `e3dlog.txt`) |
| Input | Detour `0x2f90a0`, or `DirectInput8Create` (`DINPUT8`, thunk at `0x30d88c`) | Read or override input before the game module's frame | Not analyzed yet. The engine also loads `.dli` input plugins (`0x2f2bf0`), which may be a supported route |

## Suggested route

Inferred from the above; not yet tried:

1. Load as a `.dlo` plugin. This is the supported route and gives all plugin callbacks.
2. In `Startup`, replace the pointer at `0x60BDB8`. This lets the hook see and change any game module → engine call, so scripts are not limited to the plugin API.
3. Add inline hooks (game event entry, `SwapBuffers`, input) only for what neither route covers.

## Unknowns

- Whether anything resets `0x60BDB8` after `Startup` (for example on a game module reload, which also reloads plugins).
- The meaning of most of the 953 engine calls.
- How input reaches the game module, and what `.dli` plugins can do.
- Whether the render path offers a better per-frame hook than `SwapBuffers`.
