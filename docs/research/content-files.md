# Content files and mods

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: static analysis of the exported pseudocode and assembly, the text files in the stock `.pkz` archives, and a [runtime check](#runtime-check-2026-12-22-release14).

How the game finds its files, how its text files are read, and what a kart, bodywork, engine, dash or paint is made of. Addresses are RVAs. "Inferred" marks a meaning that no code or check confirms directly, "observed" marks what the runtime check showed. Track files have their own page: [track-files.md](track-files.md).

## What a script can do with it

- **Read any game file**, also inside a `.pkz`, with engine calls 44–48 (parameter files) and 38–40 (INI files), and list folders with 763–765. No unpacking needed. See [Engine calls](#engine-calls).
- **Read the content lists in memory**: every installed kart, bodywork, engine, dash and paint with its name, category, folder and checksums. See [Lists in memory](#lists-in-memory).
- **Ship content**: a kart, dash or paint placed in the mods folder before the game starts shows up in the menus. The lists are built once, at game start. See [Adding content](#adding-content).
- **Tell whether a kart is modded**: its entry holds the base folder it came from, empty for stock.
- **Predict a mismatch** when joining a server: compare the checksums in the lists. See [Matching between players](#matching-between-players).

Three traps:

- A script must close every parameter file it opens (call 48). Only 10 can be open at once in the whole game (observed); if they leak, the game itself can no longer open any.
- A missing key reads as `0` in a parameter file, but leaves the output untouched in an INI file (observed for the INI case).
- Engine calls belong on the game's main thread; the readers use fixed global tables without a lock.

## Where files come from

### Base folders

| Folder | Address (`char[260]`) | Engine call | Set by |
| ------ | --------------------- | ----------- | ------ |
| Game folder | | | The working directory: stock paths are relative |
| User data | `0x66D200` | 0 | `Documents\PiBoSo\Kart Racing Pro\` |
| Mods | `0x66D304` | 1 | `[mods] folder` |
| Cache | `0x66D408` | 2 | `[cache] folder` |

`0x11d400` reads the two settings from `global.ini` in the user data folder, and if the key is missing there, from `kart.ini` in the game folder:

| `folder` | Mods | Cache |
| -------- | ---- | ----- |
| Empty (stock `kart.ini`) | `<user data>\mods\` | `<user data>\cache\` |
| A path | That path; `/` is added at the end (`0x37ce0`) | The same |
| Key in neither file | Empty string: the second pass reads the game folder again, so there are no mods | `cache\` in the game folder |

Calls 1 and 2 always return the default folders. A script that wants the folder in use should read `0x66D304` and `0x66D408`.

Other `[cache]` keys, `global.ini` only:

| Key | Default | Does |
| --- | ------- | ---- |
| `textures` | `1` | Keeps processed textures in `cache\textures\` (engine call 68) |
| `models` | `1` | Keeps loaded kart models in memory instead of freeing them (`0x66D50C`, read by `0x31320` and `0x8e570`; inferred from what they skip) |

### How a path is opened

Every reader goes through `0x1bc200`:

1. `\` becomes `/`.
2. The file cache: the last 3 files read stay in memory (size set by `0x1bbe70(3)` at start, count `0x622980`, observed `3`). A cached loose file is only used while its write time is unchanged. A cached archive member is not checked again.
3. A loose file at that path.
4. Archives, found by walking the path up (`0x1bbfd0`). For `mods/karts/x/x.ini` these are, in order: `mods/karts/x.pkz` with member `x/x.ini`, then `mods/karts.pkz` with member `karts/x/x.ini`, then `mods.pkz` with member `mods/karts/x/x.ini`.

So a loose file beats an archive, and the archive nearest to the file beats one further up. A file that is missing from the loose folder is still taken from the archive beside it: folder and archive are merged file by file (observed). The whole file is loaded into memory.

There is no priority between mods and stock at this level: the game asks for a path in one or the other. Which one wins is decided by the [lists](#content-lists).

### `.pkz` archives

A `.pkz` is a zip file, read by `0x1bec30`:

| Rule | Detail |
| ---- | ------ |
| Name | The archive is named after the folder inside it: `krpx.pkz` holds `krpx/…` |
| Methods | Stored (0) and deflate (8) |
| Comment | None: the end record must be the last 22 bytes. An archive with a comment is ignored (observed) |
| Member names | With `/`, compared without case (observed) |
| Empty members | A member of 0 bytes counts as missing (observed) |
| CRC | Checked |

An archive whose name differs from its folder is half visible: the folder is listed, but none of its files open, so the item does not appear (observed).

The loader also supports protected (encrypted) files and archives, some tied to a user id that the game hands over with call 766. How they work is not described here.

### Listing

Calls 763–765 list a folder. First come the loose entries, then (only for `/`) the top folder inside each `.pkz` in that folder, then matching members of archives further up. A name that was already returned is skipped, without regard to case.

## Engine calls

All of these return `0` on success and `1` on failure, unless noted. Call them through the engine dispatcher `0x16fd90` ([game-state.md](game-state.md)).

### Files and folders

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 0, 1, 2 | `0x1ab5b0`, `0x1ab5e0`, `0x1ab660` | `(out path)` | User data, default mods and default cache folder, with `\` at the end (observed) |
| 23–27 | thunks | | `mkdir`, `rmdir`, `remove`, `rename`, `access` |
| 28 | `0x1a8cd0` | `(from, to)` | Copies a loose file |
| 763 | `0x1bd4c0` | `(out int handle, folder, ext, out entry)` | First entry. `ext` without a dot (`cfg`), or `/` for folders. `1` if there is none (observed) |
| 764 | `0x1bdb30` | `(handle, out entry)` | Next entry, `1` at the end (observed) |
| 765 | `0x1bdba0` | `(handle)` | Closes the listing. Needed after every successful 763 |
| 762 | `0x1bdc20` | `(names, int checksums[])` | Limits which archives may be used to a list with checksums. The game module never calls it, so nothing is limited in Kart Racing Pro. The command line option `-restrictlog <file>` names a file for a dump of that list |
| 766 | `0x1bdef0` | `(16-byte user id, int)` | Sets the user id for protected files |

A listing entry is 264 bytes: the name (`char[260]`), then an `int` time at `0x104`. Bytes after the name's end are leftovers, not zeros (observed).

### INI files

| Id | Engine function | Arguments |
| -- | --------------- | --------- |
| 38 | `0x2e7d80` | `(file, section, key, out text, int size)` |
| 39 | `0x2e80e0` | `(file, section, key, out int)` |
| 40 | `0x2e8030` | `(file, section, key, out float)` |
| 41 | `0x2e8150` | `(file, section, key, text)` |
| 42 | `0x2e8770` | `(file, section, key, int)` |
| 43 | `0x2e87f0` | `(file, section, key, double)` |

41–43 rewrite the whole file, and only a loose one. They add a missing section or key, drop lines that are only a comment, and move comments behind a value to column 60.

### Parameter files

| Id | Engine function | Arguments |
| -- | --------------- | --------- |
| 44 | `0x1bb2d0` | `(out int handle, file)`; handles are `1`–`10` |
| 45 | `0x1bb790` | `(handle, out text, key format, …)`; no size, so pass a large buffer (lines go up to 1,023 characters) |
| 46 | `0x1bb940` | `(handle, out int, key format, …)` |
| 47 | `0x1bbb90` | `(handle, out float, key format, …)` |
| 48 | `0x1bbc80` | `(handle)`: closes the file |

The key is a `printf` format, so a `%` in it needs doubling. The engine also reads comma lists of `int` (`0x1bb9c0`) and `float` (`0x1bbc10`), but no engine call reaches those; read the text with 45 and split it.

### Report writers

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 49 | `0x16d2b0` | `(out int report, file, title)` | Starts an HTML page; up to 10 at once |
| 50 | `0x16ca60` | `(report, int font size %, int flags, format, …)` | Paragraph; flag bit 0 is bold |
| 51 | `0x16cb10` | `(report)` | Line break |
| 52 | `0x16cb70` | `(out int table, report, int columns, int widths[], int aligns[], int head size %, int body size %, int border)` | Table. Align `0` left, `1` center, `2` right. Border `0` none, `1` top and bottom, `2` top, `3` bottom, `4` all around |
| 53 | `0x16ce30` | `(report, table, int row, int column, int bold, text)` | Sets a cell; row `-1` is the heading |
| 54 | `0x16cd80` | `(report, table, text, int size %, int align)` | Caption |
| 55 | `0x16d410` | `(report)` | Writes the page and closes it |
| 56 | `0x1aba60` | `(file)` | Starts an XML file (`<PiBoSoXML version="1.0">`, ISO-8859-1); one at a time |
| 57 | `0x1abce0` | `(tag, attribute)` | Opens a tag. `attribute` is `name,value`, or empty |
| 58 | `0x1abde0` | `(tag)` | Closes a tag |
| 59 | `0x1abe40` | `(tag, attribute, pairs)` | Writes a tag with one child per pair in `name,value,name,value`. An empty `tag` writes only the children |
| 60 | `0x1abf70` | `()` | Ends the file |

A name or value with a comma in it goes in double quotes (`0x1abb20`).

### Other calls from 0 to 61

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 3 | `0x1a8be0` | `(name, out text)` | Value of a `-set <name> <value>` option, `1` if it was not given (observed). At most 5 names |
| 4 | `0x1a8730` | `(out text)` | Address or URL given with `-directconnect`, `-connect` or `-connect2` |
| 5 | `0x1a8c70` | `()` | Adds 1 to a counter (`0x62209C`); its reader was not looked up |
| 6 | `0x1a7d90` | `(out text)` | Copies the text at `0x66BE80`; meaning not known |
| 9 | `0x1a38f0` | `(out 9 bytes)` | Steam user id in 8 bytes, then `0xFF` (inferred) |
| 10 | `0x1a3ee0` | `(out text)` | Steam nickname (inferred: the game uses it as the default nickname) |
| 11 | `0x1a3a90` | `(out data, out int size)` | Asks Steam for a block of data and blocks until it arrives (inferred: a ticket) |
| 12 | `0x1a7ae0` | `(text)` | Line in the dedicated server's window (inferred) |
| 13 | `0x1a7cb0` | `(file)` | Opens a text file for writing in place of the current one; `""` only closes it (inferred: the server's log) |
| 16 | `0x1a9e70` | `(int on, int lag, int quality, font file)` | Netcode debugging, from `[debug] netcode`, `netlag`, `netquality` in `global.ini` |
| 17, 18 | `0x2ca1f0`, `0x2ca1b0` | | Random `double` 0…1, random `int` |
| 19 | `0x1a9670` | `(font file)` | Loads a font for the engine's own text; the game passes `misc\misc.fnt` |
| 20, 21, 22 | `0x1a9d70`, `0x1a9db0`, `0x1a9df0` | `(int on, int)` | Three switches with a value each; meaning not known |
| 29, 30 | `0x1a8c90`, `0x1a7860` | `(folder)` | Screenshot, high resolution screenshot |
| 31 | `0x1a7a20` | `(text)` | Copies text to the clipboard |
| 32–34 | `0x1ab210`, `0x1ab260`, `0x1ab340` | | Current time, and date and clock from it |
| 35 | `0x1a7ac0` | `()` | Quits |
| 36 | `0x197eb0` | `(out text, ?, out int)` | Gives an empty text and `0` |
| 61 | `0x1ab070` | 7 `int`s | Window settings from the profile (`0x66DDF4`–`0x66DE0C`) |

7, 8 and 15 have no wrapper in the game module. 14 and 37 were not read.

### Controller bindings (734–761)

A binding is one control, such as the throttle, with a handle `1`–`200` (table `0x9797C0`, 336 bytes each).

| Id | Engine function | Arguments | Does |
| -- | --------------- | --------- | ---- |
| 734, 735 | `0x2eee30`, `0x2eef10` | `(handle, 184 bytes)` | Reads, sets the assigned axis, button or key |
| 736 | `0x2efc70` | `(handle, handle)` | `0` if two bindings share an input |
| 737, 738 | `0x2f0560`, `0x2f0970` | `(file)` | Loads, saves all bindings (`controls.txt` of the profile) |
| 739 | `0x2ee790` | `(to, from)` | Copies a binding |
| 740 | `0x2ee9a0` | `(handle)` | Clears a binding |
| 741, 742 | `0x2eea20`, `0x2ee9d0` | `(handle, 4 values)` | Sets, reads four values stored together |
| 743, 744 | `0x2f0c10`, `0x2f0ca0` | | No wrapper in the game module |
| 745/746, 747/748, 749/750 | `0x2eeb10` … `0x2eeba0` | `(handle, value)` | Set, read one value each |
| 751, 752 | `0x2eeab0`, `0x2eea70` | `(handle, 3 values)` | Sets, reads three values |
| 753 | `0x2f0fb0` | `(handle, out float)` | Current value of the control |
| 754 | `0x2f0f60` | `(handle, 3 values)` | Stores three values and a flag |
| 755 | `0x2edbf0` | `(folder, …)` | Loads the profiles `controllers\*.cfg` |
| 756, 757 | `0x2edec0`, `0x2eded0` | `(out int)`, `(index, out text)` | Number of profiles, name of one |
| 758, 759 | `0x2edf20`, `0x2ee1f0` | `(index, handles, int count, …)` | Applies a profile; `0` if the bindings still equal it |
| 760, 761 | `0x2ecbc0`, `0x2ee150` | `(name, int is float)`, `(index, out values)` | Registers an extra profile value (at most 10), reads the values of a profile |

## Text formats

Two formats are in use, told apart by the reader and not by the extension: `.ini` files are INI files, everything else (`.cfg`, `.geom`, `.engn`, `.tyre`, `.scl`, `.hrc`) is a parameter file.

| | INI file | Parameter file |
| - | -------- | -------------- |
| Group | `[section]` | Name on a line, then `{` and `}` each alone on a line; may be nested |
| Address | section and key | `a/b/key` |
| Value | `key=value` | `key = value`; lists with commas |
| Comment | `;` to the end of the line | The same |
| Case | Ignored in names (observed) | The same (observed) |
| Line length | 299 | 1,023; path parts up to 100 |
| Key twice | First one wins (observed) | The same (observed) |
| Section twice | Only the first is searched (observed) | The blocks are searched in order |
| Key without a value | Empty text, returns `0` (observed) | The same (observed) |
| Missing key | Returns `1`, output untouched (observed) | Returns `1`, output set to `0` or `""` (observed) |

Numbers are read with `atoi` and `atof`: a dot as the decimal point, and text that is no number gives `0`.

A `{` on the same line as the name does not open a block: the keys below it then count as keys of the level above, without an error (observed).

Settings that the player can change are a range and an index: `…Range = min, step, max` and `…Setting = n`. The number of steps is `(max − min) / step` (`0x1e9490`).

## Content lists

### How a list is built

`0x11d400` builds one list per kind at game start; the dedicated server does it in `0x37dd0` for tracks and physics parts only. Each list is built in two passes, first from the game folder, then from the mods folder. **An item from the mods folder with the id of a stock item replaces the stock entry** (read, not checked at runtime).

- The id is the folder name, or for paints the file name without `.pnt`. It must be shorter than 32 characters; longer ones are skipped. Ids ignore case.
- An item whose `.ini` lacks a required key is skipped without a message (observed for karts). The columns below list these keys.
- Lists are sorted by the displayed name (observed for karts).

| Kind | Folder | File | Required | Optional |
| ---- | ------ | ---- | -------- | -------- |
| Kart | `karts\<id>` | `<id>.ini`, and `gfx.cfg` must open | `[data]` `code`, `cat`, `bodywork_type`, `intake_type`, `driver_type`; `[info]` `name`, `short_name`; `[race]` `length` | See [below](#kart) |
| Bodywork | `bodyworks\kits\<id>` | `<id>.ini` | `[data]` `type`, `paint`, `code`; `[info]` `name` | `[info]` `version` |
| Intake | `intakes\<id>` | `<id>.ini` | `[data]` `type`, `code`; `[info]` `name` | |
| Helmet | `driver\helmets\<id>` | `<id>.ini` | `[data]` `driver_type`, `code`; `[info]` `name` | |
| Name font | `driver\fonts\<id>` | `<id>.ini` | `[data]` `code`; `[info]` `name` | |
| Dash | `dashes\<id>` | `<id>.ini` | `[data]` `code`; `[info]` `name` | |
| Track | `tracks\<id>` or `tracks\<group>\<id>` | `<id>.ini` | `[info]` `name`, `short_name`, `length`; `[ui]` `pic` | `[info]` `altitude`; `[ui]` `pic_info`, `author`, `location`; `[paint]` `testing`, `race` |
| Track layout | `<track>\<layout>` | `<layout>.ini` | `name`, `short_name`, `length` | `pic` |
| Chassis, engine, tyres, fuel tank, seat | `chassis`, `engines`, `tyres`, `fueltanks`, `seats` | none | Every folder is listed | |
| Bodywork parts | `bodyworks\frontbumpers`, `sidepods`, `rearbumpers` | none | Every folder is listed | |

`code` must be there, but no use of its value was found (stock files have `0` or `1`).

### What fits together

| Rule | Function |
| ---- | -------- |
| A bodywork fits a kart if its `[data] type` equals the kart's `bodywork_type`. A bodywork that does not fit is replaced by the first that does | `0x2ac70` |
| Helmets fit through `driver_type` in the same way | `0x2d210`, `0x2d350` |
| Intakes fit through `type` and the kart's `intake_type` in the same way, when the profile is loaded and in the menus | `0x11b3c0`, `0xba590` |
| Chassis, engine, tyres and driver are fixed by the kart's own files | |
| Dash, name font and suit fit every kart | |

### Categories

`cat` in the kart's `.ini` holds up to 3 categories, separated by `/` (`KF1`, or `KF1/MyClass`). There is no separate list of categories: a new name creates a new one (observed). The category list at `0x6F7B78` (count `0x8E8BA8`) has 36 bytes per entry: the name and, at `0x20`, `rolling_start` of the first kart that named it.

A server allows a kart (`0x153e0`) if one of its categories or its id is in the event's lists. Both are `/`-separated texts; if both are empty, every kart is allowed.

### Paints

| Paint of | Folder, in the game or the mods folder |
| -------- | -------------------------------------- |
| Kart | `karts\<kart id>\paints\` |
| Bodywork | `bodyworks\paints\<[data] paint of the bodywork>\` |
| Intake | `intakes\<id>\paints\` |
| Helmet | `driver\helmets\<id>\paints\` |
| Suit | `driver\paints\` |
| Dash | `dashes\<id>\paints\` |

- The mods folder is searched for every listed item, so a paint for a stock kart is one file: `mods\karts\c_kf1\paints\mypaint.pnt`.
- Kart paints and paints of the bodywork share one list. Ids of the latter start with `*`, as in `default=*Official`.
- The displayed name is stored inside the `.pnt` (engine call 152). It is cached with the file time in `cache\paints\…\<id>.ini`. An unreadable file is named `!corrupted_file`. Equal names get ` (2)`, ` (3)`.
- A paint id that is not installed is no error: the model keeps its own textures (`0x5cf60`, `0x64380`).

### Lists in memory

Each list is an array of fixed-size entries starting with the id. The pointer moves when the list grows, so read it again after a game start.

| List | Pointer | Entry size | Count | Lookup by id |
| ---- | ------- | ---------- | ----- | ------------ |
| Karts | `0x6F7B98` | 7,508 | `0x8F6468` | `0x15220(out index, id)` |
| Bodyworks | `0x8F1580` | 756 | `0x8E8B80` | `0x2abf0` |
| Intakes | `0x8F68C8` | 632 | `0x8E8B70` | `0x2c3a0` |
| Helmets | `0x8E8B90` | 612 | `0x8E8B8C` | `0x2d190` |
| Name fonts | `0x8F68B8` | 392 | `0x950164` | `0x2e5e0` |
| Dashes | `0x950140` | 412 | `0x8F1568` | `0x2ec30` |
| Chassis | `0x8F6460` | 4,032 | `0x950168` | `0x2f6c0` |
| Engines | `0x8FD0E0` | 4,372 | `0x8F6448` | `0x303e0` |
| Tyres | `0x8F6868` | 1,500 | `0x95018C` | `0x30730` |
| Fuel tanks | `0x6F7CC0` | 304 | `0x6F7BA8` | `0x2fa30` |
| Seats | `0x8FD0C0` | 304 | `0x6F7BAC` | `0x2fda0` |
| Tracks | `0x950158` | 1,204 | `0x8F1554` | `0x13aa0(out index, id, layout)` |
| Kart and bodywork paints | `0x8F1578` | 396 | `0x950148` | |
| Intake paints | `0x950178` | 396 | `0x8E8B88` | |
| Helmet paints | `0x951078` | 396 | `0x8F6874` | |
| Suit paints | `0x8E8BB8` | 396 | `0x6F7B88` | |
| Dash paints | `0x8F6440` | 396 | `0x8F1564` | |

The lookups return `0` when found. A paint entry holds the index of its owner (`int`, `0x0`), the id (`0x4`), the name (`0x24`) and the base folder (`0x88`).

Kart entry. The fields were observed with the expected values, except those marked "read":

| Offset | Type | Field |
| ------ | ---- | ----- |
| `0x0` | `char[32]` | id |
| `0x20` | `int` | number of categories |
| `0x24` | `char[32][3]` | categories |
| `0x84` | `int` | rolling start |
| `0x88` | text | name |
| `0xC8` | text | short name (read) |
| `0xE8`, `0x1EC`, `0x2F0` | text | garage picture, logo, manufacturer (read) |
| `0x354` | text | default paint (read) |
| `0x374`, `0x3D8`, `0x43C` | text | bodywork type, intake type, driver type |
| `0x4A0` | text | engine text (read) |
| `0x504` | `int` | drive type |
| `0x508` | `int` | rpm limiter |
| `0x50C` | `float` | maximum power (read) |
| `0x510` | `int` | gears (read) |
| `0x514` | `float` | weight |
| `0x518` | text | author |
| `0x57C` | `int` | version, `major << 8 \| minor` |
| `0x580` | `int[6]` | checksums: total, own part, chassis, engine, tyres, driver |
| `0x598` | `int` | race length |
| `0x59C` | text | base folder: empty for stock, the mods folder for a mod |
| `0x6A0` | `int` | `code` |
| `0x840` | `int` | use count (read) |

## Definition files

These hold the physics. The engine reads them (call 479 for a drivable kart, 535–547 for preloading), and the checksums cover them. A missing key is `0` unless noted.

**The `id` inside every file must equal the id by which it is named**, or the kart does not load (`0x1cd900` and the part loaders below):

| File | Must match |
| ---- | ---------- |
| `chassis\<id>\<id>.cfg` and its `.geom` | `chassis/id` of the kart |
| `engines\<id>\<id>.cfg` (`engine/id`) and its curves file | `engine/id` of the kart |
| `tyres\<id>\<id>.cfg` | `tyres/id` of the kart |
| `bodyworks\kits\<id>\<id>.cfg` (`type`) | `bodywork/type` of the kart |
| `driver\<id>.cfg` | `driver/id` of the kart |
| Front bumper, sidepods, rear bumper `.cfg` and `.geom` | the id in the bodywork's `.cfg` |

`driver\<id>.cfg` is always taken from the game folder, so a mod cannot add a driver class; use `senior`, `junior` or `cadet`.

### Kart

`<id>.ini` describes the kart for the menus. Optional keys:

| Section | Key | Default | |
| ------- | --- | ------- | - |
| `[race]` or `[data]` | `rolling_start` | `1` | `[race]` wins |
| `[info]` | `engine`, `author` | empty | Shown |
| `[info]` | `rpm_limiter`, `max_power`, `gears`, `weight` | `0` | Shown only; the physics is in the `.cfg` |
| `[info]` | `version` | `0` | `major * 256 + minor` |
| `[ui]` | `garage_pic`, `logo`, `manufacturer` | empty | |
| `[paint]` | `default` | empty | Paint id, `*` in front for one of the bodywork |
| `[cockpit]` | `ff_scale` | `1` | Factor on the force feedback in the cockpit (inferred from the name; read by `0x250c0`) |

`<id>.cfg` (`0x1cd900`):

| Key | |
| --- | - |
| `type` | Must be `kart` |
| `id` | |
| `minimummass` | |
| `chassis/id`, `engine/id`, `tyres/id`, `driver/id`, `bodywork/type` | The parts |
| `chassis/ballast/` `density`, `height`, `ratio`, `pos` | |
| `airchoking` | |
| `tyresettype0`–`5` `/` `id`, `name`, `numsets` | Tyre compounds offered; the list ends at the first gap |
| `tyresettypesetting` | Compound at the start |
| `AutoIdle/` `MinRPM`, `MaxRPM`, `Throttle` | |
| `AutoClutch/` `MinRPM`, `MaxRPM` | |
| `ShiftHelp/` `LiftThrottle`, `LiftTime`, `DeClutchTime`, `ReClutchTime` | |
| `BatteryPack/` `Capacity`, `Mass`, `Pos`, `InertiaBox` + `0`–`1` | Only if the engine is electric |

`gfx.cfg`:

| Key | |
| --- | - |
| `chassis`, `engine`, `tyres` | Ids whose models are shown. Separate from the ids in the `.cfg` |
| `driver` | File in `driver\`: `driver.cfg` or `driver_mini.cfg` |
| `plate/color/` `red`, `green`, `blue` | Number plate |
| `drivetype` | `0`, `1`: direct or clutch, the dash uses `gfx_c.cfg`; `2`: gearbox, `gfx_s.cfg` |
| `rpmmax`, `rpmshift`, `templow`, `temphigh` | Reference values for the [dash](#dash) |

`hud.cfg`: `type` (`shifter` picks the dash's `hud_s.cfg`, anything else `hud_c.cfg`), `rpm/max`, `gear/switch` (rpm).

`sfx.cfg`: `engine` (id whose sounds are used), `tyres` (file in `effects\sounds\sets\`), `brakes/` `scl` (file in `effects\sounds\`), `min_distance`, `max_rps`, `rear_pos/x`, `y`, `z`, `front` (`1`: front brakes sound as well).

`cameras.cfg`: `center/x`, `y`, `z`, `size/x`, `y`, `z`, and `cameraN/` `name`, `position` (3 numbers), `rotation` (2 numbers), `fov`.

### Chassis

`<id>.cfg` (`0x1cc380`):

| Group | Keys |
| ----- | ---- |
| Top | `type`, `id`, `geom` (file), `brakingSystem` |
| `FuelTank` | `CapacityRange`, `CapacitySetting`, `Length`, `Width` |
| `rearaxle` | `axletype0`–`19` `/` `diameter`, `stiffness` (name), `K`, `damping`; `axletypesetting`, `inertia`, `brake/PressureToTorque` |
| `toein` | `range`, `setting` |
| `spindle0`, `spindle1` | `camber/range`, `camber/setting`, `caster/range`, `caster/setting`, `SpindleLength`, `KingpinInclination`, `CasterOffset` |
| `wheel0`–`wheel3` | `Friction`, `brake/PressureToTorque` |
| `brake` | `bias/range`, `bias/setting`, `DriverMaxForce`, `Deadzone`, `MasterCylinderDiameter`, `leverage0`–`2` `/` `name`, `ratio`, `leveragesetting` |
| `frontbrakes` | `DriverMaxForce`, `Deadzone`, `leverageratio`, `MasterCylinderDiameter` |
| `spacers0`–`1`, `rideheight0`–`1` | `range`, `setting` |
| `steer` | `ratio0`–`3` `/` `name`, `dist`, `lat`, `maxsteer`; `ratiosetting`; `ackermann0`–`3` `/` `name`, `dist`, `lat`, `vert`; `ackermannsetting` |
| `Aero` | `Area/X`, `Y`, `Z`, `Cx`, `Cl`, `Rot/X`, `Y`, `Z` |
| `Wing` | `Valid`, `Angle/Range`, `Angle/Setting`, `AoA/` `Cd`, `Cl`, `Base`, `Critical`; `AreaLat`, `YawOffset`, `Movable`, `MoveVelocity` |
| `Chassis`, masses | `FrontMass`, `FrontInertia`, `CentralMass`, `CentralInertia`, `RearMass`, `RearInertia` |
| `Chassis`, flex | `FrontTorsionStiffness`, `FrontTorsionDamping`, `RearTorsionStiffness`, `RearTorsionDamping`, `RearAxleLeftLink`, `RearAxleRightLink`; `FrontLeft`, `FrontRight` `/` `Stiffness`, `Damping`, `FlexLength`; `RearLeft`, `RearRight` `/` `FlexLength` |
| `Chassis/FrontBar`, `MidBar`, `RearBar` | `settingN/` `settingName`, `stiffness`; `setting` |
| `Chassis/FrontHubs`, `RearHubs` | `setting0`–`9` `/` `settingName`, `stiffness`, `damping`; `setting` |
| `Chassis/FrontCrashBar`, `SidePodBars`, `RearCrashBar`, `FloorPan`, `SeatMount` | `Damping` (2 numbers), `setting` |
| `seat` | `horizontal/range`, `horizontal/setting`, `vertical/range`, `vertical/setting`, `RefDistToFrame`, `stays/setting` |

No stock chassis uses `Wing`, `MidBar`, `Aero/Rot` or `seat/stays`: the engine supports a wing that no stock kart has.

`.geom` (`0x1cb260`): `type` (must be `kart`), `id`, and positions: `chassisfront_mass`, `chassiscentral_mass`, `chassisrear_mass`, `chassisfront_joint`, `chassisrear_joint`, `steercolumn`, `steercolumn_angle`, `engine_mass`, `fuel`, `pressure_center`, `pressure_center2`, `bottom_front`, `bottom_rear`, `driver_mass`, `driver`, `driver_eyes`, `stand_link`, `tyre0`–`3` `/pos`, `wing`, `wing2`. Collision shapes are under `coll/chassis/`: `numspheres`, `sphereN/` `pos`, `radius`; `numboxes`, `boxN/` `pos`, `size`, `pitch`, `yaw`.

`gfx.cfg` (`0x5fc30`). The file describes two models: the outside one, and with the same keys under `cockpit/` the one seen from the cockpit.

| Key | |
| --- | - |
| `chassis/model/` `file`, `name` | |
| `chassis/xform/x`, `y`, `z` | |
| `chassis/steercolumn/` `name`, `axis` | Turns with the steering |
| `chassis/steer/name`, `chassis/steer/leftgrip/`, `rightgrip/` `type`, `pos/x`, `y`, `z` | Steering wheel and where the hands go |
| `chassis/spindle0`–`1` `/` `name`, `axis` | |
| `chassis/steerlink0`–`1` `/` `name`, `pos/…`, `rot/…`, `spindle/x`, `y`, `z`, `rot_x`, `rot_y`, `rot_z` | |
| `chassis/brakedisc0`–`1`, `rearbrakedisc` `/` `name`, `axis` | |
| `chassis/throttle`, `brake`, `frontbrakes`, `clutch`, `shifter` `/` `name`, `axis`, `maxrot` | Pedals and levers; `shifter` also `pos/…`, `dir/…` |
| `chassis/brakelink/` `name`, `pos/…`, `chassis/…`, `root`; `chassis/shifterlink/` `name`, `pos/…`, `engine/…` | Rods |
| `chassis/wing/` `name`, `pos/…`, `rot/…`, `link/…`, `tree/` `name`, `axis`, `factor`; `refpos` | |
| `lf_wheel`, `rf_wheel`, `lr_wheel`, `rr_wheel` `/` `model/file`, `model/name`, `rim`, `rim_blur` | Rims |
| `chassis/shadow/`, `chassis/ambientshadow/` `file`, `name` | Outside model only |
| `seat/id`, `seat/linkobj` | Seat, from `seats\` |
| `dashlinkobj`, `bodyworklinkobj`, `fueltanklinkobj`, `enginelinkobj` | Objects that the other parts are attached to |
| `driver/xform/x`, `y`, `z` | |
| `driver/throttlescale`, `driver/brakescale` | Default `0.75` and `1` |

`axis` is `x`, `y` or `z`, with `-` behind it for the other direction. Every `file` is relative to the part's own folder.

### Engine

`<id>.cfg` (`0x1cb570`):

| Group | Keys |
| ----- | ---- |
| `engine`, basics | `id`, `mass`, `inertia`, `curves` (file), `electric`, `Stall/RPM`, `Stall/Torque`, `NumLimiter`, `LimiterN`, `BreakingRPM`, `BrokenTorque`, `Ratio`, `ShiftRPM`, `MaxRPM` |
| `engine`, temperature | `OptTemperature`, `CylinderHeatTransferFactor`, `CylinderMassFactor`, `StaticCoolingFactor`, `CoolingFactor`, `HeatingFactor`, `WaterCoolingFactor`, `HeatTransferFactor`, `WaterMassFactor`, `Thermostat`, `ThermostatMin`, `ThermostatMax`, `RadiatorRange`, `RadiatorSetting`, `TemperatureAlarm/min`, `TemperatureAlarm/max` |
| `engine/Clutch` | `MaxTorque`, `Mapping`, `DeadZone`, `Centrifugal`, `MinRPM`, `MaxRPM`. The engine has a clutch if `MaxTorque` is there |
| `engine/Starter` | `torque`, `maxRPM`. The engine has a starter if `torque` is there |
| `engine`, not electric | `IdleRange`, `IdleSetting`, `IdleElectronic`, `IdleRPM` or `IdleMinRPM` and `IdleMaxRPM`, `FuelRatio`, `IntakeScale`, `CarburetorRange`, `CarburetorSetting`, `RefCarburation` |
| `Gearbox` | `NumGears`, `RatioN` (2 whole numbers), `GearN`, `UpShiftTime`, `DownShiftTime`, `DisengageTime`, `DisengageMaxTorque`, `EngageTime`, `EngageMaxSpeedDiff`, `SyncroDamageFactor`, `autoshift/gearN/` `down`, `up` |
| `Driveline` | `FirstAxisInertia`, `SecondAxisInertia`, `FSprocket/gearN`, `FSprocketSetting`, `RSprocket/gearN`, `RSprocketSetting`, `efficiency` |

Stock files also have `driveline/FirstAxisFriction` and `SecondAxisFriction`, which this loader does not read.

The curves file (`.engn`): `id`, `torque/numpoints`, `torque/pointN`, `brake/numpoints`, `brake/pointN`.

`gfx.cfg` (`0x5d300`, `0x74730`): `engine/model/` `file`, `name`; `engine/shadow/` `file`, `name`; `engine/rearsprocket/` `name`, `axis`; `engine/chain/` `texture`, `axis` (`u`, `u-`, `v`, `v-`), `ratio`; `engine/intakelinkobj`; `radiator/` `name`, `pos/…`, `dir/…`, `cover/` `name` or `texture`, `axis`, `ratio` or `maxrot`; `exhaust/` `num_pipes`, `pipeN/pos/…`, `pipeN/dir/…`, `smoke/top_rpm`, `smoke/max_rpm`. There is room for 2 pipes (inferred from the layout of the kart object).

`sfx.cfg` (`0x56ae0`, `0x51460`):

| Key | |
| --- | - |
| `engine/` `scl`, `min_distance`, `rolloff_factor`, `pos/x`, `y`, `z`, `max_rpm`, `blend_exp`, `limiter/wav`, `limiter/volume`, `idlethrottle` | Files relative to the engine's folder |
| `transmission/` the same keys but the limiter, and `torque/min`, `torque/max` | Files in `effects\sounds\` |
| `gearbox/` `wav`, `out`, `min_distance`, `pos/…` | Files in `effects\sounds\` |
| `starter/` `wav`, `min_distance`, `pos/…` | The same |

A sound layer file (`.scl`, `0x500d0`) has `layerN/numsamples` and `layerN/sampleM/` `wav`, `numpoints`, `pointK/value`, `pointK/volume`, `minpitch`, `maxpitch`.

### Tyres

`<id>.cfg` (`0x1cd3a0`): `id`, `tyresettype0`–`5` `/` `id`, `tyre0`–`19` `/` `id`, `params` (a `.tyre` file); `wheel0`–`3` `/tyre`. Only compounds that the kart's `.cfg` names are loaded.

A `.tyre` file (`0x2224d0`) holds the tyre model of one compound: size and load, the coefficients of a Magic Formula model (`p_…`, `r_…`, `q_…`, `s_…`), and `compound/` with `name`, `OptTemperature`, heating and wear factors and the grip per surface (`compound/<surface>/` `dry_grip`, `wet_grip`, `resistance_dry`, `resistance_wet`). Its 116 keys are not listed here.

`gfx.cfg`, for each of `lf_wheel`, `rf_wheel`, `lr_wheel`, `rr_wheel` (and under `cockpit/`): `model/file`, `model/name`, `side_texture`, `side_frame/compound0`–`9`, `tyre_texture`, `tyre_frame/compound0`–`9` (frame of the texture for each compound), `shadow/` and `ambientshadow/` `file`, `name`.

### Bodywork

A bodywork (kit) puts together a front bumper, sidepods and a rear bumper.

| File | Keys |
| ---- | ---- |
| Kit `<id>.ini` | `[data] type`, `[data] paint` (folder under `bodyworks\paints\`), `[data] code`, `[info] name`, `[info] version` |
| Kit `<id>.cfg` | `type`, `id`, `frontbumper/id`, `sidepods/id`, `rearbumper/id` |
| Kit `gfx.cfg` | `frontbumper`, `sidepods`, `rearbumper`, `fueltank`: ids of the models |
| Part `<id>.cfg` | `id`, `geom`, `detachable/numparts`, `detachable/partN/` `name`, `mass`, `inertiabox`, `scracth_speed` (spelled like this), `damage0`–`2` `/force`, `break_force` |
| Part `.geom` | `id`, `detachable/numparts`, `partN/` `name`, `joint`, `mass_pos`; `coll/<part name>/` with the shapes of the chassis `.geom` |
| Part `gfx.cfg` (`0x5bf30`, also under `cockpit/`) | `bodywork/model/` `file`, `name`; `bodywork/plate/` `texture`, `font`, `spacing`, `fontstring`, `posx`, `posy`; `bodywork/shadow/`, `ambientshadow/` `file`, `name`; `bodywork/detach/part0`–`9` `/` `name`, `obj0`–`3` |

A part can only break off if `break_force` is there.

### Seat, fuel tank, intake

`gfx.cfg` only, all also under `cockpit/`:

| Part | Keys |
| ---- | ---- |
| Seat (`0x5cca0`), fuel tank (`0x5c9d0`) | `model/file`, `shadow/file`, `shadow/name` |
| Intake (`0x5dee0`) | `intake/model/file`, `intake/name`, `intake/pos/…`, `intake/dir/…`, `intake/shadow/` `file`, `name` |

They have no physics and are not part of the checksums.

### Driver, helmet, name font

`driver\senior.cfg`, `junior.cfg`, `cadet.cfg` hold the physics: `id`, `mass`, `inertiabox`.

`driver\driver.cfg` and `driver_mini.cfg` hold the model (`0x5e500`, `0x116c60`; first group also under `cockpit/`):

| Key | |
| --- | - |
| `model/file`, `shadow/file`, `helmetlinkobj` | |
| `suit/texture`, `suit/name/texture` | Textures for the suit paint and the name. The loader asks for `suit` instead of `suit/texture`, so the first one in the stock files seems to have no effect |
| `anim`, `anim2`, `anim3`, … | Animation files, until the first gap |
| `steer_rot` | |
| `lefthand/`, `righthand/` `refobj`, `pos/…`, `endeffector`, `root` | Hands that follow the steering wheel |
| `anim_stand`, `stand_animN/` `name`, `length`, `loop`, `transitionM` | Driver standing in the menus |

The animations are found by name: `steer`, `tuck`, `frontbrakesreleased`, `frontbrakespressed`, `clutchreleased`, `clutchpressed`, `head`, `lookleft`, `lookright`, `throttle`, `brake`, `shiftblend`, `shiftupleft`, `shiftupright`, `shiftdownleft`, `shiftdownright`, `raisearm`, `complaint`, `win`, `angry`, `thumbsup`, `tearoff`, `airchoke`, `radiatorblend`, `radiatorarmcover`.

| File | Keys |
| ---- | ---- |
| Helmet `gfx.cfg` | `model`, `visor` (texture), `shadow`; also under `cockpit/` |
| Name font `gfx.cfg` (`0x5f800`) | `name/` `font` (image), `fontstring`, `spacing`, `posx`, `posy`. Up to 8 letters are centred; characters missing from `fontstring` leave a gap |

## Dash

| File | For |
| ---- | --- |
| `<id>.ini` | The list |
| `display.cfg` | Screens and timing, shared by both displays |
| `gfx_c.cfg`, `gfx_s.cfg` | The dash on the kart, for direct and clutch karts, and for gearbox karts |
| `hud\hud_c.cfg`, `hud\hud_s.cfg` | The same dash as an overlay on the screen |

`display.cfg` (`0x250c0`):

| Key | |
| --- | - |
| `num_screens` | Screens the driver can switch through |
| `newlap_screen`, `newsplit_screen` | `0`: stay on the current screen. `n`: show extra screen `num_screens + n − 1` after a lap or a split |
| `newlap_screentimer`, `newsplit_screentimer` | How long the lap or split data stays, in ms; `0`: no limit |
| `refresh` | The values change only every so many ms; `0`: every frame |

The chosen screen is saved per kart in `profiles\<profile>\cockpit\<kart id>.ini`, section = dash id, key `screen`.

### Screens and channels

Screens are `screen0`–`screen4`, and the list ends at the first without `enable = 1`. The prefix is `lcd/screenN/` in the `gfx` files (`0x57890`) and `screenN/` in the `hud` files (`0x21490`).

`enable` of a channel picks its form (`0x59220` for the dash, `0x22ea0` for the overlay):

| Channel | `enable` | Shows |
| ------- | -------- | ----- |
| `rpm` | `1` | rpm, rounded down to a multiple of `rpm/resolution` |
| `rpm`, `minrpm`, `maxrpm` | `1`, `2`, `3` | As a whole number; in thousands with one, with two decimals |
| `gear` | `1` | Gear, `N` for neutral |
| `speed` | `1`, `2` | Whole number; with one decimal below 100. km/h or mph by the player's units |
| `speed/label` | `1`, `2` | `kmh`/`mph`; `KMH`/`MPH` |
| `lap` | `1` | Lap number |
| | `2` | `L` and the number, empty before the first lap |
| | `3` | Number, empty before the first lap |
| | `4` | `BEST` if the last lap was the best, else as `3` |
| `lastlap` | `1` | Last lap time |
| | `2` | The gap at the split while a split is shown, else as `1` |
| | `3` | As `1`, but `0` during the first lap |
| `bestlap` | `1` | Best lap time. **Only on the dash, the overlay draws nothing** |
| | `2` | Gap of the last lap to the best, or `BEST` |
| | `3` | `BEST` if the last lap was the best |
| `lapdiff` | `1` | Gap at the split, else the gap of the last lap, from the second lap on |
| `lappos` | `1` | Rank of the last lap among the player's own laps, or of the split |
| `temp`, `mintemp`, `maxtemp` | `1`, `2` | Engine temperature: whole number; with one decimal below 100. °C or °F |
| `temp/label`, `mintemp/label`, `maxtemp/label` | `1`, `2` | Unit, in two spellings |

The minimum and maximum values are those of the last completed lap (`0x254e0`). Other names are ignored: **there are no channels for fuel, tyre temperature, throttle or anything else**, and a script cannot add one through the files.

How a channel is drawn:

| Dash (`gfx`, `0x574c0`) | Overlay (`hud`, `0x21100`) |
| ----------------------- | -------------------------- |
| `font` (image with one frame per character), `fontstring` (the characters in it, case matters), `spacing` | `font` (`.fnt` file), `fontSize`, `fontColor/` `alpha`, `red`, `green`, `blue` |
| `posx`, `posy`, in pixels of the display's texture | `pos/x`, `pos/y`, screen fractions for a 4:3 picture (the game corrects for the real ratio) |
| `padding`: fills up to so many characters from the left | `align` |
| `font2`, `fontstring2`, `spacing2`: second font for characters missing from the first, such as `:` and `.` | |

### Graph, lights and background

| Key | |
| --- | - |
| `rpm_graph/` `sprite`, `min`, `max`, `split`, `splitpos`, `label0`–`9` `/` `posx`, `posy`, `label_split`, `labels/…` | Bar for the rpm. `max` missing: the kart's maximum. Up to `split`, the bar fills to the fraction `splitpos`, the rest after it. `labels` is a channel block for the numbers (in thousands) |
| `back/` `enable`, `sprite` (dash); `container/` `sprite`, `pos/…`, `size/…` (overlay) | Background |
| `offset/x`, `y` (overlay) | Moves the whole overlay |
| `rpm_lights/` `num`, `min`, `step` | Up to 20 lights; light `n` is on above `min + n × step` rpm. Dash: `texture`, with `01`, `02`, … added. Overlay: `sprite`, with the number before the extension, `pos/…`, `spacing/x`, `size/…` |
| `gearup_led/` `enable`, `texture`, `frequency`, `threshold` (dash) | On above `rpmshift + threshold` rpm |
| `gear/switch/` `enable`, `sprite`, `pos/…`, `size/…`, `frequency` (overlay) | On above `gear/switch` of the kart's `hud.cfg` |
| `templow_led/`, `temphigh_led/` `enable`, `texture`, `frequency` (dash) | On below `templow`, above `temphigh` of the kart's `gfx.cfg` |
| `lcd/` `enable`, `texture`, `emission` (dash) | The texture that the display is drawn on |
| `model/file`, `cockpit/model/file` (dash) | |

- `enable = 1` lights the light's own texture, `enable = 2` makes the rpm lights flash instead. `frequency` is in Hz; for `gearup_led` and `gear/switch` with `enable = 1`, `0` means steady.
- Set `frequency` whenever `enable` is `2`. Without it the rpm lights stay off instead of flashing (inferred from the conversion at `0x57d41`: 1000 / 0 becomes −2³¹, and the time divided by that is always 0).
- Negative `min` and `split` values count down from the kart's maximum rpm. For the lights of a gearbox kart they count from the shift rpm.

## Matching between players

What must be equal between a client and a server is a checksum per part, computed at game start by engine call 515 (`0x1e0e50`). It adds up whole files:

| Checksum | Files |
| -------- | ----- |
| Kart, own part | `<id>.cfg`, and `registration.bin` beside it if there is one |
| Chassis | `.cfg`, `.geom` |
| Engine | `.cfg`, curves file |
| Tyres | `.cfg`, every `.tyre` file it names |
| Driver | `driver\<class>.cfg` |
| Bodywork | Kit `.cfg` and `registration.bin`; front bumper, sidepods and rear bumper `.cfg` and `.geom` |

The total of a kart is the sum of its parts (observed). **Not covered: `.ini`, `gfx.cfg`, `sfx.cfg`, `hud.cfg`, models, paints, sounds, dashes, intakes, helmets, seats and fuel tanks.** These can differ between players.

When a client joins:

1. It sends the values of the track, the totals of its own kart and bodywork, and those of every installed kart that the event allows, with the bodyworks that fit (calls 845, 847).
2. The server (`0xa39d0`) checks **every** allowed kart and fitting bodywork it has itself. The client needs all of them with equal totals, not only the one it drives. Content that only the client has is ignored.
3. On a difference the server refuses, and sends its part checksums (calls 848, 849). The client compares them (`0x87260`) and lists the differences on the screen `data_mismatch`.

| Code | Mismatch | Code | Mismatch |
| ---- | -------- | ---- | -------- |
| 1 | Track | 7 | Engine |
| 2 | Kart | 8 | Tyres |
| 3 | Kart missing | 9 | Driver |
| 4 | Bodywork | 10 | Front bumper |
| 5 | Bodywork missing | 11 | Sidepods |
| 6 | Chassis | 12 | Rear bumper |

The list is at `0x67ACC0` (count `0x67ACD0`), 40 bytes per entry: the code (`int`), the id, and at `0x24` the version. `[info] version` is only shown, not compared. A script can read this list to tell the player what to install.

Consequences for mods:

- Changing one character in a `.cfg`, even in a comment, changes the checksum. Ship identical files.
- A changed look (models, `gfx.cfg`) of a stock kart does not stop a player from joining.
- A server that offers a mod kart needs a category or kart filter, or every player without that mod is refused.
- Paints, helmets, dashes and intakes are sent as ids. If one is missing, the receiver shows the model's own textures, or the first helmet that fits.
- A remote player whose kart or bodywork is not installed is not created at all (`0x7fc00`).

## Adding content

All paths are below the mods folder. A folder `<id>` can also be an archive `<id>.pkz` that contains the folder `<id>`. Restart the game after a change.

**A paint** for a stock kart: `karts\<kart id>\paints\<paint id>.pnt`.

**A kart** from stock parts needs six text files in `karts\<id>\`: `<id>.ini`, `<id>.cfg`, `gfx.cfg`, `hud.cfg`, `sfx.cfg` and `cameras.cfg`.

1. Copy those of a stock kart and rename the first two to the new id.
2. Set `ID` in `<id>.cfg` to the new id, and new names in `<id>.ini`.
3. Set `cat` to an existing category, or to a new one.

This was loaded and driven (observed). The stock kart's `plate.tga` was left out.

**A new physics part** (chassis, engine, tyres) needs its own folder with new ids inside its files, and a kart that names it in its `.cfg` and `gfx.cfg`. Its model files are looked up relative to that folder. A part folder alone changes nothing: a stock kart keeps its parts.

**Changing a stock kart** works by a mod with the same id (read, not checked). The whole item is then taken from the mods folder: files that are missing there are not taken from stock.

**A dash** needs `<id>.ini`, `display.cfg`, both `gfx_` files, the `hud` folder, and its model and images.

To test a kart without the menus, use `kart_id` in the test session's parameter file, see [launch.md](launch.md). An unknown id closes the game.

## Runtime check (2026-12-22, `release14`)

Method: eight small mods, text files only and made from the stock kart `c_kf1`, were placed in `mods\karts\` under names starting with `krpx`. The probe then started a test session on the test track with one of them (`-Kart krpx_loose`). The lists were dumped from memory and engine calls made with the probe's `engine` command. The mods were removed afterwards.

| Mod | Expected | Observed |
| --- | -------- | -------- |
| Folder, all files, `cat = krpxcat/KF1` | Listed, new category | Listed as mod, both categories, drove to 14.5 m/s in 5 s |
| Archive named like its folder | Listed | Listed |
| Folder and archive with the same id, different names | Name from the folder | Name from the folder |
| Archive with a different name than its folder | Listed by 763, not in the kart list | As expected |
| Archive with a zip comment | Ignored | Ignored |
| `.ini` without `code` | Not in the kart list | As expected |
| `.ini` without `[race] length` | Not in the kart list | As expected |
| `.ini` without `author` | In the kart list | In the kart list, empty author |

Further results:

- Base folders from calls 0–2 and at `0x66D200`, `0x66D304`, `0x66D408` as described.
- A file only in the archive beside a loose folder opened. An empty member did not. A path in other case and with `\` opened.
- The rules of the table in [Text formats](#text-formats) marked observed, with a small file of each format. A preset `77` stayed after a missing INI key, and became `0` after a missing key in a parameter file.
- Ten parameter files opened, the eleventh failed; all worked again after closing.
- Checksums of the mods: chassis, engine, tyres and driver equal to `c_kf1`, own part different (one changed value and the id in the `.cfg`), total equal to the sum.

Not covered: replacing a stock item by a mod with the same id, any other kind than karts, new paints, own `folder` settings, writing INI files, the report writers, the dash channels, and everything about joining a server.

## Unknowns

- What `code` is for.
- Whether an intake of the wrong type is refused when it comes from a test session's parameter file or from another player.
- What `registration.bin` holds. No stock archive contains one.
- What the second numbers in calls 20–22 do, the text of call 6, and calls 14 and 37.
- Physical units and effect of most physics keys: only their names, limits and defaults were read here.
