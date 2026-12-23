//! The places on the track that a race needs: the stalls in the pit and on the grid, and the
//! checkpoints. Both events of the game have them; see `docs/research/sessions.md`, "Event struct".

use krp_script_hook_sdk::{Checkpoint, Pose, TrackPosition, Vec3};

use crate::bytes::{float, vector};
use crate::game;
use crate::results::Side;
use crate::track::World;

/// In the event: how many of each there are. The list follows.
const PIT: usize = 0x478;
const GRID: usize = 0x128C;
const CHECKPOINTS: usize = 0x20A0;
/// The game has room for this many of each
const MOST: i32 = 50;
const STALL_SIZE: usize = 72;
const CHECKPOINT_SIZE: usize = 40;
/// In the event: the finish line, two splits and the speed trap
const LINES: usize = 0x394;
const LINE_SIZE: usize = 36;

/// Both ends of a line across the track, the left one first. The game leaves their heights at 0.
pub type Ends = [Vec3; 2];

fn ends(line: &[u8]) -> Ends {
    [vector(line, 0xC), vector(line, 0x18)]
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
fn height(world: World, along: f32, beside: f32) -> f32 {
    let at = |beside| world.pose(TrackPosition { along, beside });
    at(beside)
        .or_else(|| at(0.0))
        .map_or(0.0, |pose| pose.position.y)
}

impl Side {
    /// A list of the event, by the place of its count.
    ///
    /// # Safety
    /// Only in a hooked game.
    unsafe fn list<const SIZE: usize>(&self, count: usize) -> impl Iterator<Item = [u8; SIZE]> {
        let first = self.event + count + 4;
        // SAFETY: static data.
        let count = unsafe { game::read::<i32>(self.event + count) }.clamp(0, MOST);
        // SAFETY: static data, with room for the most.
        (0..count as usize).map(move |index| unsafe { game::read(first + SIZE * index) })
    }

    /// # Safety
    /// Only in a hooked game.
    pub unsafe fn pit(&self) -> impl Iterator<Item = Stall> {
        // SAFETY: guaranteed by the caller.
        unsafe { self.list::<STALL_SIZE>(PIT) }.map(|stall| Stall::decode(&stall))
    }

    /// # Safety
    /// Only in a hooked game.
    pub unsafe fn grid(&self) -> impl Iterator<Item = Stall> {
        // SAFETY: guaranteed by the caller.
        unsafe { self.list::<STALL_SIZE>(GRID) }.map(|stall| Stall::decode(&stall))
    }

    /// The finish line, both splits and the speed trap. The client's event has only the first.
    ///
    /// # Safety
    /// Only in a hooked game.
    pub unsafe fn lines(&self) -> [Ends; 4] {
        // SAFETY: static data.
        [0, 1, 2, 3].map(|index| unsafe {
            ends(&game::read::<[u8; LINE_SIZE]>(
                self.event + LINES + LINE_SIZE * index,
            ))
        })
    }

    /// Where the checkpoints are, and their penalties in seconds. Only the server's event has them.
    ///
    /// # Safety
    /// Only in a hooked game.
    pub unsafe fn checkpoint_lines(&self) -> impl Iterator<Item = (Ends, f32)> {
        // SAFETY: guaranteed by the caller.
        unsafe { self.list::<CHECKPOINT_SIZE>(CHECKPOINTS) }
            .map(|line| (ends(&line), float(&line, 0x24)))
    }

    /// The checkpoints, which only the server's event has.
    ///
    /// # Safety
    /// Only in a hooked game that has opened an event, with the world that has its track.
    pub unsafe fn checkpoints(&self, world: World) -> impl Iterator<Item = Checkpoint> {
        // SAFETY: guaranteed by the caller.
        unsafe { self.list::<CHECKPOINT_SIZE>(CHECKPOINTS) }
            .map(move |line| checkpoint(&line, |along, beside| height(world, along, beside)))
    }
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
}
