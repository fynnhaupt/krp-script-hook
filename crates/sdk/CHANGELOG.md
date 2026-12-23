## 0.1.3 (2026-12-23)

### Fixes

#### Correct the API documentation where it didn't match what the hook does

Among other things, it now says when scripts go on running after the player has left a server, how laps of spawned karts count in a race, and that texts for the chat and for the look of a kart are limited in bytes of the Windows code page. Nothing changes in the code.

## 0.1.2 (2026-12-23)

### Fixes

#### Respect a server's fixed setup while driving

`set_kart_value` no longer changes the fuel, the tyre pressures and the final drive of the player's kart where a server has fixed the setup, unless the server leaves them free. It fails and names the value. Brake bias and radiator cover can still be changed, as the player's own keys do that too. Karts that a script has spawned and what the server itself holds aren't affected.

## 0.1.1 (2026-12-23)

### Features

- limit the area that particles cover

#### Let server scripts act on a player's game without a script there

For one player or for all, a server script can now do these things in the game of everybody who has this version of krp-script-hook, also on a server that forbids scripts of players:

- `show_text` shows a line of text on the screen, for a time or until `hide_text`.
- `play_tone` plays a tone.
- `hold_kart_value` holds a value of the player's own kart, such as power, grip or ghost mode.
- `hide_hud` hides a part of the game's HUD.

All of it ends when the script releases it or stops, when the player leaves and when the connection ends, and the player's own settings are back then. Who joins later gets what is held for all. A value that a player's own script holds stays with that script. `can_act_on` and the new event `HookReady` tell which players can be reached. The player's log says what the server does.

Server scripts built with an older version of the SDK have to be built again.

#### Change the HUD and the view, and take screenshots

- `hold_hud` shows or hides the game's dash, the names above karts, the flags and the frame rate.
- `hold_view_value` holds the player's view, the field of view, how much the head moves, the look into corners, and whether the driver and the steering wheel show in the cockpit.
- `hold_hidden` hides the driver's body or the helmet of a kart.
- `take_screenshot` saves a picture of the screen.
- `hold_watch_point` asks the server for the karts around a point, such as that of a free camera, while the player's kart is off the track.

The player's own settings come back unchanged and never get into the profile. Scripts built with an older version of the SDK have to be built again.

#### Change the weather and the ground for everybody during a session

- A server script holds the weather of the event with `hold_weather`, without starting it again: sky, temperatures, wind and a wet track, also for the next sessions. `release_weather` brings the server's own weather back, and so does the end of the script.
- `track_wetness` and `set_track_wetness` read and change how wet the track is.
- `reset_track_surface` takes rubber and marbles off the track.

Players with this version of krp-script-hook have the new sky, wind and air within about two seconds, also on a server that forbids scripts of players. Everybody else has the wet track at once, and the rest from the next session on. A weather that a player's own script holds goes first in his game, and there the track now also stays as wet as the script says.

Server scripts built with an older version of the SDK have to be built again.

#### Choose more in a panel

A `Panel` has four more widgets: `choice` for one of a list, `color`, `tabs` for several pages, and `progress` for a bar. The example `menu` shows them.

#### Control a race and the server from server scripts

Server scripts give a driver in a race a time penalty with `give_penalty`, or the last place with `drop_to_last`. `ban` removes a player until the server ends, and also if he comes back from another port, which the game's own ban misses. `server` tells the server's name and places, whether it has a password, and whether it is private. `is_away` tells whether a player is away, and `close_server` ends the server.

The new events `DroveOut`, `WentToPit` and `BecameDriver` tell when a driver leaves the pit or is back in it, and when a spectator becomes a driver.

Server scripts built with an older version of the SDK have to be built again.

#### Polls and admins for server scripts

`Context::start_poll` asks all players a question with up to 8 answers. They vote with `/vote 1` in the chat, read the result there, and the script gets it as `Event::PollEnded`. Each player has one vote and can change it, and who leaves takes it along.

`Event::GamePollStarted` and `Event::GamePollEnded` tell of the game's own polls, such as one to kick somebody, and `Context::stop_game_poll` stops one.

`Context::is_admin` and `Context::set_admin` read, give and take the rights of an admin, and `Event::AdminOrder` tells what admins order. Be careful with it: an admin can start the event again while others drive, which crashes their games, and no script can prevent that.

`/vote` belongs to krp-server now, so a script can't register it. Once a script has held a poll, text that starts with `/` no longer comes as `Event::Chat`, as while a script has commands.

Server scripts built with an older version of the SDK have to be built again.

#### Let scripts talk to each other

