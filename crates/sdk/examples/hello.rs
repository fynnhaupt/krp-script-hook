//! The smallest useful script: F6 greets the driver over the picture, with the frame rate.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example hello`, and copy
//! `target\release\examples\hello.dll` to `scripts\hello\hello.dll` in the game's folder.

use krp_script_hook_sdk::{Color, Context, Hotkey, Key, Result, Script, script};

struct Hello {
    is_shown: bool,
    /// Smoothed, or the number would flicker
    frame_time: f32,
}

impl Script for Hello {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F6)?;
        context.log().info("Hello from a script! Press F6");
        Ok(Self {
            is_shown: false,
            frame_time: 0.0,
        })
    }

    fn hotkey(&mut self, _context: &mut Context, _hotkey: Hotkey) {
        self.is_shown = !self.is_shown;
    }

    fn frame(&mut self, context: &mut Context) {
        self.frame_time += (context.elapsed() - self.frame_time) * 0.05;
        if self.is_shown {
            let text = format!("Hello! {:.0} frames per second", 1.0 / self.frame_time);
            context.draw().text((40.0, 40.0), 40.0, Color::WHITE, &text);
        }
    }
}

script!(Hello);
