# Kart physics

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of decompiled code and disassembly, the game's `.tyre`, `.cfg` and `.geom` files, and the [runtime check](#runtime-check) below. Offsets and formulas are read from the code unless marked "inferred" or "observed".

Engine, clutch and gears are not covered here. The vehicle object, handles and engine calls are introduced in [game-state.md](game-state.md) and [engine-calls.md](engine-calls.md). For ground queries, solid objects, contacts and time in a world, see [physics-worlds.md](physics-worlds.md).

## What a script can change

All of these are plain memory writes or calls on the game's main thread while the kart is on track. "Observed" means it was tried in the running game.

| Effect | How | |
| ------ | --- | --- |
| Gravity | `float` y at ODE world `+0x3C`; world pointer at `0x95A0E0` | observed: lighter, or the kart floats away |
| Grip | `dry_grip` and `wet_grip` per surface in the tyre object ([table](#tyre-object)) | observed: braking from 15 m/s at 2.1, 6.9 and 9.2 m/s² for 0.2, 0.94 (stock) and 3 |
| Tyre temperature, wear, pressure | `double`s in the tyre state, cold pressure in the wheel ([wheel](#wheel-object)) | observed |
| Launch, boost, jump, stop | linear velocity of the kart's four bodies | observed: 5 m/s up on all four gives a 1.3 m jump |
| Push for one step | ODE `AddForce` `0x30dcd0(body, float x, y, z)` | observed |
| Push or turn as long as it should | Add to the bodies in every step, from a [hook on the step](#pushing-in-every-step) | observed: force / mass at every frame rate |
| Hold the kart in place | engine call 483 `(handle, 1)`, release with `(handle, 0)` ([holding](#holding-a-kart)) | observed against a 60 m/s wind |
| Wind, air density | `float`s in the physics world ([world](#physics-worlds)) | observed |
| Wet track | engine call 337 `(2, double wetness)`, `0`–`1` for the whole track, on your own server or alone ([wetness](#track-state)) | observed |
| Slipstream for karts | write `1` to the leading kart's vehicle object `0x22F90` ([aerodynamics](#aerodynamics)) | observed with a spawned kart |
| Softer or stiffer chassis | the `.cfg` values in the [chassis table](#chassis) | observed for the stiffness of the front corners |
| Slow motion | scale the milliseconds of the whole tick or of the player's physics only, see [Slow motion and pause](live-conditions.md#slow-motion-and-pause) | observed |
| Run the physics ahead | `0x1e8a30(1, milliseconds)` | observed: 500 moved the simulated time on by 0.5 s at once |
| Mass | fuel or ballast fields: mass and inertia are rebuilt every step | observed |
| Bounce and hardness of collisions | material table at `0x622D20` | observed (stiffness) |
| Teleport | engine calls 481, 482, see [Placing a vehicle](engine-calls.md#placing-a-vehicle) | observed there and here |

Things to know:

- **Both front wheels share one tyre object, and so do both rear wheels** (stock tyre sets). A tyre parameter can only be changed per axle. The four [wheel objects](#wheel-object) are separate.
- **The tyre fields `λx`, `λy` and the rolling resistance scale are overwritten every step** (observed). Change `dry_grip` instead.
- Tyre changes survive leaving and re-entering the track (observed), so put the old values back.
- Wind, density and temperatures stayed as written during the check; the game sets them all together with engine call 369. Wetness does not stay: see [Track state](#track-state).
- The step length `0x622D18` sets the precision, not the speed: with another value the game runs more or fewer steps for the same time (observed), and with 4 ms the kart hopped by itself. For slow motion, scale the milliseconds instead ([Slow motion and pause](live-conditions.md#slow-motion-and-pause)). Giving the step a smaller milliseconds-to-seconds factor than 0.001 works too, but never a larger one, and don't overwrite the constant itself, other code reads it too: see [Time](physics-worlds.md#time).

## Physics worlds

The physics is ODE (Open Dynamics Engine), single precision, y up, in metres, kilograms and seconds. `0x1e36b0(step, callback)` creates three worlds, indexed `1`–`3`, as 0x6160-byte structs from `0x95A0A0`. World 1 is the one with the player's kart on track, world 2 belongs to the server, and world 3 holds one vehicle that the game steps in its frame function; see [the physics step](engine-calls.md#physics-step). The fields:

| Offset | Address (world 1) | Content |
| ------ | ----------------- | ------- |
| `0x08`–`0x30` | | six pools of vehicles; `0x18` holds the karts |
| `0x38` | | list for the [slipstream](#aerodynamics) |
| `0x40` | `0x95A0E0` | ODE world |
| `0x48`, `0x50` | | ODE space, contact group |
| `0xCE0` | `0x95AD80` | `int`: this world lets the track get wet and dry. `1` in world 2, `0` in world 1 (observed) |
| `0xCE8` | `0x95AD88` | track part: surfaces and [track state](#track-state) |
| `0x3398` | `0x95D438` | conditions, `int`: 0 clear, 1 cloudy, 2 rain |
| `0x339C` | `0x95D43C` | air temperature in °C, default 20 |
| `0x33A0` | `0x95D440` | track temperature in °C, default 30 |
| `0x33A4` | `0x95D444` | air density in kg/m³, default 1.225 |
| `0x33A8`–`0x33B0` | `0x95D448` | wind as a velocity in m/s: the direction the air moves |
| `0x33B4` | | number of shelter boxes; under one the wetness is 0 (`0x1e52d0`) |

- Engine call 369 (`0x1e51f0`) sets the weather fields from `(world, pointer to six float)`: conditions, air temperature, track temperature, density, wind speed, wind direction in degrees. The direction is where the wind comes from: the vector is −(sin, 0, cos) · speed.
- ODE world fields: gravity `0x38`–`0x40` (`0, −9.81, 0`), ERP `0x48` (0.4), CFM `0x4C` (2·10⁻⁶).
- ODE body fields: mass `0x48`, position `0xC0`, linear velocity `0x110`, angular velocity `0x120`, force sum `0x130`. All are `float`.

### Step

`0x622D18` holds the step length in milliseconds (`2`). `0x1e8a30` runs as many steps as fit into the elapsed time and returns the rest. One step, `0x1e8530`:

1. Each vehicle works out its forces: `0x1d6e00` for karts.
2. ODE finds collisions (callback `0x1e8310`) and steps the world (`0x30e930`, inferred to be `dWorldStep`). This is skipped while no vehicle is active.
3. Each kart reads its bodies back and updates flex, damage and mass (`0x1d9500`).

A force added once per frame acts for one step of 2 ms only. To push longer, see below.

### Pushing in every step

Detour `0x1e8530(int world, float seconds)` and add the force before calling the original, only if the world is `1`. Its first 16 bytes are whole instructions that work at any address: `40 55 48 83 EC 50 FF C9 0F 29 74 24 30 0F 28 F1`. Only `0x1e8a30` calls it, and the telemetry event comes between two steps, so a script can put the detour in from there.

- **Force:** add to the sum at body `+0x130`. ODE clears it after the step. To push the kart without turning or bending it, give each of the [four bodies](#kart-bodies) its share by mass.
- **Torque:** add to the sum at body `+0x140`, world axes. Shared by mass over the three chassis bodies it turned the kart in proportion to the torque, about the axis asked for and without shaking.
- **A held kart** ([483](#holding-a-kart)) is pulled away by the force, 5,000 N by about 0.3 m, so leave it out.
- While no vehicle is active, ODE doesn't step and the sums would grow.

How it was checked: [below](#runtime-check-of-forces-2026-12-23-release14).

### ODE functions

| RVA | Function |
| --- | -------- |
| `0x30dcd0` | add force at the centre of mass, world axes |
| `0x30dd50` | add force, body axes |
| `0x30def0` | add force at a position |
| `0x30dd10` | add torque |
| `0x30dbb0`, `0x30dbd0` | set linear, angular velocity |
| `0x30dc20`, `0x30dc30` | get linear, angular velocity (pointers) |
| `0x30dae0`, `0x30db30` | set position, rotation (pointer to a matrix) |
| `0x30dc40` | set mass (pointer) |
| `0x30e1a0` | velocity of a point (result through a pointer) |

The names are inferred from what the functions do. The body comes first; a vector follows as three `float` in `xmm1`–`xmm3`. `0x30def0` takes the force there and the position on the stack.

## Kart bodies

A kart is four bodies, not one (`0x1ce460`). All offsets are in the vehicle object.

| Body | Pointer | Matrix | Carries |
| ---- | ------- | ------ | ------- |
| Front chassis | `0x24B40` | `0x24C80` | front wheels, front part mass |
| Central chassis | `0x24B48` | `0x24CC0` | engine, fuel, ballast, driver's reaction, air forces |
| Rear chassis | `0x24B50` | `0x24D00` | rear wheels |
| Driver | `0x24AB8` | | driver's mass (75 kg in the check) |

- Two hinges join front to central (`0x24C18`) and central to rear (`0x24C20`), so the chassis can twist.
- **Wheels are not bodies.** Each is a collision shape and a force on the front or rear body.
- To set a velocity, write the same value into all four bodies. For driving speed also set each wheel's spin to speed / radius, or the tyres brake the kart.

| Offset | Content |
| ------ | ------- |
| `0x24B00` | minimum mass (kart file, with driver) |
| `0x24B04` | mass without driver; `0x24B08` its centre |
| `0x24A50` | driver's mass. The body gets it when it is made, so writing it does not change the weight (observed); afterwards it only sets the seat springs |
| `0x23958` | fuel in litres, `double`; 0.74 kg per litre (observed) |
| `0x23920` | ballast in kg: minimum mass − (kart without fuel + driver), at least 0 (`0x1ce420`) |
| `0x37B60` | velocity (world), `0x37B6C` speed in m/s |
| `0x37B70`, `0x37B7C` | angular velocity, world and kart axes |
| `0x37B94` | acceleration in g, kart axes: sideways, up, forward |
| `0x37F90`, `0x37F94` | active flag, simulated time in s |

Mass and inertia are summed up again every step (`0x1d8f70`) from the chassis parts, bodywork, wheels, engine, ballast and fuel. The bodywork and wheel masses are therefore live too (inferred). A part that breaks off still counts: neither the mass nor the wheel loads fell after the front bumper was gone (observed).

Far too much fuel does more than add weight: 100 litres made the tank's box so high that the kart left the ground (observed; no tyre load 2 s later).

### Holding a kart

Engine call 483 (`0x1db4e0`) takes `(handle, mode)` and stores the current position at `0x37FA4`. From then on `0x1d6cc0` pulls the central body back: −10,000 N per metre and −1,000 N per m/s, at most 5,000 N per axis. Mode `1` holds all three axes, `2` leaves the height free, `0` releases. The game module uses mode `2` (`0xda5b0`). Call 481 clears it.

A call with another mode does nothing while the kart is held: release it with `0` first (observed: mode 2 after mode 1 left the mode at `0x37FA0` at 1).

## Chassis

Read from the chassis `.cfg` (`0x1cc380`) and `.geom` (`0x1cb260`).

**`.geom`** has positions, in metres from the kart's origin: the masses (`chassisfront_mass`, `chassiscentral_mass`, `chassisrear_mass`, `engine_mass`, `driver_mass`, `fuel`), the two hinges (`chassisfront_joint`, `chassisrear_joint`), `steercolumn`, `pressure_center` (drag and lift) and `pressure_center2` (sideways and vertical air force), `tyre0`–`tyre3`, the lowest points `bottom_front` and `bottom_rear`, `driver`, `driver_eyes`, `stand_link`, `wing`, `wing2`, and the collision boxes and spheres under `coll`. `steercolumn_angle` is an angle in degrees.

**`.cfg`** values used by the physics:

| Key | Offset | Stock example (`c_kf-a`) |
| --- | ------ | ------------------------ |
| `FrontMass`, `CentralMass`, `RearMass` | `0x23030`, `0x23034`, `0x23038` | 12, 11.5, 11 kg |
| `FrontInertia`, `CentralInertia`, `RearInertia` | `0x2303C`, `0x23048`, `0x23054` | |
| `FrontLeft/Stiffness`, `FrontRight/Stiffness` | `0x23328`, `0x2332C` | 52,000 N/m |
| `FrontLeft/Damping`, `FrontRight/Damping` | `0x23330`, `0x23334` | 1,400 Ns/m |
| `RearAxleLeftLink`, `RearAxleRightLink` | `0x23338`, `0x2333C` | −0.3, 0.3 |
| `FrontTorsionStiffness`, `FrontTorsionDamping` | `0x23340`, `0x23344` | 220 Nm per degree, 0.4 |
| `RearTorsionStiffness`, `RearTorsionDamping` | `0x23348`, `0x2334C` | 220, 0.4 |
| `rearaxle/inertia` | `0x246B4` | 0 |
| rear axle types: `diameter` `+0x00`, name `+0x04`, `k` `+0x18`, `damping` `+0x1C` | `0x246BC` + 32 per type, chosen one `0x24940` | `k` 48,000–63,000 |
| `rearaxle/brake/PressureToTorque` | `0x24944` | 0.105 |

Two kinds of flex (`0x1d0e60`, `0x1d13c0`):

- **Corners.** Each wheel sits on an arm of `FlexLength` that turns about one axis. The torque is the wheel's load moment − (k · angle + c · rate) · L². In front, k is the corner's stiffness plus the front hub's; at the back, the axle's `k` plus the rear hub's.
- **Twist.** The two hinges act as springs. Their stiffness in Nm per degree:
  - front: front torsion + front bar + half the middle bar
  - rear: rear torsion + rear bar + half the middle bar + half the distance between the links · axle `k` / 57.3
- The torsion `Damping` is a damping ratio ζ: the torque is 2 · ζ · √(I · K) · rate, with I the reduced inertia of the two bodies. Added to ζ are, in front, the damping of the front crash bar and the floor pan, half that of each side pod bar and half that of the seat mount; at the back, the rear crash bar, and the same halves.

The corner records start at `0x24F84`, 228 bytes each in the order front left, front right, rear left, rear right: length `0x00`, torque `0x88`, angle `0x8C`, rate `0x90`, k `0xDC`, c `0xE0`. k and c are rewritten every step from the settings above. With both front `Stiffness` values at 5,200 instead of 52,000, k went from 57,625 to 10,825 and the resting angle from −0.016 to −0.096 rad (observed).

## Tyres

### Tyre object

A `.tyre` file (`type = car`) is read by `0x1cd3a0` and `0x2224d0`. The pointer to a wheel's tyre object is the first field of its [wheel object](#wheel-object). All values are `float` unless noted.

| Offset | Key | Meaning | Stock |
| ------ | --- | ------- | ----- |
| `0x20` | `OptimalPressure` | in kPa (inferred) | 85–120 |
| `0x24`, `0x28` | `springBase`, `springFactor` | vertical spring = base + factor · pressure, N/m | 15,000–40,000, 300–400 |
| `0x2C` | `damper` | Ns/m, only while the tyre is being pressed | 80–180 |
| `0x30`, `0x34` | `mass`, `Inertia` | kg, kg·m² | 2.25–3.56, 0.035 |
| `0x38`, `0x3C`, `0x40` | `Radius`, `Width`, `TreadWidth` | m | |
| `0x44` | `radiusRPS` | radius growth per revolution per second | 0.0001 |
| `0x48` | `MaxDrainage` | water the tread clears | 5 slick, 50 wet |
| `0x4C`, `0x50`, `0x54` | `Fz0`, `R0`, `V0` | nominal load, radius, speed | 400 N, , 16.667 m/s |
| `0x58`, `0x5C`, `0x60` | `p_Cx1`, `p_Dx1`, `p_Dx2` | longitudinal shape, peak, peak change with load | 1.4–1.6, 2.0–2.2, −0.05 to −0.1 |
| `0x64`–`0x70` | `p_Ex1`–`4` | curvature | 0 |
| `0x74`–`0x7C` | `p_Kx1`–`3` | slip stiffness | 32–50, 0, 0 |
| `0x80`–`0x8C` | `p_Hx1`–`2`, `p_Vx1`–`2` | shifts | 0 |
| `0x90` | | λx, grip factor, written every step | |
| `0x94`, `0x98`–`0xA0` | `p_Cy1`, `p_Dy1`–`3` | lateral shape, peak | 1.2–1.4; 2.0–2.2, −0.05, 0 |
| `0xA4`–`0xB0`, `0xB4`–`0xBC` | `p_Ey1`–`4`, `p_Ky1`–`3` | curvature, cornering stiffness | 0; 32–44, 2, 0 |
| `0xC0`–`0xC8`, `0xCC`–`0xD8` | `p_Hy1`–`3`, `p_Vy1`–`4` | shifts; `p_Hy3` is the camber effect | 0, 0, 0.16–0.2; 0 |
| `0xDC` | | λy, written every step | |
| `0xE4`–`0x100` | `q_Bz1`–`6`, `9`, `10` | self-aligning torque | |
| `0x104`, `0x108`–`0x124` | `q_Cz1`, `q_Dz1`–`4`, `6`–`9` | | |
| `0x128`–`0x138`, `0x13C`–`0x148` | `q_Ez1`–`5`, `q_Hz1`–`4` | | |
| `0x14C`–`0x160` | `r_Bx1`–`2`, `r_Cx1`, `r_Ex1`–`2`, `r_Hx1` | loss of longitudinal force through slip angle | 12, −10, 1, 0, 0, 0 |
| `0x164`–`0x198` | `r_By1`–`3`, `r_Cy1`, `r_Ey1`–`2`, `r_Hy1`–`2`, `r_Vy1`–`6` | loss of lateral force through slip | 6.5, 4, 0, 1, then 0 |
| `0x19C`–`0x1A8` | `s_sz1`–`4` | part of the longitudinal force in the self-aligning moment | 0 |
| `0x1B8`–`0x1C0` | `q_sx1`–`3` | overturning moment | 0, 0, 0.05 |
| `0x1AC`, `0x1B0` | `q_sy1`, `q_sy2` | rolling resistance | 0.01, 0 |
| `0x1B4` | | rolling resistance scale, written every step | |
| `0x1C4`, `0x1C8` | `g_Czphi1`, `g_Dzphi1` | read; filled by the tyre loader (`0x2224d0`), and no code of the kart reads them: no effect | 3, 0.15 |
| `0x234` + 32 · surface | `dry_grip` `+0x00`, `wet_grip` `+0x04`, `resistance_dry` `+0x10`, `resistance_wet` `+0x14` | per [surface](#surfaces) | |
| `0x418` | `OptTemperature` | `double`, °C | 40–80 |
| `0x420`, `0x428` | `BelowTempFactor`, `AboveTempFactor` | `double`, width of the temperature curve | 2–3, 0.9–1.8 |
| `0x430`, `0x438`, `0x440` | `HeatingFactorLong`, `Lat`, `Roll` | `double` | 0.0013–0.0036 |
| `0x448` | `WearRate` | `double` | 0.0002–0.00025 |
| `0x450`, `0x454` | `NumKeys`, `Key0`… | wear curve: pairs (wear, grip) | (0.9, 0.98), (1, 0.8) |
| `0x480` | `pressure/range` | the file has lowest, step, highest; memory holds lowest and step (`float`), then the number of steps and the chosen one (`int`) (`0x1e9490`) | 40, 5, 100 |
| `0x490`, `0x494` | `tyreHeaterTemperature` | `int` flag, `float`; only other vehicle types use it | absent |

The parameters are those of the Pacejka "Magic Formula" for tyres, so its literature explains the ones listed without a note.

### Grip

`0x1d1850` works out one factor λ per wheel and scales the peak of both force curves with it. The peak friction at nominal load is `p_Dx1` · λ. λ is the product of:

| Factor | Value |
| ------ | ----- |
| Surface, paved | from `dry_grip` to `wet_grip`, linear up to wetness 0.1, then `wet_grip`. Above that the tyre can aquaplane: with q = speed · (wetness − 0.1) − `MaxDrainage` > 0 (half the drainage in reverse), `wet_grip` / (1 + 0.1 · q) |
| Surface, unpaved | linear in wetness from `dry_grip` to `wet_grip` |
| Rubber, paved only | 1 + 0.03 · rubber − 0.06 · rubber · wetness |
| Temperature | exp(−(T − Topt)² / 2σ²), σ = Topt · `BelowTempFactor` or `AboveTempFactor` |
| Pressure | exp(−(p − `OptimalPressure`)² / 20,000), p is the hot pressure |
| Wear | straight lines through (0, 1) and the keys |
| Dirt, paved only | 1 − 0.3 · the largest of grass, sand and marbles on the tyre |

The observed values fit this: λ was 0.8746 for `dry_grip` 0.94, 20 °C (best 70, factor 2.5) and 60 kPa (best 85), which is what the formula gives.

The rolling resistance scale is the surface's resistance · `OptimalPressure` / pressure (observed: 85 / 60 = 1.417 on asphalt, 28.3 on sand).

### Forces

1. **Load** (`0x1d2fd0`): Fz = deflection · spring + damper + soft ground, along the ground's normal. The free radius grows with the spin.
2. **Soft ground**: the ground itself gives way with a stiffness that depends on the surface: soft soil 15,000, sand 10,000, grass, soil and gravel 20,000, artificial turf 36,000, compact soil 40,000. The force grows with the square of the depth. Paved surfaces and rock don't give way. Observed under a standing kart: 7 mm on sand, 4 mm on grass and soil.
3. **Slip**: slip ratio and slip angle go through the carcass's deflection first (at most 0.2 and 0.4), so the force builds up with a delay. Below 2.5 m/s there is extra damping, so a kart can stand still.
4. **Curves** (`0x243640`): longitudinal force, lateral force and the three moments (overturning, rolling resistance, self-aligning). Longitudinal and lateral slip weaken each other through the `r_` parameters.
5. The force acts on the front or rear body at the contact point. Deep water adds drag.

### Heat, pressure and wear

- The tread has three zones, each with its own temperature and wear, weighted with its share of the load.
- Heat per step comes from sliding sideways, sliding lengthwise and rolling, each with its `HeatingFactor`. It is shared among the zones. The wear grows by (heat + heat exchanged with water) · `WearRate`, so cooling water slows it.
- The zones cool towards the air (faster with speed) and exchange heat with a core. Water cools them towards the track temperature.
- Hot pressure = (cold + 100) · (core + 273.15) / (cold reference + 273.15) − 100. Observed: 61.459 kPa at a core of 22.67 °C, cold 60 at 20 °C, as the formula gives.
- A slow drive heats little: 60 s at 12 m/s brought the front left tread from 20.2 to 23.1 °C and its wear from 0.00005 to 0.0011 (observed).
- A new run starts with all temperatures at the air temperature (`0x1db110`).

### Wheel object

Four per kart, at vehicle object `0x25510` + `0x868` · i, in the order front left, front right, rear left, rear right.

| Offset | Content |
| ------ | ------- |
| `0x00` | pointer to the tyre object |
| `0x08` | vertical spring in N/m |
| `0x0C`, `0x10` | tyre deflection, soft ground deflection (both negative) |
| `0x18`, `0x1C` | cold and hot pressure. Only the cold one is worth writing |
| `0x20` | bearing friction, `wheel%d/Friction` (0.5 in stock files): the drag torque grows with the spin, up to half this value in Nm (`0x1d2fd0`). Writing it works, see [vehicle.md](vehicle.md#what-sticks-when-written) |
| `0x24`, `0x28` | free and loaded radius |
| `0x30` | matrix, wheel in the kart |
| `0x654`, `0x658`, `0x664` | ground found, its normal, its point |
| `0x670` | [surface](#surfaces) under the wheel (`int`) |
| `0x674`, `0x678`, `0x67C` | rubber, wetness, marbles of the track here |
| `0x6C0` | touches the ground |
| `0x6D8` | load Fz in N; `0` in the air |
| `0x6E8` | tyre surface speed |
| `0x6EC`, `0x6F0` | slip ratio, slip angle in degrees |
| `0x6F4` | forward speed at the contact |
| `0x6F8` | camber in degrees |
| `0x6FC`, `0x700` | longitudinal and lateral force in N |
| `0x704`, `0x708`, `0x70C` | overturning, rolling resistance and self-aligning moment |
| `0x780`, `0x784` | spin in rad/s, angle in rad |
| `0x7A0` | pointer to the tyre's state: `double` temperature[3], `double` wear[3] |
| `0x7A8`, `0x7B0` | `double` reference and core temperature |
| `0x7B8`–`0x7D0` | four `double` heat rates: to air 0.002, by speed 0.0008, core 0.05, by water 0.0025 |
| `0x7F8` | skid strength |
| `0x7FC`, `0x800` | peak friction, longitudinal and lateral |
| `0x804`, `0x808`, `0x80C` | grass, sand, marbles on the tyre, `0`–`1` |

Sum of the four loads / 9.81 = kart and driver in kg (observed: 1,634.6 N, 166.6 kg).

## Surfaces

The index is the [surface](track-files.md#surfaces) of the track file's triangles; the names are the sections of the `.tyre` files. Paved are `0`–`3`, `6` and `8`.

- To ask for the surface, rubber, marbles and wetness under any point, see [Asking the running game](track-files.md#asking-the-running-game).
- The wheel material that plugins get is the index + 1, but `1` for `1`, `2` and `8` as well: engine call 512 (`0x1de480`) reports them as surface 0. To tell them apart, read the wheel's `0x670`.
- Surfaces above 9 get no [bumps](track-files.md#materials-and-bumps) (`0x256850`).

| Index | Name | Stock `dry_grip` | Stock `wet_grip` | Resistance dry, wet |
| ----- | ---- | ---------------- | ---------------- | ------------------- |
| 0 | `asphalt1` | 0.90–0.95 | 0.6–0.7 | 1, 3 |
| 1 | `asphalt2` | 0.89–0.94 | 0.6–0.7 | 1, 3 |
| 2 | `asphalt3` | 0.88–0.93 | 0.6–0.7 | 1, 3 |
| 3 | `concrete` | 0.91–0.96 | 0.6–0.7 | 1, 3 |
| 4 | `grass` | 0.5 | 0.3 | 0.5, 0.8 |
| 5 | `sand` | 0.3 | 0.2 | 20, 30 |
| 6 | `kerb` | 0.88–0.93 | 0.6 | 1, 3 |
| 7 | `soil` | 0.55 | 0.25 | 3, 5 |
| 8 | `paint` | 0.88–0.93 | 0.6 | 1, 3 |
| 9 | `artificial turf` | 0.6 | 0.4 | 0.5, 0.8 |
| 10–13 | soft soil, compact soil, gravel, rock | not in the stock files | | |

Grass sticks to a tyre at 0.02 per metre driven on it and comes off at 0.004 per metre, up to three times faster in the wet. Sand works the same way; marbles stick at 0.204 per metre times their amount on the track. So the first 250 m after an excursion can have less grip. Observed: 0.20 after 10 m of grass, and from 1 down to 0.22 over a 195 m drive. Placing the kart with call 481 does not clean the tyres.

### Track state

The track keeps rubber, marbles (loose rubber beside the line, `.mrb` files) and wetness in grids along its centre line, as `int` scaled by 2³¹ − 1. Driving lays down rubber, moves marbles to the sides and clears water.

| Engine call | Function | Arguments | Effect |
| ----------- | -------- | --------- | ------ |
| 317 | `0x1e5880` | `(world)` | rubber back to the state it was loaded with |
| 326 | `0x1e5a00` | `(world, double)` | how fast tyres change rubber and marbles, default 1 |
| 327 | `0x1e5a30` | `(world)` | marbles back to the loaded state |
| 336 | `0x1e5be0` | `(world)` | wetness back to the loaded state |
| 337 | `0x1e5c10` | `(world, double)` | same wetness everywhere, `0`–`1` |
| 345 | `0x1e5ed0` | `(world, double)` | how fast tyres clear water, default 1 |

The `int` at world `0xE10` (`0x95AEB0`) is the wetness off the grid only: writing it did nothing on the track (observed). Use 337.

**Wetness belongs to world 2**, the server's world, also when alone on track. A wetness of 0.5 set in world 1 was gone 20 s later; 0.2 set in world 2 reached the kart's wheels within a second and only dried slowly (observed). Every 10 s of simulated time `0x1e8530` changes it in a world whose `0xCE0` is not 0:

- Rain (conditions 2) adds 1/108.
- In all conditions the track dries by 10 · T / (100 − T) / 3600, with T the air temperature in °C, and 1.5 times as fast when clear. At 0.1 °C or less nothing dries.

Both fit what was observed at 20 °C: from 0.2 to 0.198 in 20 s when clear, and from there to 0.215 in 21 s after writing 2 to the conditions of world 2.

## Aerodynamics

`0x1d4550`, on the central body. The air speed is the kart's velocity minus the wind, in the kart's axes.

| Offset | Content | Stock (`c_kf1`) |
| ------ | ------- | --------------- |
| `0x249AC`, `0x249B0`, `0x249B4` | area from the side, from above, from the front in m² | 1.2, 2, 0.57 |
| `0x249B8`–`0x249C0` | damping of rotation | 0 |
| `0x249C4` | drag coefficient | 0.8 |
| `0x249C8` | lift coefficient; negative is downforce | −0.135 |
| `0x24994`–`0x249A0` | coefficients per side: sideways, vertical | 1 |
| `0x249A4` | not used | 0 |
| `0x249A8` | coefficient for air from behind | 1 |
| `0x249CC` | density used, after slipstream | |

- Drag = ½ · coefficient · front area · density · speed². Air from behind uses `0x249A8` instead of the drag coefficient. Lift is the same with the lift coefficient, forward only.
- The last tenth of the tuck (`0x24AC4` from 0.9 to 1) lowers the drag coefficient by up to 10 %. Each detached part called `fbumper` raises it by half.
- **Slipstream** (`0x1d5960`): each vehicle leaves a box behind it, 0.04 · speed² metres long, 3 m wide and 1 m high. Inside, density is lower by up to 40 %, less with distance and to the side. A hand-made box of 20 m, 2 m ahead of the kart, lowered the density used from 1.227 to 0.842, as the formula gives (observed).
- **The game leaves it off for karts**: a box counts only if the `int` at vehicle object `0x22F90` is not 0. It was 0 on the player's kart and on a spawned one (observed), and no code was found that sets it for karts. Writing 1 there on the leading kart switches it on, and the flag survives a reset with engine call 482 (observed). The measured densities are in [spawning-karts.md](spawning-karts.md#slipstream).
- **Resistance boxes** (`0x1d54b0`) are the collision boxes of track objects marked `soft` in `objs.cfg`, such as cones. These objects are not solid but brake what drives through them (`0x1e45a0`, `0x255890`, `0x1d52f0`): ½ · d · overlapping area · speed² per axis, with d 900 for `soft` 1, 600 for 2, 300 for 3.
- The code supports a wing (`0x1d5110`), but no stock kart has one.

## Driver

`0x1d5a80` ties the driver's body to its seat with damped springs. The body swings by itself, and that moves the load between the wheels. The only control over it is the tuck, which moves the seat point 0.05 m forward: at rest 36 N went from the rear to the front wheels (observed).

| Direction | Spring, for a driver of m kg |
| --------- | ---------------------------- |
| sideways | 1,000 · m N/m |
| up, down | 200 · m, or 100,000 against the seat |
| forward, back | 1,000 · m, or 25,000 · (seat stays setting + 2) against the seat |

Each force is limited to 10,000 N, and the opposite force goes to the central body. Similar springs hold its rotation: 5 · I Nm per degree with I the inertia, critically damped, at most 500 Nm per axis. Its roll follows the chassis' roll against the plane through the four wheels, up to 30°.

`0x24AC0` is `1` while tucked and `0x24AC4` the progress. It rises by 1.2 per second to 1 and falls by 2.1 per second. After that it keeps falling below 0 (observed), so read it only while `0x24AC0` is set.

## Collisions

`0x1e8310` collects up to 100 contacts per pair of shapes, and `0x1e79d0` sets each one up from two material classes. The classes are a table of 12 bytes per class at `0x622D20` + 12 · class. The game fills it at start and reads it at every contact.

| Class | Friction | Bounce | Stiffness | Used for |
| ----- | -------- | ------ | --------- | -------- |
| 1 | 1,000 | 0.1 | 200 | asphalt, concrete, kerb, paint; wall type 0; object type 0 |
| 2 | 10,000 | 0 | 25 | grass, turf |
| 3 | 10,000 | 0 | 25 | soil |
| 4 | 20,000 | 0 | 25 | sand |
| 5 | 200 | 0.2 | 100 | wall type 1 |
| 6 | 1,000 | 0.8 | 25 | wall type 2, object type 2, kart wheels |
| 7 | 2,000 | 0.4 | 50 | wall type 3 |
| 8 | 10,000 | 0 | 25 | wall type 4, object type 4 |
| 9 | 50 | 0.2 | 100 | wall type 5, object type 5 |
| 10 | 10 | 0.4 | 50 | kart body |
| 11 | 100 | 0.1 | 25 | small free objects, a single sphere each (`0x1e9580`) |

- Friction and bounce of a contact are each √(a · b). Stiffness and damping come from both stiffnesses and masses. Bounce counts only above a closing speed of 1 m/s.
- Surfaces 10–13 have no class: they get a default contact with friction 300.
- These rows are for shapes hitting each other. Tyres on the ground don't use them: see [Tyres](#tyres).

## Damage

Only bodywork parts break (`detachable` in the bodywork's `.cfg` and `.geom`). The array is at `[0x23320]`, its count at `0x23318`; a part has 1,760 bytes. `c_kf1` has five, in this order (observed): `fbumper`, `nassau`, `sidepodleft`, `sidepodright`, `rbumper`. All but `nassau` can break off, with `break_force` 50.

| Offset | Content |
| ------ | ------- |
| `0x00` | name |
| `0x70`, `0x7C`, `0x80` | centre of mass, mass, size for the inertia |
| `0x8C` | `scracth_speed` (spelled like this in the files) |
| `0x90`, `0x94` | number of damage levels (at most 3), their `force` values |
| `0xA0`, `0xA4` | can break off, `break_force` |
| `0xA8` | impact sum: of this step, but for a part that cannot break off of the whole run |
| `0xAC`, `0xB0` | scratched, damage level |
| `0xB4` | body it hangs on: 0 front, 1 central, 2 rear |
| `0x608`, `0x610` | its own body, detached |

- Each contact adds its closing speed, weighted by direction, to the hit part. The others get closing speed / (1 + 20 · distance²). So `force` and `break_force` are compared with a sum of closing speeds in m/s, not with a force.
- A broken part becomes a body of its own. The kart gets the higher drag above, but not lighter.
- Nothing else on the kart is damaged by a crash in the code read here: no bent axle, no broken wheel.
- The sum of a part that cannot break off is never set back in between, so many small hits damage it like one big one. After the crash below, `nassau` kept its 183.6 while the front bumper's sum was 0 again (observed).
- All parts are whole again after a reset with engine call 482 (observed).

## Runtime check

Runtime check (2026-12-22, `release14`), with the probe on the test track, kart `c_kf1`, alone in a time trial. Values were read and written with the probe's `peek`, `poke`, `engine` and `call`; "at rest" means braked.

- **Gravity.** −9.81 was there. With −3 the four loads fell from 1,634.6 N to 499.5 N (166.6 kg · 3). With +1 the kart was 2.6 m up after 2 s. Back at −9.81 it landed and stood as before.
- **Grip.** Braking from 15 m/s with `dry_grip` 0.94, 0.2 and 3: about 6.9, 2.1 and 9.2 m/s². Peak friction followed in proportion (1.92, 0.41, 6.14). A written λx was back at its old value a second later.
- **Temperature, wear, pressure.** Peak friction of the front left wheel: 1.93 at 20 °C, 1.01 after writing 200 °C, 2.06 at 70 °C (the optimum), 1.58 with wear 1. A cold pressure of 110 instead of 60 gave 1.85. All fit the formulas above.
- **Tyre radius.** 0.25 instead of 0.134 m in front lifted the kart.
- **Surfaces.** Placed on each pad, the wheel's surface index was 4, 5, 6, 3, 7 and 1 for grass, sand, kerb, concrete, soil and `TRKBASPH`, and the peak friction matched each `dry_grip`.
- **Wet track.** Engine call 337 with 1 and 0.05: peak friction 1.23 (`wet_grip` 0.6) and 1.58 (halfway).
- **Wind and density.** Wind +60 in x pushed the freely rolling kart to 16 m/s in 3 s. A density of 12 showed up as the density used.
- **Tuck.** Loads front and rear 703.3 and 931.6 N; tucked 738.6 and 895.8 N; back after releasing.
- **Chassis.** Front corner stiffness a tenth: resting angle six times as large.
- **Slipstream.** The stand-in box was linked into the list at world `0x38`. With its flag at 0 the density went back to 1.227. The slipstream and a collision between two karts were checked with a spawned kart, see [spawning-karts.md](spawning-karts.md).
- **Dirt, heat.** Rolled 10 m over grass, then driven around the test track for 20 s and 60 s at 11 and 12 m/s.
- **Wetness.** Set in worlds 1 and 2, then rain in world 2, each watched for about 20 s.
- **Hold.** With mode 1 the same wind moved the kart only 0.13 m, as expected from 1,258 N of drag and 10,000 N/m. After release it rolled off.
- **Mass.** 100 kg ballast raised mass and loads by the right amount.
- **Forces and velocity.** 200,000 N up for one step made the kart hop. 5 m/s up on all four bodies raised it 1.26 m, the free-flight height.
- **Collisions.** At 10 m/s into the wall the kart came back at 1.4 m/s. With stiffness 1 for classes 1 and 10 it sank in 0.4 m and stopped. With bounce 1 for both it came back at 0.8 m/s, slower than before, so a bounce of 1 doesn't make a trampoline. A bounce of 5 or 10, written into each contact by a hook, does; see [hook-points.md](hook-points.md#inline-hooks).
- **Damage.** At 20 m/s into the wall the front bumper broke off. The kart's mass without driver stayed at 91.6 kg and the loads at 1,634 N.
- **Step length.** With 1 and 4 ms the simulated time still ran at normal speed. One extra call of `0x1e8a30` with 500 ms put it 0.5 s ahead.

Not covered: driving at the limit, online sessions, `soft` objects, changing track temperature or the wing, and every surface not named above.

## Runtime check of forces (2026-12-23, `release14`)

Method: the probe on the test track, `c_kf1` with 166.66 kg, a test script that held the force through the hook, and simulated time and velocity logged in every frame. The acceleration is a line fitted through them.

| Check | Observed |
| ----- | -------- |
| 5,000 N up, 5, 16, 33 and 100 ms per frame | 19.88, 19.91, 19.77 and 18.87 m/s²; 5,000 / mass − 9.81 is 20.19 without air drag, which the longer runs had more of |
| The same at 0.25, 0.5 and 2 times the speed | 20.23, 19.81 and 19.77 m/s² |
| 2,500 N up | 5.18 m/s², calculated 5.19 |
| 3,000 N sideways or forwards, with 5,000 N up | 17.86 and 17.82 m/s², calculated 18.0 |
| 20,000 N up for 3.5 s | 168 m/s, no error; the kart came back down and could be placed |
| 20 and 40 Nm about each axis, without gravity | 0.63 and 1.26 rad/s² about right, 0.52 and 1.06 about up, 1.48 and 2.88 about forward; −40 the opposite; with the kart turned by 90° the axes turned with it |
| 5,000 Nm about up | 44 rad/s, no error, and the kart could be placed |
| 2,500 N up on a spawned kart | rose at 5.4 m/s after 1 s |
| The script crashed while it held a force | the kart fell |

Not covered: a force on the kart while other players watch.

## Unknowns

- Whether a server rejects impossible speeds. Changed grip [was not noticed](connection-quality.md#does-the-server-check-a-changed-kart) by the own host, and no check was found in the code.
- How the forces of a changed kart feel to a driver: only a person can tell.
