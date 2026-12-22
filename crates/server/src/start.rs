//! What the launcher and the server hook tell each other while a server starts.

use std::ffi::CStr;

/// The function of the hook that the launcher calls before the server has run.
pub const INIT: &CStr = c"krp_server_init";
/// What [`INIT`] returns if the server may run. A number that nothing else returns by chance, such
/// as a thread that has crashed.
pub const GO: u32 = 0x4B52_5053;

/// Environment variables for the hook: the server's folder.
pub const FOLDER: &str = "KRP_SERVER_FOLDER";
/// Set if the server stays out of the public list.
pub const PRIVATE: &str = "KRP_SERVER_PRIVATE";
/// Set if players may not run scripts on this server.
pub const NO_PLAYER_SCRIPTS: &str = "KRP_SERVER_NO_PLAYER_SCRIPTS";
/// The launcher's version, which must be that of the hook.
pub const VERSION: &str = "KRP_SERVER_VERSION";

/// The log of the hook and the scripts, in the server's folder. Not `log.txt`, which is a likely
/// name for the log of the server itself.
pub const LOG_FILE: &str = "krp-server.log";

/// What the hook says once, through the server's standard output, which nothing else uses. If it
/// ends without one, the server has ended before it was ready.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    /// The server is ready, with these scripts.
    Runs(Vec<String>),
    /// The server goes on without scripts, for this reason.
    WithoutScripts(String),
    /// The server doesn't run, for this reason.
    Failed(String),
}

impl Report {
    pub fn to_text(&self) -> String {
        match self {
            Self::Runs(scripts) => format!("runs\n{}", scripts.join("\n")),
            Self::WithoutScripts(reason) => format!("without scripts\n{reason}"),
            Self::Failed(reason) => format!("failed\n{reason}"),
        }
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let (kind, rest) = text.split_once('\n')?;
        Some(match kind {
            "runs" => Self::Runs(rest.lines().map(str::to_owned).collect()),
            "without scripts" => Self::WithoutScripts(rest.to_owned()),
            "failed" => Self::Failed(rest.to_owned()),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_arrives_as_it_was() {
        for report in [
            Report::Runs(vec![]),
            Report::Runs(vec!["greeter".into(), "two words".into()]),
            Report::WithoutScripts("an unknown version".into()),
            Report::Failed("two\nlines".into()),
        ] {
            assert_eq!(Report::from_text(&report.to_text()), Some(report));
        }
        assert_eq!(Report::from_text(""), None);
    }
}
