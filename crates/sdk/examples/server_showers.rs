//! A server script that lets a shower pass over the track every quarter of an hour: clouds come up,
//! the track gets wet, and then the sun dries it again. Nobody has to leave the track for it. In a
//! race the weather stays as it is.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example server_showers`, and copy
//! `target\release\examples\server_showers.dll` to `scripts\server_showers\server_showers.dll` in the
//! server's folder, the one with its `server.ini`.

use krp_script_hook_sdk::server::{Context, Event, Script};
use krp_script_hook_sdk::{Conditions, Result, Weather, server_script};

/// When each part of a round begins, in seconds.
const CLOUDS: f32 = 600.0;
const RAIN: f32 = 660.0;
const SUN: f32 = 840.0;
const END: f32 = 900.0;
/// The track gets wet, and dry again, in steps of this many seconds.
const STEP: f32 = 10.0;

struct Showers {
    /// Since the round has begun, in seconds
    time: f32,
    conditions: Conditions,
    wetness: f32,
}

/// The sky at a time of the round, and how wet the track is.
fn weather(time: f32) -> (Conditions, f32) {
    let time = (time / STEP).floor() * STEP;
    match time {
        CLOUDS..RAIN => (Conditions::CLOUDY, 0.0),
        RAIN..SUN => (Conditions::RAIN, 0.8 * (time - RAIN) / (SUN - RAIN)),
        SUN..END => (Conditions::CLEAR, 0.8 * (END - time) / (END - SUN)),
        _ => (Conditions::CLEAR, 0.0),
    }
}

impl Showers {
    fn new() -> Self {
        Self {
            time: 0.0,
            conditions: Conditions::CLEAR,
            wetness: 0.0,
        }
    }

    fn change(&mut self, context: &mut Context) -> Result<()> {
        let (conditions, wetness) = weather(self.time);
        if conditions != self.conditions {
            self.conditions = conditions;
            let text = match conditions {
                Conditions::CLOUDY => "Rain is coming in a minute.",
                Conditions::RAIN => "It begins to rain.",
                _ => "The rain is over.",
            };
            context.send_chat(text)?;
            context.hold_weather(&Weather {
                wetness,
                ..Weather::new(conditions)
            })?;
        }
        // Setting it removes the dry line, so only when it changes
        if wetness != self.wetness {
            self.wetness = wetness;
            context.set_track_wetness(wetness)?;
        }
        Ok(())
    }
}

impl Script for Showers {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self::new())
    }

    fn frame(&mut self, context: &mut Context) {
        let session = context.session();
        if session.is_none_or(|session| session.kind.is_race()) {
            return;
        }
        self.time = (self.time + context.elapsed()) % END;
        if let Err(error) = self.change(context) {
            context.log().warning(error.to_string());
        }
    }

    fn event(&mut self, _context: &mut Context, event: &Event) {
        // The new event has the weather of the server's settings
        if let Event::EventStarted = event {
            *self = Self::new();
        }
    }
}

server_script!(Showers);
