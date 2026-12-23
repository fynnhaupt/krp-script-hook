//! The script that the tests of the hook load. It does what the lines of the file `commands.txt`
//! say, which a test puts into its folder: misbehaving too. Those of `opened.txt` it does when an event
//! opens. Words in quotes stay together.
//! A message with the name `do` is such a line. Those of `load.txt` it does while it starts, and with a
//! file `hear.txt` it logs which other scripts start and stop.

mod dash;
mod garage;
mod pads;
mod pictures;
mod stream;

use krp_script_hook_sdk::{
    Aid, Align, Camera, Color, Conditions, Context, Control, ControllerInput, EffectLook, Event,
    Focus, Font, GameEffect, GameSound, Ghost, GhostPose, Hotkey, HudPart, Image, Inset,
    KartControls, KartLook, KartPart, KartValue, Key, Lamp, LampLight, Light, Mount, Offence,
    ParticleImage, ParticleLook, Particles, Playback, PlayingSound, Pose, Result, Script,
    SessionKind, SessionPlan, SetupChange, SetupItem, Sound, SoundGroup, SpawnedKart, Telemetry,
    TimeSpan, Trail, TrailLook, Vec3, ViewValue, Weather, WorldObject, WorldValue, script,
};

use dash::Dash;
use pads::Pads;
use stream::{Check, Stream};

struct TestScript {
    frames: u32,
    /// Draws every kind of shape while there is one
    picture: Option<Image>,
    /// Logs what comes while it has the input
    has_input: bool,
    world: World,
    sounds: Sounds,
    insets: Vec<Inset>,
    stream: Option<Stream>,
    check: Check,
    dash: Dash,
    pads: Pads,
}

/// What the test has put into the world.
#[derive(Default)]
struct World {
    objects: Vec<WorldObject>,
    lamps: Vec<Lamp>,
    particles: Vec<Particles>,
    trails: Vec<Trail>,
    karts: Vec<SpawnedKart>,
    ghosts: Vec<Ghost>,
    /// Where to draw every kind of shape
    marks: Option<Vec3>,
    /// The player's last poses, which the first ghost repeats
    recorded: Vec<GhostPose>,
    is_recording: bool,
}

/// Every function that draws, with the corners and the middle of the screen marked.
fn draw(context: &Context, picture: &Image) {
    let draw = context.draw();
    let width = draw.width();
    let size = 20.0;
    for (x, y) in [
        (0.0, 0.0),
        (width - size, 0.0),
        (0.0, 1080.0 - size),
        (width - size, 1080.0 - size),
    ] {
        draw.rectangle((x, y), size, size, Color::RED);
    }
    let middle = width / 2.0;
    draw.circle((middle, 540.0), 100.0, Color::BLUE.alpha(0.5));
    draw.line(
        (middle - 100.0, 540.0),
        (middle + 100.0, 540.0),
        4.0,
        Color::WHITE,
    );
    draw.image(picture, (middle + 150.0, 440.0), 200.0, 200.0, Color::WHITE);
    let text = "Kart ÄÖÜ € 漢字 12345";
    for (row, (font, align)) in [
        (Font::NORMAL, Align::LEFT),
        (Font::BOLD, Align::CENTER),
        (Font::MONO, Align::RIGHT),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 700.0 + 50.0 * row as f32;
        draw.text_with((middle, y), 40.0, Color::YELLOW, font, align, text);
    }
    let measured = draw.text_width(40.0, Font::NORMAL, text);
    draw.rectangle((middle, 742.0), measured, 3.0, Color::GREEN);
}

#[expect(unconditional_recursion, reason = "the test wants the overflow")]
fn overflow(depth: usize) -> usize {
    let filler = std::hint::black_box([depth; 64]);
    overflow(depth + 1) + filler[depth % 64]
}

/// Overflows inside a call to the hook, unless the hook takes care.
#[expect(unconditional_recursion, reason = "the test wants the overflow")]
fn recurse(context: &mut Context) {
    // Keeps the number of levels, and so of lines in the log, small
    std::hint::black_box([0_u8; 4096]);
    context.log().info("deeper");
    let _ = context.register_hotkey(Key::F6);
    recurse(context);
    std::hint::black_box(context);
}

/// Replays and looks: a word for the function, then its arguments.
fn change_replay(context: &mut Context, arguments: &[String]) -> Option<String> {
    let word = |index: usize| arguments.get(index + 1).map(String::as_str);
    let number = |index: usize| word(index)?.parse::<f32>().ok();
    let karts = context.karts();
    let player = karts.iter().find(|kart| kart.is_player).or(karts.first());
    let kart = player.map_or(-1, |kart| kart.number);
    let result = match arguments.first()?.as_str() {
        "recording" => return Some(format!("{:?}", context.recording())),
        "save" => {
            let part = number(1).zip(number(2));
            let part = part.map(|(start, end)| TimeSpan { start, end });
            context.save_replay(word(0)?, part)
        }
        "replay" => return Some(format!("{:?}", context.replay())),
        "open" => context.open_replay(),
        "file" => context.open_replay_file(word(0)?),
        "close" => context.close_replay(),
        "seek" => context.seek_replay(number(0)?),
        "speed" => context.set_replay_speed(number(0)?),
        "watch" => context.watch_kart(number(0)? as i32),
        "cameras" => return Some(format!("{:?}", context.replay_cameras())),
        "camera" => context.set_replay_camera(number(0)? as usize),
        "kart" => return Some(format!("{:?}", context.kart_look(kart))),
        "look" => {
            let mut look = context.kart_look(kart)?;
            for pair in arguments[1..].chunks(2) {
                let [name, value] = pair else { return None };
                let value = value.trim_matches('-').into();
                match name.as_str() {
                    "kart" => look.kart = value,
                    "bodywork" => look.bodywork = value,
                    "paint" => look.paint = value,
                    "helmet" => look.helmet = value,
                    "helmet_paint" => look.helmet_paint = value,
                    "suit" => look.suit_paint = value,
                    "dash" => look.dash = value,
                    "number" => look.plate_number = value.parse().ok()?,
                    _ => return None,
                }
            }
            context.hold_look(kart, &look)
        }
        "unlook" => {
            context.release_look(kart);
            Ok(())
        }
        "paints" => context.hold_paints(kart, &arguments[1..]),
        "unpaints" => {
            context.release_paints(kart);
            Ok(())
        }
        "ghost" => {
            let look = context.kart_look(kart)?;
            let state = context.kart_state(kart)?;
            context.create_ghost(&look).map(|mut ghost| {
                let mut pose = state.pose;
                pose.position = pose.point(Vec3::new(2.0, 0.0, 0.0));
                ghost.place(&GhostPose {
                    pose,
                    ..GhostPose::default()
                });
                // Until the event closes
                std::mem::forget(ghost);
            })
        }
        _ => return None,
    };
    Some(result.map_or_else(|error| format!("ERROR {error}"), |()| "ok".into()))
}

