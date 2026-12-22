//! The launcher's command line.

use std::ffi::OsString;
use std::path::PathBuf;

/// The port that the game takes by default.
const DEFAULT_PORT: u16 = 54410;

pub const USAGE: &str = "\
Runs a dedicated server of Kart Racing Pro with scripts, and waits until it ends.

krp-server <server folder> [--port <port>] [--private] [--no-player-scripts] [--game <folder>]

<server folder>      holds the server.ini, the scripts as scripts\\<name>\\<name>.dll, and the log
--port <port>        the UDP port, 54410 by default; each server on a PC needs its own
--private            keeps the server out of the public list; players join by its address
--no-player-scripts  forbids the scripts that players run in their own game
--game <folder>      the folder of kart.exe, if it is not the one that Steam knows";

#[derive(Debug, PartialEq, Eq)]
pub struct Arguments {
    pub folder: PathBuf,
    pub port: u16,
    pub is_private: bool,
    pub allows_player_scripts: bool,
    pub game: Option<PathBuf>,
}

/// `None` if only the usage is wanted.
pub fn parse(words: impl IntoIterator<Item = OsString>) -> Result<Option<Arguments>, String> {
    let mut words = words.into_iter();
    let mut folder = None;
    let mut port = DEFAULT_PORT;
    let mut is_private = false;
    let mut allows_player_scripts = true;
    let mut game = None;
    while let Some(word) = words.next() {
        let mut value = || {
            words
                .next()
                .ok_or(format!("{} needs a value.", word.display()))
        };
        match word.to_str() {
            Some("--help" | "-h" | "/?") => return Ok(None),
            Some("--private") => is_private = true,
            Some("--no-player-scripts") => allows_player_scripts = false,
            Some("--game") => game = Some(value()?.into()),
            Some("--port") => {
                let value = value()?;
                port = value
                    .to_str()
                    .and_then(|value| value.parse().ok())
                    .filter(|port| *port != 0)
                    .ok_or(format!("{} is no port.", value.display()))?;
            }
            Some(option) if option.starts_with('-') => {
                return Err(format!("There is no option {option}."));
            }
            _ if folder.is_some() => {
                return Err(format!(
                    "{} is one folder too many. Put a path with spaces in quotes.",
                    word.display()
                ));
            }
            _ => folder = Some(PathBuf::from(word)),
        }
    }
    Ok(Some(Arguments {
        folder: folder.ok_or("The server's folder is missing.")?,
        port,
        is_private,
        allows_player_scripts,
        game,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(words: &[&str]) -> Result<Option<Arguments>, String> {
        parse(words.iter().map(OsString::from))
    }

    #[test]
    fn a_folder_is_enough() {
        let expected = Arguments {
            folder: "league".into(),
            port: 54410,
            is_private: false,
            allows_player_scripts: true,
            game: None,
        };
        assert_eq!(parsed(&["league"]), Ok(Some(expected)));
    }

    #[test]
    fn options_stand_anywhere() {
        let expected = Arguments {
            folder: r"C:\my servers\league".into(),
            port: 54500,
            is_private: true,
            allows_player_scripts: false,
            game: Some(r"D:\Kart Racing Pro".into()),
        };
        let words = [
            "--private",
            "--port",
            "54500",
            "--no-player-scripts",
            r"C:\my servers\league",
            "--game",
            r"D:\Kart Racing Pro",
        ];
        assert_eq!(parsed(&words), Ok(Some(expected)));
    }

    #[test]
    fn says_what_is_wrong() {
        for (words, reason) in [
            (&[][..], "folder is missing"),
            (&["league", "--port"], "--port needs a value"),
            (&["league", "--port", "0"], "0 is no port"),
            (&["league", "--port", "70000"], "70000 is no port"),
            (&["league", "--public"], "no option --public"),
            (&["my", "servers"], "servers is one folder too many"),
        ] {
            let error = parsed(words).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn help_needs_nothing_else() {
        assert_eq!(parsed(&["--help"]), Ok(None));
    }
}
