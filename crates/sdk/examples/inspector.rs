//! Shows what a script can know about the game: it logs every event, and Ctrl+F1 opens a panel
//! whose buttons write the state right now into the log.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example inspector`, and copy
//! `target\release\examples\inspector.dll` to `scripts\inspector\inspector.dll` in the game's
//! folder.

use krp_script_hook_sdk::{
    Context, Event, Hotkey, Key, Lap, Panel, Result, Script, Telemetry, Vec3, script,
};

/// What the panel's buttons show.
#[derive(Clone, Copy)]
enum Question {
    Karts,
    Kart,
    Build,
    Contacts,
    Session,
    Standings,
    Players,
    Track,
    Event,
    Player,
    Installed,
    Telemetry,
}

const BUTTONS: [(&str, Question); 12] = [
    ("Karts", Question::Karts),
    ("The player's kart", Question::Kart),
    ("What the kart is built for, and its parts", Question::Build),
    ("What the karts touch", Question::Contacts),
    ("Session", Question::Session),
    ("Standings and laps", Question::Standings),
    ("Players and drivers", Question::Players),
    ("Track, and where the kart is", Question::Track),
    ("Rules, flags and lights", Question::Event),
    ("What the player has chosen", Question::Player),
    ("What is installed", Question::Installed),
    ("Telemetry so far", Question::Telemetry),
];

struct Inspector {
    panel: Panel,
    is_open: bool,
    telemetry: Collected,
}

/// The telemetry since the kart went on the track.
#[derive(Default)]
struct Collected {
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
    fn kart(context: &Context) -> Option<Vec<String>> {
        let number = context.player_kart()?.number;
        let state = context.kart_state(number)?;
        let surfaces = state.wheels.map(|wheel| wheel.surface);
        let mut lines = vec![format!(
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
        )];
        lines.extend(state.wheels.iter().map(|wheel| {
            let [inside, middle, outside] = wheel.tread_temperature;
            format!(
                "  tyre at {inside:.0}, {middle:.0} and {outside:.0} °C, {:.0} kPa, camber {:.1}°, \
                 {:.0} N",
                wheel.pressure, wheel.camber, wheel.load
            )
        }));
        Some(lines)
    }

    fn build(context: &Context) -> Option<Vec<String>> {
        let number = context.player_kart()?.number;
        let mut lines = vec![format!("{:?}", context.kart_info(number)?)];
        let curve = context.torque_curve(number);
        let strongest = curve.iter().max_by(|a, b| a.torque.total_cmp(&b.torque));
        lines.extend(strongest.map(|point| format!("most torque: {point:?}")));
        lines.extend(context.bodywork_parts(number).iter().map(|part| {
            format!(
                "{} at {}, damage {}, came off: {}",
                part.name,
                point(part.pose.position),
                part.damage,
                part.came_off
            )
        }));
        Some(lines)
    }