/// The HUD, the view and pictures: a word for the function, then its numbers.
fn change_view(context: &mut Context, arguments: &[String]) -> Option<String> {
    let word = |index: usize| arguments.get(index + 1).map(String::as_str);
    let number = |index: usize| word(index)?.parse::<f32>().ok();
    let whole = |index: usize| Some(number(index)? as i32);
    let result = match arguments.first()?.as_str() {
        // hud part is_shown
        "hud" => context.hold_hud(HudPart(whole(0)?), number(1)? != 0.0),
        "unhud" => {
            context.release_hud(HudPart(whole(0)?));
            Ok(())
        }
        // hold value amount
        "hold" => context.hold_view_value(ViewValue(whole(0)?), number(1)?),
        "unhold" => {
            context.release_view_value(ViewValue(whole(0)?));
            Ok(())
        }
        // hide kart part
        "hide" => context.hold_hidden(whole(0)?, KartPart(whole(1)?)),
        "unhide" => {
            context.release_hidden(whole(0)?, KartPart(whole(1)?));
            Ok(())
        }
        "shot" => context.take_screenshot(word(0)?),
        "watch" => context.hold_watch_point(Vec3::new(number(0)?, number(1)?, number(2)?)),
        "unwatch" => {
            context.release_watch_point();
            Ok(())
        }
        _ => return None,
    };
    Some(match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => format!("ERROR {error}"),
    })
}

/// Weather, light, time, sessions and the chat: a word for the function, then its arguments.
fn change_session(context: &mut Context, arguments: &[String]) -> Option<String> {
    let number = |index: usize| arguments.get(index + 1)?.parse::<f32>().ok();
    let result = match arguments.first()?.as_str() {
        "weather" => return Some(format!("{:?}", context.weather())),
        "sky" => {
            let mut weather = Weather::new(Conditions(number(0)? as i32));
            weather.wetness = number(1).unwrap_or(weather.wetness);
            weather.wind_speed = number(2).unwrap_or(0.0);
            weather.air_temperature = number(3).unwrap_or(weather.air_temperature);
            context.hold_weather(&weather)
        }
        "unsky" => {
            context.release_weather();
            Ok(())
        }
        "light" => return Some(format!("{:?}", context.light())),
        "hour" => context.hold_light(&Light::at_hour(number(0)?)),
        "unhour" => {
            context.release_light();
            Ok(())
        }
        "time" => context.hold_time(number(0)?),
        "untime" => {
            context.release_time();
            Ok(())
        }
        "pause" => context.hold_pause(),
        "unpause" => {
            context.release_pause();
            Ok(())
        }
        "race" => context.start_session(&SessionPlan {
            has_warmup_lap: number(1).is_some_and(|flag| flag != 0.0),
            has_rolling_start: number(2).is_some_and(|flag| flag != 0.0),
            ..SessionPlan::race(number(0)? as i32)
        }),
        "timed" => context.start_session(&SessionPlan::timed(
            SessionKind(number(0)? as i32),
            number(1)? as i32,
        )),
        "end" => {
            context.end_session();
            Ok(())
        }
        "grid" => {
            let grid = context.grid();
            return Some(format!("{} {:?}", grid.len(), grid.first()));
        }
        "now" => return Some(format!("{:?} {}", context.session(), context.is_paused())),
        "chat" => return Some(format!("{:?}", context.chat())),
        "standings" => {
            for driver in context.drivers() {
                context.log().info(format!("{driver:?}"));
            }
            for standing in context.standings() {
                context.log().info(format!("{standing:?}"));
            }
            Ok(())
        }
        "laps" => {
            for lap in context.laps(number(0)? as i32) {
                context.log().info(format!("{lap:?}"));
            }
            Ok(())
        }
        "penalty" => context.give_penalty(
            number(0)? as i32,
            Offence(number(1)? as i32),
            number(2)? as u32,
        ),
        "last" => context.drop_to_last(number(0)? as i32, Offence(number(1)? as i32)),
        "show" => context.show_chat(arguments.get(1)?, arguments.get(2)?, Color::GREEN),
        "send" => context.send_chat(arguments.get(1)?),
        _ => return None,
    };
    Some(match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => format!("ERROR {error}"),
    })
}

/// What the test plays.
#[derive(Default)]
struct Sounds {
    made: Vec<Sound>,
    playing: Vec<PlayingSound>,
}

