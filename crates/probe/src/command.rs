//! The commands the probe takes, one per line.

/// The controls the probe can override: engine calls 494–498 in their order, then 508.
pub const CONTROLS: [&str; 6] = [
    "steer",
    "throttle",
    "brake",
    "front-brake",
    "clutch",
    "tuck",
];
pub const TUCK: usize = 5;

#[derive(Debug, PartialEq)]
pub enum Command {
    /// Drive out of the pit.
    Start,
    /// Back to the pit.
    ToPit,
    /// Leave the session from the pit, which closes the game.
    Leave,
    /// Close the game from anywhere.
    Quit,
    /// Save a screenshot into a folder.
    Shot(String),
    /// Log the state once.
    State,
    /// Log the state every so many milliseconds; `0` stops.
    Watch(u64),
    /// Override a control (index into [`CONTROLS`]), or hand it back with `None`.
    Control(usize, Option<f64>),
}

impl Command {
    pub fn parse(line: &str) -> Option<Self> {
        let (name, arg) = match line.trim().split_once(' ') {
            Some((name, arg)) => (name, arg.trim()),
            None => (line.trim(), ""),
        };
        if let Some(index) = CONTROLS.iter().position(|control| *control == name) {
            return match arg {
                "off" => Some(Self::Control(index, None)),
                value => {
                    let value: f64 = value.parse().ok()?;
                    value
                        .is_finite()
                        .then_some(Self::Control(index, Some(value)))
                }
            };
        }
        match (name, arg) {
            ("start", "") => Some(Self::Start),
            ("to-pit", "") => Some(Self::ToPit),
            ("leave", "") => Some(Self::Leave),
            ("quit", "") => Some(Self::Quit),
            ("state", "") => Some(Self::State),
            ("shot", folder) if !folder.is_empty() => Some(Self::Shot(folder.to_owned())),
            ("watch", ms) => ms.parse().ok().map(Self::Watch),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_are_set_and_handed_back() {
        assert_eq!(
            Command::parse("throttle 1.0"),
            Some(Command::Control(1, Some(1.0)))
        );
        assert_eq!(
            Command::parse("steer -0.5"),
            Some(Command::Control(0, Some(-0.5)))
        );
        assert_eq!(Command::parse("steer off"), Some(Command::Control(0, None)));
    }

    #[test]
    fn folders_may_hold_spaces() {
        assert_eq!(
            Command::parse(r"shot C:\a folder\shots"),
            Some(Command::Shot(r"C:\a folder\shots".to_owned()))
        );
    }

    #[test]
    fn malformed_commands_are_refused() {
        for line in [
            "",
            "fly",
            "throttle",
            "throttle full",
            "steer NaN",
            "shot",
            "watch",
            "start now",
        ] {
            assert_eq!(Command::parse(line), None, "{line:?}");
        }
    }
}
