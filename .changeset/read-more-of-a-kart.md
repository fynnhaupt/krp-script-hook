---
krp-script-hook: minor
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Read more of a kart's state

`KartState` has the ride height and the flex of the chassis. `Wheel` has the temperatures and the pressure of the tyre, the camber, the relative load, and the dirt on the tyre. Players' games send only the flex and the relative load, so the others are `0` for the karts of other players and on a server.

Scripts and server scripts built with an older version of the SDK have to be built again.
