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
