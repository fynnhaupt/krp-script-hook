# Research

- Research the game in the **unpacked executable**, never in `kart.exe`: its code is encrypted on disk, so IDA sees almost none of it.
- Make the unpacked executable with Steamless: plugin "Automatic", with "Don't Realign Sections" on, so its addresses match the running game. Never replace `kart.exe` with it.
- Load it in IDA Pro as "Portable executable for AMD64 (PE)", and wait for "AU: idle" before querying it.
- Run research through REA with IDA as its provider (`open_binary` with `provider_id: "ida"`) on the unpacked executable.
- Until REA's IDA provider is set up (`REA_IDA_MCP_CONFIG`), use the ida-mcp plugin directly on the same database instead.
- After a game update, make a new unpacked executable before researching further: addresses from the old one no longer hold.