/// Plays and changes sounds: a word for the function, then its numbers. Kart 0 stands for all.
fn change_sounds(
    sounds: &mut Sounds,
    context: &mut Context,
    arguments: &[String],
) -> Option<String> {
    const RATE: u32 = 48_000;
    let numbers: Vec<f32> = arguments
        .iter()
        .skip(1)
        .filter_map(|text| text.parse().ok())
        .collect();
    let number = |index: usize| numbers.get(index).copied();
    let kart = |index: usize| Some(number(index)? as i32).filter(|kart| *kart != 0);
    let sample = |index: usize| {
        number(index)
            .filter(|index| *index >= 0.0)
            .map(|index| index as usize)
    };
    let playback = |first: usize| {
        let mut playback = Playback {
            volume: number(first).unwrap_or(1.0),
            pitch: number(first + 1).unwrap_or(1.0),
            ..Playback::default()
        };
        if let (Some(x), Some(y), Some(z)) =
            (number(first + 2), number(first + 3), number(first + 4))
        {
            playback.is_placed = true;
            playback.position = Vec3::new(x, y, z);
        }
        playback
    };
    let result = match arguments.first()?.as_str() {
        // tone frequency seconds
        "tone" => {
            let step = std::f32::consts::TAU * number(0)? / RATE as f32;
            let samples: Vec<f32> = (0..(number(1)? * RATE as f32) as usize)
                .map(|index| 0.5 * (index as f32 * step).sin())
                .collect();
            context
                .create_sound(&samples, RATE, 1)
                .map(|sound| sounds.made.push(sound))
        }
        "file" => context
            .load_sound(arguments.last()?)
            .map(|sound| sounds.made.push(sound)),
        "play" => context
            .play_sound(sounds.made.get(number(0)? as usize)?, &playback(1))
            .map(|playing| sounds.playing.push(playing)),
        "loop" => context
            .play_sound(sounds.made.get(number(0)? as usize)?, &playback(1).looped())
            .map(|playing| sounds.playing.push(playing)),
        "change" => {
            let playing = sounds.playing.get_mut(number(0)? as usize)?;
            playing.change(&playback(1));
            Ok(())
        }
        "playing" => {
            let playing: Vec<_> = sounds
                .playing
                .iter()
                .map(PlayingSound::is_playing)
                .collect();
            return Some(format!("{playing:?} music {}", context.is_music_playing()));
        }
        "stop" => {
            sounds.playing.drain(..).for_each(PlayingSound::stop);
            context.stop_music();
            Ok(())
        }
        "drop" => {
            sounds.made.clear();
            Ok(())
        }
        "music" => context.play_music(arguments.last()?, 1.0),
        "musicvolume" => {
            context.set_music_volume(number(0)?);
            Ok(())
        }
        "volume" => context.hold_volume(kart(0), SoundGroup(number(1)? as i32), number(2)?),
        "unvolume" => {
            context.release_volume(kart(0), SoundGroup(number(1)? as i32));
            Ok(())
        }
        // replace kart what sample sound
        "replace" => context.replace_sound(
            kart(0),
            GameSound(number(1)? as i32),
            sample(2),
            sounds.made.get(number(3)? as usize)?,
        ),
        "restore" => {
            context.restore_sound(kart(0), GameSound(number(1)? as i32), sample(2));
            Ok(())
        }
        _ => return None,
    };
    Some(match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => format!("ERROR {error}"),
    })
}

/// Every function that draws in the world, around a place.
fn draw_in_world(context: &Context, at: Vec3, picture: Option<&Image>) {
    let draw = context.draw_in_world();
    let point = |x, y, z| at + Vec3::new(x, y, z);
    draw.line(
        point(-2.0, 0.0, 0.0),
        point(2.0, 0.0, 0.0),
        0.05,
        Color::RED,
    );
    draw.through_walls().line(
        point(-2.0, 0.3, 0.0),
        point(2.0, 0.3, 0.0),
        0.05,
        Color::YELLOW,
    );
    draw.triangle(
        [
            point(-2.0, 0.5, 0.0),
            point(-1.0, 0.5, 0.0),
            point(-1.5, 1.3, 0.0),
        ],
        Color::GREEN,
    );
    let floor = [
        point(-2.0, 0.0, -2.0),
        point(-2.0, 0.0, -1.0),
        point(2.0, 0.0, -1.0),
        point(2.0, 0.0, -2.0),
    ];
    draw.surface(floor, Color::BLUE.alpha(0.5));
    draw.box_edges(
        &Pose::upright(point(0.0, 1.0, 0.0), 30.0),
        Vec3::new(1.0, 0.5, 1.0),
        0.03,
        Color::WHITE,
    );
    draw.text(point(0.0, 1.8, 0.0), 0.4, Color::WHITE, "Kart ÄÖÜ 12");
    if let Some(picture) = picture {
        draw.sprite(picture, point(1.5, 1.0, 0.0), 0.8, 0.8, Color::WHITE);
        let wall = [
            point(3.0, 1.5, 0.0),
            point(3.0, 0.5, 0.0),
            point(4.0, 0.5, 0.5),
            point(4.0, 1.5, 0.5),
        ];
        draw.image(picture, wall, Color::WHITE);
    }
    if let Some(screen) = context.on_screen(point(0.0, 1.8, 0.0)) {
        context.draw().circle(screen, 4.0, Color::RED);
    }
}

