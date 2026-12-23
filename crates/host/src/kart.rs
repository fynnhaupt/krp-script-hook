//! The state of a kart as the game lays it out: what the engine tells of a vehicle, what the slots
//! of a client hold, and what the entries of the server hold. See `docs/research/vehicle.md`, "The
//! 512 struct".

use krp_script_hook_sdk::{KartState, Pose, Surface, Vec3, Wheel};

use crate::bytes;

pub const BLOCK_SIZE: usize = 5716;

/// The state of a vehicle as the game lays it out.
pub struct Block(pub [u8; BLOCK_SIZE]);

impl Block {
    fn int(&self, offset: usize) -> i32 {
        bytes::int(&self.0, offset)
    }

    fn float(&self, offset: usize) -> f32 {
        bytes::float(&self.0, offset)
    }

    fn vector(&self, offset: usize) -> Vec3 {
        bytes::vector(&self.0, offset)
    }

    fn pose(&self, offset: usize) -> Pose {
        bytes::pose(&self.0, offset)
    }

    fn wheel(&self, index: usize) -> Wheel {
        let wheel = 0xF4 + 188 * index;
        Wheel {
            on_ground: self.int(wheel) != 0,
            surface: Surface(self.int(wheel + 0x4)),
            wetness: self.float(wheel + 0x8),
            load: self.float(wheel + 0xC),
            contact: self.vector(wheel + 0x10),
            normal: self.vector(wheel + 0x1C),
            pose: self.pose(wheel + 0x28),
            slip_ratio: self.float(wheel + 0x74),
            slip_angle: self.float(wheel + 0x78),
            angular_speed: self.float(wheel + 0x8C),
            radius: self.float(wheel + 0x94),
            wear: [0xAC, 0xB0, 0xB4].map(|zone| self.float(wheel + zone)),
        }
    }

    /// Nothing if the kart isn't on the track.
    pub fn decode(&self) -> Option<KartState> {
        (self.int(0x14) != 0).then(|| KartState {
            pose: self.pose(0x18),
            velocity: self.vector(0x64),
            speed: self.float(0x70),
            angular_velocity: self.vector(0x74),
            acceleration: self.vector(0x80),
            steering: self.float(0x58),
            throttle: self.float(0x8C),
            brake: self.float(0x90),
            front_brake: self.float(0x94),
            clutch: self.float(0x98),
            rpm: self.float(0xA4) * 60.0,
            gear: self.int(0xB8),
            is_stalled: self.int(0xA8) != 0,
            is_tucked: self.int(0x1364) != 0,
            fuel: self.float(0xC0),
            cylinder_temperature: self.float(0xC4),
            engine_temperature: self.float(0xC8),
            water_temperature: self.float(0xCC),
            engine_damage: self.float(0x148C),
            distance: self.float(0x139C),
            time: self.int(0x13A4),
            wheels: [0, 1, 2, 3].map(|index| self.wheel(index)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_empty_off_the_track() {
        assert!(Block([0; BLOCK_SIZE]).decode().is_none());
    }

    #[test]
    fn decodes_a_block() {
        let mut block = Block([0; BLOCK_SIZE]);
        let mut put = |offset: usize, bytes: [u8; 4]| {
            block.0[offset..offset + 4].copy_from_slice(&bytes);
        };
        put(0x14, 1_i32.to_le_bytes());
        // The rows of a kart that faces +x, at (1, 2, 3)
        let rows = [
            [0.0, 0.0, 1.0, 1.0],
            [0.0, 1.0, 0.0, 2.0],
            [-1.0, 0.0, 0.0, 3.0_f32],
        ];
        for (index, value) in rows.iter().flatten().enumerate() {
            put(0x18 + 4 * index, value.to_le_bytes());
        }
        put(0xA4, 100_f32.to_le_bytes());
        put(0xB8, 3_i32.to_le_bytes());
        // The surface under the last wheel
        put(0xF4 + 3 * 188 + 4, 6_i32.to_le_bytes());
        let state = block.decode().unwrap();
        assert_eq!(state.pose.position, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(state.pose.heading(), 90.0);
        assert_eq!((state.rpm, state.gear), (6000.0, 3));
        assert_eq!(state.wheels.map(|wheel| wheel.surface.0), [0, 0, 0, 6]);
    }
}
