# Research

- Start every research session with the `reverse-engineer-anything` skill (`/reverse-engineer-anything`), and follow it.
- Research the game in the **unpacked executable**, never in `kart.exe`: its code is encrypted on disk, so IDA sees almost none of it.
- Make the unpacked executable with Steamless: plugin "Automatic", with "Don't Realign Sections" on, so its addresses match the running game. Never replace `kart.exe` with it.
- Load it in IDA Pro as "Portable executable for AMD64 (PE)", and wait for "AU: idle" before querying it.
- Run research through REA with IDA as its provider (`open_binary` with `provider_id: "ida"`) on the unpacked executable.
- Until REA's IDA provider is set up (`REA_IDA_MCP_CONFIG`), use the ida-mcp plugin directly on the same database instead.
- After a game update, make a new unpacked executable before researching further: addresses from the old one no longer hold.

## Findings

- Write research findings into `docs/research/`, one file per topic (e.g. `docs/research/plugin-interface.md`). Extend the topic's file with a new finding; start a new file only when no topic fits.
- At the top of each file, name the game version and the SHA-256 of the unpacked executable the findings come from.
- Give addresses as RVAs, offsets from the image base (e.g. `0x30d27c` for the entry point at `0x14030d27c`).
