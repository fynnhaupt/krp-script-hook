//! A server script that lets marshals judge a race from the chat, and keeps bans for good: the
//! game's own list of the banned is gone when the server ends.
//!
//! | In the chat | Does |
//! | --- | --- |
//! | `/penalty 7 5` | Gives driver 7 a penalty of 5 seconds |
//! | `/last 7` | Puts driver 7 to the last place, before he has completed a lap |
//! | `/ban 7` | Bans driver 7 for good |
//!
//! Who is a marshal is in `marshals.txt` in the script's folder: one GUID per line, as in the
//! server's log. The banned are in `banned.txt` there, one GUID per line too.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example server_marshal`, and copy
//! `target\release\examples\server_marshal.dll` to `scripts\server_marshal\server_marshal.dll` in
//! the server's folder, the one with its `server.ini`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use krp_script_hook_sdk::server::{ChatMessage, Context, Event, Player, Script};
use krp_script_hook_sdk::{Error, Offence, Result, server_script};

struct Marshal {
    marshals: Vec<String>,
    banned: Vec<String>,
    banned_file: PathBuf,
}

/// The lines of a file, or none if it isn't there.
fn lines(file: &PathBuf) -> Vec<String> {
    let text = fs::read_to_string(file).unwrap_or_default();
    text.split_whitespace().map(str::to_owned).collect()
}

impl Marshal {
    fn is_banned(&self, player: &Player) -> bool {
        self.banned.iter().any(|guid| player.guid == guid.as_str())
    }

    fn ban(&mut self, context: &mut Context, number: i32) -> Result<()> {
        let Some(player) = context.player_with_number(number) else {
            return Err(Error::new("no driver has this race number"));
        };
        context.ban(player.id)?;
        if player.guid.is_empty() {
            return Err(Error::new("banned only until the server ends: no GUID"));
        }
        self.banned.push(player.guid.to_string());
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.banned_file)
            .and_then(|mut file| writeln!(file, "{}", player.guid))
            .map_err(|error| Error::new(format!("banned only until the server ends: {error}")))
    }

    fn obey(&mut self, context: &mut Context, chat: &ChatMessage) {
        let words: Vec<_> = chat.text.split_whitespace().collect();
        let result = match words[..] {
            ["/penalty", number, seconds] => match (number.parse(), seconds.parse()) {
                (Ok(number), Ok(seconds)) => {
                    context.give_penalty(number, Offence::CUTTING, seconds)
                }
                _ => Err(Error::new("write /penalty <number> <seconds>")),
            },
            ["/last", number] => match number.parse() {
                Ok(number) => context.drop_to_last(number, Offence::JUMP_START),
                Err(_) => Err(Error::new("write /last <number>")),
            },
            ["/ban", number] => match number.parse() {
                Ok(number) => self.ban(context, number),
                Err(_) => Err(Error::new("write /ban <number>")),
            },
            _ => return,
        };
        // A marshal can ban himself
        if context.player(chat.player.id).is_none() {
            return;
        }
        // The players' games show a penalty by themselves
        let answer = result.map_or_else(|error| error.to_string(), |()| "Done.".to_owned());
        let short: String = answer.chars().take(99).collect();
        if let Err(error) = context.send_chat_to(chat.player.id, &short) {
            context.log().warning(error.to_string());
        }
    }
}

impl Script for Marshal {
    fn load(context: &mut Context) -> Result<Self> {
        let folder = context.folder();
        let banned_file = folder.join("banned.txt");
        Ok(Self {
            marshals: lines(&folder.join("marshals.txt")),
            banned: lines(&banned_file),
            banned_file,
        })
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        match event {
            Event::PlayerJoined(player) if self.is_banned(player) => {
                if let Err(error) = context.ban(player.id) {
                    context.log().warning(error.to_string());
                }
            }
            Event::Chat(chat)
                if self
                    .marshals
                    .iter()
                    .any(|guid| chat.player.guid == guid.as_str()) =>
            {
                self.obey(context, chat);
            }
            _ => {}
        }
    }
}

server_script!(Marshal);
