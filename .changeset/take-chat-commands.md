---
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Chat commands and mute for server scripts

- `register_command` gives a server script a command such as `/penalty 7 5`, with a help text and checked arguments, and `Script::command` gets it. The other players don't see it, and the player reads what was wrong with it. `/help` lists the commands of all scripts.
- `mute`, `unmute` and `is_muted` keep a player quiet, also when he comes back.
- The event `OperatorLine` tells what the operator types into the server's window or sends through the remote admin.

As long as a script has commands, text that starts with `/` no longer comes as `Event::Chat`. The server now also drops lines of the chat that are too long for it: a changed game could crash a server with a chat log that way.

Server scripts built with an older version of the SDK have to be built again.
