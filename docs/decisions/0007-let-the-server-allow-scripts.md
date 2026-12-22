# Let the server allow scripts

When a player joins a server, the hook runs scripts only if the server hook runs there and doesn't forbid them. Without the server hook they are always off, whatever they do. The server takes what a player's game reports [without checking it](../research/connection-quality.md#does-the-server-check-a-changed-kart), so whoever runs the server should be the one to accept scripts.

## Considered options

- **Lock nothing**, as [0002](0002-lock-nothing-online.md) had it. Rejected: a server had no say.
- **Allow scripts on a server without the server hook**, or only those that don't affect driving. Rejected: that server never agreed to scripts.

## Consequences

- Scripts that only show something, such as a dashboard, are off as well on every server without the server hook.
- The hook keeps scripts off from joining until the server has allowed them. The server can say so before the player has loaded; see [Data of a script](../research/network.md#data-of-a-script).
- Alone, as in a test session, there is no server to ask, and scripts run.
- This is no anti-cheat: a script is a DLL in the game's process, and a changed hook can ignore the server.