    fn track(context: &Context) -> Option<Vec<String>> {
        let track = context.track()?;
        let line = context.centre_line();
        let length: f32 = line.iter().map(|segment| segment.length).sum();
        let mut lines = vec![
            format!("{track:?}"),
            format!("{} segments, together {length:.2} m", line.len()),
            format!(
                "{} points of the racing line, {} stalls in the pit, {} checkpoints",
                context.racing_line().len(),
                context.pit_stalls().len(),
                context.checkpoints().len()
            ),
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

    fn event(context: &Context) -> Vec<String> {
        let mut lines: Vec<_> = context
            .rules()
            .iter()
            .map(|rules| format!("{rules:?}"))
            .collect();
        lines.push(format!(
            "{:?}, pit light {:?}",
            context.start_lights(),
            context.pit_light()
        ));
        lines.extend(context.drivers().iter().map(|driver| {
            let number = driver.number;
            format!(
                "{number}: {:?}, in the lap for {}, finished: {}",
                context.flags(number),
                context.lap_time(number).map_or("-".into(), time),
                context.has_finished(number)
            )
        }));
        lines
    }

    fn installed(context: &Context) -> Vec<String> {
        let mut lines = vec![];
        for kart in context.installed_karts() {
            let categories = kart.categories.iter().filter(|name| !name.is_empty());
            let categories: Vec<_> = categories.map(|name| &**name).collect();
            lines.push(format!("kart {}: {} {categories:?}", kart.id, kart.name));
        }
        for track in context.installed_tracks() {
            let (id, layout, name) = (track.id, track.layout, track.name);
            lines.push(format!(
                "track {id} {layout}: {name}, {:.0} m",
                track.length
            ));
        }
        for bodywork in context.installed_bodyworks() {
            lines.push(format!("bodywork {}: {}", bodywork.id, bodywork.name));
        }
        for helmet in context.installed_helmets() {
            lines.push(format!("helmet {}: {}", helmet.id, helmet.name));
        }
        for paint in context.installed_paints() {
            let (kind, owner) = (paint.kind, paint.owner);
            lines.push(format!("paint {} of {kind:?} {owner}", paint.id));
        }
        lines
    }

    fn answer(&self, context: &Context, question: Question) {
        let log = context.log();
        let lines = match question {
            Question::Karts => context
                .karts()
                .iter()
                .map(|kart| format!("{kart:?}"))
                .collect(),
            Question::Kart => Self::kart(context).unwrap_or_default(),
            Question::Build => Self::build(context).unwrap_or_default(),
            Question::Contacts => context
                .karts()
                .iter()
                .flat_map(|kart| context.contacts(kart.number))
                .map(|contact| format!("{contact:?}"))
                .collect(),
            Question::Session => {
                let mut lines = vec![format!(
                    "screen {}, paused: {}, alone: {}",
                    context.screen(),
                    context.is_paused(),
                    context.is_alone()
                )];
                lines.extend(context.session().map(|session| format!("{session:?}")));
                lines
            }
            Question::Standings => context
                .standings()
                .iter()
                .flat_map(|standing| {
                    let laps = context.laps(standing.number);
                    std::iter::once(format!("{standing:?}"))
                        .chain(laps.iter().map(|done| format!("  {}", lap(done))))
                        .collect::<Vec<_>>()
                })
                .collect(),
            Question::Players => {
                let players = context.players();
                let drivers = context.drivers();
                players
                    .iter()
                    .map(|player| format!("{player:?}"))
                    .chain(drivers.iter().map(|driver| format!("{driver:?}")))
                    .collect()
            }
            Question::Track => Self::track(context).unwrap_or_default(),
            Question::Event => Self::event(context),
            Question::Player => vec![format!("{:?}", context.settings())],
            Question::Installed => Self::installed(context),
            Question::Telemetry => vec![format!(
                "{} times in {:.2} s, {:.1} % of the lap done, top speed {:.2} m/s",
                self.telemetry.count,
                self.telemetry.last.time,
                self.telemetry.last.lap_position * 100.0,
                self.telemetry.top_speed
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

impl Script for Inspector {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Hotkey {
            ctrl: true,
            ..Hotkey::new(Key::F1)
        })?;
        Ok(Self {
            panel: Panel::new("Write into the log"),
            is_open: false,
            telemetry: Collected::default(),
        })
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        self.is_open = !self.is_open;
        if !self.is_open {
            self.panel.close(context);
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if !self.is_open {
            return;
        }
        let mut clicked = None;
        let shown = self.panel.show(context, |ui| {
            for (name, question) in BUTTONS {
                if ui.button(name) {
                    clicked = Some(question);
                }
            }
        });
        self.is_open = shown.unwrap_or_else(|error| {
            context
                .log()
                .warning(format!("the panel can't open: {error}"));
            false
        });
        if let Some(question) = clicked {
            self.answer(context, question);
        }
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        let log = context.log();
        match event {
            Event::Entered => self.telemetry = Collected::default(),
            Event::Lap(done) => return log.info(format!("{} did {}", done.number, lap(done))),
            _ => {}
        }
        log.info(format!("{event:?}"));
    }

    fn telemetry(&mut self, _context: &mut Context, telemetry: &Telemetry) {
        let collected = &mut self.telemetry;
        collected.count += 1;
        collected.last = *telemetry;
        collected.top_speed = collected.top_speed.max(telemetry.state.speed);
    }
}

script!(Inspector);
