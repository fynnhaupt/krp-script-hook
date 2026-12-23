---
krp-script-hook: minor
krp-script-hook-sdk: minor
---

# Use wheels and pads, and shake the wheel

- `controllers` lists the wheels, pads, joysticks and pedals that the game reads, `controller_value` reads one of their inputs, and `controller_button` tells whether it is down.
- `register_controller_hotkey` calls the script when a button, a hat or another input is pressed. `pressed_inputs` lets the player pick one, and an input can be saved as text.
- `control_inputs` tells what the player has bound a driving control to, and `input_name` how the game calls an input.
- `add_force_feedback` adds to the force on the player's wheel, for one frame at a time and within limits. `force_feedback` tells what the wheel gets.

The new example `rough_ground` lets the wheel shake on kerbs, grass and sand.

Scripts built with an older version of the SDK have to be built again.
