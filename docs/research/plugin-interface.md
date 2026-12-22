# Plugin interface

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (ida-mcp, Hex-Rays). The drawing was checked at runtime, see [Runtime check: drawing](#runtime-check-drawing), and so were the [input plugins](#input-plugins-dli); the callback data in [plugin-data.md](plugin-data.md).
- Second source: PiBoSo's public examples [`krp_example.c`](http://www.kartracing-pro.com/downloads/krp_example.c) (`.dlo`, interface version `9` and data version `6`, the ones `release14` asks for) and [`input_int.c`](http://www.kartracing-pro.com/downloads/input_int.c) (`.dli`, version `3`), fetched 2026-12-22. They give field names and units, but `release14` differs from the first in some callbacks; see [shipped-plugins.md](shipped-plugins.md#where-the-public-example-and-release14-differ).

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
- `Startup`'s return value sets the telemetry rate: `0` 100 Hz, `1` 50 Hz, `2` 20 Hz, `3` 10 Hz (see `RunTelemetry`). `-1` switches the plugin off: the game unloads it.
- `Startup` runs before `DrawInit`, `Draw`, `TrackCenterline` and `Spectate*` are resolved.

Then, still in `Plugins_LoadPlugin`:

1. `Plugins_PluginDrawInit` (`0x199ba0`) calls `DrawInit` if exported, and loads its sprites and fonts.
2. `Draw`, `TrackCenterline`, `SpectateVehicles`, `SpectateCameras` are resolved.
3. The 280-byte record is appended to `g_plugins` (`0x6219F8`, a heap array); `g_pluginCount` (`0x6219F0`) is incremented.

Plugins are called in load order.

### Loading a plugin later

`Plugins_LoadPlugin` can be called at any time on the main thread, and with a file outside the game's folder: `(path, "plugins", "krp", 6, address of 0x66D200)`. It returned `0`, `g_pluginCount` went up by one, and the plugin got its callbacks from then on, in the pit and in a replay (observed, 6 times). It is told nothing about what came before: no `EventInit`, `RunInit` or `RaceAddEntry` of the running session. The DLL's `Shutdown` came when the game closed.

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
| `SpectateVehicles` | 950 | `0x19b870` | `(int count, const Entry* karts, int current, int* select)`, returns `int` |
| `SpectateCameras` | 951 | `0x19b910` | `(int count, const char* names, int current, int* select)`, returns `int` |
| `Shutdown` | — | `0x19b190` | `()` |

- **`RunTelemetry`:** the game module passes a counter, and the engine calls a plugin only when `counter % divisor == 0`. The counter is the vehicle's simulated time in 10 ms units (engine call 952, see [engine-calls.md](engine-calls.md#physics-step)). The divisor comes from the plugin's telemetry rate: `1` → 2, `2` → 5, `3` → 10, else 1. That makes 50, 20, 10 or 100 calls per second of simulated time; PiBoSo's example names the same rates. `time` is in seconds: the game module divides a millisecond count by `1000.0` (`0x11fc83`). `pos` is the [track position](#track-position). Built in `0x11f7c0` (game event 4).
- **`RaceHoleshot`:** resolved at load, but engine call 943 is a default case of the engine dispatcher's switch, and no game module code issues it.
- **`SpectateVehicles`, `SpectateCameras`:** only the replay screen (`0xf7390`) calls them, every frame, see [below](#spectatevehicles-and-spectatecameras). The engine stops at the first plugin that returns `1` and returns `1` to the game module.
- **`Shutdown`:** `Plugins_Shutdown` (`0x19b190`) calls every plugin's `Shutdown`, frees its sprites and fonts (`0x199e10`), calls `FreeLibrary`, and empties `g_plugins`. Its only caller is `0x1aac60`, which runs at shutdown (`0x1aaeb0`) and in the frame function's reload step, which `release14` never takes. So a plugin is loaded once and shut down once; see [hook-points.md](hook-points.md#lifetime-and-threads).

### `RunTelemetry` data (176 bytes)

Built in `0x11f7c0` for the vehicle that raised game event 4. The engine (`0x1e8a30`) raises it for every simulated vehicle whose `0x37F9C` is not `0`, and nothing checks that it is the player's kart. The unmodified game sets the field only for the player's kart in world 1. If a script adds a kart with the field set, the data of both karts alternates (observed), see [spawning-karts.md](spawning-karts.md#telemetry).

Nearly every value comes from engine call 512 with index `2`: a 5,716-byte struct, called "512 struct" here (see [vehicle.md](vehicle.md#the-512-struct)). All fields are 4 bytes. The names and units agree with `SPluginsKartData_t` in PiBoSo's [`krp_example.c`](http://www.kartracing-pro.com/downloads/krp_example.c); what was also observed is in [shipped-plugins.md](shipped-plugins.md#what-they-settle).

| Offset | Content | Source |
| ------ | ------- | ------ |
| `0x00` | engine speed in RPM (`int`) | 512 struct `0xA4` × 60 |
| `0x04` | cylinder head temperature in °C (`float`); for an electric kart, the motor temperature | 512 struct `0xC4`; `0xC8` if the first `int` of engine call 490's buffer, the electric flag, is set |
| `0x08` | water temperature in °C (`float`) | 512 struct `0xCC` |
| `0x0C` | gear (`int`), `0` neutral | 512 struct `0xB8` |
| `0x10` | fuel in litres (`float`) | 512 struct `0xC0` |
| `0x14` | speed in m/s (`float`) | 512 struct `0x70` |
| `0x18`–`0x20` | position x, y, z in the world, in metres: a reference point on the chassis, not the centre of gravity | 512 struct `0x24`, `0x34`, `0x44`: the fourth column of a 3×4 matrix at `0x18` |
| `0x24`–`0x2C` | velocity x, y, z of the centre of gravity, in world axes, m/s | 512 struct `0x64`–`0x6C` |
| `0x30`–`0x38` | acceleration of the centre of gravity along the kart's axes (right, up, forward), in g, without gravity; the mean of the last 5 physics steps of 2 ms | 512 struct `0x13C0`–`0x13C8`: slot 2 of the [running averages](vehicle.md#running-averages-513) |
| `0x3C`–`0x5C` | rotation from kart to world, 3×3 `float`, row-major: the columns are the kart's right, up and forward directions | the matrix at 512 struct `0x18` |
| `0x60`–`0x68` | yaw, pitch, roll in degrees | from the matrix (`0x2c9310`): `atan2` and `asin` |
| `0x6C`–`0x74` | yaw, pitch and roll rate in degrees per second | 512 struct `0x78`, `0x74`, `0x7C`, × 57.2958 |
| `0x78` | angle of the steering wheel in degrees, negative to the left | 512 struct `0x5C`: the vehicle's steer value (−1…1) × the angle at full lock |
| `0x7C`–`0x88` | throttle, brake, front brake, clutch, `0` to `1`; clutch `0` is engaged | 512 struct `0x8C`–`0x98`. These come from other vehicle fields than the ones engine calls 495–498 set (inferred: the inputs after the engine's processing) |
| `0x8C`–`0x98` | speed of each wheel in m/s: front left, front right, rear left, rear right | 512 struct, per wheel (188 bytes from `0xF4`): angular speed at `+0x8C` × radius at `+0x94` |
| `0x9C`–`0xA8` | material under each wheel (`int`), same order | `0` without contact, else the surface + 1, but asphalt, both other asphalts and paint (surfaces `0`, `1`, `2`, `8`) all give `1`: `0x1de480` merges them. Table of the values: [track-files.md](track-files.md#surfaces). To tell the asphalts apart, use engine call 314 |
| `0xAC` | steering torque in Nm (`float`): the mean since the game's last read for this callback, see [input.md](input.md#from-the-tyres-to-the-force) | 512 struct `0x00` |

### `RaceTrackPosition` entry (24 bytes)

Built from the kart slots by the track screens (`0x121100`, `0x125380`) and the replay screen (`0xf7390`) (see [game-state.md](game-state.md)):

| Offset | Content |
| ------ | ------- |
| `0x00` | race number (`int`) |
| `0x04`, `0x08`, `0x0C` | position x, y, z (`float`) |
| `0x10` | yaw in degrees (`float`, `atan2` of the orientation) |
| `0x14` | [track position](#track-position) (`float`) |

### Track position

`RunTelemetry`'s `pos` and `RaceTrackPosition`'s `0x14` are a fraction of the lap from `0` to `1`, counted from the **start/finish line**, not from the start of the centre line (`0x11f88d`, `0xf7390`):

`(position on the centre line − start/finish line) ÷ track length`, plus `1` if negative

The line's position is the `float` at `0x5BC534`, in metres; for a replay from a file it comes from the file. `TrackCenterline` does not give it to a player who joins an event; see [shipped-plugins.md](shipped-plugins.md#the-lines-and-pos), also for the runtime check.

### `SpectateVehicles` and `SpectateCameras`

A plugin that returns `1` after writing an index to `*select` switches the kart or the camera that the replay screen shows (observed). With any other result the game ignores `*select` (observed: `0` with camera 5 filled in).

| Argument | `SpectateVehicles` | `SpectateCameras` |
| -------- | ------------------ | ----------------- |
| `count` | number of karts | number of cameras |
| second | array of 104-byte entries: race number (`int`), driver's name (`char[100]`) | the names, one after the other, each zero-terminated; the first is the automatic camera |
| `current` | index of the watched kart, `-1` for none | index of the camera |
| `select` | index to switch to, from `0` | index to switch to, from `0` |

Observed: engine calls 950 and 951 came in a replay with 1 kart and 13 camera names, the first `Auto`. A test plugin then answered once each:

- **Cameras:** answers `1`, `8` and `10` were the camera from then on (`0x56939C`); `99` became `12`, the last one.
- **Karts:** with a second kart in the list, the answer `1` switched to it and `0` back (`0x5693A4`). `5`, beyond the list, changed nothing. The second kart was a copy of the first kart's slot in memory, so a replay with real opponents was not covered.
- While no kart was watched (`0x5693A4` set to `-1` by the probe), `SpectateCameras` got only 2 names, `Auto` and `Free-Roam`, and the current camera `1` now meant the second. So look at `count` in every call. The game had set `0x5693A4` back to `0` within 0.3 s.

Answer once and return `0` otherwise, or the player can no longer choose. Details: [replays.md](replays.md#spectate-callbacks), and what each camera index means: [camera.md](camera.md#spectatecameras).

### `DrawInit`

`DrawInit(int* spriteCount, char** spriteNames, int* fontCount, char** fontNames)`, returns `0` for success.

- Names are one buffer of null-terminated strings, one after the other.
- Each name is a path relative to the `plugins` folder; sprites load through `0x2a8a20`, fonts through `0x2a41e0`.

### `Draw`

`Draw(int state, int* quadCount, void** quads, int* stringCount, void** strings)` fills two arrays that the engine then renders (`Plugins_Draw`, `0x19b370`): first every quad, then every string, plugin by plugin. The arrays must stay valid after `Draw` returns, until the engine has drawn them (derived: the engine reads them right after the call).

**Coordinates.** Both `x` and `y` run from `0` to `1`, from the top left corner; `y` grows downwards (`0x2a9e30` maps `x` to `2x − 1` and `y` to `1 − 2y`). This area has the aspect ratio set by `ratio` in `ui\ui.ui` (inside `ui.pkz`: `ratio 16:9`; default `4:3`, `0x266920`), and is centred on the screen: on a wider screen the engine scales `x` down and leaves bars left and right, on a narrower one it does the same with `y` (`0x2aa050`).

**Colour.** A `uint32` whose bytes are, in memory order, red, green, blue, alpha (`glColor4ubv`): `0xAABBGGRR` when written as a number. Alpha blends.

Quad (40 bytes):

| Offset | Content |
| ------ | ------- |
| `0x00` | four corners, `float[4][2]` (x, y), drawn as one OpenGL quad in this order |
| `0x20` | sprite (`int`): `0` draws an untextured quad, `1`..n a sprite from `DrawInit`; out of range is skipped |
| `0x24` | colour; for a sprite, it tints the sprite |

For a sprite (`0x2aa130`), the corners map to the image as: corner 0 top left, corner 1 bottom left, corner 2 bottom right, corner 3 top right.

String (124 bytes):

| Offset | Content |
| ------ | ------- |
| `0x00` | text, `char[100]` |
| `0x64` | position, `float[2]` (x, y): `y` is the top of the text |
| `0x6C` | font (`int`), `1`..n from `DrawInit`; out of range is skipped |
| `0x70` | size (`float`): the line height, as a fraction of the area's height |
| `0x74` | justification (`int`): `0` left, `1` centred, `2` right of `x`. The engine subtracts the text's width, or half of it, from `x` (`0x19b280`, width from `0x2a5370`). Other values are not drawn |
| `0x78` | colour |

`state`:

| Value | Sent from | Meaning |
| ----- | --------- | ------- |
| `0` | `0x121100` (`mtrack`), `0x125380` (`mtrackm`) | on track |
| `1` | `0xf7390` (`replay`), when `0x66ECD0` is set | watching live: the replay screen's `Live` button sets `0x66ECD0` (`0xf1a40`), and so does opening the screen in mode `3` (`0xf6d40`) |
| `2` | `0xf7390` (`replay`), otherwise | playing back a replay |

#### Runtime check: drawing

Runtime check (2026-12-21, `release14`; Steam's `kart.exe`). A test `.dlo` plugin loaded one sprite (a 64×64 TGA with a red, green, blue and white quarter) and the game's own font `data.fnt` (copied from `ui.pkz`) in `DrawInit`. In `Draw` it drew a frame along the edges of `0`..`1`, two colour tests, the sprite with corners in the order top left, bottom left, bottom right, top right, text with each justification, and a text of size `0.05` between two lines `0.05` apart. The player drove a test session and opened a replay, on a 3440×1440 screen, and took a screenshot of each.

Observed:

- The frame spanned the full height and 2,560 of the 3,440 pixels, centred: the 16:9 area.
- `0xFF0000FF` drew opaque red, `0x7F0000FF` half-transparent red: bytes red, green, blue, alpha.
- The sprite showed upright, red at the top left: the corner mapping above holds.
- Each text hung below its `y` line. Left-justified text began at `x`, centred text was centred on it, right-justified text ended at it.
- The text of size `0.05` filled the space between its two lines: the size is the line height.
- `state` was `0` on track and `2` in the replay (logged and drawn). `1` did not come: the replay was not switched to live.
- In the replay, the game's own panels covered the plugin's drawing: the engine draws the game's interface after the plugins.

## Input plugins (`.dli`)

A second plugin type supplies game controllers. PiBoSo publishes its structs in [`input_int.c`](http://www.kartracing-pro.com/downloads/input_int.c), for version `3`, without rumble; they match the offsets below. The game ships one, `plugins\xinput64.dli`. The game module's init (game event 0, `0x11d400`) calls engine call 687 (`0x2f2bf0`) with `"plugins"`, which loads every `plugins\*.dli`. A script can call 687 again with another folder, at any time (observed). What the game does with the controllers, and how to bind them: [input.md](input.md).

### Exports

Each file goes through `0x2f29f0`, which unloads it when a check fails:

| Export | Required | Called |
| ------ | -------- | ------ |
| `int Version()` | yes | at load; must return `3` or `4` |
| `int Startup()` | yes | at load; must return `0` |
| `void Shutdown()` | yes | when the game closes (`0x2f2cc0`), before `FreeLibrary` |
| `int GetNumControllers()` | yes | at load and every 2,000 ms |
| `int GetControllerInfo(int index, void* info)` | yes | after it, once per controller; fills 208 bytes. The result is ignored |
| `int GetControllerData(int id, void* data)` | yes | every frame for every known controller; fills 68 bytes. The result is ignored |
| `void Update()` | no | every frame, before the others |
| `void Reset()` | no | when the game starts to listen for a binding (engine call 732) |
| `void SetControllerRumble(int id, float motor0, float motor1)` | no | only looked up when `Version` returns `4`; 30 times per second while rumble is on, and once with `0, 0` when it goes off |

- `id` is the `int` at `0x8C` of the info.
- The engine clears neither buffer: a field the plugin does not write keeps what was there. `info` is not cleared at all, so fill all 208 bytes.
- The engine keeps each plugin in a 72-byte record at `0x65C380` (module handle, then the eight function pointers in the order `Startup`, `Shutdown`, `Update`, `Reset`, `GetNumControllers`, `GetControllerInfo`, `GetControllerData`, `SetControllerRumble`). The count is at `0x654B74`. The controllers start at `0x65C4F0`, right after the fifth record, and nothing checks the count: a sixth plugin would overwrite them (derived).

### Info (208 bytes)

| Offset | Content |
| ------ | ------- |
| `0x00` | type name, `char[100]`: matched, ignoring case, with `controller/name` … `name4` in `controllers\*.cfg` |
| `0x64` | unique id (UUID), `char[37]` and 3 bytes of padding: identifies the controller and is stored in the player's bindings. At most 36 characters and no space, because `controls.txt` is read with `%36s`. `xinput64.dli` uses a fixed GUID text per slot |
| `0x8C` | id (`int`), passed back to `GetControllerData` and `SetControllerRumble` |
| `0x90` | number of axes (`int8`), up to 6 |
| `0x92` | six axes, each three `int16`: minimum, maximum, center |
| `0xB6` | number of sliders (`int8`), up to 6 |
| `0xB8` | maximum of each of the six sliders (`int16`) |
| `0xC4` | number of buttons (`int8`), up to 32 |
| `0xC5` | number of POV hats (`int8`), up to 2 |
| `0xC6` | number of dials (`int8`), up to 8 |
| `0xC7` | maximum of each of the eight dials (`int8`) |

### Data (68 bytes)

| Offset | Content |
| ------ | ------- |
| `0x00` | six axes (`int16`) |
| `0x0C` | six sliders (`int16`) |
| `0x18` | 32 buttons, one byte each, non-zero is pressed |
| `0x38` | two POV hats (`uint16`): `0` for centered, else angle in hundredths of a degree + 1 |
| `0x3C` | eight dials (`int8`) |

### Controllers

- There is room for 16, with a 1,592-byte record each at `0x65C4F0`; the count is at `0x654B68`.
- A controller is known by its unique id. When one of the scans every 2,000 ms finds a new one, the engine looks up all bindings again. The scan inside 687 does not, so a binding stored for that controller stays dead; see [input.md](input.md#stored-bindings) (observed).
- A controller that is no longer reported stays: its record's first `int` goes to `0`, but the engine goes on asking for its data, and its bindings keep working (observed). So when a device is gone, write the resting state into `data`. `xinput64.dli` does not: its `GetControllerData` returns `1` and leaves the last state (derived: a pad that loses its connection while the trigger is pressed keeps the throttle open).

| Offset | Content of the record |
| ------ | --------------------- |
| `0x00` | reported by the last scan |
| `0x04` | index of its plugin |
| `0x08` | the info |
| `0xD8` | the data |
| `0x11C` | the data before the player was asked for a binding |
| `0x160` | nothing changed since the last frame |
| `0x19A` | display name, from the controller profile; empty without one |
| `0x1FE`, `0x276`, `0x2EE`, `0x56E`, `0x598` | names of axes, sliders, buttons, hats and dials, 20 bytes each |

- 732 reads the data again with the plugin's index in place of the controller's (`0x2f4fa0`). That is a bug of the engine. It runs only for a plugin that exports `Reset`, and only shows when the two indices differ: listening for a binding may then compare with the wrong state (derived).

### Rumble

- `motor0` and `motor1` are the two strengths of engine call 744, as means over the time since the last call. The engine does not say which motor is the slow, strong one: that is up to the plugin.
- The game never starts rumble, and `xinput64.dli` returns version `3` and has no `SetControllerRumble`. So rumble takes a `.dli` that has it, and a script that calls 743 and 744; see [input.md](input.md#rumble).

### The shipped `xinput64.dli`

Up to four pads, `XInput 1` … `XInput 4`, read with `XInputGetState` in `Update`:

| Input | Content |
| ----- | ------- |
| axes 1–4 | left stick x, y, right stick x, y; −32768…32767 |
| sliders 1, 2 | left and right trigger, 0…255 |
| buttons 1–10 | Start, Back, left stick, right stick, left shoulder, right shoulder, A, B, X, Y |
| hat 1 | directional pad |

### Runtime check: input plugin

Runtime check (2026-12-22, `release14`). A test `.dli` with one virtual controller was loaded with 687 from a folder outside the game, and its axis and slider were bound to steering and throttle with 735. The kart drove off with the values the plugin gave; the engine's copy of the data held every field at the offsets above; `SetControllerRumble` got the strengths sent with 744. Details: [input.md](input.md#runtime-checks). A second test `.dli` with two controllers gave the same results. Not covered: binding it by hand in the game's menu, and a controller with real motors.

## Unknowns

- Some fields of the callback structs: see the unknowns in [plugin-data.md](plugin-data.md).
- `SpectateVehicles` in a replay with several real karts: only a copied slot was tried.
