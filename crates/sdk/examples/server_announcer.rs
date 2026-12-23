//! A server script that shows a text on the players' screens: a welcome, and each session that
//! starts. It logs who has seen it. It also shares the best lap of the session, so that those who join
//! later see it too. Players see all that if they run its counterpart, the script in `announcer.rs`,
//! which also says how to build and install both.

use std::collections::BTreeMap;

use krp_script_hook_sdk::Result;
use krp_script_hook_sdk::server::{Context, Event, Player, PlayerId, Script};
use krp_script_hook_sdk::{Lap, server_script};

struct ServerAnnouncer {
    /// The last text for each player who hasn't answered it yet
    unseen: BTreeMap<PlayerId, String>,
    /// Of the session, in milliseconds
    best_lap: Option<i32>,
}

impl ServerAnnouncer {
    fn share_best_lap(&mut self, context: &mut Context, lap: &Lap) {
        if !lap.is_valid || self.best_lap.is_some_and(|best| best <= lap.time) {
            return;
        }
        self.best_lap = Some(lap.time);
        let driver = context.player_with_number(lap.number);
        let name = driver.map_or(format!("#{}", lap.number), |driver| driver.name.to_string());
        let time = f64::from(lap.time) / 1000.0;
        let text = format!("Best lap: {name}, {time:.3} s");
        if let Err(error) = context.set_state("best lap", text.as_bytes()) {
            context.log().warning(error.to_string());
        }
    }
}

impl Script for ServerAnnouncer {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self {
            unseen: BTreeMap::new(),
            best_lap: None,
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
            Event::Lap(lap) => self.share_best_lap(context, lap),
            Event::SessionStarted { kind, .. } => {
                self.best_lap = None;
                context.clear_state("best lap");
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
