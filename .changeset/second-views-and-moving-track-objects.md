---
krp-script-hook: minor
krp-script-hook-sdk: minor
---

# Show more views, and move the objects of the track

- `create_inset` shows a second picture of the world in a rectangle of the screen, such as a mirror or another driver's view.
- `hold_viewpoint` shows the race from any kart: from behind, from its cockpit, from one of the game's cameras or from an own one on the kart. The camera follows the kart by itself. `viewpoint` tells where such a camera is, and `kart_cameras` names the game's.
- `track_objects` lists the cones, barriers and marshals of the track. `hold_track_object` moves one and `hide_track_object` takes it away, for the eye and for karts alike. Everything goes back when the script ends.
- `set_friction` sets how strongly a solid box holds back karts that slide along it.
- The driver of a ghost can raise an arm, cheer, look aside, lean, tuck in or be absent, with the new field `driver` of `GhostPose`. A ghost that is placed from a `KartState` now tucks in as that driver does.

What scripts draw into the world is now hidden by what stands in front of it in every view. Scripts built with an older version of the SDK have to be built again.
