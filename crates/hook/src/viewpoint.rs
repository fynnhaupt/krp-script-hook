//! Works out where a viewpoint of a script is: on a kart, or where one of the game's cameras is.
//! Addresses and the recipes are from `docs/research/camera.md`.

use std::ffi::c_int;

use krp_script_hook_sdk::{Camera, KartState, Pose, Vec3, Viewpoint};

use crate::camera::{Matrix, matrix, pose};
use crate::game;
use crate::vehicle::{self, Refusal, cross};
use crate::{mounts, state};

const GAME_CAMERA: c_int = 393;
/// Gives a set of cameras the pose of its kart.
const POSE_SET: c_int = 398;

/// The cameras along the track, in groups of 64 bytes.
const GROUPS: usize = 0x60BF50;
const GROUP_COUNT: usize = 0x60BF58;
const GROUP_SIZE: usize = 64;
/// For each kart the cameras on it.
const SETS: usize = 0x60BF60;
const SET_SIZE: usize = 0x574;
const SET_COUNT: i32 = 50;
const KART_CAMERA_SIZE: usize = 60;

/// The player's own field of view and pitch of the cockpit.
const COCKPIT_FIELD: usize = 0x66E040;
const COCKPIT_PITCH: usize = 0x66E048;
/// In degrees, at a pitch of 1.
const MOST_PITCH: f32 = 15.0;

/// As the game has it behind the player's kart.
const BEHIND_FIELD: f32 = 75.0;
const BEHIND_BACK: f32 = 3.3;
const BEHIND_UP: f32 = 1.1;

pub fn check(viewpoint: &Viewpoint) -> Result<Viewpoint, Refusal> {
    let check_camera = |camera: &Camera| {
        vehicle::check_range(camera.field_of_view, 1.0..=170.0)?;
        let pose = vehicle::check_pose(&camera.pose)?;
        Ok::<_, Refusal>(Camera { pose, ..*camera })
    };
    Ok(match viewpoint {
        Viewpoint::World(camera) => Viewpoint::World(check_camera(camera)?),
        Viewpoint::OnKart { kart, camera } => Viewpoint::OnKart {
            kart: *kart,
            camera: check_camera(camera)?,
        },
        other => *other,
    })
}

/// Why a viewpoint can't be found.
pub fn missing(viewpoint: &Viewpoint) -> Refusal {
    Refusal::Failed(match *viewpoint {
        Viewpoint::World(_) => "there is no such camera".to_owned(),
        Viewpoint::Game { kart, index } if camera_name(kart, index).is_none() => {
            format!("kart {kart} has no camera {index}")
        }
        Viewpoint::OnKart { kart, .. }
        | Viewpoint::Behind { kart }
        | Viewpoint::Cockpit { kart }
        | Viewpoint::Game { kart, .. } => format!("kart {kart} is not on the track"),
    })
}

/// Where a viewpoint is in the current picture.
pub fn find(viewpoint: &Viewpoint) -> Option<Camera> {
    match *viewpoint {
        Viewpoint::World(camera) => Some(camera),
        Viewpoint::OnKart { kart, camera } => {
            let kart = state::drawn(kart)?.decode()?.pose;
            Some(Camera {
                pose: mounts::on(&kart, &camera.pose),
                ..camera
            })
        }
        Viewpoint::Behind { kart } => {
            let block = state::drawn(kart)?;
            Some(behind(&block.decode()?, block.heading()))
        }
        Viewpoint::Cockpit { kart } => {
            let block = state::drawn(kart)?;
            block.decode()?;
            // SAFETY: static data.
            let (field, pitch) = unsafe {
                (
                    game::read::<f32>(COCKPIT_FIELD),
                    game::read::<f32>(COCKPIT_PITCH),
                )
            };
            Some(cockpit(&block.eyes(), field, MOST_PITCH * pitch))
        }
        Viewpoint::Game { kart, index } => game_camera(kart, index),
    }
}

/// Looks along a direction without a roll.
fn upright(position: Vec3, forward: Vec3, field_of_view: f32) -> Camera {
    Camera::looking_at(position, position + forward, field_of_view)
}

fn behind(kart: &KartState, heading: Vec3) -> Camera {
    let forward = if heading.length() > 0.5 {
        heading
    } else {
        kart.pose.forward
    };
    let middle = kart
        .wheels
        .iter()
        .fold(Vec3::default(), |sum, wheel| sum + wheel.contact)
        * 0.25;
    // In the air, the wheels have their last contacts
    let start = if (middle - kart.pose.position).length() < 1.0 {
        middle
    } else {
        kart.pose.position
    };
    let mut camera = upright(start - forward * BEHIND_BACK, forward, BEHIND_FIELD);
    camera.pose.position = camera.pose.position + camera.pose.up * BEHIND_UP;
    camera
}

fn cockpit(eyes: &Pose, field_of_view: f32, down: f32) -> Camera {
    let level = upright(eyes.position, eyes.forward, field_of_view);
    let (sin, cos) = down.to_radians().sin_cos();
    let forward = level.pose.forward * cos - level.pose.up * sin;
    Camera {
        pose: Pose {
            up: cross(forward, level.pose.right),
            forward,
            ..level.pose
        },
        ..level
    }
}

/// The handle of a kart's cameras, and where they are.
fn camera_set(kart: i32) -> Option<(i32, usize)> {
    let handle = state::cameras(kart)?;
    (0..SET_COUNT)
        .contains(&handle)
        .then(|| (handle, SETS + SET_SIZE * handle as usize))
}

