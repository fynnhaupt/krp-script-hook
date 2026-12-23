//! A panel for the player's kart, open with F1: more power, grip and gravity, driving through walls
//! and other karts, a repair, and a place to come back to. All of it goes back when the script stops.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example tuning`, and copy
//! `target\release\examples\tuning.dll` to `scripts\tuning\tuning.dll` in the game's folder.

use krp_script_hook_sdk::{
    Context, Hotkey, KartValue, Key, Panel, Pose, Result, Script, Vec3, WorldValue, script,
};

struct Tuning {
    panel: Panel,
    is_open: bool,
    power: f32,
    grip: f32,
    gravity: f32,
    has_walls: bool,
    has_karts: bool,
    /// Where the kart was, with its speed
    saved: Option<(Pose, Vec3)>,
}

/// What the player wants from the panel in this frame.
#[derive(Default)]
struct Wishes {
    power: bool,
    grip: bool,
    gravity: bool,
    walls: bool,
    karts: bool,
    repair: bool,
    save: bool,
    back: bool,
}

impl Tuning {
    fn fulfil(&mut self, context: &mut Context, wishes: &Wishes) -> Result<()> {
        let Some(kart) = context.player_kart().map(|kart| kart.number) else {
            return Ok(());
        };
        if wishes.power {
            context.set_kart_value(kart, KartValue::POWER, self.power)?;
        }
        if wishes.grip {
            context.set_kart_value(kart, KartValue::FRONT_GRIP, self.grip)?;
            context.set_kart_value(kart, KartValue::REAR_GRIP, self.grip)?;
        }
        if wishes.gravity {
            context.hold_world_value(WorldValue::GRAVITY, self.gravity)?;
        }
        if wishes.walls {
            let walls = f32::from(u8::from(self.has_walls));
            context.set_kart_value(kart, KartValue::WALLS, walls)?;
        }
        if wishes.karts {
            let karts = f32::from(u8::from(self.has_karts));
            context.set_kart_value(kart, KartValue::KARTS, karts)?;
        }
        if wishes.repair
            && let Some(state) = context.kart_state(kart)
        {
            let pose = state.pose;
            let above = pose.position + Vec3::new(0.0, 1.0, 0.0);
            context.reset_kart(kart, above, pose.heading())?;
        }
        if wishes.save {
            self.saved = context
                .kart_state(kart)
                .map(|state| (state.pose, state.velocity));
        }
        if wishes.back
            && let Some((pose, velocity)) = self.saved
        {
            context.move_kart(kart, &pose)?;
            context.set_velocity(kart, velocity)?;
        }
        Ok(())
    }
}

impl Script for Tuning {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F1)?;
        Ok(Self {
            panel: Panel::new("Tuning"),
            is_open: false,
            power: 1.0,
            grip: 1.0,
            gravity: 9.81,
            has_walls: true,
            has_karts: true,
            saved: None,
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
        let mut wishes = Wishes::default();
        let shown = self.panel.show(context, |ui| {
            wishes.power = ui.slider("Power", &mut self.power, 0.0..=5.0);
            wishes.grip = ui.slider("Grip", &mut self.grip, 0.1..=3.0);
            wishes.gravity = ui.slider("Gravity", &mut self.gravity, 0.0..=20.0);
            wishes.walls = ui.checkbox("Walls", &mut self.has_walls);
            wishes.karts = ui.checkbox("Other karts", &mut self.has_karts);
            wishes.repair = ui.button("Repair");
            ui.space();
            wishes.save = ui.button("Remember this place");
            wishes.back = ui.button("Back to it");
        });
        self.is_open = shown.unwrap_or_else(|error| {
            context
                .log()
                .warning(format!("the panel can't open: {error}"));
            false
        });
        if let Err(error) = self.fulfil(context, &wishes) {
            context.log().warning(error.to_string());
        }
    }
}

script!(Tuning);
