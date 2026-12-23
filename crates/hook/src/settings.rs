//! What the server and the player have chosen: the rules of the event and the game's options.
//! Addresses are RVAs for `release14`, from `docs/research/network.md` and
//! `docs/research/profile-and-config.md`.

use std::ffi::c_int;

use krp_script_hook_host::bytes::{float, int, text};
use krp_script_hook_sdk::{Aids, EventRules, Rules, Settings, Units, Volumes};

use crate::{game, state};

/// What the game knows of the event's rules, also of another server's.
const RULES: usize = 0x67B960;
const RULES_SIZE: usize = 0xEC;
const OPTIONS: usize = 0x66DE48;
const OPTIONS_SIZE: usize = 0x5C;
const RACE_NUMBER: usize = 0x66DA0C;
/// Copies the name of the language.
const LANGUAGE: c_int = 255;

fn decode_rules(data: &[u8; RULES_SIZE]) -> EventRules {
    let is_set = |offset: usize| int(data, offset) != 0;
    let changes = int(data, 0xE4);
    EventRules {
        rules: Rules {
            cockpit_only: is_set(0xD4),
            no_aids: is_set(0xD8),
            no_tucking: is_set(0xE8),
            limited_tyre_sets: is_set(0xDC),
        },
        has_fixed_setup: is_set(0xE0),
        can_change_fuel: changes & 1 != 0,
        can_change_tyres: changes & 2 != 0,
        can_change_final_ratio: changes & 4 != 0,
        categories: text(&data[..0x64]),
        karts: text(&data[0x64..0xC8]),
    }
}

pub fn rules() -> Option<EventRules> {
    // SAFETY: static data.
    state::has_sessions().then(|| decode_rules(&unsafe { game::read(RULES) }))
}

fn decode_options(data: &[u8; OPTIONS_SIZE]) -> (Units, Aids, Volumes) {
    let is_on = |offset: usize| int(data, offset) != 0;
    let aids = Aids {
        auto_shift: is_on(0x38),
        brake_help: is_on(0x3C),
        traction_help: is_on(0x40),
        racing_line: is_on(0x44),
        shift_help: is_on(0x48),
        auto_clutch: is_on(0x4C),
        auto_idle: is_on(0x50),
        auto_tyre_change: is_on(0x54),
        auto_brake: is_on(0x58),
    };
    let volumes = Volumes {
        master: float(data, 0x0),
        ui: float(data, 0x4),
        music: float(data, 0x8),
        // The game keeps these two minus 1
        brakes: float(data, 0xC) + 1.0,
        aero: float(data, 0x10),
        other_karts: float(data, 0x14) + 1.0,
    };
    (Units(int(data, 0x1C)), aids, volumes)
}

pub fn settings() -> Option<Settings> {
    if !game::is_hooked() {
        return None;
    }
    let mut language = [0_u8; 100];
    // SAFETY: static data. The engine writes a text of at most this size.
    let (options, race_number) = unsafe {
        game::engine()(LANGUAGE, language.as_mut_ptr());
        (game::read(OPTIONS), game::read(RACE_NUMBER))
    };
    let (units, aids, volumes) = decode_options(&options);
    Some(Settings {
        units,
        language: text(&language),
        race_number,
        aids,
        volumes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(data: &mut [u8], offset: usize, value: i32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    #[test]
    fn decodes_the_rules_of_an_event() {
        let mut data = [0; RULES_SIZE];
        data[..7].copy_from_slice(b"KF1/KZ2");
        data[0x64..0x69].copy_from_slice(b"c_kf1");
        for (offset, value) in [(0xD8, 1), (0xE0, 1), (0xE4, 5)] {
            put(&mut data, offset, value);
        }
        let expected = EventRules {
            rules: Rules {
                no_aids: true,
                ..Rules::default()
            },
            has_fixed_setup: true,
            can_change_fuel: true,
            can_change_final_ratio: true,
            categories: "KF1/KZ2".into(),
            karts: "c_kf1".into(),
            ..EventRules::default()
        };
        assert_eq!(decode_rules(&data), expected);
    }

    #[test]
    fn two_volumes_are_kept_minus_one() {
        let mut data = [0; OPTIONS_SIZE];
        for (offset, volume) in [(0x0, 0.5_f32), (0xC, 0.0), (0x10, 0.5), (0x14, -0.25)] {
            put(&mut data, offset, volume.to_bits() as i32);
        }
        put(&mut data, 0x1C, 1);
        put(&mut data, 0x44, 1);
        let (units, aids, volumes) = decode_options(&data);
        assert_eq!(units, Units::US);
        let line = Aids {
            racing_line: true,
            ..Aids::default()
        };
        assert_eq!(aids, line);
        assert_eq!((volumes.master, volumes.brakes), (0.5, 1.0));
        assert_eq!((volumes.aero, volumes.other_karts), (0.5, 0.75));
    }

    #[test]
    fn without_the_game_there_are_none() {
        assert!(rules().is_none() && settings().is_none());
    }
}
