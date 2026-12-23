//! A server script for an evening of sprints: the event gets a short qualifying and a short race,
//! and after each race everybody hears the points so far. The drivers of the race start in the order
//! of the qualifying, but the first four of it the other way round, and the fastest one there gets a
//! point too.
//!
//! It sets the programme when the server starts, if the server's settings have another one. After the
//! final, the game starts the same final again by itself. An admin writes the command `/sprint`
//! into the chat for the next qualifying.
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

use krp_script_hook_sdk::server::{
    Command, CommandCall, Context, Event, EventPlan, Rules, Script, StartKind,
};
use krp_script_hook_sdk::{DriverState, Error, Result, SessionKind, SessionState, server_script};

const QUALIFYING_MINUTES: i32 = 5;
const RACE_LAPS: i32 = 6;
/// So many of the first on the grid swap their places
const REVERSED: usize = 4;
/// For the first places of a race
const POINTS: [u32; 8] = [10, 8, 6, 5, 4, 3, 2, 1];

struct SprintCup {
    admins: Vec<String>,
    /// By GUID: the name and the points
    points: BTreeMap<String, (String, u32)>,
    /// What the drivers get for the final whose leader has finished
    awards: Option<Vec<Award>>,
}

/// Points for a driver, who may have left by the time they count.
struct Award {
    guid: String,
    name: String,
    points: u32,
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

/// What the drivers get for the final as it stands.
fn awards(context: &Context) -> Vec<Award> {
    let drivers = context.drivers();
    let mut awards = vec![];
    let mut add = |number: i32, points: u32| {
        if let Some(driver) = drivers.iter().find(|driver| driver.number == number) {
            awards.push(Award {
                guid: driver.guid.to_string(),
                name: driver.name.to_string(),
                points,
            });
        }
    };
    for standing in context.standings() {
        let place = standing.position as usize - 1;
        if standing.state == DriverState::RACING
            && standing.laps > 0
            && let Some(points) = POINTS.get(place)
        {
            add(standing.number, *points);
        }
    }
    // The game keeps the results of the qualifying during the race
    let qualifying = context.standings_of(SessionKind::QUALIFYING, 0);
    if let Some(fastest) = qualifying.first().filter(|standing| standing.best_lap > 0) {
        add(fastest.number, 1);
    }
    awards
}

/// Turns the first places of the grid round.
fn reverse_grid(context: &mut Context) {
    let mut first = context.starting_grid();
    first.truncate(REVERSED);
    first.reverse();
    if let Err(error) = context.set_grid(&first) {
        context.log().warning(error.to_string());
    }
}

/// Whether the leader of the final has finished, and others may still drive.
fn is_final_over(context: &Context) -> bool {
    context
        .session()
        .is_some_and(|now| now.kind == SessionKind::FINAL && now.state == SessionState::OVER)
}

impl SprintCup {
    /// Adds the points of the final, once.
    fn score(&mut self, context: &mut Context) {
        let Some(awards) = self.awards.take() else {
            return;
        };
        for award in awards {
            let entry = self.points.entry(award.guid).or_default();
            entry.0 = award.name;
            entry.1 += award.points;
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
        let sprint = Command::new("sprint", "Starts the next qualifying, for admins");
        context.register_command(&sprint)?;
        let admins = fs::read_to_string(context.folder().join("admins.txt")).unwrap_or_default();
        Ok(Self {
            admins: admins.split_whitespace().map(str::to_owned).collect(),
            points: BTreeMap::new(),
            awards: None,
        })
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        match event {
            Event::SessionState(SessionState::PRE_START) => reverse_grid(context),
            Event::SessionState(SessionState::LIGHTS) => {
                let grid = context.starting_grid();
                if let Some(first) = grid.first() {
                    say(context, &format!("Number {first} starts from the pole!"));
                }
            }
            // Now the others have finished too. A final that somebody ends early has no `OVER`, and
            // so no points.
            Event::SessionState(SessionState::COMPLETED) => {
                if self.awards.is_some() {
                    self.awards = Some(awards(context));
                }
                self.score(context);
            }
            // Somebody didn't wait for that, and the results are gone
            Event::EventStarted | Event::SessionStarted { .. } => self.score(context),
            _ => {}
        }
    }

    fn command(&mut self, context: &mut Context, call: &CommandCall) -> Result<()> {
        let mut admins = self.admins.iter();
        if !admins.any(|guid| call.player.guid == guid.as_str()) {
            return Err(Error::new("Only for admins"));
        }
        context.start_session(SessionKind::QUALIFYING)
    }

    fn frame(&mut self, context: &mut Context) {
        // Until the end others can still finish, and an event that starts again has no results
        if is_final_over(context) {
            self.awards = Some(awards(context));
        }
    }
}

server_script!(SprintCup);
