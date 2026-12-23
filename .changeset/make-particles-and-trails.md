---
krp-script-hook: minor
krp-script-hook-sdk: minor
---

# Make particles and trails, and change the game's own smoke

- `Context::create_particles` makes a source of particles from a script's own settings, with ready ones for smoke, dust, sparks and confetti. It stands at a place, or is fixed to a kart or an object, and also makes many at once with `burst`.
- `Context::create_trail` lays a coloured band that fades, point by point or behind a kart.
- `Context::hold_effect` changes how the game's own tyre smoke, dust, sand, spray, sparks and exhaust smoke look: how many, how large, how long and which colour.

All of it goes when the script stops or the event closes. The new example `party` shows it. Scripts built with an older version of the SDK have to be built again.
