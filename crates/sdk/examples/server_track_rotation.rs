//! A server script that goes on to the next track after each final. It asks the drivers to go to
//! the pit first and waits until nobody is on the track, as the restart would crash their game.
//!
//! The tracks are in `tracks.txt` in the script's folder, one per line: the name of the track's
//! folder and, after a space, that of the layout if it isn't the main one. A track that the server
//! doesn't have is an error when the script starts.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example server_track_rotation`,
//! and copy `target\release\examples\server_track_rotation.dll` to
//! `scripts\server_track_rotation\server_track_rotation.dll` in the server's folder, the one with
//! its `server.ini`.

use std::fs;

use krp_script_hook_sdk::server::{Context, Event, EventPlan, Script, Track};
use krp_script_hook_sdk::{Error, Result, SessionKind, SessionState, server_script};

/// How long the track must have been empty, in seconds. The server hears a bit late of a kart that
/// drives out.
const EMPTY: f32 = 5.0;
/// Time between two requests to leave the track, in seconds
const REMIND: f32 = 20.0;

/// A change of the track that is due.
struct Change {
    to: Track,
    empty_for: f32,
    until_reminder: f32,
}

struct Rotation {
    tracks: Vec<Track>,
    change: Option<Change>,
}

fn is_same(one: &Track, id: &str, layout: &str) -> bool {
    one.id.eq_ignore_ascii_case(id) && one.layout.eq_ignore_ascii_case(layout)
}

impl Rotation {
    /// The one after the current track, or the first if that isn't in the list.
    fn next(&self, context: &Context) -> Option<Track> {
        let now = context.track()?;
        let index = self
            .tracks
            .iter()
            .position(|track| is_same(track, &now.id, &now.layout));
        let next = index.map_or(0, |index| (index + 1) % self.tracks.len());
        self.tracks.get(next).copied()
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
                self.change = self.next(context).map(|to| Change {
                    to,
                    empty_for: 0.0,
                    until_reminder: 0.0,
                });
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
        let Some(change) = &mut self.change else {
            return;
        };
        let elapsed = context.elapsed();
        change.until_reminder -= elapsed;
        if change.until_reminder <= 0.0 {
            change.until_reminder = REMIND;
            // A message has at most 99 characters, and the name of a track may be long
            let name: String = change.to.name.chars().take(40).collect();
            let text = format!("Next track: {name}. Please go to the pit.");
            if let Err(error) = context.send_chat(&text) {
                context.log().warning(error.to_string());
            }
        }
        if context.players().iter().any(|player| player.on_track) {
            change.empty_for = 0.0;
            return;
        }
        change.empty_for += elapsed;
        if change.empty_for < EMPTY {
            return;
        }
        // If it doesn't work, for example for somebody who has just driven out, it waits again
        change.empty_for = 0.0;
        let plan = EventPlan::new().with_track(&change.to.id, &change.to.layout);
        match context.restart_event(&plan) {
            Ok(()) => self.change = None,
            Err(error) => context.log().warning(error.to_string()),
        }
    }
}

server_script!(Rotation);
