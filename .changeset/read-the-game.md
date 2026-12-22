---
krp-script-hook: minor
krp-script-hook-sdk: minor
---

# Let scripts read the game and hear what happens

A script can ask for the karts and their state, the session, standings, laps, drivers, players and the track. `Script::event` tells about sessions, laps, penalties, and drivers who join and leave, and `Script::telemetry` comes 100 times per second with the player's kart.
