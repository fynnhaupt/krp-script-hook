//! Runs real script DLLs outside the game.

use std::fs;
use std::path::{Path, PathBuf};

use krp_script_hook::host::{self, Outcome};
use krp_script_hook::log;
use krp_script_hook_sdk::{Event, Telemetry};

/// A scripts folder of its own for each test. The host's state is per thread, so tests don't meet
/// there either; the log is shared, so they use their own script names.
struct Game {
    folder: PathBuf,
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

impl Game {
    fn new(test: &str) -> Self {
        let folder = std::env::temp_dir()
            .join("krp-script-hook-tests")
            .join(format!("{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        host::init(&folder.join("scripts"), &folder.join("copies"));
        Self { folder }
    }

    fn install(&self, name: &str, dll: &Path) {
        let folder = self.folder.join("scripts").join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::copy(dll, folder.join(format!("{name}.dll"))).unwrap();
    }
}

/// What a script has logged so far.
fn logged(source: &str) -> Vec<String> {
    let (lines, _) = log::since(0);
    lines
        .into_iter()
        .filter(|line| line.source == source)
        .map(|line| line.text)
        .collect()
}

fn hook_logged(text: &str) -> bool {
    logged(log::HOOK).iter().any(|line| line.contains(text))
}

#[test]
fn a_script_gets_frames_and_commands() {
    let game = Game::new("frames");
    game.install("runner", &built("test_script"));
    host::start_all();
    for _ in 0..3 {
        host::frame(0.01);
    }
    host::run("runner-frames");
    host::run("RUNNER-say \"two words\" three");
    host::stop_all();
    assert_eq!(logged("runner"), ["3 frames", "two words|three", "goodbye"]);
    assert!(host::running().is_empty());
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
    for crash in ["panic", "fault", "overflow"] {
        let name = format!("bad-{crash}");
        game.install(&name, &built("test_script"));
    }
    host::start_all();
    for (crash, reason) in [
        ("panic", "a panic"),
        ("fault", "access violation"),
        ("overflow", "stack overflow"),
    ] {
        host::run(&format!("bad-{crash}-{crash}"));
        assert!(hook_logged(&format!(
            "bad-{crash} is switched off after {reason}"
        )));
        assert!(host::completions(&format!("bad-{crash}")).is_empty());
        host::frame(0.01);
    }
    assert_eq!(host::running(), ["sturdy"]);
    host::run("sturdy-frames");
    assert_eq!(logged("sturdy").last().unwrap(), "3 frames");
    let panic = logged("bad-panic").pop().unwrap();
    assert!(
        panic.contains("on command") && panic.contains("test_script.rs"),
        "{panic}"
    );
}

#[test]
fn an_overflow_in_a_call_to_the_hook_leaves_it_usable() {
    let game = Game::new("recurse");
    game.install("deep", &built("test_script"));
    game.install("sturdy", &built("test_script"));
    host::start_all();
    host::run("deep-recurse");
    assert!(hook_logged("deep is switched off after stack overflow"));
    assert_eq!(host::running(), ["sturdy"]);
    host::run("sturdy-say on");
    assert_eq!(logged("sturdy").last().unwrap(), "on");
}

#[test]
fn a_crashed_script_can_be_started_again() {
    let game = Game::new("again");
    game.install("phoenix", &built("test_script"));
    host::start("phoenix").unwrap();
    host::run("phoenix-fault");
    assert!(host::running().is_empty());
    host::run("start phoenix");
    host::run("phoenix-say back");
    assert_eq!(logged("phoenix"), ["back"]);
}

#[test]
fn a_restart_loads_the_new_build() {
    let game = Game::new("restart");
    game.install("changing", &built("test_script"));
    host::start("changing").unwrap();
    // Works although the script runs
    game.install("changing", &built("old_script"));
    host::run("restart changing");
    assert!(host::running().is_empty());
    assert!(hook_logged("changing was built for version 0.9999"));
    game.install("changing", &built("test_script"));
    host::run("restart");
    assert_eq!(host::running(), ["changing"]);
}

#[test]
fn a_command_belongs_to_the_first_script() {
    let game = Game::new("conflict");
    game.install("early", &built("test_script"));
    game.install("late", &built("test_script"));
    host::start_all();
    assert_eq!(
        logged("late"),
        ["shared: already taken by the script early"]
    );
    host::run("shared");
    assert_eq!(logged("early"), ["shared was called"]);
    host::stop("early").unwrap();
    host::run("restart late");
    host::run("shared");
    assert_eq!(logged("late").last().unwrap(), "shared was called");
}

#[test]
fn says_what_is_wrong() {
    let game = Game::new("wrong");
    game.install("ancient", &built("old_script"));
    fs::create_dir_all(game.folder.join("scripts/empty")).unwrap();
    fs::create_dir_all(game.folder.join("scripts/broken")).unwrap();
    fs::write(game.folder.join("scripts/broken/broken.dll"), "no DLL").unwrap();
    assert!(
        host::start("ancient")
            .unwrap_err()
            .contains("update the hook")
    );
    assert!(host::start("empty").unwrap_err().contains("is missing"));
    assert!(
        host::start("broken")
            .unwrap_err()
            .contains("can't be loaded")
    );
    assert!(host::start("two words").unwrap_err().contains("one word"));
    assert!(host::stop("ancient").unwrap_err().contains("not running"));
}

#[test]
fn completes_commands_and_scripts() {
    let game = Game::new("complete");
    game.install("alpha", &built("test_script"));
    game.install("beta", &built("test_script"));
    host::start("alpha").unwrap();
    assert_eq!(host::completions("st"), ["start", "stop"]);
    assert_eq!(host::completions("start "), ["beta"]);
    assert_eq!(host::completions("stop "), ["alpha"]);
    assert_eq!(
        host::completions("alpha-f"),
        ["alpha-fault", "alpha-frames"]
    );
    assert_eq!(host::run("clear"), Outcome::Clear);
}
