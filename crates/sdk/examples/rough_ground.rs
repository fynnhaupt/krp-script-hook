//! Lets a wheel with force feedback shake on kerbs, grass and sand, which the game itself hardly
//! does. Ctrl+Shift+F8 asks for a button of the wheel, which then switches it on and off.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example rough_ground`, and copy
//! `target\release\examples\rough_ground.dll` to `scripts\rough_ground\rough_ground.dll` in the
//! game's folder.

use std::fs;

use krp_script_hook_sdk::{
    Color, Context, ControllerInput, Hotkey, InputKind, KartState, Key, Result, Script, Surface,
    script,
};

const PICK: Hotkey = Hotkey {
    ctrl: true,
    shift: true,
    ..Hotkey::new(Key::F8)
};
/// Where the script keeps the button, in its folder.
const FILE: &str = "button.txt";
/// The strongest it gets, out of 10. Within half a wave the force can change by 8.
const STRENGTH: f32 = 4.0;
/// The speed at which it is that strong, in metres per second.
const FULL_SPEED: f32 = 15.0;
/// In seconds.
const HALF_WAVE: f32 = 0.04;
const NOTE_TIME: f32 = 4.0;

struct RoughGround {
    is_on: bool,
    is_picking: bool,
    button: Option<ControllerInput>,
    /// Since the last wave began
    time: f32,
    note: String,
    note_time: f32,
}

impl RoughGround {
    fn tell(&mut self, note: String) {
        self.note = note;
        self.note_time = NOTE_TIME;
    }

    fn set_button(&mut self, context: &mut Context, button: ControllerInput) -> Result<()> {
        // The old one stays if another script has the new one
        context.register_controller_hotkey(&button)?;
        if let Some(old) = self.button.replace(button)
            && old != button
        {
            context.release_controller_hotkey(&old);
        }
        Ok(())
    }

    fn pick(&mut self, context: &mut Context) {
        let mut pressed = context.pressed_inputs().into_iter();
        let Some(button) = pressed.find(|input| input.kind == InputKind::BUTTON) else {
            return;
        };
        self.is_picking = false;
        let name = context.input_name(&button);
        let result = self.set_button(context, button);
        self.tell(match result {
            Ok(()) => format!("{name} switches the shaking on and off"),
            Err(error) => format!("{name}: {error}"),
        });
        if self.button == Some(button)
            && let Err(error) = fs::write(context.folder().join(FILE), button.to_string())
        {
            context.log().warning(error.to_string());
        }
    }
}

/// From 0 to 1: more with more wheels on rough ground, and with more speed.
fn roughness(kart: &KartState) -> f32 {
    let is_rough = |surface| matches!(surface, Surface::KERB | Surface::GRASS | Surface::SAND);
    let rough = kart
        .wheels
        .iter()
        .filter(|wheel| wheel.on_ground && is_rough(wheel.surface));
    rough.count() as f32 / 4.0 * (kart.speed / FULL_SPEED).min(1.0)
}

impl Script for RoughGround {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(PICK)?;
        let mut script = Self {
            is_on: true,
            is_picking: false,
            button: None,
            time: 0.0,
            note: String::new(),
            note_time: 0.0,
        };
        if let Ok(text) = fs::read_to_string(context.folder().join(FILE)) {
            let result = text
                .parse()
                .and_then(|button| script.set_button(context, button));
            if let Err(error) = result {
                context.log().warning(error.to_string());
            }
        }
        Ok(script)
    }

    fn hotkey(&mut self, _context: &mut Context, _hotkey: Hotkey) {
        self.is_picking = !self.is_picking;
        self.note_time = 0.0;
    }

    fn controller_hotkey(&mut self, _context: &mut Context, _input: &ControllerInput) {
        // The press that picked the button comes here too if it was the button before
        self.is_on = !self.is_on;
        self.tell(format!("Shaking {}", if self.is_on { "on" } else { "off" }));
    }

    fn frame(&mut self, context: &mut Context) {
        if self.is_picking {
            self.pick(context);
        }
        let text = if self.is_picking {
            "Press a button of your wheel"
        } else if self.note_time > 0.0 {
            self.note_time -= context.elapsed();
            self.note.as_str()
        } else {
            ""
        };
        context.draw().text((40.0, 100.0), 40.0, Color::WHITE, text);

        self.time = (self.time + context.elapsed()) % (2.0 * HALF_WAVE);
        let kart = context
            .player_kart()
            .and_then(|kart| context.kart_state(kart.number));
        if let Some(kart) = kart.filter(|_| self.is_on) {
            let side = if self.time < HALF_WAVE { 1.0 } else { -1.0 };
            // Counts for this frame only, so nothing has to be switched off
            let result = context.add_force_feedback(side * STRENGTH * roughness(&kart));
            if let Err(error) = result {
                context.log().warning(error.to_string());
            }
        }
    }
}

script!(RoughGround);
