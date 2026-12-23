//! Shift+F9 in a test session starts a race over three laps against three karts of the script. They
//! are in the standings with laps and times, and if the player drives into one of them from behind,
//! he gets a penalty of five seconds. Shift+F9 again ends the race.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example rivals`, and copy
//! `target\release\examples\rivals.dll` to `scripts\rivals\rivals.dll` in the game's folder.

use krp_script_hook_sdk::{
    Context, Event, HitKind, Hotkey, KartControls, KartState, Key, Offence, Result, Script,
    SessionPlan, SessionState, SpawnedKart, Vec3, script,
};

const LAPS: i32 = 3;
/// Name, race number and how much of the possible speed they drive
const RIVALS: [(&str, i32, f32); 3] = [
    ("Ada Apex", 901, 0.85),
    ("Kurt Kerb", 902, 0.8),
    ("Lina Late", 903, 0.75),
];
const PENALTY: u32 = 5;
/// How long the player must keep off a rival before driving into him counts again, in seconds. Karts
/// that bump lose and find each other many times.
const APART: f32 = 1.0;
/// How long a rival stands before he is put back on the line, in seconds
const PATIENCE: f32 = 3.0;

/// The way around the track.
struct Line {
    points: Vec<Vec3>,
    /// How fast a kart can go at each point, in metres per second
    speeds: Vec<f32>,
}

fn flat(from: Vec3, to: Vec3) -> Vec3 {
    let way = to - from;
    Vec3::new(way.x, 0.0, way.z)
}

impl Line {
    /// The racing line, or the middle of the track if it has none.
    fn of_track(context: &Context) -> Self {
        let mut places = context.racing_line();
        if places.is_empty() {
            let length = context.track().map_or(0.0, |track| track.length);
            places = (0..(length / 4.0) as usize)
                .map(|index| krp_script_hook_sdk::TrackPosition {
                    along: index as f32 * 4.0,
                    beside: 0.0,
                })
                .collect();
        }
        let poses = places.into_iter().filter_map(|at| context.track_pose(at));
        Self::new(poses.map(|pose| pose.position).collect())
    }

    fn new(points: Vec<Vec3>) -> Self {
        /// In m/s²: what the tyres hold to the side, and a careful braking
        const GRIP: f32 = 11.0;
        const BRAKING: f32 = 5.0;
        const FASTEST: f32 = 30.0;
        /// Points to both sides that show how tight a corner is
        const REACH: usize = 2;
        let count = points.len();
        let mut speeds: Vec<f32> = (0..count)
            .map(|index| {
                let at = points[index];
                let before = flat(points[(index + count - REACH) % count], at);
                let after = flat(at, points[(index + REACH) % count]);
                let turn = (before.x * after.z - before.z * after.x)
                    .atan2(before.dot(after))
                    .abs();
                let radius = (before.length() + after.length()) / 2.0 / turn.max(0.001);
                (GRIP * radius).sqrt().min(FASTEST)
            })
            .collect();
        // Twice around, to brake early enough across the start of the line too
        for index in (0..2 * count).rev() {
            let (at, next) = (index % count, (index + 1) % count);
            let way = flat(points[at], points[next]).length();
            let most = (speeds[next] * speeds[next] + 2.0 * BRAKING * way).sqrt();
            speeds[at] = speeds[at].min(most);
        }
        Self { points, speeds }
    }

    /// Where a kart that stands goes on: a bit ahead on the line, where no other kart is.
    fn recovery(&self, state: &KartState, karts: &[Vec3]) -> Option<(Vec3, f32)> {
        const POINTS: usize = 3;
        /// In metres
        const ROOM: f32 = 5.0;
        let count = self.points.len();
        let is_free = |at: &usize| {
            let place = self.points[at % count];
            karts.iter().all(|kart| flat(*kart, place).length() > ROOM)
        };
        let first = self.nearest(state.pose.position)? + POINTS;
        let at = (first..first + count).find(is_free)?;
        let way = flat(self.points[at % count], self.points[(at + 1) % count]);
        Some((self.points[at % count], way.x.atan2(way.z).to_degrees()))
    }

    fn nearest(&self, position: Vec3) -> Option<usize> {
        let distance = |index: &usize| flat(position, self.points[*index]).length();
        (0..self.points.len()).min_by(|a, b| distance(a).total_cmp(&distance(b)))
    }

    /// What a driver does to follow the line, with a part of the speed that is possible.
    fn follow(&self, state: &KartState, part: f32) -> KartControls {
        /// In metres, and in radians
        const WHEELBASE: f32 = 1.05;
        const FULL_LOCK: f32 = 0.44;
        let position = state.pose.position;
        let Some(nearest) = self.nearest(position) else {
            return KartControls::default();
        };
        // The arc to a point on the line ahead
        let ahead = 3.5 + 0.3 * state.speed;
        let count = self.points.len();
        let goal = (nearest..nearest + count)
            .map(|index| flat(position, self.points[index % count]))
            .find(|way| way.length() > ahead && way.dot(state.pose.forward) > 0.0)
            .unwrap_or(state.pose.forward);
        let side = goal.dot(state.pose.right) / goal.length().max(0.1);
        let steer = 2.0 * side / goal.length().max(ahead) * WHEELBASE / FULL_LOCK;
        let faster = self.speeds[nearest] * part - state.speed;
        KartControls {
            steer: steer.clamp(-1.0, 1.0),
            throttle: (0.3 + 0.4 * faster).clamp(0.0, 1.0),
            brake: (-0.15 * (faster + 0.5)).clamp(0.0, 0.5),
            ..KartControls::default()
        }
    }
}

