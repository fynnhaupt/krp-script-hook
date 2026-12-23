---
krp-script-hook: minor
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Let scripts talk to each other

Scripts that run side by side, in a player's game or on a server, can send each other script messages: `send_script_message_to` to one by its name, `send_script_message` to all others. `Script::script_message` gets them with the sender's name with the next frame. `ScriptStarted` and `ScriptStopped` tell of other scripts, and `runs_script` asks for one.

Scripts built with an older version of the SDK have to be built again.
