//! Shows what a script can know about the game: it logs every event, and its commands print the
//! state right now.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example inspector`, and copy
//! `target\release\examples\inspector.dll` to `scripts\inspector\inspector.dll` in the game's
//! folder.

use krp_script_hook_sdk::{Context, Event, Lap, Result, Script, Telemetry, Vec3, script};

const COMMANDS: [(&str, &str); 7] = [
    ("karts", "Lists the karts"),
    ("kart", "[race number]: shows the state of a kart"),
    ("session", "Shows the session"),
    ("standings", "Shows the standings and laps"),
    ("players", "Lists the players and drivers"),
    ("track", "Shows the track and where the kart is on it"),
    ("telemetry", "Shows what telemetry has come so far"),
];

#[derive(Default)]
struct Inspector {
    /// How often telemetry has come since the kart went on the track
    count: u32,
    last: Telemetry,
    top_speed: f32,
}

/// Minutes, seconds and milliseconds.
fn time(milliseconds: i32) -> String {
    let seconds = milliseconds / 1000;
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    format!("{minutes}:{seconds:02}.{:03}", milliseconds % 1000)
}

fn lap(lap: &Lap) -> String {
    let [first, second] = lap.splits.map(time);
    let note = if lap.is_valid { "" } else { ", invalid" };
    format!(
        "lap {}: {} (splits {first} and {second}, {:.1} m/s at the speed trap{note})",
        lap.lap,
        time(lap.time),
        lap.speed
    )
}

fn point(point: Vec3) -> String {
    format!("({:.2}, {:.2}, {:.2})", point.x, point.y, point.z)
}

impl Inspector {
    fn kart(context: &Context, arguments: &[String]) -> Option<String> {
        let number = match arguments.first() {
            Some(number) => number.parse().ok()?,
            None => context.player_kart()?.number,
        };
        let state = context.kart_state(number)?;
        let surfaces = state.wheels.map(|wheel| wheel.surface);
        Some(format!(
            "{number} at {}, heading {:.1}, {:.2} m/s, steering {:.2}, throttle {:.2}, \
             brake {:.2}, {:.0} rpm, gear {}, fuel {:.3} l, water {:.1} °C, on {surfaces:?}",
            point(state.pose.position),
            state.pose.heading(),
            state.speed,
            state.steering,
            state.throttle,
            state.brake,
            state.rpm,
            state.gear,
            state.fuel,
            state.water_temperature,
        ))
    }

    fn track(context: &Context) -> Option<Vec<String>> {
        let track = context.track()?;
        let line = context.centre_line();
        let length: f32 = line.iter().map(|segment| segment.length).sum();
        let mut lines = vec![
            format!("{track:?}"),
            format!("{} segments, together {length:.2} m", line.len()),
        ];
        let state = context
            .player_kart()
            .and_then(|kart| context.kart_state(kart.number));
        if let Some(state) = state {
            let position = state.pose.position;
            lines.push(format!("{:?}", context.ground(position)?));
            let place = context.track_position(position)?;
            let pose = context.track_pose(place)?;
            lines.push(format!(
                "{place:?}, which is {} heading {:.1}",
                point(pose.position),
                pose.heading()
            ));
        }
        Some(lines)
    }
}

impl Script for Inspector {
    fn load(context: &mut Context) -> Result<Self> {
        for (name, help) in COMMANDS {
            context.register_command(name, help)?;
        }
        Ok(Self::default())
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        let log = context.log();
        match event {
            Event::Entered => *self = Self::default(),
            Event::Lap(done) => return log.info(format!("{} did {}", done.number, lap(done))),
            _ => {}
        }
        log.info(format!("{event:?}"));
    }

    fn telemetry(&mut self, _context: &mut Context, telemetry: &Telemetry) {
        self.count += 1;
        self.last = *telemetry;
        self.top_speed = self.top_speed.max(telemetry.state.speed);
    }

    fn command(&mut self, context: &mut Context, name: &str, arguments: &[String]) {
        let log = context.log();
        let lines = match name {
            "karts" => context
                .karts()
                .iter()
                .map(|kart| format!("{kart:?}"))
                .collect(),
            "kart" => Self::kart(context, arguments).into_iter().collect(),
            "session" => {
                let mut lines = vec![format!(
                    "screen {}, paused: {}, alone: {}",
                    context.screen(),
                    context.is_paused(),
                    context.is_alone()
                )];
                lines.extend(context.session().map(|session| format!("{session:?}")));
                lines
            }
            "standings" => context
                .standings()
                .iter()
                .flat_map(|standing| {
                    let laps = context.laps(standing.number);
                    std::iter::once(format!("{standing:?}"))
                        .chain(laps.iter().map(|done| format!("  {}", lap(done))))
                        .collect::<Vec<_>>()
                })
                .collect(),
            "players" => {
                let players = context.players();
                let drivers = context.drivers();
                players
                    .iter()
                    .map(|player| format!("{player:?}"))
                    .chain(drivers.iter().map(|driver| format!("{driver:?}")))
                    .collect()
            }
            "track" => Self::track(context).unwrap_or_default(),
            _ => vec![format!(
                "{} times in {:.2} s, {:.1} % of the lap done, top speed {:.2} m/s",
                self.count,
                self.last.time,
                self.last.lap_position * 100.0,
                self.top_speed
            )],
        };
        if lines.is_empty() {
            log.info("nothing to show here");
        }
        for line in lines {
            log.info(line);
        }
    }
}

script!(Inspector);
