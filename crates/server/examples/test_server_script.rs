//! The server script that the tests load. It does what the lines of the file `commands.txt` say,
//! which a test puts into its folder: misbehaving too. A line for `load`, `event` or `unload` waits
//! in a file of that name. It logs every event and message; one with the name `do` is a command.

use std::fs;

use krp_script_hook_sdk::server::{
    Context, Event, EventPlan, EventWeather, Player, PlayerId, Script,
};
use krp_script_hook_sdk::{Conditions, Error, Result, SessionKind, server_script};

struct TestScript {
    frames: u32,
    time: f32,
    stream: Option<Stream>,
    /// How many messages of a player's stream have come
    received: u32,
}

/// The name of the messages of a stream: as long as a name may be.
fn stream_name() -> String {
    format!("{:x<64}", "stream")
}

/// The largest data that a message can have, different for each number.
fn stream_data(index: u32) -> Vec<u8> {
    let rest = (4..800).map(|place| (index * 31 + place * 7) as u8);
    index.to_le_bytes().into_iter().chain(rest).collect()
}

/// Many large messages, sent as fast as the hook allows.
struct Stream {
    player: PlayerId,
    next: u32,
    count: u32,
    /// How often it had to wait
    refusals: u32,
}

/// Checks what comes from the other side's stream. Returns the number of whole messages at its end.
fn check_stream(received: &mut u32, data: &[u8]) -> Result<u32> {
    if data.starts_with(&[0; 4]) {
        *received = 0;
    }
    if data != stream_data(*received) {
        return Err(Error::new(format!(
            "message {received} of the stream is wrong"
        )));
    }
    *received += 1;
    Ok(*received)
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
        "send" => {
            let mut words = rest.splitn(3, ' ');
            let [to, name, text] = [0; 3].map(|_| words.next().unwrap_or_default());
            match to {
                "all" => context.send_message(name, text.as_bytes()),
                player => context.send_message_to(PlayerId(number(player)), name, text.as_bytes()),
            }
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

impl TestScript {
    fn send_stream(&mut self, context: &mut Context) {
        let Some(stream) = &mut self.stream else {
            return;
        };
        while stream.next < stream.count {
            let data = stream_data(stream.next);
            if let Err(error) = context.send_message_to(stream.player, &stream_name(), &data) {
                stream.refusals += 1;
                if stream.refusals == 1 {
                    context.log().info(format!("stream waits: {error}"));
                }
                return;
            }
            stream.next += 1;
        }
        context
            .log()
            .info(format!("stream of {} sent", stream.count));
        self.stream = None;
    }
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
            received: 0,
        })
    }

    fn frame(&mut self, context: &mut Context) {
        self.frames += 1;
        self.time += context.elapsed();
        for command in take(context, "commands.txt").lines() {
            let log = context.log();
            if let Some(arguments) = command.strip_prefix("stream ") {
                let numbers: Vec<_> = arguments.split(' ').flat_map(str::parse).collect();
                if let [player, count] = numbers[..] {
                    self.stream = Some(Stream {
                        player: PlayerId(player),
                        next: 0,
                        count: count as u32,
                        refusals: 0,
                    });
                }
                continue;
            }
            if let Some(player) = command.strip_prefix("runs ") {
                let player = PlayerId(player.parse().unwrap_or(0));
                log.info(format!("{command}: {}", context.runs_counterpart(player)));
                continue;
            }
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
        self.send_stream(context);
    }

    fn message(&mut self, context: &mut Context, player: &Player, name: &str, data: &[u8]) {
        let log = context.log();
        if name == stream_name() {
            match check_stream(&mut self.received, data) {
                Ok(count) if count % 100 == 0 => log.info(format!("{count} of a stream")),
                Ok(_) => {}
                Err(error) => log.error(error.to_string()),
            }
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
