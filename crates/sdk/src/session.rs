use crate::data::{Conditions, Offence, Pose, SessionKind, Text, Vec3};
use crate::{Color, Context, Result, abi};

/// The weather, for [`Context::hold_weather`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weather {
    /// The sky, with its light and fog. In rain the track gets wet by itself, otherwise it dries.
    pub conditions: Conditions,
    /// In °C, -50 to 60. Cools the engine and the tyres, and the engine gets more out of cold air.
    pub air_temperature: f32,
    /// In °C, -50 to 100. Counts for the tyres on a wet track.
    pub track_temperature: f32,
    /// In metres per second, up to 50.
    pub wind_speed: f32,
    /// Where the wind comes from in degrees: `0` is +z, `90` is +x.
    pub wind_direction: f32,
    /// How wet the track is, from `0` to `1`.
    pub wetness: f32,
}

impl Weather {
    /// What the game would make of this sky by itself: 20 °C and dry, a bit colder with clouds,
    /// and 14 °C on a wet track in rain; no wind.
    pub fn new(conditions: Conditions) -> Self {
        let (air_temperature, factor, wetness) = match conditions {
            Conditions::RAIN => (14.0, 1.155, 1.0),
            Conditions::CLOUDY => (16.0, 1.155, 0.0),
            _ => (20.0, 1.65, 0.0),
        };
        Self {
            conditions,
            air_temperature,
            track_temperature: air_temperature * factor,
            wetness,
            ..Self::default()
        }
    }
}

/// The light of the world, for [`Context::hold_light`]. Of the colours, alpha doesn't count.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// The direction towards the sun, of any length.
    pub sun: Vec3,
    /// The colour of the sunlight, black for none.
    pub sun_color: Color,
    /// The light that comes from everywhere.
    pub ambient: Color,
    /// How thick the fog is: `0.002` is a slight haze.
    pub fog_density: f32,
    /// The colour of the fog.
    pub fog: Color,
    /// What the picture of the sky is multiplied with: white leaves it as it is.
    pub sky: Color,
}

impl Default for Light {
    /// That of noon.
    fn default() -> Self {
        Self::at_hour(12.0)
    }
}

fn mix(from: Color, to: Color, amount: f32) -> Color {
    let part = |from: f32, to: f32| from + (to - from) * amount;
    Color::rgb(
        part(from.red, to.red),
        part(from.green, to.green),
        part(from.blue, to.blue),
    )
}

impl Light {
    /// A believable light for an hour of the day, from `0` to `24`: the sun rises at 6 and sets at
    /// 18, and nights are blue, so that one can still drive.
    pub fn at_hour(hour: f32) -> Self {
        let angle = (hour - 6.0) / 12.0 * std::f32::consts::PI;
        let height = angle.sin();
        // The day turns into dusk, and that into night
        let dusk = (1.0 - height / 0.5).clamp(0.0, 1.0);
        let night = ((0.4 - height) / 0.5).clamp(0.0, 1.0);
        let color = |day: Color, low: Color, dark: Color| mix(mix(day, low, dusk), dark, night);
        Self {
            sun: Vec3::new(angle.cos(), height.max(0.05), -0.3),
            sun_color: color(
                Color::rgb(1.0, 0.98, 0.9),
                Color::rgb(1.0, 0.45, 0.15),
                Color::BLACK,
            ),
            ambient: color(
                Color::rgb(0.42, 0.43, 0.45),
                Color::rgb(0.35, 0.25, 0.25),
                Color::rgb(0.11, 0.14, 0.24),
            ),
            fog_density: 0.002,
            fog: color(
                Color::rgb(1.0, 0.9, 0.8),
                Color::rgb(0.9, 0.5, 0.3),
                Color::rgb(0.04, 0.05, 0.1),
            ),
            sky: color(
                Color::WHITE,
                Color::rgb(1.0, 0.65, 0.45),
                Color::rgb(0.07, 0.1, 0.2),
            ),
        }
    }
}

/// A session for the player alone, for [`Context::start_session`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionPlan {
    /// [`PRACTICE`](SessionKind::PRACTICE), [`QUALIFYING`](SessionKind::QUALIFYING),
    /// [`WARMUP`](SessionKind::WARMUP), [`PREFINAL`](SessionKind::PREFINAL) or
    /// [`FINAL`](SessionKind::FINAL).
    pub kind: SessionKind,
    /// Laps of a race, minutes of the others: 1 to 999.
    pub length: i32,
    /// A race starts with a warm-up lap.
    pub has_warmup_lap: bool,
    /// A race starts from a rolling start instead of the lights.
    pub has_rolling_start: bool,
}

impl SessionPlan {
    /// A race over some laps, started by the lights.
    pub fn race(laps: i32) -> Self {
        Self {
            kind: SessionKind::FINAL,
            length: laps,
            ..Self::default()
        }
    }

    /// A session of some minutes.
    pub fn timed(kind: SessionKind, minutes: i32) -> Self {
        Self {
            kind,
            length: minutes,
            ..Self::default()
        }
    }
}

