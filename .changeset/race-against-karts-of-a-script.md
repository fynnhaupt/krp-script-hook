---
krp-script-hook: minor
krp-script-hook-sdk: minor
---

# Let spawned karts race against the player

While the player is alone, a script can make a real opponent of a spawned kart:

- `SpawnedKart::enter_session` lets it take part in the session with a name and a race number, `leave_session` takes it out again. It is in the standings, and its laps are timed by the rules of the game: with splits, missed checkpoints and the finish of a race.
- `give_penalty` and `drop_to_last` give a penalty in a race, to these karts and to the player.

Nothing of these karts gets into the player's profile. The game doesn't write its automatic export of the results of a session in which one took part.

The new example `rivals` races against three of them. Many karts that touch at the same time no longer crash the game.

Scripts built with an older version of the SDK have to be built again.
