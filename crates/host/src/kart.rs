//! The state of a kart as the game lays it out: what the engine tells of a vehicle, what the slots
//! of a client hold, and what the entries of the server hold. See `docs/research/vehicle.md`, "The
//! 512 struct".

use krp_script_hook_sdk::{BodyworkPart, KartState, KartValue, Pose, Surface, Vec3, Wheel};

use crate::bytes;
use crate::weather::check_range;

pub const BLOCK_SIZE: usize = 5716;

/// For what only has steps, such as on and off.
pub fn check_whole(value: f32) -> Result<(), String> {
    if value == value.round() {
        Ok(())
    } else {
        Err(format!("{value} is not a whole number"))
    }
}

/// Fails if no kart can be held at this amount, or if the value is one that is only set once.
pub fn check_held(value: KartValue, amount: f32) -> Result<(), String> {
    let range = match value {
        KartValue::DRAG | KartValue::WHEEL_DRAG => 0.0..=100.0,
        KartValue::LIFT => -100.0..=100.0,
        KartValue::POWER | KartValue::FRONT_GRIP | KartValue::REAR_GRIP => 0.0..=20.0,
        KartValue::REV_LIMIT => 0.0..=30_000.0,
        KartValue::BALLAST => 0.0..=500.0,
        KartValue::FINAL_DRIVE => 1.0..=50.0,
        KartValue::CLUTCH_TORQUE => 0.0..=1000.0,
        KartValue::FRONT_STIFFNESS => 0.1..=5.0,
        KartValue::WALLS
        | KartValue::KARTS
        | KartValue::IGNITION
        | KartValue::FROZEN
        | KartValue::SLIPSTREAM => {
            check_range(amount, 0.0..=1.0)?;
            return check_whole(amount);
        }
        _ if KartValue::ALL.contains(&value) => return Err(format!("{value:?} can't be held")),
        _ => return Err(format!("there is no {value:?}")),
    };
    check_range(amount, range)
}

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
            camber: self.float(0x1438 + 20 * index),
            relative_load: self.float(wheel + 0x7C),
            dirt: [0x9C, 0xA0, 0xA4].map(|kind| self.float(wheel + kind)),
            // Only the vehicle itself has the others, see `Tyres`
            ..Wheel::default()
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
            ride_height: [0x1484, 0x1488].map(|end| self.float(end)),
            flex: [0xE4, 0xE8, 0xEC, 0xF0].map(|corner| self.float(corner)),
        })
    }

    /// The driver's eyes, as a fixed point of the kart. All zeros if the state doesn't have them.
    pub fn eyes(&self) -> Pose {
        self.pose(0x1324)
    }

    /// Where the kart has pointed in the last moments. All zeros if the state doesn't have it.
    pub fn heading(&self) -> Vec3 {
        self.vector(0x13A8)
    }

    /// The parts of the bodywork. Nothing if the kart isn't on the track.
    pub fn parts(&self) -> Option<Vec<BodyworkPart>> {
        const FIRST: usize = 0x490;
        const SIZE: usize = 244;
        const MOST: i32 = 15;
        const WORST_DAMAGE: i32 = 3;
        let part = |index: usize| {
            let part = FIRST + SIZE * index;
            let came_off = self.int(part + 0x6C) != 0;
            BodyworkPart {
                name: bytes::text(&self.0[part..part + 0x64]),
                damage: self.int(part + 0x68).clamp(0, WORST_DAMAGE),
                came_off,
                pose: self.pose(part + if came_off { 0x70 } else { 0xB0 }),
            }
        };
        let count = self.int(0x48C).clamp(0, MOST) as usize;
        (self.int(0x14) != 0).then(|| (0..count).map(part).collect())
    }
}

pub const TYRES_SIZE: usize = 164;

/// The tyres of a vehicle as engine call 491 gives them. See `docs/research/vehicle.md`, "Reading
/// tyres and fuel".
pub struct Tyres(pub [u8; TYRES_SIZE]);

impl Tyres {
    pub fn add_to(&self, wheels: &mut [Wheel; 4]) {
        for (index, wheel) in wheels.iter_mut().enumerate() {
            let float = |offset: usize| bytes::float(&self.0, offset + 4 * index);
            wheel.tread_temperature =
                [0, 4, 8].map(|zone| bytes::float(&self.0, 0x14 + 12 * index + zone));
            wheel.inner_temperature = float(0x74);
            wheel.pressure = float(0x84);
        }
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
        put(0x1438 + 20 * 2, (-1.5_f32).to_le_bytes());
        put(0x1488, 0.04_f32.to_le_bytes());
        put(0xF0, 0.25_f32.to_le_bytes());
        // The surface under the last wheel
        put(0xF4 + 3 * 188 + 4, 6_i32.to_le_bytes());
        let state = block.decode().unwrap();
        assert_eq!(state.pose.position, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(state.pose.heading(), 90.0);
        assert_eq!((state.rpm, state.gear), (6000.0, 3));
        assert_eq!(state.wheels.map(|wheel| wheel.surface.0), [0, 0, 0, 6]);
        assert_eq!(
            state.wheels.map(|wheel| wheel.camber),
            [0.0, 0.0, -1.5, 0.0]
        );
        assert_eq!(state.ride_height, [0.0, 0.04]);
        assert_eq!(state.flex, [0.0, 0.0, 0.0, 0.25]);
    }

    #[test]
    fn decodes_the_parts() {
        let mut block = Block([0; BLOCK_SIZE]);
        assert!(block.parts().is_none());
        let mut put = |offset: usize, bytes: &[u8]| {
            block.0[offset..offset + bytes.len()].copy_from_slice(bytes);
        };
        put(0x14, &1_i32.to_le_bytes());
        put(0x48C, &2_i32.to_le_bytes());
        put(0x490, b"fbumper");
        // Heights of the first part in its place, and of the second where it lies
        put(0x490 + 0xB0 + 28, &0.2_f32.to_le_bytes());
        put(0x584, b"rbumper");
        put(0x584 + 0x68, &99_i32.to_le_bytes());
        put(0x584 + 0x6C, &1_i32.to_le_bytes());
        put(0x584 + 0x70 + 28, &0.1_f32.to_le_bytes());
        let parts = block.parts().unwrap();
        let seen: Vec<_> = parts
            .iter()
            .map(|part| {
                (
                    &*part.name,
                    part.damage,
                    part.came_off,
                    part.pose.position.y,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [("fbumper", 0, false, 0.2), ("rbumper", 3, true, 0.1)]
        );

        // As many as the game has room for, whatever it says
        block.0[0x48C..0x490].copy_from_slice(&1000_i32.to_le_bytes());
        assert_eq!(block.parts().unwrap().len(), 15);
    }

    #[test]
    fn adds_what_only_the_vehicle_knows_of_its_tyres() {
        let mut tyres = Tyres([0; TYRES_SIZE]);
        for (index, value) in tyres.0.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *value = (index as f32).to_le_bytes();
        }
        let mut wheels = [Wheel::default(); 4];
        tyres.add_to(&mut wheels);
        let last = wheels[3];
        assert_eq!(last.tread_temperature, [14.0, 15.0, 16.0]);
        assert_eq!((last.inner_temperature, last.pressure), (32.0, 36.0));
    }
}
