---
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Read the track and the full state of a kart from server scripts

Server scripts read what a driver does with `kart_state`: steering, pedals, engine speed, gear, and the ground and slip of each wheel. The values come from the player's own game, so a changed game can forge them; what players' games don't send is `0`.

`centre_line`, `ground`, `track_position` and `track_pose` work as for scripts of players. `checkpoints` gives the lines that a lap needs and what missing one costs, `pit_stalls` and `grid` give the places in the pit and at the start.

Server scripts built with an older version of the SDK have to be built again. Scripts for players stay as they are.