Scripts that run side by side, in a player's game or on a server, can send each other script messages: `send_script_message_to` to one by its name, `send_script_message` to all others. `Script::script_message` gets them with the sender's name with the next frame. `ScriptStarted` and `ScriptStopped` tell of other scripts, and `runs_script` asks for one.

Scripts built with an older version of the SDK have to be built again.

#### Make particles and trails, and change the game's own smoke

- `Context::create_particles` makes a source of particles from a script's own settings, with ready ones for smoke, dust, sparks and confetti. It stands at a place, or is fixed to a kart or an object, and also makes many at once with `burst`.
- `Context::create_trail` lays a coloured band that fades, point by point or behind a kart.
- `Context::hold_effect` changes how the game's own tyre smoke, dust, sand, spray, sparks and exhaust smoke look: how many, how large, how long and which colour.

All of it goes when the script stops or the event closes. The new example `party` shows it. Scripts built with an older version of the SDK have to be built again.

#### Move parts of objects, fix objects to karts, and light them

- `WorldObject::attach` fixes an object to a kart: to its chassis, a wheel, the steering wheel or the driver's helmet. It moves with the kart without a delay.
- `WorldObject::part` finds a named part of a model, to hide, move or turn it.
- `load_animation` and `set_animation` play the animations of `.anm` files.
- `set_paint`, `set_texture_frame` and `set_glow` change how a model looks.
- `Context::create_lamp` puts a lamp into the world, which lights karts and models. The ground of the game's own tracks takes no light from it.
- `Image::update` changes the pixels of an image, for example for a map or a video.

The new example `mascot` shows them. Scripts built with an older version of the SDK have to be built again.

#### Push karts, and let them drive through each other

`hold_force` pushes a kart with a force and `hold_torque` turns it, in every step of the simulation and so at any frame rate alike: for wind, boost strips, magnets or soft areas. The new example `boosts` lays such places on the track.

With `KartValue::KARTS` at `0`, a kart drives through all others (ghost mode). It acts only in the player's own game: in the others' games the kart stays solid unless a script switches it off there too.

Also new:

- More values to hold: `BALLAST`, `FINAL_DRIVE`, `CLUTCH_TORQUE`, `FRONT_STIFFNESS`, `WHEEL_DRAG` and `SLIPSTREAM` for a kart, and `AIR_DENSITY` for the world.
- `hold_control` takes the driver's gestures, such as `RAISE_ARM` and `THUMBS_UP`.
- `SpawnedKart::set_control` for the starter, tucking in and gestures, and `SpawnedKart::set_aid` for its driving aids, for example to shift by script.

Scripts built with an older version of the SDK have to be built again.

#### Let spawned karts race against the player

While the player is alone, a script can make a real opponent of a spawned kart:

- `SpawnedKart::enter_session` lets it take part in the session with a name and a race number, `leave_session` takes it out again. It is in the standings, and its laps are timed by the rules of the game: with splits, missed checkpoints and the finish of a race.
- `give_penalty` and `drop_to_last` give a penalty in a race, to these karts and to the player.

Nothing of these karts gets into the player's profile. The game doesn't write its automatic export of the results of a session in which one took part.

The new example `rivals` races against three of them. Many karts that touch at the same time no longer crash the game.

Scripts built with an older version of the SDK have to be built again.

#### Read more of a kart's state

`KartState` has the ride height and the flex of the chassis. `Wheel` has the temperatures and the pressure of the tyre, the camber, the relative load, and the dirt on the tyre. Players' games send only the flex and the relative load, so the others are `0` for the karts of other players and on a server.

Scripts and server scripts built with an older version of the SDK have to be built again.

#### Read the track and the full state of a kart from server scripts

Server scripts read what a driver does with `kart_state`: steering, pedals, engine speed, gear, and the ground and slip of each wheel. The values come from the player's own game, so a changed game can forge them; what players' games don't send is `0`.

`centre_line`, `ground`, `track_position` and `track_pose` work as for scripts of players. `checkpoints` gives the lines that a lap needs and what missing one costs, `pit_stalls` and `grid` give the places in the pit and at the start.

Server scripts built with an older version of the SDK have to be built again.

#### Show more views, and move the objects of the track

- `create_inset` shows a second picture of the world in a rectangle of the screen, such as a mirror or another driver's view.
- `hold_viewpoint` shows the race from any kart: from behind, from its cockpit, from one of the game's cameras or from an own one on the kart. The camera follows the kart by itself. `viewpoint` tells where such a camera is, and `kart_cameras` names the game's.
- `track_objects` lists the cones, barriers and marshals of the track. `hold_track_object` moves one and `hide_track_object` takes it away, for the eye and for karts alike. Everything goes back when the script ends.
- `set_friction` sets how strongly a solid box holds back karts that slide along it.
- The driver of a ghost can raise an arm, cheer, look aside, lean, tuck in or be absent, with the new field `driver` of `GhostPose`. A ghost that is placed from a `KartState` now tucks in as that driver does.

