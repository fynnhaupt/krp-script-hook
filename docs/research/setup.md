# Kart setup

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis (IDA Pro / Hex-Rays export), the stock kart files in `karts.pkz`, and a [runtime check](#runtime-check). Read in the code unless marked "inferred" or "observed".

What a kart setup is, how to read and change it from a script, what each value means, and how setups are stored. Offsets are decimal unless they start with `0x`. The engine calls below go through the engine dispatcher, see [game-state.md](game-state.md#architecture-engine-and-game-module).

## What a script can do

| Task | How |
| ---- | --- |
| Read the local kart's setup | Engine call 489 with the vehicle handle (`0x66D148`) and a 204-byte buffer (observed). Or read it from the kart slot at `+0x9BF8`, which needs no call (observed) |
| Read a player's setup on the server | [the server's entry](server-scripting.md#setups) at `+0x1864` |
| Read another player's setup | Kart slot `+0x9BF8`, filled from the network once the other game has sent it with 860 ([observed](two-drivers.md#what-the-other-player-sees)) |
| Learn what a kart offers: names, limits, steps | Engine call 490, 7,520 bytes: the [kart description](#kart-description) |
| The same for a kart nobody drives | Create it from its files with engine call 524, read it with 527, destroy it with 528 (observed) |
| Change the setup | Read it (489), change indexes, write it with engine call 487 (observed). Some values act at once, others when the kart is next placed: [When a value takes effect](#when-a-value-takes-effect) |
| Change brake bias or radiator cover while driving | Engine calls 502 and 503: they act at once, as the player's keys do (observed) |
| Load a setup by name, as the game does | Call `0x84c20` with the name: it reads the file, applies the server's rules, writes it into the kart, and tells the server (observed offline) |
| Take another tyre set, keep to the garage's rules | [What the garage allows](#what-the-garage-allows) |
| Load or save a file anywhere | Engine calls 485 and 486 take a full path (observed) |
| Write a setup file from outside the game | The format is plain, with no checksum: [Setup files](#setup-files) (observed) |
| Read live tyre temperature, wear, pressure, fuel | Engine call 491 (observed) |
| Change to another tyre type while driving, such as wet tyres | Engine call 488 (observed), see [When a value takes effect](#when-a-value-takes-effect) |
| Fit fresh tyres, or set their wear | Engine calls 492 and 493 (observed) |

Take care:

- **There are two structs.** The **setup record** (708 bytes) holds what the player chose, as indexes. The **kart description** (7,520 bytes, calls 490 and 527) holds what can be chosen, plus engine data. The description isn't the setup.
- **Check every index yourself.** Call 487 checks nothing. The numeric ranges are clamped when used (observed: fuel index 99 gave a full tank, and 489 still returned 99). The others (names, sprockets, gears, axle, tyre type, tyre set) are used as array indexes, so a wrong one reads foreign memory.
- **The game's own copy is separate.** `0x66C8A0` holds the setup the garage opens with. Call 487 doesn't update it, so the garage shows, and "Done" writes back, the old setup. Update both, or use `0x84c20`.
- **The game overwrites a script's setup** when it loads the session's setup (from game event 25) and on the garage's "Done".
- **Online, the server isn't told** about a setup written with 487 alone; the game follows 487 with engine call 860. Rules such as a fixed setup are applied by the client. Leave a server's rules alone: respect `0x67BA40` and `0x67BA44`.

## Values are indexes

Most values are an index into a **range** of 16 bytes:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0` | `float` | minimum |
| `4` | `float` | step |
| `8` | `int` | highest index: `round((max - min) / step)`, or `0` if the step is below 0.0001 (`0x1e9490`) |
| `12` | `int` | default index |

Value = minimum + index × step, with the index clamped to `0`…highest (`0x1e9500`). The other values are an index into a list of names or tooth counts, starting at `0`.

## Setup record

708 bytes: 51 `int`, the notes, a flag. Call 489 returns only the first 204 bytes.

| Index | Byte offset | Value | Vehicle offset |
| ----- | ----------- | ----- | -------------- |
| 0 | 0 | fuel | `0x23950` |
| 1 | 4 | brake bias | `0x23A20` |
| 2 | 8 | brake leverage | `0x23B84` |
| 3 | 12 | steer ratio | `0x24F54` |
| 4 | 16 | Ackermann | `0x24E50` |
| 5, 6 | 20, 24 | caster left, right | `0x2534C`, `0x25418` |
| 7 | 28 | toe | `0x254BC` |
| 8, 9 | 32, 36 | camber left, right | `0x25324`, `0x253F0` |
| 10, 11 | 40, 44 | ride height front, rear | `0x25508`, `0x2550C` |
| 12, 13 | 48, 52 | track width spacers front, rear | `0x254E0`, `0x254E4` |
| 14–23 | 56–92 | gear ratios of gears 1–10; only as many as the kart has gears count | `0x24168` + 4 × gear (from 0) |
| 24 | 96 | front sprocket | `0x244C0` |
| 25 | 100 | rear sprocket | `0x2465C` |
| 26 | 104 | tyre type (compound) | `0x22E3C` |
| 27 | 108 | tyre set, over the sets of all types | `0x37AE4` |
| 28 | 112 | tyre stagger. Only the loader for another vehicle type fills it (`0x223390`, `tyresettype%d/staggersetting`); `0` on karts | in the tyre type, `0x5D18` + `0x5D00` × type |
| 29–32 | 116–128 | tyre pressure front left, front right, rear left, rear right | `0x25524`, `0x25D8C`, `0x265F4`, `0x26E5C` |
| 33, 34 | 132, 136 | front, rear hubs | `0x237B4`, `0x238D8` |
| 35 | 140 | rear axle | `0x24940` |
| 36–38 | 144–152 | front, middle, rear bar | `0x23448`, `0x23544`, `0x23640` |
| 39–43 | 156–172 | front crash bar, sidepod bars, rear crash bar, floor pan, seat mount: `0` tight, `1` loose | `0x23648`, `0x23658`, `0x23668`, `0x23678`, `0x23688` |
| 44, 45 | 176, 180 | seat position horizontal, vertical | `0x238F0`, `0x23908` |
| 46 | 184 | seat stays, `0`–`2`; the garage shows twice the number | `0x23910` |
| 47 | 188 | idle | `0x23C18` |
| 48 | 192 | carburettor | `0x23CC8` |
| 49 | 196 | radiator cover | `0x23D78` |
| 50 | 200 | rear wing; no stock kart has one | `0x249FC` |
| — | 204 | notes, `char[500]` | — |
| — | 704 | `int`: `1` if the garage lets left and right differ, `0` if it changes them together | — |

Vehicle offsets are from the engine's vehicle object. Ballast isn't in the setup: see [Ballast](#ballast).

## Kart description

7,520 bytes (`0x1D60`), filled by `0x1dc8a0`. "Names" are fixed-width texts, one after the other. Lengths are in metres, angles in degrees, pressures in kPa, engine speeds in revolutions per second, temperatures in °C.

| Offset | Content |
| ------ | ------- |
| `0` | `int`: `1` if the kart is electric |
| `4` | `float`: sum of the battery packs' capacity (`2.5` for `r_ekart`, observed) |
| `8` | range: fuel, litres |
| `24`, `28` | steer ratio: count, then up to 4 names of 20 bytes |
| `108`, `112` | Ackermann: count, up to 4 names of 20 bytes |
| `192`, `208` | ranges: caster left, right |
| `224` | range: toe |
| `240`, `256` | ranges: ride height front, rear |
| `272`, `288` | ranges: camber left, right |
| `304`, `320`, `336`, `352` | ranges: pressure front left, front right, rear left, rear right, for the tyre type of the setup passed in |
| `368`, `384` | ranges: spacers front, rear |
| `400`, `404` | front hubs: count, up to 10 names of 20 bytes |
| `604`, `608` | rear hubs, as the front ones |
| `808`, `812` | axles: count, up to 20 of `{int diameter in mm, char[20] stiffness}` |
| `1292`, `1296` | front bar: count, up to 10 names of 20 bytes |
| `1496`, `1500` | middle bar, the same; count `0` on all stock karts |
| `1700`, `1704` | rear bar, the same |
| `1904`, `1920` | ranges: seat horizontal, vertical |
| `1936` | `int`: braking system, `0`, `1` or `2`; only `2` has a brake bias |
| `1940` | range: brake bias, `0`–`1` |
| `1956`, `1960` | brake leverage: count, up to 3 names of 100 bytes |
| `2260`, `2276`, `2292` | ranges: idle, carburettor, radiator cover |
| `2308`, `2312` | tyre types: count, up to 6 of 148 bytes: name `char[100]`, at `+100` `int` tyres in a set (`4`), at `+104` `int` number of tyre sizes for stagger and their radii (`0` for karts). The number of sets of a type isn't here: count them in the next row |
| `3200`, `3204`, `5704` | tyre sets: count (up to 25), names of 100 bytes ("Medium 1"), and `int[25]` with each set's type |
| `5804`, `5808` | gear ratios: count, up to 100 pairs of `int` tooth counts |
| `6608`, `6612` | front sprockets: count, up to 100 `int` tooth counts |
| `7012`, `7016` | rear sprockets, the same |
| `7416` (`0x1CF8`) | `int`: if not `0` (and the kart is not electric), the garage shows its general page with the row "Rear" under "Wings" (`0xda5b0`). Never written by 490: it keeps what the buffer held (observed), which is `0` in the garage's copy. With `1` poked into that copy at `0x5678F8` before the garage opens, the row appears (observed) |
| `7420` (`0x1CFC`) | range: rear wing (inferred: the page compares the setting with its highest index at `7428`, `0xd4ce0`). Never written by 490 either |
| `7436` (`0x1D0C`) | `int`: `1` with a movable wing |
| `7440` (`0x1D10`) | `int`: number of gears, `0` without a gearbox |
| `7444` (`0x1D14`) | `int`: `2` with a gearbox, else `1` with a clutch, else `0` (all three observed) |
| `7448` (`0x1D18`) | `float`: idle speed |
| `7452`–`7460` (`0x1D1C`–`0x1D24`) | `int` number of rev limiters, then two `float` limiter speeds |
| `7464` (`0x1D28`) | `float`: maximum engine speed |
| `7468` (`0x1D2C`) | `float`: shift speed |
| `7472` (`0x1D30`) | `int`: `1` if the radiator cover can be adjusted |
| `7476` (`0x1D34`) | `float`: best engine temperature |
| `7480`, `7484` (`0x1D38`, `0x1D3C`) | `float`: temperature alarm, low and high |
| `7488` (`0x1D40`) | `float`: 1 / the engine's primary ratio |
| `7492`, `7496` | `float`: front, rear tyre radius |
| `7500`, `7504` | `float`: front, rear track width without spacers |
| `7508` (`0x1D54`) | `float`: the seat's reference distance to the frame |
| `7512` (`0x1D58`) | `float`: spindle length |
| `7516` | no code found writes or reads it; `0` in every dump. In the garage's copy other data starts here, so it is probably only padding (inferred) |

This settles the fields behind `EventInit` (see [plugin-data.md](plugin-data.md)):

| `EventInit` | Meaning |
| ----------- | ------- |
| `0x12C` | `0` no clutch, `1` clutch, `2` gearbox |
| `0x130` | number of gears |
| `0x134`, `0x138`, `0x13C` | maximum, first limiter, and shift speed in RPM |
| `0x140` | `1` if the radiator cover can be adjusted |
| `0x144`, `0x148`, `0x14C` | best engine temperature, low alarm, high alarm |
| `0x150` | largest fuel load in litres |

`RaceAddEntry` `0x198` and `0x19C` are the number of gears and the maximum RPM.

## Engine calls

All take a vehicle handle (from engine call 479) first, unless noted. They return `0` on success. Structs and arrays are passed by pointer; a single `float` goes through the dispatcher as a `double`.

| Id | Function | Wrapper | Other arguments | Does |
| -- | -------- | ------- | --------------- | ---- |
| 483 | `0x1db4e0` | `0x160590` | mode | Holds the vehicle where it stands: `1` on all axes, `2` with the height free, `0` lets go. Another mode does nothing while it is held: call it with `0` first. See [Holding a kart](physics.md#holding-a-kart). The garage uses mode `2` on the preview kart |
| 485 | `0x1dc5d0` | `0x15fe80` | record out (708), path | Clears the record and loads a setup file. If the path is empty, the file is missing, or it is for another kart, fills in the kart's defaults and returns `1` (observed) |
| 486 | `0x1dbc00` | `0x15fec0` | record, path | Writes a setup file. Returns `1` if it can't open it |
| 487 | `0x1dc2e0` | `0x15ff00` | record | Writes the record's indexes into the vehicle. If the tyre set isn't of the given type, picks the least worn set of that type |
| 488 | `0x1dc3d0` | `0x15ff30` | record | Writes the record, and puts fuel, tyre type and set, pressures, toe, camber and caster into effect at once. The rest waits as after 487. Unlike 487, it doesn't correct a tyre set of another type. The game uses it only for the garage's preview kart, but it works on the driven kart too (observed for the tyres) |
| 489 | `0x1db790` | `0x15ff60` | record out (204 bytes) | **Reads** the vehicle's setup |
| 490 | `0x1dd600` | `0x15ff90` | record or `0`, description out (7,520) | Fills the kart description. The record only selects whose tyre type the pressures and radii are for |
| 491 | `0x1dd650` | `0x15ffd0` | out (164), tyre set: `0` the current one, else counted from `1` | Live values, below |
| 492 | `0x1dd990` | `0x160010` | tyre set, counted from `1` | Fresh tyres: clears that set's temperature and wear. Where tyre sets are limited it does nothing and returns `1` |
| 493 | `0x1dda60` | `0x160040` | tyre set, counted from `1`; 12 `float` | Sets the wear of a set, 3 values per wheel, `0`–`1` (observed). The client uses it for what the server sends (`0x86ea0`) |
| 502 | `0x1dde40` | `0x160250` | `float` | Sets the brake bias in effect, `0`–`1`; acts only with braking system `2` |
| 503 | `0x1ddea0` | `0x160290` | `float` | Sets the radiator cover in effect, clamped to the kart's range |
| 514 | `0x1e03e0` | `0x160800` | two files, 7 texts out; no handle | Reads the ids of a kart's parts: chassis, engine, tyres, driver from the kart file, front bumper, sidepods, rear bumper from the bodywork kit's file. Either file may be `0`. Returns `1` if it can't read one (observed) |
| 515 | `0x1e0e50` | `0x160890` | 11 `int` out, 9 files; no handle | Adds up 16-bit checksums over the kart's files and the files they name. The result goes to the server (`0x8f2d0`) |
| 524 | `0x1e04f0` | `0x1609d0` | handle out, 9 files | Creates a vehicle in a second pool, `0x96C4C0`, that isn't simulated. The game keeps one per kart (slot `+0x9EBC`), and others for previews. The files are those of the kart, bodywork kit, chassis, engine, tyres, driver, front bumper, sidepods and rear bumper, as paths like `karts\c_mini60\c_mini60.cfg` (observed). The driver's file is the physics file whose id the kart file names under `driver`, such as `driver\senior.cfg`; with `driver\driver.cfg` the call returns `1` (observed). [Example of the nine files](kart-models.md#the-nine-files-of-524) |
| 525 | `0x1e0690` | `0x160a70` | record out | The kart's default setup, for a vehicle of that pool. Writes only the gears the kart has, and no notes or flag, so clear the record first (observed) |
| 526 | `0x1e09a0` | `0x160aa0` | [512 struct](engine-calls.md#the-512-struct) out, pose, record | Places the parts of a vehicle of that pool for a pose and a setup, and writes the result into the 512 struct. The pose is 132 bytes: a 4×4 matrix, then chassis flex, wheel rotation and speed, front wheel angles, steer and radiator cover, see [The pose of 526](kart-models.md#the-pose-of-526). The call neither clears nor fills the whole struct, so clear it before the first use: leftovers in it crashed the game when the kart was drawn (observed). Of the setup it uses what can be seen: steer ratio, Ackermann, toe, camber, caster, ride height, spacers, tyre set, radiator cover (observed for tyre set, and for steer ratio and camber together) |
| 527 | `0x1e0b50` | `0x160af0` | description out (7,520) | As 490 without a record, for a vehicle of that pool (observed). With the handle at `+0x9EBC` of a kart slot it gives any kart in the session its description, also another player's (observed with a [simulated driver](two-clients.md#simulating-other-drivers)) |
| 528 | `0x1e0b90` | `0x160b20` | — | Destroys a vehicle of that pool (observed) |
| 840 | `0x2ffc10` | `0x163180` | type `0`, data, 840, player; no handle | Shares a setup with a player |
| 858 | `0x300320` | `0x163350` | entity id (slot `+0x8594`), size out, data out; no handle | The setup received for another player's kart |
| 860 | `0x3003a0` | `0x163390` | entity id of the local kart (slot `+0x8594`), 708, record; no handle | Sends the setup to the server (network message 26) |

Live values of call 491:

| Offset | Content |
| ------ | ------- |
| `0` | `float`: fuel in litres, or battery charge |
| `4` | 4 `int`: the wheels' tyre numbers, `0`–`3` |
| `20` | 12 `float`: tyre temperature, 3 per wheel, of the chosen set |
| `68` | 12 `float`: tyre wear, 3 per wheel, of the chosen set |
| `116` | 4 `float`: a second temperature per wheel (inferred: inside the tyre) |
| `132` | 4 `float`: pressure in kPa, warm |
| `148` | `float`: brake bias in effect |
| `152` | `float`: radiator cover in effect |
| `156` | `int`: current tyre set, counted from `0`, whichever set was asked for |
| `160` | `float`: twice the kart's `steer/ratio/maxsteer` (`180` observed) |

Wheels are in the order front left, front right, rear left, rear right.

## When a value takes effect

After call 487:

| When | Values |
| ---- | ------ |
| At once, in the next physics step | steer ratio, Ackermann, ride height, spacers, hubs, axle, bars, tight/loose parts, seat position and stays; part of brake leverage |
| When the kart is next placed (engine calls 481, 482) | sprockets, gears, idle, carburettor, radiator cover, toe, camber, caster, brake bias; the rest of brake leverage (all observed) |
| When it is reset (482) | fuel, tyre type and set, tyre pressure (observed), wing |

Driving out of the pits resets the kart, so every value counts from then on. Of the values that act at once, steer ratio and front spacers were checked in the game; the others are read.

A reset also puts the tyres back to the starting temperature. It clears the wear of the fitted set if the tyre change aid is on (`0x66DE9C`, `autotyreschange` in the profile's `[aids]`, on by default) and tyre sets aren't limited (observed with the aid on and off).

For brake bias and radiator cover, engine calls 502 and 503 act at once. They leave the index alone, so the next placing brings the setup's value back. The game makes the same calls when the player uses the keys for them; with a "direct" axis for one of them, it sets that value every frame (`0x91b20`).

Engine call 488 puts another tyre type on the player's kart at once, while driving (observed on the KF1: from medium to wet). Read the record with 489, set index 26 to the type and 27 to a set of that type, and write it back; [live-conditions.md](live-conditions.md#tyres) has the steps and the effect on grip.

- The change stays after going to the pit and starting again (observed). Write both values to `0x66C8A0` `+104` and `+108` too, or the garage shows the old tyres and "Done" puts them back.
- 488 also sets the fuel to the full load of the record's fuel index, and the pressures to their cold values (read). To keep the fuel, write the litres from call 491 back to the working value below.

For other values, a script can write the vehicle's working value instead of the index. Of these, only the sprocket ratio was changed in the game (observed: the kart ran the new ratio straight away); the others were only read.

| Vehicle offset | Type | Working value |
| -------------- | ---- | ------------- |
| `0x23958` | `double` | fuel in litres |
| `0x24690` | `double` | sprocket ratio, front teeth / rear teeth |
| `0x25528` + `0x868` × wheel | `float` | cold pressure in kPa; the current pressure follows at `+4` |
| `0x23920` | `float` | ballast in kg |

## Stock karts

From the stock kart files. A mod may use other values: read the kart description instead of relying on these. "Default" is the value, not the index.

| Value | Range | Step | Default | Exceptions |
| ----- | ----- | ---- | ------- | ---------- |
| Fuel | 1–9 l | 1 | 9 | mini: 1–3, default 3 |
| Steer ratio | MIN, STD | | STD | mini: STD, MAX |
| Ackermann | MIN, STD, MAX | | STD | |
| Caster | 10–21° | 1 | 21 | mini: 5–15, default 15 |
| Camber | −2–0.8° | 0.4 | −0.8 | |
| Toe | −3.6–3.6 mm | 0.6 | −1.2 | mini: ±7.2, step 1.2, default −2.4 |
| Ride height front | −15–15 mm | 1 | 0 | |
| Ride height rear | 0–30 mm | 5 | 15 | |
| Spacers | 0–50 mm | 5 | front 30, rear 40 | |
| Tyre pressure | 40–100 kPa | 5 | 60 | 60 cc mini: 80–120, default 100 |
| Brake bias | 0–100 % | 1 | 50 | only karts with braking system 2 |
| Brake leverage | low, med, high | | med | mini: low, med |
| Front hubs | Mg 50, 75, 95 mm; Al 50, 75 mm | | Mg 75 | mini: Mg 75, 95; Al 60, 75 |
| Rear hubs | Mg and Al, each 75, 90, 110, 120 mm | | Mg 90 | mini: Mg 77, 92, 115, 148; Al 77, 92; default Mg 92 |
| Axle | 50 mm: hard, medium, soft, super soft | | medium | mini: 30 mm, default soft |
| Front, rear bar | out, flat, vertical | | front flat, rear out | |
| Seat horizontal | ±50 mm | 10 | 0 | |
| Seat vertical | −20–50 mm | 10 | 0 | |
| Idle | 0–0.25 | 0.01 | 0 | none on the electric kart |
| Carburettor | 0.047–0.068 | 0.003 | 0.059 | Formula 100: 0.068; none on the electric kart |
| Radiator cover | 0–0.6 | 0.05 | 0.3 | none on the 60 cc mini and the electric kart |

| Class | Front sprocket (default) | Rear sprocket (default) | Tyre types, 4 sets each |
| ----- | ------------------------ | ----------------------- | ----------------------- |
| KF1 | 10–13 (12) | 71–87 (80) | Soft, Medium (default), Wet |
| KF3 | 10–13 (12) | 71–87 (80) | Hard, Wet |
| KZ1 | 14–19 (16) | 22–30 (24) | Soft, Medium (default), Wet |
| Formula 100 | 8–11 (10) | 80–91 (84) | Soft, Wet |
| Four-stroke 250 | 12–15 (14) | 71–87 (80) | Hard, Wet |
| 60 cc mini | 10–13 (12) | 76–87 (80) | Hard, Wet |
| Electric | 18 | 54, 64, 78 (64) | Hard, Wet |

### Gears

Only KZ karts have a gearbox: 6 gears and 6 ratios (13/33, 16/29, 18/27, 22/27, 22/23, 27/25 on `b_kz1`, observed). The garage requires each gear's index to be above the one before, so with 6 ratios for 6 gears the player can't change any. Call 487 doesn't check this. A mod with more ratios lets the player choose.

### Ballast

The game adds ballast by itself: the kart file's `minimummass` less the weight of kart and driver without fuel (`0x1ce090`), never below 0 (`0x1ce420`), when the vehicle is created. A c_kf1 kart carries 1.0 kg (observed at vehicle `+0x23920`). The kart file's `chassis/ballast` sets its density, shape and position. The player can't change it.

## Setup files

A setup is `<user data>\profiles\<profile>\setups\<track>\[<layout>\]<kart>\<name>.stp`. The layout folder is there only if the track has layouts. The same folder can hold `.stt` files, which are unsaved changes, and `default.ini`.

Little endian, no padding, no checksum:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0` | `int` | `0x6C7C714C`, the bytes `Lq\|l` |
| `4` | 2 bytes | version, `0x0114` |
| `6` | `char[32]` | kart id, e.g. `c_kf1`; must match exactly |
| `38` | `int` each | the values, by record index in this order: 3–13, 1, 2, then 14 on for each gear the kart has, then 24–32, 0, 33–50 |
| then | `int` | length of the notes |
| | `char[]` | the notes, no terminator |
| | `int` | record offset 704 (left and right may differ) |

The size is 210 bytes + 4 per gear + the notes (210, 226 and 234 observed). The loader checks the kart, not the values.

The number of values follows the kart's gears, so a tool needs the number of gears to write a file.

**A damaged file is dangerous.** The loader (`0x1db7c0`) ends the notes with a zero at `204` + their length without checking it: a file cut short, or with a wrong length, writes a byte into foreign memory or closes the game (read). So check the size of a file before the game loads it.

A name must also fit the garage, which knows the entries `-Default-`, `-None-` and `--------`, names in `<>` for a shipped and in `""` for the server's setup, and `*` for unsaved changes (`0xc7cd0`, `0xcc740`; read).

### Names

The game keeps a setup's name with a prefix. `RunInit` hands plugins the name as is, at `0x14`:

| Name | Setup |
| ---- | ----- |
| empty | the kart's defaults |
| `x` | `x.stp` |
| `*x` | `x.stt`: `x` with unsaved changes (observed) |
| `\x` | a setup shipped with the kart or track, in two folders that don't agree. The garage lists and loads those in `karts\<kart>\setups\`. At session start, and through `0x84c20`, the game looks in `tracks\<track>\[<layout>\]<kart>\` (observed); one that isn't there leaves the kart on its defaults. The stock game ships none |
| `:x` | the server's setup |

### Which setup a session uses

`default.ini` names one setup per kind of session, in the section `[setup]`:

| Key | Used in |
| --- | ------- |
| `testing`, `wet_testing` | testing |
| `qualify`, `wet_qualify` | qualifying |
| `race`, `wet_race` | practice, warmup and races |

The `wet_` ones count when the session's weather is `2` (rain). The game reads the file at event start (`0x8f2d0`, `0x87260`) and loads the matching setup on game event 25 (`0x85040` → `0x84c20`), as long as `0x66D150` is set. Leaving the garage writes the file (`0xccba0`): always the four qualifying and race keys, and in testing the current setup under `testing` or `wet_testing`.

So a script or tool can prepare a kart before the event: put the `.stp` and `default.ini` in place (observed).

### Sharing and exporting

- A shared setup is 840 bytes: kart id `char[32]`, name `char[100]`, record. The receiver keeps up to 10, and only for the kart it drives (`0x7eb90`), in the table `0x670BA0` of 844 bytes each: used `+0`, record `+4`, name `+712`, sender `+812`. They become files only when the player saves them in the garage.
- "Export" writes the setup as a web page to `<user data>\exports\<name>.html` (`0xcf600`).

### Server rules

| Address | Server setting | Meaning |
| ------- | -------------- | ------- |
| `0x67BA3C` | `[settings]` `limited_tyre_sets` | tyre sets are limited: call 492 is refused, so wear stays with the set |
| `0x67BA40` | `[kart_setup]` `fixed` | the server's setup replaces the player's |
| `0x67BA44` | `allow_fuel_change`, `allow_tyres_change`, `allow_finalratio_change` | what stays free: bits `1` fuel, `2` tyres and pressures, `4` sprockets |

With a fixed setup, `0x28e40` overwrites the player's values with the server's setup, or with the defaults if the server gives none. The server's file is `<dir><track>\[<layout>\]<kart>\<file_name>.stp`, from `dir` and `file_name` in `[kart_setup]`.

### What the garage allows

Read, in `0xcf6b0`, `0xd40b0` and `0x28e40`:

- It opens only from the pit screens. Loading, saving and changing single values are the same in every kind of session.
- With a fixed setup the player can still load any setup, but `0x28e40` then puts the server's values back, but for those that stay free. The rows of fixed values are off. The choice of the tyre type is off without `allow_tyres_change`, **but that of the set stays on**: another set of the same type is always allowed.
- Another tyre type takes the type's first set and its default pressures.
- **Brake bias and radiator cover stay free while driving**: `0x91b20`, which handles their keys, doesn't read `0x67BA40` or `0x67BA44` (no reference to either in it). Only the garage and `0x28e40` keep to the fixed values.
- "Reset" makes any set new (492), with a fixed setup too. The button is missing where sets are limited.
- Saving (`0xc7760`) under a name that is taken asks first (`0xd1a30`). The loaded setup then has the new name.

## Garage screen

The garage is the screen `pit/setup` (enter `0xda5b0`, each frame `0xda8c0`, leave `0xda920`). It opens from the pit screen's button `ID_GARAGE`: `0x111bc0(0, 9, 0, "ID_GARAGE")` (observed). Its events go to `0xcf6b0` with the same arguments, e.g. `0xcf6b0(0, 9, 0, "ID_DONE")` (observed).

The garage works on a copy:

| Address | Content |
| ------- | ------- |
| `0x66C8A0` | the game's current setup record, 2,228 bytes with what follows |
| `0x66CB64` | its name, `char[100]` |
| `0x66CBC8`, `0x66CE8C` | the server's setup record and its name |
| `0x66CEF0`, `0x66CF54`, `0x66CFB8`, `0x66D01C`, `0x66D080`, `0x66D0E4` | `char[100]` names for `testing`, `wet_testing`, `qualify`, `race`, `wet_qualify`, `wet_race` |
| `0x66D148` | handle of the local vehicle |
| `0x66D14C` | handle of the preview vehicle, in physics world 3 |
| `0x66D150` | `1` while the session's setup is still to be loaded |
| `0x564DE0` | the garage's working copy of the block at `0x66C8A0`; its name is at `0x5650A4` |
| `0x565820` | the copy "Undo" returns to |
| `0x565C00` | the kart description |
| `0x5634B0` | the setup to compare with, on while `0x563774` is set |
| `0x56377C` | `1` after a change; the garage compares the copies itself every frame |

- **The vehicle in physics world 3 is the garage's preview.** Each garage frame writes the working copy into it with call 488, so wheel loads, ride height and toe follow each click. A value a script writes into the working copy shows up in that vehicle by the next check a second later (observed).
- "Done" copies the working copy to `0x66C8A0`, writes it into the kart (487), sends it to the server (860), and writes `default.ini`. Unsaved changes also go to `<name>.stt` (observed). Garage event 6 (inferred: Esc) drops them and leaves.
- "Done" with unsaved changes opens a dialog first if the setup has no file of its own: the defaults, or a shipped or server setup.
- Changing the tyre type resets the pressures to their default and picks the first set of that type.

What the garage shows isn't always the raw value:

| Value | Shown as |
| ----- | -------- |
| Camber | mm: spindle length × sin(angle) |
| Track width | width without spacers + the value, in mm |
| Seat horizontal | reference distance − the value, in cm |
| Pressure | bar (kPa / 100) or psi |
| Idle, carburettor | the index |
| Brake bias, radiator cover | per cent |

`0x66DE64` holds the units setting, `units` in [`[misc]`](profile-and-config.md#misc-aids-net-autochat) of the profile:

| Value | Units | Lengths | Fuel | Pressure | Speed | Temperature |
| ----- | ----- | ------- | ---- | -------- | ----- | ----------- |
| `0` | metric | mm, cm | litres | bar | km/h | °C |
| `1` | US | inches | gallons | psi | mph | °F |
| `2` | UK | mm, cm | litres | psi | mph | °C |

## In the kart slot

Fields of the [kart slots](game-state.md#kart-slots) that matter here:

| Offset | Content |
| ------ | ------- |
| `0x0030` | kart id |
| `0x8594` | the kart's entity id: the key for engine calls 858 and 860. Not the client id of the [player list](network.md#player-list) |
| `0x9BF8` | setup record. The local kart's is read from the vehicle (`0x28ef0`) every 30 ms in the client tick, and every frame while the pit, track or live replay screen draws, see [Live block](game-state.md#live-block); the others' come from call 858 (`0x852f0`) |
| `0x9EBC` | handle of the kart's vehicle in the second pool, for engine calls 525–528 |

## Runtime check

Runtime check (2026-12-22, `release14`), offline testing on the test track, with the karts `c_kf1`, `b_kz1` and `r_ekart`, in two independent rounds. The probe made the engine calls and read the memory; each expected value was worked out from the kart files first.

| Check | Observed |
| ----- | -------- |
| Kart description of the three karts | the parts, ranges, tooth counts and engine data of their kart files. Bytes `7416`–`7435` keep what the buffer held |
| 487, then 489 | the changed record comes back. `0x66C8A0` keeps the old one; the kart slot shows the new one while driving |
| Driving out after 487 | sprocket ratio 10/80 = 0.125, 3 l of fuel, 90 kPa: as set |
| 487 while driving | steer ratio: the front wheels' angle at half steering drops at once from 15.9° and 22.0° to 10.7° and 17.4°. Sprocket, fuel and radiator cover keep their old effect until a reset (482), which gives 13/80, 9 l and 90 kPa |
| Vehicle `0x24690` changed from 0.125 to 0.16 while driving | engine revolutions per metre fall by the same factor |
| Fuel index 99 through 487 | 9 l, the maximum |
| 486, then 485 | 210-byte file as laid out above; the same record comes back |
| 485 on a file written by hand | the values, the notes and the flag come back. A file for another kart and a missing file return `1` and the defaults |
| `0x84c20("made")` on that file | record, name and kart changed; `RunInit` then carries `made` |
| `default.ini` and a KZ file placed before the game started | loaded by itself: gears 1–6, ratio 19/30, 30 % brake bias |
| Number of sets of a tyre type changed in the vehicle (4 → 7) | the description's `+100` stays `4`: it is the tyres in a set |
| 487 with 15 changed values while driving, then 481, then 482 | bias, caster, toe, camber, gear 1, sprockets, idle, carburettor, brake leverage and radiator cover change with 481; fuel, pressure and tyre set only with 482 |
| 502 with 0.2, 503 with 0.55 and 0.9 while driving | 491 gives 0.2 and 0.55, still so 2 s later; 0.9 becomes 0.6, the maximum. The indexes from 489 don't change |
| Tyre sets | 493 sets wear, 491 shows it per set, 492 clears it. A reset clears it with the aid on and keeps it with the aid off |
| 514, 524, 525, 527, 528 for `c_mini60` while driving `b_kz1` | the part ids, defaults and description from its files; after 528 the handle is refused |
| 526 on that kart, twice | the matrix and steer passed in appear in the 512 struct; another tyre set changes the tyre type there, another steer ratio and camber the front wheels' matrix |
| `\shipv`, from the test track's folder for `b_kz1` | loads through `0x84c20`, and the garage shows it. A name that isn't there gives the defaults and an empty name |
| `0x5678F8` set to `1`, then the garage opened with the KF1 | The general page has a section "Wings" with "Rear: 0". The fuel row reads "9 L" |
| Garage | opens; a poked fuel index reaches the preview vehicle and not the driven one; "Done" calls 487, writes `made.stt` and `testing=*made`; `RunInit` then carries `*made`, and the kart leaves with the new fuel |

Saved setups and tyre sets (2026-12-23, `release14`) through the hook, with a test profile, the KF1 and `b_kz1`, in a test session and as the only guest of a private dedicated server:

| Check | Observed |
| ----- | -------- |
| 486 with a name in the profile's folder, then `0x84c20` | the saved values come back, in the kart (489) and in `0x66C8A0`; after leaving the pit the kart has the setup's 4 l. 210 bytes for the KF1, 234 for the KZ |
| Name written to `0x66CB64`, then the garage opened | shows it as "Current"; "Done" writes it to `default.ini` |
| Wear set with 493 on another set, then that set put on with 488 in the pit | the set keeps its wear; 492 clears it |
| Wet set on a KF1 with other pressures, with the default indexes of 490 | type `2`, set `9`, all pressures on index `4` |
| Server with `fixed=1`, `allow_fuel_change=1`, `limited_tyre_sets=1` and no setup file | `0x67BA3C`–`44` are `1`, `1`, `1`. `0x84c20` takes only the fuel from the player's setup, and the kart has the defaults else |
| 492 there | returns `1` for the set on the kart and for another |
| A worn set of the same type there, then driving out | the server gets the setup, and the wear stays |

Not covered: online play (sharing, the server's setup file), 515, saving through the garage's buttons, tracks with layouts, writing the working values other than `0x24690`, and how any of it looks on the screen.

## Unknowns

- Whether the wing setting does anything on a kart whose files have a movable wing: no stock kart has one, and the garage row was only seen, not used.
- What a server does with a kart whose setup a script changed without call 860. It can't know (derived). With 860 it [takes any values](connection-quality.md#does-the-server-check-a-changed-kart) (observed on the own host).
- How each value changes the handling. This file covers what is stored and when it acts, not what it does to the lap time.
