//! The weather as the game keeps it, for both sides of a connection; see
//! `docs/research/effects-and-weather.md`, "The weather record". Addresses are RVAs for `release14`.

use std::ffi::c_int;
use std::ops::RangeInclusive;

use krp_script_hook_sdk::{Conditions, Weather};

use crate::bytes::{float, int};
use crate::game;

/// Engine calls
const SET_CONDITIONS: c_int = 369;
const SET_WETNESS: c_int = 337;

/// The game's own names for its numbers.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Record {
    pub conditions: i32,
    pub air_temperature: f32,
    pub track_temperature: f32,
    pub air_density: f32,
    pub wind_speed: f32,
    pub wind_direction: f32,
}

impl From<&Weather> for Record {
    fn from(weather: &Weather) -> Self {
        // As the game works it out, for a track at sea level
        let pressure = if weather.conditions == Conditions::CLEAR {
            1030.0
        } else {
            1000.0
        };
        Self {
            conditions: weather.conditions.0,
            air_temperature: weather.air_temperature,
            track_temperature: weather.track_temperature,
            air_density: pressure * 100.0 / (287.12 * (weather.air_temperature + 273.15)),
            wind_speed: weather.wind_speed,
            wind_direction: weather.wind_direction,
        }
    }
}

impl Record {
    pub const SIZE: usize = 24;

    /// As it lies in the game's memory.
    pub fn encode(&self) -> [u8; Self::SIZE] {
        let numbers = [
            self.air_temperature,
            self.track_temperature,
            self.air_density,
            self.wind_speed,
            self.wind_direction,
        ];
        let mut bytes = [0; Self::SIZE];
        bytes[..4].copy_from_slice(&self.conditions.to_le_bytes());
        for (place, number) in bytes[4..].as_chunks_mut().0.iter_mut().zip(numbers) {
            *place = number.to_le_bytes();
        }
        bytes
    }

    /// `None` unless it is what a server can have: in a wrong density engines stop, and with a number
    /// that is none the physics breaks. Wider than what a script can hold, as a server's own weather
    /// comes from its settings and the track.
    pub fn decode(bytes: &[u8; Self::SIZE]) -> Option<Self> {
        let record = Self {
            conditions: int(bytes, 0),
            air_temperature: float(bytes, 4),
            track_temperature: float(bytes, 8),
            air_density: float(bytes, 12),
            wind_speed: float(bytes, 16),
            wind_direction: float(bytes, 20),
        };
        let is_possible = Conditions::ALL.contains(&Conditions(record.conditions))
            && (-100.0..=100.0).contains(&record.air_temperature)
            && (-200.0..=200.0).contains(&record.track_temperature)
            && (0.5..=2.5).contains(&record.air_density)
            && (0.0..=200.0).contains(&record.wind_speed)
            && (-360.0..=360.0).contains(&record.wind_direction);
        is_possible.then_some(record)
    }
}

/// Fails if a script can't hold this weather.
pub fn check(weather: &Weather) -> Result<(), String> {
    if !Conditions::ALL.contains(&weather.conditions) {
        return Err(format!("there is no {:?}", weather.conditions));
    }
    check_range(weather.air_temperature, -50.0..=60.0)?;
    check_range(weather.track_temperature, -50.0..=100.0)?;
    check_range(weather.wind_speed, 0.0..=50.0)?;
    check_range(weather.wind_direction, -360.0..=360.0)?;
    check_range(weather.wetness, 0.0..=1.0)
}

/// Fails for a number outside the range, and for one that is none.
pub fn check_range(value: f32, range: RangeInclusive<f32>) -> Result<(), String> {
    if range.contains(&value) {
        return Ok(());
    }
    Err(format!(
        "{value} is not from {} to {}",
        range.start(),
        range.end()
    ))
}

/// One side of the game, which each have their own weather.
#[derive(Clone, Copy)]
pub struct Side {
    /// The physics world
    pub world: c_int,
    /// How wet its whole track is, as a share of `i32::MAX`
    wetness: usize,
    /// Gives the record of a session of the event
    find_record: usize,
    /// Writes the weather into the results of a session
    set_session: usize,
}

pub const CLIENT: Side = Side {
    world: 1,
    wetness: 0x95AEB0,
    find_record: 0x7D510,
    set_session: 0x147D00,
};

/// Only where the server runs.
pub const SERVER: Side = Side {
    world: 2,
    wetness: 0x961010,
    find_record: 0x9AB50,
    set_session: 0x13D900,
};

impl Side {
    /// The record of a session. It is static data; sessions can share one.
    ///
    /// # Safety
    /// Only on the main thread of a hooked game, with an open event on this side.
    pub unsafe fn record(self, session: i32) -> Option<*mut Record> {
        // SAFETY: the function has this signature. It answers with static data, or null.
        let record = unsafe {
            let find: unsafe extern "C" fn(i32) -> *mut Record =
                std::mem::transmute(game::base() + self.find_record);
            find(session)
        };
        (!record.is_null()).then_some(record)
    }

