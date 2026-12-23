//! A server script that shows a text on the players' screens: a welcome, and each session that
//! starts. It logs who has seen it. Players see it if they run its counterpart, the script in
//! `announcer.rs`, which also says how to build and install both.

use std::collections::BTreeMap;

use krp_script_hook_sdk::Result;
use krp_script_hook_sdk::server::{Context, Event, Player, PlayerId, Script};
use krp_script_hook_sdk::server_script;

struct ServerAnnouncer {
    /// The last text for each player who hasn't answered it yet
    unseen: BTreeMap<PlayerId, String>,
}

impl Script for ServerAnnouncer {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self {
            unseen: BTreeMap::new(),
        })
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        match event {
            Event::CounterpartStarted(player) => {
                let text = format!("Welcome, {}!", player.name);
                if let Err(error) = context.send_message_to(player.id, "show", text.as_bytes()) {
                    context.log().warning(error.to_string());
                }
                self.unseen.insert(player.id, text);
            }
            Event::CounterpartStopped(player) => {
                self.unseen.remove(&player.id);
            }
            Event::SessionStarted { kind, .. } => {
                let text = format!("{kind:?} has started");
                // Fails if nobody runs the counterpart, which is fine
                let _ = context.send_message("show", text.as_bytes());
                for player in context.players() {
                    if context.runs_counterpart(player.id) {
                        self.unseen.insert(player.id, text.clone());
                    }
                }
            }
            _ => {}
        }
    }

    fn message(&mut self, context: &mut Context, player: &Player, name: &str, data: &[u8]) {
        if name != "seen" {
            return;
        }
        // A changed game can send anything and as often as it likes, which mustn't fill the log
        if self
            .unseen
            .get(&player.id)
            .is_some_and(|text| text.as_bytes() == data)
            && let Some(text) = self.unseen.remove(&player.id)
        {
            let (name, number) = (&player.name, player.number);
            context
                .log()
                .info(format!("{name} (#{number}) has seen {text:?}"));
        }
    }
}

server_script!(ServerAnnouncer);
