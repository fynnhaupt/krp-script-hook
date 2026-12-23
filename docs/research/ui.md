# User interface

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of the exported pseudocode and disassembly, the game's own `ui`, `dashes` and `misc` files, and [runtime checks](#runtime-check). "Observed" means seen in the running game, "inferred" means deduced; the rest was read in the code or the files, but not tried.

Menus, dialogs, the on-track HUD and the text drawn over them. What happens when a script uses an own panel while driving, with mouse, keys and text fields, is in [script-camera-and-panels.md](script-camera-and-panels.md#an-own-panel-on-the-track). Terms as in [engine-calls.md](engine-calls.md) and [game-events.md](game-events.md). Engine calls go through the engine dispatcher (pointer at `0x60BDB8`) with the arguments in the order given here; numbers with a fraction are `double`, results come back through pointers.

## What a script can do

| Goal | How | Status |
| ---- | --- | ------ |
| Change a text, colour or state in a game menu | Find the widget with 266, then 274, 277, 267–271 | Observed |
| Show a message box | Load `idd_error`, set `id_message`, open it with 262, or use the game's own [error page](#message-boxes) | Observed |
| Show an own panel, in the menus or on track | Load an own `.mnu` file, see [An own panel](#an-own-panel) | Observed |
| Get the events of an own panel | Give an own callback to `0x268a80`; its name argument can be NULL | Observed |
| Press a button in a game menu | Call the panel's callback with event 9 and the button's name | Observed |
| Look up a translated text | 257 | Observed |
| Draw text, pictures and shapes | 186–190, 233–245, during event 5 or 19 of a panel, or the plugin's `Draw` (read) | Observed |
| Replace a menu, picture, font or text of the game | Put a loose file at the same path, see [Files](#files) | Read; the order observed with files elsewhere |

Traps:

- **Texts of buttons, spins and text widgets hold 99 characters.** The game copies them into a 100-byte field without checking the length, so a longer one overwrites what follows.
- **Set colours in lists only where `selectable` is `0`.** With `selectable 1` the list ignores the colours of single cells, and with `0` it sends no row clicks (both observed), so a list has one or the other.
- **Check the name for NULL in an own callback.** For events 1 to 8 the engine passes a null pointer (observed for 1 to 5). Only the game's wrapper turns it into an empty text.
- **Do not open a panel with the hide flag over the game's own panels.** See [Lifecycle](#lifecycle-of-a-panel).
- **Do not use a handle that is not loaded.** Filling a panel whose menu was missing ended the game, and so did a second 261 on an unloaded panel (observed).
- **The UI belongs to the main thread.** Nothing in it is locked.

## How it fits together

- A **menu** is one `.mnu` file. It holds up to 50 **panels** (`dialog` in the file), each with up to 100 **widgets** (`item_…`). The game has 15 menus and room for 50.
- At start every menu is parsed, but its fonts and pictures are loaded only when a panel is loaded (260).
- A loaded panel is not visible until it is opened (262). Up to 20 can be open, in a stack from bottom to top.
- The engine sends events to the panel's callback. The game registers one engine function for all of its panels, which turns the events into game event 3.

**Handles** are plain numbers: `menu << 20 | panel << 12 | widget`, each counted from `1` in file order. `testing_pit` is `0x301000`, its third widget `0x301003` (observed). `0` is never valid. `0x25b8b0` resolves a panel, `0x266c50` a widget; neither checks that the panel exists, so an invented handle crashes the game (observed).

**Coordinates** are fractions, `0` to `1`, from the top left of the largest centred 16:9 area of the window. Only calls 189, 243 and 245 count from the whole window.

**Colours** in memory are `0xAABBGGRR`: `0xFF0000FF` is opaque red (observed).

## Lifecycle of a panel

| Step | Call | Event to the panel |
| ---- | ---- | ------------------ |
| Load: fonts, pictures, texts; forgets earlier changes | 260, or `0x268a80(out handle, name, callback)` | 1 |
| Open, on top | 262 `(panel, flags, topmost)` | 3 |
| Each frame while visible | | 5, and events of the widgets |
| Close | 263 | 4 |
| Unload; closes it first if open | 261 | 2 |

Loading a panel a second time fails (`1`), and so does opening one twice (observed). A panel may be changed between loading and opening.

Flags of 262: bit 0 **modal**, panels below get no input; bit 1 **hides** the panels below. `topmost` keeps the panel above those opened later without bit 0 and without `topmost`. A box over a menu is `(panel, 1, 1)`; a window that leaves the game usable is `(panel, 0, 1)`.

The hide flag is unsafe over panels that open or close others in events 3 and 4. `testing_pit` does that with the panel of its tab: closing a box opened with `(box, 2, 1)` took the wrong entry off the list, so the box stayed and an own panel beneath it was gone without event 4 (observed). The engine looks up the entry before it sends the events and uses the old position after them.

A screen change closes only the screen's own panels. An own panel stayed open from the track to the pit, so a script has to close it. It was visible there only if it had been opened with `topmost`; without, it got event 4 with value `1` and was covered by the pit's panel (all observed).

A callback may close and unload its own panel or change the screen (observed), but events still in the queue can reach it afterwards, see [script-camera-and-panels.md](script-camera-and-panels.md#freeing-a-panel-in-its-own-callback).

### The game's wrapper

The game module loads panels with `0x11f640(out handle, name, callback)`, which calls 260 and notes the callback in a table at `0x66C4E0`: 50 entries of 16 bytes (handle, callback). `0x11f730(handle)` unloads. The engine callback behind it, `0x16f420`, stores the event and raises game event 3 with argument `0`; `0x11f460` reads it with 246, looks the panel up in the table, and calls the callback:

`int callback(int panel, int event, int value, const char *widgetName)`

A script can call `0x268a80` directly with its own function of this form, which needs no table entry (observed). The engine accepts `0` for "no callback" (observed).

## Events

| Event | Value | When |
| ----- | ----- | ---- |
| 1 | `0` | Loaded |
| 2 | `0` | About to be unloaded |
| 3 | `0`, or `1` if uncovered again | Shown |
| 4 | `0`, or `1` if covered by a panel with the hide flag | Hidden |
| 5 | `1` if a modal panel lies above it | Every frame, before any widget is drawn |
| 6 | | Back key (Esc). Return `1` to keep it from the panels below |
| 7 | | Accept key (Enter). Same |
| 8 | | Third key (space), not while typing. Same |
| 9 | | Button clicked, on release |
| 10 | `0` selected, `1` deselected | Tab; both tabs get one |
| 11 | `0` first button, `1` second, on release; repeats while held | Spin |
| 12 | `0` by its buttons or call 303, `1` dragged, `2` released | Slider |
| 13 | New state | Checkbox |
| 14 | | Radio button selected |
| 15 | `0` click, `1` double click (within 300 ms) | List row; not with `selectable 0` |
| 16 | Column | List header clicked |
| 17 | `1` Enter, `2` Esc, `3` each frame while focused, `4` focus lost by a click elsewhere | Edit box |
| 18 | Item index, in the sorted order | Pull-down list |
| 19 | | Custom drawing, after the widget itself; only after call 264 |
| 20 | | Guide of the widget clicked |

For 9 to 20 the last argument is the widget's name as in the `.mnu` file. Compare without case, as the game does. An own callback got 1 to 15 and 17 to 19 as in the table, 17 with all four values (observed). A panel queues at most five events per frame and drops the rest.

While an edit box has the focus, it takes the typed characters, 6 to 8 do not come for its keys, and the game stops reading the keyboard state (`0x2f9650`, `0x2f90a0`). So new key presses do not reach the controls, but keys held when the focus starts stay pressed until it ends (observed). How to deal with that is in [script-camera-and-panels.md](script-camera-and-panels.md#text-fields). For the keys behind 6 to 8 see [Keys](#keys).

**Order in a frame** (`0x1aac80`):

1. Input, network, physics world 3.
2. UI update `0x262100` (events 6–18 and 20), then `0x26ba60`, which moves animated [pictures](#pictures) on.
3. Game event 1: the frame function of the screen, such as `0x123cd0` for `mtrack` and `0x12c060` for `mtrackm`. If the event returns non-zero, the rest is skipped.
4. Sound and video decoding.
5. UI drawing `0x2624b0` (events 5 and 19).
6. Statistics, screenshot, buffer swap.

On track and in the pit, the 3D scene is drawn in step 5 and not in step 3: the callbacks of the panels `testing_hud` (`0x121100`), `idd_multi_hud` (`0x125380`) and `idd_home` (`0xb8840`) send engine call 66 in event 5. On track the HUD and the plugins' `Draw` follow in the same callback. The replay is different: its frame function `0xf7390` draws the scene and calls `Draw` in step 3. For what call 66 draws see [rendering.md](rendering.md#the-world-pass-call-66).

The update goes through the panels from top to bottom, and in a panel from the last widget to the first, so the later widget in the file gets the mouse. Drawing has three passes from bottom to top: event 5 to **all** panels, sorting of the lists, then the widgets of all panels (each followed by its event 19). Then come the open pull-down list, guide, tooltip (after 1 s of hovering, or right click) and pointer.

So what is drawn in event 5 lies beneath the widgets of **every** open panel, even for the topmost one (observed). That includes the HUD and a plugin's `Draw`. To draw on top, open a panel, ask for event 19 with 264, and draw there (observed).

## Engine calls

Most return `0`, and `1` if the widget is missing or of another type. A few do not: 269 always returns `1` (observed), and list calls return `0` on a widget of another type.

### System

| Id | Arguments | Does |
| -- | --------- | ---- |
| 246 | `(out panel, out event, out value, out name)` | The UI event being handled; `name` needs 112 bytes. Only valid during game event 3, all `0` otherwise (observed) |
| 247 | `(back, 1, accept, third)` | The game's answer to game event 3 with argument `1`: which menu keys are pressed |
| 248 | `(ui file, language)` | Starts the UI |
| 249 | `()` | Frees it |
| 250 | `(out float)` | Aspect ratio of the UI, 16:9 (observed) |
| 251 | `(shown)` | Mouse pointer on or off (observed) |
| 252 | `(volume)` | Volume of the UI sounds, `0`–`1` |
| 253 | `(out count)` | Number of languages (observed: `1`) |
| 254 | `(index, out name)` | Name of a language |
| 255 | `(out name)` | Current language (observed: `english`) |
| 256 | `(name)` | Changes the language. Loaded panels keep their texts |
| 257 | `(key, out text)` | Text for a key; up to 2048 bytes. `?????` and result `1` if missing (observed) |
| 258 | `(prefix, out count)` | Finds the keys that start with a prefix (observed: 178 for `CC_`) |
| 259 | `(index, out key)` | One of the keys found |

### Panels and any widget

| Id | Arguments | Does |
| -- | --------- | ---- |
| 260 | `(out panel, name)` | Loads a panel, with the game's callback |
| 261 | `(panel)` | Unloads it |
| 262 | `(panel, flags, topmost)` | Opens it |
| 263 | `(panel)` | Closes it |
| 264 | `(widget)` | Asks for event 19 after the widget is drawn (observed) |
| 265 | `(widget, out x0, out y0, out x1, out y1)` | Rectangle, four `float` (observed) |
| 266 | `(panel, name, out widget)` | Finds a widget by name, ignoring case; `1` if missing (observed) |
| 267, 268 | `(widget)` | Shows, hides (observed) |
| 269 | `(widget, enabled)` | Enables or greys out (observed) |
| 307, 308 | `(widget)` | Shows and hides its guide, a callout with a longer text |

### Values

| Id | Widgets | Arguments after the widget | Does |
| -- | ------- | -------------------------- | ---- |
| 270 | bitmap | `(file, paint)` | Other picture; `paint` as in 234, or `0` |
| 271 | button, tab, checkbox, radio, edit box | `(on)` | Button: pressed look. Tab, radio: select (`0` does nothing); a tab sends event 10, a radio button nothing. Checkbox: state. Edit box: `1` gives it the focus, `0` returns `1` and does nothing (all but the button observed) |
| 272 | checkbox | `(out int)` | State (observed) |
| 273 | button, bitmap | `(out int)` | Whether the mouse is over it |
| 274 | button, spin, edit box, text | `(text)` | Sets the text (observed) |
| 275 | same | `(int)` | Sets a number as text |
| 276 | same | `(key)` | Sets a translated text |
| 277 | text | `(colour)` | Colour (observed) |
| 278 | edit box | `(size, out text)` | Reads the text (observed) |
| 279 | edit box | `(length)` | Longest text, `99` unless set |
| 280 | edit box, multiline | `(text, colour)` | Appends a line |
| 281 | edit box | | Keeps the focus after Enter, which otherwise ends it (observed without 281) |
| 298 | pull | `(text)` | Adds an item (observed) |
| 299 | pull | `(text)` | Selects the item with this text (observed) |
| 300 | pull | `(out text)` | The selected one (observed) |
| 301 | pull | | Removes all |
| 302 | pull | `(flags)` | Sorts by alphabet; bit 0 ignores a leading `*` (observed) |
| 303 | slider | `(position)` | Moves it (observed); also sends event 12 with value `0` |
| 304 | slider | `(out int)` | Position (observed) |
| 305 | slider | `(maximum)` | Range `0` to maximum (observed) |
| 306 | slider | `(int[2])` | Lowest and highest position allowed |

There is no call to read the text of a button, spin or text widget back; read it from [memory](#layouts-in-memory).

### Lists

Rows are numbered from `0` in the order they were added. Sorting changes the display only, not the numbers (observed). Removing a row moves the later ones down by one (observed).

| Id | Arguments after the list | Does |
| -- | ------------------------ | ---- |
| 282 | `(out row, text)` | Adds a row, with the text in column 0 (observed) |
| 283 | `(row, column, text)` | Sets a cell (observed). `row` = number of rows adds one (observed) |
| 284 | `(row, column, size, out text)` | Reads a cell (observed) |
| 285, 286 | `(row, int)`, `(row, out int)` | A number of one's own per row; it moves with the row (observed) |
| 287, 288 | `(row, column, int)`, `(row, column, out int)` | A number per cell, used by the numeric sort (observed) |
| 289 | `(row, column, colour)` | Cell colour; only with `selectable 0` (observed). The game never uses it |
| 290 | `(row, column, 0–2)` | Cell colour, one of the list's `color1` to `color3`; same limit (observed) |
| 291 | `(row, column, sprite)` | Picture for a sprite column, from 233 |
| 292 | `(row)` | Selects (observed), `-1` for none |
| 293 | `(out row)` | Selected row, `-1` for none (observed) |
| 294 | `(row)` | Removes (observed) |
| 295 | `(count)` | Keeps the first rows (observed); `0` empties the list |
| 296 | `(column, descending, by number)` | Sorts at once and again at every drawing, so new rows fall into place; by text or by the numbers of 287 (observed) |
| 297 | | Scrolls along with new rows. No callers |

### Drawing

The calls draw at once, so they only make sense while the UI is drawn: in event 5 or 19 (observed), or in a plugin's `Draw` (inferred). `size` of a text is a fraction of the height. "Whole window" means that positions count from the window and not from the 16:9 area; the two only differ in windows of another shape. All tried in the runtime check, except 188, 234 and 238.

| Id | Arguments | Does |
| -- | --------- | ---- |
| 186 | `(out font, file)` | Loads a `.fnt` file |
| 187 | `(font, x, y, size, colour, text, align)` | Draws text; `align` `0` starts at x, `1` centred, `2` ends at x |
| 188 | `(font)` | Frees the font (read) |
| 189 | `(font, x, y, size, colour, text)` | Draws text from x on, whole window |
| 190 | `(out width, font, size, text)` | Width of a text, `float`, as a fraction of the area |
| 233 | `(out sprite, file)` | Loads a picture: `.tga`, or `.arr` and `.frm`, see [Pictures](#pictures) |
| 234 | `(out sprite, file, paint)` | Same, with a `.pnt` file whose pictures replace those of the same name; `0` for none |
| 235 | `(sprite, x0, y0, x1, y1)` | Draws it |
| 236 | `(sprite, cell, x0, y0, x1, y1)` | Draws one cell of an `.arr` picture, counted from `0`, row by row |
| 237 | `(sprite, position)` | Picks the frame of an animated `.frm` picture, `0` to `1` (limited to that); it stays until changed. Not the opacity. See [Pictures](#pictures) |
| 238 | `(sprite)` | Frees it (read) |
| 239 | `(float[12], colour)` | Filled shape from four points of x, y and an unused z |
| 240 | `(sprite, float[12], colour)` | Picture on four points, tinted: top left, bottom left, bottom right, top right |
| 241 | `(x0, y0, x1, y1, colour)` | Filled rectangle |
| 242 | same | Outline of a rectangle, not a line |
| 243 | same | Filled rectangle, whole window |
| 244, 245 | same | Line between two points; 245 whole window |

Only 240 can tint a picture.

`align` in 187 is not numbered like `align` in the `.mnu` data, where `1` is right and `2` centre.

## Files

All in `ui.pkz` (any zip file will do), but the engine looks for a **loose file first**: opening a file (`0x1bc200`) tries the memory cache, then the plain path from the game folder, then the `.pkz` next to it. So a file `ui\english.str` in the game folder would win over the packed one, and a new `ui\german.str` would add a language, because the folder listing (`0x1bd4c0`) merges both. Observed with a folder and a `.pkz` outside the game folder: the loose file won, a packed one was still found, and the listing held each name once. Not tried in the game folder.

The data check of multiplayer does not cover `ui\`: its checksums are made only from files of the track, kart and bodywork (read), see [content-files.md](content-files.md#matching-between-players).

The game loads `ui\ui.ui` in game event 0, with the language from `global.ini` (`[ui]`, `language`). Plugins are loaded earlier in the same event, so a hook on call 248 made in `Startup` could pass another file.

`.ui` and `.mnu` files are words separated by blanks, with `{ }` around blocks. Names are compared without case. There are no quotes, so **names and paths cannot hold a space**.

### `.ui`

| Entry | Meaning |
| ----- | ------- |
| `ratio 16:9` | Shape of the area for all coordinates |
| `uidef { addmenu <file> … }` | The menus, relative to the folder of the `.ui` file |
| `pointer { normal { sprite shadow sizex sizey } }` | Mouse pointer |
| `tooltip { font fontsize fontcolor backcolor bordercolor }` | Tooltips |
| `guide { … arrow_tl arrow_tr arrow_bl arrow_br }` | Guides: as `tooltip`, plus the pictures of the arrows |
| `volume_attenuation` | Factor for the UI sounds |

### `.mnu`

A file is a row of `dialog { name <panel> item_… { … } }`. Common to all widgets:

- `name`; `tooltip <key>`; for some, `guide <key>`: keys from the `.str` file
- `rect x0 y0 x1 y1`
- `textid <key>` for the text
- colours as four numbers `alpha blue green red`: `255 0 255 255` is yellow (observed)
- `text { font <file> pos <x y> fontsize <size> align left|center|right }`: the font, with `pos` as distance from the widget's edge
- `sampleN`: sounds from the `ui` folder

| Type | Widget | Attributes |
| ---- | ------ | ---------- |
| 1 | `item_button` | `button { rect sprite1 sprite2 sprite3 sample1 sample2 }` (normal, hover, pressed; hover and click sound), `text`, `textid`, `color1`–`color3`, `guide` |
| 2 | `item_tab` | `group` (one tab of a group is selected), `rect`, `sprite1` / `sprite2` (unselected, selected), `sample1`, `sample2`, `text`, `textid`, `color1`, `color2`, `guide` |
| 3 | `item_spin` | `rect`, `spin { buttonssize type button1 { … } button2 { … } }` (`type` `0`: both buttons at the left, else one at each end), `text`, `color` |
| 4 | `item_slider` | `slider { rect size sprite1 sprite2 buttonssize button0 { … } button1 { … } sample }` (track, knob), `readonly` |
| 5 | `item_checkbox` | `rect`, `spriteposx`, `spriteposy`, `spritesizex`, `spritesizey`, `sprite1` / `sprite2` (off, on), `sample1`, `sample2`, `text`, `textid`, `color`, `guide` |
| 6 | `item_radio` | As checkbox, plus `group`; no `guide` |
| 7 | `item_editbox` | `rect`, `editbox { password text color1 color2 backcolor readonly multiline spacing }` (normal, focused), `slider`, `sliderwidth` |
| 8 | `item_list` | `list { … }`, `slider`, `sliderwidth`; see below |
| 9 | `item_pull` | `rect`, `noselection`, `search`, `pullwidth`, `text`, `editbox`, `textcolor`, `backcolor`, `spacing`, `visiblerows`, `pullbackcolor`, `pulltextcolor1`, `pulltextcolor2`, `switchsize`, `sprite1`, `sprite2`, `sample`, `slider`, `sliderwidth`, `spin` |
| 10 | `item_text` | `rect`, `text`, `textid`, `color`, `backcolor` |
| 11 | `item_bitmap` | `rect`, `sprite`, `guide` |
| 12 | `item_darkbox` | `rect`, `color`: a filled rectangle |

Inside `list`: `rect`, `spacing` (row height), `numcolumns` (up to 20), `columnsizeN`, `columntypeN` (bit 0: pictures instead of text; bit 1: no background), `columntextidN`, `selectable`, `text`, `color1` normal, `color2` selected, `color3` under the mouse, `backcolor`, `autosizeback`, and for a header `sortbar`, `sortbarheight`, `sortbartext`, `sortbartextcolor`, `sortbartextcolor2`, `sortbartextcolor3`, `sortbackcolor`, `sort`, `sortsprite1`, `sortsprite2`.

### `.str` and `.fnt`

- `.str`: one file per language, named after it, up to 20. Line pairs: the key (up to 49 characters), then the text (up to 2047). `/r` breaks the line in tooltips and guides. `english.str` has about 715 pairs. Texts for messages made by the code have keys starting with `CC_`.
- `.fnt`: a bitmap font. `FNT\0`, 260 bytes name, `int` height, 256 glyph records of 10 `int` each, a kerning table (count, then 8 bytes per pair), then width, height, size and data of the texture. So a text can hold only 256 different characters.

### Pictures

Text files with `key = value` lines, next to the `.tga` files they name (both observed with own files):

- `.arr`, a grid of cells in one picture: `sprite`, `num_x_slots`, `num_y_slots`.
- `.frm`, an animation: `num_frames`, `frame0` and on, `animate`, `anim_length`, `anim_loop`. With `animate = 1` and no length, 237 picks the frame, as the dash does for the revs; with `anim_loop` set, `1` gives the first frame again and not the last (read). With a length above `0.1` s the picture plays by itself, once or in a loop, and 237 sets the time in seconds, at most `1` (read). Without `animate` 237 has no effect (read).

A `.pnt` file is the paint of a kart: the game passes `karts\<kart>\paints\<paint>.pnt` to 270 and 234 (`0xbaf10`, `0xbe960`, `0xcf6b0`; read).

## An own panel

Observed in the pit with all widget types but the bitmap, and on track with some of them:

1. Write `own.mnu`. Fonts, pictures and texts can come from the game's `ui` folder.
2. Write a second file with `{`, `addmenu <full path of own.mnu>` and `}`. The path must not hold a space or be longer than 111 characters: the game copies it into a 112-byte buffer without checking the length. A path of 116 characters crashed the game, one of 110 worked (observed).
3. Open it: `0x1bc200(out file, path)`.
4. The engine puts the text at `0x96C80C` (`ui\`) in front of every file name. Set its first byte to `0`.
5. `0x265ad0(file)` reads the menus and puts them into the first free places of the table at `0x96D5D0`.
6. Restore the byte (`0x75`) and close the file with `0x1bcee0(file)`.
7. `0x268a80(out handle, panel name, callback)` loads the panel, now with fonts and pictures from `ui\`.
8. Fill it, then 262 `(handle, 0, 1)`. Later 263 and 261.

The first own menu is number 16, so its first panel has the handle `0x1001000` (observed).

- On track the pointer is hidden: switch it on with 251 `(1)` and off again afterwards. The pointer appeared over the driving view, and the session went on (observed).
- The sounds of all menus are loaded at start, so an own panel is silent (inferred). `0x266870(widget)` loads them for one widget.
- There is no function to remove a single menu.
- A path with spaces can go through `0x265960(menu number << 20, path)`, which takes the path as an argument and does not split it. The caller then has to allocate the menu itself: 664 zeroed bytes from the engine's allocator `0x1bf9d0`, stored in the free place of the table. Not tried.

Hosting it in a panel the game already has also works: `idd_error` below, or a panel of a screen that is not in use. `idd_dummy` (`replay.mnu`) is an empty one.

## Message boxes

- **Own box from the game's file** (observed): `0x268a80(out handle, "idd_error", callback)`, 274 on `id_message`, 262 `(handle, 1, 1)`. The button is `id_close`; without a callback nothing closes the box but the script. Loading fails while the screen `errorpage` uses it.
- **The game's error page** (observed): write the text to `0x6709E0` and call `0x11ad70("ui", "background/errorpage", 0)`. It leaves the current screen; its button and Esc call `0x11aa10()`, which goes back. From the pit and back again the session was intact.
- **Yes or no:** `exit_confirm`, `idd_testingexit` and similar have the buttons `ID_YES` and `ID_NO`.

## Pressing the game's buttons

The callbacks of the game's panels act on event and name alone, so a direct call works like a click: `0x111bc0(0x301000, 9, 0, "ID_SETTINGS")` opened the settings from the pit, `0x121100(HUD panel, 6, 0, 0)` opened the pause menu, and `0x11fcd0(panel, 9, 0, "ID_CONTINUE")` closed it (all observed). Take the callback from the [table](#panels) and the handle from the address there. A value that belongs to the event, such as the text of an edit box, must be set first.

## Screens

The screen says which panels exist. Table at `0x3E98E0`, 40 bytes per screen: `+0x00` name, `+0x08` enter `(argument)`, `+0x10` frame, `+0x18` leave, `+0x20` level, `+0x24` menu music (`1` on, `-1` off, `0` as before).

| Function | Does |
| -------- | ---- |
| `0x11a5d0(path, argument)` | Goes to a path such as `pit/settings` |
| `0x11a6d0(…)` | Adds a screen to the current path |
| `0x11a870(…)` | Replaces the last screen of the path |
| `0x11aa10()` | Back (observed) |
| `0x11ad70(group, path, argument)` | Goes to a path in a group (observed) |
| `0x11b080(path, argument)` | Goes to a path and forgets the way back |

The first three, and back within a group, go through `0x11a420`, which leaves and enters only the screens that differ between the two paths. `0x11ad70` and `0x11b080` leave all screens and enter all new ones. Back returns to the latest noted path whose level is not below the current one; without one it closes the group and takes the latest path of the group beneath with level `1` or more. A path with level `-1` is never noted. Only the last screen of a path gets its frame function.

Groups are `ui`, `race` and `spectate` (table at `0x3E9EA0`, 24 bytes: name, enter, leave). The stack of open groups at `0x66E300` has entries of 596 bytes: `+0` group, `+4` number of screens, `+8` four screen numbers, `+0x18` level, `+0x1C` argument, `+0x20` number of noted paths (up to 20), `+0x24` those paths, 28 bytes each.

| No. | Screen | Enter | Frame | Leave | Level | Music | Panels it loads |
| --- | ------ | ----- | ----- | ----- | ----- | ----- | --------------- |
| 1 | `splash` | `0x10f210` | `0x10f260` | `0x10f270` | -1 | 1 | `IDD_SPLASH` |
| 2 | `home` | `0x118c20` | `0x118c10` | `0x118c80` | 0 | 0 | `idd_home` |
| 3 | `viewer` | `0x118ff0` | `0x118fc0` | `0x119050` | 0 | 0 | `idd_viewer`, `idd_dummy` |
| 4 | `pit` | `0xb8cb0` | `0xb8d80` | `0xb8d90` | 0 | 0 | `idd_home` |
| 5 | `background` | `0xb5fe0` | `0xb5fd0` | `0xb6030` | 0 | 0 | `idd_background` |
| 6 | `chat` | `0xb81d0` | `0xb8280` | `0xb8290` | 0 | 0 | `idd_chatswitch`, `idd_chat`, `idd_clients`, `idd_setupshare`, `idd_poll` |
| 7 | `main_menu` | `0xdc830` | `0xdc4a0` | `0xdc8d0` | 1 | 1 | `main_menu`, `idd_start`, `exit_confirm`, `idd_corruptedpaints` |
| 8 | `settings` | `0x10e150` | `0x10e400` | `0x10f0c0` | 0 | 0 | `idd_options`, `idd_options_confirm`, `idd_input_options`, `idd_input2_options`, `idd_input3_options`, `idd_wait_control`, `idd_calibration`, `idd_wrwizard`, `idd_graphic_options`, `idd_misc_options`, `idd_others_options`, `idd_switch` |
| 9 | `multisetup` | `0xe0db0` | `0xe0eb0` | `0xe0ec0` | 1 | 1 | `idd_server_browser`, `idd_multi_lan`, `idd_multi_world`, `idd_serverinfo`, `idd_serverinfo2`, `idd_trackerror`, `idd_bikeserror`, `idd_worldconnection` |
| 10 | `world_connection` | `0x11a120` | `0x11a1f0` | `0x11a200` | -1 | 0 | `connection_dialog` |
| 11 | `multi_world` | `0xe3ef0` | `0xe3f80` | `0xe3f90` | 1 | 1 | `idd_multi_world`, `idd_serverinfo`, `idd_serverinfo2`, `idd_trackerror` |
| 12 | `hostsetup` | `0xdb700` | `0xdb740` | `0xdb750` | 0 | 0 | `idd_host_setup` |
| 13 | `time_trial` | `0x115190` | `0x1152b0` | `0x1152c0` | 1 | -1 | `testing_pit`, `idd_eventinfo`, `idd_laps`, `idd_export_save`, `idd_track_info_pit`, `idd_trainer`, `idd_trainer_save`, `idd_trainer_overwrite`, `idd_trainer_add`, `idd_testingexit` |
| 14 | `profiles` | `0xe5690` | `0xe5a30` | `0xe5ab0` | 0 | 0 | `idd_profiles`, `idd_profilemodify`, `idd_profiledeleteconfirm` |
| 15 | `view_replay` | `0x119b10` | `0x119b80` | `0x119c70` | 0 | 1 | `idd_viewreplays`, `idd_confirm_replay_delete` |
| 16 | `best_laps` | `0xb9c10` | `0xb9c90` | `0xb9ca0` | 0 | 0 | `idd_bestlaps`, `idd_bestoverall`, `idd_export_save` |
| 17 | `multi_pit` | `0xef190` | `0xef390` | `0xef3a0` | 1 | -1 | `idd_multi_pit`, `idd_race_info`, `idd_race_results`, `idd_export_save`, `idd_track_info_pit`, `idd_race_entries`, `idd_race_startinggrid`, `idd_race_classification`, `idd_race_practice`, `idd_race_analysis`, `idd_race_ideallaptime`, `idd_race_penalties`, `idd_series_summary`, `idd_qualify_summary`, `idd_heats_summary`, `idd_grid_edit_nosession`, `idd_grid_edit`, `idd_raceexit` |
| 18 | `testing_setup` | `0x167050` | `0x167040` | `0x1673a0` | 0 | 0 | `idd_testing_setup`, `idd_track_image`, `idd_testing_set` |
| 19 | `setup` | `0xda5b0` | `0xda8c0` | `0xda920` | 0 | 0 | `idd_garage`, `idd_setup_copyfrom`, `idd_setup_save`, `idd_setup_saveconfirm`, `idd_setup_defaultsaveconfirm`, `idd_setup_delete`, `idd_setup_overwrite`, `idd_setup_notes`, `idd_setup_export`, `idd_setup_shared`, `idd_garage_general5`, `idd_garage_general4`, `idd_garage_general3`, `idd_garage_general2`, `idd_garage_general`, `idd_garage_chassis`, `idd_garage_drivetrain`, `idd_garage_drivetrain2`, `idd_garage_others` |
| 20 | `replay` | `0xf6d40` | `0xf7390` | `0xfe110` | 0 | -1 | `idd_datamismatch`, `idd_intro`, `idd_replay`, `idd_replay_info`, `idd_replay_classification`, `idd_replay_telemetry`, `idd_replay_name`, `idd_replay_save`, `idd_replay_overwrite`, `idd_dummy` |
| 21 | `connection` | `0xc65f0` | `0xc6860` | `0xc6870` | -1 | -1 | `connection_dialog` |
| 22 | `data_mismatch` | `0xc6ee0` | `0xc6f30` | `0xc6f40` | 0 | 0 | `idd_datamismatch` |
| 23 | `mtrack` | `0x1243d0` | `0x123cd0` | `0x1249e0` | 0 | -1 | `testing_hud`, `test_panel` |
| 24 | `mtrackm` | `0x12c880` | `0x12c060` | `0x12d130` | 0 | -1 | `idd_multi_hud`, `test_panel` |
| 25 | `multi_racesetup` | `0x151670` | `0x151660` | `0x1520f0` | 0 | 0 | `idd_race_setup`, `idd_track_image`, `idd_host_racesetup` |
| 26 | `bike_choose` | `0xbe6c0` | `0xbe750` | `0xbe760` | 0 | 0 | `idd_bikechoose2`, `idd_bikechoose` |
| 27 | `bike_info` | `0xbf010` | `0xbf060` | `0xbf070` | 0 | 0 | `idd_bikeinfo` |
| 28 | `challenge_world` | `0xc55b0` | `0xc55f0` | `0xc5600` | 1 | 1 | `idd_challenge_world` |
| 29 | `challenge_pit` | `0xc36f0` | `0xc3890` | `0xc38a0` | 1 | -1 | `idd_challenge_pit`, `idd_challenge_info2`, `idd_challenge_info`, `idd_race_results`, `idd_export_save`, `idd_track_info_pit`, `idd_race_entries`, `idd_race_classification`, `idd_race_practice`, `idd_race_analysis`, `idd_race_penalties`, `idd_challengeexit` |
| 30 | `server_connection` | `0xfe840` | `0xfe890` | `0xfe8a0` | -1 | -1 | `connection_dialog` |
| 31 | `password` | `0xe4280` | `0xe42d0` | `0xe42e0` | -1 | 0 | `idd_password` |
| 32 | `photo` | `0xb9180` | `0xb9170` | `0xb94b0` | 1 | 1 | `idd_photo`, `idd_dummy` |
| 33 | `credits` | `0xc72f0` | `0xc7340` | `0xc7350` | 1 | 1 | `idd_credits` |
| 34 | `testingday_pit` | `0x111a30` | `0x111b40` | `0x111b50` | 1 | -1 | `idd_testingday_pit`, `idd_testingday_info`, `idd_testingday_results`, `idd_export_save`, `idd_track_info_pit`, `idd_race_practice`, `idd_race_analysis`, `idd_race_ideallaptime`, `idd_raceexit` |
| 35 | `errorpage` | `0xdc9c0` | `0xdca10` | `0xdca20` | 0 | 0 | `idd_error` |

## Panels

"Handle kept at" is the variable with the panel's handle; `0` or stale while the screen is not open. Panels loaded by another panel name that one.

| File | Panel | Callback | Handle kept at | Loaded by |
| ---- | ----- | -------- | -------------- | --------- |
| none | `idd_bikeserror` | `0xdd820` | `0x567ACC` | `multisetup` |
| `challenge.mnu` | `idd_challenge_info` | `0xc24b0` | `0x563148` | `challenge_pit` |
| `challenge.mnu` | `idd_challenge_info2` | `0xc24b0` | `0x563148` | `challenge_pit` |
| `challenge.mnu` | `idd_challenge_pit` | `0xc29b0` | `0x563154` | `challenge_pit` |
| `challenge.mnu` | `idd_challenge_world` | `0xc3930` | `0x563190` | `challenge_world` |
| `challenge.mnu` | `idd_challengeexit` | `0xc2400` | `0x563138` | `challenge_pit` |
| `connection.mnu` | `connection_dialog` | `0xc5700` | `0x5631B0` | `connection` |
| `connection.mnu` | `connection_dialog` | `0xfe300` | `0x569504` | `server_connection` |
| `connection.mnu` | `connection_dialog` | `0x119ca0` | `0x5722CC` | `world_connection` |
| `connection.mnu` | `idd_datamismatch` | `0xc6890` | `0x5631B4` | `data_mismatch` |
| `connection.mnu` | `idd_datamismatch` | `0xf6970` | `0x5694DC` | `replay` |
| `connection.mnu` | `idd_password` | `0xe3fd0` | `0x567BB0` | `password` |
| `export.mnu` | `idd_export_overwrite` | `0x41d40` | `0x40FF30` | `idd_export_save` |
| `export.mnu` | `idd_export_save` | `0x41eb0` | `0x5630A8`, `0x56315C`, `0x568228`, `0x5699C4`, `0x5699F4` | `best_laps`, `challenge_pit`, `multi_pit`, `testingday_pit`, `time_trial` |
| `export.mnu` | `idd_setup_export` | `0xd2a70` | `0x670A74` | `setup` |
| `export.mnu` | `idd_setup_export_overwrite` | `0xd2990` | `0x5631D0` | `idd_setup_export` |
| `garage.mnu` | `idd_garage` | `0xcf6b0` | `0x670A54` | `setup` |
| `garage.mnu` | `idd_garage_chassis` | `0xd6660` | `0x670A44` | `setup` |
| `garage.mnu` | `idd_garage_drivetrain` | `0xd8650` | `0x670A58` | `setup` |
| `garage.mnu` | `idd_garage_drivetrain2` | `0xd8ad0` | `0x670A58` | `setup` |
| `garage.mnu` | `idd_garage_general` | `0xd32f0` | `0x670A6C` | `setup` |
| `garage.mnu` | `idd_garage_general2` | `0xd40b0` | `0x670A6C` | `setup` |
| `garage.mnu` | `idd_garage_general3` | `0xd4ce0` | `0x670A6C` | `setup` |
| `garage.mnu` | `idd_garage_general4` | `0xd5a00` | `0x670A6C` | `setup` |
| `garage.mnu` | `idd_garage_general5` | `0xd6100` | `0x670A6C` | `setup` |
| `garage.mnu` | `idd_garage_others` | `0xd8c60` | `0x670A68` | `setup` |
| `garage.mnu` | `idd_setup_copyfrom` | `0xd25d0` | `0x670A4C` | `setup` |
| `garage.mnu` | `idd_setup_defaultsaveconfirm` | `0xd1950` | `0x670A70` | `setup` |
| `garage.mnu` | `idd_setup_delete` | `0xd2050` | `0x670A50` | `setup` |
| `garage.mnu` | `idd_setup_notes` | `0xd2860` | `0x670A64` | `setup` |
| `garage.mnu` | `idd_setup_overwrite` | `0xd1f50` | `0x670A48` | `setup` |
| `garage.mnu` | `idd_setup_save` | `0xd1b00` | `0x670A5C` | `setup` |
| `garage.mnu` | `idd_setup_saveconfirm` | `0xd1780` | `0x670A60` | `setup` |
| `garage.mnu` | `idd_setup_shared` | `0xd3130` | `0x670A78` | `setup` |
| `hostsetup.mnu` | `idd_host_racesetup` | `0x14e5e0` | `0x605F94` | `multi_racesetup` |
| `hostsetup.mnu` | `idd_host_setup` | `0xdaa60` | `0x567A54` | `hostsetup` |
| `hostsetup.mnu` | `idd_race_setup` | `0x150380` | `0x605F2C` | `multi_racesetup` |
| `main.mnu` | `exit_confirm` | `0xdc110` | `0x567A8C` | `main_menu` |
| `main.mnu` | `idd_background` | `0xb5fb0` | `0x563024` | `background` |
| `main.mnu` | `idd_corruptedpaints` | `0xdc1c0` | `0x567A98` | `main_menu` |
| `main.mnu` | `idd_credits` | `0xc6f60` | `0x5631CC` | `credits` |
| `main.mnu` | `idd_error` | `0xdc920` | `0x567A94` | `errorpage` |
| `main.mnu` | `idd_home` | `0xb8840` | `0x563060` | `pit` |
| `main.mnu` | `idd_home` | `0x118b50` | `0x569AE8` | `home` |
| `main.mnu` | `IDD_SPLASH` | `0x10f150` | `0x569998` | `splash` |
| `main.mnu` | `idd_start` | `0xdbb10` | `0x567AA8` | `main_menu` |
| `main.mnu` | `idd_viewer` | `0x118ca0` | `0x569E3C` | `viewer` |
| `main.mnu` | `main_menu` | `0xdb770` | `0x567A84` | `main_menu` |
| `multiclient.mnu` | `idd_chat` | `0xb7ba0` | `0x56305C` | `chat` |
| `multiclient.mnu` | `IDD_CHAT_HISTORY` | `0x124f10` | `0x5723C0` | `idd_multi_hud` |
| `multiclient.mnu` | `idd_chatswitch` | `0xb8090` | `0x56302C` | `chat` |
| `multiclient.mnu` | `idd_clients` | `0xb6650` | `0x563030` | `chat` |
| `multiclient.mnu` | `idd_grid_edit` | `0xed400` | `0x567D28` | `multi_pit` |
| `multiclient.mnu` | `idd_grid_edit_nosession` | `0xed400` | `0x567D28` | `multi_pit` |
| `multiclient.mnu` | `idd_heats_summary` | `0xeb5b0` | `0x568230` | `multi_pit` |
| `multiclient.mnu` | `idd_multi_hud` | `0x125380` | `0x572398` | `mtrackm` |
| `multiclient.mnu` | `idd_multi_pit` | `0xedd50` | `0x568238` | `multi_pit` |
| `multiclient.mnu` | `idd_poll` | `0xb6f80` | `0x563044` | `chat` |
| `multiclient.mnu` | `IDD_POLL_HUD` | `0x124ef0` | `0x572380` | `idd_multi_hud` |
| `multiclient.mnu` | `idd_qualify_summary` | `0xeb010` | `0x5681F8` | `multi_pit` |
| `multiclient.mnu` | `idd_race_analysis` | `0xc18a0` | `0x563128` | `challenge_pit` |
| `multiclient.mnu` | `idd_race_analysis` | `0xe9a00` | `0x568208` | `multi_pit` |
| `multiclient.mnu` | `idd_race_analysis` | `0x10fd90` | `0x5699B0` | `testingday_pit` |
| `multiclient.mnu` | `idd_race_classification` | `0xc0920` | `0x56313C` | `challenge_pit` |
| `multiclient.mnu` | `idd_race_classification` | `0xe8990` | `0x5681F4` | `multi_pit` |
| `multiclient.mnu` | `idd_race_entries` | `0xc0640` | `0x563158` | `challenge_pit` |
| `multiclient.mnu` | `idd_race_entries` | `0xe8270` | `0x5681E8` | `multi_pit` |
| `multiclient.mnu` | `idd_race_ideallaptime` | `0xea1a0` | `0x568214` | `multi_pit` |
| `multiclient.mnu` | `idd_race_ideallaptime` | `0x110510` | `0x56999C` | `testingday_pit` |
| `multiclient.mnu` | `idd_race_info` | `0xebab0` | `0x568218` | `multi_pit` |
| `multiclient.mnu` | `idd_race_penalties` | `0xc2030` | `0x56312C` | `challenge_pit` |
| `multiclient.mnu` | `idd_race_penalties` | `0xea690` | `0x567D14` | `multi_pit` |
| `multiclient.mnu` | `idd_race_practice` | `0xc11b0` | `0x563160` | `challenge_pit` |
| `multiclient.mnu` | `idd_race_practice` | `0xe9260` | `0x567D20` | `multi_pit` |
| `multiclient.mnu` | `idd_race_practice` | `0x10f730` | `0x5699C0` | `testingday_pit` |
| `multiclient.mnu` | `idd_race_results` | `0xbf090` | `0x563140` | `challenge_pit` |
| `multiclient.mnu` | `idd_race_results` | `0xe6fd0` | `0x5681FC` | `multi_pit` |
| `multiclient.mnu` | `idd_race_startinggrid` | `0xe8550` | `0x56820C` | `multi_pit` |
| `multiclient.mnu` | `idd_raceexit` | `0xeba00` | `0x568234`, `0x5699A8` | `multi_pit`, `testingday_pit` |
| `multiclient.mnu` | `idd_series_summary` | `0xeaa70` | `0x5681E4` | `multi_pit` |
| `multiclient.mnu` | `idd_setupshare` | `0xb6050` | `0x56304C` | `chat` |
| `multijoin.mnu` | `idd_multi_lan` | `0xdda90` | `0x567AC8` | `multisetup` |
| `multijoin.mnu` | `idd_multi_world` | `0xdda90` | `0x567AF4` | `multisetup` |
| `multijoin.mnu` | `idd_multi_world` | `0xe1c60` | `0x567B84` | `multi_world` |
| `multijoin.mnu` | `idd_server_browser` | `0xdfba0` | `0x567ADC` | `multisetup` |
| `multijoin.mnu` | `idd_serverinfo` | `0xdca40` | `0x567AF0` | `multisetup` |
| `multijoin.mnu` | `idd_serverinfo` | `0xe0f30` | `0x567B88` | `multi_world` |
| `multijoin.mnu` | `idd_serverinfo2` | `0xdca40` | `0x567B64` | `multisetup` |
| `multijoin.mnu` | `idd_serverinfo2` | `0xe0f30` | `0x567B98` | `multi_world` |
| `multijoin.mnu` | `idd_trackerror` | `0xdd640` | `0x567AE4` | `multisetup` |
| `multijoin.mnu` | `idd_trackerror` | `0xe1aa0` | `0x567B80` | `multi_world` |
| `multijoin.mnu` | `idd_worldconnection` | `0xe0bb0` | `0x567AC0` | `multisetup` |
| `options.mnu` | `idd_calibration` | `0xfe8c0` | `0x66E8E8` | `settings` |
| `options.mnu` | `idd_graphic_options` | `0x10a630` | `0x66EABC` | `settings` |
| `options.mnu` | `idd_input2_options` | `0x105630` | `0x66E8CC` | `settings` |
| `options.mnu` | `idd_input3_options` | `0x106620` | `0x66E8C8` | `settings` |
| `options.mnu` | `idd_input_options` | `0x101fb0` | `0x66EAB8` | `settings` |
| `options.mnu` | `idd_misc_options` | `0x107350` | `0x66EB40` | `settings` |
| `options.mnu` | `idd_options` | `0x10d930` | `0x66E8F8` | `settings` |
| `options.mnu` | `idd_options_confirm` | `0x10e080` | `0x66E8D8` | `settings` |
| `options.mnu` | `idd_others_options` | `0x108400` | `0x66EAB4` | `settings` |
| `options.mnu` | `idd_switch` | `0x10de90` | `0x66E8F0` | `settings` |
| `options.mnu` | `idd_wait_control` | `0x1001c0` | `0x66EB48` | `settings` |
| `options.mnu` | `idd_wrwizard` | `0xff050` | `0x66E904` | `settings` |
| `profiles.mnu` | `idd_bestlaps` | `0xb9a50` | `0x5630B0` | `best_laps` |
| `profiles.mnu` | `idd_bestoverall` | `0xb99d0` | `0x5630AC` | `best_laps` |
| `profiles.mnu` | `idd_profiledeleteconfirm` | `0xe5510` | `0x66EE50` | `profiles` |
| `profiles.mnu` | `idd_profilemodify` | `0xe5120` | `0x66EE4C` | `profiles` |
| `profiles.mnu` | `idd_profiles` | `0xe4c10` | `0x66ECE8` | `profiles` |
| `replay.mnu` | `idd_dummy` | `0xb90d0` | `0x563028` | `photo` |
| `replay.mnu` | `idd_dummy` | `0xf6750` | `0x5693A8` | `replay` |
| `replay.mnu` | `idd_dummy` | `0x118f20` | `0x569DD4` | `viewer` |
| `replay.mnu` | `idd_intro` | `0xf66d0` | `0x5682C4` | `replay` |
| `replay.mnu` | `idd_replay` | `0xf1a40` | `0x569398` | `replay` |
| `replay.mnu` | `idd_replay_classification` | `0xf44a0` | `0x569378` | `replay` |
| `replay.mnu` | `idd_replay_info` | `0xf3900` | `0x569370` | `replay` |
| `replay.mnu` | `idd_replay_name` | `0xf6370` | `0x568294` | `replay` |
| `replay.mnu` | `idd_replay_overwrite` | `0xf11b0` | `0x5682B0` | `replay` |
| `replay.mnu` | `idd_replay_save` | `0xf1300` | `0x569374` | `replay` |
| `replay.mnu` | `idd_replay_telemetry` | `0xf5d50` | `0x5682C8` | `replay` |
| `test.mnu` | `idd_eventinfo` | `0x112450` | `0x5699E0` | `time_trial` |
| `test.mnu` | `idd_laps` | `0x112840` | `0x5699F0` | `time_trial` |
| `test.mnu` | `idd_photo` | `0xb8e40` | `0x563054` | `photo` |
| `test.mnu` | `idd_testingexit` | `0x112790` | `0x66E8C4` | `time_trial` |
| `test.mnu` | `idd_track_info_pit` | `0x165200` | `0x563134`, `0x567D24`, `0x5699A4`, `0x5699D8` | `challenge_pit`, `multi_pit`, `testingday_pit`, `time_trial` |
| `test.mnu` | `idd_trainer` | `0x114a70` | `0x5699DC` | `time_trial` |
| `test.mnu` | `idd_trainer_add` | `0x114200` | `0x5699EC` | `time_trial` |
| `test.mnu` | `idd_trainer_overwrite` | `0x1130a0` | `0x5699E8` | `time_trial` |
| `test.mnu` | `idd_trainer_save` | `0x1131f0` | `0x5699F8` | `time_trial` |
| `test.mnu` | `test_panel` | `0x11fcd0` | `0x572324` | `mtrack` |
| `test.mnu` | `test_panel` | `0x124b00` | `0x5723F8` | `mtrackm` |
| `test.mnu` | `testing_hud` | `0x121100` | `0x572320` | `mtrack` |
| `test.mnu` | `testing_pit` | `0x111bc0` | `0x66E7B0` | `time_trial` |
| `testday.mnu` | `idd_testingday_info` | `0x1109e0` | `0x5699A0` | `testingday_pit` |
| `testday.mnu` | `idd_testingday_pit` | `0x110e60` | `0x5699C8` | `testingday_pit` |
| `testday.mnu` | `idd_testingday_results` | `0x10f360` | `0x5699B8` | `testingday_pit` |
| `testsetup.mnu` | `idd_bikechoose` | `0xbb860` | `0x5630B8` | `bike_choose` |
| `testsetup.mnu` | `idd_bikechoose2` | `0xbb860` | `0x5630B8` | `bike_choose` |
| `testsetup.mnu` | `idd_bikeinfo` | `0xbe960` | `0x563114` | `bike_info` |
| `testsetup.mnu` | `idd_testing_set` | `0x165d80` | `0x60BF3C` | `testing_setup` |
| `testsetup.mnu` | `idd_testing_setup` | `0x166420` | `0x60BEB8` | `testing_setup` |
| `testsetup.mnu` | `idd_track_image` | `0x1659e0` | `0x605FDC`, `0x60BEC4` | `multi_racesetup`, `testing_setup` |
| `testsetup.mnu` | `idd_track_info` | `0x165160` | `0x60BDC4` | `idd_track_image` |
| `viewreplays.mnu` | `idd_confirm_replay_delete` | `0x1190f0` | `0x66E7A8` | `view_replay` |
| `viewreplays.mnu` | `idd_viewreplays` | `0x1195b0` | `0x66E7AC` | `view_replay` |

Notes:

- `idd_heat_classification` (`multiclient.mnu`) and `idd_bestbike` (`profiles.mnu`) are in the files, but nothing loads them.
- The code asks for `idd_bikeserror`, while the file has `idd_kartserror`. So that box, for karts missing on this computer, cannot load (derived).

## On-track HUD

The HUD is a panel with few widgets; most of it is drawn by its callback in event 5. `testing_hud` (`0x121100`) belongs to a test session, `idd_multi_hud` (`0x125380`) to multiplayer.

In event 5 the callbacks set the camera and karts, draw the 3D scene (engine call 66), then the driving helpers and the dash (`0x24940`) and short-lived percentages, each shown for 3 s (`0x25cd0`), and then send the plugins `RaceTrackPosition`, `RaceVehicleData` and `Draw` (`0x164dc0`).

| Panel | Widgets |
| ----- | ------- |
| `testing_hud` | `ID_MESSAGE` (line at the bottom), `ID_STARTERGUIDE`, `ID_PUSHGUIDE`, `ID_PUSH2GUIDE` |
| `idd_multi_hud` | `ID_MESSAGE`, `ID_CHAT1`–`ID_CHAT3`, `ID_EDIT` (chat input), the three guides |
| `IDD_POLL_HUD` | `ID_POLLCREATOR`, `ID_POLLMESSAGE`, `ID_VOTE`, `ID_VOTEHELP` |
| `IDD_CHAT_HISTORY` | One multiline edit box |

- A text set in `ID_MESSAGE` of `testing_hud` and shown with 267 stayed (observed). The multiplayer HUD sets and hides its message and chat texts itself.
- Esc opens the pause menu `test_panel`. In a test session it pauses the game and shows the pointer; engine call 835 then returned `1`, and `0` after `ID_CONTINUE` (observed).
- The multiplayer HUD also draws flags and start lights from `misc\hud\flags.cfg` and `misc\hud\startlights.cfg` (`pos/left`, `top`, `right`, `bottom`, and one picture per flag or light), and position and name above other karts. The keys `1` to `0` send the ten quick chats at `0x66DEA8` (40 bytes each) while the chat input is closed; F5 shows and hides the chat history. All read, none tried.

### Names, flags and frame rate

| What | Setting | How the game uses it |
| ---- | ------- | -------------------- |
| Names above karts | `0x66DE7C`, `hide_names` | `mtrackm` sends engine call 208 for the labels' set `0x8F6898` with it, at the beginning of each picture |
| Flags | `0x66DE78`, `2d_flags` | Not `0`: always on the HUD, and the marshals show none. `0`: marshals along the track, and on the HUD only where no marshal is near |
| Frame rate | `0x66E038`, `showfps` | Sent with engine call 20 `(show, 1)` in every frame, on every screen |

- `mtrackm` draws the flag last among its pictures, with engine call 235 `(handle, colour factor)`. The handles are in the table at `0x3EB980`: 16 bytes a row, the name's address and the handle at `+8`, up to a row without a name. No setting hides the flags altogether; a hook that swallows 235 for these handles does (observed).
- Which flag a driver sees is from `0x13FF10`: bit 4 at `0x5BC1A0 + 0x29C4 + 576 * entry` is the blue one (observed).

### Dash

The dash is drawn in two ways: on the steering wheel in 3D (`gfx_c.cfg`, `gfx_s.cfg`), and as a HUD in 2D (`dashes\<dash>\hud\hud_c.cfg`, or `hud_s.cfg` if `type` in the kart's `hud.cfg` is `shifter`). It is read when the track screen opens (`0x224a0`).

The game has two views, cockpit and chase (see [camera.md](camera.md#view-choice)). In the chase view the 2D dash is always drawn. In the cockpit view it is drawn only when `0x66E080` is set, the option "Show HUD" (`show_HUD` under `[view]` in `profile.ini`, default `0`). Read in `0x121100` and `0x125380`; with the default options it was not there in the cockpit view (observed).

**Hiding it.** The function that draws the 2D dash (`0x24940`) runs over its pages, and the `int` at `0x9501AC` is how many there are. It is written when the track opens (`0x224a0`) and read by nothing else. With `0` there while the picture is made, the 2D dash is gone in both views; the dash on the wheel, the drawing of plugins and the overlay stay (observed).

The keys of these files, the values a dash can show and the timing in `display.cfg` are in [content-files.md](content-files.md#dash).

## Keys

The bindable actions, with their default keys and the addresses of their values, are in [input.md](input.md#the-games-controls). The UI uses three of them: `SYST_ESCAPE` (no key: Esc is asked for by itself), `SYST_ENTER` (Enter) and `SYST_SPACE` (space).

The values of the five `SYST_…` actions are at `0x6F7B60` on, as `float`: `ESCAPE`, `ENTER`, `SPACE`, `INSTANTREPLAY`, `VRRESET`. They are read again each time the UI asks for keys, so writing there has no lasting effect (inferred).

## Layouts in memory

**Menu**, 664 bytes; pointers at `0x96D5D0` (50): `+0` file name, `+264` 50 panel pointers.

**Panel**, 968 bytes:

| Offset | Field |
| ------ | ----- |
| `+0` | Menu |
| `+8` | Name |
| `+64` | 100 widget pointers |
| `+864` | In its update; events are then queued |
| `+868` | Number of queued events, up to 5 |
| `+872` | Queue, 16 bytes each: widget, event, value |
| `+952` | Callback |
| `+960` | Inactive (a modal panel is above) |
| `+964` | Loaded |

**Widget**, 152 bytes:

| Offset | Field |
| ------ | ----- |
| `+0` | Handle of its panel |
| `+4` | Name (52 bytes) |
| `+56` | Type, `1`–`12` |
| `+60` | Hidden |
| `+64` | Disabled |
| `+68` | Under the mouse |
| `+72` | Tooltip key (32 bytes) |
| `+104` | Guide key (32 bytes) |
| `+136` | Data, by type |
| `+144` | Wants event 19 |

The text shown is in the data at `+472` (button), `+896` (spin) and `+108` (text), 100 bytes each.

**List data**, the start: `+0` mouse over it, `+4` selectable, `+8` rows, `+12` first row shown, `+16` has a selection, `+20` selected row, `+32` columns, `+36` column widths, `+116` column types, `+240` pointer to the cells, `+280` the three colours. `+4`, `+8`, `+16`, `+32` and `+280` observed.

**Globals:**

| Address | Type | Content |
| ------- | ---- | ------- |
| `0x96C808` | `float` | Ratio from the `.ui` file (observed); the drawing calls use `0x9770F0` (observed) |
| `0x96C80C` | text | Folder prefix, `ui\` |
| `0x96D0E4` | `int` | Current language |
| `0x96D0E8`, `0x96D0F0` | | Texts: 2104 bytes each, `+0` used, `+4` key, `+54` text |
| `0x96D0FC` | `int` | Pointer hidden (observed: `1` on track, `0` in the menus) |
| `0x96D764` | `float` | Volume of the UI sounds |
| `0x96D768` | `int` | Number of open panels (observed) |
| `0x96D76C` | 20 × 20 bytes | Open panels, bottom first: handle, visible, modal, hides, topmost (observed) |
| `0x96D910` | pointer | Open pull-down list |
| `0x96D91C`, `0x96D924`, `0x96D928` | `int` | Back, accept, third key |
| `0x96D938`, `0x96D93C` | `float` | Mouse position; copied every frame from `0x978890`, `0x978894` (observed) |
| `0x96D940`, `0x96D944` | `int` | Left, right button just pressed |
| `0x96D948`, `0x96D94C` | `int` | Left, right button held |
| `0x96D950` | `int` | Wheel |
| `0x96D958` | pointer | Widget under the mouse |

To see which menu is open, read the list at `0x96D76C` and compare with the handles in the [table](#panels), or take the name from the panel.

## Runtime check

2026-12-22, `release14`. First with the probe on the test track (`probe.ps1 start -Name ui -Track krptest`, window not minimized): engine calls and direct calls from the probe, memory read back, and screenshots.

| Tried | Result |
| ----- | ------ |
| 266, 274, 277, 268, 269 on `testing_pit` | The heading read "Hello from a script" in red, the start button "GO"; the garage button was gone and the settings button grey |
| `idd_error` loaded without a callback, text set, opened with `(1, 1)` | Box over the darkened pit; the list at `0x96D76C` showed it as modal and topmost |
| `own.mnu` from another folder, as in [An own panel](#an-own-panel) | Panel in the pit and on track, with text, checkbox, slider and list; handle `0x1001000` |
| 246 counted per frame, with the engine callback `0x16f420` on the own panel | 4 per frame with 4 panels open, 3 after closing it: one event per open panel and frame, as expected for event 5 |
| 289 and 290 in a list with `selectable 1`, then with the field set to `0` | No effect, then the cells in green and yellow |
| 296 by a text column | Order changed on screen; 284 still returned the row by its old number |
| Callbacks of the pit, HUD and pause panels called with events 6 and 9 | Settings opened, pause menu opened and closed; plugins got `RunStop` and `RunStart` |
| Text at `0x6709E0`, then `background/errorpage`, then `0x11aa10` | Error page with the text, then the pit again |

Then a second check of the claims above, with a small DLL of our own, loaded into the game through the probe. It holds the callback of an own panel with all widget types but the bitmap, logs each event, and draws in events 5 and 19. For the mouse and keys it wrote the position and buttons at `0x978890` and `0x9788A0` and the typed characters at `0x978668`, and ran the UI update `0x262100` once more.

| Tried | Result |
| ----- | ------ |
| Own function as callback | Called with events 1 to 5; the name was NULL |
| Clicks on tab, radio button, checkbox, spin, slider, list and button; choosing in the pull-down list; typing and Enter in the edit box | The events and values of the [table](#events) |
| All drawing calls but 234, in event 5 of the topmost panel | Drawn, but beneath the widgets of the pit menu |
| The same with the UI ratio at `0x9770F0` set to 4:3 | 189, 243 and 245 stayed at the window's edge, the others moved with the menu |
| 264, then a rectangle in event 19 | On top of the own panel |
| 294, 285, 286, 287, 296, 295 | Rows moved up with their number; descending by number, a click on the first row gave the row with the highest number at once |
| Box above the own panel with `(1, 1)`, then `(2, 1)` | Event 5 with value `1`; then events 4 and 3 with value `1`, and the wrong entry removed, see [Lifecycle](#lifecycle-of-a-panel) |
| Loose folder and `.pkz` with the same file name | The loose file was read, the listing was merged |

A third check, with a virtual mouse and keyboard on the track, is in [script-camera-and-panels.md](script-camera-and-panels.md#runtime-check). Events 6 to 8, values `2` and `4` of event 17, the held keys, the change to the pit, the path length and unloading in the callback were observed in that check.

Not covered: a real mouse and keyboard, events 16 and 20, guides and tooltips, `.pnt` files, loose files in the game folder, VR, and everything in multiplayer.

### HUD parts, 2026-12-23

`release14`, on the test track, with the hook's `hold_hud` and pictures of the window. A plugin drew a box in `Draw`, and a script text, a circle and a picture.

| Tried | Result |
| ----- | ------ |
| Dash hidden, shown, and released, in the chase and the cockpit view | Gone; there, also in the cockpit; as the player's option says. The box and the script's drawing stayed in every picture |
| Frame rate shown and hidden against the player's option | As asked for; the option's global never changed |
| Flags on a private server, the blue flag written into the driver's entry | Hidden with either value of `2d_flags`, back after the release |
| Names, with a label added to the game's set `0x8F6898` | Hidden and shown against either value of `hide_names` |

Not covered: the name of a real second driver, a marshal's flag (the test track has no marshals), and VR.

## Unknowns

- How an own panel feels with a real mouse and keyboard while driving. Clicks, keys and blocking the game's input worked with virtual ones, see [script-camera-and-panels.md](script-camera-and-panels.md#an-own-panel-on-the-track). Needs a person.
