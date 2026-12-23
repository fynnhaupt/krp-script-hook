---
krp-script-hook: minor
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Share state with players and send large messages

- A server script can share values with `set_state` and `set_player_state`. Its counterpart in the players' games reads them with `state` and hears of changes with `StateChanged`. Who joins later gets them by itself.
- Messages may have up to 256 KiB instead of 800 bytes, in both directions. Large ones are sent bit by bit, 16 KiB per second.
- `hook_version` tells a server script which version of krp-script-hook a player has.

Players and servers of different versions can still play together. Where one side is older, larger messages give an error and there is no shared state.

Scripts built with an older version of the SDK have to be built again.
