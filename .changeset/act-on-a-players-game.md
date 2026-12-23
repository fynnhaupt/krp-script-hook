---
krp-script-hook: minor
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Let server scripts act on a player's game without a script there

For one player or for all, a server script can now do these things in the game of everybody who has this version of krp-script-hook, also on a server that forbids scripts of players:

- `show_text` shows a line of text on the screen, for a time or until `hide_text`.
- `play_tone` plays a tone.
- `hold_kart_value` holds a value of the player's own kart, such as power, grip or ghost mode.
- `hide_hud` hides a part of the game's HUD.

All of it ends when the script releases it or stops, when the player leaves and when the connection ends, and the player's own settings are back then. Who joins later gets what is held for all. A value that a player's own script holds stays with that script. `can_act_on` and the new event `HookReady` tell which players can be reached. The player's log says what the server does.

Server scripts built with an older version of the SDK have to be built again.
