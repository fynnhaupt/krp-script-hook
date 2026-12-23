---
krp-script-hook: minor
krp-script-hook-sdk: minor
---

# Push karts, and let them drive through each other

`hold_force` pushes a kart with a force and `hold_torque` turns it, in every step of the simulation and so at any frame rate alike: for wind, boost strips, magnets or soft areas. The new example `boosts` lays such places on the track.

With `KartValue::KARTS` at `0`, a kart drives through all others (ghost mode). It acts only in the player's own game: in the others' games the kart stays solid unless a script switches it off there too.

Also new:

- More values to hold: `BALLAST`, `FINAL_DRIVE`, `CLUTCH_TORQUE`, `FRONT_STIFFNESS`, `WHEEL_DRAG` and `SLIPSTREAM` for a kart, and `AIR_DENSITY` for the world.
- `hold_control` takes the driver's gestures, such as `RAISE_ARM` and `THUMBS_UP`.
- `SpawnedKart::set_control` for the starter, tucking in and gestures, and `SpawnedKart::set_aid` for its driving aids, for example to shift by script.

Scripts built with an older version of the SDK have to be built again.
