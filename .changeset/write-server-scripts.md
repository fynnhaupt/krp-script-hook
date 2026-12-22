---
krp-script-hook-sdk: minor
---

# Write scripts for a dedicated server

The new module `server` has a `Script`, a `Context` and the macro `server_script!` for scripts that run on a dedicated server, started with `krp-server.exe`. So far they get a regular call, their folder and the log. Scripts for players stay as they are.
