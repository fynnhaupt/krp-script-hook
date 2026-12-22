//! Runs the launcher with a stand-in for the game, which the hook takes for an unknown version.

use std::fs;
use std::net::UdpSocket;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, PostMessageW, WM_COMMAND,
};
use windows_sys::w;

/// A launcher, a game and a server's folder for each test.
struct Setup {
    root: PathBuf,
    folder: PathBuf,
    port: u16,
}

impl Setup {
    fn new(test: &str) -> Self {
        let root = std::env::temp_dir()
            .join("krp-launcher-tests")
            .join(std::process::id().to_string())
            .join(test);
        for folder in ["bin", "game", "my server"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let launcher = Path::new(env!("CARGO_BIN_EXE_krp-server"));
        // Cargo puts them next to each other
        let examples = launcher.with_file_name("examples");
        fs::copy(launcher, root.join("bin/krp-server.exe")).unwrap();
        fs::copy(
            examples.join("hook_for_tests.dll"),
            root.join("bin/krp_server_hook.dll"),
        )
        .unwrap();
        fs::copy(examples.join("fake_kart.exe"), root.join("game/kart.exe")).unwrap();
        fs::write(root.join("my server/server.ini"), "[connection]\n").unwrap();
        let port = free_port();
        let folder = root.join("my server");
        Self { root, folder, port }
    }

    fn command(&self, options: &[&str]) -> Command {
        let mut command = Command::new(self.root.join("bin/krp-server.exe"));
        command
            .arg(&self.folder)
            .args(["--port", &self.port.to_string()])
            .arg("--game")
            .arg(self.root.join("game"))
            .args(options)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn spawn(&self) -> Child {
        self.command(&[])
            .creation_flags(CREATE_NEW_PROCESS_GROUP)
            .spawn()
            .unwrap()
    }

    /// Starts a server and waits until it runs.
    fn start(&self) -> Child {
        let launcher = self.spawn();
        wait_for(|| self.root.join("game/started.txt").exists().then_some(()));
        launcher
    }

    /// For what ends by itself.
    fn run(&self, options: &[&str]) -> Output {
        self.command(options).output().unwrap()
    }

    fn started(&self) -> Option<String> {
        fs::read_to_string(self.root.join("game/started.txt")).ok()
    }

    fn log(&self) -> String {
        fs::read_to_string(self.folder.join("krp-server.log")).unwrap_or_default()
    }
}

/// Nothing holds it after this. At the address of the own PC, or the firewall asks about each new
/// build of the tests.
fn free_port() -> u16 {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.local_addr().unwrap().port()
}

/// Waits until nothing runs from this file: Windows lets nobody write to it before.
fn wait_for_end(program: &Path) {
    wait_for(|| fs::OpenOptions::new().write(true).open(program).ok());
}

fn wait_for<T>(mut found: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = found() {
            return found;
        }
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "it takes too long"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Presses the button `Quit` of the server that this launcher started: the one with this port.
fn press_quit(setup: &Setup) {
    // The stand-in's window has its port in the title
    let title: Vec<u16> = format!("fake kart {}", setup.port)
        .encode_utf16()
        .chain([0])
        .collect();
    wait_for(|| {
        // SAFETY: the names end with a zero.
        unsafe {
            let window = FindWindowExW(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                w!("STATIC"),
                title.as_ptr(),
            );
            let mut process = 0;
            GetWindowThreadProcessId(window, &mut process);
            (process != 0 && PostMessageW(window, WM_COMMAND, 1, 0) != 0).then_some(())
        }
    });
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn an_unknown_version_runs_without_scripts_and_says_so() {
    let setup = Setup::new("unknown");
    let launcher = setup.start();
    press_quit(&setup);
    let output = launcher.wait_with_output().unwrap();

    let started = setup.started().unwrap();
    let ini = setup.root.join("my server").join("server.ini");
    let expected = format!(
        "-dedicated\n{}\n-set\nparams\n{}\n415600",
        setup.port,
        ini.display()
    );
    assert_eq!(started, expected);

    let said = text(&output.stdout);
    for text in [&said, &setup.log()] {
        assert!(text.contains("works only with release14"), "{text}");
        assert!(text.contains("runs without scripts"), "{text}");
    }
    // Whatever the server itself returns
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn an_unknown_version_does_not_run_as_a_private_server() {
    let setup = Setup::new("private");
    let output = setup.run(&["--private"]);
    let said = text(&output.stderr);
    assert!(
        said.contains("can't be kept out of the public list"),
        "{said}"
    );
    assert!(!output.status.success());
    assert_eq!(setup.started(), None);
}

#[test]
fn the_server_hears_whether_players_may_run_scripts() {
    for (test, options, is_forbidden) in [
        ("allows", &[][..], false),
        ("forbids", &["--no-player-scripts"][..], true),
    ] {
        let setup = Setup::new(test);
        fs::write(setup.root.join("game/crash.txt"), "").unwrap();
        setup.run(options);
        let log = setup.log();
        assert!(log.contains("krp-server"), "{log}");
        assert_eq!(
            log.contains("players can't run scripts"),
            is_forbidden,
            "{log}"
        );
    }
}

#[test]
fn a_folder_has_one_server_at_a_time() {
    let mut setup = Setup::new("twice");
    let first = setup.start();
    fs::remove_file(setup.root.join("game/started.txt")).unwrap();
    let port = setup.port;
    setup.port = free_port();
    let output = setup.run(&[]);
    let said = text(&output.stderr);
    assert!(said.contains("Another server runs from"), "{said}");
    assert_eq!(setup.started(), None);
    assert!(setup.log().contains("works only with"));
    setup.port = port;
    press_quit(&setup);
    assert!(first.wait_with_output().unwrap().status.success());
}

#[test]
fn a_crash_of_the_server_is_an_error() {
    let setup = Setup::new("crash");
    fs::write(setup.root.join("game/crash.txt"), "").unwrap();
    let output = setup.run(&[]);
    assert!(!output.status.success());
    let said = text(&output.stderr);
    assert!(said.contains("crashed (0xc0000005)"), "{said}");
}

#[test]
fn an_interrupted_launcher_ends_the_server() {
    let setup = Setup::new("interrupted");
    let launcher = setup.start();
    // SAFETY: the launcher is a process group of its own.
    let is_sent = unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, launcher.id()) } != 0;
    assert!(is_sent);
    let output = launcher.wait_with_output().unwrap();
    assert!(
        text(&output.stdout).contains("The server has ended"),
        "{output:?}"
    );
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn a_server_that_hangs_is_stopped_by_force() {
    let setup = Setup::new("hangs");
    fs::write(setup.root.join("game/hang.txt"), "").unwrap();
    let launcher = setup.start();
    // SAFETY: the launcher is a process group of its own.
    unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, launcher.id()) };
    let output = launcher.wait_with_output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    let said = text(&output.stderr);
    assert!(said.contains("was stopped by force"), "{said}");
}

#[test]
fn a_server_that_does_not_run_yet_ends_with_the_launcher() {
    let setup = Setup::new("killed early");
    let folder = setup.root.join("my server");
    fs::write(folder.join("slow.txt"), "").unwrap();
    let mut launcher = setup.command(&[]).spawn().unwrap();
    wait_for(|| folder.join("loading.txt").exists().then_some(()));
    let killed = Instant::now();
    launcher.kill().unwrap();
    launcher.wait().unwrap();
    wait_for_end(&setup.root.join("game/kart.exe"));
    // Not only because the slow loading is over
    assert!(killed.elapsed() < Duration::from_secs(5));
    assert_eq!(setup.started(), None);
}

#[test]
fn a_running_server_goes_on_without_the_launcher() {
    let setup = Setup::new("killed late");
    let mut launcher = setup.start();
    // The launcher may still be busy with the start
    std::thread::sleep(Duration::from_millis(500));
    launcher.kill().unwrap();
    launcher.wait().unwrap();
    // Finds its window, so it runs
    press_quit(&setup);
    wait_for_end(&setup.root.join("game/kart.exe"));
}

#[test]
fn a_folder_with_an_umlaut_goes_by_a_plain_name() {
    let mut setup = Setup::new("umlaut");
    let folder = setup.root.join("sch\u{f6}ner Server");
    fs::rename(setup.root.join("my server"), &folder).unwrap();
    setup.folder = folder.clone();
    let mut launcher = setup.spawn();
    let is_running = wait_for(|| match setup.started() {
        Some(_) => Some(true),
        None => launcher.try_wait().unwrap().map(|_| false),
    });
    if !is_running {
        // The drive has no short names
        let said = text(&launcher.wait_with_output().unwrap().stderr);
        assert!(said.contains("only plain ones"), "{said}");
        return;
    }
    press_quit(&setup);
    assert!(launcher.wait_with_output().unwrap().status.success());
    let started = setup.started().unwrap();
    let ini = started.lines().nth(4).unwrap();
    assert!(ini.is_ascii(), "{ini}");
    assert_eq!(
        fs::canonicalize(ini).unwrap(),
        fs::canonicalize(folder.join("server.ini")).unwrap()
    );
}

#[test]
fn nothing_starts_if_something_is_missing() {
    let says = |setup: &Setup, reason: &str| {
        let output = setup.run(&[]);
        let said = text(&output.stderr);
        assert!(said.contains(reason), "{said}");
        assert!(!output.status.success());
        assert_eq!(setup.started(), None);
    };
    let setup = Setup::new("missing");
    let socket = UdpSocket::bind(("127.0.0.1", setup.port)).unwrap();
    says(&setup, "is not free");
    drop(socket);
    fs::write(setup.root.join("bin/krp_server_hook.dll"), "no DLL").unwrap();
    says(&setup, "can't be loaded into the server");
    fs::remove_file(setup.root.join("bin/krp_server_hook.dll")).unwrap();
    says(&setup, "krp_server_hook.dll is missing");
    fs::remove_file(setup.root.join("game/kart.exe")).unwrap();
    says(&setup, "no kart.exe");
    fs::remove_file(setup.root.join("my server/server.ini")).unwrap();
    says(&setup, "no server.ini");
}

#[test]
fn a_path_that_the_game_cannot_read_is_refused() {
    let setup = Setup::new("long");
    let folder = setup.root.join("a".repeat(100));
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("server.ini"), "").unwrap();
    let output = Command::new(setup.root.join("bin/krp-server.exe"))
        .arg(folder)
        .output()
        .unwrap();
    let said = text(&output.stderr);
    assert!(said.contains("at most 99 characters"), "{said}");
}
