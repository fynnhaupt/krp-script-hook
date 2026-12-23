//! The server script that the tests load. It does what the lines of the file `commands.txt` say,
//! which a test puts into its folder: misbehaving too. A line for `load`, `event` or `unload` waits
//! in a file of that name, `hear.txt` makes it log which other scripts start and stop, and `welcome.txt` goes to the next player who runs the counterpart. It logs
//! every event, message and applicant; a message with the name `do` is a command.
//!
//! `refuse.txt` has lines such as `11 Zoe`: the code of a refusal, and the name, GUID or address of
//! whoever gets it, or `spectator`. A line with one word misbehaves.

#[path = "../../hook/examples/stream/mod.rs"]
mod stream;

use std::fs;

use krp_script_hook_sdk::server::{
    Applicant, Argument, Command, CommandCall, Context, Event, EventPlan, EventWeather, Player,
    PlayerId, Poll, Refusal, Rules, ScreenText, Script, StartKind, Tone,
};
use krp_script_hook_sdk::{
    Conditions, Error, HudPart, KartValue, Offence, Result, SessionKind, Vec3, Weather,
    server_script,
};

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
    log.info(format!("{:?}", context.event_settings()));
    log.info(format!("starting grid {:?}", context.starting_grid()));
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
        for penalty in context.penalties(driver.number) {
            log.info(format!("{penalty:?}"));
        }
        log.info(format!("{:?}", context.setup(driver.number)));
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

fn session_kind(name: &str) -> SessionKind {
    let kind = SessionKind::ALL
        .iter()
        .find(|kind| format!("{kind:?}") == name);
    *kind.unwrap_or(&SessionKind::WAITING)
}

/// The results of a session, by its kind and group.
fn results(context: &Context, session: &str) {
    let log = context.log();
    let (kind, group) = session.split_once(' ').unwrap_or((session, "0"));
    let (kind, group) = (session_kind(kind), group.parse().unwrap_or(0));
    let standings = context.standings_of(kind, group);
    log.info(format!("{kind:?} {group}: {} standings", standings.len()));
    for standing in standings {
        log.info(format!("{standing:?}"));
        for lap in context.laps_of(kind, group, standing.number) {
            log.info(format!("{lap:?}"));
        }
    }
}

/// Adds a part such as `race=5` or `rules=no_aids,no_tucking` to a plan. Anything else is a track.
fn planned(plan: EventPlan, part: &str) -> EventPlan {
    let (what, value) = part.split_once('=').unwrap_or((part, ""));
    let number = value.parse().unwrap_or(0);
    match what {
        "rain" => plan.with_weather(EventWeather {
            temperature: 12,
            wind_speed: 3,
            wind_direction: 90,
            ..EventWeather::new(Conditions::RAIN)
        }),
        "name" => plan.with_name(value),
        "practice" => plan.with_practice(number),
        "qualifying" => plan.with_qualifying(number),
        "warmup" => plan.with_warmup(number),
        "prefinal" => plan.with_prefinal(number),
        "race" => plan.with_race(number),
        "warmup_lap" => plan.with_warmup_lap(number != 0),
        "start" => plan.with_start(StartKind(number)),
        "rules" => plan.with_rules(Rules {
            cockpit_only: value.contains("cockpit_only"),
            no_aids: value.contains("no_aids"),
            no_tucking: value.contains("no_tucking"),
            limited_tyre_sets: value.contains("limited_tyre_sets"),
        }),
        track => plan.with_track(track, ""),
    }
}

/// A command from its name and arguments such as `driver:number`, `why:text` and `note:word?`.
fn described(description: &str) -> Command {
    let mut parts = description.split_whitespace();
    let command = Command::new(parts.next().unwrap_or_default(), "Tests commands");
    parts.fold(command, |command, part| {
        let (name, kind) = part.split_once(':').unwrap_or((part, "word"));
        let argument = match kind.trim_end_matches('?') {
            "number" => Argument::number(name),
            "text" => Argument::text(name),
            _ => Argument::word(name),
        };
        command.with(if kind.ends_with('?') {
            argument.optional()
        } else {
            argument
        })
    })
}

