# Profile and config files

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of an IDA Pro export (Hex-Rays pseudocode and disassembly), the game's own files, and two [runtime checks](#runtime-check).

Which settings the game has, where they are stored, which global variable holds each one, and which can be changed while the game runs. Read from the code unless marked "inferred" or "observed". Command line options, Steam and failed starts are in [launch.md](launch.md).

## What a script can do with it

- **Read any setting** from its global variable, without opening a file.
- **Change many settings live** by writing the global: field of view, seat and camera options, units, HUD, driving aids, input options, FPS display, draw distance. See the "live" column in [profile.ini](#profileini).
- **Change the graphics settings live**: write the `[gfx]` globals, then call `0x10d7f0()` on the main thread (observed with the window size, texture size and shaders).
- **Limit the frame rate live**: write milliseconds per frame to `0x622488` (observed).
- **Keep its own settings** with the game's ini functions, engine calls 38 to 43. See [Ini files](#ini-files).
- **Take its own command line values**: `-set <name> <value>`, read with engine call 3 (observed). See [launch.md](launch.md#command-line).
- **Show the game's debug overlay** by writing two globals (observed). See [`[debug]`](#globalini).

A change to a global lasts until the game ends. It can still end up in `profile.ini`: the options screen copies the globals when it opens and writes all of its keys when the player confirms any change, also the ones a script changed (observed); `showfps` is always written at the end. So put the player's values back when the script is done. To make a change permanent, write the file as well as the global, or the options screen writes the old value back.

### A value only while the picture is made

The settings of the view and the HUD are read only while the open track screen makes its picture, `mtrack` or `mtrackm` in their event 5. That begins with engine call 164 and ends before 948, which lets the plugins draw. The options, leaving the track and closing the game, which save, all come at other times of the [frame](frame-order.md). So a hook can put a script's value there at 164 and the player's back at 948, and nothing has to be done when a script crashes or the game closes (observed 2026-12-23, `release14`: with ten values held, `profile.ini` was written but unchanged after leaving the track, after opening the options and saving them, after closing the game, and after a crash of the script; the settings themselves had the player's values right after the crash).

Engine call 164 also comes while a track opens, and the settings of the view are loaded after it. A value put there then would last. So do it only in a frame that began with the track screen open.

## Files

The user data folder is `Documents\PiBoSo\Kart Racing Pro\` when `[windows] compatibility` in `core.ini` is not `0` (`0x1a8540`). The shipped `core.ini` sets it to `1`. Without it, the folder is the game folder.

| Global | Content |
| ------ | ------- |
| `0x66D200` | user data folder, with a trailing `\` (also engine call 0) |
| `0x66D304`, `0x66D408` | mods folder, cache folder |
| `0x66DA30` | folder name of the profile in use |
| `0x66D9E9` | the profile's name, `[info] name` |
| `0x66D514` | nickname, from `global.ini` |
| `0x66D578` | Steam name (engine call 10) |
| `0x66D9E0` | GUID, 9 bytes (engine call 9) |

The name others see online is the nickname, else the Steam name, else the profile's name, cut to 31 characters (`0x842d0`).

| File | Folder | Read | Written |
| ---- | ------ | ---- | ------- |
| `core.ini` | game | once, engine init `0x1a8e00` | never |
| `kart.ini` | game | at the start, `0x11d400` | never |
| `testing.ini` | game | with `-testing`, see [launch.md](launch.md#test-session) | never |
| `global.ini` | user data | at the start, `0x11d400` | at the end of a normal start; when leaving the profiles screen |
| `profile.ini` | `profiles\<profile>` | at the start and on a profile change, `0x11b3c0`; some keys by the screens that use them | options screen; each screen for its own keys; at the end |
| `profile.ini.bak` | `profiles\<profile>` | when `profile.ini` has no `name` | on every load of a good `profile.ini` |
| `controls.txt`, `calib.txt` | `profiles\<profile>` | at the start and on a profile change | options screen |
| `records.ini` | `profiles\<profile>` | best laps screen `0xb94e0` | leaving a test session |
| `trainers\<track>_<kart>.trn` | `profiles\<profile>` | at the start of a test session | leaving a test session with a new best lap (`0x36810`), see [replays.md](replays.md#trainers) |
| `cockpit\<kart>.ini` | `profiles\<profile>` | entering the track, `0x250c0` | leaving the track, `0x26050`: `[<dash>] screen`, the page the dash shows |
| `setups\<…>\<…>\default.ini` | `profiles\<profile>` | loading setups | `0xccba0`: `[setup]` with `testing`, `qualify`, `race`, `wet_testing`, `wet_qualify`, `wet_race` |
| `usage.ini` | cache | at the start | at the end, see [usage.ini](#usageini) |
| `exports\*.csv` | user data | never | at the end of a race weekend's sessions, with `[export] auto` |
| `exports\*.html` | user data | never | by the game's export dialog (`0x41b00`), see [result-exports.md](result-exports.md#html-writers) |
| `server.ini` | game | dedicated server only | never |

There is no file with driving statistics or career progress. Only the best laps are kept, in `records.ini` and as trainers.

## Ini files

All `.ini` files go through the same functions, which a script can call through the engine dispatcher (observed):

| Engine call | Function | Arguments |
| ----------- | -------- | --------- |
| 38 | `0x2e7d80` | `(file, section, key, out, size)`: a string. **The fifth argument is required**: without it the game reads a random size and can crash (observed). At most 299 characters |
| 39 | `0x2e80e0` | `(file, section, key, int *out)` |
| 40 | `0x2e8030` | `(file, section, key, float *out)`, with a decimal point in any language |
| 41 | `0x2e8150` | `(file, section, key, text)` |
| 42 | `0x2e8770` | `(file, section, key, int)` |
| 43 | `0x2e87f0` | `(file, section, key, double)`, written as `%f` |

- They return `0` on success. If the file or the key is missing, a read returns `1` and leaves `out` alone, which is how the game keeps its defaults.
- **Reads also find files inside the game's `.pkz` archives**, by their path in the game folder, such as `karts\c_kf1\c_kf1.ini` (observed). A loose file comes first.
- Sections and keys ignore case. Only the first section with a name counts, and in it the first line with the key (observed).
- `;` starts a comment anywhere in a line, so a value cannot contain one. Lines longer than 300 characters are cut.
- The string read fills the rest of the buffer with zeros, so a `size` larger than the buffer always overwrites memory, however short the text.
- Every read opens and parses the file again. Every write reads the whole file and writes it anew, one key at a time. Neither belongs in a per-frame function.
- **A write tidies up the whole file** (observed). It keeps all keys and moves a comment behind a value to column 60. It deletes lines that hold only a comment, comments behind a section name, and lines without `=`; blank lines go, and one is put before each section. A new key goes to the end of its section, a new section to the end of the file, and a missing file is created.
- Writing is not atomic: a crash during it can lose the file. `profile.ini.bak` is the game's answer to that.

## profile.ini

`0x11b3c0` loads it. If `[info] name` is missing, it copies `profile.ini.bak` over the file, provided that one has a name. If neither has, it returns `1`, and game event 0 creates the profile `unnamedProfile`. A new profile's folder is its name with spaces and dots replaced by `_` (`0xe4300`).

Strings are cut to 31 characters, `controller_profile` to 99 and the chat texts to 39.

In the tables, "live" says whether writing the global has an effect at once:

- **yes**: read every frame, or each time it is used.
- **apply**: only after a call, named above the table.
- **no**: read when something is loaded or a screen opens.

"File only" marks keys no screen offers; the game never writes them.

The race screen (`mtrackm`) and the test session (`mtrack`) have callbacks of their own, `0x125380` and `0x121100`. "Race only" marks keys that only the first one reads.

### `[info]` and what the player drives

| Section, key | Type | Default | Global | Meaning |
| ------------ | ---- | ------- | ------ | ------- |
| `[info] name` | string | | `0x66D9E9` | profile name |
| `[info] race_number` | int | `2` | `0x66DA0C` | |
| `[info] suit_name` | string | empty | `0x66DA10` | name on the suit |
| `[info] kartid` | string | first kart | `0x66DC90` | kart in use |
| `[info] suit_paint` | string | empty | `0x66DD74` | |
| `[info] suit_font` | string | empty | `0x66DD94` | |
| `[info] dash` | string | first dash | `0x66DDB4` | |
| `[bodywork] <kart>` | string | from the kart | `0x66DCB0` | |
| `[paint] <kart>` | string | from the kart | `0x66DCD0` | |
| `[plate_background] <kart>` | int | `1` | `0x66DCF0` | |
| `[intake] <kart>` | string | | `0x66DCF4` | |
| `[intake_paint] <intake>` | string | | `0x66DD14` | |
| `[helmet] <driver type>` | string | | `0x66DD34` | |
| `[helmet_paint] <helmet>` | string | | `0x66DD54` | |
| `[dash_paint] <dash>` | string | | `0x66DDD4` | |
| `[category] <category>` | string | | | the last kart picked in a category (`0xbaf10`, `0xbb860`) |

The key of most of these is the id of the part they belong to, so the file remembers a choice per kart. The globals hold only the current kart's. They are read when a session starts and when the player joins a server (`0x842d0`), so a change does not show on a kart that is already loaded; [live-swaps.md](live-swaps.md) shows how a script swaps the parts of a loaded kart. The kart selection screens write the file.

### `[input]`

Live: yes. Read every frame in `0x91b20` (game event 24), the LED keys in the HUD callbacks `0x121100` and `0x125380`.

| Key | Type | Default | Global | Meaning |
| --- | ---- | ------- | ------ | ------- |
| `controller_profile` | string | empty | `0x66DB34` | used on load only (`0x11cd40`) |
| `gearbox_preload` | int | `0` | `0x66DB98` | `1`: a shift input holds the shifter (engine call 501) instead of shifting once (499, 500). Observed |
| `brakebias_direct` | int | `0` | `0x66DB9C` | `1`: the input is the brake bias; `0`: it moves it by 0.2 per second |
| `radiatorcover_direct` | int | `0` | `0x66DBA0` | the same for the radiator cover |
| `driver_tracking` | int | `0` | `0x66DBA4` | `1`: tuck by moving the head, with a tracking device |
| `wheelrotation_enable` | int | `0` | `0x66DBA8` | `1`: scale the steering by `wheelrotation_angle` over the kart's own steering angle (inferred) |
| `wheelrotation_angle` | int | `360` | `0x66DBAC` | degrees the player's wheel turns |
| `speedsensitivity` | int | `0` | `0x66DBB0` | `1`: less steering with speed: all of it up to 4 m/s, falling to 40 % at 4 + 28 × (2 − scale) m/s |
| `speedsensitivity_scale` | float | `1.0` | `0x66DBB4` | the options screen shows it in percent |
| `steeringwheelleds` | int | `0` | `0x66DBB8` | file only |
| `steeringwheelleds_range` | float | `1200.0` | `0x66DBBC` | how many rpm before the maximum the LEDs start; file only |

When the game finds a controller profile that fits, or the one named in `controller_profile`, it takes both `speedsensitivity` values from there and not from `profile.ini` (`0x11cd40`).

### `[gfx]`

Live: apply with `0x10d7f0()`, which takes no arguments and applies the whole section from the globals. It is the game's own way back when the player rejects a new graphics mode. It makes three engine calls: 67 (`0x26b7d0`, quality), 61 (`0x1ab070`, mode) and 62 (display ratio). The mode changes at the end of the frame, and the game loads its textures again (`0x1aaf60`); without the call, a new texture size does nothing (observed). `drawdistance` needs no call.

| Key | Type | Default | Global | Meaning |
| --- | ---- | ------- | ------ | ------- |
| `x`, `y` | int | `800`, `600` | `0x66DDF4`, `0x66DDF8` | width and height, not a position. `0`: the desktop's (inferred) |
| `bpp` | int | `32` | `0x66DDFC` | |
| `fullscreen` | int | `1` | `0x66DE00` | `0` window, `1` full screen, `2` borderless |
| `refresh` | int | `0` | `0x66DE04` | Hz; `0` the default |
| `multisample` | int | `0` | `0x66DE08` | `0`, `2`, `4`, `8`, `16` |
| `vsync` | int | `0` | `0x66DE0C` | |
| `display_ratio` | int | `0` | `0x66DE10` | `0` from the resolution, `1` 4:3, `2` 16:9, `3` 15:9, `4` 16:10, `5` 5:4. No effect in a window (`0x26be70`; observed) |
| `texturesize` | int | `0` | `0x66DE14` | `0` high, `40` medium, `80` low |
| `texturefilter` | int | `1` | `0x66DE18` | `0` bilinear, `1` trilinear |
| `anisotropic` | int | `3` | `0x66DE1C` | as a power of two: `3` is 8x |
| `drawdistance` | float | `1000.0` | `0x66DE20` | the screen offers `500`, `700`, `1000`. Live: yes |
| `detail_bias` | float | `0.0` | `0x66DE24` | `0` high, `0.2` medium, `0.4` low |
| `3d_grass` | int | `1` | `0x66DE28` | |
| `marbles_disable` | int | `0` | `0x66DE2C` | file only |
| `shaders_disable` | int | `0` | `0x66DE30` | |
| `reflection_disable` | int | `0` | `0x66DE34` | |
| `map_shadow_disable` | int | `0` | `0x66DE38` | file only |
| `shadow_disable` | int | `0` | `0x66DE3C` | |
| `screens_disable` | int | `0` | `0x66DE40` | file only |
| `hdr_enable` | int | `0` | `0x66DE44` | file only |

If `x`, `y`, `bpp` or `fullscreen` is missing, all four come from `[gfx_default]` in `kart.ini`.

### `[sound]`

All are floats from `0` to `1`; the options screen shows them in percent.

| Key | Default | Global | Live |
| --- | ------- | ------ | ---- |
| `master_volume` | `0.5` | `0x66DE48` | apply: engine call 651 with the volume (`0x2e9530`, limits it to 0..1) |
| `ui_volume` | `1.0` | `0x66DE4C` | apply: engine call 252 (`0x262480`, limits it to 0..1) |
| `music_volume` | `1.0` | `0x66DE50` | yes (`0x11eed0`) |
| `brakes_volume` | `1.0` | `0x66DE54` | in a race yes, in a test session on driving out (observed); **the global holds the value minus 1** (observed) |
| `aero_volume` | `0.5` | `0x66DE58` | yes (`0x1c300`) |
| `remotekarts_volume` | `0.75` | `0x66DE5C` | yes, race only; **the global holds the value minus 1** (observed) |
| `pit_environment_sounds` | int `0` | `0x66DE60` | yes: the pit reads it every frame (`0xb8840`) and lets the karts on track be heard |

The engine calls take the volume as a `double`. On the local kart the game keeps the brakes' factor (value, not minus 1) in its slot at `+0x5FC4` (observed).

### `[misc]`, `[aids]`, `[net]`, `[autochat]`

| Section, key | Default | Global | Live | Meaning |
| ------------ | ------- | ------ | ---- | ------- |
| `[misc] units` | `0` | `0x66DE64` | yes (observed) | `0` metric; `1` US: mph, psi, °F, inches, gallons, pounds; `2` UK: mph, psi and bhp, the rest metric |
| `[misc] date` | `0` | `0x66DE68` | yes | one of three date formats (`0xb94e0`) |
| `[misc] skip_intro` | `0` | `0x66DE6C` | no | start in the main menu instead of the splash screen |
| `[misc] start_help` | `2` | `0x66DE70` | yes | help at the race start: `0` off, `1` minimal, `2` on; race only |
| `[misc] disable_driving_chat` | `0` | `0x66DE74` | yes | no chat on track; race only |
| `[misc] 2d_flags` | `0` | `0x66DE78` | yes | flags on the HUD; race only |
| `[misc] hide_names` | `0` | `0x66DE7C` | yes | no names above the other karts; race only |
| `[misc] showfps` | `0` | `0x66E038` | yes (observed) | FPS display; Ctrl+F |
| `[aids] autoshift` | `1` | `0x66DE80` | yes (observed) | also turns `shifthelp` on |
| `[aids] brakehelp` | `1` | `0x66DE84` | yes | |
| `[aids] tractionhelp` | `1` | `0x66DE88` | yes (observed) | |
| `[aids] bestline` | `1` | `0x66DE8C` | yes | |
| `[aids] shifthelp` | `1` | `0x66DE90` | yes | |
| `[aids] autoclutch` | `1` | `0x66DE94` | yes | forced on in some phases before a start |
| `[aids] autoidle` | `1` | `0x66DE98` | yes | the same |
| `[aids] autotyreschange` | `1` | `0x66DE9C` | yes | |
| `[aids] autobrake` | `1` | `0x66DEA0` | yes | brakes for a standing kart on a slope before a start; file only |
| `[net] connection` | `2` | `0x66DEA4` | no | `0` very low to `4` very high. Sent to the server on joining, as `56`, `64`, `128`, `192` or `384` (`0xda9d0`) |
| `[autochat] autochat_01` … `_10` | empty | `0x66DEA8`, 40 bytes each | yes | chat messages on a key; race only |

All but the autochat texts are `int`. The aids are read every frame in `0x91b20`, `bestline` in the HUD callbacks. If the server forbids aids (`[settings] no_aids`, `0x67BA38`), the game skips `autoshift`, `brakehelp`, `tractionhelp`, `shifthelp` and `bestline`, whatever the globals say.

### `[view]` and `[ext_view]`

Live: yes. The camera function `0x1c300` reads them every frame, the HUD callbacks the `hide_…` and `show_HUD` keys. More on the camera in [engine-calls.md](engine-calls.md).

| Key | Type | Default | Global | Meaning |
| --- | ---- | ------- | ------ | ------- |
| `fov` | float | `65.0` | `0x66E040` | degrees; the screen offers 40–105 |
| `tilt`, in VR `tilt_vr` | float | `0.5`, `0` | `0x66E044` | 0–1 |
| `pitch`, in VR `pitch_vr` | float | `0.5`, `0` | `0x66E048` | 0–1 |
| `shiftmul_lat`, `shiftmul_vert`, `shiftmul_long` | float | `1.0` | `0x66E04C`, `0x66E050`, `0x66E054` | file only |
| `pitchmul` | float | `1.0` | `0x66E058` | file only |
| `lean` | int | `0` | `0x66E05C` | |
| `full_heading` | int | `0` | `0x66E060` | look around by up to 150° instead of 60° with a joystick |
| `corner_anticipation` | int | `0` | `0x66E064` | `0` off, `1` look to the apex, `2` follow the steering |
| `corner_anticipation_scale` | float | `0.5` | `0x66E068` | 0–1 |
| `steer_heading_scale` | float | `20.0` | `0x66E06C` | the screen offers 0–40 |
| `free_look` | int | `0` | `0x66E070` | |
| `free_look_input` | int | `0` | `0x66E074` | `0` mouse, `1` tracking, `2` face tracking, `3` joystick, `4` TrackIR |
| `hide_swheel` | int | `0` | `0x66E078` | observed |
| `hide_driver` | int | `0` | `0x66E07C` | |
| `show_HUD` | int | `0` | `0x66E080` | |
| `curview` | int | | `0x408860` | the camera in use; read by `0x1bcb0`, written by `0x21050` |
| `[ext_view] corner_anticipation` | int | `0` | `0x66E084` | file only; also needs the key in `[view]` |
| `[ext_view] free_look` | int | `1` | `0x66E088` | file only; also needs the key in `[view]` |

### `[testing]` and `[export]`

| Key | Type | Default | Global | Live | Meaning |
| --- | ---- | ------- | ------ | ---- | ------- |
| `[testing] trainer` | int | `1` | `0x66E08C` | yes | the ghost in a test session; written by the trainer screen `0x114a70` |
| `[testing] trainer_lead` | float | `0.0` | `0x66E090` | yes | seconds the ghost is ahead (added to its lap time, `0x121100`); the screen offers -1 to 1 |
| `[testing] groove_multiplier` | float | `1.0` | `0x66E094` | yes | goes to engine call 326 every frame in a test session (`0x123cd0`) |
| `[testing] wet_multiplier` | float | `1.0` | `0x66E098` | yes | to engine call 345 |
| `[testing] deformation_multiplier` | float | `1.0` | `0x66E09C` | yes | to engine call 357 |
| `[export] auto` | int | `0` | `0x66E0A0` | yes | writes each finished session's results |

- The three multipliers are file only and limited to 0–20 on load. A write reaches the engine in the next frame, at `0x95B360`, `0x95B364` and `0x95B580` (observed). They scale how much the tyres change the track: rubber and marbles, water pushed away, and deformation (read, not tried); see [effects-and-weather.md](effects-and-weather.md#engine-calls).
- `[export] auto` is file only. `0x857d0` writes `exports\<YYYYMMDD-HHMMSS>-<track>-<session>.csv` in the user data folder when a practice, qualify, warmup, heat, second chance, prefinal or final ends. A test session writes none (observed). A script can write the same CSV at any time, also in a test session, with `0x48230(session, group, path)` (observed); see [result-exports.md](result-exports.md#csv).

### `[ui]` and `[guide]`

Each screen reads these keys when it opens and writes them when it closes. Nothing else uses them.

| Keys in `[ui]` | Screen |
| -------------- | ------ |
| `home_camera…`, `home_freecamera…`, `home_camera2…`, `home_freecamera2…` (angle, distance, shift, mode, position) | main menu (`0x115390`, `0x1187c0`) |
| `options_tab`, `garage_tab`, `racepit_tab`, `testingpit_tab`, `testingdaypit_tab` | the tab last open |
| `viewreplay_sort`, `browser_input`, `browser_filters` | replay list, server browser |
| `testing_track`, `testing_track_layout`, `testing_trackcategory` | test session (`0x167050`, `0x1673a0`) |
| `damage` (`0`), `weather_realistic` (`1`), `weather_conditions` (`0`), `temperature` (`20`), `wind_direction` (`0`), `wind_speed` (`0`), `track_conditions` (float, `0`) | test session |
| `hostsetup_name`, `hostsetup_maxclients` (`24`), `hostsetup_bandwidth` (`2`), `hostsetup_maxping` (`0`), `hostsetup_rating` (`0`), `hostsetup_location` | hosting (`0xdaa60`) |
| `race_track`, `race_track_layout`, `race_trackcategory`, `race_category`, the weather keys with `race_` in front, and the keys below | race to host (`0x151670`, `0x1520f0`) |

What the screens allow:

| Value | Range |
| ----- | ----- |
| weather conditions | `0` clear, `1` cloudy, `2` rainy |
| temperature | 10–38 °C |
| wind direction | `0` north, then clockwise in steps of 45° to `7` northwest |
| wind speed | 0–12 m/s |
| clients of a hosted server | 2–24 |
| `hostsetup_maxping` | 0–10, in steps of 50 ms; `0` no limit |
| `race_practicelength` (`30`) | 0–60 minutes |
| `race_qualifylength` (`8`), `race_warmuplength` (`8`) | 0–15 and 5–15 minutes |
| `race_laps` (`10`) | 1–100, used with `race_use_laps` (`0`) |
| `race_length` (`20`) | 10–100 % |

Flags for the race, all `0` unless noted: `race_forcecockpit`, `race_noaids`, `race_limitedtyresets`, `race_fixedsetup`, `race_notucking`, `race_testingday`, `race_quickrace`, `race_start`, `race_warmuplap` (`1`).

`[guide]` holds one flag per tutorial message that was already shown: `photo`, `profiles`, `settings`, `start`, `starter`, `push`, `push2`, `steer`, `calibration`, `calibration_info`, `testing_kartchoose`, `viewer`, `world`.

### When it is written

- **Options screen**, on confirming: `0x10c3e0` writes all keys the screen offers, `controls.txt` and `calib.txt`, if anything was changed (`0x66E8D0`; observed for `profile.ini`). The screen works on copies it makes when it opens. A new graphics mode is tried for 20 s first and taken back without an answer.
- **Other screens** write their own `[ui]`, `[guide]` and part keys on closing.
- **The end of the game** (`0x11f300`) writes `[misc] showfps`, after a test session too (observed), and nothing else.

## global.ini

In the user data folder. The game writes three keys: `lastprofile` at the end (only after a normal start, see [launch.md](launch.md#command-line)), and `language` and `nickname` when the player leaves the profiles screen after changing them (`0xe5ab0`). The others are for editing by hand. All are read once at the start (`0x11d400`).

| Section, key | Type | Default | Global | Meaning |
| ------------ | ---- | ------- | ------ | ------- |
| `[mods] folder` | string | `mods\` in the user data folder | `0x66D304` | |
| `[cache] folder` | string | `cache\` in the user data folder | `0x66D408` | |
| `[cache] textures` | int | `1` | | keep converted textures in `textures\` of the cache folder (inferred) |
| `[cache] models` | int | `1` | `0x66D50C` | load the models of other players' content ahead (inferred, `0x31320`, `0x8e570`) |
| `[profile] nickname` | string | | `0x66D514` | |
| `[profile] lastprofile` | string | the first folder in `profiles` with a good `profile.ini` | `0x66DA30` | profile folder to load |
| `[ui] language` | string | `english` | | |
| `[core] texture_quality` | int | `4` | `0x66D1E4` | passed on with `[gfx]` |
| `[core] mouse_sensitivity` | int | `80` | | |
| `[core] mouse_deadzone`, `mouse_linearity`, `mouse_smooth` | float | `0` | | |
| `[core] freelook_joystick_name` | string | `EDTracker EDTracker2` | | |
| `[core] freelook_joystick_center` | int | `0` | `0x66D160` | |
| `[core] freelook_joystick_range` | int | `32767` | `0x66E2DC` | |
| `[core] replay` | int | `20` | `0x66D154` | size of the replay buffer in millions of bytes, at most `512` |
| `[core] kart_shadow` | int | `512` | `0x66C4A8` | texture size (inferred) |
| `[core] kart_reflections` | int | `128` | `0x66D158` | texture size (inferred) |
| `[edit] groove` | int | `0` | `0x66D164` | lets Ctrl+G write the track's groove to `temp.grv` in a test session |
| `[edit] deformation` | int | `0` | `0x66C808` | lets Ctrl+D write the deformation to `temp.dfm` |
| `[debug] physics` | int | `0` | `0x66C80C` | the debug overlay, see below |
| `[debug] links` | int | `0` | `0x66C304` | marks the kart's linked parts, such as hands and brake linkage, when it is loaded (`0x4f830`; inferred) |
| `[debug] netcode` | int | `0` | | network overlay; F7 changes it. Shows ping, rates and packets |
| `[debug] netlag` | int | `0` | `0x6255F0` | simulated delay in ms; the global holds half of it, for each direction |
| `[debug] netquality` | int | `0` | `0x6255F4` | percent of packets to drop, in each direction; the global is a `float` with the share that gets through (`10` is `0.9`) |
| `[debug] render_stats` | int | `0` | `0x66E2E0` | lets Ctrl+R show triangles, batches and textures |

- `mods` and `cache` fall back to the same key in `kart.ini`.
- `netlag` and `netquality` work only with `netcode` on. Engine call 16 (`0x1a9e70`) with `(-1, netlag, netquality, "misc\misc.fnt")` sets all three in a running game (observed for the two globals).
- **Debug overlay.** With `0x66C80C` and `0x66C804` both not `0`, the track screen shows the tyres' temperatures, the steering torque, weights and heights, camber, caster and steer angles, and engine temperatures and damage (observed). Writing `1` to both turns it on in a running game. With `[debug] physics` on, F8 toggles `0x66C804` and F5 `0x66C818` (`0x11eed0`).

## kart.ini and core.ini

Both are in the game folder and belong to the installation, so a script should leave them alone.

`kart.ini`:

| Section, key | Default | Meaning |
| ------------ | ------- | ------- |
| `[gfx_default] x`, `y`, `bpp`, `fullscreen` | `800`, `600`, `32`, `1` | for a profile without a mode; shipped as `0`, `0`, `32`, `1` |
| `[sound] driver`, `max_sounds`, `efx` | `0`, `32`, `1` | passed to engine call 652 |
| `[master] server`, `server2` … `server10` | | the master servers; the list ends at the first missing key |
| `[mods] folder`, `[cache] folder` | | if `global.ini` has none |

`core.ini`:

| Section, key | Default | Meaning |
| ------------ | ------- | ------- |
| `[windows] compatibility` | `0` | `1`: user data in `Documents` |
| `[framerate] cap` | `200` | frames per second, 10–1000; any other number means no cap |
| `[screenshot] format` | `jpeg` | `jpeg`, `jpg`, `tga`, `targa`; global `0x621F84`: `0` TGA, `1` JPEG |
| `[hrs] width`, `height`, `multisample` | `0` | the size of F10 screenshots; shipped as `3840`, `2160`, `4`. Globals `0x621D0C`, `0x622094`, `0x621A40` |
| `[display] monitor`, `setup` | `0`, empty | number of the display; path of a file for several monitors, see below |
| `[input] ffupdateperiod`, `ledsupdateperiod`, `ffspring` | `10`, `30`, `0` | force feedback and LEDs |
| `[hacks] colormipmaps`, `nopbuffer`, `norendertotexture`, `nopbo`, `nofbo`, `novbo`, `force32ib`, `interleavedvb`, `interleavedvbpadding`, `mapvb` | `0` | workarounds for graphics drivers |

**Several monitors.** The file that `setup` names is read by `0x272b30` (read, not tried):

| Block | Keys |
| ----- | ---- |
| `primary` | `screen_distance`, `screen_width`, `screen_height`, `width`, `height` |
| `global` | `angle_x`, `angle_y` |
| `monitorN`, from 0, up to 10; the first one without `display` ends the list | `display`, `res_x`, `res_y`, `bpp`, `refresh`, `multisample`, `width`, `height` (default: `screen_width` and `screen_height` of `primary`), `pos_x`, `pos_y`, `shift_x`, `shift_y`, `shift_z`, `angle_x`, `angle_y` |

**Frame cap.** The game stores the cap as whole milliseconds per frame (`1000 / cap`) at `0x622488`, with an on/off flag at `0x621A38`; `WinMain` (`0x1ab6e0`) reads both every frame. Real caps are therefore steps: `200` is 5 ms, and everything above 500 is 1 ms. Without a cap, a frame still takes at least 1 ms.

## records.ini

One section per track, one key per kart (observed):

```ini
[krptest]
c_kf1=54.073990 1797901871
```

- The section is the track's id, or `<id>/<layout>` for a layout.
- The value is the best lap in seconds and the time it was saved, as Unix time.
- Only `0x112550` writes it, when the player leaves a **test session** from the pit, and only if the lap is faster. Closing the window or a race session writes nothing, so a script that wants every best lap has to save them itself.

## usage.ini

In the cache folder: `[kart]`, `[bodywork]`, `[intake]`, `[helmet]` and `[dash]`, with a count per id. `0x7fa90` counts up when another player's entry is added online. The counts order the content loaded ahead of a race, most used first (`0x8e570`; inferred). It is written at the end only for counts above `0`: after test sessions alone there is no file (observed).

The `.ini` files in `cache\paints` are caches of what paints exist.

## server.ini

Read only by the dedicated server (`0x37dd0`, game event 45). `-set params` names another file. The default folders are in the user data folder.

| Section | Keys (default) |
| ------- | -------------- |
| `[server]` | `type` (`0`; other: a challenge server), `id` |
| `[connection]` | `name`, `maxclient` (`20`), `password`, `admin_password`, `bandwidth` (`2`; `-1` LAN), `max_ping` (`0`), `polls_disable` (`0`), `location`, `whitelist`, `blacklist` (files), `motd` |
| `[event]` | `name`, `track`, `track_layout`, `track_paint`, `track2` … `track10` with the same endings, `tracks_shuffle` (`0`), `category`, `allowed_karts` (both ids with `/` between). `track` can also be a part of a track's name |
| `[race]` | `testing_day`, `force_start`, `quick_race` (`0`), `practice_length`, `qualify_length`, `warmup_length` (`20`), `qualifyheats_length`, `secondchance_length`, `prefinal_length` (`-1`), `race_length` (`10`), `race_use_laps` (`0`), `raceover_length` (`3`), `start` (`0`), `warmup_lap` (`1`), `series_maxdrivers`, `grid_edit`, `force_quit` (`0`), `restart_delay` (`300`), `resume` (file), `pause`, `pause_session`, `save` (`0`), `save_session`, `save_directory` (`resume/`) |
| `[challenge]` | `type` (`0`), `length` (`20`), `start` (`0`), `warmup_lap` (`1`), `laps` (`20`), `max_tries`, `max_time` (`0`) |
| `[weather]` | `realistic` (`1`), `conditions` (`0`), `temperature` (`20`), `wind_direction`, `wind_speed`, `track_conditions` (`0`) |
| `[dynamicsurface]` | `disable`, `persistent` (`0`) |
| `[settings]` | `force_cockpit`, `no_aids`, `limited_tyre_sets`, `no_tucking` (`0`) |
| `[kart_setup]` | `fixed` (`0`), `file_name`, `dir` (`setups`), `allow_fuel_change`, `allow_tyres_change`, `allow_finalratio_change` (`0`) |
| `[rating]` | `class` (`A`–`D`) |
| `[polls]` | `disable_during_races` (`0`) |
| `[chat]` | `disable` (`0`), `log` (file) |
| `[log]` | `file` |
| `[replay]` | `save` (`0`), `directory` (`replays`), `prefix` |
| `[export]` | `results` (`html`, `xml`, `both`), `directory` (`exports`), `prefix`, `incremental`, `units`, `contacts` (`0`) |
| `[live]` | `enable` (`0`); `1`: `port`, `password`; `2`: `file`, `track_position`, `contacts` (`0`; `1` between karts, `3` also with walls; `2` gives none). See [result-exports.md](result-exports.md#live-feed) |
| `[remote_admin]` | `enable` (`0`), `port`, `password` |

The whitelist and blacklist are ini files too: `[booking] enable`, and `[entry<n>]` with `guid`, `steamid`, `race_number`, `name`, `name_prefix`, `kart_id`, `spectator`, `extra` (`0x37530`, `0x37910`).

## Runtime check

Two runtime checks (2026-12-22, `release14`), the second by another researcher to refute the first. The probe ran test sessions with a profile of its own on the test track. It read the globals, wrote some of them, and called the engine and `0x10d7f0`; screenshots showed the result. The profile's files were compared before and after.

Observed:

- **Globals.** All numeric globals of `[input]`, `[gfx]`, `[sound]`, `[misc]`, `[aids]`, `[net]`, `[view]`, `[ext_view]`, `[testing]` and `[export]` held the file's value or the default above. `brakes_volume=1.0` was `0`, `remotekarts_volume=0.75` was `-0.25`.
- **Live changes.** Writing `fov` `100`, `hide_swheel` `1` and `showfps` `1` changed the next pictures. So did the two globals of the debug overlay.
- **Graphics mode.** With `x` and `y` set to 1024 and 576, `0x10d7f0()` resized the window from 1280 x 720 to that, and the session went on.
- **Graphics quality.** `texturesize` `80` changed nothing until `0x10d7f0()` was called; then the textures were blurred. `shaders_disable` `1` took the reflections and shading off the kart. `display_ratio` `1` changed nothing in a window.
- **Units.** Writing `1` turned the pit screen's 20 °C and km/h into 68 °F and mph at once.
- **Driving.** Writing `autoshift`, `tractionhelp` and `gearbox_preload` changed the engine calls 516, 518 and 501 of the next frame.
- **Brakes' volume.** Writing `-0.5` on track in a test session left the kart's factor at `1`; after driving out again it was `0.5`.
- **Options screen.** With `fov`, `music_volume`, `brakes_volume` and `autoshift` changed through their globals, the screen was opened and `0x10c3e0` called as if one setting had changed. All four new values were in `profile.ini`.
- **Frame cap.** `0x622488` at `50` instead of `5` brought the frame rate from about 160 to 20 per second.
- **Ini calls.** 38 to 43 worked on a file of the test's own, as described above, and 38 read a kart's name from `karts.pkz`. Call 38 without its fifth argument crashed the game.
- **What stayed.** After closing, `profile.ini` differed only in `showfps`. The player's `global.ini` and own profile were unchanged.
- **records.ini.** It did not exist before the session was left from the pit, and held the lap afterwards.

Not covered: how the aids and input options feel, the remaining graphics keys, a profile change in a running game, races and the files they write.

## Unknowns

- How each aid feels while driving. The volumes scale the output as expected ([measured](game-sound.md#runtime-check-of-the-recorded-mix-2026-12-22-release14)).
- How a `[display] setup` file looks in use: it needs several monitors.
