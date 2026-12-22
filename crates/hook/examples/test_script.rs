//! The script that the tests of the hook load: it misbehaves on command. All commands but
//! `shared` start with the script's name, so that several copies can run at once.

use krp_script_hook_sdk::{
    Align, Color, Context, Control, Event, Focus, Font, Hotkey, Image, Key, Result, Script,
    Telemetry, script,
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

impl Script for TestScript {
    fn load(context: &mut Context) -> Result<Self> {
        let name = context.name();
        for command in [
            "say", "frames", "panic", "fault", "overflow", "recurse", "draw", "take", "release",
            "hotkey", "keys",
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
