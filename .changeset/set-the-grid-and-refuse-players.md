---
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Set the starting grid and refuse players from server scripts

`Context::set_grid` puts drivers on the first places of the race that has begun, for example the first four of the qualifying in reverse order. It works before the start, as long as nobody is on the track.

`Script::refuses` is asked before a player joins, with the name, GUID and address. It can refuse, and the player reads one of the game's own reasons, such as "not on the whitelist". The example `server_marshal` now keeps the banned out that way.

Server scripts built with an older version of the SDK have to be built again.
