//! Shows what the server announces and the best lap that it shares, and tells the server that the
//! player has seen the text. It is the
//! counterpart of the server script in `server_announcer.rs`.
//!
//! Build both with `cargo build --release -p krp-script-hook-sdk --example announcer --example
//! server_announcer`. Copy `target\release\examples\announcer.dll` to
//! `scripts\announcer\announcer.dll` in the game's folder, and `server_announcer.dll` to
//! `scripts\announcer\announcer.dll` in the server's folder: scripts can send each other messages
//! only if they have the same name.

use krp_script_hook_sdk::{Align, Color, Context, Event, Font, Result, Script, script};

/// In seconds
const SHOWS_FOR: f32 = 8.0;

struct Announcer {
    text: String,
    /// How long it still shows, in seconds
    left: f32,
    best_lap: String,
}

impl Script for Announcer {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self {
            text: String::new(),
            left: 0.0,
            best_lap: String::new(),
        })
    }

    fn message(&mut self, context: &mut Context, name: &str, data: &[u8]) {
        if name != "show" {
            return;
        }
        self.text = String::from_utf8_lossy(data).into_owned();
        self.left = SHOWS_FOR;
        if let Err(error) = context.send_message("seen", data) {
            context.log().warning(error.to_string());
        }
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        if let Event::StateChanged { key } = event
            && *key == "best lap"
        {
            let text = context.state(key).unwrap_or_default();
            self.best_lap = String::from_utf8_lossy(&text).into_owned();
        }
    }

    fn frame(&mut self, context: &mut Context) {
        let best_lap = &self.best_lap;
        context
            .draw()
            .text((40.0, 1020.0), 32.0, Color::WHITE, best_lap);
        if self.left <= 0.0 {
            return;
        }
        self.left -= context.elapsed();
        let draw = context.draw();
        let (middle, size) = (draw.width() / 2.0, 44.0);
        let width = draw.text_width(size, Font::BOLD, &self.text) + 60.0;
        let corner = (middle - width / 2.0, 130.0);
        draw.rectangle(corner, width, 80.0, Color::BLACK.alpha(0.7));
        let place = (middle, 148.0);
        draw.text_with(
            place,
            size,
            Color::YELLOW,
            Font::BOLD,
            Align::CENTER,
            &self.text,
        );
    }
}

script!(Announcer);
