//! Runs real server scripts outside the server.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use krp_script_hook_host::log;
use krp_script_hook_sdk::server::{
    Applicant, ChatMessage, Event, LeaveReason, Order, Player, PlayerId, PollState, Refusal,
};
use krp_script_hook_sdk::{Disqualification, DriverState, Lap, Offence, SessionKind, SessionState};
use krp_server_hook::{commands, host, joining, messages, polls};

/// A server's folder of its own for each test. The state of the scripts is per thread, so tests
/// don't meet there either; the log is shared, so they use their own script names.
struct Server {
    scripts: PathBuf,
}

/// Cargo puts the examples next to the launcher.
fn built(example: &str) -> PathBuf {
    let launcher = Path::new(env!("CARGO_BIN_EXE_krp-server"));
    launcher
        .with_file_name("examples")
        .join(format!("{example}.dll"))
}

fn folder() -> PathBuf {
    std::env::temp_dir()
        .join("krp-server-tests")
        .join(std::process::id().to_string())
}

fn log_file() -> &'static Path {
    static FILE: OnceLock<PathBuf> = OnceLock::new();
    FILE.get_or_init(|| {
        fs::create_dir_all(folder()).unwrap();
        let file = folder().join("krp-server.log");
        log::open_alone(&file).unwrap();
        file
    })
}

impl Server {
    fn new(test: &str) -> Self {
        log_file();
        let scripts = folder().join(test).join("scripts");
        host::init(&scripts);
        Self { scripts }
    }

    fn install(&self, name: &str, example: &str) {
        let folder = self.scripts.join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::copy(built(example), folder.join(format!("{name}.dll"))).unwrap();
    }

    fn write(&self, script: &str, file: &str, text: &str) {
        fs::write(self.scripts.join(script).join(file), text).unwrap();
    }

    /// Lets a test script run a command in the next frame.
    fn command(&self, script: &str, line: &str) {
        self.write(script, "commands.txt", line);
        host::frame(0.5);
    }
}

/// What a script or the hook has logged so far.
fn logged(source: &str) -> Vec<String> {
    let mark = format!(" [{source}] ");
    fs::read_to_string(log_file())
        .unwrap()
        .lines()
        .filter_map(|line| Some(line.split_once(&mark)?.1.to_owned()))
        .collect()
}

fn hook_logged(text: &str) -> bool {
    logged(log::HOOK).iter().any(|line| line.contains(text))
}

/// A player's script sends a message to a script.
fn message_later(script: &str, name: &str, data: &[u8]) {
    messages::tell_later(script.to_owned(), player(), name.to_owned(), data.to_vec());
}

#[test]
fn a_script_runs_until_the_server_ends() {
    let server = Server::new("frames");
    server.install("runner", "test_server_script");
    host::start_all();
    assert_eq!(host::running(), ["runner"]);
    host::frame(0.5);
    server.command("runner", "frames\nname");
    host::stop_all();
    assert_eq!(
        logged("runner"),
        ["2 frames, 1.0 s", "WARNING runner", "goodbye"]
    );
    assert!(host::running().is_empty());
}

#[test]
fn a_crash_switches_off_only_that_script() {
    let server = Server::new("crash");
    server.install("sturdy", "test_server_script");
    for crash in ["panic", "fault", "overflow"] {
        for moment in ["load", "frame", "unload"] {
            let name = format!("{crash}-in-{moment}");
            server.install(&name, "test_server_script");
            if moment != "frame" {
                server.write(&name, &format!("{moment}.txt"), crash);
            }
        }
    }
    host::start_all();
    for (crash, reason) in [
        ("panic", ""),
        ("fault", ": access violation"),
        ("overflow", ": stack overflow"),
    ] {
        assert!(hook_logged(&format!(
            "ERROR {crash}-in-load did not start{reason}"
        )));
    }
    for (crash, reason) in [
        ("panic", "a panic"),
        ("fault", "access violation"),
        ("overflow", "stack overflow"),
    ] {
        server.command(&format!("{crash}-in-frame"), crash);
        assert!(hook_logged(&format!(
            "ERROR {crash}-in-frame is switched off after {reason}"
        )));
    }
    server.command("sturdy", "frames");
    assert_eq!(logged("sturdy"), ["4 frames, 2.0 s"]);
    host::stop_all();
    assert!(hook_logged("fault-in-unload is switched off"));
    assert_eq!(logged("sturdy").last().unwrap(), "goodbye");
    assert!(host::running().is_empty());
}