pub fn camera_name(kart: i32, index: i32) -> Option<String> {
    let index = usize::try_from(index).ok()?;
    let (_, set) = camera_set(kart)?;
    // SAFETY: static data and what it leads to, as long as an event is open.
    unsafe {
        let groups = game::read::<i32>(GROUP_COUNT).max(0) as usize;
        let name: [u8; 24] = match index {
            0 => return Some("Automatic".to_owned()),
            _ if index <= groups => {
                let list: usize = game::read(GROUPS);
                ((list + GROUP_SIZE * (index - 1) + 4) as *const [u8; 24]).read()
            }
            _ => {
                let camera = index - 1 - groups;
                let count = game::read::<i32>(set + 0xF0).clamp(0, 10) as usize;
                if camera >= count {
                    return None;
                }
                game::read(set + 0xF4 + KART_CAMERA_SIZE * camera)
            }
        };
        Some(crate::ansi::text(&name))
    }
}

/// The name of one of the cameras for the player's kart.
pub fn player_camera_name(index: i32) -> Option<String> {
    camera_name(state::player_number()?, index)
}

/// Where one of the cameras for the player's kart is.
pub fn player_camera(index: i32) -> Option<Camera> {
    game_camera(state::player_number()?, index)
}

fn game_camera(kart: i32, index: i32) -> Option<Camera> {
    camera_name(kart, index)?;
    let (handle, place) = camera_set(kart)?;
    let state = state::drawn(kart)?.decode()?;
    /// A matrix, the field of view and a velocity
    #[repr(C)]
    #[derive(Default)]
    struct Computed {
        matrix: Matrix,
        field_of_view: f32,
        velocity: Vec3,
        room: [f32; 12],
    }
    let mut computed = Computed::default();
    // SAFETY: the set exists and is static data. The engine copies what it is posed with, and writes
    // at most as much as the struct has.
    unsafe {
        // The game poses only the set of the kart that it shows, and reads it for the screens along
        // the track
        let before: [u8; SET_SIZE] = game::read(place);
        pose_set(handle, &state);
        game::engine()(GAME_CAMERA, index, handle, &raw mut computed);
        game::write(place, before);
    }
    Some(Camera {
        pose: pose(&computed.matrix),
        field_of_view: computed.field_of_view,
    })
}

/// # Safety
/// The set must exist.
unsafe fn pose_set(handle: i32, kart: &KartState) {
    let there = matrix(&kart.pose);
    let none = std::ptr::null::<f32>();
    // The pit lane has cameras of its own
    let surface = c_int::from(state::is_in_pit_lane(kart.pose.position));
    let distance = state::track_position(kart.pose.position).map_or(0.0, |place| place.along);
    // SAFETY: the set is guaranteed by the caller, and the call takes these arguments.
    unsafe {
        game::engine()(
            POSE_SET,
            handle,
            1,
            &raw const kart.pose.position,
            surface,
            there.as_ptr(),
            none,
            none,
            &raw const kart.velocity,
            f64::from(distance),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) {
        assert!((a - b).length() < 1e-4, "{a:?} {b:?}");
    }

    #[test]
    fn the_camera_behind_a_kart_stands_level_over_its_wheels() {
        let mut kart = KartState {
            // Towards +x, and rolled to the side
            pose: Pose::upright(Vec3::new(10.0, 1.0, 5.0), 90.0),
            ..KartState::default()
        };
        kart.pose.up = Vec3::new(0.0, 0.8, 0.6);
        for wheel in &mut kart.wheels {
            wheel.contact = Vec3::new(10.0, 0.9, 5.0);
        }
        let camera = behind(&kart, Vec3::default());
        close(camera.pose.position, Vec3::new(6.7, 2.0, 5.0));
        close(camera.pose.forward, Vec3::new(1.0, 0.0, 0.0));
        close(camera.pose.up, Vec3::new(0.0, 1.0, 0.0));
        // The heading of the last moments counts more than the kart's own
        let camera = behind(&kart, Vec3::new(0.0, 0.0, 1.0));
        close(camera.pose.position, Vec3::new(10.0, 2.0, 1.7));
    }

    #[test]
    fn the_view_from_the_cockpit_looks_down() {
        let eyes = Pose::upright(Vec3::new(0.0, 0.7, 0.0), 0.0);
        let camera = cockpit(&eyes, 65.0, 30.0);
        close(camera.pose.forward, Vec3::new(0.0, -0.5, 0.75_f32.sqrt()));
        close(camera.pose.up, Vec3::new(0.0, 0.75_f32.sqrt(), 0.5));
        assert_eq!(
            (camera.pose.position, camera.field_of_view),
            (eyes.position, 65.0)
        );
    }

    #[test]
    fn a_camera_must_make_sense() {
        let camera = |field_of_view| {
            let camera = Camera {
                field_of_view,
                ..Camera::default()
            };
            check(&Viewpoint::OnKart { kart: 1, camera }).is_ok()
        };
        assert!(camera(60.0));
        assert!(!camera(0.0) && !camera(f32::NAN) && !camera(171.0));
        assert!(check(&Viewpoint::Behind { kart: 1 }).is_ok());
    }

    #[test]
    fn without_the_game_there_is_no_kart_to_see_from() {
        for kart in [7, -7] {
            assert_eq!(find(&Viewpoint::Behind { kart }), None);
            assert_eq!(find(&Viewpoint::Cockpit { kart }), None);
            assert_eq!(find(&Viewpoint::Game { kart, index: 0 }), None);
        }
        assert_eq!(player_camera_name(0), None);
    }
}
