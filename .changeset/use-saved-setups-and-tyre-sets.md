---
krp-script-hook: minor
krp-script-hook-sdk: minor
---

# Use saved setups and tyre sets

- `saved_setups` lists the player's setups for the kart and the track. `load_setup` and `load_default_setup` put one on the kart while it is in the pit.
- `save_setup` saves the present setup under a new name. Only `overwrite_setup` replaces one that is there.
- `tyre_sets` tells which sets the kart has, how worn they are and which one is on. `fit_tyre_set` puts another one on in the pit, and `renew_tyre_set` makes one new.

The limits of the game's garage hold: a fixed setup stays, and limited tyre sets can't be made new. The new example `garage` is a panel for all of this. Scripts built with an older version of the SDK have to be built again.
