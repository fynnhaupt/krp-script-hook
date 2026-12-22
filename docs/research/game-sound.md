# Game sound

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of an IDA Pro export (Hex-Rays and disassembly), the stock text files in the game's `.pkz` archives, and two runtime checks: of the [calls and values](#runtime-check) and of the [recorded mix](#runtime-check-of-the-recorded-mix-2026-12-22-release14). Statements are read from the code unless marked "observed" (seen in the running game) or "inferred".

How the game uses sound: which files describe it, what plays when, how loud, and where a script can change it. How to play a sound of one's own with buffers and sources is in [engine-calls.md](engine-calls.md#sound-651686).

## What a script can do

| Goal | How | Checked |
| ---- | --- | ------- |
| Mute or scale a kart's engine, gearbox, starter and brakes | Write the kart's volume, a `float` at slot + `0x5FC0`. Not enough for tyres | Observed for the local kart's engine, alone on track: `0` silenced it from the next frame and stayed. In multiplayer (`mtrackm`) the game writes the value every frame |
| Mute the wind | Set `0x66DE58` (`float`) to `0` | Observed. It is the player's own setting, so the settings screen shows it and the profile can save it: put the old value back |
| Mute tyres | Set the `speed_factor` of a surface's roll and slide block to `0` ([Tyres](#tyres)) | Observed for rolling on dry asphalt |
| Mute impacts and scrapes | Set `0x6B0CFC` (`int`) to `0`. Sounds that are already playing go on; the engine function `0x56300` also stops them | Observed: a crash into a wall sent no sound calls, and after `1` they came back. The game sets it to `1` again when driving starts or goes on after a pause, and every frame in replays and in the pit with `pit_environment_sounds` (read) |
| Mute everything | Engine call 651 with `0.0`; back with the value of `0x66DE48` | Observed that it scales the gain OpenAL gets |
| Replace one sample of a kart | Load a WAV into a buffer of one's own (666, 668), then give that buffer to the source with 658. Gain and pitch stay under the game's control | Observed: the source went on playing with the new buffer, at the game's gain and pitch, and kept it. The game sets these buffers only when it loads the kart |
| Replace an impact sound | Change the buffer handle in the [table of sets](#impacts) | Observed: a hit played the buffer written there |
| Change any sound as it is set | In the engine dispatcher pointer's forwarder, change the arguments of 654 (gain), 659 (pitch) or 658 (buffer), or drop 653 (play) | Observed only that all kart sounds pass there every frame |
| Play long audio | Engine calls 681–686 stream an Ogg Vorbis file, one at a time. See [Music](#music-681686) | Observed |
| Use OpenAL directly | Call the function pointers at `0x978220`–`0x978378`. See [OpenAL](#openal) | Observed: calling `alGetSourcei` and `alGetSourcef`, and replacing `alSourcef` with a function that does nothing, which froze gain and pitch in OpenAL |

Rules that save time:

- Make all calls on the main thread.
- To check a sound without listening, let OpenAL Soft [write the mix to a file](#record-the-mix).
- After `0x737f0` and `0x64380` (a [live swap](live-swaps.md#the-whole-look-0x737f0-and-0x64380)) the kart is **silent** until `0x74430` turns its sounds on again. Samples a script had replaced are the kart's own again (observed).
- The game sends the gain and pitch of kart sounds **every frame**. Setting them once with 654 or 659 lasts one frame; change the value they are computed from, or the call.
- UI sounds do not pass the engine dispatcher. See [UI sounds](#ui-sounds).
- Keep source and buffer **handles**, not OpenAL names: when the display mode changes, the game rebuilds the OpenAL device, and only the handles survive (observed).

## Volumes and settings

### The player's volumes

Section `[sound]` of `profile.ini`, read by `0x11b3c0`, saved by `0x10c3e0`, changed in the settings screen (`0x107350`).

| Global | Key | Default | Applies to |
| ------ | --- | ------- | ---------- |
| `0x66DE48` | `master_volume` | 0.5 | Everything, through 651 |
| `0x66DE4C` | `ui_volume` | 1 | UI sounds, through engine call 252 (`0x262480`, stored at `0x96D764`) |
| `0x66DE50` | `music_volume` | 1 | Music, through 684 |
| `0x66DE54` | `brakes_volume` | 1, held in memory **minus 1** | Brakes of the local kart |
| `0x66DE58` | `aero_volume` | 0.5 | Wind ("Onboard Aero Volume" in the settings) |
| `0x66DE5C` | `remotekarts_volume` | 0.75, held in memory **minus 1** | Karts of other players |
| `0x66DE60` | `pit_environment_sounds` | 0 | Whether other karts, impacts and track sounds play while the player is in the pit |

There is no volume for the local engine, tyres or impacts alone. Tyres and impacts are scaled only by the master volume.

`0x74430(slot + 0x198, a, b)` switches a kart's sounds on: kart volume = `a` + 1, extra brake volume = `b` + 1. The local kart gets `a` = 0 and `b` = the brakes volume; others get `a` = the remote karts' volume and `b` = 0. `0x744b0` switches them off and stops them.

| Screen | Sounds |
| ------ | ------ |
| `mtrack` (alone) | On when the screen opens (`0x1243d0`) and after the pause menu (`0x11fcd0`) |
| `mtrackm` (multiplayer) | On and volumes set again every frame (`0x125380`) |
| Pause menu (`0x11fcd0`) | Kart, impact and track sounds stop |
| Replay (`0xf7390`) | Only at normal speed (`0x66ECDC` = 1), every kart at volume 1 |
| Pit (`0xb8840`) | Only with `pit_environment_sounds` |

### `kart.ini`

Section `[SOUND]` of `kart.ini` in the game folder, read in `0x11d400` and passed to engine call 652 (`0x1a9580`), once at start:

| Key | Default | Meaning |
| --- | ------- | ------- |
| `driver` | 0 | `0` is the default device, `N` the Nth device of the list in `sllog.txt` |
| `max_sounds` | 32 | Voices: how many sources can be heard at once |
| `efx` | 1 | Reverb through OpenAL's EFX extension |

## Limits

- **Voices.** The number of sources is not limited to `max_sounds`; in a session alone the game had 131 (observed). The sound update sorts them by gain at the listener and gives the 32 loudest a voice. The master volume does not count (observed: at master 0.001 the engine kept its voice).
- A source with a gain below 0.001 at the listener gets no voice. It still counts as playing (662 returns `1`) and starts from the beginning once it is loud enough; observed for a one-shot at gain 0.0005 that was raised to 0.5 after 9 s. A one-shot that **loses** its voice while it plays is marked stopped.
- With buffer flag bit 1 there is no waiting: below 0.001, 653 returns `1` and the source does not play (observed).
- So a script's quiet sound can lose its voice to the karts around it. A gain of 1 with buffer flag bit 0 keeps it near the front.
- The Ogg player takes the last voice away from the others while a stream is open (observed). The source that had this voice keeps its pointer to it, so with all voices in use that source can disturb the stream (read, not tried).
- **WAV files:** format tag 1 (PCM) only.
- **A buffer can be filled only once.** Loading into a filled buffer changes nothing, though 668 still returns `0`. To change a sound, create a new buffer.
- Two buffers with the same samples share the data.
- **No device while plugins load.** The engine loads the library first (`0x2e95c0`), then the plugins, and opens the device later (`0x2e9010`). Until `0x625808` is not 0, 666 returns `1` and gives handle `0`, and 668 into that handle still returns `0`: a sound loaded then stays silent for good, without an error (observed). Load again once the device is there.
- **Handles come back.** The engine gives out the lowest free number (`0x1c06e0`), so a source or buffer made after one was deleted gets the same handle. Whoever keeps handles has to watch 665 and 667. Two places of the game keep dead ones: `0x410190` after the event has closed, and the gear, starter and brake sources in the slot of a driver who has left, whose state at slot `+0x194` is then above 2 (read).
- **A buffer put into an impact set is deleted with it.** When the event closes, the game sends 667 with a pointer to each entry of the table at `0x6B07C0` (observed). Put its own handles back before.
- **A gain of 0 keeps a one-shot waiting.** A script that silences an impact by its gain must also keep 653 from the engine. Otherwise 662 goes on returning `1`, and the game never gets the entry in its table of 20 impacts back (read; with 653 kept away, the table was free again after seven silent hits, observed).

## Sound layers: `.scl`

A `.scl` file describes how several samples mix, depending on one value such as the engine speed. Loaded by `0x500d0`; mixed by `0x50b60`. Keys are not case sensitive.

| Key | Meaning |
| --- | ------- |
| `LayerN/NumSamples` | Number of samples |
| `LayerN/sampleM/wav` | WAV file: beside the `.scl` for an engine, otherwise in `effects\sounds` |
| `…/NumPoints` | Points of the volume curve, at most 8 |
| `…/pointK/Value`, `…/pointK/Volume` | A point of the curve, by rising value |
| `…/MinPitch`, `…/MaxPitch` | Pitch at the first and at the last point |

`MaxValue`, `AutoPitch` and `RefPitch` stand in the stock files, but the game does not read them.

For each sample, with the current value `v`:

- **Volume** is interpolated linearly between the points. Outside them it is 0, except below the first point of the first sample and above the last point of the last sample, where the volume and the pitch of that point hold.
- **Pitch** = `MinPitch + (v − first) / (last − first) × (MaxPitch − MinPitch)`, where `first` and `last` are the values of the first and last point.
- Both are multiplied by a volume and a pitch from the caller, then sent with 654 and 659; position and velocity go with 660 and 661.

| Used for | Layers | Samples per layer |
| -------- | ------ | ----------------- |
| Engine, transmission | 0 on throttle, 1 off throttle | 10 |
| Tyres | 0 | 3 |
| Wind | 0 and 1, played together | 3 |
| Brakes | 0 | 2 |

In memory a sample has 80 bytes: `0x0` buffer handle, `0x4` point count, `0x8` 8 values, `0x28` 8 volumes, `0x48` `MinPitch`, `0x4C` `MaxPitch`. The mix reads all but the buffer handle each frame, so the rest can be changed while driving (derived). The buffer is given to the source only at load: change it with 658.

## `sfx.cfg`

### Engine: `engines\<id>\sfx.cfg`

Read by `0x56ae0` and `0x51460`. "Used" says whether a stock engine has the key.

| Key | Default | Meaning | Used |
| --- | ------- | ------- | ---- |
| `engine/scl` | | Layer file in the engine's folder | yes |
| `engine/max_rpm` | | The layers' value is rpm / `max_rpm` | yes: 8000 (`r_edrive`) to 21000 (`f100`, `kz1`) |
| `engine/min_distance` | | Reference distance: full gain up to here, in metres | yes |
| `engine/rolloff_factor` | 1 | How fast the gain falls beyond it | no |
| `engine/pos/x`, `y`, `z` | | Position on the kart | yes |
| `engine/idlethrottle` | | Throttle that counts as 0 for the mix | no |
| `engine/blend_exp` | 1 | Exponent of the on/off throttle mix | no |
| `engine/limiter/wav`, `volume` | volume 1 | Loop played while the rev limiter cuts | only `s_fs250` (0.8) |
| `transmission/…` | | `scl`, `max_rpm`, `min_distance`, `rolloff_factor`, `pos/…` and `blend_exp` as above, for a sound driven by the output shaft | no |
| `transmission/torque/min`, `max` | | Torque that counts as throttle 0 and 1. The game never fills in the torque (`0xB4` [below](#what-plays-when)), so it is always 0 | no |
| `gearbox/wav`, `gearbox/out` | | Gear change sounds | `kz1` |
| `gearbox/min_distance`, `gearbox/pos/…` | | As above | `kz1` |
| `starter/wav`, `min_distance`, `pos/…` | | Loop while the starter turns | `kf*`, `m60`, `fs250` |

The WAV files of `transmission`, `gearbox` and `starter` come from `effects\sounds`.

### Kart: `karts\<id>\sfx.cfg`

Read by `0x573e0` and `0x57020`.

| Key | Meaning |
| --- | ------- |
| `engine` | Id of the engine whose `sfx.cfg` to use |
| `tyres` | File in `effects\sounds\sets\` |
| `brakes/scl` | Layer file in `effects\sounds` |
| `brakes/max_rps` | The layers' value is wheel turns per second / `max_rps` |
| `brakes/min_distance` | Reference distance |
| `brakes/rear_pos/x`, `y`, `z` | Position of the rear brake |
| `brakes/front` | `1` if the front wheels brake too |

### Tyres: `effects\sounds\sets\<file>`

Read by `0x55250` and `0x524f0`. Sections `tire_asphalt`, `tire_kerb`, `tire_grass`, `tire_sand`, each with `dry` and `wet`, each with `roll` and `slide`. Keys of a block: `scl`, `speed_factor`, `ref_speed`, `pitch_factor`, `min_distance`, `rolloff_factor` (default 1), `longslip_factor`, and for `slide` also `latslip_factor`.

### Impacts: `effects\sounds\sets\impacts.cfg`

Read by `0x55930` and `0x55520`. Sections `concrete`, `grass`, `sand`, `armco`, `tyreswall`, `wirefence`, `vehicle`.

| Key | Meaning |
| --- | ------- |
| `impactN/wav` | Up to 4 samples, from a light to a heavy hit |
| `impactN/min_distance` | Only one value is kept for the set: the last |
| `impact_volumefactor`, `impact_volumemax` | See [Impacts](#impacts) |
| `scrape/wav`, `min_distance`, `volumefactor`, `pitchrefspeed`, `pitchfactor` | The looped sound of an ongoing contact |

## What plays when

The local kart's slot is at `0x6F8540` + (`0x67AD10` − 1) × `0x9ED8`. The function for a kart, `0x76670(slot + 0x198, 512 struct)`, runs once per frame for each kart whose sounds are on. Its input is the kart's copy of the 512 struct at slot + `0x85A4`, so **the sound follows the 512 struct**, not `RunTelemetry`.

Fields of the 512 struct it reads, beyond the ones in [engine-calls.md](engine-calls.md#the-512-struct):

| Offset | Content |
| ------ | ------- |
| `0xA0` | Throttle the engine gets, 0–1. The limiter sets it to 0, then the idle setting raises it to at least its own value |
| `0xA4` | Engine speed in turns per second |
| `0xA8` | Not 0 while the engine is not running |
| `0xAC` | Limiter level: rises to 1 while the limiter cuts and for 0.1 s after, then falls to 0; either takes 0.1 s |
| `0xB0` | Speed of the gearbox's output shaft in turns per second |
| `0xB4` | Torque of the transmission sound. Always 0: nothing writes it |
| `0xBC` | Gear change since the last read: `1` up and `2` down play `gearbox/wav`, `3`, a failed one, plays `gearbox/out` |
| `0xE0` | `1` while the starter turns |
| `0x47C`, `0x484` | Rear axle: angular speed (rad/s) and brake level |

Per wheel, at + 188 × wheel:

| Offset | Content |
| ------ | ------- |
| `0xF4` | Touches the ground |
| `0xF8` | Surface |
| `0xFC` | Wetness of the surface |
| `0x104` | Contact position |
| `0x168`, `0x16C` | Slip along and across, each divided by a value of the tyre |
| `0x170` | The wheel's load, divided by a quarter of the kart's weight |
| `0x174` | Velocity, 3 floats |
| `0x180`, `0x188` | Angular speed (rad/s) and radius; their product is the wheel's speed (observed) |
| `0x18C` | Brake level |

### Engine

`0x51a70`. With T = throttle, `v` = rpm / `max_rpm`, V = the kart's volume:

- Mix `b` = ((T − idlethrottle) / (1 − idlethrottle), at least 0) ^ `blend_exp`. Without a layer 1, `b` = 1.
- Limiter `L` = `0xAC`, or 0 when below 0.01 or without a limiter sample.
- Layer 0 plays at `b × (1 − L) × V`, layer 1 at `(1 − b) × (1 − L) × V`, the limiter loop at `L × limiter volume × V`.

When the engine is off, its sources are stopped (663). The transmission works the same with its own speed and torque, and never stops.

The gear sounds and the starter play at gain V.

### Brakes

Value = wheel turns per second / `max_rps`, 0–1. Gain = brake level × V × brake volume. The front brakes sound at wheels 0 and 1, the rear brake at `rear_pos`.

### Tyres

`0x55360` and `0x52930`. The surface picks the group:

| Surface id | Group |
| ---------- | ----- |
| 0, 1, 2, 3, 8 | asphalt |
| 4, 7 | grass |
| 5 | sand |
| 6 | kerb |
| 9 (`TRKTURF`) | none: the tyre is silent |

The wet group plays when the wetness is above 0.1. Each wheel has its own sources. With `s` = speed in m/s:

| | Roll | Slide |
| - | ---- | ----- |
| `s` | wheel speed (angular speed × radius) | the larger of wheel speed and the wheel's velocity |
| Value | slip along × `0x170` / `longslip_factor`, as an absolute value | length of (slip along × `0x170` / `longslip_factor`, slip across × `0x170` / `latslip_factor`) |

For both, volume = atan(`s` × `speed_factor`) / (π/2) and pitch = 2 ^ (`pitch_factor` × (`s` − `ref_speed`) / `ref_speed`).

### Wind

`0x511d0`, from the camera function `0x1c300`; the layer file is `aerodynamic/scl` in `misc\view.cfg`. Value `v` = speed / 32 m/s, at most 1.

- Layer 0: volume `aero_volume` × sin(`v` × π/2), pitch 2 ^ (0.3333 × (speed − 20) / 20).
- Layer 1: volume `aero_volume`, pitch 1.

It plays only in the on-board view (`0x408860` = 0, `curview` in section `[view]` of `profile.ini`), not in the other one (1), and not while the pause menu is open. The game writes the pause flag `0x408868` every frame, so a script cannot hold it (observed).

### Impacts

`0x56390(count, contacts)` plays the contacts that engine call 417 (`0x1e6db0`: world, out list, out count, most, reader) returns, up to 20 per frame. The engine keeps the **hits** separately per reader and clears a reader's copy when it is read, so a script that calls 417 takes hits away from the game: reader 1 is the sound, and the game uses 0 as well (`0x93290`, `0xad9b0`). Ongoing contacts are not cleared. Watch the game's own call instead (derived). A contact has 60 bytes:

| Offset | Content |
| ------ | ------- |
| `0x0` | Id |
| `0x4` | `0` a hit, `1` an ongoing contact |
| `0x8`, `0xC` | The two materials |
| `0x10` | Position |
| `0x1C` | Normal |
| `0x28` | Velocity; 0 for a hit |
| `0x34` | Speed of the hit |
| `0x38` | Duration in seconds; 0 for a hit |

A 12 × 12 table at `0x6B092C` turns the two materials into a set, `-1` for none. Only pairs with material 10, a kart, have one:

| Other material | Is (`0x1e7420`) | Set |
| -------------- | --------------- | --- |
| 1 | Asphalt, concrete, kerb, paint; walls of type 0; concrete objects | concrete |
| 2, 3 | Grass and turf; soil | grass |
| 4 | Sand | sand |
| 5 | Walls of type 1, armco (inferred) | armco |
| 6 | Walls of type 2, tyres; tyre objects; a kart's wheels | tyreswall |
| 7 | Walls of type 3, wire fences | wirefence |
| 8, 9 | Hay bales; plastic (walls of types 4 and 5, objects) | armco |
| 10 | A kart's body | vehicle |
| 11 | Another vehicle type, created by engine call 557 (`0x1efbb0`). The game module never calls it | none |

So in the stock table armco and wire fences have the sounds made for them; hay bales and plastic have no set of their own and sound like armco. How the walls were named is in [track-files.md](track-files.md#wall-types), the friction and bounce of the materials in [physics-worlds.md](physics-worlds.md#materials).

- **Hit:** `f` = speed / 25 m/s, at most 1. Of `n` samples it plays number int(`f` × `n`), at most the last, at gain `impact_volumemax` × `f` ^ `impact_volumefactor`.
- **Scrape:** loops at gain atan(speed × `volumefactor`) / (π/2) and pitch 2 ^ (`pitchfactor` × (speed − `pitchrefspeed`) / `pitchrefspeed`).

The sets are at `0x6B07C0`, 7 × 52 bytes in the order concrete, grass, sand, armco, tyreswall, wirefence, vehicle: `0x0` sample count, `0x4` 4 buffer handles, `0x14` minimum distance, `0x18` `impact_volumefactor`, `0x1C` `impact_volumemax`, `0x20` scrape buffer, `0x24` its minimum distance, `0x28` `volumefactor`, `0x2C` `pitchrefspeed`, `0x30` `pitchfactor`.

At most 20 impact sounds play at once (table at `0x6B0B6C`, 20 bytes each: source, seen this frame, in use, contact id, one-shot).

### Hooter

`effects\sounds\Hooter_Go_Loud.wav` is loaded in `0x87260` (source handle at `0x410190`) and played by `0x85550` when a session with id 4–7 starts: qualify heat, second chance heat, prefinal, final. Its gain is the master volume `0x66DE48`, which then applies a second time to every source, so at master 0.5 it plays at 0.25.

### Track sounds: `<id>.ssc`

A track can bring looped sounds at fixed places in `tracks\<id>\<id>.ssc`. No stock track has one.

| Key | Meaning |
| --- | ------- |
| `numsources` | Number of sounds |
| `sourceN/data` | WAV file beside the `.ssc`; `*name` takes it from `effects\sounds\` |
| `sourceN/mindistance` | Reference distance |
| `sourceN/pos` | Position: `x, y, z` on one line |

Engine calls 675 (load, `0x2ec480`), 677 (start, `0x2ec850`), 678 (stop, `0x2ec8c0`) and 676 (free, `0x2ec7b0`) handle them as one group; the game's handle is at `0x8F1688`, 0 without a file. A script can load a file of its own: 675 takes `(out handle, file, folder for *)`, the others the handle (observed).

### Reverb: `<id>.env`

A track can define rooms with reverb in `tracks\<id>\<id>.env`, loaded with 679 (`0x2eb270`) and freed with 680 (`0x2ebd50`). No stock track has one, so the stock game has no reverb (derived).

- `numenvironments`, `environmentN/…`: `ID` and the parameters of OpenAL's standard reverb, with these defaults: `Density` 1, `Diffusion` 1, `Gain` 0.32, `GainHF` 0.89, `DecayTime` 1.49, `DecayHFRatio` 0.83, `ReflectionsGain` 0.05, `ReflectionsDelay` 0.007, `LateReverbGain` 1.26, `LateReverbDelay` 0.011, `AirAbsorptionGainHF` 0.994, `RoomRolloffFactor` 0, `DecayHFLimit` 1.
- `numspaces`, `spaceN/…`: a box with `environment` (an `ID`), `pos` (its centre), and either `size` (full lengths) and `rot` or `x_axis`, `y_axis`, `z_axis` (vectors of **half** the length). Vectors are `x, y, z` on one line. A box whose `ID` does not exist has no reverb.

The first box that contains the listener sets the reverb for all sources (`0x2eb1c0`), except those whose buffer has flag bit 1. Outside all boxes there is none.

679 takes only the file name, 680 nothing: there is one set of rooms at a time. A script can load its own on any track (observed: with `DecayTime` 5, a 0.1 s tone had a tail that was still there after 2 s).

### UI sounds

The engine's UI plays them itself (`0x25ada0`), not through the engine dispatcher. A `.mnu` file names them per control, as files in the `ui` folder: `sample1` when the mouse moves over it, `sample2` on a click. A new UI sound stops the previous one. The gain is (1 − `volume_attenuation`) × the UI volume at `0x96D764`. `volume_attenuation` is a key of `ui\ui.ui` (`0x96D760`, stock 0.65). Engine call 252 with `0.0` mutes them (observed).

## Where a kart keeps its sounds

Offsets from the slot. Source and buffer fields hold handles.

| Offset | Content |
| ------ | ------- |
| `0x5FB8` | Brake and tyre sounds are loaded |
| `0x5FBC` | The kart's sounds are on |
| `0x5FC0` | The kart's volume, V |
| `0x5FC4` | Extra brake volume |
| `0x5FC8` | Engine sounds are loaded |
| `0x5FCC` | Engine block |
| `0x6684` | `engine/idlethrottle` |
| `0x6688` | Transmission block |
| `0x6D40`, `0x6D44` | `transmission/torque/min`, `max` |
| `0x6D48`, `0x6D4C` | `gearbox/wav`: source, buffer |
| `0x6D50`, `0x6D54` | `gearbox/out`: source, buffer |
| `0x6D58` | Gearbox position |
| `0x6D64`, `0x6D68`, `0x6D6C` | Starter: source, buffer, position |
| `0x6D78`, `0x6D7C` | Brakes: sample count, 2 samples |
| `0x6E1C` | `brakes/front` |
| `0x6E20` | Front brakes: 2 sources for each of 2 wheels |
| `0x6E30`, `0x6E38` | Rear brake: 2 sources, position |
| `0x6E44` | `brakes/max_rps` |
| `0x6E48` | 8 tyre groups of `0x288` bytes: asphalt dry, asphalt wet, kerb dry, kerb wet, grass dry, grass wet, sand dry, sand wet |

Engine and transmission block (`0x6B8` bytes):

| Offset | Content |
| ------ | ------- |
| `0x0`, `0xC` | Position, `max_rpm` |
| `0x10`, `0x14`, `0x334` | Layer 0: sample count, 10 samples, 10 sources |
| `0x35C`, `0x360`, `0x680` | Layer 1: the same |
| `0x6A8` | `blend_exp` |
| `0x6AC`, `0x6B0`, `0x6B4` | Limiter: volume, source, buffer |

Tyre group: `0x0` four flags, one per wheel on this surface; `0x10` the roll block; `0x14C` the slide block. A block:

| Offset | Content |
| ------ | ------- |
| `0x0` | `1` for roll |
| `0x4`, `0x8` | Sample count, 3 samples |
| `0xF8` | 3 sources for each of 4 wheels |
| `0x128`, `0x12C`, `0x130` | `speed_factor`, `ref_speed`, `pitch_factor` |
| `0x134`, `0x138` | `longslip_factor`, `latslip_factor` |

Karts can also be loaded from definitions kept in memory (`0x6b750`, then `0x6e040`; inferred: the karts of other players). That path has a bug: wet asphalt gets the definition of dry asphalt, so other karts sound dry on a wet track.

## Music (681–686)

The second player streams an Ogg file. The game module uses it for music in the menus: at start, `0x29ef0` lists `music\*.ogg` in the game folder in random order, and the frame function `0x11eed0` plays one after the other with a pause of 1 s. F9 skips to the next. There is no stock `music` folder, so the player is normally idle; files placed there should play (derived).

The last `int` of a screen's entry in the screen table (`0x3E98E0`, 40 bytes each, at `0x24`) decides about music:

| Value | Meaning | Screens |
| ----- | ------- | ------- |
| 1 | plays | `splash`, `main_menu`, `multisetup`, `multi_world`, `view_replay`, `challenge_world`, `photo`, `credits` |
| -1 | stops | `time_trial`, `multi_pit`, `replay`, `connection`, `mtrack`, `mtrackm`, `challenge_pit`, `server_connection`, `testingday_pit` |
| 0 | leaves it as it is | the others |

With several screens open, one `-1` is enough to stop it.

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 681 | `0x16e7f0` | `(out handle, file)` | Opens an Ogg file with Vorbis audio, Theora video or both |
| 682 | `0x16e9f0` | `(handle)` | Plays |
| 683 | `0x16ea40` | `(handle)` | Pauses. The game module does not use it |
| 684 | `0x16ea90` | `(handle, gain)` | Gain, 0–1, multiplied by the master volume |
| 685 | `0x16eaf0` | `(handle)` | Returns `1` while playing |
| 686 | `0x16eb60` | `(handle)` | Closes the file and frees the voice |

- Only one stream with audio can be open; `0x6257A0` is `1` meanwhile, and 681 returns `1`. If a script holds it, the game's music cannot start, and the other way round. Close it with 686.
- The stream is not positioned and gets no reverb.

## OpenAL

The engine loads `soft_oal.dll`, or else `openal32.dll`, at run time (`0x2e95c0`) and writes the devices and the version to `sllog.txt` in the game folder. The library here was OpenAL Soft 1.21.1 with EFX.

| Global | Content |
| ------ | ------- |
| `0x625870` | Module handle of the library |
| `0x625808` | `ALCdevice*` |
| `0x6257F8` | `ALCcontext*`, current on the process |
| `0x978218` | EFX is on |
| `0x625798` | The reverb's auxiliary effect slot |
| `0x6257D0`, `0x62586C` | Voices: pointer to the array (16 bytes each: `0x0` OpenAL source name, `0x4` reserved, `0x8` source object), count |
| `0x6257D8` | Number of source objects |
| `0x625834` | Master volume |
| `0x625838`, `0x625844`, `0x625850` | Listener: position, velocity, orientation |
| `0x6257C8`, `0x6257B8` | Pointers to the tables of sources and buffers |

`0x1c0910(table, handle)` returns the object of a handle. A source object has 96 bytes:

| Offset | Content |
| ------ | ------- |
| `0x0` | Values last given to OpenAL |
| `0x20`, `0x2C` | Position, velocity |
| `0x38`, `0x3C` | Gain, pitch |
| `0x40`, `0x44` | Playing, looped |
| `0x48`, `0x4C` | Reference distance, rolloff factor (both default to 1) |
| `0x50` | Buffer handle |
| `0x58` | Pointer to its voice, 0 for none |

So the OpenAL source that plays a handle right now is the first `int` of that voice. It changes as voices move between sources.

**Function pointers.** The game calls OpenAL only through these pointers in `.data`, so replacing one catches every use, including UI sounds and music, without patching code. Observed for `alSourcef`: with the pointer on an empty function, the gain and pitch of an engine source stayed as they were in OpenAL while the game's own values changed. The game sends a value only when it changes, so one swallowed this way is not sent again.

| RVA | Function | RVA | Function |
| --- | -------- | --- | -------- |
| `0x978220` | `alBufferData` | `0x9782D0` | `alcGetIntegerv` |
| `0x978228` | `alGenBuffers` | `0x9782D8` | `alcCreateContext` |
| `0x978230` | `alGenSources` | `0x9782E0` | `alcMakeContextCurrent` |
| `0x978238` | `alDeleteSources` | `0x9782E8` | `alcGetError` |
| `0x978240` | `alSourceStop` | `0x9782F0` | `alcDestroyContext` |
| `0x978248` | `alSourcei` | `0x9782F8` | `alcCloseDevice` |
| `0x978250` | `alSourceQueueBuffers` | `0x978300` | `alcGetString` |
| `0x978258` | `alSourcef` | `0x978308` | `alGetProcAddress` |
| `0x978260` | `alSource3f` | `0x978310` | `alGenEffects` |
| `0x978268` | `alSourcePlay` | `0x978318` | `alDeleteEffects` |
| `0x978270` | `alSourceUnqueueBuffers` | `0x978320` | `alIsEffect` |
| `0x978278` | `alDeleteBuffers` | `0x978328` | `alEffecti` |
| `0x978280` | `alGetSourcei` | `0x978330` | `alEffectf` |
| `0x978288` | `alGetSourcef` | `0x978338` | `alGenFilters` |
| `0x978290` | `alSourcePause` | `0x978340` | `alDeleteFilters` |
| `0x978298` | `alGetString` | `0x978348` | `alIsFilter` |
| `0x9782A0` | `alGetError` | `0x978350` | `alFilteri` |
| `0x9782A8` | `alListener3f` | `0x978358` | `alFilterf` |
| `0x9782B0` | `alListenerfv` | `0x978360` | `alGenAuxiliaryEffectSlots` |
| `0x9782B8` | `alSource3i` | `0x978368` | `alDeleteAuxiliaryEffectSlots` |
| `0x9782C0` | `alcOpenDevice` | `0x978370` | `alIsAuxiliaryEffectSlot` |
| `0x9782C8` | `alcIsExtensionPresent` | `0x978378` | `alAuxiliaryEffectSloti` |

**Sound update.** `0x2ebe10` runs once per frame, after the game module's frame. It looks for ended one-shots at most every 30 ms, hands out the voices, sends changed values to OpenAL (`0x2e9de0`), then updates listener, reverb and stream.

- OpenAL gets gain × master volume.
- The z axis of positions and velocities is **negated** for OpenAL. A script that places its own OpenAL source must do the same.

**Device rebuild.** After a change of the display mode, `0x1aaf60` closes the device and context, opens them again and fills all buffers from memory. Handles stay valid; OpenAL names, the device and the context a script kept do not. Loops go on, one-shots are stopped. Observed with a real change of the mode (engine call 61, to 1024 × 576): the device at `0x625808` was new, the pointers behind the buffer and source handles stayed the same, and 662 still returned `1` for a looping source. What else a mode change replaces is in [lifetimes.md](lifetimes.md#change-of-the-display-mode).

### Details of the basic calls

These add to [engine-calls.md](engine-calls.md#sound-651686):

| Id | Finding |
| -- | ------- |
| 651 (`0x2e9530`) | `(gain)`: master volume. The engine keeps it as a `float` at `0x625834` (observed) |
| 659 | Pitch (OpenAL's `AL_PITCH`; observed) |
| 661, 674 | Velocity of a source and of the listener, for the Doppler effect. The listener gets the camera's velocity |
| 673 | Six floats: the forward vector, then the up vector |
| Buffer flag bit 0 | The OpenAL source sits at the listener, with no rolloff |
| Buffer flag bit 1 | 653 and 663 act at once instead of at the next sound update, and the source gets no reverb |

## Where the files are looked up

All of these files are opened with `0x1bc200`, which tries a plain file first and the `.pkz` archive after that. So a loose `effects\sounds\<name>.wav` in the game folder should win over the one in `effects.pkz` (derived; not tried). An engine or kart of one's own brings its own `sfx.cfg` and samples.

Sounds and `sfx.cfg` are **not part of the comparison when joining a server**, so a changed sound should not keep a player out (read; not tried on a server). What is compared is in [content-files.md](content-files.md#matching-between-players); more on loose files in [live-swaps.md](live-swaps.md#loose-files-against-packed-ones).

## Runtime check

Runtime check (2026-12-22, `release14`), with the probe on the test track, karts `c_kf1`, `c_kz1` and `c_fs250`, alone, at master volume 0 or 0.001. The probe counted and traced engine calls, read and wrote the fields above, and called engine calls and OpenAL's `alGetSource…`. Gains and pitches were compared with the formulas by calculation. What does not happen without a driver (slides, surfaces, gear changes, starter, limiter, single contacts) was tested by writing the values into the kart's copy of the 512 struct, or into a contact, and calling the game's function (`0x76670`, `0x56390`).

- **Per frame on track.** 653, 654 and 659 came 31 times each, 660 and 661 28 times, 663 71 times, 672–674 once.
- **Start.** 652 and 651 came once, 668 64 times, 679 and 675 once each; 669, 671 and 681–686 never.
- **Engine.** Throttle 0.2083 at 2141 rpm: the first sample of layer 0 had gain 0.2083 and pitch 0.6473, the first of layer 1 gain 0.7917 and pitch 0.8398, the others 0, as calculated.
- **Rolling.** At 12.62 m/s, gain 0.612 and pitch 0.926, as calculated; four other speeds fit too (the layer file's volume near no slip is 0.8).
- **Slide.** With slips 2 and 1.5, load 1 and 10 m/s, the two samples of a wheel had gains 0.7023 and 0.1394 and pitch 0.9013, as calculated.
- **Surfaces.** With ids 0, 4, 5, 6 and 7 the sources of the group in the table played, with 9 none. Wetness 0.05 played the dry group, 0.5 the wet one.
- **Gears, starter, limiter.** `0xBC` = 1 and 2 played `gearbox/wav`, 3 `gearbox/out`; `0xE0` = 1 played the starter. Limiter level 0.5 on `c_fs250` gave the limiter gain 0.4 and halved layer 0.
- **Rear brake.** At 49.76 rad/s and level 0.579, the two samples had gains 0.0663 and 0.5127, as calculated.
- **Wind.** At 10.48 m/s, gain 0.2362 and pitch 0.8957, as calculated.
- **Impacts.** Hitting the concrete wall at about 33 m/s played the fourth concrete sample at once, and the scrape sample. The next hit, at about 19 m/s, played the fourth as well.
- **Single contacts.** A hit at 12.5 m/s played the third of four concrete samples at gain 0.7071; a scrape at 5 m/s had gain 0.5 and pitch 0.8409, as calculated. Material 5 played the `armco` set, 7 the `wirefence` set, 11 and a pair without a kart nothing.
- **Device rebuild.** Setting `0x3EF4C4` to `1` gave a new device and context, and an engine source kept its handle and played on. Engine call 61 with 1024 × 576 did the same to a silent looping source of the probe's own.
- **Muting.** With the kart's volume at 0, the engine's gains were 0 and the wind's was not. With `aero_volume` at 0 the wind's was 0. With `speed_factor` at 0 the rolling gain was 0. With `0x6B0CFC` at 0, driving into the wall sent no 658; set back to 1 with the kart still at the wall, the scrape started.
- **Replacing.** After 668 into a new buffer and 658 on an engine source, the OpenAL source was playing the new buffer at gain 0.0002083 (0.2083 × master 0.001) and the game's pitch.
- **One-shots.** A one-shot at gain 0.0005 still counted as playing after 9 s, got a voice when raised to 0.5 and had ended 2 s later. With buffer flags 3 it did not play at 0.0005, and 653 and 663 changed 662 at once at 0.5.
- **Wind and view.** With `0x408860` = 1 the three wind sources got no 653; with 0 they did.
- **UI.** `0x25ada0` with sound 1 sent no engine call; its source had gain 0.35, and 0 after 252 with `0.0`.
- **`.ssc`.** 675 loaded a file with two sounds, one from `effects\sounds`; positions and distances were as written. 677, 678 and 676 started, stopped and freed them.
- **`.env`.** 679 loaded a file with one environment and two boxes: the effect existed, the defaults were as listed, the axes were half the size. Which reverb was in use could not be read from OpenAL.
- **Ogg.** 681 opened a 4 s Vorbis file from an absolute path. After 684 with 0.5 and 682, 685 returned `1` and the OpenAL source had gain 0.0005. A second 681 returned `1`. About 6 s after the start, 685 returned `0`. 686 freed the voice.

Not covered: anything audible (measured later, see [below](#runtime-check-of-the-recorded-mix-2026-12-22-release14)), multiplayer and replays, a real gear change, slide or limiter cut while driving, `.ssc` and `.env` files loaded by a track, the `music` folder, and loose files in the game folder.

## Record the mix

OpenAL Soft can write what it would send to the sound card into a WAV file instead. Set these environment variables for the game's process only; no file of the game changes:

| Variable | Value |
| -------- | ----- |
| `ALSOFT_DRIVERS` | `wave` |
| `ALSOFT_CONF` | Path of a text file with `[general]` `channels = stereo`, `sample-type = float32`, `frequency = 48000`, `hrtf = false`, `output-limiter = false`, and `[wave]` `file = <path>.wav` |
| `ALSOFT_LOGFILE`, `ALSOFT_LOGLEVEL` | Optional: a log, and `3` |

The file grows in real time and can be read meanwhile. A change of the display mode starts it again from the beginning. With `output-limiter` off and floats, values above 1 are kept, so levels compare. To measure pitch, give a source a pure tone (666, 668, 658) and look for the peak.

## Runtime check of the recorded mix (2026-12-22, `release14`)

Method: a game started by the probe with the variables above, master volume 1 unless noted, `c_kf1` on the test track. Parts of about 1 s were measured: level as root mean square (RMS, left / right) and the strongest frequencies. A second check with scripts of its own, in new games, repeated all rows but the brakes; there the wind did not stand out from the test tones on the tyres. Compare levels only within a row: they depend on where the kart stands and which way the driver looks (the same idle gave 0.148 / 0.056 and 0.247 / 0.042). A sound to one side is in that channel only, so measure both. This shows what OpenAL puts out; nobody listened, and a sound card and speakers add their own.

| Check | Measured |
| ----- | -------- |
| Master volume 1, 0.5, 0 | idle at 0.148 / 0.056, 0.069 / 0.026, exact silence |
| Kart's volume 1, 0.5, 0 at throttle 1 | 0.240, 0.127, 0.000 left |
| Own 1 kHz sample on all 10 engine sources, idle at 35.69 rps | peaks at 839.8 and 647.3 Hz, the pitches 0.8398 and 0.6473 calculated for the two layers. Nothing else was left of the engine |
| Limiter (`0x23C20`) at 100, 150, 200 rps, clutch torque 0 | the engine stayed at that speed within 2 rps, and the strongest tone was 927, 1005 and 1203 Hz |
| Motor, water and cylinder at 50 and 100 °C | from idle to 150 rps in 0.21 and 1.40 s, so a hot engine is heard as a slower run-up |
| Own sound with buffer flags 0 to 3, a tone of 0.1 s, no reverb | same level, silent 50 ms after the end |
| The same with an `.env` of one's own | flags 0 and 1: the same tail, 0.039 at 50 ms and 0.009 at 1 s. Flags 2 and 3: no tail of their own. After 680: none |
| Place around the listener | in front both sides equal; 1 m to the side only that side; behind both equal, weaker than in front (0.029 against 0.042). 1, 2, 10, 50 m in front: 0.0420, 0.0210, 0.0042, 0.0008. With flag bit 0 always the same |
| Source velocity 20 m/s away, towards | 1 kHz becomes 945 and 1062 Hz: the Doppler effect at about 343 m/s |
| 40 loops of one's own, each with its own tone and a falling gain | exactly the 32 loudest are in the mix. When the first 20 stopped, the other 20 were |
| Device rebuild (`0x3EF4C4` = 1) | a loop has the same level and frequency before and after; replaced engine samples stay replaced |
| Tyres at 11 m/s, 1 kHz sample in the dry asphalt group, 3 kHz in the wet one | dry: only 1 kHz × 0.91. About 2 s after 337 with 1: only 3 kHz × 0.91. After 337 with 0: 1 kHz again |
| Wind 0, 0.5, 1 at 11 m/s, with the tyres | 0.059, 0.075, 0.108 |
| Brakes, 3 kHz sample, extra brake volume 1, 0.5, 0 | 0.122, 0.061, 0 |
| A hit at 12.5 m/s on concrete, armco, wire fence | peaks 0.41, 0.40, 0.40, all to one side 0.69, 0.68, 0.67; with `0x6B0CFC` = 0 silence |
| UI sound, 252 with 1, 0.5, 0 | peaks 0.147, 0.074, 0 |
| Ogg file, 684 with 1 and 0.5 | 0.503 and 0.252; silence after 686 |

Not covered: sounds of other players' karts over the network, real gear changes, a replay, and how pleasant or natural any of it is.

## Unknowns

- How natural replaced sounds, reverb and changed volumes seem to a player. Only the output was measured.
- What the game uses the Theora part of 681 for.
