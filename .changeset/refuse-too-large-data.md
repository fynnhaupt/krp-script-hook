---
krp-script-hook-server: patch
---

# Refuse too large data from players

A changed game of a player could crash a dedicated server with data that is too large for it. The server hook now drops such data and names the player's number in the log.