/// Acts on the game of a player, or of `all`.
fn act_on(context: &mut Context, command: &str, rest: &str) -> Option<Result<()>> {
    let (to, rest) = rest.split_once(' ').unwrap_or((rest, ""));
    let to = to.parse().ok().map(PlayerId);
    let numbers: Vec<f32> = rest.split(' ').flat_map(str::parse).collect();
    let given = |index: usize| numbers.get(index).copied().unwrap_or(f32::NAN);
    Some(match command {
        // The name, a time or `-`, and the text
        "show" => {
            let mut words = rest.splitn(3, ' ');
            let [name, seconds, text] = [0; 3].map(|_| words.next().unwrap_or_default());
            let text = ScreenText {
                seconds: seconds.parse().ok(),
                ..ScreenText::new(text)
            };
            context.show_text(to, name, &text)
        }
        "hide" => {
            context.hide_text(to, rest);
            Ok(())
        }
        "tone" => context.play_tone(to, &Tone::new(given(0), given(1))),
        "hold" => context.hold_kart_value(to, KartValue(given(0) as i32), given(1)),
        "let" => {
            context.release_kart_value(to, KartValue(given(0) as i32));
            Ok(())
        }
        "hud" => context.hide_hud(to, HudPart(given(0) as i32)),
        "unhud" => {
            context.release_hud(to, HudPart(given(0) as i32));
            Ok(())
        }
        _ => return None,
    })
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
        // To another script, or to `all`
        "talk" => {
            let mut words = rest.splitn(3, ' ');
            let [to, name, text] = [0; 3].map(|_| words.next().unwrap_or_default());
            match to {
                "all" => context.send_script_message(name, text.as_bytes()),
                script => context.send_script_message_to(script, name, text.as_bytes()),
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
        "register" => context.register_command(&described(rest)),
        "poll" => {
            let mut parts = rest.split('|').map(str::trim);
            let (seconds, question) = parts
                .next()
                .and_then(|start| start.split_once(' '))
                .unwrap_or_default();
            let poll = Poll::new(question, number(seconds) as u32);
            context.start_poll(&parts.fold(poll, Poll::with))
        }
        "end-poll" => {
            context.end_poll();
            Ok(())
        }
        "cancel-poll" => {
            context.cancel_poll();
            Ok(())
        }
        "stop-game-poll" => context.stop_game_poll(),
        "admin" => context.set_admin(PlayerId(number(rest)), true),
        "no-admin" => context.set_admin(PlayerId(number(rest)), false),
        "mute" => context.mute(PlayerId(number(rest))),
        "unmute" => context.unmute(PlayerId(number(rest))),
        "kick" => context.kick(PlayerId(number(rest))),
        "ban" => context.ban(PlayerId(number(rest))),
        "close" => context.close_server(),
        "penalty" => {
            let (driver, seconds) = rest.split_once(' ').unwrap_or((rest, ""));
            context.give_penalty(number(driver), Offence::CUTTING, number(seconds) as u32)
        }
        "grid" => {
            let numbers: Vec<i32> = rest.split_whitespace().map(number).collect();
            context.set_grid(&numbers)
        }
        "last" => context.drop_to_last(number(rest), Offence::TOO_SLOW),
        "disqualify" => context.disqualify(number(rest)),
        "start" => context.start_session(session_kind(rest)),
        "wet" => context.set_track_wetness(rest.parse().unwrap_or(f32::NAN)),
        "clean" => context.reset_track_surface(),
        // The sky, and if given the wetness, the wind and the temperature of the air
        "weather" => {
            let numbers: Vec<f32> = rest.split(' ').flat_map(str::parse).collect();
            let given = |index: usize| numbers.get(index).copied();
            let mut weather = Weather::new(Conditions(given(0).unwrap_or(-1.0) as i32));
            weather.wetness = given(1).unwrap_or(weather.wetness);
            weather.wind_speed = given(2).unwrap_or(0.0);
            weather.air_temperature = given(3).unwrap_or(weather.air_temperature);
            context.hold_weather(&weather)
        }
        "release" => {
            context.release_weather();
            Ok(())
        }
        "restart" => {
            let parts = rest.split_whitespace();
            context.restart_event(&parts.fold(EventPlan::new(), planned))
        }
        _ => return act_on(context, command, rest),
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
        for command in take(context, "load.txt").lines() {
            if command == "refuse" {
                return Err(Error::new("no, thanks"));
            }
            if act(context, command).is_none() {
                misbehave(command);
            }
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
            if let Some(player) = command.strip_prefix("reach ") {
                let player = PlayerId(player.parse().unwrap_or(0));
                log.info(format!("{command}: {}", context.can_act_on(player)));
                continue;
            }
            if let Some(script) = command.strip_prefix("runs-script ") {
                log.info(format!("{command}: {}", context.runs_script(script)));
                continue;
            }
            if let Some(player) = command.strip_prefix("away ") {
                let player = PlayerId(player.parse().unwrap_or(0));
                log.info(format!("{command}: {}", context.is_away(player)));
                continue;
            }
            if let Some(player) = command.strip_prefix("muted ") {
                let player = PlayerId(player.parse().unwrap_or(0));
                log.info(format!("{command}: {}", context.is_muted(player)));
                continue;
            }
            if let Some(player) = command.strip_prefix("is-admin ") {
                let player = PlayerId(player.parse().unwrap_or(0));
                log.info(format!("{command}: {}", context.is_admin(player)));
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
            if let Some(session) = command.strip_prefix("results ") {
                results(context, session);
                continue;
            }
            match command {
                "frames" => log.info(format!("{} frames, {:.1} s", self.frames, self.time)),
                "name" => log.warning(context.name()),
                "poll-state" => log.info(format!("{:?}", context.poll())),
                "read" => read(context),
                "track" => read_track(context),
                "wetness" => log.info(format!("wetness {:?}", context.track_wetness())),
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

    fn script_message(&mut self, context: &mut Context, script: &str, name: &str, data: &[u8]) {
        let text = String::from_utf8_lossy(data);
        let line = format!("{name} from the script {script}: {text}");
        context.log().info(line);
        if name == "do" && act(context, &text).is_none() {
            misbehave(&text);
        }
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

    /// Does what the text argument `do` says, and lets an error go to the player.
    fn command(&mut self, context: &mut Context, call: &CommandCall) -> Result<()> {
        context.log().info(format!("{call:?}"));
        let Ok(command) = call.text("do") else {
            return Ok(());
        };
        act(context, command).unwrap_or_else(|| {
            misbehave(command);
            Err(Error::new(format!("I can't do {command}")))
        })
    }

    fn refuses(&mut self, context: &Context, applicant: &Applicant) -> Option<Refusal> {
        let log = context.log();
        log.info(format!("{applicant:?}"));
        let rules = fs::read_to_string(context.folder().join("refuse.txt")).unwrap_or_default();
        for rule in rules.lines() {
            let Some((code, word)) = rule.split_once(' ') else {
                misbehave(rule);
                continue;
            };
            let fields = [
                &*applicant.name,
                &*applicant.guid,
                &*applicant.address,
                if applicant.is_spectator {
                    "spectator"
                } else {
                    ""
                },
            ];
            if fields.contains(&word) {
                return Some(Refusal(code.parse().unwrap_or(0)));
            }
        }
        None
    }

    fn unload(&mut self, context: &mut Context) {
        misbehave(&take(context, "unload.txt"));
        context.log().info("goodbye");
    }
}

server_script!(TestScript);
