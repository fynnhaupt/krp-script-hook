//! A server script that goes on to the next track after each final. The restart would crash the game
//! of everybody who drives or watches live. So it asks for the pit first, and waits until nobody is
//! on the track. The server can't tell whether a spectator watches: whoever may still do so after 40
//! seconds is kicked, and can join again on the new track.
//!
//! The tracks are in `tracks.txt` in the script's folder, one per line: the name of the track's
//! folder and, after a space, that of the layout if it isn't the main one. A track that the server
//! doesn't have is an error when the script starts. One that can't follow the current track is
//! left out, see `Context::restart_event`.
//!
//! The whole change has to happen before the final starts again. So leave `raceover_length` in
//! `server.ini` at its 3 minutes or more: with 1, a watcher can be kicked and the track still stay.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example server_track_rotation`,
//! and copy `target\release\examples\server_track_rotation.dll` to
//! `scripts\server_track_rotation\server_track_rotation.dll` in the server's folder, the one with
//! its `server.ini`.

use std::fs;

use krp_script_hook_sdk::server::{Context, Event, EventPlan, Script, Track};
use krp_script_hook_sdk::{Error, Result, SessionKind, SessionState, server_script};

/// How long everybody must have been in the pit, in seconds. The server hears a bit late of a kart
/// that drives out.
const EMPTY: f32 = 5.0;
/// Time between two requests to go to the pit, in seconds
const REMIND: f32 = 20.0;
/// How long a player may watch after the last kart has left the track, in seconds
const WATCH: f32 = 40.0;

/// A change of the track that is due.
#[derive(Default)]
struct Change {
    until_reminder: f32,
    /// How long nobody has driven
    undriven_for: f32,
    /// How long nobody has driven or watched
    empty_for: f32,
}

struct Rotation {
    tracks: Vec<Track>,
    /// Where in the list the server is: a track can be in it twice
    at: usize,
    change: Option<Change>,
}

fn is_same(one: &Track, id: &str, layout: &str) -> bool {
    one.id.eq_ignore_ascii_case(id) && one.layout.eq_ignore_ascii_case(layout)
}

impl Rotation {
    /// The places in the list after the current track, the next one first. All of them if the
    /// current track isn't in the list.
    fn next(&self, context: &Context) -> Vec<usize> {
        let Some(now) = context.track() else {
            return vec![];
        };
        let is_now = |index: &usize| is_same(&self.tracks[*index], &now.id, &now.layout);
        let count = self.tracks.len();
        let at = Some(self.at)
            .filter(is_now)
            .or_else(|| (0..count).find(is_now));
        let first = at.map_or(0, |at| at + 1);
        (first..first + count)
            .map(|index| index % count)
            .filter(|index| !is_now(index))
            .collect()
    }

    /// Goes to the next track that can follow the current one.
    fn go_on(&mut self, context: &mut Context) {
        for index in self.next(context) {
            let track = self.tracks[index];
            let plan = EventPlan::new().with_track(&track.id, &track.layout);
            match context.restart_event(&plan) {
                Ok(()) => {
                    self.at = index;
                    self.change = None;
                    return;
                }
                Err(error) => context.log().warning(error.to_string()),
            }
        }
    }
}

fn say(context: &mut Context, text: &str) {
    if let Err(error) = context.send_chat(text) {
        context.log().warning(error.to_string());
    }
}

impl Script for Rotation {
    fn load(context: &mut Context) -> Result<Self> {
        let file = context.folder().join("tracks.txt");
        let list = fs::read_to_string(&file)
            .map_err(|error| Error::new(format!("{}: {error}", file.display())))?;
        let installed = context.tracks();
        let mut tracks = vec![];
        for line in list.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let (id, layout) = line.split_once(' ').unwrap_or((line, ""));
            let track = installed
                .iter()
                .find(|track| is_same(track, id, layout.trim()))
                .ok_or_else(|| Error::new(format!("the server has no track {line:?}")))?;
            tracks.push(*track);
        }
        if tracks.is_empty() {
            return Err(Error::new("tracks.txt has no tracks"));
        }
        Ok(Self {
            tracks,
            at: 0,
            change: None,
        })
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        match event {
            Event::SessionState(SessionState::OVER | SessionState::COMPLETED)
                if self.change.is_none()
                    && context
                        .session()
                        .is_some_and(|session| session.kind == SessionKind::FINAL) =>
            {
                if !self.next(context).is_empty() {
                    self.change = Some(Change::default());
                }
            }
            // Somebody else has done it, or wants to drive the final again
            Event::EventStarted
            | Event::SessionStarted {
                kind: SessionKind::FINAL,
                ..
            } => self.change = None,
            _ => {}
        }
    }

    fn frame(&mut self, context: &mut Context) {
        let elapsed = context.elapsed();
        let Some(change) = &mut self.change else {
            return;
        };
        change.until_reminder -= elapsed;
        if change.until_reminder <= 0.0 {
            change.until_reminder = REMIND;
            say(
                context,
                "The track changes. Please go to the pit, and don't watch live.",
            );
        }
        let players = context.players();
        if players.iter().any(|player| player.on_track) {
            change.undriven_for = 0.0;
            change.empty_for = 0.0;
            return;
        }
        change.undriven_for += elapsed;
        if players.iter().any(|player| player.may_watch) {
            change.empty_for = 0.0;
            if change.undriven_for >= WATCH {
                change.undriven_for = 0.0;
                say(
                    context,
                    "Who may be watching is removed now. Join again on the new track!",
                );
                for player in players.iter().filter(|player| player.may_watch) {
                    if let Err(error) = context.kick(player.id) {
                        context.log().warning(error.to_string());
                    }
                }
            }
            return;
        }
        change.empty_for += elapsed;
        if change.empty_for >= EMPTY {
            // If it doesn't work, for example for somebody who has just driven out, it waits again
            change.empty_for = 0.0;
            self.go_on(context);
        }
    }
}

server_script!(Rotation);
