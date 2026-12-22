# Use the game's own server, through a launcher

Scripts for a server run inside the game's own dedicated server, `kart.exe -dedicated`, into which a launcher loads the server hook before the server runs. The game loads no plugins on a dedicated server, so nothing else gets the hook in, and nothing in the game's folder is changed this way.

## Considered options

- **A server of our own that speaks the game's protocol.** Rejected: it would have to rebuild physics checks, timing, results and the listing, and would break with every version of the game.
- **A program outside that uses the live feed and the remote admin.** Rejected: it needs no hook, but it sees and does only what the game has put in there.
- **A DLL in the game's folder that the game imports by name.** Rejected: it changes the installation, and would be loaded into the player's game too.

## Consequences

- The launcher starts a thread in another process, which virus scanners may take for an attack.
- The server's code is still encrypted when the hook is loaded, so the hook starts in steps; see [A hook through a launcher](../research/dedicated-server.md#a-hook-through-a-launcher).
- With an unknown version the hook can do nothing. A server then runs without scripts, but not if it should be private: it would be public.
