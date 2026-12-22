//! The server script that the tests load. It does what the lines of the file `commands.txt` say,
//! which a test puts into its folder: misbehaving too. A line for `load` or `unload` waits in a
//! file of that name.

use std::fs;

use krp_script_hook_sdk::server::{Context, Script};
use krp_script_hook_sdk::{Error, Result, server_script};

struct TestScript {
    frames: u32,
    time: f32,
}

#[expect(unconditional_recursion, reason = "the test wants the overflow")]
fn overflow(depth: usize) -> usize {
    let filler = std::hint::black_box([depth; 64]);
    overflow(depth + 1) + filler[depth % 64]
}

/// Does what every callback can do.
fn misbehave(command: &str) {
    match command {
        "panic" => panic!("on command"),
        // SAFETY: none; the test wants the fault.
        "fault" => unsafe { std::hint::black_box(8 as *mut u8).write_volatile(1) },
        "overflow" => {
            overflow(0);
        }
        _ => {}
    }
}

/// Reads a file of commands and removes it.
fn take(context: &Context, file: &str) -> String {
    let file = context.folder().join(file);
    let commands = fs::read_to_string(&file).unwrap_or_default();
    let _ = fs::remove_file(file);
    commands
}

impl Script for TestScript {
    fn load(context: &mut Context) -> Result<Self> {
        match take(context, "load.txt").as_str() {
            "refuse" => return Err(Error::new("no, thanks")),
            command => misbehave(command),
        }
        Ok(Self {
            frames: 0,
            time: 0.0,
        })
    }

    fn frame(&mut self, context: &mut Context) {
        self.frames += 1;
        self.time += context.elapsed();
        for command in take(context, "commands.txt").lines() {
            let log = context.log();
            match command {
                "frames" => log.info(format!("{} frames, {:.1} s", self.frames, self.time)),
                "name" => log.warning(context.name()),
                command => misbehave(command),
            }
        }
    }

    fn unload(&mut self, context: &mut Context) {
        misbehave(&take(context, "unload.txt"));
        context.log().info("goodbye");
    }
}

server_script!(TestScript);
