//! The track of the event: its ground and centre line, which the engine knows, and the places on it
//! that the race needs; see `docs/research/track-files.md` and `sessions.md`, "Event struct".

use krp_script_hook_host::bytes::{float, vector};
use krp_script_hook_host::game;
use krp_script_hook_host::results::SERVER;
use krp_script_hook_host::track::World;
use krp_script_hook_sdk::server::Checkpoint;
use krp_script_hook_sdk::{EventKind, Ground, Pose, Segment, TrackPosition, Vec3};

use crate::sessions;

/// In the event: how many of each there are. The list follows.
const PIT: usize = 0x478;
const GRID: usize = 0x128C;
const CHECKPOINTS: usize = 0x20A0;
/// The game has room for this many of each
const MOST: i32 = 50;
const STALL_SIZE: usize = 72;
const CHECKPOINT_SIZE: usize = 40;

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

/// A list of the event, by the place of its count.
fn list<const SIZE: usize>(count: usize) -> impl Iterator<Item = [u8; SIZE]> {
    let first = SERVER.event + count + 4;
    let count = if world().is_some() {
        // SAFETY: static data.
        unsafe { game::read::<i32>(SERVER.event + count) }.clamp(0, MOST)
    } else {
        0
    };
    // SAFETY: static data, with room for the most.
    (0..count as usize).map(move |index| unsafe { game::read(first + SIZE * index) })
}

/// A place for a kart that stands, in the pit or on the grid.
pub struct Stall {
    pub middle: Vec3,
    /// Where its kart looks
    pub ahead: Vec3,
}

impl Stall {
    fn decode(stall: &[u8]) -> Self {
        let corner = |index: usize| vector(stall, 0xC + 0xC * index);
        let sum = (1..4).fold(corner(0), |sum, index| sum + corner(index));
        Self {
            middle: sum * 0.25,
            ahead: vector(stall, 0x3C),
        }
    }

    pub fn pose(&self) -> Pose {
        let Vec3 { x, z, .. } = self.ahead;
        Pose::upright(self.middle, x.atan2(z).to_degrees())
    }

    /// How far ahead and to the side a point is, in metres and regardless of its height.
    pub fn seen_from(&self, point: Vec3) -> (f32, f32) {
        let (x, z) = (point.x - self.middle.x, point.z - self.middle.z);
        let Vec3 { x: dx, z: dz, .. } = self.ahead;
        (x * dx + z * dz, x * dz - z * dx)
    }
}

fn stalls(count: usize) -> impl Iterator<Item = Stall> {
    list::<STALL_SIZE>(count).map(|stall| Stall::decode(&stall))
}

pub fn pit() -> impl Iterator<Item = Stall> {
    stalls(PIT)
}

pub fn pit_stalls() -> Vec<Pose> {
    pit().map(|stall| stall.pose()).collect()
}

pub fn grid() -> Vec<Pose> {
    stalls(GRID).map(|stall| stall.pose()).collect()
}

/// The game leaves the height of both ends at 0, so `height` tells it for a place along the track
/// and beside it.
fn checkpoint(line: &[u8], height: impl Fn(f32, f32) -> f32) -> Checkpoint {
    let along = float(line, 0x0);
    let end = |beside: usize, point: usize| Vec3 {
        y: height(along, float(line, beside)),
        ..vector(line, point)
    };
    Checkpoint {
        left: end(0x4, 0xC),
        right: end(0x8, 0x18),
        along,
        penalty: (float(line, 0x24) * 1000.0).round() as i32,
    }
}

/// The height of the ground at a place along the track, or of the centre line if there is none.
fn height(along: f32, beside: f32) -> f32 {
    let at = |beside| track_pose(TrackPosition { along, beside });
    at(beside)
        .or_else(|| at(0.0))
        .map_or(0.0, |pose| pose.position.y)
}

pub fn checkpoints() -> Vec<Checkpoint> {
    list::<CHECKPOINT_SIZE>(CHECKPOINTS)
        .map(|line| checkpoint(&line, height))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stall 0 of the test track.
    #[test]
    fn a_point_is_seen_from_the_middle_of_a_stall() {
        let numbers: [f32; 18] = [
            5.0, 0.0, 0.0, -95.0, 0.0, -29.0, -95.0, 0.0, -31.0, -101.0, 0.0, -31.0, -101.0, 0.0,
            -29.0, 1.0, 0.0, 0.0,
        ];
        let stall = Stall::decode(&numbers.map(f32::to_le_bytes).concat());
        let pose = stall.pose();
        assert_eq!(pose.position, Vec3::new(-98.0, 0.0, -30.0));
        assert!((pose.heading() - 90.0).abs() < 1e-3);
        let (ahead, side) = stall.seen_from(Vec3::new(-93.5, 1.4, -28.8));
        assert!((ahead - 4.5).abs() < 1e-3 && (side + 1.2).abs() < 1e-3);
    }

    #[test]
    fn decodes_a_checkpoint() {
        let numbers: [f32; 10] = [120.5, -4.0, 5.0, 1.0, 0.0, 3.0, 4.0, 0.0, 6.0, 2.5];
        assert_eq!(
            checkpoint(&numbers.map(f32::to_le_bytes).concat(), |_, beside| 10.0
                + beside),
            Checkpoint {
                left: Vec3::new(1.0, 6.0, 3.0),
                right: Vec3::new(4.0, 15.0, 6.0),
                along: 120.5,
                penalty: 2500,
            }
        );
    }

    #[test]
    fn without_a_server_there_is_no_track() {
        assert!(centre_line().is_empty() && ground(Vec3::default()).is_none());
        assert!(pit_stalls().is_empty() && grid().is_empty() && checkpoints().is_empty());
    }
}
