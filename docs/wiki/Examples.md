The repository has complete scripts in [`crates/sdk/examples`](https://github.com/fynnhaupt/krp-script-hook/tree/main/crates/sdk/examples). Each is one file that shows a part of the SDK. Build them to try things out, or copy one as the start of your own script.

## Scripts for players

These run in the game of a player who has the hook.

| Example | Keys | What it shows | SDK features |
| --- | --- | --- | --- |
| [`hello`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/hello.rs) | F6 | The smallest useful script: a text over the picture with the frame rate. | `register_hotkey`, `draw().text`, `elapsed`, the log |
| [`dashboard`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/dashboard.rs) | None | A dashboard while driving: speed in the player's units, engine speed, gear, steering, lap time, flags and start lights. Shows a `logo.png` from the script's folder if there is one. | `kart_state`, `lap_time`, `flags`, `start_lights`, `settings`, `control`, `load_image`, `Draw` |
| [`inspector`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/inspector.rs) | Ctrl+F1 | Logs every event, and a panel whose buttons write into the log what a script can know: karts, tyres, parts, contacts, session, standings, players, track, rules and what is installed. | Nearly all that can be read, `event`, `telemetry`, `Panel` |
| [`menu`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/menu.rs) | Ctrl+F6 | A panel with tabs, checkbox, text field, slider, list and colour that changes a text. Sounds the horn of `horn`, if that runs. | `Panel`, `Ui`, `runs_script`, `send_script_message_to` |
| [`horn`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/horn.rs) | H | A horn that is heard where the kart is, while the engine is quieter. Other scripts can sound it with a message. | `create_sound`, `play_sound`, `PlayingSound`, `hold_volume`, `script_message` |
| [`tuning`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/tuning.rs) | F1 | A panel for the player's kart: power, grip, gravity, driving through walls and other karts, a repair, and a place to come back to. | `set_kart_value`, `hold_world_value`, `reset_kart`, `move_kart`, `set_velocity`, `Panel` |
| [`boosts`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/boosts.rs) | F4, F5, Ctrl+F5 | Lays boost strips and soft areas on the track that push and brake the kart. Ctrl+F5 clears them. | `hold_force`, `release_force`, `telemetry`, `draw_in_world().box_edges` |
| [`garage`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/garage.rs) | Ctrl+F4 | A panel for the pit: loads and saves setups, shows how worn the tyre sets are and fits or renews one. | `saved_setups`, `load_setup`, `load_default_setup`, `save_setup`, `tyre_sets`, `fit_tyre_set`, `renew_tyre_set`, `Panel` |
| [`rough_ground`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/rough_ground.rs) | Ctrl+Shift+F8 | Lets a wheel with force feedback shake on kerbs, grass and sand. Asks for a button of the wheel that switches it, and keeps it in a file. | `add_force_feedback`, `pressed_inputs`, `input_name`, `register_controller_hotkey`, `Surface`, `folder` |
| [`free_camera`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/free_camera.rs) | Ctrl+Shift+F1 | A camera to fly with, by keys and mouse. Hides the dash and names, and P saves a screenshot. | `hold_camera`, `take_input`, `mouse`, `key`, `hold_hud`, `hold_watch_point`, `take_screenshot` |
| [`mirror`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/mirror.rs) | F9, Ctrl+F9 | A rear mirror at the top of the screen, and the race from behind other karts. | `create_inset`, `Picture`, `Viewpoint`, `hold_viewpoint`, `release_camera` |
| [`mascot`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/mascot.rs) | F8, Ctrl+F8 | A cone on the driver's helmet and a blinking lamp on the kart. Ctrl+F8 puts a marshal who waves his flag where the kart stands. | `load_model`, `create_ball`, `attach`, `Mount`, `create_lamp`, `load_animation`, `set_animation` |
| [`party`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/party.rs) | K | Confetti over the kart, a coloured trail behind it, pink tyre smoke, and sparks after each valid lap. | `create_particles`, `ParticleLook`, `burst`, `create_trail`, `hold_effect` |
| [`ghost`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/ghost.rs) | F3 | Records the player's kart and lets a see-through ghost repeat it. | `create_ghost`, `GhostPose`, `kart_look`, `draw_in_world().through_walls()` |
| [`rivals`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/rivals.rs) | Shift+F9 | A race over three laps against three karts that the script drives, with laps, standings and a penalty for driving into them. Needs a test session. | `start_session`, `spawn_kart`, `enter_session`, `drive`, `racing_line`, `grid`, `contacts`, `give_penalty` |
| [`day_and_night`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/day_and_night.rs) | Ctrl+Shift+F6, N | A panel that lets the day pass, changes the weather and starts a race. While N is held, time goes at half speed. | `hold_light`, `hold_weather`, `hold_time`, `start_session`, `end_session`, `Panel` |
| [`highlights`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/highlights.rs) | F7, Ctrl+F7, Ctrl+F3 | Shows the last 10 seconds in slow motion, saves the last 30 seconds as a replay file, and puts on a yellow helmet. | `open_replay`, `set_replay_speed`, `recording`, `save_replay`, `hold_look` |
| [`announcer`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/announcer.rs) | None | Shows the texts and the best lap that the server script `server_announcer` sends. Does nothing without it. | `message`, `send_message`, `state`, `Event::StateChanged` |

F9 is also the game's key for the next song, with Ctrl or Shift held too. `mirror` (F9, Ctrl+F9) and `rivals` (Shift+F9) use it. The log warns about such keys, and both things happen.

## Server scripts

These run on a dedicated server that was started with `krp-server.exe`.

| Example | What it shows | SDK features |
| --- | --- | --- |
| [`server_hello`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_hello.rs) | The smallest useful server script: it logs when the server starts and stops, and each minute how long it has been running. | `load`, `frame`, `unload`, the log |
| [`server_greeter`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_greeter.rs) | Greets every player, and answers the command `/best` with his best lap. | `Event::PlayerJoined`, `send_chat_to`, `register_command`, `command`, `standings` |
| [`server_announcer`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_announcer.rs) | Shows a welcome, each new session and the best lap on the screens of players who run `announcer`, and logs who has seen it. | `Event::CounterpartStarted`, `send_message_to`, `send_message`, `runs_counterpart`, `set_state`, `clear_state` |
| [`server_marshal`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_marshal.rs) | Lets marshals give penalties, mute and ban with commands in the chat, and keeps the banned out for good. Reads `marshals.txt` and `banned.txt` in its folder. | `refuses`, `Command`, `Argument`, `give_penalty`, `drop_to_last`, `ban`, `mute`, `unmute` |
| [`server_votes`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_votes.rs) | Lets the players vote with `/again` on starting the session once more, and stops the game's own polls to kick or ban somebody. | `start_poll`, `Event::PollEnded`, `Event::GamePollStarted`, `stop_game_poll`, `start_session` |
| [`server_track_limits`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_track_limits.rs) | Warns drivers who leave the track with all four wheels, and logs where. | `karts`, `kart_state`, `track_position`, `player_with_number` |
| [`server_showers`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_showers.rs) | Lets a shower pass over the track every quarter of an hour, but not in a race. | `hold_weather`, `set_track_wetness`, `send_chat` |
| [`server_track_rotation`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_track_rotation.rs) | Goes on to the next track after each final, once nobody drives or watches. Kicks who may still be watching. Reads `tracks.txt` in its folder. | `tracks`, `restart_event`, `EventPlan`, `kick` |
| [`server_sprint_cup`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_sprint_cup.rs) | An evening of sprints: a short qualifying, a short race whose first four start in reverse order, and points. The command `/sprint` is for those in `admins.txt`. | `event_settings`, `restart_event`, `starting_grid`, `set_grid`, `standings_of`, `start_session` |
| [`server_ghost_start`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_ghost_start.rs) | Lets everybody drive through the others for the first 15 seconds of a race, with a countdown on the screen. Works only if all drivers have the hook. | `can_act_on`, `hold_kart_value`, `release_kart_value`, `show_text`, `hide_text`, `play_tone` |

## Build an example

You need [Rust](https://www.rust-lang.org/tools/install) and the repository:

```powershell
git clone https://github.com/fynnhaupt/krp-script-hook
cd krp-script-hook
cargo build --release -p krp-script-hook-sdk --example hello
```

The DLL is then at `target\release\examples\hello.dll`. The repository's own settings already put the C runtime into it.

The newest state of the repository can be ahead of the hook that you have installed. If the log says that the script was built for another version of the interface, build the examples of a release instead. Its tag has the version of the SDK, see the [releases](https://github.com/fynnhaupt/krp-script-hook/releases):

```powershell
git checkout krp-script-hook-sdk/v<version>
```

## Install an example

The folder and the DLL must have the same name.

| Kind | Copy the DLL to |
| --- | --- |
| Script for players | `scripts\hello\hello.dll` in the game's folder, the one with `kart.exe` |
| Server script | `scripts\server_hello\server_hello.dll` in the server folder, the one with `server.ini` |

Start the game or the server again afterwards.

`announcer` and `server_announcer` belong together. Scripts can send each other messages over the connection only if they have the same name, so **both** are installed as `announcer`:

```powershell
cargo build --release -p krp-script-hook-sdk --example announcer --example server_announcer
```

| Built DLL | Copy it to |
| --- | --- |
| `announcer.dll` | `scripts\announcer\announcer.dll` in the game's folder |
| `server_announcer.dll` | `scripts\announcer\announcer.dll` in the server folder |

`menu` and `horn` work together too, but in the same game. Install each under its own name.

## Use an example as your own script

Make a project as in [Getting started](Getting-Started#make-the-project), and copy the example's file over `src/lib.rs`. An example depends on nothing but the SDK.

## See also

- [Getting started](Getting-Started) and [Server scripts: getting started](Server-Getting-Started)
- [How scripts work](How-Scripts-Work)
- [Troubleshooting](Troubleshooting): when an example doesn't load
- [API reference on docs.rs](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/)
