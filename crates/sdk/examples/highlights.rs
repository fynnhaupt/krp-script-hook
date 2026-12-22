//! Replays at the press of a key, and another look:
//!
//! - Ctrl+F7 saves the last 30 seconds as a replay file, which the game's menu then lists.
//! - F7 shows the last 10 seconds in slow motion, on the track and in the pit.
//! - Ctrl+F3 puts on a yellow helmet and takes it off again.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example highlights`, and copy
//! `target\release\examples\highlights.dll` to `scripts\highlights\highlights.dll` in the game's
//! folder.

use std::time::{SystemTime, UNIX_EPOCH};

use krp_script_hook_sdk::{Context, Error, Event, Hotkey, Key, Result, Script, TimeSpan, script};

/// The name of its folder in the game's `driver\helmets`
const HELMET: &str = "sk6_s";
/// One of the files in its `paints` folder
const HELMET_PAINT: &str = "yellow";

struct Highlights {
    has_helmet: bool,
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

    fn change_helmet(&mut self, context: &mut Context) -> Result<()> {
        let kart = context
            .player_kart()
            .ok_or_else(|| Error::new("there is no kart"))?
            .number;
        if self.has_helmet {
            context.release_look(kart);
        } else {
            let mut look = context.kart_look(kart).unwrap_or_default();
            look.helmet = HELMET.into();
            look.helmet_paint = HELMET_PAINT.into();
            context.hold_look(kart, &look)?;
        }
        self.has_helmet = !self.has_helmet;
        Ok(())
    }
}

impl Script for Highlights {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F7)?;
        context.register_hotkey(Hotkey {
            ctrl: true,
            ..Hotkey::new(Key::F7)
        })?;
        context.register_hotkey(Hotkey {
            ctrl: true,
            ..Hotkey::new(Key::F3)
        })?;
        Ok(Self {
            has_helmet: false,
            is_opening: false,
        })
    }

    fn hotkey(&mut self, context: &mut Context, hotkey: Hotkey) {
        let result = if hotkey.key == Key::F3 {
            self.change_helmet(context)
        } else if hotkey.ctrl {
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

    fn event(&mut self, _context: &mut Context, event: &Event) {
        // Looks go with the event
        if matches!(event, Event::Closed) {
            self.has_helmet = false;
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
