---
krp-script-hook-server: minor
---

# Run scripts on a dedicated server

`krp-server.exe` starts the game's own dedicated server with a hook inside, which loads the server scripts from the server's folder and calls them until the server ends. Scripts can follow the players and the race, answer in the chat, and steer the server. A script that crashes is switched off, and the server goes on. Each server has a folder of its own with its `server.ini`, its scripts and its log, so several run next to each other. `--private` keeps a server out of the public list.
