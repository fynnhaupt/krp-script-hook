//! The script that the tests of the hook load: it misbehaves on command. All commands but
//! `shared` start with the script's name, so that several copies can run at once.

use krp_script_hook_sdk::{Context, Event, Result, Script, Telemetry, script};

struct TestScript {
    frames: u32,
}

#[expect(unconditional_recursion, reason = "the test wants the overflow")]
fn overflow(depth: usize) -> usize {
    let filler = std::hint::black_box([depth; 64]);
    overflow(depth + 1) + filler[depth % 64]
}

/// Overflows inside a call to the hook, unless the hook takes care.
#[expect(unconditional_recursion, reason = "the test wants the overflow")]
fn recurse(context: &mut Context) {
    // Keeps the number of levels, and so of lines in the log, small
    std::hint::black_box([0_u8; 4096]);
    context.log().info("deeper");
    let _ = context.register_command("deeper", "");
    recurse(context);
    std::hint::black_box(context);
}

impl Script for TestScript {
    fn load(context: &mut Context) -> Result<Self> {
        let name = context.name();
        for command in ["say", "frames", "panic", "fault", "overflow", "recurse"] {
            context.register_command(&format!("{name}-{command}"), "For the tests")?;
        }
        if let Err(error) = context.register_command("shared", "The first script gets it") {
            context.log().warning(format!("shared: {error}"));
        }
        Ok(Self { frames: 0 })
    }

    fn frame(&mut self, _context: &mut Context) {
        self.frames += 1;
    }

    fn command(&mut self, context: &mut Context, name: &str, arguments: &[String]) {
        let log = context.log();
        match name.rsplit('-').next() {
            Some("say") => log.info(arguments.join("|")),
            Some("frames") => log.info(format!("{} frames", self.frames)),
            Some("panic") => panic!("on command"),
            // SAFETY: none; the test wants the fault.
            Some("fault") => unsafe { std::hint::black_box(8 as *mut u8).write_volatile(1) },
            Some("overflow") => log.info(overflow(0).to_string()),
            Some("recurse") => recurse(context),
            _ => log.info("shared was called"),
        }
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        context.log().info(format!("{event:?}"));
    }

    fn telemetry(&mut self, context: &mut Context, telemetry: &Telemetry) {
        context.log().info(format!("{:.2} s", telemetry.time));
    }

    fn unload(&mut self, context: &mut Context) {
        context.log().info("goodbye");
    }
}

script!(TestScript);
