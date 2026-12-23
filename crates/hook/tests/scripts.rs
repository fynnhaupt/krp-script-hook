//! Runs real script DLLs outside the game.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use krp_script_hook::{events, host, log, messages};
use krp_script_hook_sdk::{Event, EventKind, Telemetry};

/// A scripts folder of its own for each test. The host's state is per thread, so tests don't meet
/// there either; the log is shared, so they use their own script names.
struct Game {
    scripts: PathBuf,
}

/// Cargo puts the examples next to the tests' folder.
fn built(example: &str) -> PathBuf {
    let mut folder = std::env::current_exe().unwrap();
    while folder.pop() {
        let dll = folder.join("examples").join(format!("{example}.dll"));
        if dll.is_file() {
            return dll;
        }
    }
    panic!("{example}.dll is not built");
}

fn folder() -> PathBuf {
    std::env::temp_dir()
        .join("krp-script-hook-tests")
        .join(std::process::id().to_string())
}

fn log_file() -> &'static Path {
    static FILE: OnceLock<PathBuf> = OnceLock::new();
    FILE.get_or_init(|| {
        fs::create_dir_all(folder()).unwrap();
        let file = folder().join("log.txt");
        log::open(&file).unwrap();
        file
    })
}

impl Game {
    fn new(test: &str) -> Self {
        log_file();
        let scripts = folder().join(test);
        host::init(&scripts);
        Self { scripts }
    }

    fn install(&self, name: &str, dll: &Path) {
        let folder = self.scripts.join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::copy(dll, folder.join(format!("{name}.dll"))).unwrap();
    }

    fn write(&self, script: &str, file: &str, text: &str) {
        fs::write(self.scripts.join(script).join(file), text).unwrap();
    }

