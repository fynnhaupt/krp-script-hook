//! Second pictures, viewpoints and the objects of the track.

use krp_script_hook_sdk::{
    Camera, Context, DriverPose, Gesture, GhostPose, Inset, Picture, Point, Pose, Vec3, Viewpoint,
};

use crate::World;

/// A viewpoint: a word for its kind, then the kart and the rest. Cameras are `x y z heading pitch
/// field`.
fn viewpoint(words: &[String]) -> Option<Viewpoint> {
    let numbers: Vec<f32> = words.iter().filter_map(|word| word.parse().ok()).collect();
    let number = |index: usize| numbers.get(index).copied();
    let camera = |first: usize| {
        let from = Vec3::new(number(first)?, number(first + 1)?, number(first + 2)?);
        let (east, north) = number(first + 3)?.to_radians().sin_cos();
        let (up, flat) = number(first + 4)?.to_radians().sin_cos();
        let way = Vec3::new(east * flat, up, north * flat);
        Some(Camera::looking_at(from, from + way, number(first + 5)?))
    };
    let kart = number(0)? as i32;
    Some(match words.first()?.as_str() {
        "world" => Viewpoint::World(camera(0)?),
        "on" => Viewpoint::OnKart {
            kart,
            camera: camera(1)?,
        },
        "back" => Viewpoint::looking_back(kart),
        "behind" => Viewpoint::Behind { kart },
        "cockpit" => Viewpoint::Cockpit { kart },
        "game" => Viewpoint::Game {
            kart,
            index: number(1)? as i32,
        },
        _ => return None,
    })
}

/// Left, top, width, height and whether it is mirrored, then the viewpoint.
fn picture(words: &[String]) -> Option<Picture> {
    let number = |index: usize| words.get(index)?.parse::<f32>().ok();
    Some(Picture {
        corner: Point {
            x: number(0)?,
            y: number(1)?,
        },
        width: number(2)?,
        height: number(3)?,
        is_mirrored: number(4)? != 0.0,
        from: viewpoint(&words[5..])?,
    })
}

/// A word for the function, then its arguments.
pub fn answer(
    world: &mut World,
    insets: &mut Vec<Inset>,
    context: &mut Context,
    arguments: &[String],
) -> Option<String> {
    let (function, rest) = arguments.split_first()?;
    let number = |index: usize| rest.get(index)?.parse::<f32>().ok();
    let vector = |first: usize| {
        Some(Vec3::new(
            number(first)?,
            number(first + 1)?,
            number(first + 2)?,
        ))
    };
    let result = match function.as_str() {
        "hold" => context.hold_viewpoint(&viewpoint(rest)?),
        "free" => {
            context.release_camera();
            Ok(())
        }
        "at" => return Some(format!("{:?}", context.viewpoint(&viewpoint(rest)?))),
        "names" => return Some(context.kart_cameras(number(0)? as i32).join(", ")),
        "add" => context
            .create_inset(&picture(rest)?)
            .map(|inset| insets.push(inset)),
        "set" => insets
            .get_mut(number(0)? as usize)?
            .set(&picture(&rest[1..])?),
        "clear" => {
            insets.clear();
            Ok(())
        }
        "objects" => {
            let objects = context.track_objects();
            for object in &objects {
                context.log().info(format!("{object:?}"));
            }
            return Some(format!("{} objects", objects.len()));
        }
        "move" => {
            let pose = Pose::upright(vector(1)?, number(4)?);
            context.hold_track_object(number(0)? as i32, &pose)
        }
        "hide" => context.hide_track_object(number(0)? as i32),
        "restore" => {
            context.release_track_object(number(0)? as i32);
            Ok(())
        }
        "friction" => {
            let object = world.objects.get_mut(number(0)? as usize)?;
            object.set_friction(number(1)?)
        }
        // ghost x y z heading gesture progress look lean tuck [absent]
        "driver" => {
            let ghost = world.ghosts.get_mut(number(0)? as usize)?;
            let there = Pose::upright(vector(1)?, number(4)?);
            ghost.place(&GhostPose {
                driver: DriverPose {
                    gesture: Gesture(number(5)? as i32),
                    gesture_progress: number(6)?,
                    look: number(7)?,
                    lean: number(8)?,
                    tuck: number(9)?,
                    is_absent: number(10).is_some(),
                },
                ..GhostPose::from(there)
            });
            Ok(())
        }
        _ => return None,
    };
    Some(match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => format!("ERROR {error}"),
    })
}
