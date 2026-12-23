//! What the event consists of: its name, the lengths of its sessions, and its rules. The game keeps
//! them in the settings and takes any value, so they are checked here; see "Event settings" in
//! `docs/research/network.md`.

use krp_script_hook_host::ansi;
use krp_script_hook_host::bytes::{int, text};
use krp_script_hook_sdk::EventKind;
use krp_script_hook_sdk::server::{EventPlan, EventSettings, Rules, StartKind};

use crate::event::Settings;

// In the settings
/// Room for 100 bytes, which the game copies up to a zero
const NAME: usize = 0x0;
const NAME_SIZE: usize = 100;
const COCKPIT_ONLY: usize = 0x1B0;
const NO_AIDS: usize = 0x1B4;
const LIMITED_TYRE_SETS: usize = 0x1B8;
const NO_TUCKING: usize = 0x1C4;
const MODE: usize = 0x1CC;
const QUICK_RACE: usize = 0x1D0;
const PRACTICE: usize = 0x1D4;
const QUALIFYING: usize = 0x1D8;
const WARMUP: usize = 0x1DC;
const WARMUP_LAP: usize = 0x1E4;
const START: usize = 0x1E8;
const PREFINAL: usize = 0x1F4;
const RACE: usize = 0x1F8;
/// The race is given in laps, and not as a share of the usual distance
const IN_LAPS: usize = 0x1FC;

/// The modes of an event with several sessions
const RACE_EVENT: [i32; 2] = [1, 2];

// In the event, which has what the game makes of the settings
const EVENT_LENGTHS: [usize; 5] = [0x68, 0x6C, 0x70, 0x7C, 0x80];
const EVENT_WARMUP_LAP: usize = 0x88;
const EVENT_ROLLING: usize = 0x8C;
/// The first part of the event, up to its lengths and flags
pub const EVENT_SIZE: usize = 0x90;

/// The game counts milliseconds in 32 bits, which more than 35,791 minutes would overflow. A day is
/// far more than any session.
const MOST_MINUTES: i32 = 1440;
/// More than any race; the game makes room for each lap of each driver
const MOST_LAPS: i32 = 1000;

pub fn decode(settings: &Settings, event: &[u8; EVENT_SIZE]) -> EventSettings {
    let is_set = |offset: usize| int(settings, offset) != 0;
    let decoded = EventSettings {
        name: text(&settings[NAME..NAME + NAME_SIZE]),
        kind: EventKind(int(event, 0)),
        rules: Rules {
            cockpit_only: is_set(COCKPIT_ONLY),
            no_aids: is_set(NO_AIDS),
            no_tucking: is_set(NO_TUCKING),
            limited_tyre_sets: is_set(LIMITED_TYRE_SETS),
        },
        ..EventSettings::default()
    };
    if decoded.kind != EventKind::RACE {
        // The game leaves there what an event before had
        return decoded;
    }
    let [practice, qualifying, warmup, prefinal, race] =
        EVENT_LENGTHS.map(|offset| int(event, offset));
    EventSettings {
        is_quick_race: is_set(QUICK_RACE),
        practice,
        qualifying,
        warmup,
        prefinal,
        race,
        has_warmup_lap: int(event, EVENT_WARMUP_LAP) != 0,
        start: if int(event, EVENT_ROLLING) == 0 {
            StartKind::STANDING
        } else {
            StartKind::ROLLING
        },
        ..decoded
    }
}

