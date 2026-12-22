//! Replays at the press of a key, and another look:
//!
//! - F6 saves the last 30 seconds as a replay file, which the game's menu then lists.
//! - F7 shows the last 10 seconds in slow motion, on the track and in the pit.
//! - `helmet sk6_s yellow` puts on another helmet with a paint; `helmet` alone takes it off.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example highlights`, and copy
//! `target\release\examples\highlights.dll` to `scripts\highlights\highlights.dll` in the game's
//! folder.

use std::time::{SystemTime, UNIX_EPOCH};

use krp_script_hook_sdk::{Context, Error, Hotkey, Key, Result, Script, TimeSpan, script};

struct Highlights {
    /// A replay was opened, but may not be there yet
    is_opening: bool,
}

impl Highlights {
    fn save(context: &mut Context) -> Result<()> {
        let recorded = context
            .recording()
            .ok_or_else(|| Error::new("nothing is recorded"))?;
        let part = TimeSpan {
            start: recorded.end - 30.0,
            ..recorded
        };
        let track = context.track().map(|track| track.name.to_string());
        // An existing file would be replaced, so each needs a name of its own
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let name = format!(
            "highlight-{}-{}.rpy",
            track.unwrap_or_default(),
            now.as_secs()
        );
        context.save_replay(&name, Some(part))?;
        context.log().info(format!("saved {name}"));
        Ok(())
    }

    fn helmet(context: &mut Context, arguments: &[String]) -> Result<()> {
        let kart = context
            .player_kart()
            .ok_or_else(|| Error::new("there is no kart"))?
            .number;
        let Some(helmet) = arguments.first() else {
            context.release_look(kart);
            return Ok(());
        };
        let mut look = context.kart_look(kart).unwrap_or_default();
        look.helmet = helmet.as_str().into();
        look.helmet_paint = arguments.get(1).map_or("", String::as_str).into();
        context.hold_look(kart, &look)
    }
}

impl Script for Highlights {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F6)?;
        context.register_hotkey(Key::F7)?;
        context.register_command("helmet", "<helmet> [paint]: puts on another helmet")?;
        Ok(Self { is_opening: false })
    }

    fn hotkey(&mut self, context: &mut Context, hotkey: Hotkey) {
        let result = if hotkey.key == Key::F6 {
            Self::save(context)
        } else if context.replay().is_some() {
            context.close_replay()
        } else {
            context.open_replay().map(|()| self.is_opening = true)
        };
        if let Err(error) = result {
            context.log().error(error.to_string());
        }
    }

    fn command(&mut self, context: &mut Context, _name: &str, arguments: &[String]) {
        if let Err(error) = Self::helmet(context, arguments) {
            context.log().error(error.to_string());
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if self.is_opening && context.replay().is_some() {
            self.is_opening = false;
            if let Err(error) = context.set_replay_speed(0.5) {
                context.log().error(error.to_string());
            }
        }
    }
}

script!(Highlights);
