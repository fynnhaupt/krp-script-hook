//! Runs real server scripts outside the server.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use krp_script_hook_host::log;
use krp_server_hook::host;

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
