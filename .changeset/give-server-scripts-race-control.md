---
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Control a race and the server from server scripts

Server scripts give a driver in a race a time penalty with `give_penalty`, or the last place with `drop_to_last`. `ban` removes a player until the server ends, and also if he comes back from another port, which the game's own ban misses. `server` tells the server's name and places, whether it has a password, and whether it is private. `is_away` tells whether a player is away, and `close_server` ends the server.

The new events `DroveOut`, `WentToPit` and `BecameDriver` tell when a driver leaves the pit or is back in it, and when a spectator becomes a driver.

Server scripts built with an older version of the SDK have to be built again. Scripts for players stay as they are.
