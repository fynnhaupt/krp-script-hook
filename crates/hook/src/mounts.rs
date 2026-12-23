//! The places on a kart that objects and particles of scripts can be fixed to. They are read from
//! the kart's models after the game has posed them and before the engine draws them, so what is there never
//! lags behind. The models are from `docs/research/kart-models.md`.

use std::ffi::c_int;

use krp_script_hook_sdk::{Mount, Pose, Vec3};

use crate::objects::{self, Matrix};
use crate::vehicle::Refusal;
use crate::{game, karts, looks, state};

/// Works out where a part of a model is, with what the model hangs on and its animation.
const PART_MATRIX: c_int = 124;

// In the block of a kart's models
const CHASSIS: usize = 0x0;
/// Where the chassis model is on the kart
const CHASSIS_OFFSET: usize = 0x4;
const WHEELS: usize = 0x10;
/// Its number among the parts of the chassis model
const STEERING_WHEEL: usize = 0x98;
const HELMET: usize = 0x874;

// In a model
const FLAGS: usize = 272;
const IS_HIDDEN: u32 = 0x100;
pub const MATRIX: usize = 284;
/// The view that doesn't show it, from engine call 94
const HIDDEN_VIEW: usize = 6400;

/// Where a mount is now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub pose: Pose,
    /// The view that must not show what is there; `0` for none
    pub hidden_view: c_int,
}

pub fn pose([x, y, z, _]: Matrix) -> Pose {
    let column = |index: usize| Vec3::new(x[index], y[index], z[index]);
    Pose {
        right: column(0),
        up: column(1),
        forward: column(2),
        position: column(3),
    }
}

/// A pose that is seen from another one, in the world.
pub fn on(base: &Pose, pose: &Pose) -> Pose {
    let direction = |axis: Vec3| base.point(axis) - base.position;
    Pose {
        right: direction(pose.right),
        up: direction(pose.up),
        forward: direction(pose.forward),
        position: base.point(pose.position),
    }
}

/// Whether the kart is in the event, also if it doesn't show at the moment.
pub fn is_there(kart: i32) -> bool {
    if kart < 0 {
        karts::handle(kart).is_some()
    } else {
        state::is_there(kart)
    }
}

/// Refuses to fix something to a mount that there is none of.
pub fn check(kart: i32, mount: Mount) -> Result<(), Refusal> {
    if !Mount::ALL.contains(&mount) {
        return Err(Refusal::Failed(format!("there is no {mount:?}")));
    }
    if !is_there(kart) {
        return Err(Refusal::Failed(format!("there is no kart {kart}")));
    }
    Ok(())
}

/// Where a mount is, unless the kart doesn't show it.
pub fn find(kart: i32, mount: Mount) -> Option<Place> {
    let block = if kart < 0 {
        karts::block(kart)?
    } else {
        looks::block(kart)?
    };
    // SAFETY: a kart's block has these fields, and the engine finds a model only if it exists.
    unsafe {
        let model_at = |offset: usize| {
            let handle: c_int = objects::read(block + offset);
            let model = objects::find_model(handle)?;
            let is_hidden = objects::read::<u32>(model + FLAGS) & IS_HIDDEN != 0;
            (!is_hidden).then_some((handle, model))
        };
        let part_matrix = |handle: c_int, part: c_int| {
            let mut matrix = Matrix::default();
            let failed = game::engine()(PART_MATRIX, handle, part, matrix.as_mut_ptr());
            (failed == 0).then_some(matrix)
        };
        let mut hidden_view = 0;
        let pose = match mount {
            Mount::CHASSIS => {
                let (_, model) = model_at(CHASSIS)?;
                let mut pose = pose(objects::read(model + MATRIX));
                let [x, y, z]: [f32; 3] = objects::read(block + CHASSIS_OFFSET);
                pose.position = pose.point(Vec3::new(-x, -y, -z));
                pose
            }
            Mount::FRONT_LEFT_WHEEL
            | Mount::FRONT_RIGHT_WHEEL
            | Mount::REAR_LEFT_WHEEL
            | Mount::REAR_RIGHT_WHEEL => {
                let index = (mount.0 - Mount::FRONT_LEFT_WHEEL.0) as usize;
                let (_, model) = model_at(WHEELS + 4 * index)?;
                pose(objects::read(model + MATRIX))
            }
            Mount::STEERING_WHEEL => {
                let (chassis, _) = model_at(CHASSIS)?;
                let wheel = pose(part_matrix(chassis, objects::read(block + STEERING_WHEEL))?);
                // Its x goes to the top, its y to the driver and its z to the left
                Pose {
                    right: wheel.forward * -1.0,
                    up: wheel.right,
                    forward: wheel.up * -1.0,
                    ..wheel
                }
            }
            Mount::HELMET => {
                let (helmet, model) = model_at(HELMET)?;
                // Moves it to the driver's head, on which the engine puts it only when it draws
                part_matrix(helmet, 1)?;
                hidden_view = objects::read(model + HIDDEN_VIEW);
                let head = pose(objects::read(model + MATRIX));
                // As the driver's bones: its x goes to the crown, its y to the right and its z back
                Pose {
                    right: head.up,
                    up: head.right,
                    forward: head.forward * -1.0,
                    ..head
                }
            }
            _ => return None,
        };
        Some(Place { pose, hidden_view })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pose_is_seen_from_its_mount() {
        // A kart that drives towards +x
        let kart = Pose::upright(Vec3::new(10.0, 1.0, 5.0), 90.0);
        let flag = on(&kart, &Pose::upright(Vec3::new(0.0, 1.0, 2.0), 90.0));
        let close = |a: Vec3, b: Vec3| assert!((a - b).length() < 1e-5, "{a:?} {b:?}");
        close(flag.position, Vec3::new(12.0, 2.0, 5.0));
        close(flag.forward, Vec3::new(0.0, 0.0, -1.0));
        close(flag.up, Vec3::new(0.0, 1.0, 0.0));
        let same = on(&kart, &Pose::default());
        close(same.position, kart.position);
        close(same.forward, kart.forward);
    }

    #[test]
    fn without_the_game_there_is_no_kart() {
        assert!(!is_there(7));
        assert!(!is_there(-7));
        assert_eq!(find(7, Mount::HELMET), None);
        assert_eq!(find(-7, Mount::HELMET), None);
    }
}
