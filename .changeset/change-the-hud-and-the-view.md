---
krp-script-hook: minor
krp-script-hook-sdk: minor
---

# Change the HUD and the view, and take screenshots

- `hold_hud` shows or hides the game's dash, the names above karts, the flags and the frame rate.
- `hold_view_value` holds the player's view, the field of view, how much the head moves, the look into corners, and whether the driver and the steering wheel show in the cockpit.
- `hold_hidden` hides the driver's body or the helmet of a kart.
- `take_screenshot` saves a picture of the screen.
- `hold_watch_point` asks the server for the karts around a point, such as that of a free camera, while the player's kart is off the track.

The player's own settings come back unchanged and never get into the profile. Scripts built with an older version of the SDK have to be built again.
