# Block changes to the kart online

Superseded by [0002](0002-lock-nothing-online.md).

In a session that isn't the player's alone, the hook by default refuses scripts anything that affects driving: physics, controls, and the kart's position, speed or fuel. Display, cameras, sound and the like stay allowed. The server takes what a player's game reports [without checking it](../research/connection-quality.md#does-the-server-check-a-changed-kart), so a script could cheat unnoticed, and what it does to the kart counts in the results and is real for everyone else.

## Considered options

- **Only advise script authors.** Rejected: one careless or dishonest script would be enough to spoil a session for others.

## Consequences

- The block has to sit in the hook, not only in the SDK, because a script can call the hook's C interface without the SDK.
- It stops scripts that go through the hook's interface. A script is a DLL in the game's process and can still write to memory itself, so this is no anti-cheat.
- The hook needs a reliable test for "alone"; see [Alone or online](../research/network.md#alone-or-online).
