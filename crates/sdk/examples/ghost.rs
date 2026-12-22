//! Race against yourself: F3 starts to record the player's kart, F3 again lets a see-through ghost
//! repeat what was recorded, over and over, and a third F3 removes it.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example ghost`, and copy
//! `target\release\examples\ghost.dll` to `scripts\ghost\ghost.dll` in the game's folder.

use krp_script_hook_sdk::{
    Color, Context, Event, Ghost, GhostPose, Hotkey, Key, Result, Script, Vec3, script,
};

const OPACITY: f32 = 0.4;

/// A pose and when it was, in seconds since the first one.
type Moment = (f32, GhostPose);

#[derive(Default)]
enum Step {
    #[default]
    Off,
    Recording(Vec<Moment>),
    Repeating {
        moments: Vec<Moment>,
        ghost: Ghost,
        time: f32,
    },
}

#[derive(Default)]
struct Rival {
    step: Step,
}

fn repeat(context: &mut Context, moments: Vec<Moment>) -> Result<Step> {
    let look = context
        .player_kart()
        .and_then(|kart| context.kart_look(kart.number));
    let (Some(look), false) = (look, moments.is_empty()) else {
        return Ok(Step::Off);
    };
    let mut ghost = context.create_ghost(&look)?;
    ghost.set_opacity(OPACITY);
    Ok(Step::Repeating {
        moments,
        ghost,
        time: 0.0,
    })
}

impl Script for Rival {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F3)?;
        Ok(Self::default())
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        let next = match std::mem::take(&mut self.step) {
            Step::Off => Ok(Step::Recording(vec![])),
            Step::Recording(moments) => repeat(context, moments),
            Step::Repeating { .. } => Ok(Step::Off),
        };
        match next {
            Ok(step) => self.step = step,
            Err(error) => context.log().warning(error.to_string()),
        }
    }

    fn event(&mut self, _context: &mut Context, event: &Event) {
        // The ghost is gone with the event
        if matches!(event, Event::Closed) {
            self.step = Step::Off;
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if context.is_paused() {
            return;
        }
        match &mut self.step {
            Step::Off => {}
            Step::Recording(moments) => {
                let state = context
                    .player_kart()
                    .and_then(|kart| context.kart_state(kart.number));
                if let Some(state) = state {
                    let time = moments
                        .last()
                        .map_or(0.0, |(time, _)| time + context.elapsed());
                    moments.push((time, GhostPose::from(&state)));
                }
            }
            Step::Repeating {
                moments,
                ghost,
                time,
            } => {
                *time += context.elapsed();
                if moments.last().is_none_or(|(end, _)| *time > *end) {
                    *time = 0.0;
                }
                let index = moments.partition_point(|(moment, _)| *moment < *time);
                if let Some((_, pose)) = moments.get(index) {
                    ghost.place(pose);
                    let above = pose.pose.position + Vec3::new(0.0, 1.3, 0.0);
                    context
                        .draw_in_world()
                        .through_walls()
                        .text(above, 0.3, Color::WHITE, "You");
                }
            }
        }
    }
}

script!(Rival);