/// A line in the chat.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ChatLine {
    /// Who wrote it, in brackets if only for the player. Empty for messages of the server and the
    /// game.
    pub name: Text<300>,
    /// What it says.
    pub text: Text<456>,
    /// The colour the game shows it in.
    pub color: Color,
}

/// # Weather, light and time
///
/// The first script that holds one of them keeps it until it releases it or stops, or the event
/// closes; for others this fails with [`Error::Taken`](crate::Error::Taken). Afterwards the
/// game's own is back.
impl Context {
    /// The weather, while an event with sessions is open.
    pub fn weather(&self) -> Option<Weather> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.weather)(self.script, out) })
    }

    /// Changes the weather until [`release_weather`](Self::release_weather). Every part of it can
    /// be changed again at any time.
    ///
    /// Another sky makes the game stand still for about 0.1 seconds. The track is as wet as given
    /// here within two seconds, and from then on dries or gets wetter by itself.
    ///
    /// On somebody else's server this changes only the player's own game: the sky, the light, and
    /// what the player's own kart feels. There the track stays as wet as given here, within a hundredth of a percent. If a script on the
    /// server changes the weather meanwhile, the player has that one after the release.
    pub fn hold_weather(&mut self, weather: &Weather) -> Result<()> {
        // SAFETY: on the main thread, and the weather lives until the call returns.
        self.check(unsafe { (self.api.hold_weather)(self.script, weather) })
    }

    /// Gives the weather back, if this script holds it.
    pub fn release_weather(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_weather)(self.script) };
    }

    /// The light of the world as it is now, while a track is open.
    pub fn light(&self) -> Option<Light> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.light)(self.script, out) })
    }

    /// Changes the light until [`release_light`](Self::release_light). [`Light::at_hour`] has one
    /// for each time of the day.
    ///
    /// The light can change on every frame. Karts, the sky and most of the ground follow at once.
    /// For what the track's maker has marked as fixed, such as walls, trees and on some tracks the
    /// paddock, the game stands still for about 15 ms, so it follows once the light stands still,
    /// and every 3 seconds while it changes.
    pub fn hold_light(&mut self, light: &Light) -> Result<()> {
        // SAFETY: on the main thread, and the light lives until the call returns.
        self.check(unsafe { (self.api.hold_light)(self.script, light) })
    }

    /// Gives the light back, if this script holds it.
    pub fn release_light(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_light)(self.script) };
    }

    /// Makes time go slower or faster until [`release_time`](Self::release_time): `0` is standing
    /// still, `1` normal and `2` the most.
    ///
    /// The karts, the session clock and the lap times go along, so a lap keeps its normal time. The
    /// camera, the menus and [`elapsed`](Self::elapsed) don't. Below about `0.2` it looks jerky,
    /// as the game simulates in steps of 2 ms.
    ///
    /// Works only while the player [is alone](Self::is_alone).
    pub fn hold_time(&mut self, speed: f32) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.hold_time)(self.script, speed) })
    }

    /// Lets time go on normally, if this script holds it.
    pub fn release_time(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_time)(self.script) };
    }

    /// Pauses the game without its pause menu until [`release_pause`](Self::release_pause).
    /// Scripts, camera and drawing go on.
    ///
    /// Works only while the player [is alone](Self::is_alone).
    pub fn hold_pause(&mut self) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.hold_pause)(self.script) })
    }

    /// Lets the game go on, if this script pauses it. It stays paused while the player has the
    /// pause menu open.
    pub fn release_pause(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_pause)(self.script) };
    }
}

/// # Sessions
impl Context {
    /// Turns a test session into another one, with the game's own rules, lights and times. For a
    /// race, the player's kart goes to its place on the grid.
    ///
    /// The test session is back after the end, with [`end_session`] or when the script stops. After
    /// a race the results stay for a minute first, after others for a few seconds. Starting another one in place of the script's own is fine.
    ///
    /// Works only in a test session, while the player [is alone](Self::is_alone) and on the track.
    ///
    /// [`end_session`]: Self::end_session
    pub fn start_session(&mut self, plan: &SessionPlan) -> Result<()> {
        // SAFETY: on the main thread, and the plan lives until the call returns.
        self.check(unsafe { (self.api.start_session)(self.script, plan) })
    }