#[test]
fn says_why_a_script_does_not_start() {
    let server = Server::new("wrong");
    server.install("stubborn", "test_server_script");
    server.write("stubborn", "load.txt", "refuse");
    server.install("misplaced", "script_for_players");
    server.install("futuristic", "newer_server_script");
    fs::create_dir_all(server.scripts.join("hollow")).unwrap();
    host::start_all();
    assert!(host::running().is_empty());
    assert_eq!(logged("stubborn"), ["ERROR no, thanks"]);
    assert!(hook_logged("ERROR misplaced is a script for players"));
    assert!(hook_logged("hollow.dll is missing"));
    // Not the hook, which is another product
    assert!(hook_logged("ERROR futuristic was built for version 0.9999"));
    assert!(hook_logged("update krp-server"));
}

fn player() -> Player {
    Player {
        id: PlayerId(11),
        name: "Zoë".into(),
        guid: "AB12".into(),
        number: 7,
        ..Player::default()
    }
}

#[test]
fn every_event_reaches_every_script_in_the_next_frame() {
    let server = Server::new("events");
    server.install("listener", "test_server_script");
    server.install("witness", "test_server_script");
    host::start_all();
    let events = [
        Event::PlayerJoined(player()),
        Event::PlayerLeft {
            player: player(),
            reason: LeaveReason::KICKED,
        },
        Event::EventStarted,
        Event::SessionStarted {
            kind: SessionKind::FINAL,
            group: 0,
        },
        Event::SessionState(SessionState::LIGHTS),
        Event::Lap(Lap {
            number: 7,
            ..Lap::default()
        }),
        Event::Split {
            number: 7,
            lap: 1,
            split: 0,
            time: 13864,
        },
        Event::Out {
            number: 7,
            state: DriverState::DISQUALIFIED,
            reason: Disqualification::RACE_DIRECTOR,
        },
        Event::Penalty {
            number: 7,
            lap: 1,
            offence: Offence::CUTTING,
            time: 5000,
        },
        Event::Chat(ChatMessage {
            player: player(),
            text: "/best".into(),
        }),
        Event::CounterpartStarted(player()),
        Event::CounterpartStopped(player()),
        Event::DroveOut(player()),
        Event::WentToPit(player()),
        Event::BecameDriver(player()),
        Event::SetupChanged { number: 7 },
        Event::OperatorLine("!hello".into()),
        Event::HookReady(player()),
        Event::PollEnded(PollState::new(&[2, 1], 4, 0.0)),
        Event::GamePollStarted {
            player: player(),
            order: Order::Kick(player()),
        },
        Event::GamePollEnded {
            order: Order::StartSession(SessionKind::FINAL),
            yes: 1,
            no: 0,
            is_approved: true,
        },
        Event::AdminOrder {
            player: player(),
            order: Order::RestartEvent,
        },
    ];
    for event in events {
        host::event_later(event);
    }
    assert!(logged("listener").is_empty());
    host::frame(0.5);
    let expected = events.map(|event| format!("{event:?}"));
    assert_eq!(logged("listener"), expected);
    assert_eq!(logged("witness"), expected);
    host::frame(0.5);
    assert_eq!(logged("listener").len(), events.len());
}

fn applicant() -> Applicant {
    Applicant {
        id: PlayerId(11),
        name: "Zoë".into(),
        guid: "AB12".into(),
        address: "192.0.2.7".into(),
        is_spectator: false,
    }
}

