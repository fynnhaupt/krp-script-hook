//! Controllers and the force on the wheel: single questions, and a watch that logs what is pressed.

use krp_script_hook_sdk::{Context, Control, ControllerInput, Result};

#[derive(Default)]
pub struct Pads {
    /// Logs what goes down, and the force of each frame
    is_watching: bool,
    /// The force to add in every frame, and after how many frames it changes its sign, or never
    force: Option<(f32, u32)>,
    frames: u32,
}

impl Pads {
    pub fn frame(&mut self, context: &mut Context) {
        if let Some((force, period)) = self.force {
            self.frames += 1;
            let is_back = period > 0 && self.frames / period % 2 == 1;
            if let Err(error) = context.add_force_feedback(if is_back { -force } else { force }) {
                context.log().error(error.to_string());
                self.force = None;
            }
        }
        if self.is_watching {
            let log = context.log();
            for input in context.pressed_inputs() {
                log.info(format!("pressed {input}: {}", context.input_name(&input)));
            }
            if let Some(feedback) = context.force_feedback() {
                log.info(format!("{feedback:?}"));
            }
        }
    }

    /// A word for the function, then its arguments. An input is one in quotes.
    pub fn answer(&mut self, context: &mut Context, arguments: &[String]) -> Option<String> {
        let word = |index: usize| arguments.get(index + 1).map(String::as_str);
        let number = |index: usize| word(index)?.parse::<f32>().ok();
        let input = || word(0)?.parse::<ControllerInput>().ok();
        let done = |result: Result<()>| {
            Some(result.map_or_else(|error| format!("ERROR {error}"), |()| "ok".into()))
        };
        match arguments.first()?.as_str() {
            "list" => Some(format!("{:?}", context.controllers())),
            "value" => Some(context.controller_value(&input()?).to_string()),
            "button" => Some(format!("{:?}", context.controller_button(&input()?))),
            "name" => Some(context.input_name(&input()?)),
            "bound" => {
                let inputs = context.control_inputs(Control(number(0)? as i32));
                Some(format!("{inputs:?}"))
            }
            "hotkey" => done(context.register_controller_hotkey(&input()?)),
            "unhotkey" => {
                context.release_controller_hotkey(&input()?);
                done(Ok(()))
            }
            "watch" => {
                self.is_watching = number(0)? != 0.0;
                done(Ok(()))
            }
            // force amount [frames until it turns around]
            "force" => {
                self.force = number(0).map(|force| (force, number(1).unwrap_or(0.0) as u32));
                done(Ok(()))
            }
            "feel" => Some(format!("{:?}", context.force_feedback())),
            _ => None,
        }
    }
}
