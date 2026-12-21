# Game state

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays). Nothing here was observed at runtime.

## Architecture: engine and game module

`kart.exe` holds two parts, linked statically into one image:

- **Engine** (PiBoSo's, shared by its games): window, main loop, rendering (OpenGL), input, physics, plugin loading. Code from about `0x16fd90` up.
- **Game module** (Kart Racing Pro's logic: sessions, karts, UI, plugin data): code below about `0x159620`.

They talk only through two narrow entry points:

| Direction | Entry point | Shape |
| --------- | ----------- | ----- |
| Game module → engine | function pointer `0x60BDB8`, set to the engine dispatcher `0x16fd90` | `int dispatch(int id, ...)`: a switch with 953 cases (ids `0`–`952`) that reads its arguments with `va_arg` and calls one engine function each |
| Engine → game module | `0x3beb0` | `int event(int id, int a, int b)`: a switch over game events `0`–`48` |

- The game module calls the engine dispatcher only through one-line wrappers at `0x159620`–`0x165110`, one per engine call: 744 wrappers, 714 of them with callers. What the ids do: [engine-calls.md](engine-calls.md). Example: `0x160770` is `return dispatch(512, a1, a2, a3)`.
- The engine binds the game module in `0x197e10`: the module must report interface version `256` (`0x3bdf0`); it returns its ModID `"krp"` (`0x3be00`), data version `7681` (`0x3be10`), names and icon; then the engine hands it the engine dispatcher (`0x3bdd0` → `0x159620`, which stores it in `0x60BDB8`).

The game events, where they come from, and the game module's screens: see [game-events.md](game-events.md). The main ones:

| Event | Handler | Meaning |
| ----- | ------- | ------- |
| 0 | `0x11d400` | init of the game module (reads `core` settings, loads plugins) |
| 1 | `0x11eed0` | per-frame update, from the frame function `0x1aac80` |
| 2 | `0x11f300` | called from the engine's shutdown `0x1aaeb0` |
| 4 | `0x11f7c0` | telemetry tick: builds `RunTelemetry`'s data. Raised by the physics step for each vehicle every 10 ms of simulated time (see [engine-calls.md](engine-calls.md#physics-step)) |
| 24 | `0x91b20` | sets the local kart's controls (engine calls 494–511); raised from the game client's tick inside the frame function, see [engine-calls.md](engine-calls.md#where-the-controls-are-set) |
| 46 | `0x3b2d0` | per-frame update while `0x621B88` is set (inferred: dedicated server, since the window title then reads "Dedicated Server") |

## Kart slots

The game module keeps karts in a static array (in `.data`):

- Base `0x6F8540`, 50 slots, 40,664 bytes (`0x9ED8`) each.
- Slot `i` starts at `0x6F8540 + i * 0x9ED8`.
- `0x5693A4` holds the index of the slot whose data goes to `RaceVehicleData`, or `-1` for none (inferred: the kart the player is driving or watching).
- `0x67AD10` is a 1-based slot index used when a run starts and stops (`0x11fcd0`), likely the local player's kart (inferred).

Fields observed in `0xf7390`, where the game module builds `RaceTrackPosition` and `RaceVehicleData` for plugins:

| Offset | Content |
| ------ | ------- |
| `0x0000` | slot in use (`int`, non-zero) |
| `0x0004` | handle of the kart's engine vehicle (engine calls 490, 494, …; read in `0x91b20`) |
| `0x000C` | race number (`int`) |
| `0x0194` | state (`int`), compared with `1` |
| `0x8588` | index of the kart's camera set, passed to engine calls 396 and 397 (`0x15fa60`, `0x15fa90`) |
| `0x8590` | flag, checked only while `0x66ECD0` is set |
| `0x85B8` | on track / active (`int`); karts with `0` are left out of `RaceTrackPosition` |
| `0x85BC` | orientation and position, 3×4 `float` matrix, row-major: the position is at `0x85C8`, `0x85D8`, `0x85E8` |
| `0x85FC`, `0x8614`, `0x8630`, `0x8634`, `0x8648`, `0x865C` | the six values copied into `RaceVehicleData` after race number and active flag; `0x8648` is multiplied by 60 into an `int` (inferred: engine speed in revolutions per second → RPM). What the other five are is not yet verified |
| `0x9ED0` | handle passed to `0x158820` when the names of all karts are listed |

## Engine-side vehicle state

The physics state of a vehicle lives in the engine, not in the kart slots. The game module reads it through engine calls; for `RunTelemetry` (`0x11f7c0`):

| Engine call | Engine function | Returns |
| ----------- | --------------- | ------- |
| 952 | `0x16f690` | the four values of the current telemetry tick: physics world (`0x66BF7C`), `0` (`0x66BF58`), vehicle handle (`0x66BF64`), and the vehicle's simulated time in 10 ms units (`0x66BF54`) |
| 490 | `0x1dd600` | copies a vehicle's setup into a 7,520-byte buffer (`0x1dc8a0`); `RunTelemetry` uses only its first `int` |
| 512 | `0x1de480` | fills a 5,716-byte struct; almost all of `RunTelemetry` comes from it (see [engine-calls.md](engine-calls.md#the-512-struct)) |
| 313, 315 | `0x1e5700`, `0x1e5770` | data from the track part of one of the three physics worlds (index `1`–`3`; worlds of 24,928 bytes at `0x95A0A0`, track part at world offset `0xCE8`) |

Vehicles are found by handle: `0x1e90b0` looks the handle up in the table at `0x95A090` (`0x1c0910`), and that entry again in a second table. A vehicle object is larger than 151 KB: `0x1dc8a0` reads up to offset `151,248`.

## Unknowns

- The meaning of most kart slot fields.
- The layout of the engine's vehicle object and of the 7,520-byte setup buffer.
- What the vehicle in physics world 3 is for.
- What `0x66ECD0` means: the code switches between two time sources and two `Draw` states on it.
