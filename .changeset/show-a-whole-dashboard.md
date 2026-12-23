---
krp-script-hook: minor
krp-script-hook-sdk: minor
---

# Show a whole dashboard

- `flags`, `start_lights` and `pit_light` tell what the race control shows, `lap_time` how long the current lap has lasted, and `has_finished` whether a driver is done.
- `rules` gives what the event asks of the players: the view from the seat, no aids, no tucking in, limited tyre sets, a fixed setup, and the karts that may take part.
- `settings` gives what the player has chosen in the options: units, language, race number, driving aids and volumes.
- `installed_karts`, `installed_tracks`, `installed_bodyworks`, `installed_helmets` and `installed_paints` list the game's own content and mods.
- `racing_line`, `pit_stalls` and `checkpoints` give more places on the track.
- `drive_out` and `go_to_pit` take the player's kart to the track and back in a test session.

The example `dashboard` shows the lap time, the flags and the start lights, in the player's units.

Scripts built with an older version of the SDK have to be built again.
