use super::Player;
use super::abi::ArgumentKind;
use crate::{Error, Result};

/// One of the things that a player writes behind the name of a [`Command`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Argument {
    pub(super) name: String,
    pub(super) kind: ArgumentKind,
    pub(super) is_optional: bool,
}

impl Argument {
    fn new(name: &str, kind: ArgumentKind) -> Self {
        Self {
            name: name.to_owned(),
            kind,
            is_optional: false,
        }
    }

    /// One word. The name says what it is, and players read it in the help.
    pub fn word(name: &str) -> Self {
        Self::new(name, ArgumentKind::WORD)
    }

    /// A whole number, such as a race number.
    pub fn number(name: &str) -> Self {
        Self::new(name, ArgumentKind::NUMBER)
    }

    /// Everything up to the end of the line. Only the last argument can be one.
    pub fn text(name: &str) -> Self {
        Self::new(name, ArgumentKind::TEXT)
    }

    /// The same, but it can be left out. All arguments behind it have to be optional too.
    pub fn optional(self) -> Self {
        Self {
            is_optional: true,
            ..self
        }
    }
}

/// A command that players write into the chat, for
/// [`Context::register_command`](super::Context::register_command).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub(super) name: String,
    pub(super) help: String,
    pub(super) arguments: Vec<Argument>,
}

impl Command {
    /// A command without arguments. The name comes without the `/`, and the help says what the command
    /// does.
    pub fn new(name: &str, help: &str) -> Self {
        Self {
            name: name.to_owned(),
            help: help.to_owned(),
            arguments: vec![],
        }
    }

    /// The same with one more argument.
    pub fn with(mut self, argument: Argument) -> Self {
        self.arguments.push(argument);
        self
    }
}

/// A command as a player has written it; see [`Script::command`](super::Script::command).
#[derive(Clone, Debug, PartialEq)]
pub struct CommandCall {
    /// Who has written it.
    pub player: Player,
    /// The name of the command, in lower case and without the `/`.
    pub name: String,
    /// The names of the arguments that were given, and what was written for them
    pub(super) values: Vec<(String, String)>,
}

impl CommandCall {
    /// What was written for the argument with this name.
    ///
    /// # Errors
    ///
    /// If it is an [optional](Argument::optional) one that was left out, or the command has none of
    /// this name.
    pub fn text(&self, argument: &str) -> Result<&str> {
        let mut values = self.values.iter();
        values
            .find(|(name, _)| name == argument)
            .map(|(_, value)| value.as_str())
            .ok_or_else(|| Error::new(format!("{argument} is missing")))
    }

    /// The number that was written for the argument with this name.
    ///
    /// # Errors
    ///
    /// As for [`text`](Self::text), and if the argument isn't a [number](Argument::number).
    pub fn number(&self, argument: &str) -> Result<i32> {
        self.text(argument)?
            .parse()
            .map_err(|_| Error::new(format!("{argument} is not a whole number")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_argument_is_found_by_its_name() {
        let call = CommandCall {
            player: Player::default(),
            name: "penalty".into(),
            values: vec![
                ("driver".into(), "7".into()),
                ("why".into(), "too fast".into()),
            ],
        };
        assert_eq!(call.number("driver"), Ok(7));
        assert_eq!(call.text("why"), Ok("too fast"));
        assert_eq!(
            call.text("seconds").unwrap_err().to_string(),
            "seconds is missing"
        );
        assert_eq!(
            call.number("why").unwrap_err().to_string(),
            "why is not a whole number"
        );
    }
}
