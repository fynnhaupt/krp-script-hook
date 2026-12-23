//! A server script that lets marshals judge a race and keep order from the chat, and keeps bans for
//! good: the game's own list of the banned is gone when the server ends.
//!
//! | In the chat | Does |
//! | --- | --- |
//! | `/penalty 7 5` | Gives driver 7 a penalty of 5 seconds |
//! | `/last 7` | Puts driver 7 to the last place, before he has completed a lap |
//! | `/ban 7` | Bans driver 7 for good |
//! | `/mute 7` | Nobody can read what driver 7 writes any more |
//! | `/unmute 7` | Ends that |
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

use krp_script_hook_sdk::server::{Argument, Command, CommandCall, Context, Event, Player, Script};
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

/// Who drives with this race number.
fn driver(context: &Context, number: i32) -> Result<Player> {
    context
        .player_with_number(number)
        .ok_or_else(|| Error::new("No driver has this race number"))
}

impl Marshal {
    fn is_marshal(&self, player: &Player) -> bool {
        self.marshals
            .iter()
            .any(|guid| player.guid == guid.as_str())
    }

    fn is_banned(&self, player: &Player) -> bool {
        self.banned.iter().any(|guid| player.guid == guid.as_str())
    }

    fn ban(&mut self, context: &mut Context, number: i32) -> Result<()> {
        let player = driver(context, number)?;
        context.ban(player.id)?;
        if player.guid.is_empty() {
            return Err(Error::new("Banned only until the server ends: no GUID"));
        }
        self.banned.push(player.guid.to_string());
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.banned_file)
            .and_then(|mut file| writeln!(file, "{}", player.guid))
            .map_err(|error| Error::new(format!("Banned only until the server ends: {error}")))
    }
}

impl Script for Marshal {
    fn load(context: &mut Context) -> Result<Self> {
        let driver = || Argument::number("driver");
        for command in [
            Command::new("penalty", "Gives a driver a time penalty, for marshals")
                .with(driver())
                .with(Argument::number("seconds")),
            Command::new("last", "Puts a driver to the last place, for marshals").with(driver()),
            Command::new("ban", "Bans a driver for good, for marshals").with(driver()),
            Command::new("mute", "Keeps a driver quiet, for marshals").with(driver()),
            Command::new("unmute", "Lets a driver write again, for marshals").with(driver()),
        ] {
            context.register_command(&command)?;
        }
        let folder = context.folder();
        let banned_file = folder.join("banned.txt");
        Ok(Self {
            marshals: lines(&folder.join("marshals.txt")),
            banned: lines(&banned_file),
            banned_file,
        })
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        if let Event::PlayerJoined(player) = event
            && self.is_banned(player)
            && let Err(error) = context.ban(player.id)
        {
            context.log().warning(error.to_string());
        }
    }

    fn command(&mut self, context: &mut Context, call: &CommandCall) -> Result<()> {
        if !self.is_marshal(&call.player) {
            return Err(Error::new("Only for marshals"));
        }
        let number = call.number("driver")?;
        match call.name.as_str() {
            "penalty" => {
                let seconds = u32::try_from(call.number("seconds")?)
                    .map_err(|_| Error::new("A penalty can't take time away"))?;
                context.give_penalty(number, Offence::CUTTING, seconds)?;
            }
            "last" => context.drop_to_last(number, Offence::JUMP_START)?,
            "ban" => self.ban(context, number)?,
            "mute" => context.mute(driver(context, number)?.id)?,
            "unmute" => context.unmute(driver(context, number)?.id)?,
            _ => return Ok(()),
        }
        // A marshal can ban himself
        if context.player(call.player.id).is_none() {
            return Ok(());
        }
        context.send_chat_to(call.player.id, "Done.")
    }
}

server_script!(Marshal);