What scripts draw into the world is now hidden by what stands in front of it in every view. Scripts built with an older version of the SDK have to be built again.

#### Send messages between server scripts and scripts of players

A server script and the script of the same name in a player's game can send each other messages: a name and up to 256 KiB. `send_message` on either side and `send_message_to` for one player send them, and `Script::message` gets them. The server script hears with `CounterpartStarted` and `CounterpartStopped` which players run its counterpart. Messages arrive once each and in order while the player stays connected. One that is too long, too many at once, or one for somebody who doesn't run the script gives an error.

Scripts built with an older version of the SDK have to be built again.

#### Set the starting grid and refuse players from server scripts

`Context::set_grid` puts drivers on the first places of the race that has begun, for example the first four of the qualifying in reverse order. It works before the start, as long as nobody is on the track.

`Script::refuses` is asked before a player joins, with the name, GUID and address. It can refuse, and the player reads one of the game's own reasons, such as "Not Whitelisted". The example `server_marshal` now keeps the banned out that way.

Who comes back after a ban of `Context::ban` now reads "Blacklisted". Before, his game said "Connecting…" for ever.

Server scripts built with an older version of the SDK have to be built again.

#### Set the programme of an event and read all its results from server scripts

`restart_event` also changes the event's name, the lengths of its sessions, the kind of start and the rules, such as no driving aids. `event_settings` reads them.

`standings_of` and `laps_of` give the results of an earlier session of the event, such as the qualifying during the race. `starting_grid` and `penalties` tell about the race that runs. `setup` gives the setup of a driver's kart without the driver's notes, and `Event::SetupChanged` tells when it changes. A `Driver` also has the short name and the categories of the kart.

Server scripts built with an older version of the SDK have to be built again.

#### Share state with players and send large messages

- A server script can share values with `set_state` and `set_player_state`. Its counterpart in the players' games reads them with `state` and hears of changes with `StateChanged`. Who joins later gets them by itself.
- Large messages, of up to 256 KiB, are sent bit by bit in both directions, 16 KiB per second.
- `hook_version` tells a server script which version of krp-script-hook a player has.

Players and servers of different versions can still play together. Where one side is older, larger messages give an error and there is no shared state.

Scripts built with an older version of the SDK have to be built again.

#### Show a whole dashboard

- `flags`, `start_lights` and `pit_light` tell what the race control shows, `lap_time` how long the current lap has lasted, and `has_finished` whether a driver is done.
- `rules` gives what the event asks of the players: the view from the seat, no aids, no tucking in, limited tyre sets, a fixed setup, and the karts that may take part.
- `settings` gives what the player has chosen in the options: units, language, race number, driving aids and volumes.
- `installed_karts`, `installed_tracks`, `installed_bodyworks`, `installed_helmets` and `installed_paints` list the game's own content and mods.
- `racing_line`, `pit_stalls` and `checkpoints` give more places on the track.
- `drive_out` and `go_to_pit` take the player's kart to the track and back in a test session.

The example `dashboard` shows the lap time, the flags and the start lights, in the player's units.

Scripts built with an older version of the SDK have to be built again.

#### Chat commands and mute for server scripts

- `register_command` gives a server script a command such as `/penalty 7 5`, with a help text and checked arguments, and `Script::command` gets it. The other players don't see it, and the player reads what was wrong with it. `/help` lists the commands of all scripts.
- `mute`, `unmute` and `is_muted` keep a player quiet, also when he comes back.
- The event `OperatorLine` tells what the operator types into the server's window or sends through the remote admin.

As long as a script has commands, text that starts with `/` no longer comes as `Event::Chat`. The server now also drops lines of the chat that are too long for it: a changed game could crash a server with a chat log that way.

Server scripts built with an older version of the SDK have to be built again.

#### Know what karts touch, what breaks and what a kart is built for

- The new events `Contact` and `ContactEnded` tell when a kart begins and stops touching a wall, an object of the track or another kart, with the place, the direction and how fast they hit. Hits shorter than a frame come too. `contacts` lists what a kart touches right now.
- `PartLost` tells when a part comes off a kart, and `bodywork_parts` gives each part's damage and place.
- `kart_info` and `torque_curve` tell what a kart is built for: its gears, its idle, shift and limiter speeds, its temperatures and tank, and its engine's torque.

Scripts built with an older version of the SDK have to be built again.

#### Use saved setups and tyre sets

