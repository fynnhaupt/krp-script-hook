# Research

- Start every research session with the `research` skill (`/research`), and follow it. It prepares the tools and loads the `reverse-engineer-anything` skill.
- Research the game in the **unpacked executable**, never in `kart.exe`: its code is encrypted on disk, so IDA sees almost none of it.
- Make the unpacked executable with Steamless: plugin "Automatic", with "Don't Realign Sections" on, so its addresses match the running game. Never replace `kart.exe` with it.
- Load it in IDA Pro as "Portable executable for AMD64 (PE)", and wait for "AU: idle" before querying it.
- Run research through REA with IDA as its provider (`open_binary` with `provider_id: "ida"`) on the unpacked executable.
- When REA's IDA provider isn't available, use the ida-mcp plugin directly on the same executable instead.
- After a game update, make a new unpacked executable before researching further: addresses from the old one no longer hold.

## Runtime checks

- Do runtime checks with the probe (`crates\probe\probe.ps1`), without asking the user to drive. Ask them only for what the probe can't do or see, such as hearing a sound.
- Drive on the test track (`probe.ps1 track` installs it) unless the check needs a stock track.
- When a check needs several games at once, give each a `-Name` (e.g. `probe.ps1 start -Name a`), and start them one after the other.
- Stop every game you started (`probe.ps1 stop -Name a`): the last stop removes the probe from the game.
- Close only games the probe started, never the player's own.

## Findings

- Write research findings into `docs/research/`, one file per topic (e.g. `docs/research/plugin-interface.md`). Extend the topic's file with a new finding; start a new file only when no topic fits.
- At the top of each file, name the game version and the SHA-256 of the unpacked executable the findings come from.
- Give addresses as RVAs, offsets from the image base (e.g. `0x30d27c` for the entry point at `0x14030d27c`).
