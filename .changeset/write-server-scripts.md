---
krp-script-hook-sdk: minor
---

# Write scripts for a dedicated server

The new module `server` has a `Script`, a `Context` and the macro `server_script!` for scripts that run on a dedicated server, started with `krp-server.exe`.

They read the players with name and GUID, the session, the standings, laps, karts on the track, and the installed tracks. `Script::event` tells of players who join, leave or chat, of sessions, laps, splits and penalties. They write to everybody or to one player, kick, disqualify, start a session, and restart the event on another track or in other weather. What is known to crash the server or a player's game is refused with an error. So the event can't restart while somebody drives, may be watching live, or is a spectator: `Player::may_watch` tells who.

Scripts for players stay as they are.
