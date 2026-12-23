//! The event as a whole: its track and weather, and starting it again; see
//! `docs/research/server-scripting.md`.

use krp_script_hook_host::bytes::{float, text};
use krp_script_hook_host::results::SERVER;
use krp_script_hook_host::{ansi, game, log};
use krp_script_hook_sdk::server::{EventPlan, EventSettings, EventWeather, Track};
use krp_script_hook_sdk::{Conditions, EventKind, Text, TrackInfo};

use crate::{players, programme, sessions};

/// Engine calls: starts the event again with other settings, and reads them
const RESTART: i32 = 772;
const SETTINGS: i32 = 775;
/// Engine calls: open a file wherever the game finds it, and close it
const OPEN: i32 = 44;
const CLOSE: i32 = 48;

pub const SETTINGS_SIZE: usize = 536;
const TRACK: usize = 0x64;
const LAYOUT: usize = 0x84;
const TRACK_PAINT: usize = 0xA4;
const NAME_SIZE: usize = 32;
/// The weather comes from the track's place and the season, and the fields below don't count
const IS_REALISTIC: usize = 0x198;
const CONDITIONS: usize = 0x19C;
const WETNESS: usize = 0x1A0;
const TEMPERATURE: usize = 0x1A4;
const WIND_DIRECTION: usize = 0x1A8;
const WIND_SPEED: usize = 0x1AC;
/// The settings as the game module has them
const SETTINGS_IN_USE: usize = 0x4101F0;
/// A step of the wind's direction, in degrees
const WIND_STEP: i32 = 45;

/// The list of the installed tracks
const TRACK_COUNT: usize = 0x8F1554;
const TRACKS: usize = 0x950158;
const RECORD_SIZE: usize = 1204;

pub type Settings = [u8; SETTINGS_SIZE];
type Name = [u8; NAME_SIZE];

/// A track in the server's list.
struct Installed {
    /// As the game writes them
    id: Name,
    layout: Name,
    /// The folder with the files that all layouts share, for the game
    folder: String,
    track: Track,
}

impl Installed {
    fn decode(record: &[u8]) -> Self {
        let name = |offset: usize| {
            let mut name = [0; NAME_SIZE];
            name.copy_from_slice(&record[offset..offset + NAME_SIZE]);
            name
        };
        let (id, layout) = (name(0), name(816));
        let [root, group, folder] = [&record[880..1140], &record[848..880], &id].map(ansi::text);
        Self {
            id,
            layout,
            folder: format!(r"{root}tracks\{group}{folder}"),
            track: Track {
                id: text(&id),
                layout: text(&layout),
                name: text(&record[32..96]),
            },
        }
    }
}

/// Whether the game finds this file of a track, in its folder or in an archive.
fn has(track: &Installed, file: &str) -> bool {
    let path = ansi::encode(&format!(r"{}\{file}", track.folder));
    let mut handle = 0_i32;
    // SAFETY: a track is there only in a hooked game. The path ends with a zero, and a file that
    // was opened is closed.
    unsafe {
        let is_there = game::engine()(OPEN, &raw mut handle, path.as_ptr()) == 0;
        if is_there {
            game::engine()(CLOSE, handle);
        }
        is_there
    }
}

fn installed() -> Vec<Installed> {
    if !game::is_hooked() {
        return vec![];
    }
    // SAFETY: static data. The list has as many records as the number says and stays as it is
    // while the server runs.
    unsafe {
        let count = game::read::<i32>(TRACK_COUNT).max(0) as usize;
        let first = game::read::<*const [u8; RECORD_SIZE]>(TRACKS);
        if first.is_null() {
            return vec![];
        }
        (0..count)
            .map(|index| Installed::decode(&*first.add(index)))
            .collect()
    }
}

pub fn tracks() -> Vec<Track> {
    installed().into_iter().map(|found| found.track).collect()
}

fn is_same(one: &str, other: &str) -> bool {
    one.eq_ignore_ascii_case(other)
}

pub fn track() -> Option<TrackInfo> {
    if sessions::event_kind() == EventKind::NONE {
        return None;
    }
    let name = |offset: usize| -> Text<96> {
        // SAFETY: static data.
        text(&unsafe { game::read::<Name>(SETTINGS_IN_USE + offset) })
    };
    let (id, layout) = (name(TRACK), name(LAYOUT));
    let found = tracks()
        .into_iter()
        .find(|track| is_same(&track.id, &id) && is_same(&track.layout, &layout));
    // SAFETY: static data.
    let lines: [u8; 0x78] = unsafe { game::read(SERVER.event + 0x38C) };
    Some(TrackInfo {
        id,
        layout,
        name: found.map(|track| track.name).unwrap_or_default(),
        length: float(&lines, 0),
        finish: float(&lines, 0x8),
        splits: [float(&lines, 0x2C), float(&lines, 0x50)],
        speed_trap: float(&lines, 0x74),
    })
}

