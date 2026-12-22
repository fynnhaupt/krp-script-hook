# Swapping looks in a running session

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of the Hex-Rays pseudocode and disassembly, the files in the game's `.pkz` archives, and two [runtime checks](#runtime-check) that repainted and swapped the parts of the player's kart on the track.

How a script changes the paint, bodywork, helmet, suit, dash or the whole look of a loaded kart without a new session. The file formats are in [model-files.md](model-files.md), the functions that build a kart's models in [kart-models.md](kart-models.md), the content folders in [content-files.md](content-files.md), the kart slots in [game-state.md](game-state.md#kart-slots).

Statements without a mark were read from the code. "Observed" was seen in the running game, "inferred" is a conclusion.

## What a script can do

All of this worked while the kart stood on the track (observed):

| Goal | Way | Cost |
| ---- | --- | ---- |
| Other paint, suit or helmet paint, shipped or own, from any path | [Engine call 158](#repainting-with-158) on each part | under 1 ms to about 50 ms per part |
| A picture (`.tga`, `.bmp`, `.jpg`, `.dds`) or generated pixels on a part | Write a `.pnt` and use 158, or [upload with OpenGL](#uploading-pixels-directly) | |
| Other bodywork, number plate, intake or dash | [`0x65E60`](#one-part-0x65e60) | 0.1–0.3 s |
| Other helmet, or the look of another kart | [`0x737F0`, then `0x64380`](#the-whole-look-0x737f0-and-0x64380) | 0.8–1.9 s, the game stands still |

- **Only the look changes.** The physics vehicle, and with it power, weight and gears, stays the one that was loaded. So do the slot's id strings, and what other players see (observed for a [repainted kart](two-drivers.md#what-the-other-player-sees)).
- The swapped look survives a drive, the trip to the pit and going out again (observed). The pit shows it too, on the stand.
- Nothing restores the look by itself. Call the same function with the values from the slot.
- The local kart has **two sets of models**, one for the outside and one for the cockpit view. Repaint both.
- Call from the game's main thread, outside of drawing. The check called from engine call 868, which comes once per frame before the screen's own function.

## The parts of a kart

The graphics object of a kart starts at slot offset `0x198` and is `0x80F8` bytes long. It begins with the outside models; the cockpit models follow at `+0x2F10` in the same layout. Handles are `int`s for the engine calls on models; `0` is none.

| Part | Offset in the object | Slot offset, outside | Slot offset, cockpit |
| ---- | -------------------- | -------------------- | -------------------- |
| Chassis | `0x0` | `0x198` | `0x30A8` |
| Tyres, 4 | `0x10` | `0x1A8` | `0x30B8` |
| Carriers of the tyres' ambient shadows, 4 | `0x20` | `0x1B8` | `0x30C8` |
| Rims, 4 | `0x30` | `0x1C8` | `0x30D8` |
| Engine | `0xE4` | `0x27C` | `0x318C` |
| Intake | `0x198` | `0x330` | `0x3240` |
| Fuel tank | `0x368` | `0x500` | `0x3410` |
| Seat | `0x36C` | `0x504` | `0x3414` |
| Front bumper with nassau panel | `0x370` | `0x508` | `0x3418` |
| Sidepods | `0x374` | `0x50C` | `0x341C` |
| Rear bumper | `0x378` | `0x510` | `0x3420` |
| Driver with suit | `0x870` | `0xA08` | `0x3918` |
| Helmet | `0x874` | `0xA0C` | `0x391C`; `0` on the local kart, the view has no helmet (observed) |
| Dash | `0x928` | `0xAC0` | `0x39D0` |

More fields of the object:

| Offset | Content |
| ------ | ------- |
| `0x858`–`0x868` | flags for tank, seat, engine, intake, dash; `0` on the local kart (observed), see [What not to use](#what-not-to-use) |
| `0x86C` | driver loaded |
| `0x890`, `0x894`, `0x898` | texture numbers of visor, suit and name |
| `0x1B8`, `0x1C8` | texture numbers of tyre side and tread, 4 each |
| `0x2F08` | cockpit models loaded |
| `0x2F0C` | cockpit models shown now |
| `0x5E18`, `0x5E1C` | shadow group, ambient shadow group |
| `0x5E20`, `0x5E30` | smoke and rolling sounds loaded, engine sounds loaded |
| `0x80F4` | hidden |

**In a test session the kart of the best-lap [trainer](replays.md#trainers) is loaded too**, with the player's look and its graphics object at `0x8E9350` (observed: front bumper handle at `0x8E96C0`). `0x35670` builds it if `[testing] trainer` in `profile.ini` is on, which is the default, and hides it at once; it is drawn only when it replays a lap. It matters for [restoring textures](#shared-textures).

- If a best lap for this track and kart was saved earlier, `0x35670` also builds a second trainer's kart at `0x951350`, with the look stored in that file. Trainers added in the pit are further karts. See [kart-models.md](kart-models.md#how-the-game-does-it) for their addresses.
- These karts have only the outside set. `0x36B60` frees them all.
- The kart in the menus is none of these: its graphics object is at `0x56A000` (`0x116C60`).

Remote karts and karts of a replay have only the outside set.

## Repainting with 158

`158(model, paints)` (`0x291300`) goes through the textures of a loaded model and replaces each one whose name is in the paint.

```
158(handle, "bodyworks/paints/na/official2009.pnt")
158(handle, "C:/any folder/own.pnt")
```

- `paints` is one path or up to 10, separated by `|` (observed with two). A path may be absolute, or start in the game folder, where archives count too (both observed). It is a file path, not the id of a paint.
- The paint's textures may have another size than the original (observed: 64² to 512² on 1024² and 2048²).
- Textures that the paint lacks **keep what they show**. The number plate stays, because no paint contains `w_plate` (observed).
- For the same reason `""` restores nothing (observed).
- The return value only tells whether the model exists. A missing file also gives 0, and changes nothing (observed).
- **To restore**, send the original paint again (observed). A texture that came from the model file itself, like a plain helmet, has no paint to go back to: load the part again, or keep an own `.pnt` with the original pixels.
- Only this one model changes. After 158 on the outside front bumper, the cockpit view still showed the old one (observed).

Where the game's paints are, from the ids in the slot. Mods have the same folders below their own root:

| Paint | Slot offset of the id | File |
| ----- | --------------------- | ---- |
| Bodywork paint, id begins with `*` | `0x70` | `bodyworks/paints/<the kit's paint folder>/<id without *>.pnt` |
| Paint of one kart | `0x70` | `karts/<kart>/paints/<id>.pnt` |
| Suit | `0x114` | `driver/paints/<id>.pnt` |
| Helmet | `0xF4` | `driver/helmets/<helmet>/paints/<id>.pnt` |
| Dash | `0x174` | `dashes/<dash>/paints/<id>.pnt` |
| Intake | `0xB4` | `intakes/<intake>/paints/<id>.pnt` |

With an empty suit id, the suit comes from the bodywork paint, which has a texture `driver`. The game gives the bodywork paint to every part of the kart, so send it to all of them.

### Names of textures

`99(out number, model, name)` tells whether a model has a texture: `0` and the number from 1, or `1` (observed). All names of a model are in memory, see [Textures in memory](#textures-in-memory). The default kart (`c_kf1`, bodywork `na`) has these among others:

| Part | Texture |
| ---- | ------- |
| Front bumper | `FRONT_NA2_BODY` |
| Sidepods | `SIDEPOD_NA2_BODY` |
| Fuel tank | `TANK_KG1` |
| Driver | `driver`; the name on the suit is `w_name` |
| Helmet | `helmet`, `visor` |
| Bumpers and sidepods | `w_plate`, the number plate |

### Writing an own paint

The format is in [model-files.md](model-files.md#pnt-paints). Three things matter here:

- **Rows go from bottom to top**: the first row in the file is the bottom row of the picture (observed with an asymmetric picture against a `.tga`).
- **Give each picture its own key.** The engine keeps textures by name, size and the 16-byte key (`0x2825E0`), and does not look at new pixels if it has that key already. A paint with new pixels under the key of the shipped one changed nothing; the same pixels with an MD5 of their own as key appeared (observed). So to update a file again and again, hash the pixels.
- With texture compression on (`0x9770A0` = `4`, the default), the engine writes a compressed copy of a loaded paint into `Documents\PiBoSo\Kart Racing Pro\cache\textures`, one file for each path (observed, also for own paints).

A script that uses many paths leaves many such files. To find its own, read the index, the file `main` in that folder: 12 bytes of header, the last `int` of it the count, then 269 bytes per entry: path `char[260]`, name of the cache file `char[9]` (read from the file).

### Pictures and textures that change all the time

Calls 100–111 draw text and pictures, but only into textures whose name begins with `W_`, such as `w_plate` and `w_name`; see [model-files.md](model-files.md). On other textures 100, 105 and 110 return 1, and 111 crashes. For those use a paint or the next way.

## Uploading pixels directly

For pixels that a script makes itself, without a file. The texture's OpenGL name is in memory, so OpenGL can fill it (observed):

1. Find the texture struct, see below. The name is at `+212`, valid if `+200` is `1`.
2. Remember the bound texture: `glGetIntegerv(0x8069)`.
3. `glBindTexture`, then `glTexImage2D` with your size, `GL_RGBA8`, `GL_RGBA`, `GL_UNSIGNED_BYTE`, bottom row first.
4. Upload all smaller levels too, or set `GL_TEXTURE_MAX_LEVEL` (`0x813D`) to `0`, as in the check.
5. Bind the old texture again: the engine remembers what it bound.

The engine's own reader opens pictures from any path, loose or packed. The checks showed a 24-bit `.tga` on the kart; a `.bmp` and a `.jpg` gave the same pixels in memory:

| Function | Arguments | Purpose |
| -------- | --------- | ------- |
| `0x2CB0F0` | `(image, path, 1)` | reads `.tga`, `.bmp`, `.jpg` or `.dds`, returns 0. `image` is 24 bytes: width `+0`, height `+4`, kind `+20` |
| `0x2CB430` | `(image, target, 0, 1, 2)` | returns 0; converts to RGBA with the bottom row first; `target` holds width · height · 4 bytes |
| `0x2CBA20` | `(image)` | frees the image |
| `0x1BF9D0`, `0x1BFA20` | `(size)`, `(pointer)` | the game's allocate and free |

### Textures in memory

`0x1C0910([0x975990], handle)` returns the model, or null; the first argument is the pointer stored at `0x975990`. The first `int` of that table is the number of loaded models (observed: 71 on the test track, 23 of them the outside set and 22 the cockpit set of the local kart).

| Model offset | Type | Content |
| ------------ | ---- | ------- |
| `536` | `int` | number of textures |
| `544` | pointer | records of 72 bytes; each starts with a pointer to the texture struct |

| Texture offset | Type | Content |
| -------------- | ---- | ------- |
| `0` | `char[100]` | name |
| `100` | `int` | flags; `0x40` for `W_` textures |
| `104`, `108` | `int` | width, height |
| `128` | `int` | `0` plain, `1`–`3` compressed (DXT) |
| `132` | 16 bytes | key |
| `200` | `int` | uploaded |
| `204`, `208` | `int` | uploaded size, can be smaller through the graphics settings |
| `212` | `int` | OpenGL name |
| `216` | `int` | how many models use it |

Don't keep the pointer: a repaint frees the struct when nobody else uses it.

### Shared textures

Models with the same paint share one texture struct, except for `W_` textures. In the test session the front bumper's was used by 3 models: the outside, the cockpit and the [trainer's kart](#the-parts-of-a-kart) (observed).

- An upload therefore shows on all of them at once, also on other karts with the same paint (inferred for these).
- **Give the part an own paint with an own key first, and upload into that one.** Then a single 158 with the original paint brings the old look back (observed).
- After an upload into a shared texture, 158 with the original paint **doesn't undo it** while another model still holds the texture: the engine finds the key and takes the changed one. Repainting outside and cockpit away and back did not help either, because the trainer's kart held it. After doing the same with all three, the original was back (observed). A trainer's kart loaded from a file can hold the texture as well, if it has the same paint (inferred).

## One part: `0x65E60`

The showroom uses it when the player picks another part. It frees the old models itself. Swapping back and forth 12 times left the number of loaded models at 71 (observed).

| No. | Argument | Content |
| --- | -------- | ------- |
| 1 | pointer | graphics object, slot + `0x198` |
| 2 | `int` | kart number |
| 3 | `int` | bodywork number, or `-1` to keep the bodywork |
| 4 | string | bodywork paint, as in the slot (`*Official`) |
| 5 | string or `0` | intake; `0` keeps it |
| 6 | string | intake paint |
| 7 | string | text of the number plate |
| 8 | `int` | plate background, slot offset `0x90` |
| 9 | string or `0` | dash |
| 10 | string | dash paint |
| 11 | `int` | [flags](#the-whole-look-0x737f0-and-0x64380); `1` and `8` do nothing here |

- Observed with flags `0` on `c_kf1`: bodywork `tk` with number 77 and dash `mychron5`, in both views; then only the intake `nox` and the dash `unipro`, with `-1` for the bodywork. The displays worked.
- A bodywork swap covers front bumper, sidepods, rear bumper and fuel tank, and draws the plates again. That is also the way to another number.
- Without flag 4, always pass a dash: the code sets up the display with argument 9 even when it is `0`.
- A paint that begins with `*` belongs to a bodywork, so with `-1` it is not found.
- **Each swap leaves its shadow entries behind.** A kart has two shadow groups of at most 20 entries. As the game loaded the kart, they held 14 and 9; a bodywork swap added 4 and 3, an intake 1 to the first (observed). So they are full after two and four bodywork swaps, and take nothing more.
- An entry names its model by handle, and the new parts got the handles of the old ones (observed). So the old entries go on casting the shadow of the old shape on top of the new one, and with a full group only the old shape is left (inferred; no difference seen in the pictures). Flag `2` adds no entries (read). The full load below starts with new groups (observed). Use it now and then.

The numbers come from the ids. Both functions return 0, or 1 for an unknown id:

| Function | Arguments |
| -------- | --------- |
| `0x15220` | `(int *out, kart id)` |
| `0x2ABF0` | `(int *out, bodywork id)` |

The numbers depend on the installed content, so look them up each time.

## The whole look: `0x737F0` and `0x64380`

`0x737F0(object)` frees everything: models, sounds and shadow groups. `0x64380` loads a kart into the empty object. **It does not free the old one**, so always call both, in this order and in the same frame. The showroom does the same (`0x116C60`).

**On the track, turn the sounds on afterwards**, or the kart stays silent: `0x74430(object, 0.0, brakes)` with two `f32`; `brakes` is the value at `0x66DE54`. Observed in the recorded mix with `c_kf1` and `t_kz1`: after the load, "sounds on" (slot + `0x5FBC`) and the volume were `0` and the mix was silent; after the call the engine was there at its old level, for `t_kz1` from the other side, where its engine sits.

| No. | Argument of `0x64380` | From the slot |
| --- | --------------------- | ------------- |
| 1 | graphics object | slot + `0x198` |
| 2, 3 | kart number, bodywork number | ids at `0x30`, `0x50` |
| 4 | bodywork paint | `0x70` |
| 5, 6 | intake, intake paint | `0x94`, `0xB4` |
| 7, 8 | helmet, helmet paint | `0xD4`, `0xF4`; see below |
| 9 | suit paint | `0x114` |
| 10 | font of the name on the suit | `0x134` |
| 11 | text of the number plate | number at `0xC`, as text |
| 12 | plate background, `int` | `0x90` |
| 13 | driver name | `0x10` |
| 14, 15 | dash, dash paint | `0x154`, `0x174` |
| 16 | flags | `0` for the local kart, `4` for others |

| Flag | Leaves out |
| ---- | ---------- |
| `1` | sounds |
| `2` | shadows |
| `4` | cockpit models |
| `8` | driver |
| `0x10` | the real models: loads stand-ins |
| `0x20` | texture layers |

Both functions return 0. A paint id that is not found counts as none.

**For another kart, check the helmet first.** `0x64380` takes any helmet, but the game asks `0x2D210(kart id, helmet id, char out[112])` before: helmet and kart must have the same `driver_type` (`senior` or `cadet`). It returns 0 if the helmet fits, 1 with the first one that fits in `out`, 2 if there is none. After anything but 0 the game passes an empty helmet paint.

Observed on `c_kf1`, standing on the track:

- Helmet paint `red` and dash `unipro` with everything else the same.
- Another helmet model, `sk6_s` with its paint `yellow`.
- The full look of `t_kz1` with bodywork `tk`: chassis, wheels, engine, suit, steering wheel and bodywork.
- Back to the original. All handles were the same numbers as before, and the count of models was 71 each time.
- The shadow groups held 13 and 8 entries: the stand's own entry (`0x64A50`) is gone, so the stand in the pit has no shadow after it (inferred).

A script that changes the ids in the slot as well will find its look again whenever the game reloads the kart from the slot (read; see below). It would also change what other parts of the game read there, so leave them alone in multiplayer.

## What not to use

- **`0x72DE0`**, the repaint of other karts, takes the arguments of `0x64380` without the flags. It is made for karts built from [preloaded parts](kart-models.md#building-from-preloaded-models). On the local kart in a test session it returned 0 and changed nothing (observed): it looks up the chassis in the kart's list entry, which is empty until `0x6C170` has preloaded the kart. After that preload alone it crashed the game (observed), because the bodywork's bumper and sidepod ids are still empty and it builds a path from the failed lookup (read). With `0x6CEA0(bodywork index, 0)` called as well it returned 0 twice, but each call left 5 models on the track that nobody owns (observed). The flags at `0x858`–`0x868` are `0` on the local kart, so it would also load tank, seat, engine, intake and dash a second time (read).
- **`int` at slot offset `0x8290`**, the waiting reload: with `2`, the game runs `0x64380` with flag 4 from the strings in the slot, the next time the local kart is off the track. It did so in the pit of a test session within 3 seconds and set the field to `0` (observed). But the old models are not freed: the count went from 71 to 94, by the 23 outside models, which stay on the track at their last place, and the cockpit is no longer loaded. Not for the local kart. `1` runs `0x72DE0` and changed nothing (observed). `0x9ECC` is the same for the stand: `2` loads it (`0x64A50`), `1` repaints it (`0x731F0`) (read).
- **`0x7FC00`, `0x820D0`** (a new or changed entry from the network) and **`0x87260`** (the steps of a connection) read their input from network data. The first two reuse a slot that already has the race number, so they don't change its look.

## Loose files against packed ones

From the code only; nothing was put into the game folder. Every loader below opens its files with `0x1BC200`, which [takes a loose file before a packed one](content-files.md#how-a-path-is-opened) (observed there with mods). So **a loose file at the same path below the game folder overrides the packed one for the user interface, sounds and textures** alike:

| Files | Read by |
| ----- | ------- |
| `.tga`, `.bmp`, `.jpg`, `.dds` | `0x2CBF20`, `0x2CC620`, `0x2CCFC0`, `0x2CD530` |
| Paints | `0x282D00`, `0x282B20` |
| Models with the textures inside them, animations | `0x28BCA0`, `0x28A850`, `0x28E8E0`; `0x294EF0`, `0x28F750` |
| Fonts | `0x2A41E0` |
| Dialogs, texts, `.ui` | `0x265960`, `0x266300`, `0x266920` |
| Sounds (`.wav`) | `0x2ECB30` |
| Parameter files, `.ini` | `0x1BB2D0`, `0x2E7D80` |

The engine could lock folders to their archive (call 762), but nothing in the game calls that, and the list of locked folders (count `0x622984`) was empty (observed).

The textures of karts are inside `.edf` and `.pnt` files, so there the whole file has to be replaced.

**These files are not part of the comparison when joining a server.** It covers the checksums of the parts ([content-files.md](content-files.md#matching-between-players)) and three numbers for the track. Neither contains the user interface, sounds, pictures, paints or models. The checksums are read through the same function, so for a `.cfg` or `.geom` a loose copy is what counts, and a changed one is a mismatch.

The track's three numbers come from engine call 358 (`0x1E57D0`): two from the loaded terrain, the third a sum over terrain, the layout's objects (`.lyt`, `0x1E3A60`) and the `.roc` file (`0x1E4300`).

## Runtime check

Runtime check (2026-12-22, `release14`), with the probe on the test track, `c_kf1` standing at (-95.7, 0, -30), in a test session. The camera was put in front of the kart by replacing the matrix of engine call 177. All results are from screenshots, unless they are numbers. A second run by another agent, with own paints and pictures made anew from the descriptions here, repeated the rows without a *.

| Tried | Observed |
| ----- | -------- |
| 99 with five names of parts, and with an unknown one | 0 and number 1 or 2; 1 and number 0 |
| 158 with the own paint, absolute path, on front bumper, sidepods, tank, driver, helmet | All five in the new colours, plates unchanged; 4–8 ms each |
| Then 158 with `""`, and with the path of a missing file | 0, no change |
| 158 with two own paints separated by `\|` | The texture from the second one |
| Then `official2009.pnt` *, then `official.pnt` on them | The second shipped paint; then the original look |
| 158 with new pixels and the shipped key, then with a new key | No change; then the new pixels |
| 158 on the outside front bumper, cockpit view | Cockpit unchanged. 158 on the cockpit's front bumper and driver changed it |
| 158 with `driver/helmets/sk6/paints/bluered.pnt` on the helmet * | The shipped helmet paint |
| `.tga` read with the engine and uploaded into `FRONT_NA2_BODY` | On the front bumper, colours right, no OpenGL error |
| 158 with the original paint after that | Still the uploaded picture, until all three users of the texture were repainted away and back |
| Own paint first, upload into its texture, 158 with the original paint | The uploaded picture; then the original look |
| `0x2CB0F0` and `0x2CB430` with a `.bmp` and a `.jpg` | 0; the expected colours at two places in the pixels |
| `0x737F0` and `0x64380` three times: helmet paint (second run: helmet `sk6_s`) and dash; `t_kz1` with `tk`; the original | As asked, `t_kz1` in both views; 0.8 to 1.9 s; 71 models each time |
| `0x65E60` with bodywork, number and dash; with a dash only (second run: with intake and dash) | As asked; 71 models |
| Then 3.5 s of full throttle *, pit, track again | The kart drove at 40 km/h; the swapped look in the pit and on the track |
| `0x65E60` 12 times, `tk` and `na` in turn * | Looks as before, 71 models |
| Entries of the shadow groups after a full load and after each of four bodywork swaps * | 13, 17, 20, 20, 20 and 8, 11, 14, 17, 20 |
| The same from the kart as the game loaded it: bodywork, intake, bodywork | 14, 18, 19, 20 and 9, 12, 12, 15 |
| `0x8290` = 1, then 2, in the pit | Back to 0 both times; 71 models after 1, 94 after 2, with a new outside set and no cockpit. The old kart, without driver, stayed in the air above the start for the rest of the run |
| `0x72DE0` | Returned 0, nothing changed; two crashes after a preload (first run only), see above |

**On a remote kart** ([simulated](two-clients.md#simulating-other-drivers), later check): `0x737F0`, then `0x64380` with flag `4` gave it another helmet, and in a second try the whole look of `t_kz1`. Screenshots showed both. The slot's id strings stayed. The game stood still for about 1 s, and the kart was gone from the picture until new data came. Another suit paint made no visible difference.

**With a real driver** a number plate swapped with `0x65E60` lasted when he changed his setup and went to the pit. It also lasted when he left and joined again, if he had done a lap and so got his old slot back; else he got a new slot with his own look (observed, see [two-drivers.md](two-drivers.md#changing-how-another-players-kart-looks)). Not tried: a driver who joins again with another kart or paint.

**A kart in an open replay file** took a full load with flags `4` and paints through 158, with the replay going on; the file's kart had only the outside set (observed in a picture). So did the player's kart in the instant replay.

**When the game loads a kart anew**, it makes engine call 82 (from files) or 156 (from a preloaded model) with the kart's chassis field, slot offset `0x198`, as the place for the handle. A hook on the engine dispatcher sees by that when a swapped look is gone (observed for 82 with `0x8290` set to `2`).

Not covered: multiplayer, a paint from a mod folder, `.dds` pictures, a kart with another `driver_type`, loose files in the game folder and joining a server.

## Unknowns

- How the tyres and brakes of another kart sound after a swap. The engine was measured while idling.
- What the shadow looks like once the groups are full. The pictures showed no difference.
- Whether the cockpit camera and the wheels sit right on a kart whose size differs much from the loaded one: they come from the physics vehicle, not from the look. `t_kz1` on `c_kf1` looked right.
- A loose file in the game folder overriding a packed one, and a server accepting it, at runtime.
