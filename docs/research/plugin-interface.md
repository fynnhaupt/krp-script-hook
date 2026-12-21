# Plugin interface

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays). Nothing here was observed at runtime.

Kart Racing Pro loads plugins itself: DLLs with the extension `.dlo` from the `plugins` folder next to `kart.exe`. A plugin exports C functions by name; the game resolves them with `GetProcAddress` and calls them on game events. This is the natural entry point for the hook: no injection is needed.

The functions named `Plugins_*` below carry these names in the IDA database.

## Discovery and loading

The game module's init (game event 0, `0x11d400`) calls engine call 924 with `("plugins", "krp", 6, <user data folder>)`. The engine handles it in `Plugins_LoadPlugins` (`0x19a470`):

1. Builds `plugins\*.dlo` and walks it with `_findfirst64i32` / `_findnext64i32`, in file system order.
2. Calls `Plugins_LoadPlugin` (`0x199f10`) for each file.

`Plugins_LoadPlugin` rejects the plugin and calls `FreeLibrary` when any of these fail, in this order:

| Step | Check |
| ---- | ----- |
| 1 | `LoadLibraryA(path)` succeeds |
| 2 | `GetInterfaceVersion` exported, returns `9` |
| 3 | `GetModID` exported, returns `"krp"` (`strcmp`) |
| 4 | `GetModDataVersion` exported, returns `6` |
| 5 | `Startup` and `Shutdown` exported |
| 6 | `Startup(char* userDataFolder)` returns anything but `-1` |

Every other export is optional; a missing one is a null pointer, and the engine skips the plugin for that callback.

- `Startup`'s argument is the global at `0x66D200`, the user data folder: the game builds `%sprofiles\%s\profile.ini` and `%sexports` from it.
- `Startup`'s return value sets the telemetry rate (see `RunTelemetry`): `1`, `2`, `3`, else (`0`).
- `Startup` runs before `DrawInit`, `Draw`, `TrackCenterline` and `Spectate*` are resolved.

Then, still in `Plugins_LoadPlugin`:

1. `Plugins_PluginDrawInit` (`0x199ba0`) calls `DrawInit` if exported, and loads its sprites and fonts.
2. `Draw`, `TrackCenterline`, `SpectateVehicles`, `SpectateCameras` are resolved.
3. The 280-byte record is appended to `g_plugins` (`0x6219F8`, a heap array); `g_pluginCount` (`0x6219F0`) is incremented.

Plugins are called in load order.

## Plugin record (280 bytes)

