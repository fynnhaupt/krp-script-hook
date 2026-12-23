# Engine and drivetrain

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of the unpacked executable (Hex-Rays pseudocode and disassembly), the stock files in the game's `.pkz` archives, and [runtime checks](#runtime-check-2026-12-22-release14) with the probe.

How the kart's motor, clutch, gearbox and chain work, what their files hold, and where the values live. "Motor" is the kart's engine here; "engine" is PiBoSo's engine inside `kart.exe`. Unmarked statements were read from the code; "observed" was also seen at runtime.

## What a script can do

All offsets are into the vehicle object of the local kart, which `0x1e90b0(handle)` returns; the handle is the `int` at `+4` of the kart slot. The physics runs in fixed steps of 2 ms, several per frame, so a value written once per frame holds for all steps of that frame unless the step itself changes it.

| Goal | How | Seen at runtime |
| ---- | --- | --------------- |
| Read engine speed, gear, temperatures, fuel, damage | Read the [state fields](#state-fields), or engine call 512 with reader `3` (see [Telemetry struct](#telemetry-struct-512)) | yes |
| Rev limiter, pit limiter, launch control | Write `0x23C20` (`float`, **revolutions per second**), with `0x23C1C` (`int`) at least `1` | yes: `100` held the KF1 at 100 rps. Adding a limiter to a motor without one was not tried |
| Kill the motor and keep it off | Write `-1` to `0x23DE0`; write `0` there to release it | yes, on motors with and without a starter |
| Start or restart the motor | Write an engine speed above the stall speed to `0x23BE0`, e.g. `60` | yes, on the KF1, without using its starter; also after a refuel |
| Change power | Write points of the torque curve through the pointer at `0x23C48`, or the carburettor value `0x23CD0` | yes |
| Refuel, empty the tank | Write `0x23958` (`double`) | yes |
| Repair or break the motor | Write `0x23DC8` (`double`, percent) and `0x23DD0` (`int`); both `0` repairs it, then start the motor as above | yes |
| Heat or cool the motor | Write `0x23CF8`, `0x23D20`, `0x23D40` (`double`, °C) together: they pull each other | yes |
| Let the motor rev freely | Write `0` to `0x23C90`, the clutch's torque | yes; it stays `0` after a pit visit |
| Shift | Send engine call 499 or 500 once | yes |
| Change the setup on track | Send engine call 488 with the changed [settings array](#setup-calls) | yes, for the fuel |
| Switch a driving aid | Write its [global](#driving-aids); the game sends it to the kart every frame | yes, for four of them |

Two traps:

- **Calls the game sends itself are overwritten.** The game module sends the controls 494–498, 501 and 505–510 and the aids 516–518 and 520–523 every frame (`0x91b20`). One extra call from a script is overwritten before the next step: a single `507` with `-1` had no effect (observed). Change the argument in the game's own call instead, or write the state field. 499 and 500 are only sent when the player shifts, so an extra call works.
- **A pit visit resets state, not parameters.** See [Resets](#resets).

## Files

| File | Loaded by | Content |
| ---- | --------- | ------- |
| `karts\<id>\<id>.cfg` | `0x1cd900` | names the motor (`engine/id`); choking by hand (`airchoking`); figures for the driving aids |
| `engines\<id>\<id>.cfg` | `0x1cb570` | everything about motor, clutch, chain and gearbox but the curves |
| `engines\<id>\<id>.engn` | `0x1cb570` | the two torque curves. Named by `engine/curves` in the `.cfg` |
| `chassis\<id>\<id>.cfg` | `0x1cc380` | fuel tank capacity, inertia of the rear axle, rear brake |

All are the text format with `key = value` and `{ }` blocks. Keys are written as `block/key` below; letter case does not matter (stock files and code spell some keys differently, and the values arrive).

The motor folder's other files (`sfx.cfg`, `engine.scl`, `gfx.cfg`) only drive sound and drawing.

A **range** (`min, step, max`) is stored as minimum, step, number of steps and default (`0x1e9490`). Its value is `minimum + setting × step`, with the setting limited to the range (`0x1e9500`).

### `.engn`

| Key | Meaning |
| --- | ------- |
| `id` | must equal `engine/id` in the `.cfg`, else the load fails |
| `torque/numpoints` | number of points |
| `torque/point0` … | `speed, torque`: torque at full throttle. Speed in **revolutions per second** (rps), torque in Nm at the crankshaft |
| `brake/numpoints` | number of points |
| `brake/point0` … | `speed, torque`: torque at closed throttle, negative: the engine brake |

Between points the curve is a cubic through them (slope at a point: from its left to its right neighbour); outside, the line through the two outer points continues (`0x242ff0`). So a `.engn` whose last points fall steeply gives negative torque above them.

### Motor `.cfg`: `engine`

All `RPM` keys are per minute in the file and stored as rps (divided by 60).

| Key | Offset | Type | Meaning |
| --- | ------ | ---- | ------- |
| `id` | `0x23BA8` | text | |
| `mass` | `0x23BC8` | `float` | kg |
| `inertia` | `0x23BD8` | `float` | crankshaft inertia, kg m² |
| `ratio` | `0x23BDC` | `float` | primary reduction, stored as `1 / ratio` |
| `electric` | `0x23BE4` | `int` | electric motor: battery instead of fuel, no mixture |
| `IdleRPM` | `0x23BE8` | `float` | speed the motor is given when a reset leaves it running |
| `MaxRPM` | `0x23BEC` | `float` | not used by the motor step; sent to plugins |
| `Stall/RPM`, `Stall/Torque` | `0x23BF0`, `0x23BF4` | `float` | below this speed the motor is off and drags with `speed × Stall/Torque` |
| `BrokenTorque` | `0x23BF8` | `float` | the same drag factor for a broken motor |
| `IdleElectronic` | `0x23BFC` | `int` | the idle screw fades out between the next two |
| `IdleMinRPM`, `IdleMaxRPM` | `0x23C00`, `0x23C04` | `float` | with `IdleElectronic`; `IdleRPM` is then their mean |
| `IdleRange`, `IdleSetting` | `0x23C08`, `0x23C18` | range, `int` | idle screw, as throttle (0–1) |
| `NumLimiter`, `Limiter0`, `Limiter1` | `0x23C1C`, `0x23C20`, `0x23C24` | `int`, `float` | rev limiters. There is room for two; a third would be written over the limiter's state |
| `FuelRatio` | `0x23C7C` | `float` | fuel use |
| `IntakeScale` | `0x23CB4` | `float` | air per revolution |
| `CarburetorRange`, `CarburetorSetting` | `0x23CB8`, `0x23CC8` | range, `int` | mixture: fuel per air |
| `RefCarburation` | `0x23CCC` | `float` | the ideal mixture |
| `OptTemperature` | `0x23CF0` | `float` | °C with full torque |
| `StaticCoolingFactor`, `CoolingFactor`, `HeatingFactor` | `0x23D00`, `0x23D08`, `0x23D10` | `double` | see [Temperatures](#temperatures) |
| `WaterMassFactor`, `WaterCoolingFactor`, `HeatTransferFactor` | `0x23D28`, `0x23D30`, `0x23D38` | `double` | |
| `CylinderMassFactor`, `CylinderHeatTransferFactor` | `0x23D48`, `0x23D50` | `double` | |
| `Thermostat`, `ThermostatMin`, `ThermostatMax` | `0x23D58`, `0x23D5C`, `0x23D60` | `int`, `float` | opens between the two water temperatures; without one, always open |
| `RadiatorRange`, `RadiatorSetting` | `0x23D68`, `0x23D78` | range, `int` | radiator cover. No range: the motor has no water cooling |
| `BreakingRPM` | `0x23DC4` | `float` | see [Damage](#damage) |
| `ShiftRPM` | `0x23E0C` | `float` | not used by the motor step; sent to plugins |
| `TemperatureAlarm/min`, `/max` | `0x23E10`, `0x23E14` | `float` | not used by the motor step; sent to plugins |
| `Starter/maxRPM`, `Starter/torque` | `0x23DD8`, `0x23DDC` | `float` | `0x23DD4` is `1` when the motor has a starter |

`engine/Clutch`; `0x23C8C` is `1` when there is one:

| Key | Offset | Meaning |
| --- | ------ | ------- |
| `MaxTorque` | `0x23C90` | most torque it carries, Nm, after the primary reduction |
| `Mapping`, `DeadZone` | `0x23C94`, `0x23C98` | shape of a hand clutch |
| `Centrifugal` | `0x23CA8` (`int`) | works by engine speed and ignores the clutch control |
| `MinRPM`, `MaxRPM` | `0x23CAC`, `0x23CB0` | a centrifugal clutch starts to grip and is closed |

### Motor `.cfg`: `Driveline`

| Key | Offset | Type | Meaning |
| --- | ------ | ---- | ------- |
| `FirstAxisInertia` | `0x24668` | `double` | gearbox input shaft with the clutch drum |
| `SecondAxisInertia` | `0x24680` | `double` | output shaft with the front sprocket |
| `efficiency` | `0x24698` | `double` | share of the torque that reaches the axle |
| `FSprocket/gear0` … | count `0x24328`, teeth from `0x2432C` | `int` | front sprockets to choose from |
| `FSprocketSetting` | `0x244BC` | `int` | default index; current `0x244C0` |
| `RSprocket/gear0` … | count `0x244C4`, teeth from `0x244C8` | `int` | rear sprockets |
| `RSprocketSetting` | `0x24658` | `int` | default index; current `0x2465C` |

Stock files also have `FirstAxisFriction` and `SecondAxisFriction`. The loader doesn't read them.

### Motor `.cfg`: `Gearbox`

| Key | Offset | Type | Meaning |
| --- | ------ | ---- | ------- |
| `NumGears` | `0x2413C` | `int` | `0`: no gearbox |
| `Ratio0` … | count `0x23E18`, pairs from `0x23E1C` | `int` | teeth of the input and output wheel. More ratios than gears can be listed; the setup picks |
| `Gear0` … | `0x24140`, current `0x24168` | `int` | which ratio each gear uses |
| `UpShiftTime`, `DownShiftTime` | `0x24270`, `0x24274` | `float` | seconds between the gears |
| `DisengageTime`, `DisengageMaxTorque` | `0x24278`, `0x2427C` | `float` | see [Gearbox](#gearbox) |
| `EngageTime`, `EngageMaxSpeedDiff` | `0x24288`, `0x2428C` | `float` | |
| `autoshift/gear0/down`, `/up` … | from `0x242AC` | `float` | pairs per gear, neutral first, for automatic shifting |
| `SyncroDamageFactor` | `0x24230` | | read, but no code of the kart uses it |

### Stock motors

| Motor | Clutch | Limiter | Starter | Stall | Breaking | `ratio` | Other |
| ----- | ------ | ------- | ------- | ----- | -------- | ------- | ----- |
| `i_f100`, `m_f100`, `v_f100` | none | none | none | 1,600 | 21,000 | 1 | must be pushed to start |
| `i_kf1`, `m_kf1`, `v_kf1` | centrifugal, 34 Nm | 16,000 | yes | 1,600 | 20,000 | 1 | |
| `i_kf3`, `m_kf3`, `v_kf3` | centrifugal, 27 Nm | 14,000 | yes | 1,600 | 17,500 | 1 | |
| `i_kz1`, `m_kz1`, `v_kz1` | by hand, 128 Nm | none | none | 1,600 | 20,000 | 3.9474 (`v_kz1`: 3.9412) | 6 gears |
| `l_m60` | centrifugal, 14 Nm | 14,000 | yes | 1,600 | 17,500 | 1 | no water cooling |
| `s_fs250` | centrifugal, 34 Nm | 13,000 | yes | 1,200 | 16,250 | 1 | |
| `r_edrive` | none | 7,800 | none | 500 | 10,000 | 1 | electric |

Speeds in RPM. Every centrifugal clutch works from 2,400 to 3,200, and every starter gives 2.5 Nm up to 2,100. All fuel motors have the idle range `0, 0.01, 0.25` with setting `0`, so without auto idle and throttle they stall.

## State fields

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x23BE0` | `float` | **engine speed, rps**. Below `0` when the kart turns the motor backwards |
| `0x23C84` | `float` | the same in rad/s |
| `0x23C28` | `int` | limiter: `1` from a cut until 0.1 s after the last one |
| `0x23C2C`, `0x23C30` | `float` | limiter: fade 0–1 (inferred: for the sound), and the 0.1 s timer |
| `0x23C68` | `float` | motor torque, Nm |
| `0x23C6C` | `float` | throttle from the idle screw |
| `0x23C70` | `float` | throttle that makes torque: after limiter, idle, mixture and fuel |
| `0x23C9C` | `float` | torque through the clutch, Nm |
| `0x23CA0` | `float` | how far the clutch is closed, 0–1 |
| `0x23CA4` | `float` | speed after the clutch / before it; `1` is no slip |
| `0x23CD0` | `float` | carburettor value in use |
| `0x23CD4` | `float[4]` | mixture of the last four steps; `0x23CE4` counts steps |
| `0x23CE8` | `float` | fuel left over from earlier steps (see [Hand over the air box](#hand-over-the-air-box)) |
| `0x23CEC` | `float` | the same plus the fuel of this step |
| `0x23CF8`, `0x23D20`, `0x23D40` | `double` | temperature of motor, water, cylinder, °C |
| `0x23D64` | `float` | thermostat opening, 0–1 |
| `0x23D7C` | `float` | radiator cover: `0` open |
| `0x23DC0` | `int` | `1`: motor not running. Stays `0` for an electric motor that stands |
| `0x23DC8` | `double` | motor damage, percent |
| `0x23DD0` | `int` | `1`: motor broken |
| `0x23DE0` | `int` | starter: `1` turning, `-1` held off, `0` |
| `0x23958` | `double` | fuel. Range at `0x23940`, setting `0x23950` |
| `0x239F8`, `0x23A00` | `double` | battery capacity and charge (electric) |
| `0x24190` | `float[]` | ratio per gear, first gear first |
| `0x241B8`, `0x24208` | `double[]`, `int[]` | damage and broken flag per gear |
| `0x24234` | `int` | **gear**, `0` neutral |
| `0x24238` | `int` | `1`: between two gears |
| `0x24258`, `0x2425C` | `int` | shifting down; gear to come |
| `0x24264`, `0x24268` | `int` | shifting; phase (see [Gearbox](#gearbox)). The phase is only valid while the first is `1` |
| `0x242A8` | `float` | position of the shift lever, −1…1 |
| `0x242FC` | `int[3]` | result of the last shift, one copy per reader |
| `0x24660` | `double` | gearbox input shaft, rad/s |
| `0x24678` | `double` | output shaft, rad/s |
| `0x24690` | `double` | front sprocket / rear sprocket |
| `0x246A0` | `double` | torque driving the rear axle, Nm |
| `0x246B0` | `float` | rear axle, rad/s |
| `0x37B6C` | `float` | speed, m/s |

## Controls

The game sends the input as 494–500 into input fields. At the start of each step they are copied to the applied fields, which the aids may then change (`0x1d6e00`).

| Control | Call | Input | Applied |
| ------- | ---- | ----- | ------- |
| Steering | 494 | `0x24D4C` | `0x24D68` |
| Throttle | 495 | `0x24D50` | `0x24D6C` |
| Brake | 496 | `0x24D54` | `0x24D70` |
| Front brake | 497 | `0x24D58` | `0x24D74` |
| Clutch (`1` = pulled) | 498 | `0x24D5C` | `0x24D78` |
| Shift | 499 up, 500 down | `0x24D60`, cleared after each step | `0x24D7C` (`1` up, `-1` down); `0x24D84` is `1` in the step that asks for the shift |
| Held shift | 501 | `0x24D64` | the same; `0x24D80` is `1` |

Without a gearbox, clutch and shift are set to `0`: on a KF1 kart 498 and 499 do nothing (observed).

### Is throttle or brake smoothed?

**Not by the physics.** What was sent is applied in the next step, up and down (observed for both). Three things look like smoothing:

- **Auto idle.** (Not for a motor with `IdleElectronic`.) The applied throttle is the larger of the input and `Throttle × (MaxRPM − speed) / (MaxRPM − MinRPM)`, limited to 0…`Throttle`. With the values of all stock karts (2,100, 2,400, 0.25) it is `0` above 2,400 RPM and rises as the motor slows down, until torque and drag balance: at about 2,142 RPM and `0.215` for the KF1 (observed). This is the slow rise after letting go.
- **Other aids** lower throttle or brake, see below.
- **The input binding**, before 495 is sent. Each control in the player's profile has `smooth/enable`, `smooth/press` and `smooth/release` (`control%d/…`, loaded by `0x2ecc10`). When enabled, `0x2ef3b0` moves the value by at most `press` or `release` per second. Dead zone, linearity and gain are applied there too. A script that replaces the argument of 495 bypasses all of it.

With `autobrake` on, the game module also raises the brake itself while the kart stands (below 0.5 m/s, throttle below 0.1) on a slope, in some session states: at least `(slope angle in rad) ^ 0.1` (`0x91b20`).

### Driving aids

Section `[aids]` in `profile.ini`, all on by default. The global holds the setting; the game sends it every frame. The kart field is the one the physics uses.

| Key | Global | Call | Kart field | Effect |
| --- | ------ | ---- | ---------- | ------ |
| `autoshift` | `0x66DE80` | 516 | `0x37B2C` | shifts at the `autoshift` speeds, up only if the kart is fast enough for the speed (`0x1ceba0`) |
| `brakehelp` | `0x66DE84` | 517 | `0x37B30` | above 8 m/s, keeps the wheels from locking, see below |
| `tractionhelp` | `0x66DE88` | 518 | `0x37B44` | above 8 m/s, keeps the rear wheels from spinning, see below |
| `shifthelp` | `0x66DE90` | 521 | `0x37B08` | out of neutral: pulls the clutch, then shifts, then releases it. Every other shift, also into neutral: lifts the throttle to `LiftThrottle` first (`0x1cec90`; both observed). So the shift comes later, by `DeClutchTime` (stock 0.15 s) or `LiftTime` (0.1 s). Always on with `autoshift` |
| `autoclutch` | `0x66DE94` | 520 | `0x37AFC` | clutch pulled below `MinRPM`, released above `MaxRPM`. Does nothing without a gearbox |
| `autoidle` | `0x66DE98` | 522 | `0x37AEC` | see above |
| `autotyreschange` | `0x66DE9C` | 523 | `0x37B4C` | when the kart leaves the pit (482), clears three values per fitted tyre, unless `0x37AE8` is set (`0x1db110`; inferred: the tyres' wear) |
| `autobrake` | `0x66DEA0` | | | see above |

Auto clutch and auto idle are forced on in the first state of a race session (`256`, see [plugin-data.md](plugin-data.md)).

**`no_aids`.** While `0x67BA38` isn't `0`, the game doesn't send 516–518 and 521, so the kart keeps these four aids off. It is the session's rule "no aids": the page with the session's rules shows it as "Aids: off" (`0xc24b0`). `no_aids` under `[settings]`, which `0x37dd0` reads, sets it (inferred). Auto clutch, auto idle and `autobrake` still work. The probe's test session has it at `0`.

**Brake help** (`0x1d6e00`). It compares the mean slip of the rear wheels (if one brake works on all four wheels, of the pair that slips more) with the slip at which the tyre brakes best (`0x26DC8` for a rear wheel, set when the kart is placed; `-0.132` on the KZ1). Up to 70 % of that slip the limit is `1`; from there it falls to `0` at 100 %. The limit moves by at most 6 per second and is at `0x37B3C`; `0x37B40` holds the one for a separate front brake. The applied brake is at most the limit. Observed: at full brake from 20 m/s the brake pulsed between 0.6 and 1, and below 8 m/s the wheels locked.

**Traction help.** The rear wheels' slip is compared with the slip at which the tyre drives best: up to 80 % of it the throttle is free, at 120 % it is `0`, at once instead of step by step.

The figures come from the kart's `.cfg`: `AutoIdle/MinRPM`, `/MaxRPM`, `/Throttle` (`0x37AF0`–`0x37AF8`), `AutoClutch/MinRPM`, `/MaxRPM` (`0x37B00`, `0x37B04`), `ShiftHelp/DeClutchTime`, `/ReClutchTime`, `/LiftTime`, `/LiftThrottle` (`0x37B0C`–`0x37B18`).

### Other control calls

| Id | Function | Arguments | Effect |
| -- | -------- | --------- | ------ |
| 501 | `0x1ddfd0` | handle, `1`/`-1`/`0` | a held shift: waits for the load to drop, see [Gearbox](#gearbox). One try per press: after a failed try, or a shift that worked, release first (observed). Used instead of 499/500 with `gearbox_preload = 1` in `[input]` (global `0x66DB98`) |
| 502 | `0x1dde40` | handle, float | brake bias, 0–1 (`0x23A0C`) |
| 503 | `0x1ddea0` | handle, float | radiator cover, limited to its range (`0x23D7C`; observed) |
| 504 | `0x1ddf20` | handle, float | moves a movable wing (`0x24A28`), only for a chassis with `Wing/Movable` |
| 505 | `0x1de000` | handle, int, float | rocks the standing kart by hand, below 0.5 m/s and 0.1 throttle |
| 506 | `0x1de050` | handle, int | push start: begins below 0.5 m/s with the motor off, ends above 6 m/s (observed on the `c_f100`, whose motor ran from 1,600 RPM on, at about 2.7 m/s) |
| 507 | `0x1de080` | handle, int | starter: `1` turn, `-1` stop the motor, `0`. Ignored by a motor without a starter |
| 509 | `0x1de0e0` | handle, int | [hand over the air box](#hand-over-the-air-box), only with `airchoking` in the kart's `.cfg` |
| 510 | `0x1de110` | handle, int | hand on the radiator: covers it fully (observed: `0x24DB4` becomes `1`) |

511 is not a drivetrain control (inferred from the inputs behind it: the driver's gestures and head). 508 is tucking, see [engine-calls.md](engine-calls.md#tucking).

## The motor step

`0x1cfa90`, once per 2 ms. Speeds `n` in rps, `ω = 2πn`, `dt = 0.002`. A model written from this section followed the game over 4.6 s of simulated time with an error below 0.001 rps (see the [runtime check](#motor-model)).

1. **Limiter.** If `n` is at or above a limiter, throttle is `0` for this step. So at the limiter, steps with full torque and steps with full engine brake alternate, and the speed stays within about 1 rps.
2. **Idle screw.** Throttle is at least `0x23C6C`. This comes after the limiter.
3. **Mixture**, not for electric motors:
   - air `= IntakeScale × ω × throttle × (air density / 1.225)`, at least 0.00001. A hand over the air box takes away 90 %.
   - fuel `= carburettor × IntakeScale × ω × throttle`, 5 times as much with the hand.
   - mixture `m = fuel / air` (plus fuel left from earlier steps); `r = RefCarburation`.
   - Too lean (`m < r`): throttle `× (1 − cos(π m / r)) / 2`. Too rich: throttle `× exp(−(m − r)² / (2 (r/4)²))`.
4. **Fuel** falls by `FuelRatio × fuel × dt`. With none left, throttle is `0`. An electric motor uses its battery: `ω × torque × throttle / 1000` kW.
5. **Stall.** Below `Stall/RPM` a fuel motor counts as off, and both curves become `−n × Stall/Torque`: throttle has no effect. An electric motor keeps its torque curve, so it pulls from standing (observed: 45.8 Nm at `0` rps). Above it, the motor runs. Nothing else decides this, which is why writing `0x23BE0` starts it.
6. **Temperature.** Both curves are multiplied by `exp(−(T − Topt)² / (2 s²))`, with `s = 0.5 Topt` when hotter and `0.8 Topt` when colder. With `Topt = 50`, a motor at 100 °C has 13.5 % of its torque.
7. **Torque** `= brake + (torque − brake) × throttle`, plus the starter. The brake curve is multiplied by `air density / 1.225`.
8. **Clutch**, then `n += (torque − load) × dt / inertia / 2π`.

**Clutch.** A centrifugal clutch closes linearly between its two speeds. A hand clutch is closed by `((1 − clutch) ^ Mapping − DeadZone) / (1 − DeadZone)`, at least `0` (observed on the KZ1: `0.558`, `0.242` and `0.081` for a clutch of `0.25`, `0.5` and `0.7`). It carries the torque that would make both sides equally fast within one step, at most `MaxTorque`, times how far it is closed. The motor feels this divided by `ratio`.

**No clutch** (F100, electric): motor and axle turn together; the motor stands when the kart does. An F100 starts as soon as the kart is fast enough to turn it above `Stall/RPM`.

**Starter.** `Starter/torque` is added while 507 is `1` and the speed is below `Starter/maxRPM`. `-1` turns the motor off and keeps it off until `1` is sent (`0x23DE0`). All of this only with a starter; without one, `0x23DE0` keeps what a script writes.

**World values** come through the pointer at `+0x8` of the vehicle: air temperature `+0x339C` (°C), air density `+0x33A4` (kg/m³), wind `+0x33A8` (three `float`).

### Hand over the air box

The hand (509) is all or nothing. The mixture becomes about 50 times richer, so the motor gives no torque at once. A running motor burns at most 2.5 times the ideal amount per step; the rest piles up at `0x23CE8` and floods the motor after the hand is gone, for longer the slower the motor turns. Observed on the KF1 at 200 rps and full throttle: after 0.7 s with the hand the motor had fallen to 37 rps, then stalled with the throttle still open. 481 and 482 set `0x23CE8` to `0`; a script can too (not tried).

### Temperatures

Per step, for a fuel motor (`T` = temperature):

- Cylinder: `+ (full-throttle torque × ω / 1000) × HeatingFactor × throttle × dt`, and a very small cooling by fresh mixture.
- Cylinder to motor: `d = (Tcylinder − Tmotor) × CylinderHeatTransferFactor × dt`; the cylinder loses `d`, the motor gains `d × CylinderMassFactor`.
- Motor to air: `(Tair − Tmotor) × (StaticCoolingFactor + airspeed × CoolingFactor) × dt`.
- Water, if there is a radiator: `+ (1 − cover) × WaterCoolingFactor × airspeed from the front × (Tair − Twater) × thermostat × dt`. The hand on the radiator counts as a cover.
- Motor to water: `d = (Tmotor − Twater) × HeatTransferFactor × dt`; the water gains `d`, the motor loses `d × WaterMassFactor`.

An electric motor heats its motor temperature directly. An overheated motor only loses torque; heat does no damage.

### Damage

Damage grows in every step, by engine speed only:

- `x = n / (BreakingRPM × (0.83 + 0.17 × lean))`, at most 0.99999.
- `lean` is `1`, or `(m / r)¹⁰` when the mean mixture `m` of the last four steps is too lean.
- damage `+= x / (1 − x) × 0.005 × dt`, in percent.
- Above 100 the motor is broken: it stops and drags with `BrokenTorque`.

A closed throttle has a mixture of almost `0`, so **high revs without throttle wear the motor most**. KF1 at 16,000 RPM: 0.02 % per second at full throttle, 0.13 % per second with the throttle closed. That includes the steps the limiter cuts. Where `x` reaches its cap, damage grows by 500 % per second, so the motor breaks in 0.2 s: at full throttle from `BreakingRPM` on, **with the throttle closed already from 83 % of it**, 16,600 RPM on the KF1 (observed with the throttle closed, see [Damage by speed](#damage-by-speed)).

**Gears** have a damage value too, and break at `1.0`. No code of the kart raises it, it is only reset and compared (`0x1cf1b0`, `0x1db110`, `0x1de480`): it stayed `0` through at least five failed shifts (observed). A script can write `0x241B8`.

## Gearbox

Each step: `0x1cf1b0`; a new request: `0x1cefc0`.

| Request | In gear | Goes to |
| ------- | ------- | ------- |
| up | neutral | 2 |
| up | 1 | 2 from 4.5 m/s on, else neutral |
| up | others | next gear |
| down | neutral | 1 |
| down | 1 | nothing |
| down | 2 | 1 from 4.5 m/s on, else neutral |
| down | others | gear below |

The order is 1–N–2, and neutral is only found when almost standing. Requests during a shift are ignored.

| Phase (`0x24268`) | What happens |
| ----------------- | ------------ |
| `2` out of gear | For `DisengageTime`, averages the load on the gears (`0x1cf060`, below). Above `DisengageMaxTorque` the shift **fails**: the old gear stays |
| `32` waiting | only with 501: waits, as long as it is held, until the torque is low enough, then phase 2 |
| `4` moving | `UpShiftTime` or `DownShiftTime`, no gear engaged. Leaving neutral starts here |
| `8` into gear | For `EngageTime`, averages the difference in speed (rad/s). Above `EngageMaxSpeedDiff` the shift counts as failed, but **the gear engages** |

Results in `0x242FC`: `1` shifted up, `2` shifted down, `3` failed.

A shift that ends in neutral ends after phase 4 and leaves no result.

**Load.** The clutch's torque, plus what the tyres and the brake put on the rear axle, both seen from the output wheel (in gears 5 and 6 from the input wheel). The two pull against each other, so the load is what is left to speed the axle up: high while the kart accelerates hard, small near a gear's top speed. Observed on the KZ1 in second gear at full throttle: it fell below 7 Nm at 18.4 m/s, while the clutch still carried 42 Nm. The load has a sign, and only a positive one can fail a shift: braking with the motor does not.

So a clutch is not needed to change gear: pull it, lift the throttle, or wait until the kart hardly accelerates. A KZ1 shift takes 0.08 s.

`0x24308`, `0x2430C`, `0x24310` hold the smallest and largest load and the count of phase 2; `0x24318`, `0x2431C`, `0x24320` the same for the speed difference of phase 8.

### From gearbox to axle

`0x1d0a20`: axle torque = clutch torque / gear ratio / sprocket ratio × `efficiency`, with ratios as input / output teeth. In neutral it is `0`. The inertia of the shafts is added to the axle's. The chain has no slack, stretch or wear.

## Resets

| When | Function | Effect |
| ---- | -------- | ------ |
| 481 | `0x1da1d0` | Places the kart. Neutral, controls cleared, starter state `0`. Reads idle, carburettor, radiator, sprockets and ratios from their **settings**. The motor is off, or runs at `IdleRPM` with auto idle and a clutch. Fuel, temperatures and damage stay |
| 482 | `0x1db110` | The same, and: motor and water at `OptTemperature`, cylinder at 2.5 times that, damage `0`, fuel back to its setting |

Driving out of the pit sends 482 (observed), so each run starts with a fresh, warm motor. Other parameters, such as `MaxTorque`, keep a changed value (observed).

## Setup calls

| Id | Function | Effect |
| -- | -------- | ------ |
| 489 | `0x1db790` | `(handle, out)`: **reads** the settings of the vehicle into an `int` array (`0x1db580`; observed). The kart slot keeps a copy at `+0x9BF8` (observed), refreshed together with its [telemetry struct](#telemetry-struct-512) |
| 487 | `0x1dc2e0` | `(handle, in)`: **writes** such an array to the vehicle (`0x1dc0b0`; observed for the fuel setting) |
| 488 | `0x1dc3d0` | the same, and applies fuel, tyres, toe, camber and caster at once (observed for fuel: setting `3` gave `4`) |
| 490 | `0x1dd600` | `(handle, setup or 0, out)`: fills the 7,520-byte **description of the kart**: what can be chosen, not what is chosen (`0x1dc8a0`) |

| Index | Setting |
| ----- | ------- |
| 0 | fuel |
| 1, 2 | brake bias, brake leverage |
| 14 … | ratio per gear |
| 24, 25 | front and rear sprocket |
| 47, 48, 49 | idle, carburettor, radiator |

The array has 51 entries, all listed in [setup.md](setup.md#setup-record). Idle, carburettor, radiator, sprockets and ratios take effect with the next 481 or 482 (observed for idle and carburettor by writing the vehicle's setting).

The description from 490 is laid out in [setup.md](setup.md#kart-description). On this topic it has the ranges of fuel, idle, carburettor and radiator cover, the teeth of all ratios and sprockets, the number of gears, the kind of drive, the limiters, and the speeds and temperatures sent to plugins. These fields matched the KZ1's files at runtime. Speeds in it are in rps.

## Telemetry struct (512)

`(handle, out, reader)`, `0x1de480`. The kart slot keeps a copy of the whole struct at `+0x85A4`. `0x28ef0` refreshes it every 30 ms in the client tick, and also every frame while the pit or a track screen is shown, or the replay screen with the live session (see [game-state.md](game-state.md#live-block)). Fields on this topic; the others are in [vehicle.md](vehicle.md#the-512-struct). The game's own debug display (`0x121100`) names the damage and temperature fields.

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x8C`–`0x98` | `float` | applied throttle, brake, front brake, clutch |
| `0x9C` | `float` | shift lever |
| `0xA0` | `float` | throttle that makes torque (`0x23C70`) |
| `0xA4` | `float` | engine speed, rps |
| `0xA8` | `int` | motor off or broken |
| `0xAC` | `float` | limiter fade |
| `0xB0` | `float` | output shaft, rps |
| `0xB8` | `int` | gear |
| `0xBC` | `int` | result of the last shift, cleared by reading it |
| `0xC0` | `float` | fuel |
| `0xC4`, `0xC8`, `0xCC` | `float` | cylinder, motor, water temperature |
| `0xD0` | `float` | thermostat |
| `0xD4` | `float` | temperature to show: water; cylinder without water cooling; motor if electric |
| `0xD8`, `0xDC` | `float` | radiator cover, and its maximum |
| `0xE0` | `int` | starter state |
| `0x47C`, `0x480` | `float` | rear axle, rad/s and angle in degrees |
| `0x148C`, `0x1490` | `float` | motor damage in percent; `0x23CEC`, an amount of fuel. The debug display calls it "Engine Mix", but it is not the ratio in `0x23CD4` (observed: `11.58` at a mixture of `0.0588`) |
| `0x1494` … | `float` | damage per gear |
| `0x14BC`, `0x14C0`, `0x14C4` | `int`, `float` | gears taken out: count, smallest and largest load |
| `0x14C8`, `0x14CC`, `0x14D0` | `int`, `float` | gears put in: count, smallest and largest speed difference |

**Reader.** Readers `0`, `1` and `2` each have their own averages and shift result, cleared when that reader calls. The game uses them (`0` for the kart slots in the client tick and for the setup screen, `1` for the slots in the other screens, `2` for telemetry), so a script that calls with one of them takes values away from the game. With `3`, nothing is cleared; `0x00`, `0x60` and `0xBC` then stay `0`.

## Runtime check (2026-12-22, `release14`)

With the probe on the test track, karts `c_kf1` (motor `m_kf1`), `b_kz1` (motor `i_kz1`), `c_f100` and `r_ekart`, 20 °C. Fields were read every frame or once, changed with the probe's `poke`, and controls sent by overriding 494–498. The game was minimized.

**Fields.** Every parameter read back had the value of the stock files, RPM divided by 60. Read back were nearly all of the KF1's `engine` fields, both curves, the front sprockets, the KZ1's gearbox times, limits, ratios and shift speeds, and the aids' figures.

### Motor model

The clutch was set to `0` Nm, then throttle `1` for 1.8 s and `0` for the rest. Expected, if the section above is right: a model built from it follows the game.

- The model used the game's motor temperature and computed everything else. Over 730 frames (about 2,300 steps) the engine speed differed by at most 0.0004 rps, through the run-up, 1.5 s at the limiter, the fall and the idle.
- Damage: the model gives 0.209 % for this time and 0.009 % for the 14 s of idling around it, together 0.217 %. The game gained 0.217 %.
- Throttle `1` arrived as `1` within the next frame, `0` as `0`. Below 40 rps the applied throttle then rose by itself and settled at `0.2153` and 35.69 rps, exactly on the auto idle line.
- Brake `0`, `0.7` and throttle `0.6` arrived unchanged in the next frame.

### Damage by speed

The KF1 with the clutch at `0` Nm, `inertia` at `1000` so that the speed stood still, and the limiter out of the way. The damage was set to `0` first.

| Speed, throttle | Expected | Damage gained |
| --------------- | -------- | ------------- |
| 290 rps, `1` | 0.0335 % per second | 0.0387 % in 1.16 s |
| 275 rps, `0` | 0.826 % per second | 0.626 % in 0.76 s |
| 280 rps, `0` | 500 % per second | 432 % in 0.86 s, broken |

### Changes while driving

| Change | Result |
| ------ | ------ |
| Auto idle off (`0x66DE98`), no throttle | motor stalls: speed to `0`, `0x23DC0` = `1` |
| Then throttle `1` | nothing: the motor stays off |
| Then speed `60` with throttle `0.3` | motor runs |
| Fuel `0` | throttle that makes torque `0`, motor stalls although auto idle is on |
| Fuel `5`, speed `60` | runs again |
| Limiter `100` | held at 100 rps |
| Motor, water and cylinder at 100 °C | torque 2.0 Nm instead of about 14.5 Nm at 105 rps |
| Carburettor value `0.047`, `0.075`, throttle `0.5` | torque-making throttle `0.471`, `0.188`; formula: `0.471`, `0.188` |
| Carburettor setting `0`, idle setting `25`, then pit and out again | value `0.047`; idle screw `0.25`, motor idles at 40 rps without auto idle's help |
| Torque curve point at 150.7 rps set to 60 Nm | torque at 123 and 206 rps as the changed curve gives, within 2 % |
| Starter state `-1`; then speed `60` | motor stops both times |
| Damage `99.99`, then full throttle | broken and standing when read 2.5 s later, damage just above `100` |
| Broken motor: `0x23DC8` and `0x23DD0` to `0`, speed `60`, throttle `1` | runs again |
| Pit and out again | game sent 482; damage `0`, fuel and temperatures reset, `MaxTorque` still changed |

**Starter.** The starter's input binding was bent to give `1`, with auto idle off and the motor at `0` rps. By the next sampled frame the motor ran, and the starter held it at 35 rps, its maximum. After release with throttle `0.2` it kept running.

**Centrifugal clutch.** At full throttle from standing, the KF1 held 43.8 rps with the clutch 28 % closed (28 % is where 43.8 lies between 40 and 53.3) and 9.6 Nm through it, until the axle caught up at about 4.5 m/s. Axle torque was 60.4 Nm, which is 9.64 / (12/80) × 0.94.

**Gearbox** (KZ1, automatic shifting, shift help and auto clutch off):

- Standing: up from 1 gave neutral, up again 2, down neutral, down 1, down again 1.
- Upshifts at full throttle and closed clutch: average load 20.3, 8.7, 11.9, 8.1 and 8.4 Nm failed with result `3` and kept the gear; 2.6, 4.9, 4.0 and 4.3 Nm worked with result `1`. The limit is 7.
- The kart then went on accelerating in the old gear; a later try near the top of the engine speed worked.
- Phases went 2, 4, 8 with nine steps averaged in 2 and in 8.
- Reader 1's result was gone one frame later: the game had read it.
- A held shift (501) waited in phase 32 until the load was below 7 Nm, then failed in phase 2 with an average of 7.05 Nm. Still held for 2.8 s, also with the throttle closed, it did not try again.
- A held shift up from 1 at a standstill went to neutral and stopped there.
- With automatic shifting, neutral went to first when the motor passed 200 rps.

**Other controls.** The inputs behind 501, 506, 509 and 510 were bent like the starter's, and the fields they set followed.

**Aids of a spawned kart** (2026-12-23, `b_kz1`), each off and then on:

- Traction help, with rear grip at 0.4 and full throttle in first gear: above 8 m/s the rear wheels turned at 69 instead of 101 rad/s, and the difference went with the speed.
- Brake help, full brake from 19 m/s: without it the wheels stood after 0.4 s, with it they turned until below 8 m/s.
- Auto clutch: without it the engine died at the stop, with it it idled. Auto idle: without it the engine was dead after placing the kart.
- Shift help: with it second gear came at 2.5 s, without it at 1.8 s.

**Not covered:** 505 and `no_aids` at runtime; air-cooled fuel motors; a speed difference above `EngageMaxSpeedDiff`; the other settings of 487 and 488; online play.

**Online:** no check of damage or temperatures was found in the server's code, and 50 % motor damage changed nothing on the own host ([details](connection-quality.md#does-the-server-check-a-changed-kart)). Engine damage does not [reach other players](two-drivers.md#what-the-other-player-sees) (observed).

## Unknowns

- How natural a changed limiter, curve or temperature sounds. The pitch follows the engine speed, as [measured](game-sound.md#runtime-check-of-the-recorded-mix-2026-12-22-release14).
