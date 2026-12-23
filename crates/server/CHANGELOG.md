## 0.1.0 (2026-12-23)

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

#### Change the weather and the ground for everybody during a session

- A server script holds the weather of the event with `hold_weather`, without starting it again: sky, temperatures, wind and a wet track, also for the next sessions. `release_weather` brings the server's own weather back, and so does the end of the script.
- `track_wetness` and `set_track_wetness` read and change how wet the track is.
- `reset_track_surface` takes rubber and marbles off the track.

Players with this version of krp-script-hook have the new sky, wind and air within about two seconds, also on a server that forbids scripts of players. Everybody else has the wet track at once, and the rest from the next session on. A weather that a player's own script holds goes first in his game, and there the track now also stays as wet as the script says.

Server scripts built with an older version of the SDK have to be built again.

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

#### Let the server decide about scripts of players

On a server, scripts of players run only if the server allows them. A server started with `krp-server.exe` does, unless it was started with the new option `--no-player-scripts`. On every other server they are off, also in a session that a player hosts from inside the game.

From the moment a player joins, scripts are off until the server has allowed them: `unload` runs, and what they held goes back. They start anew with `load` when they may run again, at the latest after the player has left. If they stay off, the hook says why on the screen and in the log. Alone and in the menus scripts run as before.

#### Read more of a kart's state

`KartState` has the ride height and the flex of the chassis. `Wheel` has the temperatures and the pressure of the tyre, the camber, the relative load, and the dirt on the tyre. Players' games send only the flex and the relative load, so the others are `0` for the karts of other players and on a server.

Scripts and server scripts built with an older version of the SDK have to be built again.

#### Read the track and the full state of a kart from server scripts

Server scripts read what a driver does with `kart_state`: steering, pedals, engine speed, gear, and the ground and slip of each wheel. The values come from the player's own game, so a changed game can forge them; what players' games don't send is `0`.

`centre_line`, `ground`, `track_position` and `track_pose` work as for scripts of players. `checkpoints` gives the lines that a lap needs and what missing one costs, `pit_stalls` and `grid` give the places in the pit and at the start.

Server scripts built with an older version of the SDK have to be built again.

#### Run scripts on a dedicated server

`krp-server.exe` starts the game's own dedicated server with a hook inside, which loads the server scripts from the server's folder and calls them until the server ends. Scripts can follow the players and the race, answer in the chat, and steer the server. A script that crashes is switched off, and the server goes on. Each server has a folder of its own with its `server.ini`, its scripts and its log, so several run next to each other. `--private` keeps a server out of the public list.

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

#### Chat commands and mute for server scripts

- `register_command` gives a server script a command such as `/penalty 7 5`, with a help text and checked arguments, and `Script::command` gets it. The other players don't see it, and the player reads what was wrong with it. `/help` lists the commands of all scripts.
- `mute`, `unmute` and `is_muted` keep a player quiet, also when he comes back.
- The event `OperatorLine` tells what the operator types into the server's window or sends through the remote admin.

As long as a script has commands, text that starts with `/` no longer comes as `Event::Chat`. The server now also drops lines of the chat that are too long for it: a changed game could crash a server with a chat log that way.

Server scripts built with an older version of the SDK have to be built again.

### Fixes

#### No firewall question about `krp-server.exe`

The launcher no longer opens the server's port to the network to check whether it is free, so Windows' firewall doesn't ask about it. A port that another program uses only on the same PC now counts as taken.

#### Refuse too large data from players

A changed game of a player could crash a dedicated server with data that is too large for it. The server hook now drops such data and names the player's number in the log.
