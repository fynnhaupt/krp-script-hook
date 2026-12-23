---
krp-script-hook: minor
krp-script-hook-sdk: minor
---

# Move parts of objects, fix objects to karts, and light them

- `WorldObject::attach` fixes an object to a kart: to its chassis, a wheel, the steering wheel or the driver's helmet. It moves with the kart without a delay.
- `WorldObject::part` finds a named part of a model, to hide, move or turn it.
- `load_animation` and `set_animation` play the animations of `.anm` files.
- `set_paint`, `set_texture_frame` and `set_glow` change how a model looks.
- `cast_shadow` gives a model a shadow.
- `Context::create_lamp` puts a lamp into the world, which lights karts and models. The ground of the game's own tracks takes no light from it.
- `Image::update` changes the pixels of an image, for example for a map or a video.

The new example `mascot` shows them. Scripts built with an older version of the SDK have to be built again.
