//! A server script for the crowded first corner: when the lights of a race go out, everybody drives
//! through the others for 15 seconds, and hears and reads when that ends. The players need
//! krp-script-hook, but no script of their own.
//!
//! It works only if everybody has the hook: who hasn't could still be pushed. Then the karts stay
//! solid, and the script says so in the chat.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example server_ghost_start`, and
//! copy `target\release\examples\server_ghost_start.dll` to
//! `scripts\server_ghost_start\server_ghost_start.dll` in the server's folder, the one with its
//! `server.ini`.

use krp_script_hook_sdk::server::{Context, Event, ScreenText, Script, Tone};
use krp_script_hook_sdk::{Color, KartValue, Result, SessionState, server_script};

/// How long the karts are ghosts, in seconds.
const LENGTH: f32 = 15.0;
/// The last seconds have a tone each.
const COUNTDOWN: f32 = 3.0;

struct GhostStart {
    /// The seconds until the karts are solid again
    left: Option<f32>,
}

impl GhostStart {
    fn begin(&mut self, context: &mut Context) -> Result<()> {
        let players = context.players();
        let missing = players
            .iter()
            .find(|player| player.number > 0 && !context.can_act_on(player.id));
        if let Some(player) = missing {
            let name: String = player.name.chars().take(20).collect();
            return context.send_chat(&format!("No ghosts at the start: {name} has no hook."));
        }
        context.hold_kart_value(None, KartValue::KARTS, 0.0)?;
        self.left = Some(LENGTH);
        context.show_text(None, "ghosts", &ScreenText::new("Ghost start"))
    }

    fn end(&mut self, context: &mut Context) {
        self.left = None;
        context.release_kart_value(None, KartValue::KARTS);
        context.hide_text(None, "ghosts");
    }

    fn count(&mut self, context: &mut Context, before: f32) -> Result<()> {
        let left = before - context.elapsed();
        self.left = Some(left);
        // Once for each second
        if left.ceil() == before.ceil() || left > COUNTDOWN {
            return Ok(());
        }
        if left > 0.0 {
            let count = format!("Solid in {}", left.ceil());
            let text = ScreenText {
                color: Color::YELLOW,
                ..ScreenText::new(&count)
            };
            context.show_text(None, "ghosts", &text)?;
            return context.play_tone(None, &Tone::new(660.0, 0.15));
        }
        self.end(context);
        let text = ScreenText {
            color: Color::RED,
            seconds: Some(2.0),
            ..ScreenText::new("Karts are solid")
        };
        context.show_text(None, "solid", &text)?;
        context.play_tone(None, &Tone::new(990.0, 0.6))
    }
}

impl Script for GhostStart {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self { left: None })
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        let result = match event {
            Event::SessionState(SessionState::RUNNING)
                if context
                    .session()
                    .is_some_and(|session| session.kind.is_race()) =>
            {
                self.begin(context)
            }
            Event::SessionStarted { .. } | Event::EventStarted => {
                self.end(context);
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(error) = result {
            context.log().warning(error.to_string());
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if let Some(left) = self.left
            && let Err(error) = self.count(context, left)
        {
            context.log().warning(error.to_string());
        }
    }
}

server_script!(GhostStart);
