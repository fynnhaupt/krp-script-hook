//! A server script that greets every player and answers `/best` with the player's best lap in this
//! session, so that only the player sees it.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example server_greeter`, and copy
//! `target\release\examples\server_greeter.dll` to `scripts\server_greeter\server_greeter.dll` in
//! the server's folder, the one with its `server.ini`.

use krp_script_hook_sdk::Result;
use krp_script_hook_sdk::server::{Context, Event, Script};
use krp_script_hook_sdk::server_script;

struct Greeter;

fn best_lap(context: &Context, number: i32) -> String {
    let standing = context
        .standings()
        .into_iter()
        .find(|standing| standing.number == number && standing.best_lap > 0);
    match standing {
        Some(standing) => {
            let (minutes, rest) = (standing.best_lap / 60_000, standing.best_lap % 60_000);
            format!(
                "Your best lap: {minutes}:{:02}.{:03}, place {}",
                rest / 1000,
                rest % 1000,
                standing.position
            )
        }
        None => "You have no lap in this session yet.".to_owned(),
    }
}

impl Script for Greeter {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self)
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        let sent = match event {
            Event::PlayerJoined(player) => {
                // A message has at most 99 characters, and a name up to 31
                let text = format!("Welcome, {}! Write /best for your best lap.", player.name);
                context.send_chat_to(player.id, &text)
            }
            // Not `!best`: the player's game keeps what starts with `!` for itself
            Event::Chat(chat) if chat.text == "/best" => {
                let answer = best_lap(context, chat.player.number);
                context.send_chat_to(chat.player.id, &answer)
            }
            _ => Ok(()),
        };
        // Such as when the player has left in the meantime
        if let Err(error) = sent {
            context.log().warning(error.to_string());
        }
    }
}

server_script!(Greeter);
