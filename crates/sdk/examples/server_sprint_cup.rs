//! A server script for an evening of sprints: the event gets a short qualifying and a short race,
//! and after each race everybody hears the points so far. The drivers of the race start in the order
//! of the qualifying, and the fastest one there gets a point too.
//!
//! It sets the programme when the server starts, if the server's settings have another one. After the
//! final, the game starts the same final again by itself. An admin writes `/sprint` into the chat
//! for the next qualifying.
//!
//! The admins are in `admins.txt` in the script's folder: one GUID per line, as in the server's
//! log. The points are only in the script's memory, so they end with the server.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example server_sprint_cup`, and
//! copy `target\release\examples\server_sprint_cup.dll` to
//! `scripts\server_sprint_cup\server_sprint_cup.dll` in the server's folder, the one with its
//! `server.ini`. Its section `[race]` must not have `testing_day` or `quick_race`.

use std::collections::BTreeMap;
use std::fs;

use krp_script_hook_sdk::server::{Context, Event, EventPlan, Rules, Script, StartKind};
use krp_script_hook_sdk::{DriverState, Result, SessionKind, SessionState, server_script};

const QUALIFYING_MINUTES: i32 = 5;
const RACE_LAPS: i32 = 6;
/// For the first places of a race
const POINTS: [u32; 8] = [10, 8, 6, 5, 4, 3, 2, 1];

struct SprintCup {
    admins: Vec<String>,
    /// By GUID: the name and the points
    points: BTreeMap<String, (String, u32)>,
    /// The leader of the final has finished
    is_decided: bool,
}

fn say(context: &mut Context, text: &str) {
    // One line of the chat has room for 99 bytes
    let text: String = text.chars().take(90).collect();
    if let Err(error) = context.send_chat(&text) {
        context.log().warning(error.to_string());
    }
}

/// Gives the event its programme, unless it has it already.
fn set_programme(context: &mut Context) -> Result<()> {
    let Some(now) = context.event_settings() else {
        return Ok(());
    };
    let is_set = (now.practice, now.warmup, now.prefinal) == (0, 0, 0)
        && (now.qualifying, now.race) == (QUALIFYING_MINUTES, RACE_LAPS);
    if is_set {
        return Ok(());
    }
    let plan = EventPlan::new()
        .with_name("Sprint Cup")
        .with_practice(0)
        .with_qualifying(QUALIFYING_MINUTES)
        .with_warmup(0)
        .with_prefinal(0)
        .with_race(RACE_LAPS)
        .with_warmup_lap(false)
        .with_start(StartKind::STANDING)
        .with_rules(Rules {
            no_aids: true,
            ..now.rules
        });
    context.restart_event(&plan)
}

impl SprintCup {
    fn add(&mut self, context: &Context, number: i32, points: u32) {
        let drivers = context.drivers();
        if let Some(driver) = drivers.iter().find(|driver| driver.number == number) {
            let entry = self.points.entry(driver.guid.to_string()).or_default();
            entry.0 = driver.name.to_string();
            entry.1 += points;
        }
    }

    fn score(&mut self, context: &mut Context) {
        for standing in context.standings() {
            let place = standing.position as usize - 1;
            if standing.state == DriverState::RACING
                && standing.laps > 0
                && let Some(points) = POINTS.get(place)
            {
                self.add(context, standing.number, *points);
            }
        }
        // The game keeps the results of the qualifying during the race
        let qualifying = context.standings_of(SessionKind::QUALIFYING, 0);
        if let Some(fastest) = qualifying.first().filter(|standing| standing.best_lap > 0) {
            self.add(context, fastest.number, 1);
        }
        let mut table: Vec<_> = self.points.values().cloned().collect();
        table.sort_by_key(|(_, points)| std::cmp::Reverse(*points));
        for (place, (name, points)) in table.iter().take(5).enumerate() {
            say(context, &format!("{}. {name}: {points} points", place + 1));
        }
    }
}

impl Script for SprintCup {
    fn load(context: &mut Context) -> Result<Self> {
        set_programme(context)?;
        let admins = fs::read_to_string(context.folder().join("admins.txt")).unwrap_or_default();
        Ok(Self {
            admins: admins.split_whitespace().map(str::to_owned).collect(),
            points: BTreeMap::new(),
            is_decided: false,
        })
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        match event {
            Event::SessionState(SessionState::LIGHTS) => {
                let grid = context.starting_grid();
                if let Some(first) = grid.first() {
                    say(context, &format!("Number {first} starts from the pole!"));
                }
            }
            Event::SessionStarted { .. } => self.is_decided = false,
            Event::SessionState(SessionState::OVER) => {
                let session = context.session();
                self.is_decided = session.is_some_and(|now| now.kind == SessionKind::FINAL);
            }
            // Now the others have finished too. A final that somebody ends early has no `OVER`.
            Event::SessionState(SessionState::COMPLETED) if self.is_decided => {
                self.is_decided = false;
                self.score(context);
            }
            Event::Chat(chat)
                if &*chat.text == "/sprint"
                    && self
                        .admins
                        .iter()
                        .any(|guid| chat.player.guid == guid.as_str()) =>
            {
                if let Err(error) = context.start_session(SessionKind::QUALIFYING) {
                    say(context, &error.to_string());
                }
            }
            _ => {}
        }
    }
}

server_script!(SprintCup);
