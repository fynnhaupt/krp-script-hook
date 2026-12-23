//! A panel for what goes on around the kart. Ctrl+Shift+F6 opens it: it lets the day pass,
//! changes the weather, and turns a test session into a race.
//!
//! While N is held, time goes at half speed.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example day_and_night`, and copy
//! `target\release\examples\day_and_night.dll` to `scripts\day_and_night\day_and_night.dll` in the
//! game's folder.

use krp_script_hook_sdk::{
    Conditions, Context, Event, Hotkey, Key, Light, Panel, Result, Script, SessionPlan, Weather,
    script,
};

struct DayAndNight {
    panel: Panel,
    is_open: bool,
    hour: f32,
    /// The script holds the light, and the day passes
    is_passing: bool,
    /// How long a day takes, in seconds
    day: f32,
    laps: f32,
}

/// What the player has clicked in this frame.
#[derive(Default)]
struct Clicks {
    day: bool,
    weather: Option<Conditions>,
    own_weather: bool,
    race: bool,
    end: bool,
}

impl DayAndNight {
    fn fulfil(&self, context: &mut Context, clicks: &Clicks) -> Result<()> {
        if clicks.day && !self.is_passing {
            context.release_light();
        }
        if let Some(conditions) = clicks.weather {
            context.hold_weather(&Weather::new(conditions))?;
        }
        if clicks.own_weather {
            context.release_weather();
        }
        if clicks.race {
            context.start_session(&SessionPlan::race(self.laps.round() as i32))?;
        }
        if clicks.end {
            context.end_session();
        }
        Ok(())
    }

    fn show(&mut self, context: &mut Context) {
        let mut clicks = Clicks::default();
        let shown = self.panel.show(context, |ui| {
            clicks.day = ui.checkbox("Let the day pass", &mut self.is_passing);
            ui.slider("Seconds for a day", &mut self.day, 10.0..=600.0);
            let minutes = (self.hour * 60.0) as u32;
            let clock = format!("{}:{:02}", minutes / 60, minutes % 60);
            ui.progress(&clock, self.hour / 24.0);
            ui.space();
            for (name, conditions) in [
                ("Rain", Conditions::RAIN),
                ("Clouds", Conditions::CLOUDY),
                ("Sun", Conditions::CLEAR),
            ] {
                if ui.button(name) {
                    clicks.weather = Some(conditions);
                }
            }
            clicks.own_weather = ui.button("The session's own weather");
            ui.space();
            ui.slider("Laps", &mut self.laps, 1.0..=20.0);
            clicks.race = ui.button("Start a race");
            clicks.end = ui.button("End it");
        });
        self.is_open = shown.unwrap_or_else(|error| {
            context
                .log()
                .warning(format!("the panel can't open: {error}"));
            false
        });
        if let Err(error) = self.fulfil(context, &clicks) {
            context.log().error(error.to_string());
        }
    }
}

impl Script for DayAndNight {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Hotkey {
            ctrl: true,
            shift: true,
            ..Hotkey::new(Key::F6)
        })?;
        Ok(Self {
            panel: Panel::new("Day and night"),
            is_open: false,
            hour: 12.0,
            is_passing: false,
            day: 60.0,
            laps: 3.0,
        })
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        self.is_open = !self.is_open;
        if !self.is_open {
            self.panel.close(context);
        }
    }

    fn event(&mut self, _context: &mut Context, event: &Event) {
        if matches!(event, Event::Closed) {
            self.is_passing = false;
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if self.is_open {
            self.show(context);
        }
        if self.is_passing {
            self.hour = (self.hour + 24.0 * context.elapsed() / self.day) % 24.0;
            if let Err(error) = context.hold_light(&Light::at_hour(self.hour)) {
                context.log().error(error.to_string());
                self.is_passing = false;
            }
        }
        let slows = context.key(Key::N);
        if slows.was_pressed {
            // Works only alone; elsewhere the key does nothing
            let _ = context.hold_time(0.5);
        } else if !slows.is_down {
            context.release_time();
        }
    }
}

script!(DayAndNight);
