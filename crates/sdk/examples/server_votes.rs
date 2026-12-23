//! A server script that lets the players decide with `/again` whether the session starts once more, and
//! stops the game's own polls that would remove somebody.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example server_votes`, and copy
//! `target\release\examples\server_votes.dll` to `scripts\server_votes\server_votes.dll` in the
//! server's folder, the one with its `server.ini`.

use krp_script_hook_sdk::server::{Command, CommandCall, Context, Event, Order, Poll, Script};
use krp_script_hook_sdk::{Error, Result, SessionKind, server_script};

/// How long the players can vote, in seconds
const LENGTH: u32 = 30;
/// The place of "Yes" among the answers
const YES: usize = 0;

/// The sessions that `start_session` can start
const AGAIN: [SessionKind; 5] = [
    SessionKind::PRACTICE,
    SessionKind::QUALIFYING,
    SessionKind::WARMUP,
    SessionKind::PREFINAL,
    SessionKind::FINAL,
];

struct Votes {
    /// The session that the poll is about
    session: SessionKind,
}

impl Votes {
    fn act(&self, context: &mut Context, event: &Event) -> Result<()> {
        match event {
            // Another session may have begun meanwhile
            Event::PollEnded(result)
                if result.winner() == Some(YES)
                    && context.session().map(|session| session.kind) == Some(self.session) =>
            {
                context.start_session(self.session)
            }
            Event::GamePollStarted {
                player,
                order: Order::Kick(other) | Order::Ban(other),
            } => {
                context.stop_game_poll()?;
                let (player, other) = (&player.name, &other.name);
                context
                    .log()
                    .info(format!("{player} wanted a vote to remove {other}"));
                context.send_chat("Players aren't removed by vote here.")
            }
            _ => Ok(()),
        }
    }
}

impl Script for Votes {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_command(&Command::new("again", "Votes on starting the session anew"))?;
        Ok(Self {
            session: SessionKind::WAITING,
        })
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        if let Err(error) = self.act(context, event) {
            context.log().warning(error.to_string());
        }
    }

    fn command(&mut self, context: &mut Context, _call: &CommandCall) -> Result<()> {
        let session = context
            .session()
            .ok_or_else(|| Error::new("No session runs"))?;
        if !AGAIN.contains(&session.kind) {
            return Err(Error::new("This session can't be started again"));
        }
        let poll = Poll::new("Start this session once more?", LENGTH)
            .with("Yes")
            .with("No");
        context.start_poll(&poll)?;
        self.session = session.kind;
        Ok(())
    }
}

server_script!(Votes);
