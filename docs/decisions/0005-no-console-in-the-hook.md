# No console in the hook

The hook has no console, no commands and no way for the player to start, stop or reload a script while the game runs. The hook starts the scripts with the game, and by itself stops and starts them only [for a server](0007-let-the-server-allow-scripts.md); what goes wrong is in its log. A console is a feature of its own that players of a finished script don't need, so the hook stays small and leaves the picture and all keys to the scripts.

## Consequences

- After each new build of a script, the game has to be started again. The hook loads the DLL from its place, so Windows keeps it from being replaced while the game runs.
- Scripts talk to the player through hotkeys, the `Panel` of the SDK and what they draw.
