use std::fmt;

/// Why the hook refused something.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// Only one script can have this at a time, and another one has it.
    Taken {
        /// The name of the script that has it.
        by: String,
    },
    /// It didn't work, for the reason given.
    Failed(String),
}

impl Error {
    /// An error with a text of your own, for example to end [`Script::load`](crate::Script::load).
    pub fn new(text: impl Into<String>) -> Self {
        Self::Failed(text.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Taken { by } => write!(f, "already taken by the script {by}"),
            Self::Failed(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

/// A result with the hook's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;
