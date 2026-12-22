---
krp-script-hook: minor
krp-script-hook-sdk: patch
krp-script-hook-server: minor
---

# Let the server decide about scripts of players

On a server, scripts of players run only if the server allows them. A server started with `krp-server.exe` does, unless it was started with the new option `--no-player-scripts`. On every other server they are off, also in a session that a player hosts from inside the game.

From the moment a player joins, scripts are off until the server has allowed them: `unload` runs, and what they held goes back. They start anew with `load` when they may run again, at the latest after the player has left. If they stay off, the hook says why on the screen and in the log. Alone and in the menus scripts run as before.