/// Changes the world: a word for the function, then its numbers.
fn change_world(world: &mut World, context: &mut Context, arguments: &[String]) -> Option<String> {
    let numbers: Vec<f32> = arguments
        .iter()
        .skip(1)
        .filter_map(|text| text.parse().ok())
        .collect();
    let number = |index: usize| numbers.get(index).copied();
    let vector = |first: usize| {
        Some(Vec3::new(
            number(first)?,
            number(first + 1)?,
            number(first + 2)?,
        ))
    };
    let pose = |first: usize| {
        Some(Pose::upright(
            vector(first)?,
            number(first + 3).unwrap_or(0.0),
        ))
    };
    let size = Vec3::new(2.0, 1.0, 0.5);
    let color = Color::RED;
    let look = context
        .player_kart()
        .and_then(|kart| context.kart_look(kart.number));
    let result = match arguments.first()?.as_str() {
        "camera" => context.hold_camera(&Camera::looking_at(vector(0)?, vector(3)?, number(6)?)),
        "uncamera" => {
            context.release_camera();
            Ok(())
        }
        "seen" => return Some(format!("{:?}", context.camera())),
        "cameras" => {
            for (index, name) in context.game_cameras().iter().enumerate() {
                let camera = context.game_camera(index);
                let place = camera.map(|camera| (camera.pose.position, camera.field_of_view));
                context.log().info(format!("{index} {name} {place:?}"));
            }
            Ok(())
        }
        "onboard" => {
            let camera = context.game_camera(number(0)? as usize)?;
            context.hold_camera(&camera)
        }
        "marks" => {
            world.marks = vector(0);
            Ok(())
        }
        "box" => context
            .create_box(&pose(0)?, size, color)
            .map(|new| world.objects.push(new)),
        "ball" => context
            .create_ball(vector(0)?, 0.5, color)
            .map(|new| world.objects.push(new)),
        "cylinder" => context
            .create_cylinder(&pose(0)?, 0.3, 1.0, color.alpha(0.5))
            .map(|new| world.objects.push(new)),
        "model" => context
            .load_model(arguments.last()?, &pose(0)?)
            .map(|new| world.objects.push(new)),
        "solid" => context
            .create_solid_box(&pose(0)?, size)
            .map(|new| world.objects.push(new)),
        "put" => {
            world.objects.get_mut(number(0)? as usize)?.place(&pose(1)?);
            Ok(())
        }
        "fade" => {
            world
                .objects
                .get_mut(number(0)? as usize)?
                .set_opacity(number(1)?);
            Ok(())
        }
        "drop" => {
            let _ = world.objects.remove(number(0)? as usize);
            Ok(())
        }
        "unspawn" => {
            let _ = world.karts.remove(number(0)? as usize);
            Ok(())
        }
        // lamp x y z strength radius [direction x y z angle]
        "lamp" => context
            .create_lamp(&lamp(&numbers)?)
            .map(|new| world.lamps.push(new)),
        "relamp" => {
            world
                .lamps
                .get_mut(number(0)? as usize)?
                .set(&lamp(&numbers[1..])?);
            Ok(())
        }
        "object" => return change_object(world, context, &arguments[1..]),
        "effect" => return change_effect(world, context, &arguments[1..]),
        "free" => {
            *world = World::default();
            Ok(())
        }
        "ray" => {
            for hit in context.cast_ray(vector(0)?, vector(3)?, number(6)?) {
                context.log().info(format!("{hit:?}"));
            }
            Ok(())
        }
        "look" => return Some(format!("{look:?}")),
        "spawn" => context
            .spawn_kart(&look?, vector(0)?, number(3)?)
            .map(|new| {
                context.log().info(format!("kart {}", new.number()));
                world.karts.push(new);
            }),
        "kart" => {
            let kart = world.karts.first()?.number();
            return change(context, kart, &arguments[1..]);
        }
        // Another kart in another bodywork: spawnas x y z heading b_kz1 na
        "spawnas" => {
            let [.., kart, bodywork] = arguments else {
                return None;
            };
            let look = KartLook {
                kart: kart.as_str().into(),
                bodywork: bodywork.as_str().into(),
                ..KartLook::default()
            };
            context
                .spawn_kart(&look, vector(0)?, number(3)?)
                .map(|new| world.karts.push(new))
        }
        // Two karts in one frame, and the first of them again
        "both" => {
            let [first, second] = [0, 1].map(|index| world.karts.get(index));
            let [first, second] = [first?.number(), second?.number()];
            let there = pose(4)?;
            context
                .move_kart(first, &pose(0)?)
                .and_then(|()| context.move_kart(second, &there))
                .and_then(|()| context.set_angular_velocity(first, Vec3::new(0.0, 1.0, 0.0)))
        }
        "lookof" => return Some(format!("{:?}", context.kart_look(number(0)? as i32))),
        "drive" => {
            let controls = KartControls {
                steer: number(1)?,
                throttle: number(2)?,
                brake: number(3)?,
                ..KartControls::default()
            };
            world.karts.get_mut(number(0)? as usize)?.drive(controls);
            Ok(())
        }
        "control" => {
            let own = world.karts.get_mut(number(0)? as usize)?;
            own.set_control(Control(number(1)? as i32), number(2)?)
        }
        "aid" => {
            let own = world.karts.get_mut(number(0)? as usize)?;
            own.set_aid(Aid(number(1)? as i32), number(2)? != 0.0)
        }
        // Into the session with a name and a race number: enter 0 7 Zoe
        "enter" => {
            let name = arguments.get(3)?;
            let kart = world.karts.get_mut(number(0)? as usize)?;
            kart.enter_session(name, number(1)? as i32)
        }
        "leave" => {
            world.karts.get_mut(number(0)? as usize)?.leave_session();
            Ok(())
        }
        "ghost" => context
            .create_ghost(&look?)
            .map(|new| world.ghosts.push(new)),
        "haunt" => {
            let ghost = world.ghosts.get_mut(number(0)? as usize)?;
            ghost.set_opacity(number(1)?);
            ghost.place(&GhostPose {
                steering: number(6).unwrap_or(0.0),
                front_wheels: number(7).unwrap_or(0.0),
                ..GhostPose::from(pose(2)?)
            });
            Ok(())
        }
        "record" => {
            world.is_recording = number(0)? != 0.0;
            Ok(())
        }
        _ => return None,
    };
    Some(match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => format!("ERROR {error}"),
    })
}

fn lamp(numbers: &[f32]) -> Option<LampLight> {
    let number = |index: usize| numbers.get(index).copied();
    let strength = number(3)?;
    Some(LampLight {
        position: Vec3::new(number(0)?, number(1)?, number(2)?),
        color: Color::rgb(strength, strength, strength),
        radius: number(4)?,
        direction: Vec3::new(
            number(5).unwrap_or_default(),
            number(6).unwrap_or_default(),
            number(7).unwrap_or_default(),
        ),
        angle: number(8).unwrap_or_default(),
    })
}