    /// Lets a test script run a command in the next frame.
    fn command(&self, script: &str, line: &str) {
        fs::write(self.scripts.join(script).join("commands.txt"), line).unwrap();
        host::frame(0.01);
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

/// The server sends a message to a script.
fn message_later(script: &str, name: &str, data: &[u8]) {
    messages::tell_later(script.to_owned(), name.to_owned(), data.to_vec());
}

#[test]
fn a_script_gets_frames_until_the_game_closes() {
    let game = Game::new("frames");
    game.install("runner", &built("test_script"));
    host::start_all();
    for _ in 0..3 {
        host::frame(0.01);
    }
    game.command("runner", "frames\nsay on");
    host::stop_all();
    assert_eq!(logged("runner"), ["3 frames", "on", "goodbye"]);
    assert!(host::running().is_empty());
}

#[test]
fn stopped_scripts_start_anew_but_not_after_a_crash() {
    let game = Game::new("again");
    game.install("returns", &built("test_script"));
    game.install("stays-off", &built("test_script"));
    host::start_all();
    game.command("stays-off", "panic");
    game.command("returns", "frames\nhotkey F7");
    host::stop_all();
    assert!(host::running().is_empty());
    host::frame(0.01);
    host::start_all();
    assert_eq!(host::running(), ["returns"]);
    game.command("returns", "frames\nhotkey F7");
    host::stop_all();
    // Nothing is left of the first run, neither its state nor its hotkey
    assert_eq!(
        logged("returns"),
        [
            "1 frames",
            "F7: Ok(())",
            "goodbye",
            "0 frames",
            "F7: Ok(())",
            "goodbye"
        ]
    );
}

#[test]
fn a_script_that_crashes_while_it_is_loaded_is_not_tried_again() {
    let game = Game::new("faulty");
    game.install("faulty", &built("faulty_script"));
    for _ in 0..2 {
        host::start_all();
        host::stop_all();
    }
    let tries = logged(log::HOOK)
        .iter()
        .filter(|line| line.contains("faulty can't be loaded: access violation"))
        .count();
    assert_eq!(tries, 1);
}

#[test]
fn stopping_tells_whether_a_script_can_start_again() {
    let game = Game::new("stopping");
    fs::create_dir_all(game.scripts.join("only-a-folder")).unwrap();
    game.install("for-servers", &built("script_for_servers"));
    host::start_all();
    assert!(!host::stop_all());
    game.install("fine", &built("test_script"));
    host::start_all();
    assert!(host::stop_all());
    host::start_all();
    game.command("fine", "panic");
    assert!(!host::stop_all());
}

#[test]
fn scripts_that_start_during_an_event_are_told_that_it_is_open() {
    let game = Game::new("late");
    game.install("latecomer", &built("test_script"));
    let start = || {
        host::start_all();
        events::tell_open();
        host::stop_all();
    };
    // No event yet
    start();
    let mut data = [0_u8; 208];
    data[..4].copy_from_slice(&EventKind::TESTING.0.to_le_bytes());
    // SAFETY: as the game calls it, with as many bytes as it says.
    unsafe { events::RaceEvent(data.as_ptr().cast(), 208) };
    start();
    assert_eq!(
        logged("latecomer"),
        ["goodbye", "Opened(TESTING)", "goodbye"]
    );
}

#[test]
fn events_and_telemetry_reach_every_script() {
    let game = Game::new("events");
    game.install("listener", &built("test_script"));
    game.install("witness", &built("test_script"));
    host::start_all();
    host::event(Event::DriverJoined { number: 7 });
    host::telemetry(&Telemetry {
        time: 1.5,
        ..Telemetry::default()
    });
    for script in ["listener", "witness"] {
        let lines = logged(script);
        let last: Vec<_> = lines.iter().rev().take(2).collect();
        assert_eq!(last, ["1.50 s", "DriverJoined { number: 7 }"]);
    }
}

#[test]
fn a_crash_switches_off_only_that_script() {
    let game = Game::new("crash");
    game.install("sturdy", &built("test_script"));
    for crash in ["panic", "fault", "overflow", "recurse"] {
        game.install(&format!("bad-{crash}"), &built("test_script"));
    }
    host::start_all();
    for (crash, reason) in [
        ("panic", "a panic"),
        ("fault", "access violation"),
        ("overflow", "stack overflow"),
        // Inside a call to the hook, whose state must stay usable
        ("recurse", "stack overflow"),
    ] {
        game.command(&format!("bad-{crash}"), crash);
        assert!(hook_logged(&format!(
            "bad-{crash} is switched off after {reason}"
        )));
    }
    assert_eq!(host::running(), ["sturdy"]);
    game.command("sturdy", "frames");
    assert_eq!(logged("sturdy").last().unwrap(), "4 frames");
    let panic = logged("bad-panic").pop().unwrap();
    assert!(
        panic.contains("on command") && panic.contains("test_script.rs"),
        "{panic}"
    );
}

#[test]
fn a_message_reaches_only_its_script_in_the_next_frame() {
    let game = Game::new("messages");
    game.install("radio", &built("test_script"));
    game.install("horn", &built("test_script"));
    host::start_all();
    message_later("radio", "show", b"one");
    message_later("nobody", "show", b"lost");
    // It answers while it gets the message
    message_later("radio", "do", b"send seen it");
    message_later("radio", "show", "zwei \u{fc}".as_bytes());
    assert!(logged("radio").is_empty());
    host::frame(0.01);
    assert_eq!(
        logged("radio"),
        [
            "show: one",
            "do: send seen it",
            "send seen: Err(Failed(\"the player is not on a server\"))",
            "show: zwei \u{fc}"
        ]
    );
    assert!(logged("horn").is_empty());
}

#[test]
fn a_crash_in_a_message_switches_off_only_that_script() {
    let game = Game::new("message-crash");
    for name in ["message-panic", "message-fault", "message-calm"] {
        game.install(name, &built("test_script"));
    }
    host::start_all();
    message_later("message-panic", "do", b"panic");
    message_later("message-fault", "do", b"fault");
    // Comes too late
    message_later("message-fault", "show", b"more");
    message_later("message-calm", "show", b"fine");
    host::frame(0.01);
    assert_eq!(host::running(), ["message-calm"]);
    assert_eq!(logged("message-calm"), ["show: fine"]);
    assert_eq!(logged("message-fault"), ["do: fault"]);
}

#[test]
fn a_message_that_is_too_long_is_refused() {
    let game = Game::new("message-size");
    game.install("chatty", &built("test_script"));
    host::start_all();
    for (name, size, reason) in [
        (65, 1, "the message's name has 65 bytes, more than 64"),
        (1, 262_145, "the message has 262145 bytes, more than 262144"),
        (64, 262_144, "the player is not on a server"),
    ] {
        let line = format!("send {} {}", "n".repeat(name), "x".repeat(size));
        game.command("chatty", &line);
        let answer = logged("chatty").pop().unwrap();
        assert!(answer.contains(reason), "{answer}");
    }
}

#[test]
fn a_message_goes_to_one_script_or_to_all_others_in_the_next_frame() {
    let game = Game::new("talk");
    for name in ["talk-a", "talk-b", "talk-c"] {
        game.install(name, &built("test_script"));
    }
    host::start_all();
    game.command(
        "talk-b",
        "talk talk-c hi one\ntalk all hi \"to all\"\ntalk talk-a hi three",
    );
    assert_eq!(
        logged("talk-b"),
        [
            "talk to talk-c: Ok(())",
            "talk to all: Ok(())",
            "talk to talk-a: Ok(())"
        ]
    );
    // Also for the one whose frame came after that of the sender
    assert!(logged("talk-a").is_empty() && logged("talk-c").is_empty());
    host::frame(0.01);
    host::frame(0.01);
    assert_eq!(
        logged("talk-a"),
        [
            "hi from the script talk-b in frame 1: to all",
            "hi from the script talk-b in frame 1: three"
        ]
    );
    assert_eq!(
        logged("talk-c"),
        [
            "hi from the script talk-b in frame 1: one",
            "hi from the script talk-b in frame 1: to all"
        ]
    );
    assert_eq!(logged("talk-b").len(), 3);
}

#[test]
fn an_answer_to_a_script_comes_one_frame_later() {
    let game = Game::new("answer");
    game.install("asks", &built("test_script"));
    game.install("answers", &built("test_script"));
    host::start_all();
    game.command("asks", "talk answers do \"talk asks re yes\"");
    host::frame(0.01);
    assert_eq!(logged("asks").len(), 1);
    host::frame(0.01);
    assert_eq!(
        logged("asks")[1..],
        ["re from the script answers in frame 2: yes"]
    );
}

#[test]
fn what_a_script_sends_in_an_event_or_a_message_of_the_server_waits_for_the_next_frame() {
    let game = Game::new("talk-event");
    game.install("relays", &built("test_script"));
    game.install("receives", &built("test_script"));
    host::start_all();
    message_later("relays", "do", b"talk receives hi there");
    host::frame(0.01);
    assert!(logged("receives").is_empty());
    host::frame(0.01);
    assert_eq!(
        logged("receives"),
        ["hi from the script relays in frame 1: there"]
    );
}

#[test]
fn a_message_to_a_script_that_can_not_have_it_says_why() {
    let game = Game::new("talk-wrong");
    game.install("lonely", &built("test_script"));
    game.install("gone", &built("test_script"));
    host::start_all();
    game.command("gone", "panic");
    for (line, reason) in [
        ("talk nobody hi there".to_owned(), "no script nobody runs"),
        ("talk gone hi there".to_owned(), "no script gone runs"),
        ("talk Lonely hi there".to_owned(), "no script Lonely runs"),
        (
            "talk lonely hi me".to_owned(),
            "lonely is this script itself",
        ),
        (
            format!("talk all {} x", "n".repeat(65)),
            "the message's name has 65 bytes, more than 64",
        ),
        (
            format!("talk all hi {}", "x".repeat(262_145)),
            "the message has 262145 bytes, more than 262144",
        ),
        // Nobody has to be there
        (format!("talk all hi {}", "x".repeat(262_144)), "Ok(())"),
    ] {
        game.command("lonely", &line);
        let answer = logged("lonely").pop().unwrap();
        assert!(answer.contains(reason), "{answer}");
    }
    game.command("lonely", "runs lonely gone nobody");
    let answers = logged("lonely").split_off(7);
    assert_eq!(
        answers,
        [
            "lonely runs: true",
            "gone runs: false",
            "nobody runs: false"
        ]
    );
}

#[test]
fn a_script_can_send_only_so_much_to_others_in_a_frame() {
    let game = Game::new("talk-limit");
    game.install("floods", &built("test_script"));
    game.install("endures", &built("test_script"));
    host::start_all();
    for (size, count, reason) in [
        (0, 256, "256 messages"),
        (262_144, 16, "4456448 bytes, more than 4194304"),
        // It counts anew in each frame
        (0, 256, "256 messages"),
    ] {
        let before = logged("endures").len();
        game.command("floods", &format!("burst {size}"));
        let answer = logged("floods").pop().unwrap();
        assert!(answer.starts_with(&format!("sent {count}: ")), "{answer}");
        assert!(answer.contains(reason), "{answer}");
        // Another script still can
        game.command("endures", "talk floods hi there");
        assert_eq!(logged("endures").len(), before + count + 1);
        assert!(logged("endures").pop().unwrap().contains("Ok(())"));
    }
}

#[test]
fn a_crash_in_a_message_of_a_script_switches_off_only_the_receiver() {
    let game = Game::new("talk-crash");
    for name in ["bad-advice", "falls", "unmoved"] {
        game.install(name, &built("test_script"));
    }
    game.write("unmoved", "hear.txt", "");
    host::start_all();
    game.command(
        "bad-advice",
        "talk falls do \"talk all last words\"\ntalk falls do fault\ntalk falls do name\ntalk unmoved hi there",
    );
    host::frame(0.01);
    assert_eq!(host::running(), ["bad-advice", "unmoved"]);
    assert_eq!(
        logged("falls").last().unwrap(),
        "do from the script bad-advice in frame 1: fault"
    );
    host::frame(0.01);
    // What it had sent comes before the news of its end
    assert_eq!(
        logged("unmoved"),
        [
            "ScriptStarted { name: \"bad-advice\" }",
            "ScriptStarted { name: \"falls\" }",
            "hi from the script bad-advice in frame 1: there",
            "last from the script falls in frame 2: words",
            "ScriptStopped { name: \"falls\" }",
        ]
    );
}

#[test]
fn nothing_that_waited_comes_after_all_scripts_have_stopped() {
    let game = Game::new("talk-again");
    for name in ["old-sender", "old-listener"] {
        game.install(name, &built("test_script"));
    }
    game.write("old-listener", "hear.txt", "");
    host::start_all();
    game.command("old-sender", "talk all hi there");
    host::stop_all();
    host::start_all();
    host::frame(0.01);
    assert_eq!(
        logged("old-listener"),
        [
            "ScriptStarted { name: \"old-sender\" }",
            "goodbye",
            "ScriptStarted { name: \"old-sender\" }"
        ]
    );
}

#[test]
fn a_message_of_a_script_is_none_of_the_server() {
    let game = Game::new("talk-kinds");
    game.install("mixed", &built("test_script"));
    game.install("sly", &built("test_script"));
    host::start_all();
    message_later("mixed", "hi", b"server");
    game.command("sly", "talk mixed hi script");
    host::frame(0.01);
    assert_eq!(
        logged("mixed"),
        ["hi: server", "hi from the script sly in frame 1: script"]
    );
}

#[test]
fn without_a_server_there_is_no_state() {
    let game = Game::new("no-state");
    game.install("asker", &built("test_script"));
    host::start_all();
    game.command("asker", "state score");
    assert_eq!(logged("asker"), ["score is None"]);
}

#[test]
fn a_hotkey_belongs_to_the_first_script_until_that_is_gone() {
    let game = Game::new("conflict");
    game.install("early", &built("test_script"));
    game.install("late", &built("test_script"));
    host::start_all();
    game.command("early", "hotkey F6");
    game.command("late", "hotkey F6");
    let answer = logged("late").pop().unwrap();
    assert!(answer.contains("early"), "{answer}");
    game.command("early", "panic");
    game.command("late", "hotkey F6");
    assert_eq!(logged("late").last().unwrap(), "F6: Ok(())");
}

#[test]
fn an_input_of_a_controller_belongs_to_the_first_script_until_that_is_gone() {
    let game = Game::new("pads");
    game.install("early", &built("test_script"));
    game.install("late", &built("test_script"));
    host::start_all();
    let command = "pads hotkey \"wheel BUTTON 3\"";
    game.command("early", command);
    game.command("late", command);
    let answer = logged("late").pop().unwrap();
    assert!(answer.contains("early"), "{answer}");
    game.command("early", "panic");
    game.command("late", command);
    let answer = logged("late").pop().unwrap();
    assert_eq!(answer, "hotkey wheel BUTTON 3: ok");
}

#[test]
fn without_a_wheel_there_is_a_name_but_no_force() {
    let game = Game::new("no-wheel");
    game.install("driver", &built("test_script"));
    host::start_all();
    game.command(
        "driver",
        "pads list\npads name \"wheel AXIS 2\"\npads value \"wheel AXIS 2\"\npads bound 0\npads feel",
    );
    let answers = [
        "list: []",
        "name wheel AXIS 2: Axis 2 +",
        "value wheel AXIS 2: 0",
        "bound 0: []",
        "feel: None",
    ];
    assert_eq!(logged("driver"), answers);
}

#[test]
fn a_force_that_could_hurt_is_refused() {
    let game = Game::new("force");
    game.install("shaker", &built("test_script"));
    host::start_all();
    game.command("shaker", "pads force 10.5");
    let answer = logged("shaker").pop().unwrap();
    assert!(answer.contains("10.5"), "{answer}");
}

#[test]
fn says_what_is_wrong() {
    let game = Game::new("wrong");
    game.install("ancient", &built("old_script"));
    game.install("two words", &built("test_script"));
    fs::create_dir_all(game.scripts.join("empty")).unwrap();
    fs::create_dir_all(game.scripts.join("broken")).unwrap();
    fs::write(game.scripts.join("broken/broken.dll"), "no DLL").unwrap();
    host::start_all();
    assert_eq!(host::running(), ["two words"]);
    game.command("two words", "name\nsay \"C:\\a b\" c");
    assert_eq!(logged("two words"), ["two words", "C:\\a b|c"]);
    assert!(hook_logged("ERROR ancient was built for version 0.9999"));
    assert!(hook_logged("update the hook"));
    assert!(hook_logged("empty.dll is missing"));
    assert!(hook_logged("ERROR broken can't be loaded"));
}

#[test]
fn a_server_script_is_told_apart() {
    let game = Game::new("kinds");
    game.install("misplaced", &built("script_for_servers"));
    host::start_all();
    assert!(host::running().is_empty());
    assert!(hook_logged(
        "ERROR misplaced is a script for a dedicated server"
    ));
}

#[test]
fn a_part_of_the_hud_belongs_to_one_script_until_that_is_gone() {
    let game = Game::new("hud");
    game.install("painter", &built("test_script"));
    game.install("rival", &built("test_script"));
    host::start_all();
    game.command("painter", "view hud 0 0\nview hold 1 80");
    assert_eq!(logged("painter"), ["hud 0 0: ok", "hold 1 80: ok"]);
    for line in ["view hud 0 1", "view hold 1 90"] {
        game.command("rival", line);
        let answer = logged("rival").pop().unwrap();
        assert!(answer.contains("painter"), "{answer}");
    }
    game.command("painter", "panic");
    game.command("rival", "view hud 0 1\nview hold 1 90");
    let lines = logged("rival");
    assert_eq!(lines[2..], ["hud 0 1: ok", "hold 1 90: ok"]);
}

#[test]
fn without_the_game_nothing_can_be_hidden_watched_or_photographed() {
    let game = Game::new("no-view");
    game.install("blind", &built("test_script"));
    host::start_all();
    for line in ["view hide 2 0", "view watch 0 0 0", "view shot pictures"] {
        game.command("blind", line);
        let answer = logged("blind").pop().unwrap();
        assert!(answer.contains("ERROR"), "{answer}");
    }
    assert!(!game.scripts.join("blind/pictures").exists());
}

#[test]
fn without_the_game_a_dashboard_is_empty() {
    let game = Game::new("no-dash");
    game.install("dash", &built("test_script"));
    host::start_all();
    for (line, expected) in [
        ("dash rules", "rules: None"),
        ("dash karts", "karts: 0"),
        ("dash line", "line: 0"),
        ("dash checkpoints", "checkpoints: 0"),
    ] {
        game.command("dash", line);
        assert_eq!(logged("dash").last().unwrap(), expected);
    }
    game.command("dash", "dash settings");
    assert!(logged("dash").pop().unwrap().contains("METRIC"));
    for line in ["dash out", "dash back"] {
        game.command("dash", line);
        let answer = logged("dash").pop().unwrap();
        assert!(answer.contains("works only in a test session"), "{answer}");
    }
}

#[test]
fn without_the_game_the_garage_is_empty() {
    let game = Game::new("no-garage");
    game.install("mechanic", &built("test_script"));
    host::start_all();
    for (line, answer) in [
        ("garage setups", "setups: "),
        ("garage tyres", "tyre sets: 0"),
    ] {
        game.command("mechanic", line);
        assert!(logged("mechanic").last().unwrap().ends_with(answer));
    }
    for line in [
        "garage load x",
        "garage default",
        "garage save x",
        "garage overwrite ../x",
        "garage fit 0",
        "garage renew 0",
    ] {
        game.command("mechanic", line);
        let answer = logged("mechanic").pop().unwrap();
        assert!(answer.contains("ERROR"), "{answer}");
    }
}

#[test]
fn without_the_game_there_is_no_world_to_show_or_change() {
    let game = Game::new("no-world");
    game.install("viewer", &built("test_script"));
    host::start_all();
    for (line, expected) in [
        ("look add 0 0 400 300 1 back 7", "outside an event"),
        ("look add 0 0 0 300 1 back 7", "ERROR"),
        ("look hold behind 7", "outside an event"),
        ("look at cockpit 7", "None"),
        ("look objects", "0 objects"),
        ("look move 0 1 2 3 90", "no object 0"),
        ("look hide 0", "no object 0"),
    ] {
        game.command("viewer", line);
        let answer = logged("viewer").pop().unwrap();
        assert!(answer.contains(expected), "{line}: {answer}");
    }
    game.command("viewer", "look clear\nlook free\nlook restore 0");
    assert!(logged("viewer").pop().unwrap().ends_with("ok"));
}
