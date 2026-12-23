---
krp-script-hook: minor
krp-script-hook-sdk: patch
---

# Respect a server's fixed setup while driving

`set_kart_value` no longer changes the fuel, the tyre pressures and the final drive of the player's kart where a server has fixed the setup, unless the server leaves them free. It fails and names the value. Brake bias and radiator cover can still be changed, as the player's own keys do that too. Karts that a script has spawned and what the server itself holds aren't affected.