#[test]
fn the_first_script_that_refuses_decides() {
    let server = Server::new("applicants");
    for name in ["doorman", "porter", "waiter"] {
        server.install(name, "test_server_script");
    }
    host::start_all();
    assert_eq!(joining::ask(applicant()), None);
    for (word, code, refusal) in [
        ("Zoë", 11, Refusal::NOT_LISTED),
        ("AB12", 13, Refusal::SLOTS_BOOKED),
        ("192.0.2.7", 12, Refusal::BLACKLISTED),
        // Not one of the reasons that the game shows, but not a yes either
        ("Zoë", 3, Refusal::NOT_LISTED),
        ("Zoë", 0, Refusal::NOT_LISTED),
    ] {
        server.write("porter", "refuse.txt", &format!("{code} {word}"));
        assert_eq!(joining::ask(applicant()), Some(refusal));
    }
    server.write("porter", "refuse.txt", "11 Zoe\n3 AB1");
    assert_eq!(joining::ask(applicant()), None);
    let question = format!("{:?}", applicant());
    assert_eq!(logged("doorman"), vec![question.clone(); 7]);
    // Those after the one who refuses aren't asked
    assert_eq!(logged("waiter"), vec![question; 2]);
    assert!(hook_logged("porter refused \"Zoë\": SLOTS_BOOKED"));
}

#[test]
fn a_script_that_crashes_refuses_nobody() {
    let server = Server::new("applicant-crash");
    for name in ["fainting", "gruff"] {
        server.install(name, "test_server_script");
    }
    server.write("fainting", "refuse.txt", "fault");
    server.write("gruff", "refuse.txt", "7 Zoë");
    host::start_all();
    assert_eq!(joining::ask(applicant()), Some(Refusal::RACE_STARTED));
    assert!(hook_logged(
        "fainting is switched off after access violation"
    ));
    assert_eq!(host::running(), ["gruff"]);
    host::stop_all();
    assert_eq!(joining::ask(applicant()), None);
}

#[test]
fn a_crash_in_an_event_switches_off_only_that_script() {
    let server = Server::new("event-crash");
    for name in ["calm", "jumpy", "steady"] {
        server.install(name, "test_server_script");
    }
    server.write("jumpy", "event.txt", "fault");
    host::start_all();
    host::event_later(Event::EventStarted);
    host::frame(0.5);
    host::event_later(Event::EventStarted);
    host::frame(0.5);
    assert_eq!(host::running(), ["calm", "steady"]);
    assert_eq!(logged("jumpy"), ["EventStarted"]);
    assert_eq!(logged("steady"), ["EventStarted", "EventStarted"]);
}

#[test]
fn a_message_reaches_only_its_script_in_the_next_frame() {
    let server = Server::new("messages");
    server.install("radio", "test_server_script");
    server.install("horn", "test_server_script");
    host::start_all();
    message_later("radio", "seen", b"one");
    // It answers while it gets the message
    message_later("radio", "do", b"send 11 show it");
    message_later("radio", "seen", b"two");
    assert!(logged("radio").is_empty());
    host::frame(0.5);
    assert_eq!(
        logged("radio"),
        [
            "seen from Zo\u{eb}: one",
            "do from Zo\u{eb}: send 11 show it",
            "seen from Zo\u{eb}: two"
        ]
    );
    assert!(logged("horn").is_empty());
}

#[test]
fn a_crash_in_a_message_switches_off_only_that_script() {
    let server = Server::new("message-crash");
    for name in ["message-panic", "message-fault", "message-calm"] {
        server.install(name, "test_server_script");
    }
    host::start_all();
    message_later("message-panic", "do", b"panic");
    message_later("message-fault", "do", b"fault");
    message_later("message-calm", "seen", b"fine");
    host::frame(0.5);
    assert_eq!(host::running(), ["message-calm"]);
    assert_eq!(logged("message-calm"), ["seen from Zo\u{eb}: fine"]);
}

/// A player writes a command into the chat.
fn write(line: &str) {
    commands::run_later(player(), line.to_owned());
}