    /// Changes the weather of a running session in the physics and the results. Its record stays.
    ///
    /// # Safety
    /// As for [`record`](Self::record).
    pub unsafe fn set(self, session: i32, to: &Record) {
        type SetSession = unsafe extern "C" fn(i32, i32, f32, f32, f32, f32) -> c_int;
        // SAFETY: the function has this signature and looks the session up, and the engine call
        // reads a record.
        unsafe {
            let set: SetSession = std::mem::transmute(game::base() + self.set_session);
            set(
                session,
                to.conditions,
                to.air_temperature,
                to.track_temperature,
                to.wind_speed,
                to.wind_direction,
            );
            game::engine()(SET_CONDITIONS, self.world, std::ptr::from_ref(to));
        }
    }

    /// How wet the whole track is, from 0 to 1.
    ///
    /// # Safety
    /// Only in a hooked game.
    pub unsafe fn wetness(self) -> f32 {
        // SAFETY: static data.
        let wetness: i32 = unsafe { game::read(self.wetness) };
        (f64::from(wetness) / f64::from(i32::MAX)) as f32
    }

    /// Makes the whole track as wet as this, from 0 to 1.
    ///
    /// # Safety
    /// As for [`record`](Self::record).
    pub unsafe fn set_wetness(self, wetness: f32) {
        // SAFETY: the engine call takes a world and a number.
        unsafe { game::engine()(SET_WETNESS, self.world, f64::from(wetness)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_density_is_the_games() {
        let record = Record::from(&Weather::new(Conditions::CLEAR));
        assert!((record.air_density - 1.2237).abs() < 0.001, "{record:?}");
        let rain = Record::from(&Weather::new(Conditions::RAIN));
        assert!((rain.air_density - 1.2129).abs() < 0.001, "{rain:?}");
    }

    #[test]
    fn a_record_arrives_as_it_was() {
        for conditions in Conditions::ALL {
            let record = Record::from(&Weather::new(*conditions));
            assert_eq!(Record::decode(&record.encode()), Some(record));
        }
    }

    #[test]
    fn a_record_has_its_place_in_the_bytes() {
        let record = Record {
            conditions: 2,
            air_temperature: 14.0,
            track_temperature: 16.0,
            air_density: 1.25,
            wind_speed: 5.0,
            wind_direction: 90.0,
        };
        let numbers = [14.0_f32, 16.0, 1.25, 5.0, 90.0].map(f32::to_le_bytes);
        assert_eq!(
            record.encode()[..],
            [&[2, 0, 0, 0][..], &numbers.concat()].concat()
        );
    }

    #[test]
    fn whatever_a_script_can_hold_can_be_sent() {
        for conditions in Conditions::ALL {
            for (air, track, wind, direction) in
                [(-50.0, -50.0, 0.0, -360.0), (60.0, 100.0, 50.0, 360.0)]
            {
                let weather = Weather {
                    air_temperature: air,
                    track_temperature: track,
                    wind_speed: wind,
                    wind_direction: direction,
                    ..Weather::new(*conditions)
                };
                assert_eq!(check(&weather), Ok(()));
                let record = Record::from(&weather);
                assert_eq!(Record::decode(&record.encode()), Some(record));
            }
        }
    }

    #[test]
    fn wrong_numbers_are_refused() {
        let fine = Record::from(&Weather::new(Conditions::CLEAR)).encode();
        for (offset, wrong) in [
            (4, vec![-101.0, 101.0]),
            (8, vec![-201.0, 201.0]),
            (12, vec![-1.0, 0.0, 0.49, 2.51]),
            (16, vec![-0.1, 201.0]),
            (20, vec![-361.0, 361.0]),
        ] {
            let never = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX];
            for wrong in wrong.into_iter().chain(never) {
                let mut bytes = fine;
                bytes[offset..offset + 4].copy_from_slice(&wrong.to_le_bytes());
                assert_eq!(Record::decode(&bytes), None, "{wrong} at {offset}");
            }
        }
        for conditions in [-1, 3, i32::MAX] {
            let mut bytes = fine;
            bytes[..4].copy_from_slice(&conditions.to_le_bytes());
            assert_eq!(Record::decode(&bytes), None, "{conditions}");
        }
    }

    #[test]
    fn a_script_gets_only_possible_weather() {
        let fine = Weather::new(Conditions::RAIN);
        for (wrong, reason) in [
            (
                Weather {
                    conditions: Conditions(3),
                    ..fine
                },
                "there is no Conditions(3)",
            ),
            (
                Weather {
                    air_temperature: 61.0,
                    ..fine
                },
                "61 is not from -50 to 60",
            ),
            (
                Weather {
                    track_temperature: f32::NAN,
                    ..fine
                },
                "NaN is not from",
            ),
            (
                Weather {
                    wind_speed: -1.0,
                    ..fine
                },
                "-1 is not from",
            ),
            (
                Weather {
                    wind_direction: f32::INFINITY,
                    ..fine
                },
                "inf is not from",
            ),
            (
                Weather {
                    wetness: 1.5,
                    ..fine
                },
                "1.5 is not from",
            ),
        ] {
            let error = check(&wrong).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }
}
