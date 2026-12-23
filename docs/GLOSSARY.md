# Glossary

**Unpacked executable**:
`kart.exe.unpacked.exe`, the copy of the game's `kart.exe` that Steamless has stripped of Steam's DRM wrapper (SteamStub), so its code is readable on disk. Used only for research; the game itself keeps running from `kart.exe`.
_Avoid_: dump, decrypted exe, unpacked exe

**Engine**:
PiBoSo's engine inside `kart.exe`: window, main loop, rendering, input, physics, and plugin loading.

**Game module**:
Kart Racing Pro's own game logic inside `kart.exe` (sessions, karts, UI), linked into the same image as the engine and talking to it only through the engine dispatcher and game events.
_Avoid_: game logic, mod

**Engine dispatcher**:
The engine function the game module calls for everything it needs from the engine, with an id that selects the engine call and that call's arguments.
_Avoid_: dispatcher, syscall table

**Runtime check**:
A test of a research finding in the running game, as opposed to reading it from the unpacked executable.

**Probe**:
The test plugin `krp-script-hook-probe`, which drives the game for a runtime check without a player.
_Avoid_: test plugin

**Test track**:
The track built for runtime checks, with a loop, a row of surfaces and a ramp. Installed as `krptest`, `krptest_pads` and `krptest_ramp`, which differ only in where the kart starts.

**Hook**:
The DLL `krp_script_hook.dlo`, which Kart Racing Pro loads as a plugin and which runs the scripts.
_Avoid_: mod loader, framework

**Server hook**:
The DLL `krp_server_hook.dll`, which the launcher loads into a dedicated server and which runs the server scripts. Not the hook, which only players have.

**Launcher**:
The program `krp-server.exe`, which starts the game's own dedicated server with the server hook inside and waits until it ends.
_Avoid_: starter, loader, server manager

**Script**:
A DLL written against the SDK that the hook loads from its own folder in the game's `scripts` folder. The folder's name is the script's name.
_Avoid_: mod, plugin (that is what the game loads itself), resource

**Server script**:
A script of a kind of its own that runs on a dedicated server, with its own part of the SDK. The server hook loads it from the `scripts` folder in the server folder; neither hook takes the other's scripts.

**Counterpart**:
The script of the same name on the other side of the connection: for a server script the script in a player's game, and the other way round.
_Avoid_: partner, peer, client script

**Message**:
A name and some bytes that a script sends to its counterpart. Not a chat message, which players read.
_Avoid_: event, packet, net event

**Script message**:
A name and some bytes that a script sends to other scripts in the same process: in one player's game, or on one server. Comes with the sender's name, and never from the other side of the connection.
_Avoid_: message (that is the counterpart's), call, event

**Command**:
A line that a player writes into the chat with `/` in front and that only the server script gets that registered its name. Not the game's own, which start with `!`.
_Avoid_: slash command, chat command (when the chat is clear)

**Poll**:
A question of a server script to all players, who vote with the command `/vote`. The game's own polls, which players start with a line such as `!kick`, are always called that.
_Avoid_: vote (that is one player's answer), survey

**Admin**:
A player with the game's full rights on a server, from its admin password or given by the operator or a script.
_Avoid_: moderator, marshal (whom a script lets use its commands)

**Order**:
What an admin tells the server to do from his game, or what one of the game's own polls is about, such as kicking somebody.
_Avoid_: command (that is a line for a script)

**Mute**:
What a server script does to a player whom nobody should be able to read in the chat. It goes by the licence and holds until the script ends it or stops.
_Avoid_: silence, gag

**Shared state**:
The values that a server script sets under keys and its counterparts can read, for all players or for one. Only the newest value of a key counts, unlike with messages, which all arrive.
_Avoid_: synced data, variables, state bag

**Server folder**:
The folder of one dedicated server, with its `server.ini`, its server scripts and its log. Lies outside the game's folder.

**Overlay**:
What scripts draw over the finished picture, in units of which the screen is 1080 high. Shows only on the monitor, not in a headset.
_Avoid_: HUD (that is the game's own)

**Hotkey**:
A key, with Ctrl, Shift or Alt if wanted, that calls the script that registered it. An input of a controller can be one too, as a controller hotkey. Not a control, which the player binds in the game.
_Avoid_: shortcut, key binding

**Controller**:
A wheel, pad, joystick or set of pedals that the game reads, by DirectInput or through one of its input plugins. Its axes, sliders, buttons, hats and dials are its inputs.
_Avoid_: gamepad, joystick (for all of them), device

**Hold**:
What a script does with something that has one owner at a time, such as a driving control or gravity: it stays as the script sets it, other scripts are refused, and it goes back when the script releases it or stops. Forces and torques on a kart are held too, but have no single owner: those of all scripts add up. A server holds things in a player's game too, but gives way there to the player's own scripts and has it again after their release.
_Avoid_: lock, override, claim

**World object**:
A model, a simple shape or a solid box that a script has put into the world. It stays until the script drops it or stops; a solid box also goes when the track closes.
_Avoid_: prop, entity

**Track object**:
A cone, barrier, marshal or other single object that the track's layout has put there. Scripts can move and hide it, but not make one. Not a world object.
_Avoid_: prop, obstacle

**Viewpoint**:
A place to see the world from, for the main picture or an inset: a fixed one, or one that follows a kart.
_Avoid_: view (that is the player's choice of cockpit or chase camera)

**Inset**:
A second picture of the world in a rectangle of the screen, such as a mirror.
_Avoid_: second view, viewport, picture in picture

**Mount**:
A place on a kart that a world object, a source or a trail can be attached to, such as the helmet. What is attached then moves with it.
_Avoid_: slot, socket, bone

**Lamp**:
A light that a script has put into the world, without a body.
_Avoid_: light (that is the sun and sky of the track)

**Source**:
What gives off the particles of a script, at a place, on a kart or on a world object. It has a look of its own and goes with all its particles.
_Avoid_: emitter, particle system

**Trail**:
A coloured band that a script lays through the world and that fades after a while. Not the game's own skid marks.
_Avoid_: ribbon, strip (that is the engine's)

**Effect**:
One of the six kinds of particles that the game itself makes, such as tyre smoke. A script can change how it looks, but not where it comes from.

**Spawned kart**:
A kart that a script has made and drives, with physics of its own. Its number is negative.
_Avoid_: bot, AI kart, NPC

**Ghost**:
A kart that is only a picture: nothing touches it and it makes no sound.
_Avoid_: trainer (that is the game's own)

**Ghost mode**:
A simulated kart that drives through all other karts, in the game of the script's player only. Not a ghost: it can be driven and heard.
_Avoid_: no-clip

**Panel**:
A window with buttons and other widgets that the SDK draws for a script. Not a window of the game's own interface.
_Avoid_: menu, dialog