/// Particles, trails and the game's own effects: a word for the function, then names and numbers.
fn change_effect(world: &mut World, context: &mut Context, arguments: &[String]) -> Option<String> {
    let [function, rest @ ..] = arguments else {
        return None;
    };
    let name = rest.first().map(String::as_str).unwrap_or_default();
    let numbers: Vec<f32> = rest.iter().filter_map(|text| text.parse().ok()).collect();
    let number = |index: usize| numbers.get(index).copied();
    let vector = |first: usize| {
        Some(Vec3::new(
            number(first)?,
            number(first + 1)?,
            number(first + 2)?,
        ))
    };
    // `0` is the player's
    let player = context.player_kart().map(|kart| kart.number);
    let kart = |index: usize| match number(index)? as i32 {
        0 => player,
        number => Some(number),
    };
    let color = |first: usize| {
        let color = Color::rgb(number(first)?, number(first + 1)?, number(first + 2)?);
        Some(color.alpha(number(first + 3)?))
    };
    let ready = |name: &str| {
        Some(match name {
            "smoke" => (ParticleImage::SMOKE, ParticleLook::SMOKE),
            "exhaust" => (ParticleImage::EXHAUST, ParticleLook::SMOKE),
            "dust" => (ParticleImage::DUST, ParticleLook::DUST),
            "sparks" => (ParticleImage::GLOWING, ParticleLook::SPARKS),
            "confetti" => (ParticleImage::PLAIN, ParticleLook::CONFETTI),
            _ => return None,
        })
    };
    let result = match function.as_str() {
        // new <kind> x y z [red green blue alpha]
        "new" => {
            let (image, mut look) = ready(name)?;
            if let Some(color) = color(3) {
                look.start_color = color;
                look.end_color = color.alpha(look.end_color.alpha);
            }
            context
                .create_particles(image, &look, &Pose::upright(vector(0)?, 0.0))
                .map(|new| world.particles.push(new))
        }
        // file <path> x y z frames
        "file" => {
            let image = ParticleImage {
                path: name,
                frames: number(3)? as u32,
                glows: false,
            };
            context
                .create_particles(image, &ParticleLook::DUST, &Pose::upright(vector(0)?, 0.0))
                .map(|new| world.particles.push(new))
        }
        // full count size x y z distance: sources with as many particles as there is room for
        "full" => {
            let size = number(1)?;
            let most = (2_000.0 / (size * size)).min(1_000.0).floor();
            let look = ParticleLook {
                rate: most / 4.0,
                life: 4.0,
                start_size: size,
                end_size: size,
                area: Vec3::new(4.0, 2.0, 4.0),
                ..ParticleLook::SMOKE
            };
            for index in 0..number(0)? as u32 {
                let at = vector(2)? + Vec3::new(index as f32 * number(5)?, 0.0, 0.0);
                match context.create_particles(ParticleImage::SMOKE, &look, &Pose::upright(at, 0.0))
                {
                    Ok(new) => world.particles.push(new),
                    Err(error) => return Some(format!("ERROR {error}")),
                }
            }
            Ok(())
        }
        // look <kind> number rate size gravity
        "look" => {
            let (_, look) = ready(name)?;
            let look = ParticleLook {
                rate: number(1)?,
                end_size: number(2)?,
                gravity: number(3)?,
                ..look
            };
            world.particles.get_mut(number(0)? as usize)?.set(&look)
        }
        "burst" => {
            let count = number(1)? as u32;
            world.particles.get_mut(number(0)? as usize)?.burst(count);
            Ok(())
        }
        "place" => {
            let pose = Pose::upright(vector(1)?, 0.0);
            world.particles.get_mut(number(0)? as usize)?.place(&pose);
            Ok(())
        }
        // attach number kart mount x y z
        "attach" => world.particles.get_mut(number(0)? as usize)?.attach(
            kart(1)?,
            Mount(number(2)? as i32),
            &Pose::upright(vector(3)?, 0.0),
        ),
        // on number object x y z
        "on" => {
            let object = world.objects.get(number(1)? as usize)?;
            let pose = Pose::upright(vector(2)?, 0.0);
            let source = world.particles.get_mut(number(0)? as usize)?;
            source.attach_to(object, &pose)
        }
        "drop" => {
            let _ = world.particles.remove(number(0)? as usize);
            Ok(())
        }
        // trail width life red green blue alpha
        "trail" => context
            .create_trail(&TrailLook {
                width: number(0)?,
                life: number(1)?,
                color: color(2)?,
            })
            .map(|new| world.trails.push(new)),
        // follow number kart mount x y z
        "follow" => world.trails.get_mut(number(0)? as usize)?.attach(
            kart(1)?,
            Mount(number(2)? as i32),
            &Pose::upright(vector(3)?, 0.0),
        ),
        "extend" => {
            let trail = world.trails.get_mut(number(0)? as usize)?;
            trail.extend(vector(1)?, Vec3::new(0.0, 1.0, 0.0));
            Ok(())
        }
        "end" => {
            world.trails.get_mut(number(0)? as usize)?.end();
            Ok(())
        }
        // hold effect amount size life red green blue alpha
        "hold" => context.hold_effect(
            GameEffect(number(0)? as i32),
            &EffectLook {
                amount: number(1)?,
                size: number(2)?,
                life: number(3)?,
                color: color(4)?,
            },
        ),
        "release" => {
            context.release_effect(GameEffect(number(0)? as i32));
            Ok(())
        }
        _ => return None,
    };
    Some(match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => format!("ERROR {error}"),
    })
}

