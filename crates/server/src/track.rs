//! The track of the event: its ground and centre line, which the engine knows, and the places on it
//! that the race needs; see `docs/research/track-files.md` and `sessions.md`, "Event struct".

use krp_script_hook_host::places::Stall;
use krp_script_hook_host::results::SERVER;
use krp_script_hook_host::track::World;
use krp_script_hook_sdk::{Checkpoint, EventKind, Ground, Pose, Segment, TrackPosition, Vec3};

use crate::sessions;

/// The world with the track of the event.
fn world() -> Option<World> {
    // SAFETY: the server has an event, so the game is hooked. This runs on the main thread.
    (sessions::event_kind() != EventKind::NONE).then(|| unsafe { World::server() })
}

pub fn centre_line() -> Vec<Segment> {
    world().map(World::centre_line).unwrap_or_default()
}

pub fn ground(below: Vec3) -> Option<Ground> {
    world()?.ground(below)
}

pub fn track_position(point: Vec3) -> Option<TrackPosition> {
    world()?.position(point)
}

pub fn track_pose(position: TrackPosition) -> Option<Pose> {
    world()?.pose(position)
}

/// The stalls in the pit.
pub fn pit() -> impl Iterator<Item = Stall> {
    // SAFETY: there is an event, so the game is hooked.
    world()
        .map(|_| unsafe { SERVER.pit() })
        .into_iter()
        .flatten()
}

pub fn pit_stalls() -> Vec<Pose> {
    pit().map(|stall| stall.pose()).collect()
}

pub fn grid() -> Vec<Pose> {
    if world().is_none() {
        return vec![];
    }
    // SAFETY: as above.
    let stalls = unsafe { SERVER.grid() };
    stalls.map(|stall| stall.pose()).collect()
}

pub fn checkpoints() -> Vec<Checkpoint> {
    let Some(world) = world() else { return vec![] };
    // SAFETY: as above.
    unsafe { SERVER.checkpoints(world) }.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_server_there_is_no_track() {
        assert!(centre_line().is_empty() && ground(Vec3::default()).is_none());
        assert!(pit_stalls().is_empty() && grid().is_empty() && checkpoints().is_empty());
    }
}
