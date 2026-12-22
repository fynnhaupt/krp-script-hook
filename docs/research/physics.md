# Kart physics

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of decompiled code and disassembly, the game's `.tyre`, `.cfg` and `.geom` files, and the [runtime check](#runtime-check) below. Offsets and formulas are read from the code unless marked "inferred" or "observed".

Engine, clutch and gears are not covered here. The vehicle object, handles and engine calls are introduced in [game-state.md](game-state.md) and [engine-calls.md](engine-calls.md).

## What a script can change

All of these are plain memory writes or calls on the game's main thread while the kart is on track. "Observed" means it was tried in the running game.

| Effect | How | |
| ------ | --- | --- |
| Gravity | `float` y at ODE world `+0x3C`; world pointer at `0x95A0E0` | observed: lighter, or the kart floats away |
| Grip | `dry_grip` and `wet_grip` per surface in the tyre object ([table](#tyre-object)) | observed: braking from 15 m/s at 2.1, 6.9 and 9.2 m/s² for 0.2, 0.94 (stock) and 3 |
| Tyre temperature, wear, pressure | `double`s in the tyre state, cold pressure in the wheel ([wheel](#wheel-object)) | observed |
| Launch, boost, jump, stop | linear velocity of the kart's four bodies | observed: 5 m/s up on all four gives a 1.3 m jump |
| Push for one step | ODE `AddForce` `0x30dcd0(body, float x, y, z)` | observed |
| Hold the kart in place | engine call 483 `(handle, 1)`, release with `(handle, 0)` | observed against a 60 m/s wind |
| Wind, air density | `float`s in the physics world ([world](#physics-worlds)) | observed |
| Wet track | engine call 337 `(1, double wetness)`, `0`–`1` for the whole track | observed |
| Mass | fuel or ballast fields: mass and inertia are rebuilt every step | observed |
| Bounce and hardness of collisions | material table at `0x622D20` | observed (stiffness) |
| Teleport | engine calls 481, 482, see [Placing a vehicle](engine-calls.md#placing-a-vehicle) | observed there and here |

Things to know:

- **Both front wheels share one tyre object, and so do both rear wheels** (stock tyre sets). A tyre parameter can only be changed per axle. The four [wheel objects](#wheel-object) are separate.
- **The tyre fields `λx`, `λy` and the rolling resistance scale are overwritten every step** (observed). Change `dry_grip` instead.
- Tyre changes survive leaving and re-entering the track (observed), so put the old values back.
- Weather writes stayed until written again during the check. The game sets them all together with engine call 369.
- For slow motion, don't change the step length `0x622D18`: the game then runs more or fewer steps for the same time (observed), and with 4 ms the kart hopped by itself. The time to simulate is the second argument of `0x1e8a30(world, milliseconds)`, so scaling that is the way to try (inferred, not tried).

## Physics worlds

The physics is ODE (Open Dynamics Engine), single precision, y up, in metres, kilograms and seconds. `0x1e36b0(step, callback)` creates three worlds, indexed `1`–`3`, as 0x6160-byte structs from `0x95A0A0`. World 1 is the one with the player's kart on track. Its fields:

| Offset | Address (world 1) | Content |
| ------ | ----------------- | ------- |
| `0x08`–`0x30` | | six pools of vehicles; `0x18` holds the karts |
| `0x38` | | list for the [slipstream](#aerodynamics) |
| `0x40` | `0x95A0E0` | ODE world |
| `0x48`, `0x50` | | ODE space, contact group |
| `0xCE8` | `0x95AD88` | track part: surfaces and [track state](#track-state) |
| `0x3398` | `0x95D438` | conditions value (meaning not known; `0` when dry) |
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

A script that wants to add a force every step hooks `0x1e8530` or `0x1d6e00`; a force added once per frame acts for one step of 2 ms only.

### ODE functions

| RVA | Function |
| --- | -------- |
| `0x30dcd0` | add force at the centre of mass, world axes |
| `0x30dd50` | add force, body axes |
| `0x30def0` | add force at a position |
| `0x30dd10` | add torque |
| `0x30dbb0`, `0x30dbd0` | set linear, angular velocity |
| `0x30dc20`, `0x30dc30` | get linear, angular velocity (pointers) |
| `0x30dae0`, `0x30db30` | set position, rotation |
| `0x30dc40` | set mass |
| `0x30e1a0` | velocity of a point |

The names are inferred from what the functions do. The vectors are passed as three `float` in `xmm1`–`xmm3`.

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

Mass and inertia are summed up again every step (`0x1d8f70`) from the chassis parts, bodywork, wheels, engine, ballast and fuel. The bodywork and wheel masses are therefore live too (inferred).

Far too much fuel does more than add weight: 100 litres made the tank's box so high that the kart left the ground (observed; no tyre load 2 s later).

### Holding a kart

Engine call 483 (`0x1db4e0`) takes `(handle, mode)` and stores the current position at `0x37FA4`. From then on `0x1d6cc0` pulls the central body back: −10,000 N per metre and −1,000 N per m/s, at most 5,000 N per axis. Mode `1` holds all three axes, `2` leaves the height free, `0` releases. The game module uses mode `2` (`0xda5b0`). Call 481 clears it.

## Chassis

Read from the chassis `.cfg` (`0x1cc380`) and `.geom` (`0x1cb260`).

**`.geom`** has only positions, in metres from the kart's origin: the masses (`chassisfront_mass`, `chassiscentral_mass`, `chassisrear_mass`, `engine_mass`, `driver_mass`, `fuel`), the two hinges (`chassisfront_joint`, `chassisrear_joint`), `steercolumn`, `pressure_center` (drag and lift) and `pressure_center2` (sideways and vertical air force), `tyre0`–`tyre3`, and the collision boxes and spheres under `coll`.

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
| rear axle types (`diameter`, `k`, `damping`) | `0x246BC` + 32 per type, chosen one `0x24940` | `k` 48,000–63,000 |
| `Brake/PressureToTorque` | `0x24944` | 0.105 |

Two kinds of flex (`0x1d0e60`, `0x1d13c0`):

- **Corners.** Each wheel sits on an arm of `FlexLength` that turns about one axis. The torque is the wheel's load moment − (k · angle + c · rate) · L². In front, k is the corner's stiffness plus the front hub's; at the back, the axle's `k` plus the rear hub's.
- **Twist.** The two hinges act as springs. Their stiffness in Nm per degree:
  - front: front torsion + front bar + half the middle bar
  - rear: rear torsion + rear bar + half the middle bar + half the distance between the links · axle `k` / 57.3
- The torsion `Damping` is a damping ratio ζ: the torque is 2 · ζ · √(I · K) · rate, with I the reduced inertia of the two bodies. The active damping settings of floor pan, seat mount, crash bars and side pod bars are added to ζ, some of them by half.

The corner records start at `0x24F84`, 228 bytes each in the order front left, front right, rear left, rear right: length `0x00`, torque `0x88`, angle `0x8C`, rate `0x90`, k `0xDC`, c `0xE0`. k and c are rewritten every step from the settings above.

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
| `0x19C`–`0x1A8`, `0x1B8`–`0x1C0` | `s_sz1`–`4`, `q_sx1`–`3` | overturning moment | 0; 0, 0, 0.05 |
| `0x1AC`, `0x1B0` | `q_sy1`, `q_sy2` | rolling resistance | 0.01, 0 |
| `0x1B4` | | rolling resistance scale, written every step | |
| `0x1C4`, `0x1C8` | `g_Czphi1`, `g_Dzphi1` | read; no use found in the force function | 3, 0.15 |
| `0x234` + 32 · surface | `dry_grip` `+0x00`, `wet_grip` `+0x04`, `resistance_dry` `+0x10`, `resistance_wet` `+0x14` | per [surface](#surfaces) | |
| `0x418` | `OptTemperature` | `double`, °C | 40–80 |
| `0x420`, `0x428` | `BelowTempFactor`, `AboveTempFactor` | `double`, width of the temperature curve | 2–3, 0.9–1.8 |
| `0x430`, `0x438`, `0x440` | `HeatingFactorLong`, `Lat`, `Roll` | `double` | 0.0013–0.0027 |
| `0x448` | `WearRate` | `double` | 0.0002–0.00025 |
| `0x450`, `0x454` | `NumKeys`, `Key0`… | wear curve: pairs (wear, grip) | (0.9, 0.98), (1, 0.8) |
| `0x480` | `pressure/range` | lowest, step, count | 40, 5, 100 |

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
| Dirt, paved only | 1 − 0.3 · the largest of grass, sand and dust on the tyre |

The observed values fit this: λ was 0.8746 for `dry_grip` 0.94, 20 °C (best 70, factor 2.5) and 60 kPa (best 85), which is what the formula gives.

The rolling resistance scale is the surface's resistance · `OptimalPressure` / pressure (observed: 85 / 60 = 1.417 on asphalt, 28.3 on sand).

### Forces

1. **Load** (`0x1d2fd0`): Fz = deflection · spring + damper + soft ground, along the ground's normal. The free radius grows with the spin.
2. **Soft ground**: the ground itself gives way with a stiffness that depends on the surface: soft soil 15,000, sand 10,000, grass, soil and gravel 20,000, artificial turf 36,000, compact soil 40,000. Paved surfaces don't. Observed under a standing kart: 7 mm on sand, 4 mm on grass and soil.
3. **Slip**: slip ratio and slip angle go through the carcass's deflection first (at most 0.2 and 0.4), so the force builds up with a delay. Below 2.5 m/s there is extra damping, so a kart can stand still.
4. **Curves** (`0x243640`): longitudinal force, lateral force and the three moments. Longitudinal and lateral slip weaken each other through the `r_` parameters.
5. The force acts on the front or rear body at the contact point.

### Heat, pressure and wear

- The tread has three zones, each with its own temperature and wear, weighted with its share of the load.
- Heat per step comes from sliding sideways, sliding lengthwise and rolling, each with its `HeatingFactor`. It is shared among the zones, and the wear grows by heat · `WearRate`.
- The zones cool towards the air (faster with speed) and exchange heat with a core. Water cools them towards the track temperature.
- Hot pressure = (cold + 100) · (core + 273.15) / (cold reference + 273.15) − 100.
- A new run starts with all temperatures at the air temperature (`0x1db110`).

### Wheel object

Four per kart, at vehicle object `0x25510` + `0x868` · i, in the order front left, front right, rear left, rear right.

| Offset | Content |
| ------ | ------- |
| `0x00` | pointer to the tyre object |
| `0x08` | vertical spring in N/m |
| `0x0C`, `0x10` | tyre deflection, soft ground deflection (both negative) |
| `0x18`, `0x1C` | cold and hot pressure. Only the cold one is worth writing |
| `0x24`, `0x28` | free and loaded radius |
| `0x30` | matrix, wheel in the kart |
| `0x654`, `0x658`, `0x664` | ground found, its normal, its point |
| `0x670` | [surface](#surfaces) under the wheel (`int`) |
| `0x674`, `0x678`, `0x67C` | rubber, wetness, dust of the track here |
| `0x6C0` | touches the ground |
| `0x6D8` | load Fz in N; `0` in the air |
| `0x6E8` | tyre surface speed |
| `0x6EC`, `0x6F0` | slip ratio, slip angle in degrees |
| `0x6F8` | camber in degrees |
| `0x6FC`, `0x700`, `0x704`–`0x70C` | longitudinal and lateral force in N, three moments |
| `0x780`, `0x784` | spin in rad/s, angle in rad |
| `0x7A0` | pointer to the tyre's state: `double` temperature[3], `double` wear[3] |
| `0x7A8`, `0x7B0` | `double` reference and core temperature |
| `0x7B8`–`0x7D0` | four `double` heat rates: to air 0.002, by speed 0.0008, core 0.05, by water 0.0025 |
| `0x7F8` | skid strength |
| `0x7FC`, `0x800` | peak friction, longitudinal and lateral |
| `0x804`, `0x808`, `0x80C` | grass, sand, dust on the tyre, `0`–`1` |

Sum of the four loads / 9.81 = kart and driver in kg (observed: 1,634.6 N, 166.6 kg).

## Surfaces

The index is the track file's [material class](track-files.md); the names are the sections of the `.tyre` files. Paved are `0`–`3`, `6` and `8`.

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

Grass sticks to a tyre at 0.02 per metre driven on it and comes off at 0.004 per metre, up to three times faster in the wet. Sand works the same way. So the first few hundred metres after an excursion have less grip.

### Track state

The track keeps rubber, dust and wetness in grids along its centre line, as `int` scaled by 2³¹ − 1. Driving lays down rubber, moves dust to the sides and clears water.

| Engine call | Function | Arguments | Effect |
| ----------- | -------- | --------- | ------ |
| 317 | `0x1e5880` | `(world)` | rubber back to the state it was loaded with |
| 326 | `0x1e5a00` | `(world, double)` | how fast tyres change rubber and dust, default 1 |
| 327 | `0x1e5a30` | `(world)` | dust back to the loaded state |
| 336 | `0x1e5be0` | `(world)` | wetness back to the loaded state |
| 337 | `0x1e5c10` | `(world, double)` | same wetness everywhere, `0`–`1` |
| 345 | `0x1e5ed0` | `(world, double)` | how fast tyres clear water, default 1 |

The `int` at world `0xE10` (`0x95AEB0`) is the wetness off the grid only: writing it did nothing on the track (observed). Use 337.

## Aerodynamics

`0x1d4550`, on the central body. The air speed is the kart's velocity minus the wind, in the kart's axes.

| Offset | Content | Stock (`c_kf1`) |
| ------ | ------- | --------------- |
| `0x249AC`, `0x249B0`, `0x249B4` | area from the side, from above, from the front in m² | 1.2, 2, 0.57 |
| `0x249B8`–`0x249C0` | damping of rotation | 0 |
| `0x249C4` | drag coefficient | 0.8 |
| `0x249C8` | lift coefficient; negative is downforce | −0.135 |
| `0x24994`–`0x249A8` | coefficients per side: sideways, vertical, and air from behind (`0x249A8`) | 1 |
| `0x249CC` | density used, after slipstream | |

- Drag = ½ · coefficient · front area · density · speed². Air from behind uses `0x249A8` instead of the drag coefficient. Lift is the same with the lift coefficient, forward only.
- Fully tucked (`0x24AC4` above 0.9) lowers the drag coefficient by up to 10 %. Each detached part called `fbumper` raises it by half.
- **Slipstream** (`0x1d5960`): each vehicle leaves a box behind it, 0.04 · speed² metres long, 3 m wide and 1 m high. Inside, density is lower by up to 40 %, less with distance and to the side.
- **Resistance boxes** (`0x1d54b0`): the kart's shapes and wheels are tested against boxes loaded with the track's objects, and get a drag force where they overlap. What the boxes stand for is not known.
- The code supports a wing (`0x1d5110`), but no stock kart has one.

## Driver

`0x1d5a80` ties the driver's body to its seat with damped springs. The driver has no weight-shift control: the body swings by itself, and that moves the load between the wheels.

| Direction | Spring, for a driver of m kg |
| --------- | ---------------------------- |
| sideways | 1,000 · m N/m |
| up, down | 200 · m, or 100,000 against the seat |
| forward, back | 1,000 · m, or 25,000 · (seat stays setting + 2) against the seat |

Each force is limited to 10,000 N, and the opposite force goes to the central body. Similar springs hold its rotation. `0x24AC0` and `0x24AC4` are the tuck and its progress.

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
| 11 | 100 | 0.1 | 25 | not traced |

- Friction and bounce of a contact are each √(a · b). Stiffness and damping come from both stiffnesses and masses.
- These rows are for shapes hitting each other. Tyres on the ground don't use them: see [Tyres](#tyres).

## Damage

Only bodywork parts break (`detachable` in the bodywork's `.cfg` and `.geom`). The array is at `[0x23320]`, its count at `0x23318`; a part has 1,760 bytes. `c_kf1` has five: front bumper, nassau panel, the two side pods, rear bumper (order inferred from the bodies they hang on).

| Offset | Content |
| ------ | ------- |
| `0x00` | name |
| `0x70`, `0x7C`, `0x80` | centre of mass, mass, size for the inertia |
| `0x8C` | `scracth_speed` (spelled like this in the files) |
| `0x90`, `0x94` | number of damage levels, their `force` values |
| `0xA0`, `0xA4` | can break off, `break_force` |
| `0xA8` | impact sum of this step |
| `0xAC`, `0xB0` | scratched, damage level |
| `0xB4` | body it hangs on: 0 front, 1 central, 2 rear |
| `0x608`, `0x610` | its own body, detached |

- Each contact adds its closing speed to the hit part, and less to the others the further away they are. So `force` and `break_force` are compared with a sum of closing speeds in m/s, not with a force.
- A broken part becomes a body of its own. The kart gets the higher drag above; whether it also gets lighter is not checked.
- Nothing else on the kart is damaged by a crash in the code read here: no bent axle, no broken wheel.
- All parts are whole again after a reset with engine call 482.

## Runtime check

Runtime check (2026-12-22, `release14`), with the probe on the test track, kart `c_kf1`, alone in a time trial. Values were read and written with the probe's `peek`, `poke`, `engine` and `call`; "at rest" means braked.

- **Gravity.** −9.81 was there. With −3 the four loads fell from 1,634.6 N to 499.5 N (166.6 kg · 3). With +1 the kart was 2.6 m up after 2 s. Back at −9.81 it landed and stood as before.
- **Grip.** Braking from 15 m/s with `dry_grip` 0.94, 0.2 and 3: about 6.9, 2.1 and 9.2 m/s². Peak friction followed in proportion (1.92, 0.41, 6.14). A written λx was back at its old value a second later.
- **Temperature, wear, pressure.** Peak friction of the front left wheel: 1.93 at 20 °C, 1.01 after writing 200 °C, 2.06 at 70 °C (the optimum), 1.58 with wear 1. A cold pressure of 110 instead of 60 gave 1.85. All fit the formulas above.
- **Tyre radius.** 0.25 instead of 0.134 m in front lifted the kart.
- **Surfaces.** Placed on each pad, the wheel's surface index was 4, 5, 6, 3, 7 and 1 for grass, sand, kerb, concrete, soil and `TRKBASPH`, and the peak friction matched each `dry_grip`.
- **Wet track.** Engine call 337 with 1 and 0.05: peak friction 1.23 (`wet_grip` 0.6) and 1.58 (halfway).
- **Wind and density.** Wind +60 in x pushed the freely rolling kart to 16 m/s in 3 s. A density of 12 showed up as the density used.
- **Hold.** With mode 1 the same wind moved the kart only 0.13 m, as expected from 1,258 N of drag and 10,000 N/m. After release it rolled off.
- **Mass.** 100 kg ballast raised mass and loads by the right amount.
- **Forces and velocity.** 200,000 N up for one step made the kart hop. 5 m/s up on all four bodies raised it 1.26 m, the free-flight height.
- **Collisions.** At 10 m/s into the wall the kart came back at 1.4 m/s. With stiffness 1 for classes 1 and 10 it sank in 0.4 m and stopped. With bounce 1 for both it came back at 0.8 m/s, slower than before, so bounce alone doesn't make a trampoline.
- **Damage.** At 20 m/s into the wall the front bumper (`break_force` 50) broke off.
- **Step length.** With 1 and 4 ms the simulated time still ran at normal speed.

Not covered: driving at the limit, sessions with other karts (slipstream, kart against kart, online), changing track temperature or the wing, heating while driving, and every surface not named above.

## Unknowns

- The conditions value at world `0x3398`, and what physics worlds 2 and 3 differ in.
- What the resistance boxes on a track are for.
- Whether changed physics is noticed or rejected in an online session.
- Whether scaling the time passed to `0x1e8a30` gives usable slow motion.
- How the forces of a changed kart feel to a driver: only a person can tell.
- The use of `g_Czphi1` and `g_Dzphi1`, and the rotation springs of the driver in detail.
