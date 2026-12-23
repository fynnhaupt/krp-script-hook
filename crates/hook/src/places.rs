//! The places and lines of the track that a dashboard draws; see `docs/research/track-files.md`.
//! Addresses are RVAs for `release14`.

use krp_script_hook_host::results::{CLIENT, SERVER};
use krp_script_hook_host::track::World;
use krp_script_hook_sdk::{Checkpoint, Pose, TrackPosition, Vec3};

use crate::{game, state};

/// The handle of the track's best line, which stays when the line is freed.
const BEST_LINE: usize = 0x8F1690;
/// The engine's lines, by their handles from 1. Those that are freed are null.
const LINES: usize = 0x96C4E0;
const LINE_COUNT: i32 = 100;

/// The line of a track without a recorded one is its centre line.
fn is_recorded(line: &[TrackPosition]) -> bool {
    line.iter().any(|point| point.beside != 0.0)
}

pub fn racing_line() -> Vec<TrackPosition> {
    #[repr(C)]
    struct Line {
        count: i32,
        points: *const TrackPosition,
    }
    if !state::is_open() {
        return vec![];
    }
    // SAFETY: static data, and the engine keeps a line in this form while its handle leads to it.
    let line = unsafe {
        let handle = game::read::<i32>(BEST_LINE);
        if !(1..=LINE_COUNT).contains(&handle) {
            return vec![];
        }
        let line = game::read::<*const Line>(LINES + 8 * (handle as usize - 1));
        let Some(line) = line.as_ref() else {
            return vec![];
        };
        match usize::try_from(line.count) {
            Ok(count) if !line.points.is_null() => std::slice::from_raw_parts(line.points, count),
            _ => return vec![],
        }
    };
    if is_recorded(line) {
        line.to_vec()
    } else {
        vec![]
    }
}

/// Puts a stall exactly on the ground: the game keeps only the heights of its corners.
fn on_ground(mut pose: Pose) -> Pose {
    let above = pose.position + Vec3::new(0.0, 1.0, 0.0);
    if let Some(ground) = state::ground(above) {
        pose.position.y = ground.position.y;
    }
    pose
}

pub fn pit_stalls() -> Vec<Pose> {
    if !state::has_sessions() {
        return vec![];
    }
    // SAFETY: an event is open, so the game is hooked.
    let stalls = unsafe { CLIENT.pit() };
    stalls.map(|stall| on_ground(stall.pose())).collect()
}

pub fn grid() -> Vec<Pose> {
    if !state::is_alone() {
        return vec![];
    }
    // SAFETY: as above.
    let stalls = unsafe { SERVER.grid() };
    stalls.map(|stall| on_ground(stall.pose())).collect()
}

pub fn checkpoints() -> Vec<Checkpoint> {
    if !state::is_alone() {
        return vec![];
    }
    // SAFETY: as above. The player's world has the same track.
    unsafe { SERVER.checkpoints(World::client()) }.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_centre_line_is_no_racing_line() {
        let point = |beside| TrackPosition { along: 0.5, beside };
        assert!(!is_recorded(&[]) && !is_recorded(&[point(0.0); 3]));
        assert!(is_recorded(&[point(0.0), point(-1.5)]));
    }

    #[test]
    fn without_an_event_there_are_no_places() {
        assert!(racing_line().is_empty() && pit_stalls().is_empty());
        assert!(grid().is_empty() && checkpoints().is_empty());
    }
}
