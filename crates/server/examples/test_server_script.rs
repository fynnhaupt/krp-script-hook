//! The server script that the tests load. It does what the lines of the file `commands.txt` say,
//! which a test puts into its folder: misbehaving too. A line for `load`, `event` or `unload` waits
//! in a file of that name. It logs every event.

use std::fs;

use krp_script_hook_sdk::server::{Context, Event, EventPlan, EventWeather, PlayerId, Script};
use krp_script_hook_sdk::{Conditions, Error, Result, SessionKind, server_script};

struct TestScript {
    frames: u32,
    time: f32,
}

#[expect(unconditional_recursion, reason = "the test wants the overflow")]
fn overflow(depth: usize) -> usize {
    let filler = std::hint::black_box([depth; 64]);
    overflow(depth + 1) + filler[depth % 64]
}

/// Does what every callback can do.
fn misbehave(command: &str) {
    match command {
        "panic" => panic!("on command"),
        // SAFETY: none; the test wants the fault.
        "fault" => unsafe { std::hint::black_box(8 as *mut u8).write_volatile(1) },
        "overflow" => {
            overflow(0);
        }
        _ => {}
    }
}

/// Asks the server for everything.
fn read(context: &Context) {
    let log = context.log();
    log.info(format!("session {:?}", context.session()));
    log.info(format!("track {:?}", context.track()));
    for player in context.players() {
        log.info(format!("{player:?}"));
    }
    for kart in context.karts() {
        log.info(format!("{kart:?}"));
    }
    for driver in context.drivers() {
        log.info(format!("{driver:?}"));
        for lap in context.laps(driver.number) {
            log.info(format!("{lap:?}"));
        }
    }
    for standing in context.standings() {
        log.info(format!("{standing:?}"));
    }
    log.info(format!("{} tracks", context.tracks().len()));
}

/// Does what steers the server.
fn act(context: &mut Context, command: &str) -> Option<Result<()>> {
    let (command, rest) = command.split_once(' ').unwrap_or((command, ""));
    let number = |text: &str| text.parse().unwrap_or(0);
    Some(match command {
        "say" => context.send_chat(rest),
        "tell" => {
            let (player, text) = rest.split_once(' ').unwrap_or((rest, ""));
            context.send_chat_to(PlayerId(number(player)), text)
        }
        "kick" => context.kick(PlayerId(number(rest))),
        "disqualify" => context.disqualify(number(rest)),
        "start" => {
            let kind = SessionKind::ALL
                .iter()
                .find(|kind| format!("{kind:?}") == rest);
            context.start_session(*kind.unwrap_or(&SessionKind::WAITING))
        }
        "restart" => {
            let mut plan = EventPlan::new();
            for part in rest.split_whitespace() {
                plan = match part {
                    "rain" => plan.with_weather(EventWeather {
                        temperature: 12,
                        wind_speed: 3,
                        wind_direction: 90,
                        ..EventWeather::new(Conditions::RAIN)
                    }),
                    track => plan.with_track(track, ""),
                };
            }
            context.restart_event(&plan)
        }
        _ => return None,
    })
}

/// Reads a file of commands and removes it.
fn take(context: &Context, file: &str) -> String {
    let file = context.folder().join(file);
    let commands = fs::read_to_string(&file).unwrap_or_default();
    let _ = fs::remove_file(file);
    commands
}

impl Script for TestScript {
    fn load(context: &mut Context) -> Result<Self> {
        match take(context, "load.txt").as_str() {
            "refuse" => return Err(Error::new("no, thanks")),
            command => misbehave(command),
        }
        Ok(Self {
            frames: 0,
            time: 0.0,
        })
    }

    fn frame(&mut self, context: &mut Context) {
        self.frames += 1;
        self.time += context.elapsed();
        for command in take(context, "commands.txt").lines() {
            let log = context.log();
            match command {
                "frames" => log.info(format!("{} frames, {:.1} s", self.frames, self.time)),
                "name" => log.warning(context.name()),
                "read" => read(context),
                command => match act(context, command) {
                    Some(result) => log.info(format!("{command}: {result:?}")),
                    None => misbehave(command),
                },
            }
        }
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        context.log().info(format!("{event:?}"));
        let command = take(context, "event.txt");
        if act(context, &command).is_none() {
            misbehave(&command);
        }
    }

    fn unload(&mut self, context: &mut Context) {
        misbehave(&take(context, "unload.txt"));
        context.log().info("goodbye");
    }
}

server_script!(TestScript);
