# Vehicle

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis (Hex-Rays pseudocode and disassembly), and runtime checks with the probe. What was seen in the running game is marked "observed" and collected in [Runtime check](#runtime-check-2026-12-22-release14), or in the file linked next to it; the rest was read in the code. "Inferred" marks a meaning the code only suggests.

The engine's vehicle object of a kart: what a script can read from it, what it can change, and the engine calls around it. Types are `f32` unless a table says otherwise. Matrices are 4×4 `f32`, row by row: rotation in the first three columns (right, up, forward), position in the fourth, `y` up. Wheels are numbered 0 front left, 1 front right, 2 rear left, 3 rear right.

## What a script can do

| Goal | How | Checked |
| ---- | --- | ------- |
| Read a kart's state | Read the 512 struct in its kart slot at `+0x85A4`; no engine call needed. See [The 512 struct](#the-512-struct) | observed for the local kart |
| Change the kart's velocity | Write the linear velocity of its four [bodies](#bodies), not the vehicle's velocity field | observed |
| Make it jump | The same, with `y` | observed |
| Move it a little, keeping its speed | Add the same offset to the position of all four bodies | observed |
| Turn it, or move it far | Turn all four bodies around one point: positions, matrices and quaternions, and the wheels' contact points with them, see [Bodies](#bodies) | observed |
| Put it somewhere, standing | Engine call 481 `(handle, x, z, yaw, y)`; 482 also resets fuel, temperatures, damage and tyres | observed |
| Push it | Add a force to the central body with `0x30dcd0`, each 2 ms step: the force only lasts one step | observed |
| Freeze it | Engine call 483 `(handle, 1)`; `(handle, 0)` lets go | observed |
| Put more karts on the track | Engine calls 479 and 482, see [spawning-karts.md](spawning-karts.md) | observed |
| Take it out of the simulation | Engine call 484 `(handle)`; 481 brings it back | observed |
| Change fuel, temperatures, engine speed, engine damage, gear, drag, tyre temperature, pressure and wear | Write the fields in [What sticks when written](#what-sticks-when-written) | observed |
| Change the setup while driving | Read it with 489, change it, apply it with 488; some values wait for the next 481 or 482, see [Setup and tyres](#setup-and-tyres) | observed (fuel and tyre pressure) |
| Switch driving aids | The game sets them every frame (516–523), so replace the argument of those calls or the game's settings, not the vehicle's fields | read; that a written field is overwritten: observed |

All of this applies to a kart simulated on this machine. A remote kart and a kart in a replay have no such object, see [Vehicle pools](#vehicle-pools). In an online session the server takes the kart's motion as the client sends it, so a change is real for the other players too: see [two-clients.md](two-clients.md#who-decides-what).

**Finding the object:** the kart slot (see [game-state.md](game-state.md#kart-slots)) holds the engine handle at `+0x4`. `0x1e90b0(int handle)` returns the pointer to the vehicle object, or null.

## Bodies

The physics is a rigid body engine linked into `kart.exe` (inferred: Open Dynamics Engine, from the shape of its functions; the function names below are descriptions). A kart is not one body but four, joined by hinges and springs, plus one for each part that has come off. **The wheels are no bodies:** the vehicle code computes their forces itself.

Pointers to the bodies in the vehicle object:

| Offset | Body |
| ------ | ---- |
| `0x24B40` | front part of the chassis |
| `0x24B48` | central part |
| `0x24B50` | rear part |
| `0x24AB8` | driver |

`0x24B38` is the collision space, `0x24C18` and `0x24C20` are the two hinges between the chassis parts.

Fields of a body:

| Offset | Content |
| ------ | ------- |
| `0x48` | mass, kg |
| `0xC0` | position of its centre of mass, vec3 |
| `0xD0` | rotation, 3 rows of 4 |
| `0x100` | the same rotation as a quaternion |
| `0x110` | linear velocity, vec3, m/s, world axes |
| `0x120` | angular velocity, vec3, rad/s, world axes |
| `0x130`, `0x140` | force and torque collected for the next step |

Functions on a body (first argument the body, then `f32` values):

| RVA | Does |
| --- | ---- |
| `0x30dae0` | set position |
| `0x30db30` | set rotation (pointer to a 3×4 matrix) |
| `0x30dbb0`, `0x30dbd0` | set linear, angular velocity |
| `0x30dbf0`, `0x30dc00`, `0x30dc20`, `0x30dc30` | get a pointer to position, rotation, linear, angular velocity |
| `0x30dcd0`, `0x30dd10` | add a force, a torque, in world axes |
| `0x30dd50`, `0x30de20` | add a force, a torque, in the body's axes |
| `0x30def0` | add a force at a point (force, then point, world axes) |
| `0x30e3d0`, `0x30e3f0` | enable, disable the body |

Rules for changing motion:

- **Change all four bodies alike.** Setting only the central body to 5 m/s made the whole kart faster by about 1.1 to 1.3 m/s; setting all four left it at 4.8 m/s (observed).
- The physics runs in steps of 2 ms (see [engine-calls.md](engine-calls.md#physics-step)). Each step (`0x1e8530`) turns the inputs into forces (`0x1d6e00`), handles collisions, moves the bodies (`0x30e590`), and then **copies the bodies' state into the vehicle object** (`0x1d9500`). So the matrices, velocity, speed and acceleration in the vehicle object are results. A value written there is gone after the next step and does not move the kart (observed for the velocity and the matrix; both writes disturbed the kart by a few cm/s for some steps).
- Write from the game's main thread, between two frames or in a callback, as the probe does. Writing from another thread can hit the middle of a step (inferred).
- The wheels keep their own angular speed, so a kart sped up through its bodies first drags its wheels along. To avoid the dip, also write speed / tyre radius to the front wheels' `+0x780` and to the rear axle speed `0x246B0` (observed: set to 8 m/s, the kart then lost only the 0.2 m/s each second it always loses when rolling).
- **Turning on the ground gets a kick from the tyres.** They take their slip from how far the contact point moved since the last step (`0x1d1850`). A kart turned by 90° on the spot was thrown back by about 11° within 0.1 s; turned in the same way but 0.3 m higher, it landed and kept exactly 90° (observed).
- **To move or turn a kart far, move its contact points too:** `+0x68C` (the step before) and `+0x698` (the last step) of each wheel. The tyres take their speed over the ground from the difference, divided by the step (`0x1d1850`). With 40 m between them the game looked for ground outside the track's grid and ended (`0x250c8c`, observed). With both points turned and moved along, a kart jumped 160 m, and one turned by 90° on the ground kept 90.1° without a kick (observed).
- An angular velocity alone only works in the air: 3 rad/s written to all four bodies of a standing kart was gone within 0.1 s; during a jump the kart kept turning, at 1.7 rad/s (observed). The bodies share the turn through their hinges, so it is lower than what was written (inferred).

## What sticks when written

Observed: the value is still there afterwards and the simulation goes on from it.

| Offset | Type | Content | Effect of a write |
| ------ | ---- | ------- | ----------------- |
| `0x23958` | f64 | fuel, litres | `0`: the engine dies. Refilling alone does not start it again |
| `0x23BE0` | f32 | engine speed, revolutions per second | jumps there and falls back on its own; in gear the driveline pulls it back (inferred). **Below the stall speed the engine dies, above it a dead engine runs again**: `5` killed it, `60` restarted it |
| `0x23CF8` | f64 | engine temperature, °C | cools or heats on from there |
| `0x23D20` | f64 | water temperature, °C | as above |
| `0x23D40` | f64 | cylinder temperature, °C | as above |
| `0x23DC8` | f64 | engine damage, percent (0–100) | grows on from there |
| `0x23DD0` | int | engine broken | `1` stops the engine; undo it with `0` here and an engine speed above stalling |
| `0x23920` | f32 | ballast, kg | `200` instead of `1`: the mass rose from 166.7 to 365.7 kg, and 5,000 N lifted the kart with 3.9 m/s² |
| `0x24690` | f64 | final drive: teeth in front / behind | `1/3`, `1/9`, `1/12` instead of `1/6.67`: after 2.5 s of full throttle 2.6, 8.4 and 13.8 m/s instead of 5.8 |
| `0x23C90` | f32 | largest torque of the clutch, Nm (`34` on `c_kf1`) | `0`: the engine revved to its limit and the kart stood; `3`: 1.8 instead of 5.8 m/s after 2.5 s |
| `0x23328`, `0x2332C` | f32 | stiffness of the front corners, N/m | a tenth to five times as much: the kart drove on and turned differently |
| `0x249C4` | f32 | drag coefficient (`0.8` on `c_kf1`) | `20` slowed the kart from 4.9 to 4.3 m/s in 0.6 s, where it otherwise loses about 0.07 m/s |
| `0x23A0C` | f32 | brake bias, 0–1 (only for a braking system with bias) | written with engine call 502, kept |
| `0x24234` | int | gear, `0` neutral | with the aids `autoshift` and `shifthelp` off (their [globals](#driving-aids) at `0`), `3` written in neutral stayed, and `b_kz1` drove off in it. With both on, it was gone 0.5 s later |
| wheel `+0x18` | f32 | cold tyre pressure, kPa | the pressure `+0x1C` follows at once: 60 to 90 |
| wheel `+0x20` | f32 | `Friction` in the chassis file: drag of the wheel bearing, up to half this value in Nm (`0x1d2fd0`) | `20` instead of `0.5` on all wheels: the kart slowed by 1.7 instead of 0.2 m/s each second, as calculated. `100`: by 8.4 instead of 0.5 from 15 m/s |
| wheel `+0x7A0` → | 3 × f64, 3 × f64 | pointer to the tyre's tread temperatures (°C) and wear, three zones each | both continue from the new value |
| wheel `+0x7B0` | f64 | air temperature inside the tyre, °C | the pressure (wheel `+0x1C`) follows: 60 kPa at 20 °C became 94 at 82 °C |

Observed not to work:

| Offset | Content | Why |
| ------ | ------- | --- |
| `0x24CC0`, `0x37B60` | matrix, velocity | rewritten every step from the bodies. Until that step they are out of date after a move; writing them too made the kart jump and turn by itself (observed) |
| `0x37AEC`, `0x37AFC`, `0x37B08`, `0x37B2C`, `0x37B30`, `0x37B44`, `0x37B4C` | driving aids | the game sets them again every frame (observed for `0x37B30`) |
| `0x24D4C`–`0x24D78` | inputs | the same; override the engine calls instead, see [engine-calls.md](engine-calls.md#where-the-controls-are-set) (read) |
| `0x23DC0` | engine stalled | a result of the engine speed: `1` written to a running engine was back at `0` |
| `0x24A50` | driver mass | the driver's body keeps its mass; it is only applied when the kart is set up (inferred) |

## The 512 struct

Engine call 512 is `(handle, out, index)` (`0x1de480`). It clears 5,716 bytes and fills them from the vehicle object. If the kart is not in the simulation it returns `1` and leaves the zeros.

**Every kart slot holds a copy of this struct at `+0x85A4`**, refreshed by `0x28ef0`: in the client tick, every 30 ms, and also in every frame while the pit, a track screen or the replay of the running session is shown (see [game-state.md](game-state.md#live-block)). So the slot field for a struct offset is `0x85A4` + offset, for example speed at slot `+0x8614`. For a remote kart, only part of it is filled, see [Remote karts](#remote-karts). `0x85A0` in the slot is an `int`: `1` while the kart is on the track (observed: `0` in the pit).

### The index

The index picks one of three independent readers. For each the vehicle collects, since that reader's last call, the steering torque and the steer rate (averaged into `0x00` and `0x60`) and the last gear shift (`0xBC`). Reading clears them for that reader only (observed: a second read in the same frame returns `0`). All other fields are the same for every index (read; compared at runtime for 1 and 3).

| Index | Used by |
| ----- | ------- |
| `0` | the client tick, for the copy in the kart slot, and the setup screen (`0xda8c0`) |
| `1` | the pit, track and replay screens, for the copy in the kart slot |
| `2` | `RunTelemetry` (`0x11f7c0`) |
| `-1` | the recording of trainer data (`0x365c0`) |

A script should pass `-1`: then it takes nothing away from the game, and the three fields are `0` (observed for `0x00`; any other index outside 0–2 does the same).

### Fields

Motion and inputs:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x00` | f32 | mean steering torque since the last read: what the front tyres put on the steering column, Nm (`0x1d90c0`) |
| `0x04`, `0x08` | f32 | mean slip ratio of the front, rear wheels |
| `0x0C`, `0x10` | f32 | mean slip angle of the front, rear wheels, degrees |
| `0x14` | int | `1`: filled, so the kart is on the track |
| `0x18` | matrix | kart matrix (`0x24CC0`) |
| `0x58` | f32 | steer, −1 to 1, right positive |
| `0x5C` | f32 | the same as an angle of the steering wheel, degrees |
| `0x60` | f32 | mean steer rate since the last read, in units of `0x58` per second |
| `0x64` | vec3 | velocity, m/s, world axes |
| `0x70` | f32 | speed, m/s |
| `0x74` | vec3 | angular velocity, rad/s, kart axes; `y` is positive when turning right (observed) |
| `0x80` | vec3 | acceleration in g, kart axes (right, up, forward), without gravity (observed: near 0 when standing) |
| `0x8C`, `0x90`, `0x94`, `0x98` | f32 | throttle, brake, front brake, clutch as applied, 0–1 |
| `0x9C` | f32 | shift lever, −1 to 1 |
| `0xA0` | f32 | throttle the engine gets, idle included |

Engine and cockpit:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0xA4` | f32 | engine speed, revolutions per second |
| `0xA8` | int | engine stalled or broken |
| `0xAC` | f32 | how far the rev limiter cuts in, 0–1 |
| `0xB0` | f32 | speed of the gearbox's output shaft with the front sprocket, revolutions per second; `0` without a gearbox |
| `0xB8` | int | gear, `0` neutral |
| `0xBC` | int | shift since the last read: 1 up, 2 down, 3 failed |
| `0xC0` | f32 | fuel, litres |
| `0xC4`, `0xC8`, `0xCC` | f32 | cylinder, engine, water temperature, °C |
| `0xD0` | f32 | thermostat opening, 0–1 |
| `0xD4` | f32 | temperature for the dashboard: water if the kart has a radiator, else engine for an electric kart, else cylinder |
| `0xD8`, `0xDC` | f32 | radiator covering, and the most it can be |
| `0xE0` | int | starter: 1 cranking, −1 kill switch |
| `0xE4` | 4 × f32 | flex of the chassis at each corner, an angle |

Wheels, 4 records of 188 bytes from `0xF4`:

| In the record | Type | Content |
| ------------- | ---- | ------- |
| `0x00` | int | touches the ground |
| `0x04` | int | material: 3–7 as in the vehicle; 0, 1, 2 and 8 all become `0` |
| `0x08` | f32 | wetness of the track here, 0–1 (observed: `0.5` after engine call 337 `(1, 0.5)`) |
| `0x0C` | f32 | load, N |
| `0x10`, `0x1C` | vec3 | contact point, ground normal |
| `0x28` | matrix | wheel matrix |
| `0x68` | vec3 | lowest point of the tyre |
| `0x74`, `0x78` | f32 | slip ratio, slip angle, each divided by the value where the tyre grips best |
| `0x7C` | f32 | load divided by a quarter of the kart's weight |
| `0x80` | vec3 | velocity at the contact patch |
| `0x8C`, `0x90` | f32 | angular speed, rad/s; rotation, degrees 0–360. In the drawn model the rotation turns only the front brake disc; the wheel turns with its matrix (`0x77340`) |
| `0x94` | f32 | radius under load, m |
| `0x98` | f32 | front brake, as a fraction |
| `0x9C`, `0xA0`, `0xA4` | f32 | dirt picked up, 0–1: dust, grass (material 4), sand (material 5) |
| `0xAC` | 3 × f32 | wear of the three tread zones |

`0xA8` and `0xB8` in the record are never written. Tyre temperatures and pressures are not in this struct, but in [engine call 491](#reading-tyres-and-fuel-491).

Chassis and parts:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x3E4` | 2 × 76 bytes | left, right front spindle: matrix, then at `+0x40` the wheel's heading in degrees, then two extra angles in degrees: `+0x44` (`0x253D8` in the vehicle, right `0x254A4`) tilts the wheel about the kart's forward axis, `+0x48` (`0x253DC`, right `0x254A8`) is added to its steering angle (`0x1c9ce0`; both observed through [the pose of 526](kart-models.md#the-pose-of-526)). Placing a kart and drawing a remote one set both to `0` (`0x1da1d0`, `0x27910`) |
| `0x47C`, `0x480` | f32 | rear axle speed, rad/s; angle, degrees |
| `0x484` | f32 | rear brake applied |
| `0x488` | int | number of the current tyre type in the `.cfg` file of the kart's tyres (`tyresettype0` …), from 0; it picks the tyre model that is drawn (`0x1cd3a0`, `0x77340`) |
| `0x48C` | int | number of detachable parts, up to 15 |
| `0x490` | 244 bytes each | the parts, see below |
| `0x12DC` | f32 | position of a movable wing |
| `0x12E0` | int | never written by 512, so `0`. The drawing code reads it: `1` hides the driver and his helmet (`0x77340`, `0x7c8a0`; observed, see [kart-models.md](kart-models.md#what-the-pose-reads)). The game sets it for a kart in its pit place or on its stand (`0x298d0`, `0x29340`) |
| `0x12E4`, `0x1324`, `0x13E4` | matrix | kart matrix, moved to a point of the chassis's `.geom` file: `driver`, `driver_eyes`, `stand_link` (`0x22F20`, `0x22F2C`, `0x22F38` in the vehicle). For `c_kf1` the first and third are the kart's origin; the eyes are 0.22 m behind and 0.73 m above it (observed) |
| `0x14D4` | matrix | steering column |
| `0x1514` | 4 × vec3 | steering rod ends: two at the column, two at the wheels |
| `0x1544` | 2 × 88 bytes | front wheel geometry: matrix, then at `+0x40` caster and `+0x44` kingpin inclination in degrees, `+0x4C` and `+0x50` caster and kingpin offset in metres (names from the game's debug display, `0x121100`), `+0x54` the heading of the wheel's arm in degrees, measured the other way round: −9.6 where the spindle's heading was 10.7 (observed). `+0x48` is never written |
| `0x15F4` | 2 × (vec3, vec3) | the two chassis hinges (`0x24C28` in the vehicle): both vec3 are points in the world |
| `0x1624` | 4 × vec3 | the chassis corners |

A part record: name (100 bytes), then `int`s at `0x64` was hit, `0x68` damage level, `0x6C` came off, the matrix at `0x70` once it is off, the matrix at `0xB0` in its place on the kart, and at `0xF0` an `int` that says it has come to rest. The stock `c_kf1` has `fbumper`, `nassau`, `sidepodleft`, `sidepodright`, `rbumper` (observed).

Driver:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x1364`, `0x1368` | int, f32 | tucked, and how far, 0–1. The second only means something while the first is `1`: it keeps counting down below 0 afterwards (observed: −40) |
| `0x136C` | int | hand action: 1 shifting up, 2 shifting down, 3–8 the [gestures](input.md#gestures), 9 front brake, 10 covering the airbox (`0x1d5a80`) |
| `0x1370`, `0x1374`, `0x1378` | f32, int, f32 | its target, phase and blend |
| `0x137C`–`0x1388` | as above | the other hand: 1 clutch, 2 covering the radiator |
| `0x138C`, `0x1394`, `0x1398` | int, int, f32 | looking left (1) or right (2), phase, amount |

Distance, averages and details:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x139C` | f32 | distance driven, m |
| `0x13A4` | int | simulated time, ms |
| `0x13A8` | 5 × vec3 | the running averages of [engine call 513](#running-averages-513). `0x13B4`, the first value of slot 1, leans the driver's head in the drawn model: half the value, limited to ±1 (`0x77340`) |
| `0x1424`, `0x1428`, `0x142C` | f32 | wheelbase, front track, rear track, m, measured between the contact points |
| `0x1430` | f32 | height of the centre of gravity above the ground, m |
| `0x1434` | 4 × 5 f32 | for each wheel: load, camber to the ground in degrees (wheel `+0x6F8`), longitudinal and lateral deflection of the tyre, and wheel `+0x728`, always 0 (it adds up a tyre model output that `0x243640` sets to 0). The camber has its sign turned for the left wheels, so both sides read alike: −1.47 and −1.43 in front on a standing `c_kf1` (observed) |
| `0x1484`, `0x1488` | f32 | front, rear ride height, m |
| `0x148C` | f32 | engine damage, percent |
| `0x1490` | f32 | amount of fuel in the mixture; the driving screen shows it as `Engine Mix` |
| `0x1494` | 10 × f32 | damage of each gear |
| `0x14BC`, `0x14C0`, `0x14C4` | int, f32, f32 | gears taken out since the kart was placed: count, and the least and most torque on the gear, each a mean over one shift (`0x1cf1b0`). `3.4e38` and `−3.4e38` while there is none |
| `0x14C8`, `0x14CC`, `0x14D0` | int, f32, f32 | the same for gears put in, with the speed difference in the gearbox instead of the torque. More in [engine-and-drivetrain.md](engine-and-drivetrain.md#gearbox) |

`0xB4` and `0x13A0` are never written; `0x1390` is always `0`. Which fields move the drawn kart: [kart-models.md](kart-models.md#what-the-pose-reads).

## The vehicle object

229,600 bytes, created by engine call 479 (`0x1ce460`), which also loads the part files; its arguments are in [spawning-karts.md](spawning-karts.md#creating-479). Only fields that seem useful to a script are listed; the ones in the tables above are not repeated unless a neighbour helps.

### General, brakes and engine

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x8` | ptr | physics world: air temperature at `+0x339C`, track temperature `+0x33A0`, air density `+0x33A4`, wind vec3 `+0x33A8` |
| `0x10` | text | kart id |
| `0x30`, `0x38` | int, array | number of tyre types, and the types, `0x5D00` bytes each (id first, name at `+0x64`) |
| `0x22E3C` | int | current tyre type |
| `0x23010`, `0x232F0`, `0x23BA8`, `0x24A30` | text | ids of the chassis, bodywork, engine, driver |
| `0x23030`, `0x23034`, `0x23038` | f32 | masses of the front, central, rear chassis part |
| `0x23318`, `0x23320` | int, ptr | number of detachable parts, and the parts, `0x6E0` bytes each |
| `0x23940`, `0x23944`, `0x23948`, `0x23950` | f32, f32, int, int | fuel choices of the setup: least, step, number of steps, chosen step |
| `0x239F8`, `0x23A00` | f64 | battery capacity and charge (electric karts) |
| `0x23A08` | int | braking system: 0 rear only, 1 separate front brake, 2 four wheels with bias |
| `0x23BD8` | f32 | engine inertia |
| `0x23BE4` | int | electric |
| `0x23BE8`, `0x23BEC`, `0x23BF0` | f32 | idle, highest, stall speed, revolutions per second |
| `0x23C1C`, `0x23C20` | int, f32 | number of rev limiters, and their speeds |
| `0x23C40`, `0x23C48` | int, ptr | torque curve: number of points, points of 8 bytes: engine speed (revolutions per second), torque (Nm, inferred from the stock values) |
| `0x23C68` | f32 | engine torque, in the unit of the torque curve |
| `0x23C8C`, `0x23C90`, `0x23CA0` | int, f32, f32 | has a clutch, its largest torque, how far it is engaged (0–1) |
| `0x23CA8`, `0x23CAC`, `0x23CB0` | int, f32, f32 | centrifugal clutch, and the engine speeds between which it closes |
| `0x23CF0` | f32 | best engine temperature |
| `0x23D70`, `0x23D7C` | int, f32 | radiator settings (`0`: no radiator), covering |
| `0x23DC4` | f32 | engine speed that breaks the engine, revolutions per second |
| `0x23DD4`, `0x23DE0` | int | has a starter, starter state |
| `0x23E0C`, `0x23E10`, `0x23E14` | f32 | shift light speed (revolutions per second), temperature alarm low and high |

### Driveline, air, driver

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x2413C` | int | number of gears; `0` without a gearbox |
| `0x2418C` + 4·gear | f32 | ratio of each gear |
| `0x241B8`, `0x24208` | f64[], int[] | damage of each gear, gear broken |
| `0x24264`, `0x24268` | int | shifting, and the phase: 2 disengage, 4 move, 8 engage, 32 wait |
| `0x242FC` | int × 3 | last shift for each reader of 512 |
| `0x24690` | f64 | final drive ratio: teeth of the front sprocket / rear sprocket |
| `0x246B0` | f32 | rear axle speed, rad/s; the rear wheels copy it every step |
| `0x249C4`, `0x249C8`, `0x249CC` | f32 | drag and lift coefficient, air density at the kart after slipstream |
| `0x24A50` | f32 | driver mass, kg |
| `0x24A78` | matrix | driver matrix |
| `0x24AF8` | f64 | distance driven, m |
| `0x24B00` | f32 | minimum mass from the kart file, kg |
| `0x24B04` | f32 | mass of the kart without its driver, kg (inferred; it fits: 91.7 + 75 kg against 1,636 N on the wheels) |

### Inputs, aids and motion

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x24D4C`–`0x24D64` | f32 ×5, int ×2 | what the game sent: steer, throttle, brake, front brake, clutch, shift, shift lever held |
| `0x24D68`–`0x24D78` | f32 | the same five as applied |
| `0x24F54`, `0x24EEC` + 32·choice | int, f32 | chosen steering ratio, and its largest steering wheel angle in degrees |
| `0x24F60`, `0x24F6C`, `0x24F78` | f32[3], int[3], f32[3] | steering torque sum, step count, steer rate sum, for each reader of 512 |
| `0x276B0`, `0x276B8` | int, array | number of tyre sets, and the sets, `0xA68` bytes each |
| `0x37AE4` | int | current tyre set |
| `0x37AE8` | int | limited tyre sets, argument 13 of 479: 482 then keeps the tyre wear, and 492 is refused |
| `0x37B60`, `0x37B6C` | vec3, f32 | velocity, speed |
| `0x37B70`, `0x37B7C` | vec3 | angular velocity in world and in kart axes |
| `0x37B94` | vec3 | acceleration in g, kart axes |
| `0x37BA0` | f32 | direction of travel in the world, radians: 0 along +z, positive towards +x (`0x1d5800`). No other function reads it |
| `0x37F90` | int | in the simulation |
| `0x37F94` | f32 | simulated time, s |
| `0x37F98` | int | last telemetry tick: simulated time in steps of 10 ms. 482 sets it to `-1` (observed) |
| `0x37F9C` | int | whether this kart raises game event 4, and so `RunTelemetry`: argument 14 of 479. A write switches it on or off (observed), see [spawning-karts.md](spawning-karts.md#telemetry) |
| `0x37FA0`, `0x37FA4` | int, vec3 | held by engine call 483, and where |

### Wheels

Four records of `0x868` bytes from `0x25510`:

| In the record | Type | Content |
| ------------- | ---- | ------- |
| `0x00` | ptr | tyre data: mass `+0x30`, inertia `+0x34`, radius `+0x38`, width `+0x3C` |
| `0x0C` | f32 | vertical deflection, m, negative when pressed |
| `0x18`, `0x1C` | f32 | pressure when cold, and now, kPa |
| `0x24`, `0x28` | f32 | radius with speed, and under load, m |
| `0x670` | int | material under the wheel |
| `0x678` | f32 | wetness here, 0–1 |
| `0x680` | int | index of the ground it touches |
| `0x698`, `0x6B0` | vec3 | contact point, ground normal |
| `0x6BC`, `0x6C0` | int | touched the ground in the last step, touches it now |
| `0x6D8` | f32 | load, N |
| `0x6EC`, `0x6F0` | f32 | slip ratio, slip angle in degrees |
| `0x6F8` | f32 | camber to the ground, degrees |
| `0x6FC`, `0x700` | f32 | longitudinal, lateral force, N |
| `0x780`, `0x784` | f32 | angular speed rad/s, angle rad |
| `0x7A0` | ptr | tread temperatures and wear, see [What sticks when written](#what-sticks-when-written) |
| `0x7F0`, `0x7F4` | f32 | slip ratio and slip angle where the tyre grips best |
| `0x7F8` | f32 | how much it skids |

## Engine calls

All take the handle first. In the engine dispatcher's variable argument list, floats travel as `double`.

### Place, reset, hold

| Id | RVA | Arguments | Does |
| -- | --- | --------- | ---- |
| 481 | `0x1da1d0` | `x, z, yaw, y` | **Not for the first placement of a new kart:** use 482 there, else the game crashes, see below. Stops the kart, puts it on the ground and into the simulation, in neutral, with distance and controls at 0. It also ends a hold by 483 (observed). Place a kart only where the track has ground: 5 m beyond its edge the game ended right after the call (observed twice; 1 m inside the edge was fine). The engine idles if the kart has a clutch and the `autoidle` aid is on, else it is off. Fuel, temperatures, damage and wear stay. `x`, `z` is **the middle of its front axle**: the matrix lands 0.517 m behind it (observed). `yaw` 0 looks along +z, 90 along +x (observed). `y` is only the height from which the ground is searched: with `1` the kart was on the ground as well (observed) |
| 482 | `0x1db110` | the same | First resets the kart: fuel to the setup's amount, engine to its best temperature, cylinder to 2.5 times that, damage and simulated time to 0, the tread to air temperature (observed); lost parts back on, dirt off the tyres (read). Clears tyre wear only with the `autotyreschange` aid (`0x37B4C`), and not if the kart was created with argument 13 set |
| 483 | `0x1db4e0` | `int mode` | `1` holds the kart where it is, with a force of up to 5,000 N on each axis; `2` leaves its height free (observed), as the setup screen does; `0` lets go. While the kart is held, another mode does nothing: let go first, see [physics.md](physics.md#holding-a-kart). It still rolls a little and settles there: pushed to 5 m/s, it was back within 0.05 m a second later (observed) |
| 484 | `0x1cdef0` | – | Disables the kart's bodies and collision. 512 then fails until 481 |

479 leaves the pointers to the tyres' temperatures and wear (wheel `+0x7A0`) empty. Only 482 and 488 were found to set them (read); 481 does not. After 479 and then 481, which returned `0`, the game crashed in the next physics step, at `0x1d3eb5` in `0x1d2fd0` (observed). A new kart that was never placed is not simulated and does no harm (observed, see [lifetimes.md](lifetimes.md#what-goes-stale)).

### Setup and tyres

| Id | RVA | Arguments | Does |
| -- | --- | --------- | ---- |
| 485 | `0x1dc5d0` | `out setup, file` | Loads a setup file. If that fails, it fills in the kart's default setup and returns `1` (observed) |
| 486 | `0x1dbc00` | `setup, file` | Writes a setup file |
| 487 | `0x1dc2e0` | `setup` | Stores the choices, unchecked; picks the least worn tyre set when the tyre type changes. When they act: see below |
| 488 | `0x1dc3d0` | `setup` | Stores the choices and applies fuel, tyres, pressure, toe, camber and caster at once, while driving too (observed for fuel and pressure). Doesn't look for the least worn set |
| 489 | `0x1db790` | `out setup` | **Reads** the current setup, the first 204 bytes of the struct below. Gears the kart does not have keep what was in the buffer, and so do the notes (observed) and the last `int` (read) |
| 490 | `0x1dd600` | `setup or 0, out` | Reads the [kart description](setup.md#kart-description), 7,520 bytes: names and the range of every setup choice. It is not the setup |
| 491 | `0x1dd650` | `out, int set` | Reads tyres and fuel, see below |
| 492 | `0x1dd990` | `int set` | Sets the temperatures and wear of a tyre set to 0, also of the one in use: its tread is then at 0 °C (observed). Refused if the kart was created with argument 13 set (`0x37AE8`) |
| 493 | `0x1dda60` | `int set, ptr` | Sets a tyre set's wear, 12 `f32`: three zones for each tyre (observed) |

A `set` counts from 1.

Some stored choices act at once, others only when the kart is placed (481, 482) or reset (482): see [setup.md](setup.md#when-a-value-takes-effect).

The setup struct is 708 bytes: 51 `int`, the notes, and an `int` that says whether the garage lets left and right differ. Most values are steps into the ranges that 490 describes. All fields: [setup.md](setup.md#setup-record).

The kart slot holds a copy of the first 204 bytes at `+0x9BF8`, refreshed with the 512 struct (observed after 488).

#### Reading tyres and fuel (491)

Fills 164 bytes. Tread temperatures and wear are those of the given tyre set, or of the current one with `0`; everything else is the kart's current state whatever the set:

| Offset | Type | Content |
| ------ | ---- | ------- |
| `0x00` | f32 | fuel, litres, or battery charge |
| `0x04` | 4 int | which tyre of the set is on which wheel |
| `0x14` | 4 × 3 f32 | tread temperatures, °C |
| `0x44` | 4 × 3 f32 | wear |
| `0x74` | 4 f32 | temperature inside the tyre, °C |
| `0x84` | 4 f32 | pressure, kPa |
| `0x94`, `0x98` | f32 | brake bias, radiator covering |
| `0x9C` | int | current tyre set, from 0 |
| `0xA0` | f32 | steering wheel angle from lock to lock, degrees |

### Controls

The game sends these from `0x91b20`, most of them every frame, so a script that wants to hold one must replace the argument of the game's call. A call of its own lasts at most until the game's next one (observed for 505, 507 and 511). Ids 494–500 and 508: [engine-calls.md](engine-calls.md#karts-479556).

| Id | RVA | Arguments | Does |
| -- | --- | --------- | ---- |
| 501 | `0x1ddfd0` | `int` | Shift lever held: 1 up, −1 down, 0. Used instead of 499 and 500 with the setting `gearbox_preload` |
| 502 | `0x1dde40` | `float` | Brake bias, 0–1. Sent only when the player changes it, so a value from a script stays (observed); with the setting `brakebias_direct` it is sent every frame |
| 503 | `0x1ddea0` | `float` | Radiator covering, limited to the kart's range. Also sent only on change, or every frame with `radiatorcover_direct` |
| 504 | `0x1ddf20` | `float` | Moves a movable wing; returns `1` if there is none |
| 505 | `0x1de000` | `int on, float direction` | The driver pushes the kart: forward with a direction above 0.1, back below −0.1. Starts below 0.5 m/s with the throttle below 0.1. Pushes with 1,500 N while slower than 0.9 m/s, and lifts with three quarters of the kart's weight without driver. A direction in between brakes the kart to a stand (read) |
| 506 | `0x1de050` | `int` | Push start: 500 N forward with a stalled engine, from below 0.5 m/s up to 6 m/s (read) |
| 507 | `0x1de080` | `int` | 1 starter, −1 kill switch |
| 509 | `0x1de0e0` | `int` | Covers the airbox with the hand, only on karts with `airchoking` |
| 510 | `0x1de110` | `int` | Covers the radiator with the hand |
| 511 | `0x1e0c10` | `int what, int action, float amount` | `what` 0: hand [gesture](input.md#gestures): 3 raise the arm, 4 complain, 5 win, 6 angry, 7 thumbs up, 8 wipe the visor. `what` 2: look left (1), right (2), ahead (0) |

### Driving aids

`0x91b20` sends them every frame from the game's `aids` settings (names read in `0x11b3c0`):

| Id | RVA | Setting | Vehicle | Global |
| -- | --- | ------- | ------- | ------ |
| 516 | `0x1de260` | `autoshift` | `0x37B2C` | `0x66DE80` |
| 517 | `0x1de290` | `brakehelp` | `0x37B30`; releases a locking wheel above 8 m/s | `0x66DE84` |
| 518 | `0x1de2c0` | `tractionhelp` | `0x37B44`; above 8 m/s | `0x66DE88` |
| 519 | `0x1de2f0` | – | `0x37B48`; no caller. The field is only set at the start and by this call, and never read: no use for a script | – |
| 520 | `0x1de320` | `autoclutch` | `0x37AFC` | `0x66DE94` |
| 521 | `0x1de350` | `shifthelp`, or always 1 with `autoshift` | `0x37B08` | `0x66DE90` |
| 522 | `0x1de380` | `autoidle` | `0x37AEC` | `0x66DE98` |
| 523 | `0x1de3b0` | `autotyreschange` | `0x37B4C`; 482 clears the tyre wear | `0x66DE9C` |

516, 517, 518 and 521 are not sent while `0x67BA38` is non-zero (inferred: the server forbids aids). In some session states, among them the start, the game forces `autoclutch` and `autoidle` to 1. `autobrake` (`0x66DEA0`) is no engine call: the game itself brakes a kart that stands on a slope.

### Running averages (513)

`(handle, int slot, int kind, int samples)` (`0x1e0db0`) makes the vehicle average a vector over the last `samples` steps of 2 ms and put it into the 512 struct at `0x13A8` + 12·slot. Kinds: 0 the forward direction, 2 the velocity, 3 the acceleration in g. There are five slots; it returns `1` if the slot is taken (observed).

The game sets three when it creates a kart: slot 0 the direction over 80 steps, slot 1 the acceleration over 50, slot 2 the acceleration over 5. **Slots 3 and 4 are free** for scripts, such as `(handle, 3, 2, 500)` for the velocity over one second (observed). They are gone when the kart is created anew (inferred).

### Recorder (553–555)

`0x1dfc20`, `0x1dfc80` and `0x1dfd50` start, read and query a recorder that keeps 50,000 samples of 4,148 bytes (207 MB). The game never calls them.

## Vehicle pools

| Pool | Engine calls | Handle lookup | Holds | Used for |
| ---- | ------------ | ------------- | ----- | -------- |
| 1 | 479–523 | `0x1e90b0`, table `0x95A090` | the full, simulated kart: this file | the kart driven on this machine |
| 2 | 524–528 | table `0x96C4C0` | the same layout, filled only with names, choices, geometry and the torque curve (observed); no bodies | drawing karts that are not simulated here: remote karts, **replays**, the kart viewer |
| 3 | 529–534 | `0x1e91d0`, table `0x95A098` | one body that follows the network data. Its object holds the layout of this file from `+0x2D0` on | **remote karts** in a client, and every client's kart on the server |

- Pool 2: 525 gives the default setup, 527 the description (as 490). 526 (`0x1e09a0`) works out the matrices of wheels and parts in a 512 struct, from [a pose](kart-models.md#the-pose-of-526) and a setup.
- Pool 3: 530 (`0x21c930`) sets the state to reach, 531 (`0x21d040`) reads it, 533 and 534 set and read the setup. Each step (`0x21b900`) predicts where the kart should be and pulls the body there with a spring and a damper. If it is more than 1.5 m off on one axis or 90° around one, it jumps there.
- A replay (`0xef5a0`) creates only pool 2 objects. So there is no physics to change in a replay: the poses come from the recording.

### Remote karts

Fields of the kart slot that tell them apart:

| Slot offset | Type | Content |
| ----------- | ---- | ------- |
| `0x858C` | int | remote kart; `0` for a local one |
| `0x8590` | int | connected |
| `0x8594` | int | network id |
| `0x8598` | int | pool 3 handle, for engine calls 529–534 |
| `0x9EBC` | int | pool 2 handle, for engine calls 524–528 |

For a remote kart, `0x27910` fills the slot's 512 struct from the network state. It sets the matrix, velocity, speed, angular velocity, `0x8C`–`0xAC` (inputs, engine speed, stalled, limiter), gear and shift, wheel contact and slip, wing, tucking and hands, and the parts. Its own ground probe gives each wheel its surface and wetness (observed with engine call 337 `(1, 0.5)`), 526 the wheels' matrices, and the radius at `0x94` is that without load. The front wheels have their angular speeds, and both rear wheels get that of the rear axle (observed with a [simulated driver](two-clients.md#simulating-other-drivers): 75, 75, 72 and 72 rad/s, like the kart it was copied from). **Fuel, temperatures, engine damage and wear stay 0**, because the game does not send them. Damaged and lost parts are sent. What was observed: [two-drivers.md](two-drivers.md#fields-of-a-remote-kart).

## Runtime check (2026-12-22, `release14`)

Method: the probe on the test track `krptest`, time trial, alone, karts `c_kf1` and `b_kz1`. The probe ran each read, write and engine call on the game's main thread, and sampled fields every 10–200 ms.

Observed, besides what the tables mark:

- The struct from 512 with index 3 and index 1, read in the same frame, differed only at `0x00`. The numbers fit each other: wheel loads of 1,636 N in sum, wheelbase 1.037 m, tracks 1.126 and 1.226 m, centre of gravity at 0.23 m, engine idling at 35.7 revolutions per second.
- Writing `5` into the velocity field and `3` into the matrix's `y` did not move the kart.
- 4 m/s upwards on all four bodies: the kart flew 0.8 s, with its vertical speed falling by 9.8 m/s each second, and bounced twice.
- All four bodies moved by 10 m along x and 0.3 m up: the kart carried on from there at its speed.
- A force of 20,000 N on the central body for one step gave the kart 0.25 m/s, as expected for 40 Ns on 167 kg.
- Steer 0.5 at 7.5 m/s: 1.8 g to the right and 2.3 rad/s, on the flat test track.
- After 484, engine call 512 returned `1` and zeros until 481.
- On `b_kz1`, one engine call 499 in neutral led through the phases to gear 2 within 0.2 s; automatic shifting then went back to neutral.
- Fuel choice 2 applied with 488 set the tank from 5.0 to 3.0 litres, pressure choice 0 the tyres from 60 to 40 kPa.

Not covered: remote karts (see [two-drivers.md](two-drivers.md)), replays, karts on a server, an electric kart, a kart with a wing or a front brake lever; lost parts; rain and other surfaces; holding 505–507, 510 and 511 for longer than a frame.

## Unknowns

- How the clutch hand looks on the driver: no kart with a hand clutch was tried. The other actions are in [kart-models.md](kart-models.md#driver).
