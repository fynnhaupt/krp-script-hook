---
krp-script-hook: minor
krp-script-hook-sdk: minor
---

# Know what karts touch, what breaks and what a kart is built for

- The new events `Contact` and `ContactEnded` tell when a kart begins and stops touching a wall, an object of the track or another kart, with the place, the direction and how fast they hit. Hits shorter than a frame come too. `contacts` lists what a kart touches right now.
- `PartLost` tells when a part comes off a kart, and `bodywork_parts` gives each part's damage and place.
- `kart_info` and `torque_curve` tell what a kart is built for: its gears, its idle, shift and limiter speeds, its temperatures and tank, and its engine's torque.

Scripts built with an older version of the SDK have to be built again.
