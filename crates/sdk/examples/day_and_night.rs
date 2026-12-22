//! Commands for what goes on around the kart:
//!
//! - `day 60` lets a day pass every 60 seconds, `day 0` gives the light back.
//! - `rain`, `clouds` and `sun` change the weather, `rain off` gives it back.
//! - `race 3` starts a race over 3 laps from a test session, `race off` ends it.
//!
//! While N is held, time goes at half speed.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example day_and_night`, and copy
//! `target\release\examples\day_and_night.dll` to `scripts\day_and_night\day_and_night.dll` in the
//! game's folder.

use krp_script_hook_sdk::{
    Conditions, Context, Error, Event, Key, Light, Result, Script, SessionPlan, Weather, script,
};

struct DayAndNight {
    hour: f32,
    /// How long a day takes in seconds, while the script holds the light
    day: Option<f32>,
}

fn number(arguments: &[String]) -> Result<f32> {
    let text = arguments.first().map_or("", String::as_str);
    text.parse()
        .map_err(|_| Error::new(format!("{text:?} is not a number")))
}

impl DayAndNight {
    fn run(&mut self, context: &mut Context, name: &str, arguments: &[String]) -> Result<()> {
        let is_off = arguments.first().is_some_and(|word| word == "off");
        match name {
            "day" => {
                let day = number(arguments)?;
                self.day = (day > 0.0).then_some(day);
                if self.day.is_none() {
                    context.release_light();
                }
                Ok(())
            }
            "race" if is_off => {
                context.end_session();
                Ok(())
            }
            "race" => context.start_session(&SessionPlan::race(number(arguments)? as i32)),
            _ if is_off => {
                context.release_weather();
                Ok(())
            }
            "rain" => context.hold_weather(&Weather::new(Conditions::RAIN)),
            "clouds" => context.hold_weather(&Weather::new(Conditions::CLOUDY)),
            _ => context.hold_weather(&Weather::new(Conditions::CLEAR)),
        }
    }
}

impl Script for DayAndNight {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_command("day", "Lets a day pass in so many seconds; 0 stops it")?;
        context.register_command("race", "Starts a race over so many laps; off ends it")?;
        for name in ["rain", "clouds", "sun"] {
            context.register_command(name, "Changes the weather; off gives it back")?;
        }
        Ok(Self {
            hour: 12.0,
            day: None,
        })
    }

    fn command(&mut self, context: &mut Context, name: &str, arguments: &[String]) {
        if let Err(error) = self.run(context, name, arguments) {
            context.log().error(error.to_string());
        }
    }

    fn event(&mut self, _context: &mut Context, event: &Event) {
        if matches!(event, Event::Closed) {
            self.day = None;
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if let Some(day) = self.day {
            self.hour = (self.hour + 24.0 * context.elapsed() / day) % 24.0;
            if let Err(error) = context.hold_light(&Light::at_hour(self.hour)) {
                context.log().error(error.to_string());
                self.day = None;
            }
        }
        let slows = context.key(Key::N);
        if slows.was_pressed {
            // Works only alone; elsewhere the key does nothing
            let _ = context.hold_time(0.5);
        } else if slows.was_released {
            context.release_time();
        }
    }
}

script!(DayAndNight);
