//! The script that the tests of the hook load: it misbehaves on command. All commands but
//! `shared` start with the script's name, so that several copies can run at once.

use krp_script_hook_sdk::{
    Aid, Align, Color, Context, Control, Event, Focus, Font, Hotkey, Image, KartValue, Key, Pose,
    Result, Script, SetupChange, SetupItem, Telemetry, Vec3, WorldValue, script,
};

struct TestScript {
    frames: u32,
    /// Draws every kind of shape while there is one
    picture: Option<Image>,
    /// Logs what comes while it has the input
    has_input: bool,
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
    let _ = context.register_command("deeper", "");
    recurse(context);
    std::hint::black_box(context);
}

/// Changes the kart: a word for the function, then its numbers. Values, controls, aids and items go
/// by their codes.
fn change(context: &mut Context, arguments: &[String]) -> Option<String> {
    let numbers: Vec<f32> = arguments
        .iter()
        .skip(1)
        .filter_map(|text| text.parse().ok())
        .collect();
    let number = |index: usize| numbers.get(index).copied();
    let code = |index: usize| number(index).map(|number| number as i32);
    let vector = || Some(Vec3::new(number(0)?, number(1)?, number(2)?));
    let kart = context.player_kart()?.number;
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

impl Script for TestScript {
    fn load(context: &mut Context) -> Result<Self> {
        let name = context.name();
        for command in [
            "say", "frames", "panic", "fault", "overflow", "recurse", "draw", "take", "release",
            "hotkey", "keys", "kart",
        ] {
            context.register_command(&format!("{name}-{command}"), "For the tests")?;
        }
        if let Err(error) = context.register_command("shared", "The first script gets it") {
            context.log().warning(format!("shared: {error}"));
        }
        Ok(Self {
            frames: 0,
            picture: None,
            has_input: false,
        })
    }

    fn frame(&mut self, context: &mut Context) {
        self.frames += 1;
        if let Some(picture) = &self.picture {
            draw(context, picture);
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

    fn command(&mut self, context: &mut Context, name: &str, arguments: &[String]) {
        let log = context.log();
        match name.rsplit('-').next() {
            Some("say") => log.info(arguments.join("|")),
            Some("frames") => log.info(format!("{} frames", self.frames)),
            Some("panic") => panic!("on command"),
            // SAFETY: none; the test wants the fault.
            Some("fault") => unsafe { std::hint::black_box(8 as *mut u8).write_volatile(1) },
            Some("overflow") => log.info(overflow(0).to_string()),
            Some("recurse") => recurse(context),
            // Without a path, a picture of four colours
            Some("draw") => {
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
            Some("take") => {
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
            Some("release") => {
                context.release_input();
                self.has_input = false;
                self.picture = None;
            }
            Some("hotkey") => {
                for hotkey in arguments {
                    let result = hotkey
                        .parse()
                        .and_then(|hotkey: Hotkey| context.register_hotkey(hotkey));
                    log.info(format!("{hotkey}: {result:?}"));
                }
            }
            Some("keys") => log.info(format!(
                "{:?} {} {} {:?}",
                context.key(Key::W),
                context.control(Control::STEER),
                context.control(Control::THROTTLE),
                context.mouse(),
            )),
            Some("kart") => match change(context, arguments) {
                Some(answer) => log.info(format!("{}: {answer}", arguments.join(" "))),
                None => log.error("wrong arguments"),
            },
            _ => log.info("shared was called"),
        }
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        context.log().info(format!("{event:?}"));
    }

    fn telemetry(&mut self, context: &mut Context, telemetry: &Telemetry) {
        context.log().info(format!("{:.2} s", telemetry.time));
    }

    fn unload(&mut self, context: &mut Context) {
        context.log().info("goodbye");
    }
}

script!(TestScript);
