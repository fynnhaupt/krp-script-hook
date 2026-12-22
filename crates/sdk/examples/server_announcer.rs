//! A server script that shows a text on the players' screens: a welcome, and each session that
//! starts. It logs who has seen it. Players see it if they run its counterpart, the script in
//! `announcer.rs`, which also says how to build and install both.

use krp_script_hook_sdk::Result;
use krp_script_hook_sdk::server::{Context, Event, Player, Script};
use krp_script_hook_sdk::server_script;

struct ServerAnnouncer;

impl Script for ServerAnnouncer {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self)
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        match event {
            Event::CounterpartStarted(player) => {
                let text = format!("Welcome, {}!", player.name);
                if let Err(error) = context.send_message_to(player.id, "show", text.as_bytes()) {
                    context.log().warning(error.to_string());
                }
            }
            Event::SessionStarted { kind, .. } => {
                let text = format!("{kind:?} has started");
                // Fails if nobody runs the counterpart, which is fine
                let _ = context.send_message("show", text.as_bytes());
            }
            _ => {}
        }
    }

    fn message(&mut self, context: &mut Context, player: &Player, name: &str, data: &[u8]) {
        if name == "seen" {
            let text = String::from_utf8_lossy(data);
            let (name, number) = (&player.name, player.number);
            context
                .log()
                .info(format!("{name} (#{number}) has seen {text:?}"));
        }
    }
}

server_script!(ServerAnnouncer);
