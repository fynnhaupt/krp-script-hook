//! The smallest useful server script: it logs when the server starts and stops, and once per
//! minute how long it has been running.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example server_hello`, and copy
//! `target\release\examples\server_hello.dll` to `scripts\server_hello\server_hello.dll` in the
//! server's folder, the one with its `server.ini`.

use krp_script_hook_sdk::Result;
use krp_script_hook_sdk::server::{Context, Script};
use krp_script_hook_sdk::server_script;

struct ServerHello {
    /// In seconds
    uptime: f32,
    minutes: u32,
}

impl Script for ServerHello {
    fn load(context: &mut Context) -> Result<Self> {
        context.log().info("Hello from the server!");
        Ok(Self {
            uptime: 0.0,
            minutes: 0,
        })
    }

    fn frame(&mut self, context: &mut Context) {
        self.uptime += context.elapsed();
        if self.uptime >= 60.0 {
            self.uptime -= 60.0;
            self.minutes += 1;
            let minutes = self.minutes;
            context.log().info(format!("running for {minutes} min"));
        }
    }

    fn unload(&mut self, context: &mut Context) {
        context.log().info("Goodbye from the server!");
    }
}

server_script!(ServerHello);
