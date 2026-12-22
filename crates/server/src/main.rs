//! The launcher: starts the game's own dedicated server with the server hook inside, and waits
//! until the server ends.

mod arguments;
mod inject;
mod job;
mod port;
mod quit;

use std::ffi::OsString;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};

use krp_script_hook_host::ansi;
use krp_server_hook::start::{self, Report};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::CREATE_SUSPENDED;
use windows_sys::w;

use arguments::Arguments;

const HOOK: &str = "krp_server_hook.dll";
/// Lets the game start without a detour through Steam, which would lose the hook
const STEAM_APP: (&str, &str) = ("SteamAppId", "415600");
/// The game copies the path of the settings without looking at its length
const LONGEST_PATH: usize = 99;
/// Windows ends a program with such a code after a crash
const FIRST_CRASH_CODE: u32 = 0xC000_0000;

fn main() -> ExitCode {
    let arguments = match arguments::parse(std::env::args_os().skip(1)) {
        Ok(arguments) => arguments,
        Err(error) => {
            eprintln!("{error}\n\n{}", arguments::USAGE);
            return ExitCode::FAILURE;
        }
    };
    let result = match arguments {
        Some(arguments) => run(&arguments),
        None => {
            println!("{}", arguments::USAGE);
            Ok(())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Everything that is checked before the start, as the game says nothing about most of it.
struct Plan {
    game: PathBuf,
    folder: PathBuf,
    /// As the game can read it
    settings: String,
    hook: PathBuf,
}

impl Plan {
    fn new(arguments: &Arguments) -> Result<Self, String> {
        let absolute = |path: &Path| std::path::absolute(path).map_err(|error| error.to_string());
        let folder = absolute(&arguments.folder)?;
        let settings = settings(&folder)?;

        let game = match &arguments.game {
            Some(game) => absolute(game)?,
            None => installed_game().ok_or(
                "Kart Racing Pro is not installed through Steam: give its folder with --game.",
            )?,
        };
        if !game.join("kart.exe").is_file() {
            return Err(format!("There is no kart.exe in {}.", game.display()));
        }

        let launcher = std::env::current_exe().map_err(|error| error.to_string())?;
        let hook = launcher.with_file_name(HOOK);
        if !hook.is_file() {
            return Err(format!("{} is missing.", hook.display()));
        }

        let port = arguments.port;
        port::check(port).map_err(|error| format!("The UDP port {port} is not free: {error}"))?;
        Ok(Self {
            game,
            folder,
            settings,
            hook,
        })
    }
}

/// Without a file that it can read, the server would be a public one without a password. The game
/// doesn't read one whose path has a letter outside ASCII, even if its code page has it; the short
/// name that Windows may know for such a path works.
fn settings(folder: &Path) -> Result<String, String> {
    let file = folder.join("server.ini");
    if !file.is_file() {
        return Err(format!("There is no server.ini in {}.", folder.display()));
    }
    ansi::plain_path(&file)
        .filter(|path| path.len() <= LONGEST_PATH)
        .ok_or_else(|| {
            format!(
                "The game can't read {}: the path may have at most {LONGEST_PATH} characters, and \
                 only plain ones, such as no umlauts. Use another folder.",
                file.display()
            )
        })
}

/// Where Steam says that the game is.
fn installed_game() -> Option<PathBuf> {
    let mut text = vec![0_u16; 1024];
    let mut size = (text.len() * size_of::<u16>()) as u32;
    // SAFETY: the buffer has the size given, and the names end with a zero.
    let error = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Steam App 415600"),
            w!("InstallLocation"),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let end = text.iter().position(|unit| *unit == 0)?;
    (error == 0 && end > 0).then(|| String::from_utf16_lossy(&text[..end]).into())
}

fn run(arguments: &Arguments) -> Result<(), String> {
    let plan = Plan::new(arguments)?;
    quit::watch_console();
    let mut server = start(&plan, arguments)?;

    let report = read_report(&mut server);
    match &report {
        Some(Report::Runs(scripts)) => {
            let scripts = match scripts.as_slice() {
                [] => "without scripts".to_owned(),
                scripts => format!("with the scripts {}", scripts.join(", ")),
            };
            println!("The server runs on port {}, {scripts}.", arguments.port);
            println!("Log: {}", plan.folder.join(start::LOG_FILE).display());
        }
        Some(Report::WithoutScripts(reason)) => println!("WARNING: {reason}"),
        Some(Report::Failed(_)) | None => {}
    }
    let status = server.wait().map_err(|error| error.to_string())?;
    let code = status.code().unwrap_or_default() as u32;
    outcome(report, code, quit::is_asked())?;
    println!("The server has ended.");
    Ok(())
}

/// Whether the server has ended as it should: from its report, its exit code, and whether the
/// launcher was asked to end it.
fn outcome(report: Option<Report>, code: u32, is_asked: bool) -> Result<(), String> {
    match (report, code) {
        (Some(Report::Failed(reason)), _) => Err(reason),
        (_, quit::FORCED) => Err("The server was stopped by force.".to_owned()),
        (_, FIRST_CRASH_CODE..) => Err(format!("The server crashed ({code:#x}).")),
        (None, _) if !is_asked => Err(
            "The server ended before it was ready. Steam must run, and its account must own the \
             game. A track may also have a key that doesn't fit the server."
                .to_owned(),
        ),
        // Its other codes say nothing: they aren't 0 after a normal end either
        _ => Ok(()),
    }
}

/// Starts the server with the hook inside.
fn start(plan: &Plan, arguments: &Arguments) -> Result<Child, String> {
    let mut command = Command::new(plan.game.join("kart.exe"));
    command
        .args(["-dedicated", &arguments.port.to_string()])
        .args(["-set", "params", &plan.settings])
        .current_dir(&plan.game)
        .env(STEAM_APP.0, STEAM_APP.1)
        .env(start::FOLDER, &plan.folder)
        .env(start::VERSION, env!("CARGO_PKG_VERSION"))
        .env_remove(start::PRIVATE)
        .env_remove(start::NO_PLAYER_SCRIPTS)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_SUSPENDED);
    if arguments.is_private {
        command.env(start::PRIVATE, OsString::from("1"));
    }
    if !arguments.allows_player_scripts {
        command.env(start::NO_PLAYER_SCRIPTS, OsString::from("1"));
    }
    // Until the server runs or is gone
    let _tied = job::Tied::new();
    let mut server = command
        .spawn()
        .map_err(|error| format!("The server can't be started: {error}"))?;
    quit::set_server(&server);
    let result = inject::load(&server, &plan.hook).and_then(|answer| {
        if answer != start::GO {
            return Err("it refused".to_owned());
        }
        inject::resume(&server)
    });
    if let Err(error) = result {
        // It has not run a single instruction of the game
        let _ = server.kill();
        let _ = server.wait();
        return Err(match read_report(&mut server) {
            Some(Report::Failed(reason)) => reason,
            _ => format!("The server hook can't be loaded into the server: {error}."),
        });
    }
    Ok(server)
}

/// Waits for what the hook has to say, or until the server has ended without it.
fn read_report(server: &mut Child) -> Option<Report> {
    let mut text = Vec::new();
    server.stdout.take()?.read_to_end(&mut text).ok()?;
    Report::from_text(&String::from_utf8_lossy(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_was_not_ready_is_an_error_unless_it_was_asked_to_end() {
        assert!(outcome(None, 1, false).unwrap_err().contains("Steam"));
        assert_eq!(outcome(None, 1, true), Ok(()));
        assert!(outcome(None, 0xC000_0005, true).is_err());
    }

    #[test]
    fn only_a_forced_end_or_a_crash_is_an_error_later() {
        let runs = || Some(Report::Runs(vec![]));
        assert_eq!(outcome(runs(), 1, false), Ok(()));
        assert!(outcome(runs(), quit::FORCED, true).is_err());
        assert!(outcome(runs(), 0xC000_0005, false).is_err());
    }
}
