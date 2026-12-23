//! The server script that the tests load. It does what the lines of the file `commands.txt` say,
//! which a test puts into its folder: misbehaving too. A line for `load`, `event` or `unload` waits
//! in a file of that name, and `welcome.txt` goes to the next player who runs the counterpart. It logs
//! every event and message; one with the name `do` is a command.

#[path = "../../hook/examples/stream/mod.rs"]
mod stream;

use std::fs;

use krp_script_hook_sdk::server::{
    Context, Event, EventPlan, EventWeather, Player, PlayerId, Script,
};
use krp_script_hook_sdk::{Conditions, Error, Offence, Result, SessionKind, Vec3, server_script};

use stream::{Check, Stream};

struct TestScript {
    frames: u32,
    time: f32,
    /// Goes to this player
    stream: Option<(PlayerId, Stream)>,
    check: Check,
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
    log.info(format!("server {:?}", context.server()));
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

/// Asks for the state of a kart, and for what the track knows of its place.
fn read_kart(context: &Context, number: i32) {
    let log = context.log();
    let Some(state) = context.kart_state(number) else {
        log.info(format!("kart {number} None"));
        return;
    };
    log.info(format!("kart {number} {state:?}"));
    read_place(context, state.pose.position);
}

fn read_place(context: &Context, point: Vec3) {
    let position = context.track_position(point);
    let pose = position.and_then(|position| context.track_pose(position));
    let ground = context.ground(point);
    context.log().info(format!(
        "place {point:?}: {position:?}, {pose:?}, {ground:?}"
    ));
}

/// Asks for all that the track has.
fn read_track(context: &Context) {
    let log = context.log();
    log.info(format!("line {:?}", context.centre_line()));
    log.info(format!("checkpoints {:?}", context.checkpoints()));
    log.info(format!("pit {:?}", context.pit_stalls()));
    log.info(format!("grid {:?}", context.grid()));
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
        "send" => {
            let mut words = rest.splitn(3, ' ');
            let [to, name, text] = [0; 3].map(|_| words.next().unwrap_or_default());
            match to {
                "all" => context.send_message(name, text.as_bytes()),
                player => context.send_message_to(PlayerId(number(player)), name, text.as_bytes()),
            }
        }
        "share" => {
            let mut words = rest.splitn(3, ' ');
            let [to, key, value] = [0; 3].map(|_| words.next().unwrap_or_default());
            let value = value.as_bytes();
            match to {
                "all" => context.set_state(key, value),
                player => context.set_player_state(PlayerId(number(player)), key, value),
            }
        }
        "unshare" => {
            let (to, key) = rest.split_once(' ').unwrap_or((rest, ""));
            match to {
                "all" => context.clear_state(key),
                player => context.clear_player_state(PlayerId(number(player)), key),
            }
            Ok(())
        }
        "kick" => context.kick(PlayerId(number(rest))),
        "ban" => context.ban(PlayerId(number(rest))),
        "close" => context.close_server(),
        "penalty" => {
            let (driver, seconds) = rest.split_once(' ').unwrap_or((rest, ""));
            context.give_penalty(number(driver), Offence::CUTTING, number(seconds) as u32)
        }
        "last" => context.drop_to_last(number(rest), Offence::TOO_SLOW),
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
            stream: None,
            check: Check::default(),
        })
    }

    fn frame(&mut self, context: &mut Context) {
        self.frames += 1;
        self.time += context.elapsed();
        for command in take(context, "commands.txt").lines() {
            let log = context.log();
            if let Some(arguments) = command.strip_prefix("stream ") {
                let numbers: Vec<_> = arguments.split(' ').flat_map(str::parse).collect();
                if let [player, count, ref size @ ..] = numbers[..] {
                    let size = size.first().map_or(800, |size| *size as usize);
                    self.stream = Some((PlayerId(player), Stream::new(count as u32, size)));
                }
                continue;
            }
            if let Some(player) = command.strip_prefix("runs ") {
                let player = PlayerId(player.parse().unwrap_or(0));
                log.info(format!("{command}: {}", context.runs_counterpart(player)));
                continue;
            }
            if let Some(player) = command.strip_prefix("away ") {
                let player = PlayerId(player.parse().unwrap_or(0));
                log.info(format!("{command}: {}", context.is_away(player)));
                continue;
            }
            if let Some(player) = command.strip_prefix("hook ") {
                let player = PlayerId(player.parse().unwrap_or(0));
                log.info(format!("{command}: {:?}", context.hook_version(player)));
                continue;
            }
            if let Some(number) = command.strip_prefix("kart ") {
                read_kart(context, number.parse().unwrap_or(0));
                continue;
            }
            if let Some(point) = command.strip_prefix("place ") {
                let numbers: Vec<_> = point.split(' ').flat_map(str::parse).collect();
                if let [x, y, z] = numbers[..] {
                    read_place(context, Vec3::new(x, y, z));
                }
                continue;
            }
            match command {
                "frames" => log.info(format!("{} frames, {:.1} s", self.frames, self.time)),
                "name" => log.warning(context.name()),
                "read" => read(context),
                "track" => read_track(context),
                command => match act(context, command) {
                    Some(result) => log.info(format!("{command}: {result:?}")),
                    None => misbehave(command),
                },
            }
        }
        let log = context.log();
        self.stream.take_if(|(player, stream)| {
            stream.send(log, |name, data| {
                context.send_message_to(*player, name, data)
            })
        });
    }

    fn message(&mut self, context: &mut Context, player: &Player, name: &str, data: &[u8]) {
        let log = context.log();
        if self.check.takes(log, name, data) {
            return;
        }
        let text = String::from_utf8_lossy(data);
        log.info(format!("{name} from {}: {text}", player.name));
        if name == "do" && act(context, &text).is_none() {
            misbehave(&text);
        }
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        context.log().info(format!("{event:?}"));
        // As early as a script can: the text is a message for the player
        if let Event::CounterpartStarted(player) = event {
            let text = take(context, "welcome.txt");
            if !text.is_empty() {
                let result = context.send_message_to(player.id, "welcome", text.as_bytes());
                context.log().info(format!("welcome: {result:?}"));
            }
        }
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
