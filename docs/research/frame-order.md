# Frame order

- Game version: `release14` (string returned by `0x3be60`)
- Unpacked executable SHA-256: `4f5a129586770e6d92f10481f5a4880335109647f507c81ec9457ac7f7f7121c`
- Source: Hex-Rays export and disassembly, and a [runtime check](#runtime-check). "Observed" was seen in the running game; everything else is read from the code. "Inferred" marks what the code or the numbers suggest without proof.

Where in a frame a script should run and draw, and what it sees there. Terms as in [hook-points.md](hook-points.md), engine calls as in [engine-calls.md](engine-calls.md).

## Best point for each task

"In the forwarder" means the function that replaces the engine dispatcher pointer. "After 66" means: pass 66 on to the engine, and run the script's code when it returns.

| Task of a script | Best point | Why |
| ---------------- | ---------- | --- |
| Update once per frame, read keys, switch screens, call the game | Engine call **868** | It came in every frame of every screen checked, also while paused and loading (observed). No screen function is running yet |
| Read the kart's pose of this frame | At 868 from the **vehicle object** (`0x24CC0`) or with 512; or from the kart slot from **177** on | At 868 the slot is usually a frame old, see [What each point sees](#what-each-point-sees) |
| Set the controls | 494–508, in game event 24 | Right before the physics steps that use them |
| Do something for each physics tick | The plugin callback `RunTelemetry`, or 952 in game event 4 | Every 10 ms of simulated time. Several can come in one frame, or none |
| React to timing and standings | `RaceClassification` (945) and the other race callbacks | Every 30 ms of session time, after the physics |
| Change the camera | Replace the arguments of **177 and 176** | They come after the slots are fresh and before the world is drawn. The pit, the garage and the menu send only 177 |
| Move objects that follow the kart | At 177 | The pose is this frame's, and 66 has not drawn yet |
| Draw in 3D | After **66** | See [rendering.md](rendering.md#after-call-66) |
| Draw in 2D under the HUD | After 66 | Observed on track and in the replay |
| Draw in 2D over the HUD, on track and in the replay | The plugin callback `Draw`, or 948 | The game's widgets still lie over it |
| Draw in 2D in the pit and the garage | After 66; the game's panels lie over it (observed). Over them: event 19 of an own panel, see [ui.md](ui.md#events) | `Draw` does not come there |
| Draw over everything, on every screen | Before `SwapBuffers`: detour `0x2bc3a0`, or replace the import at `0x383070` | No engine call comes between the widgets and the swap. Observed in the menu, pit, track, pause and replay; how to: [hook-points.md](hook-points.md#overlay-before-the-swap) |
| Play or change a sound | 868 | The sound update follows in the same frame. The game's own kart sounds are set later, while drawing, so they reach that update one frame later (read) |
| Load textures or make OpenGL objects | Any of these points | The OpenGL context is current at all of them (observed) |
| Slow work, files, network | A thread of its own that never calls the game | A blocked frame is made up for in one go, see [Long frames](#long-frames) |

At these points a drawing does not reach the picture:

- **Step 2** (game events 24, 4 and 25, so also `RunTelemetry` and `RaceClassification`): the clear in step 4 wipes it (observed).
- **Steps 5 and 6** (247, 868, after 21): the world covers it on track, in the pit, in the garage and in the menu, and the background picture does so while loading (observed). Only in the replay does a drawing after 21 show.

## The frame

The main loop handles all waiting window messages, waits for the frame time, and calls the frame function `0x1aac80` with the time since the last frame in ms. Steps numbered as in [hook-points.md](hook-points.md#main-loop). The markers are values that change in that step; they prove the order in the [runtime check](#runtime-check).

| Step | What | Engine calls in it, in this order | Marker |
| ---- | ---- | --------------------------------- | ------ |
| 1 | Input update `0x2f90a0` | | `0x9788B8` is written again |
| 2a | Server tick, if the game is the server: every 30 ms of its time | 530, 801, 793, 798, 814 | |
| 2b | **Game event 24**: the controls | 490, 516–523, **494**–498, 501–511, 714; within a range not in the order of the numbers | client time `0xE07008`, changed just before |
| 2c | For every full 30 ms: physics steps of world 1 with **game event 4** in between (every 10 ms per kart), then game event 25 | 952, 512, 933 (`RunTelemetry`); then 374, 512, …, **945**, …, 859 | kart's time, vehicle object `0x37F94` |
| 2d | Physics steps for the rest of the time, with game event 4 | 952, 512, 933 | the same |
| 3 | Physics world 3, the kart of the garage | | |
| 4 | Clears the picture | | |
| 5 | Interface update: clicks, keys, buttons. Game event 3 with argument 1 and the panels' events 6–18 and 20 | 734, 247 | `0x96D918` |
| 6 | **Game event 1**: `0x66C828` (frame time) and `0x66C824` are set, then **868**, then `0x66C830`, then the open screen's frame function `0x11a390`, then hotkeys | **868**, those of the screen, 20, 21 | `0x66C824` |
| 7 | Sound update | | `0x6257DC` |
| 8 | Video decoding | | |
| 9 | Interface drawing. First event 5 of every panel, on track with the world, HUD and `Draw`; then the widgets and their events 19 | on track: 246, 164, 512 (slots), 730, kart sounds (654, 659, 653), **177, 176**, 90 …, 417, 672–674, **66**, 946, 947, **948** | |
| 10 | Frame rate and statistics | | `0x621A44`, only while the frame rate is shown |
| 11 | Screenshot | | `0x621A48` goes back to `0` |
| 12, 13 | `SwapBuffers`, then a waiting change of the display mode | | |

- Steps 2b–2d are the client's tick `0x302450`. In a frame of 6 ms, 2c mostly doesn't happen: 945 came 33 times per second, 952 100 times, at 162 frames per second (observed).
- The pose changes only in 2c and 2d. From 868 to the end of the frame it stands still.
- If game event 1 returns non-zero (the last screen was closed), steps 7–13 are skipped.

## What each screen does

Calls per frame, observed; "–" means none came.

| Screen | 868, 20, 21 | 494 (event 24) | 952 (event 4) | 945 (event 25) | World (66) | `Draw` (948) |
| ------ | ----------- | -------------- | ------------- | -------------- | ---------- | ------------ |
| Loading (`connection`) | 1 | –, but 1 in the last loading frame | – | the same | – | – |
| Menu (`home/main_menu`), no session | 1 | – | – | – | 1, step 9, among the widgets | – |
| Pit (`pit/time_trial`) | 1 | **1** | – | every 30 ms | 1, step 9 | – |
| Garage (`pit/setup`) | 1 | **1** | – | every 30 ms | 1, step 9 | – |
| Track (`mtrack`) | 1 | 1 | every 10 ms | every 30 ms | 1, step 9 | 1, step 9 |
| Track with the pause menu | 1 | – | – | – | 1, step 9 | **1**, step 9 |
| Replay of the running session, from the pit (`replay`, argument 0) | 1 | 1 | – | every 30 ms | 1, **step 6** | 1, step 6 |
| Instant replay by a script (`replay`, argument 5) | 1 | 1 | every 10 ms | every 30 ms | 1, step 6 | 1, step 6 |

- **Game event 24 is not a sign of driving.** It comes in every screen while a session is open and not paused, in the menu too if a script opens it over a running session (observed).
- **Pause** stops the whole step 2. `RaceTrackPosition`, `RaceVehicleData` and `Draw` go on; the plugins get `RunStop`, and `RunStart` when it ends (observed). This is the pause of a session without other players, see [game-state.md](game-state.md#pause).
- **Replay.** The calls in step 6 are 950 and 951 first, then the karts, 177, 176, 66, 946, 947, 948, and only then 20 and 21. The replay's own panels follow in step 9, over everything drawn before. Here even something drawn after 21 shows (observed).
- **Menu.** 66 is the last engine call of the frame. Code that waits for the *next* engine call after 66 runs in the next frame, and its drawing is wiped (observed). Draw when 66 returns.
- **Multiplayer track** (`mtrackm`): its panel callback `0x125380` makes the calls in the same order as `0x121100` on `mtrack`: 164, slots, 730, 177, 176, 417, 66, HUD, and the plugin callbacks after it. Read only.

## What each point sees

One frame on track at about 6 m/s, forward coordinate in metres. All values come from the same run, with the window shown. "After" means right before the next engine call. Reading so much made these frames 35 ms long, so every one of them had a game event 25; without it, a frame takes 6 ms.

| Point | Kart (vehicle object `0x24CC0`) | Kart slot (`0x85BC`) | Camera drawn (view, `0x96E9E0`) |
| ----- | ------------------------------- | -------------------- | ------------------------------- |
| 868 | −88.3635 **new** | −88.4108 old | −88.6310 old |
| after 21, after 164 | −88.3635 | −88.4108 old | −88.6310 old |
| after 177 | −88.3635 | −88.3635 **new** | −88.5838 **new** |
| after 66, before `Draw` | −88.3635 | −88.3635 | −88.5838 |
| next frame, after 494 | −88.3635, now old | −88.3635 old | −88.5838 old |
| next frame, in game event 4 | −88.3279, −88.2684: in the middle of the steps | −88.3635 old | −88.5838 old |
| next frame, after 945 | −88.2446: some steps still to come | −88.2446: refreshed by game event 25 | −88.5838 old |
| next frame, 868 | −88.1607 **new** | −88.2446 old | −88.5838 old |

- **At 868 the kart's pose is this frame's, but the slot and the camera are not.** The slot is as old as its last refresh: the last drawing, or game event 25 in the middle of this frame's steps. At 13 m/s and the normal frame rate it was 8 cm behind in most frames, and 3 to 5 cm after a game event 25. In 1 of 42 frames it was not behind at all, because no steps followed the event (observed).
- The slot is refreshed between 164 and 730 (`0x28ef0`; observed: old after 164, new after 730). In the pit it happens in event 5 of the panel too (`0xb8840`), and the pit sends no 730.
- The game's own copy of the camera at `0x66C838` changes after the view: after 177 it was still the old one, after 176 the new one (observed).
- A script that wants this frame's camera reads the matrix from the arguments of 177.
- In a replay the slots are filled inside step 6, before 177. At 868 they can hold the live kart, see [replays.md](replays.md).
- `0x66C828` and `0x66C824` are already new at 868, `0x66C830` (session time) is still the last frame's (observed). In game event 24 all three are old; its argument is the new frame time.

## Long frames

**The game has no upper limit for the frame time.** It hands the full time to the next frame, and the client's tick makes up for it with physics steps. The controls are set once, before all of them.

| Main thread blocked for | Next frame | Observed in that one frame |
| ----------------------- | ---------- | -------------------------- |
| 1.0 s | frame time 1,018 ms, 1,002 in a second try | 1 × event 24, 102 and 100 × event 4, 34 × event 25; 48 and 30 ms to compute |
| 6.0 s | frame time 6,004 ms | 1 × event 24, 601 × event 4, 200 × event 25; 149 ms to compute |

So a script that blocks for a second makes the kart drive on for a second with the controls it had, and the telemetry arrives in one burst. This was seen in a test session; what a server does to a client that was silent that long was not tried.

Moving the window blocks the main loop in the same way, because Windows runs a loop of its own inside `DispatchMessageA`. Observed in the pit with a move started by a window message (`WM_SYSCOMMAND`, `0xF010`) and ended after 2 s with Enter: no frame for 2,006 ms, and the next one had a frame time of 2,004 ms. The command for resizing (`0xF000`) blocked for 2,006 ms too. The window has a title bar but no border to resize it with (style `0x14C00000`), so a player can only move it. Hooks in the frame, the swap included, get no call in that time; a thread of its own runs on.

### Loading

- The `connection` screen loads in pieces. Its panel callback `0xc5700` gets the client's state (828) in event 5, so in step 9, and calls `0x87260`, which does **one piece per frame** and returns the name of the stage. In between, 868 comes as usual.
- The blocks over 30 ms came after a call 828 and before the next traced call of the following frame, so in that callback (inferred). One is elsewhere: about 0.5 s passed in the last loading frame, between its game event 24 and the interface update (observed on both tracks; on `essay` it was after game event 25).
- The first engine call 868 came 0.12–0.19 s after the plugin's `Startup`.

Observed with `c_kf1` in two starts each; the files had been loaded before, so a first start is slower (inferred):

| | `krptest` | `essay` (stock) |
| - | --------- | --------------- |
| From `Startup` to the pit | 2.4–2.6 s | 3.3–3.6 s |
| Longest block | 1.1–1.2 s | 1.1–1.2 s |
| Next longest | 0.5–0.6 s | 0.8–0.9 s, 0.5 s |

The first `RaceAddEntry` came at the end of the longest block. Changing the screen blocks too, inside the call that changes it:

| Change | Blocked |
| ------ | ------- |
| Pit → track, from `RunInit` on | 0.19–0.22 s |
| Pit → garage | 0.13 s |
| Track → instant replay | 0.07 s |
| Pit → menu | 0.7–0.9 s |

After a load the session time jumps by the time it took, by the rule above. A script should not take a long frame for an error, and should limit the frame time it feeds into its own animations.

## Minimised and in the background

- **Everything goes on**, with the same calls in the same order: frames, physics, world, `Draw`, sound calls (observed). Nothing in the main loop asks whether the window is active; only the title changes.
- **The frame rate stays**: 164 per second in a window shown from the start, 162–163 minimised, 162 restored but not in front (observed, frame cap 200, which a wait in whole ms turns into about 165). In other runs with several games it fell to 62, see [rendering.md](rendering.md#frame-timing).
- **Keyboard and controllers don't arrive** in the background, see [input.md](input.md).
- **Fullscreen** (`fullscreen` 1) minimises itself when it loses the focus (`WM_ACTIVATEAPP` in `0x1a6d10`).
- **The size of the picture is read once**, when the window is made (`0x1a6f70`, into `0x66B9C8` and `0x66BE70`). No later change of the window updates it: after `SetWindowPos` the picture stays 1280 × 720 and sits at the bottom left; a smaller window cuts it off at the top and right, a larger one is black there (observed). Only a rebuild of the window does, see below.

| Window | Size at `0x66B9C8` | Screenshot (29) |
| ------ | ------------------ | --------------- |
| Shown at the start | 1280 × 720 | A picture |
| Shown at the start, minimised later | 1280 × 720 | A black picture |
| **Started minimised** | **0 × 0**, also after it is restored | **The game ends at once**, without `Shutdown` for the plugins; a file of 0 bytes stays behind |

The last row happened four times in four tries. The JPEG library stops at a picture without width or height (`0x2e1710`), and its error function `0x2ce840` calls `exit(1)`, so the normal shutdown never runs (read). A script should check `0x66B9C8` before it sends 29.

**A window that was started minimised stays black after it is restored** (observed in four starts): its client area is 1280 × 720 again, but the viewport stays 0 × 0. An overlay before the swap that sets its own viewport shows, on black. Writing the size into `0x66B9C8` and `0x66BE70` does not help.

To repair it, write `4` into the `int` at `0x66BE58` (how to show the window, `7` after such a start) and `1` into `0x3EF4C4`. At the end of the frame the game makes window, OpenGL context and sound device anew (`0x1aaf60`). Then the picture was complete, with the right viewport and `1280` and `720` at the two addresses (observed three times, in the pit). The window handle at `0x66BE60` changes; what else a rebuild means: [lifetimes.md](lifetimes.md).

## Runtime check

Runtime check (2026-12-22, `release14`; Steam's `kart.exe` with the [probe](../../crates/probe/src/lib.rs), kart `c_kf1`, alone, on the test track and twice on `essay`). Seven sessions, minimised and shown; the last two were an independent repeat.

Method:

- **Order.** On each screen, `counts` gave the engine calls that come, then `trace` logged the next two of each, all requested at the same 868. The order of the log is the order of the calls.
- **Steps without engine calls.** At 15 points of one frame, each the first engine call after one named here, the probe read the markers from [The frame](#the-frame), the time from `QueryPerformanceCounter`, the poses, the camera and `wglGetCurrentContext`. Expected if the order is right: each marker changes between the two points around its step, and nowhere else.
- **Drawing.** Rectangles of a different colour were drawn at each point with 241, then a screenshot was taken.
- **Long frames.** The probe called `Sleep` at 868.
- **Loading.** The commands were written to `commands.txt` in the probe's folder as soon as its `log.txt` appeared, so it logged every frame from the first 868 on: `sample 0 0x66C824 i32 4`, `trace 828 400`, `trace 734 500`.

Probe commands to repeat it:

| Check | Commands |
| ----- | -------- |
| Calls per frame | `counts`, `wait 1000`, `counts`: divide by the number of 868 |
| Order | `trace <id> 2` for every id that `counts` showed, in one `send` |
| Drawing | `after 66 engine 241 f:0.32 f:0.30 f:0.39 f:0.40 i:0xFF00FF00`, the same for other ids with another place and colour, `wait 100`, `shot <folder>`, `wait 400`, `after off` |
| Pose at 868 | `sample 0 kart+0x24CCC f32`, `sample 0 slot+0x85C8 f32`, `wait 250`, `sample off` |
| Pose elsewhere | `after 730 peek slot+0x85C8 f32` and the like, `wait 200`, `after off` |
| Long frame | `counts`, `call [0x383178] 1000` (`Sleep`), `wait 1`, `counts` |
| Garage; back to the pit | `call 0x11a5d0 s:pit/setup 0`; `call 0x11aa10` |
| Replay from the pit; instant replay on track | `call 0x11a5d0 s:replay 0`; `call 0x11a5d0 s:replay 5` |
| Pause on and off, by the Esc key | `poke 0x979529 i8 -128`, `wait 100`, `poke 0x979529 i8 0` |
| Menu without a session, from the pit | in one `send`: `call 0x11aa10`, `poke 0x5722E0 i32 0`, `call 0x11ad70 s:ui s:home/main_menu 0` |
| Menu over the session, from the pit | the last of these alone |

Observed:

- Two complete rounds of markers, minimised and shown, agreed with the table. Between the last call before `Draw` and the first of the next frame, `0x621A44` went up by one, `0x621A48` from 1 to 0 and `0x9788B8` was written again. Then changed, in this order: `0xE07008`, the kart's time, `0x96D918` and `0x66C824`, `0x6257DC`.
- On track, a rectangle after 66 and one just before `Draw` showed in full colour, and the pause menu lay over both; those at 868, after 21, 177, 714, 933, 859 and 247, and after 948 (which here means in the next frame), did not show.
- In the pit and the garage, only the one after 66 showed, through the half-transparent panels, so it lies under them.
- In both kinds of replay, those after 66, before `Draw` and after 21 showed.
- In the menu and on the loading screen none showed.
- The context was the same at all points.
- In four frames timed on track with the window shown, the time from after 177 to after 66 was 0.7–0.9 ms, and `Draw`, widgets, swap and the wait together 0.7–3.2 ms. The probe's logging is part of these numbers.

Not covered:

- Sessions with other players, a dedicated server, VR, fullscreen, saved replays, and the screens not in the table.
- The probe runs code before the *next* engine call, not when a call returns, so "draw when 66 returns" in the menu is derived.
- Steps 3, 4, 8, 12 and 13 have no marker. Their place is read, and for 4 it also follows from the drawing check.

## Unknowns

- What the other players see when a client is dropped. For a block of 5 s see [two-drivers.md](two-drivers.md#what-the-other-player-sees).
- Whether dragging the title bar with the mouse blocks just like the move by keyboard messages. A posted mouse move command ended at once, because no button was held.
- How long the first load after a restart of the PC takes.
