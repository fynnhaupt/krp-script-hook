//! Places on the track that push the kart: F4 lays a boost strip where the kart stands, along its
//! direction, F5 a soft area that brakes it, and Ctrl+F5 clears them all.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example boosts`, and copy
//! `target\release\examples\boosts.dll` to `scripts\boosts\boosts.dll` in the game's folder.

use krp_script_hook_sdk::{
    Color, Context, Event, Hotkey, Key, Pose, Result, Script, Telemetry, Vec3, script,
};

/// Across, up and along, in metres
const SIZE: Vec3 = Vec3::new(4.0, 2.0, 10.0);
/// In newtons: about three times the pull of a fast kart
const BOOST: f32 = 1500.0;
/// In newtons for each m/s
const DRAG: f32 = 150.0;

struct Area {
    pose: Pose,
    is_boost: bool,
}

impl Area {
    fn contains(&self, position: Vec3) -> bool {
        let away = position - self.pose.position;
        let is_within = |axis: Vec3, size: f32| {
            (away.x * axis.x + away.y * axis.y + away.z * axis.z).abs() < size / 2.0
        };
        is_within(self.pose.right, SIZE.x)
            && is_within(self.pose.up, SIZE.y)
            && is_within(self.pose.forward, SIZE.z)
    }

    fn force(&self, velocity: Vec3) -> Vec3 {
        if self.is_boost {
            self.pose.forward * BOOST
        } else {
            velocity * -DRAG
        }
    }
}

struct Boosts {
    areas: Vec<Area>,
    is_pushed: bool,
}

impl Boosts {
    fn push(&mut self, context: &mut Context) -> Result<()> {
        let Some(kart) = context.player_kart().map(|kart| kart.number) else {
            return Ok(());
        };
        let Some(state) = context.kart_state(kart) else {
            return Ok(());
        };
        let force = self
            .areas
            .iter()
            .filter(|area| area.contains(state.pose.position))
            .fold(Vec3::default(), |sum, area| {
                sum + area.force(state.velocity)
            });
        let is_pushed = force != Vec3::default();
        if is_pushed {
            context.hold_force(kart, force)?;
        } else if self.is_pushed {
            context.release_force(kart);
        }
        self.is_pushed = is_pushed;
        Ok(())
    }
}

impl Script for Boosts {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F4)?;
        context.register_hotkey(Key::F5)?;
        context.register_hotkey(Hotkey {
            ctrl: true,
            ..Hotkey::new(Key::F5)
        })?;
        Ok(Self {
            areas: vec![],
            is_pushed: false,
        })
    }

    fn hotkey(&mut self, context: &mut Context, hotkey: Hotkey) {
        if hotkey.ctrl {
            self.areas.clear();
        } else if let Some(state) = context
            .player_kart()
            .and_then(|kart| context.kart_state(kart.number))
        {
            self.areas.push(Area {
                pose: state.pose,
                is_boost: hotkey.key == Key::F4,
            });
        }
    }

    // Called 100 times per second whatever the frame rate, so that no strip is missed
    fn telemetry(&mut self, context: &mut Context, _telemetry: &Telemetry) {
        if let Err(error) = self.push(context) {
            context.log().warning(error.to_string());
        }
    }

    fn event(&mut self, _context: &mut Context, event: &Event) {
        // The next track has other places
        if matches!(event, Event::Closed) {
            self.areas.clear();
        }
    }

    fn frame(&mut self, context: &mut Context) {
        for area in &self.areas {
            let color = if area.is_boost {
                Color::GREEN
            } else {
                Color::RED
            };
            context
                .draw_in_world()
                .box_edges(&area.pose, SIZE, 0.05, color);
        }
    }
}

script!(Boosts);
