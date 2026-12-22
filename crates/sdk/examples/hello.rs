//! The smallest useful script: a command that greets, and one that counts frames.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example hello`, and copy
//! `target\release\examples\hello.dll` to `scripts\hello\hello.dll` in the game's folder.

use krp_script_hook_sdk::{Context, Result, Script, script};

struct Hello {
    frames: u32,
    seconds: f32,
}

impl Script for Hello {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_command("hello", "[name]: says hello")?;
        context.register_command("fps", "Shows the frame rate since the last time")?;
        context
            .log()
            .info("Hello from a script! Try the commands hello and fps");
        Ok(Self {
            frames: 0,
            seconds: 0.0,
        })
    }

    fn frame(&mut self, context: &mut Context) {
        self.frames += 1;
        self.seconds += context.elapsed();
    }

    fn command(&mut self, context: &mut Context, name: &str, arguments: &[String]) {
        let log = context.log();
        if name == "hello" {
            let who = if arguments.is_empty() {
                "driver".to_owned()
            } else {
                arguments.join(" ")
            };
            log.info(format!("Hello {who}!"));
        } else {
            log.info(format!(
                "{:.0} frames per second",
                self.frames as f32 / self.seconds
            ));
            (self.frames, self.seconds) = (0, 0.0);
        }
    }
}

script!(Hello);
