---
krp-script-hook-server: patch
---

# Refuse data that would crash the server

A changed game of a player could crash a dedicated server with data that is too large for it. The server hook now drops such data and names the player's number in the log.