struct Race {
    line: Line,
    rivals: Vec<SpawnedKart>,
    /// How long each of them has been standing, in seconds
    standing: [f32; RIVALS.len()],
    /// How long ago the player touched each of them, in seconds
    apart: [f32; RIVALS.len()],
}

#[derive(Default)]
struct Rivals {
    /// The race was asked for and hasn't begun
    is_wanted: bool,
    race: Option<Race>,
}

/// Puts the rivals behind the player on the grid and enters them.
fn line_up(context: &mut Context) -> Result<Race> {
    let look = context
        .player_kart()
        .and_then(|kart| context.kart_look(kart.number))
        .unwrap_or_default();
    let mut rivals = vec![];
    for ((name, number, _), place) in RIVALS.iter().zip(context.grid().iter().skip(1)) {
        let mut look = look;
        look.name = (*name).into();
        look.plate_number = *number;
        let mut kart = context.spawn_kart(&look, place.position, place.heading())?;
        kart.enter_session(name, *number)?;
        rivals.push(kart);
    }
    Ok(Race {
        line: Line::of_track(context),
        rivals,
        standing: [0.0; RIVALS.len()],
        apart: [APART; RIVALS.len()],
    })
}

impl Rivals {
    fn drive(&mut self, context: &mut Context) -> Result<()> {
        let Some(race) = &mut self.race else {
            return Ok(());
        };
        let state = context.session().map(|session| session.state);
        let is_open = matches!(state, Some(SessionState::RUNNING | SessionState::OVER));
        let player = context.player_kart().map(|kart| kart.number);
        let numbers = race.rivals.iter().map(SpawnedKart::number).chain(player);
        let places: Vec<_> = numbers
            .filter_map(|kart| Some(context.kart_state(kart)?.pose.position))
            .collect();
        let karts = race.rivals.iter_mut().zip(&mut race.standing);
        for ((kart, standing), (_, _, part)) in karts.zip(RIVALS) {
            let Some(now) = context.kart_state(kart.number()) else {
                continue;
            };
            // On the brake until the lights go out
            let controls = if is_open {
                race.line.follow(&now, part)
            } else {
                KartControls {
                    brake: 1.0,
                    ..KartControls::default()
                }
            };
            kart.drive(controls);
            *standing = if is_open && now.speed < 1.0 {
                *standing + context.elapsed()
            } else {
                0.0
            };
            if *standing > PATIENCE
                && let Some((place, heading)) = race.line.recovery(&now, &places)
            {
                *standing = 0.0;
                context.reset_kart(kart.number(), place, heading)?;
            }
        }
        Ok(())
    }

    /// A penalty for each time that the player drives into a rival who is ahead.
    fn judge(&mut self, context: &mut Context) {
        let (Some(race), Some(player)) = (&mut self.race, context.player_kart()) else {
            return;
        };
        let Some(state) = context.kart_state(player.number) else {
            return;
        };
        let is_running = context
            .session()
            .is_some_and(|session| session.state == SessionState::RUNNING);
        let contacts = context.contacts(player.number);
        for (kart, apart) in race.rivals.iter().zip(&mut race.apart) {
            let number = kart.number();
            let is_touched = contacts
                .iter()
                .any(|contact| contact.kind == HitKind::KART && contact.other == number);
            if !is_touched {
                *apart += context.elapsed();
                continue;
            }
            let is_new = std::mem::take(apart) >= APART;
            let is_ahead = context.kart_state(number).is_some_and(|rival| {
                (rival.pose.position - state.pose.position).dot(state.pose.forward) > 0.8
            });
            if is_new
                && is_ahead
                && is_running
                && let Err(error) = context.give_penalty(player.number, Offence::CUTTING, PENALTY)
            {
                // As after the fifth one
                context.log().info(format!("no penalty: {error}"));
            }
        }
    }

    fn end(&mut self, context: &mut Context) {
        *self = Self::default();
        context.end_session();
    }
}

impl Script for Rivals {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Hotkey {
            shift: true,
            ..Hotkey::new(Key::F9)
        })?;
        Ok(Self::default())
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        if self.is_wanted || self.race.is_some() {
            return self.end(context);
        }
        match context.start_session(&SessionPlan::race(LAPS)) {
            Ok(()) => self.is_wanted = true,
            Err(error) => context.log().error(format!("no race: {error}")),
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if let Err(error) = self.drive(context) {
            context.log().error(error.to_string());
        }
        self.judge(context);
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        match event {
            Event::SessionStarted { kind, .. } if self.is_wanted && kind.is_race() => {
                self.is_wanted = false;
                match line_up(context) {
                    Ok(race) => self.race = Some(race),
                    Err(error) => {
                        context.log().error(format!("no rivals: {error}"));
                        self.end(context);
                    }
                }
            }
            // The test session is back
            Event::SessionStarted { .. } | Event::Closed => *self = Self::default(),
            _ => {}
        }
    }
}

script!(Rivals);
