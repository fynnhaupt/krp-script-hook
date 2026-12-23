//! F8 puts a cone on the driver's helmet and a blinking lamp behind the seat, and takes them off
//! again. Ctrl+F8 puts a marshal who waves his flag where the kart stands.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example mascot`, and copy
//! `target\release\examples\mascot.dll` to `scripts\mascot\mascot.dll` in the game's folder.

use krp_script_hook_sdk::{
    Color, Context, Event, Hotkey, Key, Lamp, LampLight, Mount, Pose, Result, Script, Vec3,
    WorldObject, script,
};

/// Behind the seat, seen from the kart
const LAMP: Vec3 = Vec3::new(0.0, 0.9, -0.7);
const ORANGE: Color = Color::rgb(1.0, 0.5, 0.0);
/// In seconds
const WAVE: f32 = 1.5;

/// What the kart carries
struct Load {
    kart: i32,
    _cone: WorldObject,
    ball: WorldObject,
    lamp: Lamp,
}

#[derive(Default)]
struct Mascot {
    load: Option<Load>,
    marshals: Vec<WorldObject>,
    seconds: f32,
}

fn load_up(context: &mut Context, kart: i32) -> Result<Load> {
    let mut cone = context.load_model(r"misc\objs\cone.edf", &Pose::default())?;
    let on_top = Pose::upright(Vec3::new(0.0, 0.23, 0.0), 0.0);
    cone.attach(kart, Mount::HELMET, &on_top)?;
    let mut ball = context.create_ball(Vec3::default(), 0.08, ORANGE)?;
    ball.attach(kart, Mount::CHASSIS, &Pose::upright(LAMP, 0.0))?;
    let lamp = context.create_lamp(&LampLight {
        color: Color::BLACK,
        radius: 1.0,
        ..LampLight::default()
    })?;
    Ok(Load {
        kart,
        _cone: cone,
        ball,
        lamp,
    })
}

fn call_marshal(context: &mut Context, kart: i32) -> Result<Option<WorldObject>> {
    let Some(state) = context.kart_state(kart) else {
        return Ok(None);
    };
    let mut marshal = context.load_model(r"misc\marshals\flagman_right.edf", &state.pose)?;
    marshal.load_animation(r"misc\marshals\flagman_right.anm")?;
    Ok(Some(marshal))
}

impl Script for Mascot {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F8)?;
        context.register_hotkey(Hotkey {
            ctrl: true,
            ..Hotkey::new(Key::F8)
        })?;
        Ok(Self::default())
    }

    fn hotkey(&mut self, context: &mut Context, hotkey: Hotkey) {
        let Some(kart) = context.player_kart().map(|kart| kart.number) else {
            return;
        };
        let result = if hotkey.ctrl {
            call_marshal(context, kart).map(|marshal| self.marshals.extend(marshal))
        } else if self.load.take().is_some() {
            Ok(())
        } else {
            load_up(context, kart).map(|load| self.load = Some(load))
        };
        if let Err(error) = result {
            context.log().warning(error.to_string());
        }
    }

    fn frame(&mut self, context: &mut Context) {
        self.seconds += context.elapsed();
        for marshal in &mut self.marshals {
            if let Err(error) = marshal.set_animation("waving", self.seconds / WAVE % 1.0) {
                context.log().warning(error.to_string());
            }
        }
        let is_lit = self.seconds % 1.0 < 0.5;
        if let Some(load) = &mut self.load {
            load.ball.set_opacity(if is_lit { 1.0 } else { 0.3 });
            // Not on the track, so there is nothing to light
            let position = context
                .kart_state(load.kart)
                .map(|state| state.pose.point(LAMP));
            let color = match position {
                Some(_) if is_lit => ORANGE,
                _ => Color::BLACK,
            };
            load.lamp.set(&LampLight {
                position: position.unwrap_or_default(),
                color,
                radius: 1.0,
                ..LampLight::default()
            });
        }
    }

    fn event(&mut self, _context: &mut Context, event: &Event) {
        // The kart is gone, and the next track has other places
        if matches!(event, Event::Closed) {
            self.load = None;
            self.marshals.clear();
        }
    }
}

script!(Mascot);
