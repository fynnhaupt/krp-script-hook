//! What a dashboard shows: single questions, a watch that logs each change, and round trips between
//! the pit and the track.

use krp_script_hook_sdk::Context;

#[derive(Default)]
pub struct Dash {
    /// The kart whose flags and lap are watched, and what they were last
    watched: Option<Watched>,
    trips: Option<Trips>,
}

struct Watched {
    number: i32,
    state: String,
    lap: Option<i32>,
}

struct Trips {
    left: u32,
    /// Frames between two ways
    wait: u32,
    waited: u32,
}

/// All but the lap time, which changes on every frame.
fn state(context: &Context, number: i32) -> String {
    let session = context.session().unwrap_or_default();
    format!(
        "{:?} {:?} {:?} {:?} {:?} finished: {}, in a lap: {}",
        session.kind,
        session.state,
        context.flags(number),
        context.start_lights(),
        context.pit_light(),
        context.has_finished(number),
        context.lap_time(number).is_some(),
    )
}

/// How many there are, then each.
fn list<T: std::fmt::Debug>(items: &[T]) -> Vec<String> {
    let lines = items.iter().map(|item| format!("{item:?}"));
    std::iter::once(items.len().to_string())
        .chain(lines)
        .collect()
}

impl Dash {
    pub fn answer(&mut self, context: &mut Context, arguments: &[String]) -> Option<Vec<String>> {
        let number = |index: usize| arguments.get(index)?.parse::<i32>().ok();
        Some(match arguments.first()?.as_str() {
            "watch" => {
                self.watched = number(1).map(|number| Watched {
                    number,
                    state: String::new(),
                    lap: None,
                });
                vec![]
            }
            "now" => {
                let number = number(1)?;
                let time = context.session().map(|session| session.time);
                let lap = context.lap_time(number);
                let state = state(context, number);
                vec![format!("{state}, lap {lap:?}, session {time:?}")]
            }
            "rules" => vec![format!("{:?}", context.rules())],
            "settings" => vec![format!("{:?}", context.settings())],
            "karts" => list(&context.installed_karts()),
            "tracks" => list(&context.installed_tracks()),
            "bodyworks" => list(&context.installed_bodyworks()),
            "helmets" => list(&context.installed_helmets()),
            "paints" => list(&context.installed_paints()),
            "line" => list(&context.racing_line()),
            "stalls" => list(&context.pit_stalls()),
            "grid" => list(&context.grid()),
            "checkpoints" => list(&context.checkpoints()),
            "out" => vec![format!("{:?}", context.drive_out())],
            "back" => vec![format!("{:?}", context.go_to_pit())],
            // trips count frames
            "trips" => {
                self.trips = Some(Trips {
                    left: number(1)? as u32,
                    wait: number(2)? as u32,
                    waited: 0,
                });
                vec![]
            }
            _ => return None,
        })
    }

    pub fn frame(&mut self, context: &mut Context) {
        if let Some(watched) = &mut self.watched {
            let now = state(context, watched.number);
            let lap = context.lap_time(watched.number);
            let is_new_lap = lap.is_some() && lap < watched.lap;
            if now != watched.state || is_new_lap {
                let before = watched.lap;
                let line = format!("{now}, lap {lap:?} after {before:?}");
                context.log().info(line);
            }
            watched.state = now;
            watched.lap = lap;
        }
        if let Some(trips) = &mut self.trips {
            trips.waited += 1;
            if trips.waited < trips.wait {
                return;
            }
            trips.waited = 0;
            let result = if context.screen() == "mtrack" {
                trips.left -= 1;
                context.go_to_pit()
            } else {
                context.drive_out()
            };
            let left = trips.left;
            context.log().info(format!("{left} left: {result:?}"));
            if left == 0 {
                self.trips = None;
            }
        }
    }
}
