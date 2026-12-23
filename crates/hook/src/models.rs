//! The parts, animations, textures and shadows of the models that scripts have put into the world.
//! From `docs/research/model-files.md`.

use std::ffi::{CStr, CString, c_int};
use std::path::Path;

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Color, Pose, Vec3};

use crate::objects::{self, model};
use crate::vehicle::{self, Refusal};
use crate::{ansi, game, looks};

const FIND_TEXTURE: c_int = 99;
const TEXTURE_FRAME: c_int = 112;
const GLOW: c_int = 113;
const FIND_PART: c_int = 120;
const HIDE_PART: c_int = 121;
const TURN_PART: c_int = 122;
const MOVE_PART: c_int = 123;
const LOAD_ANIMATION: c_int = 129;
const FIND_CLIP: c_int = 130;
const START_CLIP: c_int = 131;
const STOP_CLIP: c_int = 132;
const SET_CLIP: c_int = 133;
const CREATE_SHADOW: c_int = 218;
const ADD_TO_SHADOW: c_int = 219;
pub const FREE_SHADOW: c_int = 222;

/// How wide and high the picture is that a shadow is made of. The game takes this for karts.
const SHADOW_SIZE: c_int = 512;
const MOST_GLOW: f32 = 10.0;

/// The model of an object that has parts: a track's model hasn't.
fn jointed_model(script: ScriptId, object: u32) -> Result<c_int, Refusal> {
    let handle = model(script, object)?;
    if objects::has_parts(handle) {
        Ok(handle)
    } else {
        Err("this kind of model has no parts".into())
    }
}

pub fn find_part(script: ScriptId, object: u32, name: &str) -> Option<c_int> {
    let handle = jointed_model(script, object).ok()?;
    let mut part = 0;
    let name = ansi::encode(name);
    // SAFETY: the model exists, and the engine reads the text and writes a number.
    let failed = unsafe { game::engine()(FIND_PART, &raw mut part, handle, name.as_ptr()) };
    (failed == 0).then_some(part)
}

pub fn show_part(script: ScriptId, object: u32, part: c_int, is_visible: bool) {
    if let Ok(handle) = jointed_model(script, object) {
        // SAFETY: the model exists, and the engine checks the part's number.
        unsafe { game::engine()(HIDE_PART, handle, part, c_int::from(!is_visible)) };
    }
}

/// The angles that turn a part to these axes: in degrees, first about its x, then its new y, then
/// its new z.
fn angles(pose: &Pose) -> [f32; 3] {
    let Pose {
        right, up, forward, ..
    } = pose;
    let y = forward.x.clamp(-1.0, 1.0).asin();
    let (x, z) = if forward.x.abs() < 0.999_999 {
        ((-forward.y).atan2(forward.z), (-up.x).atan2(right.x))
    } else {
        // Both turn about the same line
        (up.z.atan2(up.y), 0.0)
    };
    [x, y, z].map(f32::to_degrees)
}

pub fn pose_part(script: ScriptId, object: u32, part: c_int, pose: &Pose) {
    let (Ok(handle), Ok(pose)) = (jointed_model(script, object), vehicle::check_pose(pose)) else {
        return;
    };
    let [turn_x, turn_y, turn_z] = angles(&pose).map(f64::from);
    let Vec3 { x, y, z } = pose.position;
    let [x, y, z] = [x, y, z].map(f64::from);
    // SAFETY: as above. Both calls replace what they set before.
    unsafe {
        let call = game::engine();
        call(TURN_PART, handle, part, turn_x, turn_y, turn_z);
        call(MOVE_PART, handle, part, x, y, z);
    }
}

pub fn load_animation(
    script: ScriptId,
    object: u32,
    path: &str,
    folder: &Path,
) -> Result<(), Refusal> {
    let handle = jointed_model(script, object)?;
    let file = objects::find_file(path, folder)?;
    // SAFETY: the model exists, and the engine reads the text.
    match unsafe { game::engine()(LOAD_ANIMATION, handle, file.as_ptr()) } {
        0 => Ok(()),
        _ => Err(Refusal::Failed(format!("the game can't load {path}"))),
    }
}

pub fn set_animation(
    script: ScriptId,
    object: u32,
    name: &str,
    position: f32,
) -> Result<(), Refusal> {
    let handle = jointed_model(script, object)?;
    vehicle::check_range(position, 0.0..=1.0)?;
    let mut clip = 0;
    let text = ansi::encode(name);
    // SAFETY: the model exists, and the engine reads the text and writes a number, which it checks
    // in the other calls.
    unsafe {
        let call = game::engine();
        if call(FIND_CLIP, handle, &raw mut clip, text.as_ptr()) != 0 || clip == 0 {
            return Err(Refusal::Failed(format!(
                "the model has no animation {name}"
            )));
        }
        let before = objects::change(object, |object| std::mem::replace(&mut object.clip, clip));
        if before != Some(clip) {
            call(STOP_CLIP, handle, before.unwrap_or_default());
            call(START_CLIP, handle, clip, 1);
        }
        call(SET_CLIP, handle, clip, f64::from(position));
    }
    Ok(())
}

fn find_texture(model: c_int, name: &CStr) -> Option<c_int> {
    let mut texture = 0;
    // SAFETY: the model exists, and the engine reads the text and writes a number.
    let failed = unsafe { game::engine()(FIND_TEXTURE, &raw mut texture, model, name.as_ptr()) };
    (failed == 0 && texture != 0).then_some(texture)
}

