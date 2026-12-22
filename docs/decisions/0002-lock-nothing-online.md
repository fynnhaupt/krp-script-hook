# Lock nothing online

Superseded by [0007](0007-let-the-server-allow-scripts.md).

The hook offers scripts everything in every session, also when others drive in it, including what affects driving. A lock could be bypassed anyway, because a script is a DLL in the game's process. Scripts can ask whether the player is alone and decide for themselves.

## Consequences

- A script can cheat: the server takes what a player's game reports [without checking it](../research/connection-quality.md#does-the-server-check-a-changed-kart). The documentation of what affects others says so.
- What the game itself allows only alone, such as the pause, returns an error with others in the session.