/// Changes an object: its number, a word for the function, a name if it needs one, then numbers.
fn change_object(world: &mut World, context: &Context, arguments: &[String]) -> Option<String> {
    let [object, function, rest @ ..] = arguments else {
        return None;
    };
    let object = world.objects.get_mut(object.parse::<usize>().ok()?)?;
    let name = rest.first().map(String::as_str).unwrap_or_default();
    let numbers: Vec<f32> = rest.iter().filter_map(|text| text.parse().ok()).collect();
    let number = |index: usize| numbers.get(index).copied();
    // x y z heading pitch
    let pose = |first: usize| {
        let position = Vec3::new(number(first)?, number(first + 1)?, number(first + 2)?);
        let flat = Pose::upright(position, number(first + 3).unwrap_or_default());
        let pitch = number(first + 4).unwrap_or_default().to_radians();
        Some(Pose {
            up: flat.up * pitch.cos() + flat.forward * -pitch.sin(),
            forward: flat.forward * pitch.cos() + flat.up * pitch.sin(),
            ..flat
        })
    };
    let result = match function.as_str() {
        "showpart" => match object.part(name) {
            Some(mut part) => {
                part.set_visible(number(0)? != 0.0);
                Ok(())
            }
            None => return Some("no part".into()),
        },
        "part" => match object.part(name) {
            Some(mut part) => {
                part.set_pose(&pose(0)?);
                Ok(())
            }
            None => return Some("no part".into()),
        },
        "place" => {
            object.place(&pose(0)?);
            Ok(())
        }
        "load" => object.load_animation(name),
        "animation" => object.set_animation(name, number(0)?),
        "frame" => object.set_texture_frame(name, number(0)? as u32),
        "glow" => object.set_glow(name, Color::rgb(number(0)?, number(1)?, number(2)?)),
        "paint" => object.set_paint(context.folder().join(name)),
        // attach kart mount x y z heading
        "attach" => object.attach(number(0)? as i32, Mount(number(1)? as i32), &pose(2)?),
        "detach" => {
            object.detach();
            Ok(())
        }
        _ => return None,
    };
    Some(result.map_or_else(|error| format!("ERROR {error}"), |()| "ok".into()))
}

/// Changes the kart: a word for the function, then its numbers. Values, controls, aids and items go
/// by their codes.
fn change(context: &mut Context, kart: i32, arguments: &[String]) -> Option<String> {
    let numbers: Vec<f32> = arguments
        .iter()
        .skip(1)
        .filter_map(|text| text.parse().ok())
        .collect();
    let number = |index: usize| numbers.get(index).copied();
    let code = |index: usize| number(index).map(|number| number as i32);
    let vector = || Some(Vec3::new(number(0)?, number(1)?, number(2)?));
    let result = match arguments.first()?.as_str() {
        "hold" => context.hold_control(Control(code(0)?), number(1)?),
        "let" => {
            context.release_control(Control(code(0)?));
            Ok(())
        }
        "aid" => context.hold_aid(Aid(code(0)?), number(1)? != 0.0),
        "unaid" => {
            context.release_aid(Aid(code(0)?));
            Ok(())
        }
        "shift" => context.shift(kart, number(0)? > 0.0),
        "place" => context.place_kart(kart, vector()?, number(3)?),
        "reset" => context.reset_kart(kart, vector()?, number(3)?),
        "move" => context.move_kart(kart, &Pose::upright(vector()?, number(3)?)),
        "speed" => context.set_velocity(kart, vector()?),
        // All in one frame, as far as there are numbers
        "all" => context
            .move_kart(kart, &Pose::upright(vector()?, number(3)?))
            .and_then(|()| match numbers[4..] {
                [x, y, z, ..] => context.set_velocity(kart, Vec3::new(x, y, z)),
                _ => Ok(()),
            })
            .and_then(|()| match numbers.get(7) {
                Some(spin) => context.set_angular_velocity(kart, Vec3::new(0.0, *spin, 0.0)),
                None => Ok(()),
            }),
        "spin" => context.set_angular_velocity(kart, vector()?),
        "get" => {
            return Some(format!(
                "{:?}",
                context.kart_value(kart, KartValue(code(0)?))
            ));
        }
        "set" => context.set_kart_value(kart, KartValue(code(0)?), number(1)?),
        "free" => {
            context.release_kart_value(kart, KartValue(code(0)?));
            Ok(())
        }
        "force" => context.hold_force(kart, vector()?),
        "unforce" => {
            context.release_force(kart);
            Ok(())
        }
        "torque" => context.hold_torque(kart, vector()?),
        "untorque" => {
            context.release_torque(kart);
            Ok(())
        }
        "air" => context.hold_world_value(WorldValue::AIR_DENSITY, number(0)?),
        "unair" => {
            context.release_world_value(WorldValue::AIR_DENSITY);
            Ok(())
        }
        "worldvalue" => {
            let value = WorldValue(code(0)?);
            return Some(format!("{:?}", context.world_value(value)));
        }
        "gravity" => context.hold_world_value(WorldValue::GRAVITY, number(0)?),
        "ungravity" => {
            context.release_world_value(WorldValue::GRAVITY);
            Ok(())
        }
        "state" => {
            let state = context.kart_state(kart)?;
            let (pose, v) = (state.pose, state.velocity);
            return Some(format!(
                "at {:.3} {:.3} {:.3} heading {:.2} velocity {:.2} {:.2} {:.2} rpm {:.0} gear {}",
                pose.position.x,
                pose.position.y,
                pose.position.z,
                pose.heading(),
                v.x,
                v.y,
                v.z,
                state.rpm,
                state.gear
            ));
        }
        "wheels" => {
            let state = context.kart_state(kart)?;
            for wheel in state.wheels {
                context.log().info(format!("{wheel:?}"));
            }
            return Some(format!(
                "ride height {:?} flex {:?}",
                state.ride_height, state.flex
            ));
        }
        "contacts" => {
            for contact in context.contacts(kart) {
                context.log().info(format!("{contact:?}"));
            }
            Ok(())
        }
        "parts" => {
            for part in context.bodywork_parts(kart) {
                context.log().info(format!("{part:?}"));
            }
            Ok(())
        }
        "info" => {
            let torque = context.torque_curve(kart);
            return Some(format!("{:?} {torque:?}", context.kart_info(kart)));
        }
        "setup" => {
            for item in SetupItem::ALL {
                let Some(choices) = context.setup_item(kart, *item) else {
                    continue;
                };
                let names: Vec<_> = (0..choices.count)
                    .filter_map(|index| context.setup_choice(kart, *item, index))
                    .collect();
                let text = format!("{item:?} {}: {}", choices.index, names.join(", "));
                context.log().info(text);
            }
            Ok(())
        }
        "choose" => {
            let changes: Vec<_> = numbers
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| SetupChange {
                    item: SetupItem(pair[0] as i32),
                    index: pair[1] as i32,
                })
                .collect();
            context.change_setup(kart, &changes)
        }
        _ => return None,
    };
    Some(match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => format!("ERROR {error}"),
    })
}