/// Puts the name, the lengths and the rules of a plan into the settings. With an error the settings
/// must not be used.
pub fn change(settings: &mut Settings, plan: &EventPlan) -> Result<(), String> {
    check(settings, plan)?;
    if let Some(name) = &plan.name {
        let name = ansi::line(name, NAME_SIZE - 1).map_err(|error| format!("the name: {error}"))?;
        let field = &mut settings[NAME..NAME + NAME_SIZE];
        field.fill(0);
        field[..name.as_bytes().len()].copy_from_slice(name.as_bytes());
    }
    let mut put = |offset: usize, value: Option<i32>| {
        if let Some(value) = value {
            settings[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
    };
    put(PRACTICE, plan.practice);
    put(QUALIFYING, plan.qualifying);
    put(WARMUP, plan.warmup);
    put(PREFINAL, plan.prefinal);
    put(RACE, plan.race);
    put(IN_LAPS, plan.race.map(|_| 1));
    put(WARMUP_LAP, plan.warmup_lap.map(i32::from));
    put(START, plan.start.map(|start| start.0));
    if let Some(rules) = plan.rules {
        put(COCKPIT_ONLY, Some(rules.cockpit_only.into()));
        put(NO_AIDS, Some(rules.no_aids.into()));
        put(NO_TUCKING, Some(rules.no_tucking.into()));
        put(LIMITED_TYRE_SETS, Some(rules.limited_tyre_sets.into()));
    }
    Ok(())
}

fn check(settings: &Settings, plan: &EventPlan) -> Result<(), String> {
    let lengths = [
        ("practice", plan.practice, MOST_MINUTES, "minutes"),
        ("qualifying", plan.qualifying, MOST_MINUTES, "minutes"),
        ("warmup", plan.warmup, MOST_MINUTES, "minutes"),
        ("prefinal", plan.prefinal, MOST_LAPS, "laps"),
        ("race", plan.race, MOST_LAPS, "laps"),
    ];
    let not_in_a_quick_race = [
        ("practice", plan.practice),
        ("warmup", plan.warmup),
        ("prefinal", plan.prefinal),
    ];
    for (session, length, most, unit) in lengths {
        if let Some(length) = length
            && !(0..=most).contains(&length)
        {
            return Err(format!(
                "a {session} of {length} {unit} is not from 0 to {most}"
            ));
        }
    }
    if let Some(start) = plan.start
        && !StartKind::ALL.contains(&start)
    {
        return Err(format!("there is no {start:?}"));
    }
    let changes_sessions = lengths.iter().any(|(_, length, ..)| length.is_some());
    if !changes_sessions && plan.warmup_lap.is_none() && plan.start.is_none() {
        return Ok(());
    }
    if !RACE_EVENT.contains(&int(settings, MODE)) {
        return Err("a testing day has only its one session, without a length or a start".into());
    }
    let is_quick = int(settings, QUICK_RACE) != 0;
    if is_quick {
        for (session, length) in not_in_a_quick_race {
            if length.is_some_and(|length| length > 0) {
                return Err(format!(
                    "a quick race has only a qualifying and a final, no {session}: that is \
                     quick_race in server.ini"
                ));
            }
        }
    }
    let is_in_laps = int(settings, IN_LAPS) != 0 || plan.race.is_some();
    if plan.prefinal.is_some() && !is_in_laps {
        return Err(
            "the race is given as a share of the usual distance, and so is the prefinal: set the \
             laps of the race too"
                .into(),
        );
    }
    // Of a race that isn't given in laps, at least one is left
    let length = |planned: Option<i32>, offset: usize| planned.unwrap_or(int(settings, offset));
    let has_race = !is_in_laps
        || length(plan.race, RACE) > 0
        || (!is_quick && length(plan.prefinal, PREFINAL) > 0);
    let has_other = length(plan.qualifying, QUALIFYING) != 0
        || (!is_quick
            && (length(plan.practice, PRACTICE) != 0 || length(plan.warmup, WARMUP) != 0));
    if changes_sessions && !has_race && !has_other {
        return Err("the event would have no session at all".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::SETTINGS_SIZE;

    /// A race event with 20 minutes of practice, and a race of 10 percent.
    fn settings() -> Settings {
        with(&[(MODE, 2), (PRACTICE, 20), (PREFINAL, -1), (RACE, 10)])
    }

    fn with(values: &[(usize, i32)]) -> Settings {
        let mut settings = [0; SETTINGS_SIZE];
        for (offset, value) in values {
            settings[*offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        settings
    }

    /// The numbers that a plan changes, and where.
    fn changed(plan: &EventPlan) -> Vec<(usize, i32)> {
        let before = settings();
        let mut after = before;
        change(&mut after, plan).unwrap();
        (0..SETTINGS_SIZE)
            .step_by(4)
            .filter(|offset| int(&before, *offset) != int(&after, *offset))
            .map(|offset| (offset, int(&after, offset)))
            .collect()
    }

    fn error(settings: &Settings, plan: EventPlan) -> String {
        change(&mut settings.clone(), &plan).unwrap_err()
    }

    #[test]
    fn a_plan_changes_only_its_settings() {
        let plan = EventPlan::new();
        assert!(changed(&plan).is_empty());
        assert_eq!(
            changed(
                &plan
                    .with_practice(0)
                    .with_qualifying(5)
                    .with_warmup(3)
                    .with_prefinal(4)
                    .with_race(12)
                    .with_warmup_lap(true)
                    .with_start(StartKind::ROLLING)
            ),
            [
                (0x1D4, 0),
                (0x1D8, 5),
                (0x1DC, 3),
                (0x1E4, 1),
                (0x1E8, 2),
                (0x1F4, 4),
                (0x1F8, 12),
                (0x1FC, 1)
            ]
        );
        let rules = |rules| changed(&plan.with_rules(rules));
        let none = Rules::default();
        assert!(rules(none).is_empty());
        for (one, offset) in [
            (
                Rules {
                    cockpit_only: true,
                    ..none
                },
                0x1B0,
            ),
            (
                Rules {
                    no_aids: true,
                    ..none
                },
                0x1B4,
            ),
            (
                Rules {
                    limited_tyre_sets: true,
                    ..none
                },
                0x1B8,
            ),
            (
                Rules {
                    no_tucking: true,
                    ..none
                },
                0x1C4,
            ),
        ] {
            assert_eq!(rules(one), [(offset, 1)]);
        }
    }

    #[test]
    fn a_name_fills_its_field_and_ends_with_a_zero() {
        let mut settings = settings();
        let mut name = |name: &str| {
            change(&mut settings, &EventPlan::new().with_name(name))
                .map(|()| settings[..NAME_SIZE + 4].to_vec())
        };
        let long = name(&"x".repeat(99)).unwrap();
        assert_eq!(long, [&[b'x'; 99][..], &[0; 5]].concat());
        // Nothing is left of the longer one
        let short = name("Cup").unwrap();
        assert_eq!(short, [&b"Cup"[..], &[0; 101]].concat());
        assert!(name(&"x".repeat(100)).is_err());
        assert!(name(&"x".repeat(1000)).is_err());
        assert!(name("two\nlines").unwrap_err().contains("name"));
    }

    #[test]
    fn refuses_a_length_outside_the_range() {
        let plan = EventPlan::new();
        for wrong in [
            plan.with_practice(-1),
            plan.with_practice(1441),
            plan.with_qualifying(i32::MAX),
            plan.with_warmup(i32::MIN),
            plan.with_prefinal(1001).with_race(5),
            plan.with_race(-1),
            plan.with_race(1001),
        ] {
            assert!(error(&settings(), wrong).contains("is not from 0 to"));
        }
        assert!(error(&settings(), plan.with_start(StartKind(3))).contains("StartKind(3)"));
        for fine in [plan.with_practice(1440), plan.with_race(1000)] {
            assert!(change(&mut settings(), &fine).is_ok());
        }
    }

    #[test]
    fn a_testing_day_keeps_its_session() {
        let testing = with(&[(MODE, 3)]);
        let plan = EventPlan::new();
        for wrong in [
            plan.with_race(5),
            plan.with_warmup_lap(true),
            plan.with_start(StartKind::STANDING),
        ] {
            assert!(error(&testing, wrong).contains("testing day"));
        }
        let fine = plan.with_name("Open").with_rules(Rules::default());
        assert!(change(&mut testing.clone(), &fine).is_ok());
    }

    #[test]
    fn a_quick_race_gets_no_other_sessions() {
        let quick = with(&[(MODE, 2), (QUICK_RACE, 1), (PRACTICE, 20), (IN_LAPS, 1)]);
        let plan = EventPlan::new();
        for wrong in [
            plan.with_practice(5),
            plan.with_warmup(5),
            plan.with_prefinal(5),
        ] {
            assert!(error(&quick, wrong).contains("quick race"));
        }
        assert!(change(&mut quick.clone(), &plan.with_race(5)).is_ok());
        // The practice doesn't count
        assert!(error(&quick, plan.with_race(0)).contains("no session"));
    }

    #[test]
    fn a_prefinal_needs_a_race_in_laps() {
        let plan = EventPlan::new().with_prefinal(5);
        assert!(error(&settings(), plan).contains("laps of the race"));
        assert!(change(&mut settings(), &plan.with_race(8)).is_ok());
        let in_laps = with(&[(MODE, 2), (IN_LAPS, 1), (RACE, 5)]);
        assert!(change(&mut in_laps.clone(), &plan).is_ok());
    }

    #[test]
    fn an_event_keeps_at_least_one_session() {
        let plan = EventPlan::new();
        let none = plan.with_practice(0).with_race(0);
        assert!(error(&settings(), none).contains("no session"));
        assert!(change(&mut settings(), &none.with_warmup(5)).is_ok());
        assert!(change(&mut settings(), &none.with_prefinal(5)).is_ok());
        // A race of some percent has a lap at least
        assert!(change(&mut settings(), &plan.with_practice(0)).is_ok());
    }

    #[test]
    fn decodes_what_the_game_makes_of_the_settings() {
        let mut settings = with(&[(NO_AIDS, 1), (NO_TUCKING, 1), (RACE, 10), (START, 0)]);
        settings[..4].copy_from_slice(b"Cup\0");
        let mut event = [0; EVENT_SIZE];
        for (offset, value) in [
            (0x0, 2),
            (0x68, 20),
            (0x6C, 10),
            (0x7C, 6),
            (0x80, 9),
            (0x8C, 1),
        ] {
            event[offset..offset + 4].copy_from_slice(&i32::to_le_bytes(value));
        }
        let decoded = decode(&settings, &event);
        assert_eq!(
            (decoded.name, decoded.kind),
            ("Cup".into(), EventKind::RACE)
        );
        assert_eq!((decoded.practice, decoded.qualifying), (20, 10));
        assert_eq!((decoded.warmup, decoded.prefinal, decoded.race), (0, 6, 9));
        assert_eq!(decoded.start, StartKind::ROLLING);
        assert!(!decoded.has_warmup_lap && !decoded.is_quick_race);
        let rules = Rules {
            no_aids: true,
            no_tucking: true,
            ..Rules::default()
        };
        assert_eq!(decoded.rules, rules);
        event[0] = 1;
        let testing = decode(&settings, &event);
        assert_eq!((testing.kind, testing.race), (EventKind::TESTING, 0));
        assert_eq!(testing.rules, rules);
    }
}
