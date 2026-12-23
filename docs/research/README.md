# Research on Kart Racing Pro: start here

What a script can do in the game, what breaks it, and where the details are. For the maintainer of the hook and for script authors.

- Game version: `release14` (string returned by `0x3be60`). Addresses are RVAs and hold for this version only.
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: the files in this folder; every statement links to its evidence.
- **Observed** means seen in the running game, almost always alone in a test session; two and three drivers at once are in [two-drivers.md](two-drivers.md). **Read** means only read in the code.
- Terms are in the [glossary](../GLOSSARY.md). An "engine call" is a call through the engine dispatcher, named by its id.

**First steps for the hook:** load as a `.dlo` plugin, replace the engine dispatcher pointer, and run scripts on the main thread at engine calls 868 and 494: [suggested route](hook-points.md#suggested-route). Which moment of a frame suits which task: [frame order](frame-order.md#best-point-for-each-task).

## What a script can do

| Goal | How | How sure |
| ---- | --- | -------- |
| Drive the player's kart | Change engine calls 494–498 [on their way through](hook-points.md#what-to-change-in-the-forwarder), or load a [virtual controller](input.md#what-a-script-can-do) | observed |
| Teleport, reset, hold | Engine calls [481, 482, 483](vehicle.md#place-reset-hold) | observed |
| Change speed, grip, gravity, fuel, damage | Write to the [vehicle](vehicle.md#what-a-script-can-do), its [physics](physics.md#what-a-script-can-change) or its [motor](engine-and-drivetrain.md#what-a-script-can-do) | observed |
| Spawn karts with physics | Engine calls 479, then 482, then the controls: [recipe](spawning-karts.md#recipe) | observed |
| Show a ghost or a parked kart | Models without physics: [recipe](kart-models.md#recipe-a-ghost) | observed |
| Free camera, own cameras | Replace engine calls 177 and 176 [in every frame](script-camera-and-panels.md#free-camera) | observed |
| Change the view and the game's HUD | [Settings of the view](camera.md#settings) and [parts of the HUD](ui.md#names-flags-and-frame-rate), changed [only while the picture is made](profile-and-config.md#a-value-only-while-the-picture-is-made) | observed |
| Take a screenshot | [Engine call 29](launch.md#screenshots) | observed |
| Draw in 2D | The callback [`Draw`](plugin-interface.md#draw), or [2D calls](rendering.md#2d-drawing) after engine call 66 | observed |
| Draw in 3D | [Strips, objects and text](world-drawing.md#what-a-script-can-do), or [OpenGL after call 66](world-drawing.md#opengl-after-call-66) | observed |
| Place models and solid boxes | [Engine calls 81, 91, 92](model-files.md#what-a-script-can-do-with-it) for the picture, [371 and 372](physics-worlds.md#boxes-from-a-script) for the collision | observed |
| Ask what is where | [Ray casts](physics-worlds.md#ray-casts), [track position and ground](track-files.md#asking-the-running-game) | observed |
| Own panels, message boxes | An own [`.mnu` file](ui.md#an-own-panel); [mouse, keys and text fields](script-camera-and-panels.md#an-own-panel-on-the-track) on the track | observed |
| Hotkeys, blocking the game's input | Engine calls 703 and 704 with a [free key](script-camera-and-panels.md#keys-free-for-scripts); [answer five calls yourself](script-camera-and-panels.md#blocking-the-games-input) to block | observed |
| Weather, time of day | The [six-step switch](live-conditions.md#the-complete-weather-switch) (a hitch of about 0.1 s), on a server [for everybody](server-scripting.md#weather-for-everybody); move the [sun and the light](live-conditions.md#time-of-day) | observed |
| Slow motion, pause | Scale the time of the [network tick](live-conditions.md#slow-motion-and-pause), which needs a code patch; [engine call 834](game-state.md#pause) pauses; both only alone | observed |
| Play, mute or replace sounds | [Play a WAV file](engine-calls.md#runtime-check-playing-a-sound); [change the game's sounds](game-sound.md#what-a-script-can-do) | observed |
| Read and change the setup | Engine calls 489 and 487; mind [when a value acts](setup.md#when-a-value-takes-effect) | observed |
| Live data and telemetry | [`RunTelemetry`](plugin-interface.md#runtelemetry-data-176-bytes), the [512 struct](vehicle.md#the-512-struct), or [shared memory](shipped-plugins.md#proxy64dlo-shared-memory) for other programs | observed |
| Laps, gaps, results | [Getters](result-exports.md#getters), [CSV, HTML and XML](result-exports.md#what-a-script-can-do-with-it), [plugin callbacks](plugin-data.md#runlap-16-bytes-and-racelap-40-bytes) | observed, some getters read |
| Run a race alone | Turn a test session [into a race](sessions.md#trying-a-race-alone) | observed |
| Know who else is there, chat | [Alone or online](network.md#alone-or-online), [player list](network.md#player-list), [other karts](network.md#karts-of-other-players); [chat calls 822 and 841](engine-calls.md#chat); [with two drivers](two-drivers.md) and [simulated ones](two-clients.md#simulating-other-drivers) | observed |
| Send data between a server script and a script of a player | [Engine calls 790, 791 and 840](network.md#data-of-a-script) with a kind of your own | observed |
| Replays | [Save, open, seek, change speed](replays.md#what-a-script-can-do); the [file format](replays.md#the-rpy-file) is decoded | observed |
| Swap paint, bodywork, helmet, whole look | [Without a new session](live-swaps.md#what-a-script-can-do); the physics stays that of the loaded kart | observed |
| Add karts, paints, tracks | [Files in the mods folder](content-files.md#adding-content), read at game start; [track files](track-files.md#what-a-script-can-do-with-it) | observed |
| Read and write files and settings | [Engine calls for files](content-files.md#engine-calls), [INI files](profile-and-config.md#ini-files), [live settings](profile-and-config.md#profileini) | observed |

## Traps: crashes and lost data

All observed unless marked.

- **Wrong arguments.** The engine doesn't check their number: a missing pointer or size [closes the game](engine-calls.md#what-a-script-can-do-with-it). Buffers that are [too short](input.md#what-a-script-can-do) corrupt memory (read).
- **New karts.** The first placement must be 482; [481 crashes](spawning-karts.md#recipe). [Clear the struct](kart-models.md#recipe-a-ghost) before posing a model with 526, or leftovers in it can crash the game.
- **Old handles.** Freed numbers are [used again at once](lifetimes.md#what-a-script-can-rely-on), and the game never frees a script's things. After a session ends, [attached models, boxes, own karts and racing lines](lifetimes.md#what-goes-stale) need care. A new display mode [destroys own OpenGL and OpenAL objects](lifetimes.md#change-of-the-display-mode) and hooks on the window. Engine calls 198 and 360 [use up a place](lifetimes.md#how-handles-work) when their file is missing. Close every parameter file: only [10 can be open](content-files.md#what-a-script-can-do-with-it) in the whole game.
- **Boxes.** At most 50, and [one engine call 371 per loaded track](physics-worlds.md#boxes-from-a-script): more than 50 overwrite memory (read), and a second call leaves the old boxes solid for good.
- **Single calls that crash:** [162 without 163 and 164 in the same frame](lifetimes.md#all-resources), [87 and 89 without a matrix](model-files.md#loading-placing-removing), [111 on a texture without `W_`](model-files.md#textures-of-a-model), [136 before 135](model-files.md#animation), and [29, a screenshot, in a game started minimized](launch.md#screenshots).
- **Replays.** Speed `0` together with slow motion [crashes](replays.md#playback-state). Saving returns `0` [even when it failed](replays.md#saving). Leave the session [before opening a file](replays.md#opening-a-file), and use that way out only once per game.
- **Panels.** A handle that isn't loaded [ends the game](ui.md#what-a-script-can-do), and so can a menu path [longer than 111 characters](ui.md#an-own-panel). A freed panel [can still get events](script-camera-and-panels.md#freeing-a-panel-in-its-own-callback). A focused text field [freezes held driving keys](script-camera-and-panels.md#text-fields): the throttle stays open.
- **Live feed and getters.** An own message over 1,300 bytes can [hang the game](result-exports.md#messages-of-your-own) over UDP. Some getters [crash](result-exports.md#getters) for a session that the event doesn't have (read).
- **The player's settings.** A changed global can [end up in `profile.ini`](profile-and-config.md#what-a-script-can-do-with-it), so put the old value back, or have yours there [only while the picture is made](profile-and-config.md#a-value-only-while-the-picture-is-made). Writing an INI file [deletes comment lines](profile-and-config.md#ini-files), and a crash meanwhile can lose the file (read). While the debug overlay shows in a test session, Ctrl+K and Ctrl+B [overwrite `registration.bin`](input.md#fixed-keys) of the kart or bodywork (read).
- **Setups.** Engine call 487 [checks nothing](setup.md#what-a-script-can-do): a wrong index can read foreign memory (read), and the garage's "Done" writes the old setup back.
- **Dedicated server.** Starting the event again [crashes the game of every driver on track](server-scripting.md#starting-the-event-again) and of everybody who [watches live](server-scripting.md#who-watches-live), and going to a track [without `line.tga`](server-scripting.md#a-track-without-linetga) that of everybody, an unknown track the server itself. A chat text over 99 bytes [overwrites a file pointer](server-scripting.md#when-a-message-arrives).
- **Data from clients.** A server trusts the sizes in it: 1,384 bytes through engine call 840 [crash it](network.md#data-of-a-script), and by the code so do smaller ones over 1,000 (read).
- **Blocking the main thread.** The game [makes up for the time in one go](frame-order.md#long-frames), and the kart drives on with its last controls. Do slow work in a thread that never calls the game.

## With other players in the session

The server takes the kart's pose from the player's game, and [no check or correction was found](network.md#what-the-server-checks) (read). The hook runs scripts on a server only if [the server allows them](../decisions/0007-let-the-server-allow-scripts.md), but where they run it holds them only to a fixed setup, so a script that wants to be fair does this itself:

- **Test for "alone" first**, as the game does: [`0x309a20`](network.md#alone-or-online).
- When not alone, **don't** override controls, move the kart or change its physics, speed or fuel: it [counts in the results](hook-points.md#online) and everyone sees it. Don't scale time either: that is [only for sessions alone](live-conditions.md#recipe-scale-the-whole-tick).
- **Don't change the track surface.** The client's changes [reach everybody's track](two-clients.md#rules-for-harmless-scripts) (read).
- **Respect the server's rules**: [cockpit only, no aids, no tucking](network.md#event-settings), and [fixed setup and limited tyres](setup.md#server-rules).
- **Don't put karts into [kart slots](spawning-karts.md#kart-slot)** or change the [ids in them](live-swaps.md#the-whole-look-0x737f0-and-0x64380).
- **Don't flood the server**: chat, commands and polls [reach every player](two-clients.md#rules-for-harmless-scripts).
- **Don't change `.cfg` or `.geom` files** of karts: a different checksum [keeps the player out](content-files.md#matching-between-players) (read).

Reading, drawing and sound [stay in the player's own game](two-clients.md#rules-for-harmless-scripts) (derived).

## What doesn't work, and what is still open

**Doesn't work**

- Setting weather, results or race rules [on someone else's server](sessions.md#what-a-script-can-do-with-it): its state isn't in the player's process. A [weather change](live-conditions.md#what-a-script-can-do) would only change the own picture and physics (inferred).
- Showing a spawned kart [to other players](two-drivers.md#what-the-other-player-sees). Changing the driven kart's [physics by swapping its look](live-swaps.md#what-a-script-can-do).
- [Exporting video](replays.md#what-a-script-can-do), and [replacing shaders](rendering.md#what-a-script-can-do) with files (both read).
- 3D with OpenGL [when HDR is on](rendering.md#after-call-66) has no depth. In [VR](rendering.md#vr) it lands on the interface's panel, unless a script [binds the eyes' picture](rendering.md#own-opengl-in-both-eyes) (observed with a simulated headset). Strips and objects are the way there.

**Needs a second licensed player:** the server refuses [the same license twice](two-clients.md#one-license-one-driver). Remote karts, chat and collisions [were checked with two and three drivers](two-drivers.md); a slow and lossy network was [simulated](connection-quality.md); open are [a real one and more karts](two-drivers.md#unknowns). One game is enough for trying a script with [simulated drivers](two-clients.md#simulating-other-drivers), and one PC for [joining, chat with the server and remote timing](two-clients.md#what-a-script-author-can-do-with-it).

**Needs a person:** how [changed sounds](game-sound.md#unknowns), [slow motion](live-conditions.md#unknowns), [force feedback](input.md#unknowns), [changed physics](physics.md#unknowns) and [panels while driving](script-camera-and-panels.md#unknowns) sound, look or feel. [VR](camera.md#unknowns) needs a person with a headset.

**On a [dedicated server](dedicated-server.md#a-hook-through-a-launcher)** the game loads no plugins, but a hook that a launcher loads works (observed). What it can read and do there: [server-scripting.md](server-scripting.md).

## All files

- [hook-points.md](hook-points.md): where the hook gets control
- [frame-order.md](frame-order.md): what happens when in a frame, and long frames
- [lifetimes.md](lifetimes.md): what survives the pit, a session's end or a mode change, and what to free
- [engine-calls.md](engine-calls.md): index of all ids of the engine dispatcher
- [game-events.md](game-events.md): what the engine tells the game module, and when
- [game-state.md](game-state.md): kart slots, player, input, pause and screens in memory
- [plugin-interface.md](plugin-interface.md): `.dlo` and `.dli` plugins and their callbacks
- [plugin-data.md](plugin-data.md): structs of the event, lap and race callbacks
- [shipped-plugins.md](shipped-plugins.md): PiBoSo's own plugins: shared memory, UDP, CSV log
- [vehicle.md](vehicle.md): the vehicle object: what to read, what sticks when written
- [physics.md](physics.md): grip, chassis, aerodynamics, collisions, damage
- [physics-worlds.md](physics-worlds.md): ground probe, rays, boxes, contacts, surface, time
- [engine-and-drivetrain.md](engine-and-drivetrain.md): motor, clutch, gearbox, temperatures, driving aids
- [setup.md](setup.md): setup values, their files and the garage
- [spawning-karts.md](spawning-karts.md): more simulated karts on the track
- [kart-models.md](kart-models.md): kart and driver as models: ghosts, poses
- [live-swaps.md](live-swaps.md): new paint, parts or look in a running session
- [model-files.md](model-files.md): `.edf`, `.hrc`, `.anm`, `.pnt`, and engine calls for models
- [camera.md](camera.md): the game's cameras, on track and in replays
- [script-camera-and-panels.md](script-camera-and-panels.md): free camera, own panels, blocked input, free keys
- [rendering.md](rendering.md): how a frame is drawn, 2D calls, options, VR
- [world-drawing.md](world-drawing.md): lines, boxes, text and pictures in the world
- [ui.md](ui.md): menus, panels, HUD and their files
- [input.md](input.md): devices, bindings, controls, force feedback
- [game-sound.md](game-sound.md): what sounds when, and how to change it
- [effects-and-weather.md](effects-and-weather.md): weather record, wetness, particles, visor
- [live-conditions.md](live-conditions.md): weather switch, time of day, slow motion
- [sessions.md](sessions.md): events, laps, penalties, flags, race alone
- [result-exports.md](result-exports.md): CSV, HTML, XML, live feed, remote admin, getters
- [replays.md](replays.md): recording, `.rpy` files, playback, trainers
- [network.md](network.md): client, server, player list, chat, packets
- [two-clients.md](two-clients.md): two games on one PC, and who decides what online
- [dedicated-server.md](dedicated-server.md): what runs there, no plugins, commands, what it announces
- [server-scripting.md](server-scripting.md): on a dedicated server: players, the state of a kart, the track, laps, events, disqualifying, restarting
- [two-drivers.md](two-drivers.md): another player's kart, contact, chat, and what others see
- [connection-quality.md](connection-quality.md): delay, lost packets and outages: how wrong another kart's pose gets
- [content-files.md](content-files.md): how files are found, content lists, mods
- [track-files.md](track-files.md): track formats, and asking the running game
- [profile-and-config.md](profile-and-config.md): every setting, its global, and whether it acts live
- [launch.md](launch.md): command line, test sessions, closing, screenshots
