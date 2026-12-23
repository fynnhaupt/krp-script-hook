---
krp-script-hook: minor
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Change the weather and the ground for everybody during a session

- A server script holds the weather of the event with `hold_weather`, without starting it again: sky, temperatures, wind and a wet track, also for the next sessions. `release_weather` brings the server's own weather back, and so does the end of the script.
- `track_wetness` and `set_track_wetness` read and change how wet the track is.
- `reset_track_surface` takes rubber, marbles and ruts off the track.

Players with this version of krp-script-hook have the new sky, wind and air within about two seconds, also on a server that forbids scripts of players. Everybody else has the wet track at once, and the rest from the next session on. A weather that a player's own script holds goes first in his game, and there the track now also stays as wet as the script says.

Server scripts built with an older version of the SDK have to be built again. Scripts for players stay as they are.
