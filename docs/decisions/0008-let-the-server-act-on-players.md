# Let the server act on players

A server script may do a few things in the game of a player who has the hook, without a script there: show texts, play tones, hold values of the player's own kart, and hide parts of the HUD. The user decided this on 2026-12-23, because otherwise every player has to install a counterpart first, and where scripts of players are forbidden nobody can. It is a fixed list of actions, never a general way in, and each has a way back, so nothing is left after the player has gone.

## Considered options

- **Only through a counterpart**, as before. Rejected by the user: most players have none.
- **Send scripts or files from the server to the players.** Rejected: a server would run code on the players' PCs.
- **Ask each player first, or a switch in the hook.** Rejected: a race with changed karts is only fair if they are changed for all, and leaving the server already ends everything.

## Consequences

- Not possible for a server: files or code, reading anything of the PC, sending the player elsewhere, steering the kart, changing the profile. One-time changes of the kart, such as fuel, are out as well, as nothing brings the old value back.
- The hook trusts no server: it checks each value like that of a script, and limits how many texts and tones there are and how much arrives.
- Everything ends with the release, the end or the crash of the server script, when the player leaves, and with the connection. A killed server ends nothing: the game doesn't notice it and stays connected until the player leaves.
- The player's own scripts go first, as with the weather: what one of them holds stays with it, and is the server's after the release. A server that minds can forbid scripts, though a changed hook can ignore that too, see [0007](0007-let-the-server-allow-scripts.md).
- The hook's log tells the player what the server does.
- The game's own sounds are not among it: scripts can't play them either, so a server has tones that the hook makes.