/// The words of a line; what is in quotes is one.
fn words(line: &str) -> Vec<String> {
    line.split('"')
        .enumerate()
        .flat_map(|(index, part)| match index % 2 {
            0 => part.split_whitespace().map(str::to_owned).collect(),
            _ => vec![part.to_owned()],
        })
        .collect()
}

impl TestScript {
    /// Runs the lines of a file in the script's folder, and removes the file first: a
    /// crash must not come again.
    fn run_commands(&mut self, context: &mut Context, file: &str) {
        let file = context.folder().join(file);
        let Ok(lines) = std::fs::read_to_string(&file) else {
            return;
        };
        if std::fs::remove_file(&file).is_err() {
            return;
        }
        for line in lines.lines() {
            self.run_line(context, line);
        }
    }

    fn run_line(&mut self, context: &mut Context, line: &str) {
        let mut words = words(line).into_iter();
        if let Some(name) = words.next() {
            self.command(context, &name, &words.collect::<Vec<_>>());
        }
    }

    fn command(&mut self, context: &mut Context, name: &str, arguments: &[String]) {
        let log = context.log();
        match name {
            "send" => {
                let [name, text] = arguments else {
                    return log.error("wrong arguments");
                };
                let result = context.send_message(name, text.as_bytes());
                log.info(format!("send {name}: {result:?}"));
            }
            // To another script, or to `all`
            "talk" => {
                let [to, name, text] = arguments else {
                    return log.error("wrong arguments");
                };
                let result = match to.as_str() {
                    "all" => context.send_script_message(name, text.as_bytes()),
                    script => context.send_script_message_to(script, name, text.as_bytes()),
                };
                log.info(format!("talk to {to}: {result:?}"));
            }
            // As many messages of a size as go, to all other scripts
            "burst" => {
                let number = |place: usize| arguments.get(place)?.parse().ok();
                let data = vec![7; number(0).unwrap_or(0)];
                let mut sent = 0;
                let error = loop {
                    match context.send_script_message("burst", &data) {
                        Ok(()) => sent += 1,
                        Err(error) => break error,
                    }
                };
                log.info(format!("sent {sent}: {error}"));
            }
            "runs" => {
                for script in arguments {
                    log.info(format!("{script} runs: {}", context.runs_script(script)));
                }
            }
            "stream" => {
                let number = |place: usize| arguments.get(place)?.parse().ok();
                let (count, size) = (number(0).unwrap_or(100), number(1).unwrap_or(800));
                self.stream = Some(Stream::new(count as u32, size));
            }
            "state" => {
                for key in arguments {
                    let value = context.state(key);
                    let value = value.map(|value| String::from_utf8_lossy(&value).into_owned());
                    log.info(format!("{key} is {value:?}"));
                }
            }
            "say" => log.info(arguments.join("|")),
            "name" => log.info(context.name()),
            "frames" => log.info(format!("{} frames", self.frames)),
            "panic" => panic!("on command"),
            // SAFETY: none; the test wants the fault.
            "fault" => unsafe { std::hint::black_box(8 as *mut u8).write_volatile(1) },
            "overflow" => log.info(overflow(0).to_string()),
            "recurse" => recurse(context),
            // Without a path, a picture of four colours
            "draw" => {
                let picture = match arguments.first() {
                    Some(path) => context.load_image(path),
                    None => {
                        let color = |red, green, blue| [red, green, blue, 255];
                        let row = [color(255, 0, 0), color(0, 255, 0)];
                        let next = [color(0, 0, 255), color(255, 255, 255)];
                        context.create_image(2, 2, &[row, next].concat())
                    }
                };
                match picture {
                    Ok(picture) => self.picture = Some(picture),
                    Err(error) => log.error(error.to_string()),
                }
            }
            // Other pixels for that picture: one colour, or too many
            "update" => {
                let number = |place: usize| arguments.get(place)?.parse().ok();
                let color = [0, 1, 2].map(|place| number(place).unwrap_or(0));
                let count = number(3).unwrap_or(4);
                let pixels = vec![[color[0], color[1], color[2], 255]; count.into()];
                if let Some(picture) = &mut self.picture {
                    log.info(format!("update: {:?}", picture.update(&pixels)));
                }
            }
            "take" => {
                let focus = if arguments.is_empty() {
                    Focus::EVERYTHING
                } else {
                    Focus::MOUSE
                };
                match context.take_input(focus) {
                    Ok(()) => self.has_input = true,
                    Err(error) => log.error(error.to_string()),
                }
            }
            "release" => {
                context.release_input();
                self.has_input = false;
                self.picture = None;
            }
            "hotkey" => {
                for hotkey in arguments {
                    let result = hotkey
                        .parse()
                        .and_then(|hotkey: Hotkey| context.register_hotkey(hotkey));
                    log.info(format!("{hotkey}: {result:?}"));
                }
            }
            "keys" => log.info(format!(
                "{:?} {} {} {:?}",
                context.key(Key::W),
                context.control(Control::STEER),
                context.control(Control::THROTTLE),
                context.mouse(),
            )),
            "kart" => match context
                .player_kart()
                .and_then(|kart| change(context, kart.number, arguments))
            {
                Some(answer) => log.info(format!("{}: {answer}", arguments.join(" "))),
                None => log.error("wrong arguments"),
            },
            // Another kart, by its number
            "of" => match arguments
                .split_first()
                .and_then(|(kart, rest)| change(context, kart.parse().ok()?, rest))
            {
                Some(answer) => log.info(format!("{}: {answer}", arguments.join(" "))),
                None => log.error("wrong arguments"),
            },
            "session" => match change_session(context, arguments) {
                Some(answer) => log.info(format!("{}: {answer}", arguments.join(" "))),
                None => log.error("wrong arguments"),
            },
            "dash" => match self.dash.answer(context, arguments) {
                Some(lines) => {
                    for line in lines {
                        log.info(format!("{}: {line}", arguments.join(" ")));
                    }
                }
                None => log.error("wrong arguments"),
            },
            "pads" => match self.pads.answer(context, arguments) {
                Some(answer) => log.info(format!("{}: {answer}", arguments.join(" "))),
                None => log.error("wrong arguments"),
            },
            "garage" => match garage::answer(context, arguments) {
                Some(lines) => {
                    for line in lines {
                        log.info(format!("{}: {line}", arguments.join(" ")));
                    }
                }
                None => log.error("wrong arguments"),
            },
            "view" => match change_view(context, arguments) {
                Some(result) => log.info(format!("{}: {result}", arguments.join(" "))),
                None => log.error("wrong arguments"),
            },
            "look" => {
                match pictures::answer(&mut self.world, &mut self.insets, context, arguments) {
                    Some(answer) => log.info(format!("{}: {answer}", arguments.join(" "))),
                    None => log.error("wrong arguments"),
                }
            }
            "replay" => match change_replay(context, arguments) {
                Some(answer) => log.info(format!("{}: {answer}", arguments.join(" "))),
                None => log.error("wrong arguments"),
            },
            "sound" => match change_sounds(&mut self.sounds, context, arguments) {
                Some(answer) => log.info(format!("{}: {answer}", arguments.join(" "))),
                None => log.error("wrong arguments"),
            },
            "world" => match change_world(&mut self.world, context, arguments) {
                Some(answer) => log.info(format!("{}: {answer}", arguments.join(" "))),
                None => log.error("wrong arguments"),
            },
            _ => log.error(format!("there is no command {name}")),
        }
    }
}

