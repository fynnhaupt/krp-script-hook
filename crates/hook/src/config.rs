//! The hook's settings: `config.toml` in its folder.

use std::fs;
use std::path::Path;

use serde::Deserialize;

const DEFAULT: &str = "\
# Settings of krp-script-hook, read when the game starts.

# The key that opens the console: F1 to F24, Insert, Pause or ScrollLock.
console_key = \"F8\"
";

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub console_key: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            console_key: "F8".to_owned(),
        }
    }
}

impl Config {
    /// Reads the settings, and writes a file with the defaults if there is none.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::write(path, DEFAULT).map_err(|error| error.to_string())?;
                return Ok(Self::default());
            }
            Err(error) => return Err(error.to_string()),
        };
        let config: Self = toml::from_str(&text).map_err(|error| error.to_string())?;
        config.console_key()?;
        Ok(config)
    }

    /// The console's key as a virtual-key code of Windows.
    pub fn console_key(&self) -> Result<u16, String> {
        const F1: u16 = 0x70;
        let name = self.console_key.to_ascii_lowercase();
        let number = name
            .strip_prefix('f')
            .and_then(|number| number.parse().ok());
        match (name.as_str(), number) {
            (_, Some(number @ 1..=24)) => Ok(F1 + number - 1),
            ("insert", _) => Ok(0x2D),
            ("pause", _) => Ok(0x13),
            ("scrolllock", _) => Ok(0x91),
            _ => Err(format!("console_key: unknown key {:?}", self.console_key)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Config, DEFAULT};

    fn key(name: &str) -> Option<u16> {
        let console_key = name.to_owned();
        Config { console_key }.console_key().ok()
    }

    #[test]
    fn the_file_it_writes_has_the_defaults() {
        assert_eq!(toml::from_str(DEFAULT), Ok(Config::default()));
    }

    #[test]
    fn knows_the_keys() {
        assert_eq!(key("F8"), Some(0x77));
        assert_eq!(key("f24"), Some(0x87));
        assert_eq!(key("Pause"), Some(0x13));
        assert_eq!(key("F25"), None);
        assert_eq!(key("Esc"), None);
    }
}