| Offset | Content |
| ------ | ------- |
| `0x00` | `HMODULE` |
| `0x08` | telemetry rate (`int`, from `Startup`'s return value) |
| `0x10`–`0xD0` | `Startup`, `Shutdown`, `EventInit`, `EventDeinit`, `RunInit`, `RunDeinit`, `RunStart`, `RunStop`, `RunLap`, `RunSplit`, `RunTelemetry`, `RaceEvent`, `RaceDeinit`, `RaceAddEntry`, `RaceRemoveEntry`, `RaceSession`, `RaceSessionState`, `RaceLap`, `RaceSplit`, `RaceSpeed`, `RaceHoleshot`, `RaceCommunication`, `RaceClassification`, `RaceTrackPosition`, `RaceVehicleData` (8 bytes each, in this order) |
| `0xD8` | `Draw` |
| `0xE0` | `TrackCenterline` |
| `0xE8` | `SpectateVehicles` |
| `0xF0` | `SpectateCameras` |
| `0xF8` | sprite count (`int`) |
| `0x100` | sprite handles (`int*`) |
| `0x108` | font count (`int`) |
| `0x110` | font handles (`int*`) |

## Callbacks

The game module triggers each callback through an engine call (see [game-state.md](game-state.md)); the engine forwards it to every plugin that exports it. Which game events and screens send which callback: [game-events.md](game-events.md). Sizes are the immediates the game module passes. The struct layouts behind them: [plugin-data.md](plugin-data.md), except `RunTelemetry`, `RaceTrackPosition` and `Draw`, which are below.

| Export | Engine call | Engine function | Arguments the plugin receives |
| ------ | ----------- | ---------- | ----------------------------- |
| `EventInit` | 925 | `0x19a5b0` | `(void* data, int size)`, size `0x2EC` (748) |
| `EventDeinit` | 926 | `0x19a630` | `()` |
| `RunInit` | 927 | `0x19a6a0` | `(void* data, int size)`, size `0x78` (120) |
| `RunDeinit` | 928 | `0x19a720` | `()` |
| `RunStart` | 929 | `0x19a790` | `()` |
| `RunStop` | 930 | `0x19a800` | `()` |
| `RunLap` | 931 | `0x19a870` | `(void* data, int size)`, size `0x10` (16) |
| `RunSplit` | 932 | `0x19a8f0` | `(void* data, int size)`, size `0xC` (12) |
| `RunTelemetry` | 933 | `0x19a970` | `(void* data, int size, float time, float pos)`, size `0xB0` (176) |
| `RaceEvent` | 934 | `0x19aa70` | `(void* data, int size)`, size `0xD0` (208) |
| `RaceDeinit` | 935 | `0x19aaf0` | `()` |
| `RaceAddEntry` | 936 | `0x19ab60` | `(void* data, int size)`, size `0x1A0` (416) |
| `RaceRemoveEntry` | 937 | `0x19abe0` | `(void* data, int size)`, size `4` |
| `RaceSession` | 938 | `0x19ac60` | `(void* data, int size)`, size `0x1BC` (444) |
| `RaceSessionState` | 939 | `0x19ace0` | `(void* data, int size)`, size `0x10` (16) |
| `RaceLap` | 940 | `0x19ad60` | `(void* data, int size)`, size `0x28` (40) |
| `RaceSplit` | 941 | `0x19ade0` | `(void* data, int size)`, size `0x18` (24) |
| `RaceSpeed` | 942 | `0x19ae60` | `(void* data, int size)`, size `0x14` (20) |
| `RaceHoleshot` | 943 | `0x19aee0` | never called (see below) |
| `RaceCommunication` | 944 | `0x19af60` | `(void* data, int size)`, size `0x28` (40) |
| `RaceClassification` | 945 | `0x19afe0` | `(void* data, int size, void* entries, int entrySize)`, sizes `0x14` (20) and `0x28` (40) |
| `RaceTrackPosition` | 946 | `0x19b080` | `(int count, void* entries, int entrySize)`, entry size `0x18` (24) |
| `RaceVehicleData` | 947 | `0x19b110` | `(void* data, int size)`, size `0x20` (32) |
| `Draw` | 948 | `0x19b370` | `(int state, int* quadCount, void** quads, int* stringCount, void** strings)` |
| `TrackCenterline` | 949 | `0x19b7e0` | `(int segmentCount, void* segments, void* raceData)` |
| `SpectateVehicles` | 950 | `0x19b870` | `(int, void*, int, void*)`, returns `int` |
| `SpectateCameras` | 951 | `0x19b910` | `(int, void*, int, void*)`, returns `int` |
| `Shutdown` | — | `0x19b190` | `()` |

- **`RunTelemetry`:** the game module passes a counter, and the engine calls a plugin only when `counter % divisor == 0`. The counter is the vehicle's simulated time in 10 ms units (engine call 952, see [engine-calls.md](engine-calls.md#physics-step)). The divisor comes from the plugin's telemetry rate: `1` → 2, `2` → 5, `3` → 10, else 1. That makes 50, 20, 10 or 100 calls per second of simulated time (derived). `time` is in seconds: the game module divides a millisecond count by `1000.0` (`0x11fc83`). Built in `0x11f7c0` (game event 4).
- **`RaceHoleshot`:** resolved at load, but engine call 943 is a default case of the engine dispatcher's switch, and no game module code issues it.
- **`SpectateVehicles`, `SpectateCameras`:** the engine stops at the first plugin that returns `1` and returns `1` to the game module.
- **`Shutdown`:** `Plugins_Shutdown` (`0x19b190`) calls every plugin's `Shutdown`, frees its sprites and fonts (`0x199e10`), calls `FreeLibrary`, and empties `g_plugins`. Observed caller: `0x1aac60`, from the frame function `0x1aac80` when the game module is reloaded; the game module's init then loads the plugins again. Other callers are not yet checked.

### `RunTelemetry` data (176 bytes)

Built in `0x11f7c0` for the vehicle of the local kart. Nearly every value comes from engine call 512 with index `2`: a 5,716-byte struct, called "512 struct" here (see [engine-calls.md](engine-calls.md)). All fields are 4 bytes. The names are read from the code's conversions and from the order; they are not taken from a header (inferred).

| Offset | Content | Source |
| ------ | ------- | ------ |
| `0x00` | engine speed in RPM (`int`) | 512 struct `0xA4` × 60 |
| `0x04` | a temperature (`float`) | 512 struct `0xC8` or `0xC4`, chosen by the first `int` of engine call 490's buffer |
| `0x08` | a second temperature (`float`) | 512 struct `0xCC` |
| `0x0C` | gear (`int`) | 512 struct `0xB8` |
| `0x10` | fuel (`float`) | 512 struct `0xC0` |
| `0x14` | speed (`float`) | 512 struct `0x70` |
| `0x18`–`0x20` | position x, y, z | 512 struct `0x24`, `0x34`, `0x44`: the fourth column of a 3×4 matrix at `0x18` |
| `0x24`–`0x2C` | velocity x, y, z | 512 struct `0x64`–`0x6C` |
| `0x30`–`0x38` | acceleration x, y, z | 512 struct `0x13C0`–`0x13C8` |
| `0x3C`–`0x5C` | orientation, 3×3 `float`, row-major | the matrix at 512 struct `0x18` |
| `0x60`–`0x68` | yaw, pitch, roll in degrees | from the matrix (`0x2c9310`): `atan2` and `asin` |
| `0x6C`–`0x74` | yaw, pitch and roll rate in degrees per second | 512 struct `0x78`, `0x74`, `0x7C`, × 57.2958 |
| `0x78` | steering | 512 struct `0x5C`: the vehicle's steer value × a factor from a table |
| `0x7C`–`0x88` | throttle, brake, front brake, clutch | 512 struct `0x8C`–`0x98`. These come from other vehicle fields than the ones engine calls 495–498 set (inferred: the inputs after the engine's processing) |
| `0x8C`–`0x98` | speed of each of the four wheels | 512 struct, per wheel (188 bytes from `0xF4`): angular speed at `+0x8C` × radius at `+0x94` |
| `0x9C`–`0xA8` | material under each wheel (`int`) | `0` for none, else the wheel's material index + 1 |
| `0xAC` | 512 struct `0x00` (inferred: steering torque) | |

### `RaceTrackPosition` entry (24 bytes)

Built in `0xf7390` from the kart slots (see [game-state.md](game-state.md)):

| Offset | Content |
| ------ | ------- |
| `0x00` | race number (`int`) |
| `0x04`, `0x08`, `0x0C` | position x, y, z (`float`) |
| `0x10` | yaw in degrees (`float`, `atan2` of the orientation) |
| `0x14` | track position as a fraction of the lap (`float`) |

### `DrawInit`

`DrawInit(int* spriteCount, char** spriteNames, int* fontCount, char** fontNames)`, returns `0` for success.

- Names are one buffer of null-terminated strings, one after the other.
- Each name is a path relative to the `plugins` folder; sprites load through `0x2a8a20`, fonts through `0x2a41e0`.

### `Draw`

`Draw` fills two arrays that the engine then renders.

Quad (40 bytes):

| Offset | Content |
| ------ | ------- |
| `0x00` | four corners, `float[4][2]` (inferred from the 32 bytes before the sprite index) |
| `0x20` | sprite (`int`): `0` draws an untextured quad, `1`..n a sprite from `DrawInit`; out of range is skipped |
| `0x24` | color (`uint32`) |

String (124 bytes):

| Offset | Content |
| ------ | ------- |
| `0x00` | text, `char[100]` (inferred: first field, 100 bytes before the next one) |
| `0x64` | position, `float[2]` (inferred) |
| `0x6C` | font (`int`), `1`..n from `DrawInit`; out of range is skipped |
| `0x70` | size (`float`, inferred) |
| `0x74` | justification (`int`) |
| `0x78` | color (`uint32`) |

`state`: the game module passes `1` or `2` from `0xf7390`, depending on the global `0x66ECD0`; other call sites (`0x121100`, `0x125380`) not yet checked. What the values mean is unknown.

## Input plugins (`.dli`)

A second plugin type supplies game controllers. The game ships one, `plugins\xinput64.dli`. The game module's init (game event 0, `0x11d400`) calls engine call 687 (`0x2f2bf0`) with `"plugins"`, which loads every `plugins\*.dli`; each goes through `0x2f29f0`:

1. `LoadLibraryA`.
2. `Version()` must return `3` or `4`.
3. Required exports: `Startup`, `Shutdown`, `GetNumControllers`, `GetControllerInfo`, `GetControllerData`. Optional: `Update`, `Reset`, and with version `4`, `SetControllerRumble`.
4. `Startup()`, called with no arguments, must return `0`; otherwise the DLL is unloaded.

The engine keeps each plugin in a 72-byte record at `0x65C380` (module handle, then the eight function pointers); the count is at `0x654B74`.

From the input update (`0x2f90a0` → `0x2f1b90`, every frame, with the elapsed milliseconds):

- `Update()` of every plugin, every frame.
- Every 2,000 ms, a controller scan: for each plugin `GetNumControllers()`, then `GetControllerInfo(i, info)` for each of its controllers. A controller whose name is new is added, up to 16 in all.
- `GetControllerData(id, data)` for every known controller, every frame. `id` is the `int` the plugin put at `info + 0x8C`.

Each controller has a 1,592-byte record at `0x65C4F0`: present flag, plugin index, the 208-byte info, then the data.

Info (208 bytes), the fields the engine reads:

| Offset | Content |
| ------ | ------- |
| `0x64` | name (string); controllers are matched by it |
| `0x8C` | controller id (`int`), passed back to `GetControllerData` and `SetControllerRumble` |
| `0x92` | six axes, each three `int16`: minimum, maximum, center (inferred from how the engine computes the deflection) |
| `0xB8` | six sliders, the range of each (`int16`) |

Data, the fields the engine reads:

| Offset | Content |
| ------ | ------- |
| `0x00` | six axes (`int16`) |
| `0x0C` | six sliders (`int16`) |
| `0x18` | 32 buttons, one byte each, non-zero is pressed |
| `0x38` | two POV hats (`uint16`): `0` for centered, else angle in hundredths of a degree + 1 |
| `0x3C`–`0x43` | three more values (`int16`, `int32`, `int16`), copied as they are; meaning not known |

Other calls:

- `SetControllerRumble(id, …)` through `0x2f2d50`, from `0x2ef3b0` and `0x2f0c10`. Only the first argument was decoded.
- `Reset()` through `0x2f4fa0` (engine call 732), which then reads every controller's data again.
- `Shutdown()` of every plugin, then `FreeLibrary`, in `0x2f2cc0`.

What this offers the hook (derived): a `.dli` can present a virtual controller that the player binds in the game's controls menu like any other. Scripts could then drive through the game's normal input path, with no patch and no engine call interception. Not tried.

## Unknowns

- Some fields of the callback structs: see the unknowns in [plugin-data.md](plugin-data.md).
- When the callbacks are sent: traced for most of them in [game-events.md](game-events.md), but not yet checked at runtime.
- For `.dli` input plugins: the full info and data structs, and the rumble arguments.