- `saved_setups` lists the player's setups for the kart and the track. `load_setup` and `load_default_setup` put one on the kart while it is in the pit.
- `save_setup` saves the present setup under a new name. Only `overwrite_setup` replaces one that is there.
- `tyre_sets` tells which sets the kart has, how worn they are and which one is on. `fit_tyre_set` puts another one on in the pit, and `renew_tyre_set` makes one new.

The limits of the game's garage hold: a fixed setup stays, and limited tyre sets can't be made new. The new example `garage` is a panel for all of this. Scripts built with an older version of the SDK have to be built again.

#### Use wheels and pads, and shake the wheel

- `controllers` lists the wheels, pads, joysticks and pedals that the game reads, `controller_value` reads one of their inputs, and `controller_button` tells whether it is down.
- `register_controller_hotkey` calls the script when a button, a hat or another input is pressed. `pressed_inputs` lets the player pick one, and an input can be saved as text.
- `control_inputs` tells what the player has bound a driving control to, and `input_name` how the game calls an input.
- `add_force_feedback` adds to the force on the player's wheel, for one frame at a time and within limits. `force_feedback` tells what the wheel gets.

The new example `rough_ground` lets the wheel shake on kerbs, grass and sand.

Scripts built with an older version of the SDK have to be built again.

#### Write scripts for a dedicated server

The new module `server` has a `Script`, a `Context` and the macro `server_script!` for scripts that run on a dedicated server, started with `krp-server.exe`.

They read the players with name and GUID, the session, the standings, laps, karts on the track, and the installed tracks. `Script::event` tells of players who join, leave or chat, of sessions, laps, splits and penalties. They write to everybody or to one player, kick, disqualify, start a session, and restart the event on another track or in other weather. What is known to crash the server or a player's game is refused with an error. So the event can't restart while somebody drives, may be watching live, or is a spectator: `Player::may_watch` tells who.

### Fixes

#### Let the server decide about scripts of players

On a server, scripts of players run only if the server allows them. A server started with `krp-server.exe` does, unless it was started with the new option `--no-player-scripts`. On every other server they are off, also in a session that a player hosts from inside the game.

From the moment a player joins, scripts are off until the server has allowed them: `unload` runs, and what they held goes back. They start anew with `load` when they may run again, at the latest after the player has left. If they stay off, the hook says why on the screen and in the log. Alone and in the menus scripts run as before.

#### Respect a server's fixed setup

`change_setup` no longer changes what a server has fixed in the setup of the player's kart. It fails and names the item. What the server leaves free (fuel, tyres, final ratio) can still be changed, and so can the tyre set within its type. Karts that a script has spawned aren't affected.

## 0.1.0 (2026-12-22)

### Features

#### Let scripts change the kart

A script can hold the driving controls and aids, place, move and push the kart, set its fuel, engine, temperatures and tyres, hold power, grip, drag, rev limit and gravity at values of its own, and change the setup while driving. What it holds goes back when it stops.

#### Let scripts change the world

A script can hold the camera, read the game's own cameras, draw shapes, text and pictures in the world, put models, balls and solid boxes there, and ask what a ray hits. `spawn_kart` makes a kart that the script drives, with physics and sound, and `create_ghost` a see-through one that only looks like it.

#### Let scripts draw and take input

A script can draw shapes, text and pictures over the game, register hotkeys, read keys and driving controls, and take the mouse or all input for itself. `Panel` is a ready window with buttons, checkboxes, sliders and text fields.

#### Load scripts

The hook loads the scripts in the game's `scripts` folder when the game starts, calls them once per frame, and switches off one that crashes while the game goes on. What it and the scripts report is in its log.

#### Let scripts make sounds

A script can play WAV files and samples it makes itself, at a place in the world or in both ears, and Ogg music. `hold_volume` makes a group of the game's sounds louder, quieter or silent, for one kart or for all, and `replace_sound` puts a script's own sound in the place of one of the game's.

#### Let scripts read the game and hear what happens

A script can ask for the karts and their state, the session, standings, laps, drivers, players and the track. `Script::event` tells about sessions, laps, penalties, and drivers who join and leave, and `Script::telemetry` comes 100 times per second with the player's kart.

#### Let scripts steer replays and change looks

A script can save the recording of the session or a part of it, open and close replays, and steer them: jump to a moment, set the speed, choose the kart and the camera. It can also give a kart other parts and paints on this computer, such as another helmet or the look of another kart, and put paint files of its own on it.

#### Let scripts steer the session

A script can change the weather and the light of the world, with `Light::at_hour` for each time of the day. While the player is alone, it can slow down, speed up, stop and pause the time, and turn a test session into a race or a timed session and back. It can also read the chat, show lines of its own in it and send lines as the player.