/// Looks a track up as the game does, which would go on with a random one if it isn't there, and
/// crash.
fn find<'a>(list: &'a [Installed], wanted: &Track) -> Result<&'a Installed, String> {
    let layouts: Vec<_> = list
        .iter()
        .filter(|found| is_same(&found.track.id, &wanted.id))
        .collect();
    let found = layouts
        .iter()
        .find(|found| is_same(&found.track.layout, &wanted.layout));
    match found {
        Some(found) => Ok(found),
        None if layouts.is_empty() => Err(format!("the server has no track {:?}", wanted.id)),
        None => {
            let names: Vec<_> = layouts
                .iter()
                .map(|found| format!("{:?}", found.track.layout))
                .collect();
            Err(format!(
                "the track {:?} has no layout {:?}, only {}",
                wanted.id,
                wanted.layout,
                names.join(", ")
            ))
        }
    }
}

fn check_weather(weather: &EventWeather) -> Result<(), String> {
    if !Conditions::ALL.contains(&weather.conditions) {
        return Err(format!("there is no {:?}", weather.conditions));
    }
    if !(-50..=60).contains(&weather.temperature) {
        return Err(format!("{} °C is not from -50 to 60", weather.temperature));
    }
    if !(0..=50).contains(&weather.wind_speed) {
        return Err(format!("{} m/s is not from 0 to 50", weather.wind_speed));
    }
    if !(0..360).contains(&weather.wind_direction) || weather.wind_direction % WIND_STEP != 0 {
        return Err(format!(
            "a wind direction of {}° is not one of 0, 45, 90 and so on up to 315",
            weather.wind_direction
        ));
    }
    if !(0.0..=1.0).contains(&weather.wetness) {
        return Err(format!(
            "a wetness of {} is not from 0 to 1",
            weather.wetness
        ));
    }
    Ok(())
}

fn change(settings: &mut Settings, track: Option<&Installed>, weather: Option<&EventWeather>) {
    let mut put = |offset: usize, bytes: &[u8]| {
        settings[offset..offset + bytes.len()].copy_from_slice(bytes);
    };
    if let Some(track) = track {
        put(TRACK, &track.id);
        put(LAYOUT, &track.layout);
        // That of the track before
        put(TRACK_PAINT, &[0; NAME_SIZE]);
    }
    if let Some(weather) = weather {
        put(IS_REALISTIC, &0_i32.to_le_bytes());
        put(CONDITIONS, &weather.conditions.0.to_le_bytes());
        put(WETNESS, &weather.wetness.to_le_bytes());
        put(TEMPERATURE, &weather.temperature.to_le_bytes());
        let step = weather.wind_direction / WIND_STEP;
        put(WIND_DIRECTION, &step.to_le_bytes());
        put(WIND_SPEED, &weather.wind_speed.to_le_bytes());
    }
}

/// Refuses a new track that would end the server or crash the players' games, which the game itself
/// doesn't do. `has` tells whether a track has a file.
fn check_change(
    now: Option<&Installed>,
    next: &Installed,
    has: impl Fn(&Installed, &str) -> bool,
) -> Result<(), String> {
    /// The picture for the lines at the start
    const LINE: &str = "line.tga";
    let id = &next.track.id;
    if now.is_some_and(|now| is_same(&now.track.id, id)) {
        return Ok(());
    }
    // A licence that doesn't fit ends the server
    if has(next, &format!("{id}.key")) {
        return Err(format!(
            "the track {id:?} has a licence, which may not fit this server"
        ));
    }
    // Without the new picture, a player's game goes on with the one that it has freed. Leaving the
    // server doesn't help, so it doesn't matter whether somebody is connected now.
    if !has(next, LINE) && now.is_none_or(|now| has(now, LINE)) {
        return Err(format!(
            "the track {id:?} has no {LINE} and the current one has: this would crash the game of \
             everybody who has been on the current one, even if he joins again later"
        ));
    }
    Ok(())
}

/// The settings of the event that runs, as the game has them.
fn read() -> Option<Settings> {
    if sessions::event_kind() == EventKind::NONE {
        return None;
    }
    let mut settings = [0; SETTINGS_SIZE];
    // SAFETY: the settings have this size.
    unsafe { game::engine()(SETTINGS, settings.as_mut_ptr()) };
    Some(settings)
}

pub fn settings() -> Option<EventSettings> {
    let settings = read()?;
    // SAFETY: static data.
    let event = unsafe { game::read(SERVER.event) };
    Some(programme::decode(&settings, &event))
}

