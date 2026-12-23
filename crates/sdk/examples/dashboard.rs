//! An overlay while driving: speed in the player's units, engine speed, gear and the controls, the
//! time of the current lap, the flags and the start lights, and a logo if there is a `logo.png` in
//! the script's folder.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example dashboard`, and copy
//! `target\release\examples\dashboard.dll` to `scripts\dashboard\dashboard.dll` in the game's
//! folder.

use krp_script_hook_sdk::{
    Align, Color, Context, Control, Flags, Font, Image, Result, SCREEN_HEIGHT, Script, StartLights,
    Units, script,
};

const WIDTH: f32 = 360.0;
const HEIGHT: f32 = 150.0;

/// The colour of the light strip over the dashboard, and its text.
fn signal(flags: Flags, lights: StartLights) -> Option<(Color, String)> {
    let signal = |color, text: &str| Some((color, text.to_owned()));
    if lights.red > 0 {
        return Some((Color::RED, "● ".repeat(lights.red as usize)));
    }
    if flags.yellow {
        return signal(Color::YELLOW, "KART AHEAD");
    }
    if flags.chequered {
        return signal(Color::WHITE, "FINISH");
    }
    if flags.white {
        return signal(Color::WHITE, "LAST LAP");
    }
    if lights.is_green || flags.green {
        return signal(Color::GREEN, "GO");
    }
    None
}

struct Dashboard {
    logo: Option<Image>,
    /// The highest engine speed so far, for the length of the bar
    top_rpm: f32,
}

impl Script for Dashboard {
    fn load(context: &mut Context) -> Result<Self> {
        let logo = context.folder().join("logo.png");
        Ok(Self {
            logo: if logo.is_file() {
                Some(context.load_image(logo)?)
            } else {
                None
            },
            top_rpm: 10_000.0,
        })
    }

    fn frame(&mut self, context: &mut Context) {
        let Some(kart) = context.player_kart() else {
            return;
        };
        let Some(state) = context.kart_state(kart.number) else {
            return;
        };
        self.top_rpm = self.top_rpm.max(state.rpm);

        let draw = context.draw();
        let x = (draw.width() - WIDTH) / 2.0;
        let y = SCREEN_HEIGHT - HEIGHT - 30.0;
        draw.rectangle((x, y), WIDTH, HEIGHT, Color::BLACK.alpha(0.6));

        let (factor, unit) = match context.settings().units {
            Units::METRIC => (3.6, "km/h"),
            _ => (2.237, "mph"),
        };
        let speed = format!("{:.0}", state.speed * factor);
        let right = x + 170.0;
        draw.text_with(
            (right, y + 10.0),
            80.0,
            Color::WHITE,
            Font::BOLD,
            Align::RIGHT,
            &speed,
        );
        draw.text((right + 10.0, y + 52.0), 30.0, Color::WHITE, unit);
        if let Some(time) = context.lap_time(kart.number) {
            let (minutes, seconds) = (time / 60_000, time % 60_000);
            let time = format!("{minutes}:{:04.1}", f64::from(seconds / 100) / 10.0);
            draw.text((right + 10.0, y + 16.0), 30.0, Color::WHITE, &time);
        }
        if let Some((color, text)) = signal(context.flags(kart.number), context.start_lights()) {
            draw.rectangle((x, y - 40.0), WIDTH, 34.0, color);
            draw.text_with(
                (x + WIDTH / 2.0, y - 38.0),
                28.0,
                Color::BLACK,
                Font::BOLD,
                Align::CENTER,
                &text,
            );
        }
        let gear = match state.gear {
            0 => "–".to_owned(),
            gear => gear.to_string(),
        };
        let middle = x + WIDTH - 50.0;
        draw.text_with(
            (middle, y + 10.0),
            80.0,
            Color::YELLOW,
            Font::BOLD,
            Align::CENTER,
            &gear,
        );

        let bar = WIDTH - 40.0;
        let part = state.rpm / self.top_rpm;
        let color = if part > 0.95 {
            Color::RED
        } else {
            Color::GREEN
        };
        draw.rectangle((x + 20.0, y + 100.0), bar, 12.0, Color::WHITE.alpha(0.2));
        draw.rectangle((x + 20.0, y + 100.0), bar * part, 12.0, color);

        let steer = context.control(Control::STEER);
        let center = x + WIDTH / 2.0;
        draw.line(
            (x + 20.0, y + 130.0),
            (x + WIDTH - 20.0, y + 130.0),
            2.0,
            Color::WHITE.alpha(0.4),
        );
        draw.circle((center + steer * bar / 2.0, y + 130.0), 8.0, Color::BLUE);

        if let Some(logo) = &self.logo {
            let height = 60.0;
            let width = height * logo.width() as f32 / logo.height() as f32;
            draw.image(logo, (x - width - 10.0, y), width, height, Color::WHITE);
        }
    }
}

script!(Dashboard);