    /// Goes back to the test session, if this script has started another one.
    pub fn end_session(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.api.end_session)(self.script) };
    }

    /// Gives a driver a time penalty by race number: whole seconds, from 1 to 86,400, that count
    /// into the race time, [`Standing::penalty`](crate::Standing::penalty). It works for the player
    /// and for karts that [take part](crate::SpawnedKart::enter_session). The game shows it in the
    /// chat, and [`Event::Penalty`](crate::Event::Penalty) tells of it. Can't be taken back.
    ///
    /// # Errors
    ///
    /// Works only in a race, while the player [is alone](Self::is_alone). Fails for a driver who
    /// has finished or is out, and for one with five penalties already: the game would disqualify
    /// for the sixth.
    pub fn give_penalty(&mut self, number: i32, offence: Offence, seconds: u32) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.give_penalty)(self.script, number, offence, seconds) })
    }

    /// Puts a driver to the last place by race number. It counts only among drivers without a
    /// completed lap; from then on the game goes by laps and times, so later use
    /// [`give_penalty`](Self::give_penalty). Of several such drivers, the one dropped later is
    /// behind. Can't be taken back.
    ///
    /// # Errors
    ///
    /// As for [`give_penalty`](Self::give_penalty), and for a driver who has completed a lap.
    pub fn drop_to_last(&mut self, number: i32, offence: Offence) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.drop_to_last)(self.script, number, offence) })
    }

    /// Where the karts stand for the start of a race, the first place first. Only while the player
    /// [is alone](Self::is_alone).
    pub fn grid(&self) -> Vec<Pose> {
        self.list(self.api.grid)
    }
}

/// # Chat
impl Context {
    /// The last 100 lines of the chat, the oldest first. [`Event::Chat`](crate::Event::Chat) tells
    /// of new ones.
    pub fn chat(&self) -> Vec<ChatLine> {
        self.list(self.api.chat)
    }

    /// Writes a line into the player's chat that nobody else sees, with a name in front or an empty
    /// one. The game shows its chat only in sessions with others.
    ///
    /// A name has at most 99 bytes and a text 151, in the code page of the player's Windows: one per
    /// character in most languages, two in Japanese, Chinese and Korean. Neither has line breaks.
    pub fn show_chat(&mut self, name: &str, text: &str, color: Color) -> Result<()> {
        // SAFETY: on the main thread, and the texts live until the call returns.
        self.check(unsafe {
            (self.api.show_chat)(self.script, abi::Str::new(name), abi::Str::new(text), color)
        })
    }

    /// Sends a message, as if the player had typed it: to everybody, with `@name` or `@#number` in
    /// front to one player, and with `!` it is a command for the server, such as `!start final`.
    ///
    /// Others see it as written by the player, so write only what the player would want, and
    /// rarely. A text has no line breaks and at most 151 bytes, counted as in
    /// [`show_chat`](Self::show_chat).
    pub fn send_chat(&mut self, text: &str) -> Result<()> {
        // SAFETY: on the main thread, and the text lives until the call returns.
        self.check(unsafe { (self.api.send_chat)(self.script, abi::Str::new(text)) })
    }
}

/// # Messages
impl Context {
    /// Sends a message to the [server script of the same name](crate#messages-to-and-from-the-server).
    /// Others don't see it.
    ///
    /// # Errors
    ///
    /// If the server doesn't run such a script, or hasn't said so yet, if the name has more than 64
    /// bytes or the data more than 256 KiB, or if the scripts have sent
    /// [too much](crate::server#messages) in a short time. Also for more than 800 bytes if the
    /// server's krp-server is too old for that. Nothing is sent then.
    pub fn send_message(&mut self, name: &str, data: &[u8]) -> Result<()> {
        // SAFETY: on the main thread, and name and data live until the call returns.
        self.check(unsafe {
            (self.api.send_message)(self.script, abi::Str::new(name), abi::Bytes::new(data))
        })
    }

    /// A value of the [state](crate::server#shared-state) that the server script of the same name
    /// shares, if it has set one under this key. [`Event::StateChanged`](crate::Event::StateChanged)
    /// tells when it changes.
    ///
    /// There is none until the player has joined, for a moment after that, and once the player has
    /// left or the server script has stopped. When the event starts again, the server sends them anew.
    pub fn state(&self, key: &str) -> Option<Vec<u8>> {
        let mut value = vec![0; 1024];
        loop {
            let mut size = 0;
            // SAFETY: on the main thread, with a buffer of this size and a place for the size.
            let status = unsafe {
                let (buffer, room) = (value.as_mut_ptr(), value.len());
                (self.api.state)(self.script, abi::Str::new(key), buffer, room, &mut size)
            };
            if status != abi::OK {
                return None;
            }
            let fits = size <= value.len();
            value.resize(size, 0);
            if fits {
                return Some(value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_is_bright_and_midnight_is_dark() {
        let noon = Light::at_hour(12.0);
        assert!(noon.sun.y > 0.99 && noon.sun_color.red > 0.99);
        assert_eq!(noon.sky, Color::WHITE);
        for hour in [0.0, 24.0, 3.0] {
            let night = Light::at_hour(hour);
            assert_eq!(night.sun_color, Color::BLACK);
            assert!(night.sky.blue < 0.21 && night.sun.y > 0.0);
        }
    }

    #[test]
    fn the_light_changes_smoothly_over_the_day() {
        let light = |minute: i32| Light::at_hour(minute as f32 / 60.0);
        for minute in 0..24 * 60 {
            let (now, next) = (light(minute), light(minute + 1));
            for (now, next) in [(now.sun_color, next.sun_color), (now.sky, next.sky)] {
                assert!((now.red - next.red).abs() < 0.02, "at minute {minute}");
                assert!((now.blue - next.blue).abs() < 0.02, "at minute {minute}");
            }
        }
    }
}
