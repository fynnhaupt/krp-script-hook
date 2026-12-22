# Game state

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis in IDA Pro (Hex-Rays), and one [runtime check](#runtime-check-2026-12-22-release14). A fact without a mark was read in the code; "observed" means seen in the running game, "inferred" means concluded.

Where the game module keeps its state: the karts, the local player, input, settings, pause, the replay screen and the open screens. All addresses are static, so a script inside the game can read them directly.

## What a script can do with it

| To… | Use |
| --- | --- |
| find the player's kart | slot `[0x67AD10] - 1`; `0` means there is none (not in a session yet, or a spectator) |
| list the karts | the 50 slots from `0x6F8540`; skip a slot if `0x0000` is `0`, and a kart that is not driving if `0x85B8` is `0` |
| read a kart's speed, gear, position and so on | the [live block](#live-block) of its slot |
| read the local kart without waiting for the slot | engine call 512 with index `3`, see [Reading the vehicle directly](#reading-the-vehicle-directly) |
| get a driver's name | not in the slot: `0x158820`, see [Names](#names) |
| get lap count and race position | not in the slot either: the [session functions](#session) |
| know where the player is | the top of the [screen stack](#screens) |
| pause the game alone | [engine call 834](#pause) |
| know which kart the replay shows | [`0x5693A4`](#replay-and-spectating) |
| open another screen | `0x11A5D0`, `0x11AA10`, see [Screens](#screens) |

Read these on the game's main thread; nothing locks them.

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
| 24 | `0x91b20` | sets the local kart's controls (engine calls 494–511) from the [input](#input); raised from the game client's tick inside the frame function, see [engine-calls.md](engine-calls.md#where-the-controls-are-set) |
| 46 | `0x3b2d0` | the frame of a dedicated server, instead of event 1; `0x621B88` is set by `-dedicated`, see [network.md](network.md#dedicated-server) |

## Kart slots

The game module keeps karts in a static array (in `.data`):

- Base `0x6F8540`, 50 slots, 40,664 bytes (`0x9ED8`) each. Slot `i` starts at `0x6F8540 + i * 0x9ED8`.
- `0x67AD10` (`int`) is the local player's slot **plus one**; `0` for a spectator. Only `0x87260` and `0x8f2d0` write it, when the player joins (see [Life of a slot](#life-of-a-slot)), and leaving the session does not reset it: check the slot's `0x0000` too.
- `0x67AD0C` (`int`) is `1` while the player is a spectator. Game event 35 (`0x91370`) clears it.
- `0xEF510(race number)` returns the slot index of a race number, `0xEF480(n)` the n-th used slot; `-1` for none (for `0xEF480`, only if no slot is used: past the end it returns the last one).

A slot index is not a race number, a position or a network id, and it can go to another driver once the slot is freed.

### Layout

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x0000` | `int` | slot in use |
| `0x0004` | `int` | handle of the engine vehicle in physics world 1 (engine calls 479–523). Only the local kart has one; it is there in the pit too (observed) |
| `0x0008` | `int` | `1` after the entry was removed from the event (`0x86c30`, with `RaceRemoveEntry`); `0` again when the driver comes back |
| `0x000C` | `int` | race number |
| `0x0010` | `char[32]` | name on the suit |
| `0x0030` | `char[32]` | kart, the folder name (observed: `c_kf1`) |
| `0x0050` | `char[32]` | bodywork |
| `0x0070` | `char[32]` | paint; a leading `*` means a paint of the bodywork (observed: `*Official`) |
| `0x0090` | `int` | number plate background |
| `0x0094`, `0x00B4` | `char[32]` | intake silencer and its paint |
| `0x00D4`, `0x00F4` | `char[32]` | helmet and its paint |
| `0x0114`, `0x0134` | `char[32]` | suit paint and suit font |
| `0x0154`, `0x0174` | `char[32]` | dash and its paint |
| `0x0194` | `int` | what is loaded: `1` everything, `2` without cameras and name tag, `3` without the model too. `2` and `3` occur for a kart that left and is kept for the replay, and in a saved replay once the recording has nothing more of that kart (`0x154c70`). `0x8f2d0` does not set it, so it stays `0` for a spectator who joined the race. It also decides what the end of the session frees, see [Life of a slot](#life-of-a-slot) |
| `0x0198` | 33,016 bytes | graphics model, with the kart's sounds in it (filled by `0x64380`, posed by `0x7c8a0`, shown and hidden by `0x735e0` and `0x73570`). Handles, as offsets from the start of the slot: chassis `0x0198`, driver `0x0A08`, helmet `0x0A0C` (observed). The chassis handle is still `0` at `RaceEvent` and `EventInit`, and set at `RaceAddEntry` (observed in a test session). The inside: [kart-models.md](kart-models.md#the-model-block), [game-sound.md](game-sound.md#where-a-kart-keeps-its-sounds) |
| `0x8290` | `int` | model reload waiting: `1` paint (`0x72DE0`), `2` everything (`0x64380`); done when the local kart is off the track, then `0` again. **Don't set it for the local kart**: `2` does not free the old models, which stay on the track, and loads no cockpit models; `1` changed nothing (both observed). A clean reload: [live-swaps.md](live-swaps.md#the-whole-look-0x737f0-and-0x64380) |
| `0x8294` | 756 bytes | particle sources of the kart: tyre smoke, dust, exhaust (loaded by `0x74730`, updated by `0x75ba0`, freed by `0x74c70`), see [spawning-karts.md](spawning-karts.md#particles) |
| `0x8588` | `int` | [camera set](camera.md#camera-sets) (engine call 394), used with 396 and 397 |
| `0x858C` | `int` | `1` for another client's kart, `0` for the local one. How such karts work: [network.md](network.md#karts-of-other-players) |
| `0x8590` | `int` | `1` while the driver is connected, `0` after leaving and in a saved replay |
| `0x8594` | `int` | entity id: what the network layer calls the kart, the key for engine calls 857, 858 and 860 (observed: `1` in a test session). Not a vehicle handle, and not the client id of the [player list](#names) |
| `0x8598` | `int` | handle of the body that stands for a remote kart in physics world 1 (engine calls 529–534, see [vehicle.md](vehicle.md#vehicle-pools)); `0` for the local one |
| `0x859C` | `int` | name tag (engine calls 205, 207) |
| `0x85A0` | `int` | on the track, as last reported: for a remote kart by the network (857), where it can be `1` without any pose ([observed](two-clients.md#joining-and-leaving)), so test `0x85B8`; for the local kart from `0x85B8` (observed: `1` on the track, `0` in the pit). While a kart in the session is off the track, the client tick has a [box](track-files.md#other-calls) for it (engine call 374) |
| `0x85A4` | 5,716 bytes | the [live block](#live-block): a copy of the 512 struct |
| `0x9BF8` | 708 bytes | the [setup record](setup.md#setup-record) in use. For the local kart the first 204 bytes, 51 `int`, are read from the vehicle (489) at each refresh; a remote kart's comes from the network (858). In the pit it was equal to the local setup at `0x66C8A0` (observed) |
| `0x9EBC` | `int` | handle of the kart in the second vehicle pool, which holds parts and geometry but no physics (engine calls 524–528). Every kart has one, see [vehicle.md](vehicle.md#vehicle-pools) |
| `0x9EC0` | `int` | `1` if the kart has a gearbox (observed: `0` for `c_kf1`, `1` for `b_kz1`) |
| `0x9EC4` | two `int` | the stand the kart rests on in the pit: model handle, and `1` while hidden (observed: `0` in the pit, `1` on the track) |
| `0x9ECC` | `int` | stand reload waiting, like `0x8290`: `1` repaints it (`0x731F0`), `2` loads it (`0x64A50`) |
| `0x9ED0` | `int` | index of the driver in the recorder's table, see [Names](#names) |
| `0x9ED4` | `int` | id of the recorder's entry for the lap in progress, `0` for none (observed: `0` before the first lap, `3` after it). `0x85c80` and `0x85db0` open a new entry at the start of a lap (`0x159310`, engine call 913); `0x159360` (914) completes it with lap number and time |

### Live block

The 5,716 bytes from `0x85A4` have exactly the layout of the 512 struct: **slot offset = `0x85A4` + struct offset**. All its fields are in [vehicle.md](vehicle.md#fields). The most useful ones (all `float` unless noted; metres, seconds, degrees Celsius):

| Slot offset | 512 offset | Content |
| ----------- | ---------- | ------- |
| `0x85A4` | `0x0` | steering torque, averaged since the last read (labelled "Steer Torque" in the debug overlay). `0x8604` (`0x60`) is the average rate of change of the steer value per second |
| `0x85A8`, `0x85AC`; `0x85B0`, `0x85B4` | `0x4`–`0x10` | mean slip ratio of the front and of the rear wheels; mean slip angle of the same, in degrees |
| `0x85B8` | `0x14` | `int`: the block is filled, which means the kart is on the track. The whole block is zero otherwise (observed after going to the pit) |
| `0x85BC` | `0x18` | pose, row-major matrix with rows 16 bytes apart; position at `0x85C8`, `0x85D8` (up), `0x85E8`; forward direction at `0x85C4`, `0x85D4`, `0x85E4` |
| `0x85FC` | `0x58` | steer, −1 to 1; `0x8600` is the same as an angle (observed: `0.1` and `9.0`) |
| `0x8608` | `0x64` | velocity, three `float` |
| `0x8614` | `0x70` | speed in m/s |
| `0x8618` | `0x74` | angular velocity in radians per second, three `float` |
| `0x8624` | `0x80` | acceleration in g along the kart's axes, three `float` (`0x1d5800`: change of velocity / 9.81) |
| `0x8630`, `0x8634`, `0x8638`, `0x863C` | `0x8C`–`0x98` | throttle, brake, front brake, clutch, 0–1, **after** the driving aids (observed: throttle `0.22` while the control was held at `0`) |
| `0x8640` | `0x9C` | shift lever, −1 to 1 |
| `0x8644` | `0xA0` | throttle as the engine gets it (observed: `0.21` at idle, `0` with the engine off) |
| `0x8648` | `0xA4` | engine speed in revolutions per second; × 60 = RPM |
| `0x864C` | `0xA8` | `int`: `1` while the engine is not running, stalled or broken. The starter and push hints on the track screen follow it (`0x123cd0`; observed: `1` after the vehicle's broken flag at `0x23DD0` was set, with the engine speed falling to `0`) |
| `0x8650` | `0xAC` | how far the rev limiter cuts in, 0–1 |
| `0x8654` | `0xB0` | a speed in the drivetrain, in revolutions per second (inferred: the gearbox output; observed `34.4` at 19 m/s with `b_kz1`, `0` with `c_kf1`) |
| `0x865C` | `0xB8` | `int` gear; `0` neutral or no gearbox |
| `0x8664` | `0xC0` | fuel (observed: `9.0`, falling) |
| `0x8668`, `0x866C`, `0x8670` | `0xC4`–`0xCC` | cylinder, engine and water temperature |
| `0x8674` | `0xD0` | thermostat, 0–1 |
| `0x8678` | `0xD4` | the temperature that counts for this engine: water, engine or cylinder (observed: equal to the water temperature with both karts) |
| `0x867C`, `0x8680` | `0xD8` | how far the radiator is covered, and a second value from the same table (inferred: the most it can be; observed: `0.3` and `0.6`) |
| `0x8684` | `0xE0` | `int` starter: `1` turning, `-1` engine being switched off |
| `0x8698` | `0xF4` | per wheel, 4 × 188 bytes; for wheel `w` add `188 * w` to: `0x8698` `int` `1` if it touches the ground, `0x869C` `int` surface material, `0x86A4` load in newtons, `0x86A8` contact point and `0x86B4` ground normal (three `float` each), `0x86CC`, `0x86DC`, `0x86EC` position of the wheel (its matrix starts at `0x86C0`), `0x8700` lowest point of the tyre (three `float`). Wheels 0 and 1 are in front |
| `0x98C8` | `0x1324` | matrix of the driver's eyes, a fixed point of the kart, see [camera.md](camera.md#cockpit-camera) |
| `0x9908`, `0x990C` | `0x1364` | `int` tucked, and `float` how far, 0–1. The second counts only while the first is `1`: afterwards it keeps falling below 0 (observed) |
| `0x9910` | `0x136C` | `int`: what the driver's hand does: `1` shifts up, `2` shifts down, `3` raises an arm, `4` complains, `5` win, `6` angry, `7` thumbs up, `8` wipes the visor, `9` front brake, `10` covers the airbox (`0x1d5a80`) (observed: `1`, `9`; the others from the controls that start them) |
| `0x9948` | `0x13A4` | `int`: time on the track in ms (observed: starts when the kart is placed on the track) |
| `0x994C` | `0x13A8` | direction the kart points in, averaged over 80 physics steps (0.16 s), three `float` |
| `0x9958`, `0x9964` | `0x13B4`, `0x13C0` | acceleration as at `0x8624`, averaged over 50 steps (0.1 s) and over 5 steps, three `float` each |
| `0x99C8`, `0x99CC`, `0x99D0` | `0x1424`– | wheelbase, front track, rear track (observed: `1.037`, `1.126`, `1.227`) |
| `0x99D8` | `0x1434` | per wheel, 20 bytes apart: load in newtons, then camber in degrees |
| `0x9A28`, `0x9A2C` | `0x1484` | front and rear reference height |
| `0x9A30`, `0x9A34` | `0x148C` | engine damage in percent, engine mix |
| `0x9A38` | `0x1494` | damage per gear |
| `0x9B28` | `0x1584` | per front wheel, 88 bytes apart: caster and `+0x4` kingpin inclination, `+0xC` and `+0x10` their offsets in metres, `+0x14` steer angle; angles in degrees (labels of the debug overlay) |

The six values `RaceVehicleData` takes after race number and active flag are, in its order: `0x8648` × 60 as `int` (RPM), `0x865C` (gear), `0x8614` (speed), `0x85FC` (steer), `0x8630` (throttle), `0x8634` (brake). Observed by overriding the controls: each value arrived in its own field.

**How fresh it is.** `0x28ef0(index)` refreshes all slots. The client tick calls it with index `0` every 30 ms. The pit (`0xb8840`), the two track screens' HUD (`0x121100`, `0x125380`) and the replay screen, when it shows the live session, call it with `1` every frame. The track screens do it between engine calls 164 and 730 (observed).

So at engine call 868, where a script switches screens, a slot is usually behind the vehicle (observed: 2.6 cm at 4.3 m/s). It holds the last drawn frame or, if the client tick (game event 25) ran in this frame, a state from the middle of this frame's physics steps. Details: [frame-order.md](frame-order.md#what-each-point-sees).

**Remote karts and replays** get the block from a packet instead of a simulated vehicle: remote karts in `0x27910`, replays in `0x1538d0`, which also refills the local kart's slot while a replay of the running session is open. For a remote kart, the pose, the velocity, the speed and the contact with the ground then come from the body at `0x8598`, which follows the packets. What neither gives is `0`:

| | Remote kart | Replay |
| --- | --- | --- |
| Pose, velocity, speed, steer, engine speed, gear, throttle, brakes, clutch, tuck, driver's hand | yes | yes |
| Wheels: on the ground, material, contact point, slip and load relative to a quarter of the kart's weight (`0x8714`) | yes | yes |
| Angular velocity | yes | no (observed: `0`) |
| Acceleration at `0x8624` | no | no; of the averages, only the sideways part at `0x9958` in both |
| Fuel, temperatures, steering torque, wheel loads in newtons, `0x99C8`–`0x9A38` | no | no (observed: fuel, temperatures, torque and the load at `0x86A4` were `0`) |

The remote column was read in the code. With [simulated drivers](two-clients.md#simulating-other-drivers), pose, velocity, speed, throttle, engine speed, wheel contact and load were filled (observed). When no data comes for 800 ms, the whole block is `0` (observed). What is packed, and how exactly: [network.md](network.md#what-is-sent-about-a-kart) and [replays.md](replays.md#kart-state).

### Reading the vehicle directly

Engine call 512 is `(handle, out, index)`, with the handle from slot offset `0x4` and an `out` of 5,716 bytes. It returns `1` and a zeroed buffer when the kart is not on the track.

The index picks one of three sets of running values (`0x1de3e0`): the averages at `0x0` and `0x60`, and the last gear shift at `0xBC`. **Reading resets them for that index.** The game uses `0` (client tick), `1` (display) and `2` (`RunTelemetry`), so a script that passes one of these changes the steering torque the game itself reads next. Any other index resets nothing and leaves these three fields `0`; the game does the same with `-1` in `0x365c0`.

### Life of a slot

| Kart | Created | Differences |
| ---- | ------- | ----------- |
| Local, test session or server | `connection` screen, `0x87260` | first free slot; entry data from the client's own entry (engine call 844); vehicle in world 1 (479). A spectator gets no slot and no vehicle. Observed for the test session: `0x0194` was `1`, which only this function sets for a local kart |
| Local, a spectator who joins the race | game event 34, `0x8f2d0`, when the server accepts the request the button `ID_JOIN` sends (engine call 852) | the same, but `0x0194` stays `0` |
| Remote | game event 27, `0x7fc00`; changes of the entry through `0x820d0` | a returning race number gets its old slot back, otherwise the first free one; no vehicle handle, but a body at `0x8598` |
| Saved replay | `0xef5a0`, when the `replay` screen opens with argument `1`, `2` or `4` | slots `0`…n−1. **The strings from `0x0010` to `0x0174` stay empty**; use the [recorder's table](#names) |

- A driver who leaves the server (game event 33, `0x846f0`) loses `0x8590`, `0x8594` and the body at `0x8598`, but the slot stays in use for the replay. The client tick (`0x93290`) then unloads it step by step (`0x0194` = `2`, `3`) as the recording moves on, and clears the slot when no part of the recording needs it.
- Going back to the pit keeps the slot and its handles; only the live block becomes zero (observed).
- Leaving the session (game event 44, `0x962f0`) goes through the used slots, frees what they hold and clears all 50. What it frees depends on `0x0194`:

  | `0x0194` | Freed |
  | -------- | ----- |
  | `1` | the vehicle (480), or the body of a remote kart that is still connected (532), and with it the particle sources |
  | up to `2` | camera set (395) and name tag (207) |
  | up to `3` | kart in the second pool (528), stand and graphics model |

  So `0` frees everything but the vehicle and the particle sources. That matters for a slot filled by a script, see [spawning-karts.md](spawning-karts.md#cleaning-up).
- Leaving a saved replay clears the slots through `0xf0dd0`.

So a slot in use may be a driver who is gone: check `0x8590` in a live session.

## Names

The slot holds no driver name. There are three other places:

- **The recorder's table** at `0x606568`: 50 entries of 452 bytes, index from slot offset `0x9ED0`. It is part of the replay header at `0x6060F0` (see [replays.md](replays.md#header)), and the index is also the element number in the recorder's channels for karts. `+0x0` in use, `+0x4` driver name `char[32]`, `+0x24` kart, `+0x44` bodywork, `+0x64` paint, `+0x188` race number, `+0x18C` suit name. It works for local, remote and replay karts. `0x158820(index, out)` copies an entry into a struct of 424 bytes: race number, suit name `+0x4`, driver name `+0x24`, kart `+0x44`, …; returns `1` for a free index.
- **The local player's name** on the server: `0x67ACE8`, `char`.
- **The player list** at `0x672CA0`, for the **other** clients on the server, spectators too; the player is not in it. 100 entries of 64 bytes, see [network.md](network.md#player-list). `+0x0` in use, `+0x4` client id (not the race number), `+0x8` name `char[32]`, `+0x2C` spectator, `+0x30` slot plus one (`0` for spectators), `+0x3C` colour. It stays empty in a test session (observed).

## Physics world 3

World 3 holds one vehicle: a **preview of the local kart for the setup screen**. It is created next to the real one (479 with world `3`, handle in `0x66D14C`) in a flat world. More on that screen: [setup.md](setup.md#garage-screen).

- The `pit/setup` screen places it (482, `0xda5b0`). Each frame it writes the setup being edited into it (488) and reads the result (512) into `0x563780` (`0xda8c0`).
- The panel `0xd8c60` shows wheel weights (load / 9.81), reference heights and toe-in from there.
- Leaving the screen takes it off again (484, `0xda920`).

Observed: with the setup screen open, 512 on this handle returned a kart at rest with loads of 351, 351, 466 and 466 N (together 167 kg); the vehicle in world 1 returned nothing at that time. After leaving the screen, neither did this one.

A value written into the setup being edited reached this vehicle and not the one in world 1 (observed). So a script can use it to try a setup without touching the kart on the track; outside the setup screen it has to place it first (482; derived, not tried).

## Input

`0x6F7AA0` holds the game's 32 driving controls as `float`, read from the devices in `0x371c0` at the start of game event 24, before the aids. `0x91b20` turns them into engine calls 494–511. Address: `0x6F7AA0 + 4 * n`.

| n | Control | n | Control | n | Control | n | Control |
| - | ------- | - | ------- | - | ------- | - | ------- |
| 0 | `STEER` | 8 | `CLUTCH` | 16 | `LOOKLEFT` | 24 | `CHAT` |
| 1 | `THROTTLE` | 9 | `BRAKEBIAS` | 17 | `LOOKRIGHT` | 25 | `CHANGEDASH` |
| 2 | `BRAKE` | 10 | `BRAKEBIASDIRECT` | 18 | `VISORWIPE` | 26 | `LOWSPEED` |
| 3 | `FRONTBRAKES` | 11 | `RADIATORCOVER` | 19 | `RAISEARM` | 27 | `PUSH` |
| 4 | `SHIFTUP` | 12 | `RADIATORCOVERDIRECT` | 20 | `COMPLAIN` | 28 | `STARTER` |
| 5 | `SHIFTDOWN` | 13 | `RADIATORARMCOVER` | 21 | `WINGESTURE` | 29 | `TUCK` |
| 6 | `SHIFTUPPL` | 14 | `CHANGEVIEW` | 22 | `ANGRYGESTURE` | 30 | `AIRCHOKE` |
| 7 | `SHIFTDOWNPL` | 15 | `LOOKBACK` | 23 | `THUMBSUP` | 31 | `WINGSLIDER` |

- The names (with `CTRL_` in front) come from the table at `0x3CADB0`, 32 bytes per control. The handles of the bindings are at `0x66DBC0`, in the same order (observed: `1`–`32`).
- `0x6F7B20`: 15 controls of the replay camera (`RPLY_LEFT`, `RIGHT`, `FORWARD`, `BACKWARD`, `UP`, `DOWN`, `ROTATELEFT`, `ROTATERIGHT`, `ROTATEUP`, `ROTATEDOWN`, `ROLL`, `SPEEDUP`, `SPEEDDOWN`, `FOVOPEN`, `FOVCLOSE`), handles at `0x66DC40`.
- `0x6F7B60`: `SYST_ESCAPE`, `ENTER`, `SPACE`, `INSTANTREPLAY`, `VRRESET`, read every frame in `0x11eed0`; handles at `0x66DC7C`.

Without a player all of them were `0` (observed). Writing to them does not help to drive: the next event 24 overwrites them before use. Override engine calls 494–511 instead.

## Settings of the player

The profile (`profile.ini`) is loaded into globals by `0x11b3c0`. The useful ones; `int` unless noted:

| Address | Content |
| ------- | ------- |
| `0x66DE80`–`0x66DEA0` | the driving aids `[aids]`, nine `int`: `autoshift`, `brakehelp`, `tractionhelp`, `bestline`, `shifthelp`, `autoclutch`, `autoidle`, `autotyreschange`, `autobrake`. **These are settings, not inputs.** `0x91b20` reads them every frame and passes `autoshift`, `brakehelp`, `tractionhelp`, `shifthelp` to engine calls 516, 517, 518, 521 unless the server forbids aids, and `autoclutch`, `autoidle`, `autotyreschange` to 520, 522, 523 always. `autoshift` forces `shifthelp` on. The game module does `bestline` and `autobrake` itself. Observed: `brakehelp` set to `0` arrived in the next 517 |
| `0x66DE48`, `0x66DE4C`, `0x66DE50` | `float` volumes: master, user interface, music |
| `0x66DE64` | units: `0` metric, `1` US, `2` UK. `1` and `2` show mph and psi; only `1` also shows inches, gallons and °F, so `2` is metric except for speed and pressure |
| `0x66DE7C` | hide name tags |
| `0x66E038` | show the frame rate |
| `0x66E040` | `float` field of view |
| `0x66DA30` | profile folder, `char` (observed) |
| `0x66DA0C`, `0x66DA10` | race number, suit name |
| `0x66DC90`, `0x66DCB0`, `0x66DCD0` | chosen kart, bodywork, paint (`char[32]`; observed) |
| `0x66D200` | user data folder, `char` |

## Where the game is

| Address | Type | Content |
| ------- | ---- | ------- |
| `0x66C4A4` | `int` | start mode, see [launch.md](launch.md#command-line) (observed: `1` in a test session) |
| `0x621B88` | `int` | the game is a dedicated server |
| `0x67B900`, `0x67B920` | `char[32]` | track folder and layout (observed: `krptest`, empty) |
| `0xE07124` | `int` | state of the network client; `7` = in a session, also in a test session (observed) |
| `0x67ACE4` | `int` | the player's own client id (engine call 830), of the same kind as the ids in the [player list](#names) and the chat (observed: `11` in a test session) |
| `0x66C824` | `int` | time since the start of the game in ms; runs on while paused (observed) |
| `0x66C828` | `int` | length of the current frame in ms |
| `0x66C82C`, `0x66C830` | `int` | time in the session: in steps of 30 ms, and the same interpolated for the frame. Stand still while paused (observed) |
| `0x66C8A0` | 708 bytes | the player's [setup record](setup.md#setup-record); its file name at `0x66CB64` |

Rules of the server, copied when joining (all settings: [network.md](network.md#event-settings)): `0x67BA28` damage off, `0x67BA30` realistic weather, `0x67BA34` cockpit view only, `0x67BA38` aids off, `0x67BA3C` limited tyre sets, `0x67BA40` setup restricted (with `0x67BA44` `0` it is fixed, otherwise that holds bits for what may be changed), `0x67BA48` tucking off (`0x91b20` then sends `0` to engine call 508). `0x67BA2C` turns the changing track surface off (inferred: it goes into the same argument of engine call 309 as the server's `[dynamicsurface] disable`). In the test session all were `0` but realistic weather (observed).

`0x67BA4C` is the session mode, not a rule: `0` test session, `1` and `2` race event, `3` testing day, `4` challenge. The `connection` screen (`0xc5700`) picks the pit screen by it, see [network.md](network.md#alone-or-online).

### Session

The event with its sessions and results is one struct at `0x5BC1A0`; its first `int` is the event type, and the current session and group are at `0x5C87A8` and `0x5C87AC` (what the values mean: [plugin-data.md](plugin-data.md#shared-values)). A test session is type `1`, session `1`, group `0` (observed). Functions that only read it:

| Function | Returns through the pointer |
| -------- | --------------------------- |
| `0x144370(int[5])` | session, group, two values only for qualify heats, session state (`0` in a test session) |
| `0x1444D0(int*)` | session time in ms: elapsed in a test session, elsewhere elapsed or remaining, depending on the [session state](plugin-data.md#shared-values) |
| `0x146810(race number, session, group, int*)` | laps completed |
| `0x1471D0(race number, session, group, int*)` | position, counted from `0` |
| `0x144EF0(race number, session, group, 24 bytes, int*)` | the last lap's [record](plugin-data.md#shared-values), and how many valid laps were faster; `-1` for an invalid lap |
| `0x1450F0(race number, session, group, 24 bytes, int*)` | the best lap's record and its number, from `1` |

They return `0` for success. Observed, called from engine call 868 after one lap with race number `2`, session `1`, group `0`: `1` lap, position `0`, the same record as last and best lap, `0` faster laps, best lap number `1`.

### Pause

Engine call 834 `(1)` pauses and `(0)` resumes; 835 returns the state (`0x663BDC`). It works only if the game is its own server and that server takes a single client (`0x309a20`), so not online.

While paused, the frame function skips the whole client and server tick (`0x2fb2b0`): physics worlds 1 and 2, game events 24 and 25 and the session time stop; frames, `Draw` and world 3 go on. The pause panel uses it, and the key for the instant replay (`0x123cd0`). For slow motion, or a smooth stop without the pause panel, see [live-conditions.md](live-conditions.md#slow-motion-and-pause).

Observed: position, speed, engine speed and session time of a moving kart stood still for 2.3 s and went on from the same values.

## Replay and spectating

The `replay` screen (`0xf6d40`, `0xf7390`) serves saved replays, the instant replay and live spectating. While it is open, `RaceVehicleData` comes from the slot in `0x5693A4`. **On the track it comes from the local slot instead** (`0x121100`, `0x125380`): with `-1` written into `0x5693A4`, the callback went on unchanged (observed).

| Address | Type | Content |
| ------- | ---- | ------- |
| `0x5693A4` | `int` | slot index of the watched kart, from `0`; `-1` for none. Set when the screen opens, by its keys and by `SpectateVehicles`. It keeps its last value afterwards, and is `0` before the first replay (observed), so check the screen first |
| `0x56828C` | `int` | the screen's argument: `0` replay of the running session, `1`, `2`, `4` saved replay (`4` as an intro in front of the main menu), `3` live, `5` instant replay. `0` and `5` start 10 s before the end (observed) |
| `0x66ECD0` | `int` | `1` = live (observed with argument `3`) |
| `0x66ECD4` | `int` | position in ms (observed) |
| `0x66ECDC` | `int` | speed: `1` normal, `0` paused, negative backwards; with `0x66ECC8` set it divides instead (slow motion). Never have `0` here while `0x66ECC8` is set: the game divides by it and crashes, see [replays.md](replays.md#playback-state) |
| `0x66ECE0`, `0x66ECC0` | `int` | start and end in ms |
| `0x66ECCC`, `0x66ECC4` | `int` | start and end marker, `-1` for none |
| `0x56939C` | `int` | camera: `0` trackside, `1`…n the kart's own cameras (n in `0x5682CC`), then orbit, free, free roam, VR |
| `0x5694C0` | three `float` | position of the free camera; yaw, pitch and roll at `0x568298`, `0x56829C`, `0x5682A0` |

**When the instant replay ends.** It closes when its position reaches the end of the recording (`0xf7390`). Whether it gets there at normal speed depends on the [pause](#pause):

- The player's key (`SYST_INSTANTREPLAY`, `0x123cd0`) pauses the game first. The recording then stands still, and the replay closes after its 10 s (inferred from the code).
- Opened by a script without a pause, the recording grows as fast as the replay runs. It stays 10 s behind and never closes by itself; at eight times the speed it caught up and closed (observed, see [replays.md](replays.md#playback)).

In our own check it ran at real time and closed itself at the end (observed; whether the game was paused was not noted). The replay with argument `0` stays open at the end, with speed `0`. Opening it from the track and going back places the kart at its start again, with `RunInit` and `RunStart`, because `mtrack` is entered anew.

## Screens

Names, numbers and what each screen is: [game-events.md](game-events.md#screens). Where the current path is: [launch.md](launch.md#current-screen). How it works underneath:

- **Table** `0x3E98E0`: 35 entries of 40 bytes: name, `enter(arg)`, `frame()`, `leave()`, `+0x20` level (`int`), `+0x24` menu music (`int`: `1` play, `0` no opinion, `-1` off).
- **Groups** `0x3E9EA0`: 24 bytes each: name, enter, leave. Entering `race` (`0x842d0`) or `spectate` (`0x84550`) starts the network client; leaving them (`0x846d0`) stops client and server.
- **Stack** `0x66E300`: 596 bytes per group, depth in `0x5722D8`.

| Offset | Content of a stack entry |
| ------ | ------------------------ |
| `0x00` | group, from `1` |
| `0x04`, `0x08` | length of the path and up to four screen numbers |
| `0x18` | level of the last screen in the path. `-1` keeps a path out of the history; going back skips remembered paths with a lower level |
| `0x1C` | argument |
| `0x20` | number of paths in the history, at most 20 |
| `0x24` | the history, 28 bytes each: path length, four screens, level, argument |

| Function | Does |
| -------- | ---- |
| `0x11A5D0(path, arg)` | opens a path and remembers the old one |
| `0x11A6D0(path, arg)` | adds to the current path |
| `0x11A870(path, arg)` | replaces the last part of the path |
| `0x11B080(path, arg)` | opens a path and forgets the history |
| `0x11AD70(group, path, arg)` | opens a new group |
| `0x11AA10()` | goes back; leaves the group when the history is empty |

Every screen of a path is entered, but only the last one gets its `frame()` (`0x11a390`); screens that both paths share are kept open (`0x11a420`). When the stack becomes empty, the game quits.

Observed: `0x11A5D0("pit/setup", 0)`, `("replay", 5)` and `("replay", 3)` from engine call 868 opened these screens, and `0x11AA10()` left the setup screen, with the stack as above. **Don't leave the track with `0x11AA10()` alone**: it skips what the button does (`RunDeinit`, engine call 484), so the pit opened while the kart was still on the track. Use the way in [launch.md](launch.md#from-the-start-to-the-track).

## Engine-side vehicle state

The physics state of a vehicle lives in the engine, not in the kart slots. The game module reads it through engine calls; for `RunTelemetry` (`0x11f7c0`):

| Engine call | Engine function | Returns |
| ----------- | --------------- | ------- |
| 952 | `0x16f690` | the four values of the current telemetry tick: physics world (`0x66BF7C`), `0` (`0x66BF58`), vehicle handle (`0x66BF64`), and the vehicle's simulated time in 10 ms units (`0x66BF54`) |
| 490 | `0x1dd600` | `(handle, setup or 0, out)`: fills the 7,520-byte description of the kart (`0x1dc8a0`): which choices its setup has, and its fixed values, not the setup in use (that is 489). `RunTelemetry` uses only its first `int`, `1` for an electric kart. Layout: [setup.md](setup.md#kart-description) |
| 512 | `0x1de480` | fills a 5,716-byte struct; almost all of `RunTelemetry` comes from it (see [Live block](#live-block)) |
| 313 | `0x1e5700` | for a point (x, z, y) in a physics world: its distance along the centre line and its offset from it. See [track-files.md](track-files.md#asking-the-running-game) |
| 315 | `0x1e5770` | the length of the centre line |

Vehicles are found by handle: `0x1e90b0` looks the handle up in the table at `0x95A090` (`0x1c0910`), and that entry again in a second table. The second table is the pool of the physics world the vehicle is in (world offset `0x18`). A vehicle object has 229,600 bytes (`0x1e8fc0`).

- The object's fields, and which of them keep a value that a script writes: [vehicle.md](vehicle.md#the-vehicle-object). Its bodies, tyres, chassis and aerodynamics: [physics.md](physics.md#kart-bodies).
- The three physics worlds are structs of 24,928 bytes from `0x95A0A0`, with the ODE world at `0x40`, the track part at `0xCE8` and the weather at `0x3398`–`0x33B0`: [physics-worlds.md](physics-worlds.md#layout).

## Runtime check (2026-12-22, `release14`)

With the probe, in three test sessions on the test track, with the karts `c_kf1` (twice) and `b_kz1`. The probe read and dumped memory, made engine calls and called functions at engine call 868, on the game's main thread, and overrode the controls.

Observed, besides what is marked above:

- The local slot was slot `0` with `0x67AD10` = `1`; all entry fields, handles and flags in the layout table held the expected values in the pit, on the track and back in the pit.
- On the track, the live block and a buffer from engine call 512 had the same layout: `int` fields were equal, and `float` fields differed as much as one frame of driving explains.
- With `b_kz1`, gear, clutch and engine speed followed the driving; `RaceVehicleData` showed gear `2`, then `3`.
- The nine aids at `0x66DE80` were `1` at the start, their default.

Not covered: remote karts (simulated later, see [two-clients.md](two-clients.md#what-the-client-does-with-other-drivers)), spectating, a server, saved replays, drivers who leave, challenges, real input devices, and the debug overlay's labels against its picture.

## Unknowns

- Whether a remote kart's brakes, clutch, gear, tuck and driver's hand arrive as the table says. The simulated karts stood or drove with throttle only.
- What a server with the changing track surface turned off looks like at `0x67BA2C` (not run).
- Whether each control in `0x6F7AA0` reaches its value range with a real wheel and pedals (needs a person).
- Whether the instant replay opened with the player's key closes after 10 s, as the code says.
