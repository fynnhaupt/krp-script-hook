---
krp-script-hook: minor
krp-script-hook-sdk: patch
---

# Respect a server's fixed setup

`change_setup` no longer changes what a server has fixed in the setup of the player's kart. It fails and names the item. What the server leaves free (fuel, tyres, final ratio) can still be changed, and so can the tyre set within its type. Karts that a script has spawned aren't affected.