pub fn restart(plan: &EventPlan) -> Result<(), String> {
    let weather = plan.weather.as_ref();
    if let Some(weather) = weather {
        check_weather(weather)?;
    }
    let mut settings = read().ok_or("there is no server")?;
    programme::change(&mut settings, plan)?;
    let list = installed();
    let track = plan.track.as_ref();
    let track = track.map(|wanted| find(&list, wanted)).transpose()?;
    if let Some(track) = track {
        let now: Text<96> = text(&settings[TRACK..TRACK + NAME_SIZE]);
        let now = list.iter().find(|found| is_same(&found.track.id, &now));
        check_change(now, track, has)?;
    }
    players::check_restart()?;
    change(&mut settings, track, weather);
    // SAFETY: as above, with a track that the server has.
    if unsafe { game::engine()(RESTART, settings.as_ptr(), SETTINGS_SIZE as i32) } != 0 {
        let text = "the event could not start again, and the game has stopped the server";
        log::error(text);
        return Err(text.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, layout: &str) -> Installed {
        let mut record = vec![0; RECORD_SIZE];
        for (offset, text) in [
            (0, id),
            (32, "Name"),
            (816, layout),
            (848, r"new\"),
            (880, r"C:\mods\"),
        ] {
            record[offset..offset + text.len()].copy_from_slice(text.as_bytes());
        }
        Installed::decode(&record)
    }

    fn wanted(id: &str, layout: &str) -> Track {
        Track {
            id: id.into(),
            layout: layout.into(),
            ..Track::default()
        }
    }

    #[test]
    fn decodes_a_track() {
        let found = record("essay", "short");
        assert_eq!((&*found.track.id, &*found.track.layout), ("essay", "short"));
        assert_eq!(found.track.name, "Name");
        assert_eq!(found.folder, r"C:\mods\tracks\new\essay");
    }

    #[test]
    fn finds_only_what_is_installed() {
        let list = [record("essay", ""), record("essay", "short")];
        let found = find(&list, &wanted("ESSAY", "Short")).unwrap();
        // As the game wrote it
        assert!(found.id.starts_with(b"essay\0") && found.layout.starts_with(b"short\0"));
        let error = |track| find(&list, &track).err().unwrap();
        assert!(error(wanted("nowhere", "")).contains(r#"no track "nowhere""#));
        assert!(error(wanted("", "")).contains("no track"));
        assert!(error(wanted("essay", "long")).ends_with(r#"only "", "short""#));
    }

    #[test]
    fn refuses_a_track_that_would_crash_somebody() {
        let [essay, ring, paid] = ["essay", "ring", "paid"].map(|id| record(id, ""));
        let has = |track: &Installed, file: &str| match &*track.track.id {
            "essay" => file == "line.tga",
            "paid" => file == "line.tga" || file == "paid.key",
            _ => false,
        };
        let check = |now, next| check_change(Some(now), next, has);
        assert!(check(&essay, &ring).unwrap_err().contains("line.tga"));
        assert!(check(&ring, &essay).is_ok());
        assert!(check(&ring, &ring).is_ok());
        assert!(check(&ring, &paid).unwrap_err().contains("licence"));
        // It runs already, so it fits
        assert!(check(&paid, &paid).is_ok());
    }

    #[test]
    fn a_plan_changes_only_its_settings() {
        let before = [0x55; SETTINGS_SIZE];
        let changed = |track, weather| -> Vec<(usize, i32)> {
            let mut settings = before;
            change(&mut settings, track, weather);
            let number = |settings: &Settings, offset| {
                krp_script_hook_host::bytes::int(settings.as_slice(), offset)
            };
            (0..SETTINGS_SIZE)
                .step_by(4)
                .filter(|offset| number(&settings, *offset) != number(&before, *offset))
                .map(|offset| (offset, number(&settings, offset)))
                .collect()
        };
        assert!(changed(None, None).is_empty());
        let track = record("essay", "");
        let offsets: Vec<_> = changed(Some(&track), None)
            .into_iter()
            .map(|(offset, _)| offset)
            .collect();
        assert_eq!(offsets, (0x64..0xC4).step_by(4).collect::<Vec<_>>());
        let weather = EventWeather {
            conditions: Conditions::RAIN,
            temperature: 12,
            wind_speed: 3,
            wind_direction: 90,
            wetness: 1.0,
        };
        assert_eq!(
            changed(None, Some(&weather)),
            [
                (0x198, 0),
                (0x19C, 2),
                (0x1A0, 0x3F80_0000),
                (0x1A4, 12),
                (0x1A8, 2),
                (0x1AC, 3)
            ]
        );
    }

    #[test]
    fn refuses_a_weather_that_the_game_does_not_have() {
        let fine = EventWeather::new(Conditions::CLOUDY);
        assert!(check_weather(&fine).is_ok());
        for wrong in [
            EventWeather {
                conditions: Conditions(3),
                ..fine
            },
            EventWeather {
                temperature: 61,
                ..fine
            },
            EventWeather {
                wind_speed: -1,
                ..fine
            },
            EventWeather {
                wind_direction: 50,
                ..fine
            },
            EventWeather {
                wind_direction: 360,
                ..fine
            },
            EventWeather {
                wetness: f32::NAN,
                ..fine
            },
        ] {
            assert!(check_weather(&wrong).is_err(), "{wrong:?}");
        }
    }
}