/// What a script has got as commands: the name and the arguments.
fn commands_of(script: &str) -> Vec<String> {
    logged(script)
        .iter()
        .filter_map(|line| line.strip_prefix("CommandCall "))
        .filter_map(|line| {
            Some(
                line.split_once("name: ")?
                    .1
                    .rsplit_once("name: ")?
                    .1
                    .to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_command_reaches_only_its_script_in_the_next_frame() {
    let server = Server::new("commands");
    for name in ["first", "second"] {
        server.install(name, "test_server_script");
    }
    host::start_all();
    server.command("first", "register penalty driver:number why:text?");
    server.command("second", "register best");
    server.command("second", "register Penalty");
    assert_eq!(
        logged("second").pop().unwrap(),
        r#"register Penalty: Err(Taken { by: "first" })"#
    );
    write("penalty 7 too fast");
    write("Best");
    // The hook answers these
    write("penalty seven");
    write("help");
    write("nothing");
    assert!(commands_of("first").is_empty());
    host::frame(0.5);
    assert_eq!(
        commands_of("first"),
        [r#""penalty", values: [("driver", "7"), ("why", "too fast")] }"#]
    );
    assert_eq!(commands_of("second"), [r#""best", values: [] }"#]);
}

#[test]
fn a_script_that_crashes_in_its_command_loses_the_name() {
    let server = Server::new("command-crash");
    for name in ["heir", "owner"] {
        server.install(name, "test_server_script");
    }
    host::start_all();
    server.command("owner", "register try do:text");
    server.command("heir", "register try do:text");
    assert!(logged("heir").pop().unwrap().contains("Taken"));
    write("try something");
    write("try panic");
    write("try something");
    host::frame(0.5);
    assert_eq!(host::running(), ["heir"]);
    assert_eq!(commands_of("owner").len(), 2);
    server.command("heir", "register try do:text");
    write("try something");
    host::frame(0.5);
    assert_eq!(commands_of("heir").len(), 1);
}

/// What a script has read of its poll: its state or its end.
fn poll_states(script: &str) -> Vec<String> {
    let mut lines = logged(script);
    lines.retain(|line| line.contains("PollState"));
    lines
}

#[test]
fn a_poll_counts_votes_and_ends_only_for_its_script() {
    let server = Server::new("polls");
    for name in ["asker", "bystander"] {
        server.install(name, "test_server_script");
    }
    host::start_all();
    server.command("asker", "poll 30 Rain? | Yes | No");
    server.command("bystander", "poll 30 Sun? | Yes | No");
    assert!(
        logged("bystander")
            .pop()
            .unwrap()
            .ends_with(r#"Err(Taken { by: "asker" })"#)
    );
    server.command("asker", "poll 30 Sun? | Yes | No");
    assert!(logged("asker").pop().unwrap().contains("a poll already"));
    write("vote 2");
    write("vote 3");
    server.command("bystander", "poll-state");
    assert_eq!(logged("bystander").pop().unwrap(), "None");
    server.command("asker", "poll-state");
    assert!(poll_states("asker").pop().unwrap().contains("[0, 1, 0,"));
    server.command("asker", "end-poll");
    polls::frame();
    host::frame(0.5);
    let end = poll_states("asker").pop().unwrap();
    assert!(end.starts_with("PollEnded(PollState { votes: [0, 1, 0,"));
    assert!(end.contains("seconds_left: 0.0"), "{end}");
    assert!(poll_states("bystander").is_empty());
}

#[test]
fn a_poll_that_is_cancelled_or_whose_script_crashes_has_no_result() {
    let server = Server::new("polls-cancelled");
    for name in ["careful", "careless"] {
        server.install(name, "test_server_script");
    }
    host::start_all();
    server.command("careful", "poll 30 Rain? | Yes | No");
    server.command("careful", "cancel-poll");
    server.command("careless", "poll 30 Sun? | Yes | No\npanic");
    // Free again
    server.command("careful", "poll 30 Rain? | Yes | No");
    assert!(logged("careful").pop().unwrap().ends_with("Ok(())"));
    server.command("careful", "cancel-poll");
    polls::frame();
    host::frame(0.5);
    assert!(poll_states("careful").is_empty());
}

#[test]
fn server_scripts_send_each_other_messages() {
    let server = Server::new("talk");
    for name in ["cup", "marshal", "witness-2"] {
        server.install(name, "test_server_script");
    }
    host::start_all();
    server.command("cup", "talk marshal do talk cup re done\ntalk all hi there");
    assert!(logged("marshal").is_empty());
    message_later("marshal", "hi", b"player");
    host::frame(0.5);
    assert_eq!(
        logged("marshal"),
        [
            "hi from Zo\u{eb}: player",
            "do from the script cup: talk cup re done",
            "hi from the script cup: there"
        ]
    );
    host::frame(0.5);
    assert_eq!(logged("witness-2"), ["hi from the script cup: there"]);
    assert_eq!(
        logged("cup").pop().unwrap(),
        "re from the script marshal: done"
    );
    server.command(
        "cup",
        "talk nobody hi there\nruns-script marshal\nruns-script nobody",
    );
    assert_eq!(
        logged("cup").split_off(3),
        [
            "talk nobody hi there: Err(Failed(\"no script nobody runs\"))",
            "runs-script marshal: true",
            "runs-script nobody: false"
        ]
    );
}

#[test]
fn scripts_hear_of_each_other_but_not_of_one_that_does_not_start() {
    let server = Server::new("presence");
    for name in ["eager", "failing", "hearing"] {
        server.install(name, "test_server_script");
        server.write(name, "hear.txt", "");
    }
    server.write("eager", "load.txt", "talk all hi early");
    server.write("failing", "load.txt", "talk all hi lost\nrefuse");
    host::start_all();
    host::frame(0.5);
    assert_eq!(logged("eager"), ["ScriptStarted { name: \"hearing\" }"]);
    // Also of the one that was there before
    assert_eq!(
        logged("hearing"),
        [
            "ScriptStarted { name: \"eager\" }",
            "hi from the script eager: early"
        ]
    );
    server.command("eager", "panic");
    host::frame(0.5);
    assert_eq!(
        logged("hearing").pop().unwrap(),
        "ScriptStopped { name: \"eager\" }"
    );
}

#[test]
fn without_a_server_there_is_nothing_and_every_action_says_why() {
    let server = Server::new("nowhere");
    server.install("lost", "test_server_script");
    host::start_all();
    server.command("lost", "read");
    assert_eq!(
        logged("lost"),
        [
            "server None",
            "session None",
            "track None",
            "None",
            "starting grid []",
            "0 tracks"
        ]
    );
    server.command("lost", "kart 7\ntrack\nplace 1 2 3");
    let answers = logged("lost").split_off(6);
    assert_eq!(
        answers[..5],
        [
            "kart 7 None",
            "line []",
            "checkpoints []",
            "pit []",
            "grid []"
        ]
    );
    assert!(answers[5].ends_with(": None, None, None"), "{}", answers[5]);
    server.command("lost", "results QUALIFYING 1");
    assert_eq!(logged("lost").pop().unwrap(), "QUALIFYING 1: 0 standings");
    for (command, reason) in [
        ("say hello", "no server"),
        ("tell 11 hello", "no server"),
        ("say ", "nothing to send"),
        ("say two\tparts", "line breaks"),
        ("send all show hello", "no player runs lost"),
        ("send 11 show hello", "no player with the number 11"),
        ("kick 11", "no player with the number 11"),
        ("mute 11", "no player with the number 11"),
        ("unmute 11", "no player with the number 11"),
        ("register help", "krp-server's own command"),
        ("register vote", "krp-server's own command"),
        ("stop-game-poll", "none of the game's own polls runs"),
        ("admin 11", "no player with the number 11"),
        ("no-admin 11", "no player with the number 11"),
        ("register two:words why", "is not 1 to 20 letters"),
        ("disqualify 7", "no server"),
        ("ban 11", "no player with the number 11"),
        ("penalty 7 5", "no server"),
        ("grid 7 1", "no server"),
        ("penalty 7 0", "not from 1"),
        ("last 7", "no server"),
        ("close", "no server"),
        ("start FINAL", "no server"),
        ("start HEAT", "HEAT can't be started"),
        ("restart essay rain", "no server"),
        ("wet 0.5", "no server"),
        ("wet 1.5", "1.5 is not from 0 to 1"),
        ("wet nan", "NaN is not from 0 to 1"),
        ("clean", "no server"),
        ("weather 2", "no server"),
        ("weather 3", "there is no Conditions(3)"),
        ("weather 2 1 51", "51 is not from 0 to 50"),
        ("restart name=Cup race=5 rules=no_aids", "no server"),
        ("show 11 title - Hello", "no player with the number 11"),
        ("tone 11 440 0.5", "no player with the number 11"),
        ("tone all 440 0.5", "no player has a krp-script-hook"),
        ("hold 11 102 0.5", "no player with the number 11"),
        ("hud 11 1", "no player with the number 11"),
    ] {
        server.command("lost", command);
        let answer = logged("lost").pop().unwrap();
        assert!(answer.contains(&format!("{command}: Err(")), "{answer}");
        assert!(answer.contains(reason), "{answer}");
    }
    server.command("lost", &format!("say {}", "x".repeat(100)));
    let answer = logged("lost").pop().unwrap();
    assert!(answer.contains("takes more than 99 bytes"), "{answer}");
    server.command("lost", &format!("send all show {}", "x".repeat(262_145)));
    let answer = logged("lost").pop().unwrap();
    assert!(
        answer.contains("has 262145 bytes, more than 262144"),
        "{answer}"
    );
    server.command("lost", "runs 11");
    assert_eq!(logged("lost").pop().unwrap(), "runs 11: false");
    server.command("lost", "away 11");
    assert_eq!(logged("lost").pop().unwrap(), "away 11: false");
    server.command("lost", "muted 11");
    assert_eq!(logged("lost").pop().unwrap(), "muted 11: false");
    server.command("lost", "wetness\nrelease");
    assert_eq!(
        logged("lost").split_off(logged("lost").len() - 2),
        ["wetness None", "release: Ok(())"]
    );
    server.command("lost", "hook 11");
    assert_eq!(logged("lost").pop().unwrap(), "hook 11: None");
}

#[test]
fn a_script_can_hold_things_for_all_before_anybody_is_there() {
    let server = Server::new("acts");
    server.install("host", "test_server_script");
    server.install("guest", "test_server_script");
    host::start_all();
    let answer = |script: &str, command: &str| {
        server.command(script, command);
        logged(script).pop().unwrap()
    };
    let is = |script: &str, command: &str, text: &str| {
        let answer = answer(script, command);
        assert!(answer.contains(text), "{answer}");
    };
    for (command, text) in [
        ("show all title - Hello", "Ok(())"),
        ("show all title 5 Hello again", "Ok(())"),
        ("show all title -5 Hello", "-5 is not from 0"),
        ("show all title - ", "the text is empty"),
        ("show all title - one\ttwo", "control characters"),
        ("tone all 9 0.5", "9 is not from 50 to 5000"),
        ("tone all 440 60", "60 is not from 0.02 to 5"),
        ("hold all 102 0.5", "Ok(())"),
        ("hold all 102 21", "21 is not from 0 to 20"),
        ("hold all 109 0.5", "0.5 is not a whole number"),
        ("hold all 0 1", "FUEL can't be held"),
        ("hold all 99 1", "there is no KartValue(99)"),
        ("hud all 1", "Ok(())"),
        ("hud all 9", "there is no HudPart(9)"),
        ("reach 11", "false"),
    ] {
        is("host", command, text);
    }
    is("guest", "hold all 102 1", "Taken { by: \"host\" }");
    is("guest", "hud all 1", "Taken { by: \"host\" }");
    is("guest", "show all title - Hello", "Ok(())");
    is("host", "let all 102", "Ok(())");
    is("guest", "hold all 102 1", "Ok(())");
    // What a script held goes with it
    server.command("host", "panic");
    is("guest", "hud all 1", "Ok(())");
}

#[test]
fn a_script_can_share_state_before_anybody_is_there() {
    let server = Server::new("state");
    server.install("keeper", "test_server_script");
    host::start_all();
    let long_key = "k".repeat(65);
    for (command, answer) in [
        ("share all score 1".to_owned(), "Ok(())"),
        ("share all score".to_owned(), "Ok(())"),
        (format!("share all {long_key} 1"), "the key has 65 bytes"),
        (
            format!("share all map {}", "x".repeat(65_536)),
            "too much shared state for all: the values have 65672 bytes, more than 65536",
        ),
        (
            "share 11 score 1".to_owned(),
            "no player with the number 11",
        ),
        ("unshare all score".to_owned(), "Ok(())"),
        ("unshare all score".to_owned(), "Ok(())"),
        ("unshare 11 score".to_owned(), "Ok(())"),
    ] {
        server.command("keeper", &command);
        let logged = logged("keeper").pop().unwrap();
        assert!(logged.contains(answer), "{logged}");
    }
}
