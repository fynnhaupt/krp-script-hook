//! An overlay while driving: speed, engine speed, gear and the controls, and a logo if there is a
//! `logo.png` in the script's folder.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example dashboard`, and copy
//! `target\release\examples\dashboard.dll` to `scripts\dashboard\dashboard.dll` in the game's
//! folder.

use krp_script_hook_sdk::{
    Align, Color, Context, Control, Font, Image, Result, SCREEN_HEIGHT, Script, script,
};

const WIDTH: f32 = 360.0;
const HEIGHT: f32 = 150.0;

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

        let speed = format!("{:.0}", state.speed * 3.6);
        let right = x + 170.0;
        draw.text_with(
            (right, y + 10.0),
            80.0,
            Color::WHITE,
            Font::BOLD,
            Align::RIGHT,
            &speed,
        );
        draw.text((right + 10.0, y + 52.0), 30.0, Color::WHITE, "km/h");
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
