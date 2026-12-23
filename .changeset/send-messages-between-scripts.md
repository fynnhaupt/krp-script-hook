---
krp-script-hook: minor
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Send messages between server scripts and scripts of players

A server script and the script of the same name in a player's game can send each other messages: a name and up to 800 bytes. `send_message` on either side and `send_message_to` for one player send them, and `Script::message` gets them. The server script hears with `CounterpartStarted` and `CounterpartStopped` which players run its counterpart. Messages arrive once each and in order while the player stays connected. One that is too long, too many at once, or one for somebody who doesn't run the script gives an error.

Scripts built with an older version of the SDK have to be built again.