impl Script for TestScript {
    fn load(context: &mut Context) -> Result<Self> {
        let mut script = Self {
            frames: 0,
            picture: None,
            has_input: false,
            world: World::default(),
            sounds: Sounds::default(),
            insets: vec![],
            stream: None,
            check: Check::default(),
            dash: Dash::default(),
            pads: Pads::default(),
        };
        script.run_commands(context, "load.txt");
        Ok(script)
    }

    fn frame(&mut self, context: &mut Context) {
        self.run_commands(context, "commands.txt");
        self.dash.frame(context);
        self.pads.frame(context);
        let log = context.log();
        self.stream
            .take_if(|stream| stream.send(log, |name, data| context.send_message(name, data)));
        self.frames += 1;
        if let Some(picture) = &self.picture {
            draw(context, picture);
        }
        if let Some(at) = self.world.marks {
            draw_in_world(context, at, self.picture.as_ref());
        }
        if self.world.is_recording
            && let Some(kart) = context.player_kart()
            && let Some(state) = context.kart_state(kart.number)
        {
            self.world.recorded.push(GhostPose::from(&state));
        } else if let Some(ghost) = self.world.ghosts.first_mut()
            && !self.world.recorded.is_empty()
        {
            ghost.place(&self.world.recorded.remove(0));
        }
        if self.has_input {
            let typed = context.typed_text();
            let mouse = context.mouse().unwrap_or_default();
            if !typed.is_empty() || mouse.wheel != 0.0 || mouse.left.was_pressed {
                context.log().info(format!("{typed:?} {mouse:?}"));
            }
        }
    }

    fn hotkey(&mut self, context: &mut Context, hotkey: Hotkey) {
        context
            .log()
            .info(format!("{hotkey} in frame {}", self.frames));
    }

    fn controller_hotkey(&mut self, context: &mut Context, input: &ControllerInput) {
        let frames = self.frames;
        context.log().info(format!("{input} in frame {frames}"));
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        if matches!(
            event,
            Event::ScriptStarted { .. } | Event::ScriptStopped { .. }
        ) && !context.folder().join("hear.txt").exists()
        {
            return;
        }
        context.log().info(format!("{event:?}"));
        if matches!(event, Event::Opened(_)) {
            self.run_commands(context, "opened.txt");
        }
        if let Event::StateChanged { key } = event {
            let size = context.state(key).map(|value| value.len());
            context.log().info(format!("{key} has {size:?} bytes"));
        }
    }

    fn telemetry(&mut self, context: &mut Context, telemetry: &Telemetry) {
        context.log().info(format!("{:.2} s", telemetry.time));
    }

    fn message(&mut self, context: &mut Context, name: &str, data: &[u8]) {
        let log = context.log();
        if self.check.takes(log, name, data) {
            return;
        }
        let text = String::from_utf8_lossy(data);
        log.info(format!("{name}: {text}"));
        if name == "do" {
            self.run_line(context, &text);
        }
    }

    fn script_message(&mut self, context: &mut Context, script: &str, name: &str, data: &[u8]) {
        let text = match name {
            "burst" => format!("{} bytes", data.len()),
            _ => String::from_utf8_lossy(data).into_owned(),
        };
        let line = format!(
            "{name} from the script {script} in frame {}: {text}",
            self.frames
        );
        context.log().info(line);
        if name == "do" {
            self.run_line(context, &text);
        }
    }

    fn unload(&mut self, context: &mut Context) {
        context.log().info("goodbye");
    }
}

script!(TestScript);