/// The model of an object and the number of a texture of it.
fn texture(script: ScriptId, object: u32, name: &str) -> Result<(c_int, c_int), Refusal> {
    let handle = model(script, object)?;
    let texture = find_texture(handle, &ansi::encode(name))
        .ok_or_else(|| Refusal::Failed(format!("the model has no texture {name}")))?;
    Ok((handle, texture))
}

pub fn set_texture_frame(
    script: ScriptId,
    object: u32,
    name: &str,
    frame: u32,
) -> Result<(), Refusal> {
    let (handle, texture) = texture(script, object, name)?;
    let frame = c_int::try_from(frame).unwrap_or(c_int::MAX);
    // SAFETY: the model and the texture exist, and the engine takes the last frame if there are
    // fewer.
    unsafe { game::engine()(TEXTURE_FRAME, handle, texture, frame) };
    Ok(())
}

pub fn set_glow(script: ScriptId, object: u32, name: &str, color: Color) -> Result<(), Refusal> {
    let (handle, texture) = texture(script, object, name)?;
    let parts = [color.red, color.green, color.blue];
    for part in parts {
        vehicle::check_range(part, 0.0..=MOST_GLOW)?;
    }
    let [red, green, blue] = parts.map(f64::from);
    // SAFETY: the model and the texture exist.
    unsafe { game::engine()(GLOW, handle, texture, red, green, blue) };
    Ok(())
}

pub fn set_paint(script: ScriptId, object: u32, file: &Path) -> Result<(), Refusal> {
    let handle = model(script, object)?;
    let paint = looks::read_paint(file)?;
    let fits = |name: &Vec<u8>| {
        CString::new(name.as_slice()).is_ok_and(|name| find_texture(handle, &name).is_some())
    };
    if !paint.textures.iter().any(fits) {
        return Err("the model has none of the textures that the paint has".into());
    }
    // SAFETY: the model exists, and the engine reads the text.
    unsafe { game::engine()(looks::REPAINT, handle, paint.path.as_ptr()) };
    Ok(())
}

pub fn cast_shadow(script: ScriptId, object: u32, casts: bool) -> Result<(), Refusal> {
    let handle = jointed_model(script, object)?;
    let (file, before): (Option<CString>, c_int) =
        objects::change(object, |object| (object.file.clone(), object.shadow)).unwrap_or_default();
    let file = file.ok_or("only an object from a model file can cast a shadow")?;
    if casts == (before != 0) {
        return Ok(());
    }
    let mut shadow: c_int = 0;
    // SAFETY: the model and its shadow exist, and the engine writes a number and reads the text.
    unsafe {
        let call = game::engine();
        if casts {
            if call(CREATE_SHADOW, &raw mut shadow, SHADOW_SIZE) != 0 || shadow == 0 {
                return Err("the game can't make a shadow".into());
            }
            // At once, as the next call reads a file and can crash
            objects::change(object, |object| object.shadow = shadow);
            call(ADD_TO_SHADOW, shadow, handle, file.as_ptr());
        } else {
            objects::change(object, |object| object.shadow = 0);
            call(FREE_SHADOW, before);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the engine does it.
    fn turned(angles: [f32; 3]) -> Pose {
        let [sx, sy, sz] = angles.map(|angle| angle.to_radians().sin());
        let [cx, cy, cz] = angles.map(|angle| angle.to_radians().cos());
        let times = |a: [[f32; 3]; 3], b: [[f32; 3]; 3]| {
            a.map(|row| [0, 1, 2].map(|column| (0..3).map(|k| row[k] * b[k][column]).sum::<f32>()))
        };
        let about_x = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
        let about_y = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
        let about_z = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
        let matrix = times(times(about_x, about_y), about_z);
        let column = |index: usize| Vec3::new(matrix[0][index], matrix[1][index], matrix[2][index]);
        Pose {
            right: column(0),
            up: column(1),
            forward: column(2),
            position: Vec3::default(),
        }
    }

    #[test]
    fn angles_turn_a_part_to_a_pose() {
        for wanted in [
            [0.0, 0.0, 0.0],
            [30.0, 0.0, 0.0],
            [0.0, 45.0, 0.0],
            [0.0, 0.0, -120.0],
            [-170.0, 60.0, 15.0],
            [10.0, 90.0, 20.0],
            [10.0, -90.0, 20.0],
        ] {
            let pose = turned(wanted);
            let again = turned(angles(&pose));
            for (a, b) in [
                (pose.right, again.right),
                (pose.up, again.up),
                (pose.forward, again.forward),
            ] {
                assert!((a - b).length() < 1e-2, "{wanted:?}: {pose:?} {again:?}");
            }
        }
        // The front goes from +z to +x
        let [_, y, _] = angles(&Pose::upright(Vec3::default(), 30.0));
        assert!((y - 30.0).abs() < 1e-3);
    }

    #[test]
    fn an_object_that_is_gone_has_nothing() {
        assert_eq!(find_part(1, 1, "lid"), None);
        assert!(set_animation(1, 1, "open", 0.5).is_err());
        assert!(set_glow(1, 1, "lamp", Color::RED).is_err());
        assert!(cast_shadow(1, 1, true).is_err());
        show_part(1, 1, 1, true);
        pose_part(1, 1, 1, &Pose::default());
    }
}
