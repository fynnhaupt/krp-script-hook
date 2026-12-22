//! The camera: which one the game uses, and one of a script's own in its place. Addresses and the
//! recipe are from `docs/research/camera.md` and `script-camera-and-panels.md`.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char};

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Camera, Pose, Vec3};

use crate::game::{self, EngineCall};
use crate::state;
use crate::vehicle::{self, Refusal};

/// Writes a number into one of the game's `.ini` files: file, section, key, number.
const SAVE_NUMBER: u32 = 42;
const FIELD_OF_VIEW: u32 = 176;
const MATRIX: u32 = 177;
const EAR_POSITION: u32 = 672;
const EAR_DIRECTION: u32 = 673;
const EAR_VELOCITY: u32 = 674;
const GAME_CAMERA: i32 = 393;

/// The view of the main picture.
const VIEW: u64 = 1;
/// Which view the player has chosen for driving: 0 is the cockpit, 1 behind the kart. From inside,
/// the driver has no head and the visor's dirt lies over the picture.
const CHOSEN_VIEW: usize = 0x408860;
const BEHIND: i32 = 1;

/// The cameras along the track, in groups of 64 bytes.
const GROUPS: usize = 0x60BF50;
const GROUP_COUNT: usize = 0x60BF58;
const GROUP_SIZE: usize = 64;
/// For each kart the cameras on it.
const SETS: usize = 0x60BF60;
const SET_SIZE: usize = 0x574;
const SET_COUNT: i32 = 50;
const KART_CAMERA_SIZE: usize = 60;

/// Four rows. The columns are the axes and the position.
type Matrix = [[f32; 4]; 4];

/// Faster changes of place are jumps, which make no sound of their own.
const TOP_SPEED: f32 = 150.0;

struct Held {
    script: ScriptId,
    camera: Camera,
    /// In the frame before
    last_position: Vec3,
    velocity: Vec3,
}

thread_local! {
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
    static IS_HELD: Cell<bool> = const { Cell::new(false) };
    /// What the engine got last.
    static SEEN_FROM: Cell<Option<Pose>> = const { Cell::new(None) };
    /// The game's own field of view. In the pit and the menu it only sends it once.
    static GAME_FIELD: Cell<Option<f64>> = const { Cell::new(None) };
    /// The engine reads the matrix while the call runs.
    static OWN_MATRIX: Cell<Matrix> = const { Cell::new([[0.0; 4]; 4]) };
    /// The view that the player had chosen before a script held the camera.
    static VIEW_BEFORE: Cell<Option<i32>> = const { Cell::new(None) };
}

fn pose(matrix: &Matrix) -> Pose {
    let column = |index: usize| Vec3::new(matrix[0][index], matrix[1][index], matrix[2][index]);
    Pose {
        right: column(0),
        up: column(1),
        forward: column(2),
        position: column(3),
    }
}

fn matrix(pose: &Pose) -> Matrix {
    let row = |part: fn(Vec3) -> f32| [pose.right, pose.up, pose.forward, pose.position].map(part);
    [
        row(|axis| axis.x),
        row(|axis| axis.y),
        row(|axis| axis.z),
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Where the last picture was seen from.
pub fn seen() -> Option<Camera> {
    let held = HELD.with_borrow(|held| held.as_ref().map(|held| held.camera.field_of_view));
    Some(Camera {
        pose: SEEN_FROM.get()?,
        field_of_view: held.or(GAME_FIELD.get().map(|field| field as f32))?,
    })
}

pub fn hold(script: ScriptId, camera: &Camera) -> Result<(), Refusal> {
    let pose = vehicle::check_pose(&camera.pose)?;
    vehicle::check_range(camera.field_of_view, 1.0..=170.0)?;
    if !state::is_open() {
        return Err("there is no camera to hold outside an event".into());
    }
    let camera = Camera { pose, ..*camera };
    HELD.with_borrow_mut(|held| {
        match held {
            Some(held) if held.script != script => return Err(Refusal::Taken(held.script)),
            Some(held) => held.camera = camera,
            None => {
                *held = Some(Held {
                    script,
                    camera,
                    last_position: pose.position,
                    velocity: Vec3::default(),
                });
            }
        }
        IS_HELD.set(true);
        Ok(())
    })
}

/// Gives the camera back if this script has it.
pub fn release(script: ScriptId) {
    if HELD.with_borrow(|held| held.as_ref().is_some_and(|held| held.script == script)) {
        close();
    }
}

/// Gives the camera back.
pub fn close() {
    let was_held = HELD.take().is_some();
    IS_HELD.set(false);
    if was_held && let Some(field) = GAME_FIELD.get() {
        send_field(field);
    }
    if let Some(view) = VIEW_BEFORE.take() {
        // SAFETY: static data; the value was there before.
        unsafe { game::write(CHOSEN_VIEW, view) };
    }
}

/// After the scripts have run, before the picture is made.
pub fn frame(elapsed: f32) {
    HELD.with_borrow_mut(|held| {
        let Some(held) = held else { return };
        let position = held.camera.pose.position;
        let way = position - held.last_position;
        held.last_position = position;
        held.velocity = if elapsed > 0.0 && way.length() < TOP_SPEED * elapsed {
            way * (1.0 / elapsed)
        } else {
            Vec3::default()
        };
        // SAFETY: static data that the player's key changes too.
        unsafe {
            let view: i32 = game::read(CHOSEN_VIEW);
            if VIEW_BEFORE.get().is_none() {
                VIEW_BEFORE.set(Some(view));
            }
            if view != BEHIND {
                game::write(CHOSEN_VIEW, BEHIND);
            }
        }
    });
}

/// Puts the held camera into the engine calls that carry the game's, and notes what they carry.
pub fn change(call: &mut EngineCall) {
    let id = call.id();
    if id == SAVE_NUMBER
        && let Some(view) = VIEW_BEFORE.get()
    {
        // The game saves the view while it closes the track, before any plugin hears of it.
        // SAFETY: the call carries the key as text.
        let key = unsafe { CStr::from_ptr(call.argument(2) as *const c_char) };
        if key == c"curview" {
            call.set_int(3, view);
        }
    }
    if !matches!(id, FIELD_OF_VIEW | MATRIX | EAR_POSITION..=EAR_VELOCITY) {
        return;
    }
    let is_main = call.argument(0) == VIEW;
    if id == FIELD_OF_VIEW && is_main {
        GAME_FIELD.set(Some(f64::from_bits(call.argument(1))));
    }
    if IS_HELD.get() {
        HELD.with_borrow(|held| {
            if let Some(held) = held {
                replace(call, held);
            }
        });
    }
    if id == MATRIX && is_main {
        // SAFETY: the call carries a pointer to a matrix.
        SEEN_FROM.set(Some(pose(unsafe { &*(call.argument(1) as *const Matrix) })));
    }
}

fn send_field(degrees: f64) {
    // SAFETY: the call takes a view and a number.
    unsafe { game::engine()(FIELD_OF_VIEW as i32, VIEW as i32, degrees) };
}

fn replace(call: &mut EngineCall, held: &Held) {
    let (id, is_main) = (call.id(), call.argument(0) == VIEW);
    let mut set = |vectors: &[Vec3]| {
        let parts = vectors
            .iter()
            .flat_map(|vector| [vector.x, vector.y, vector.z]);
        for (index, part) in parts.enumerate() {
            call.set_double(index, f64::from(part));
        }
    };
    let camera = &held.camera;
    match id {
        EAR_POSITION => set(&[camera.pose.position]),
        EAR_DIRECTION => set(&[camera.pose.forward, camera.pose.up]),
        EAR_VELOCITY => set(&[held.velocity]),
        _ if !is_main => {}
        FIELD_OF_VIEW => call.set_double(1, f64::from(camera.field_of_view)),
        _ => {
            send_field(f64::from(camera.field_of_view));
            OWN_MATRIX.set(matrix(&camera.pose));
            call.set_pointer(1, OWN_MATRIX.with(Cell::as_ptr) as usize);
        }
    }
}

/// The handle of the player's kart's cameras, and where they are.
fn player_set() -> Option<(i32, usize)> {
    let handle = state::player_cameras()?;
    (0..SET_COUNT)
        .contains(&handle)
        .then(|| (handle, SETS + SET_SIZE * handle as usize))
}

pub fn game_camera_name(index: i32) -> Option<String> {
    let index = usize::try_from(index).ok()?;
    let (_, set) = player_set()?;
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

pub fn game_camera(index: i32) -> Option<Camera> {
    game_camera_name(index)?;
    let (handle, _) = player_set()?;
    state::player_state()?;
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
    // SAFETY: the camera exists, and the engine writes at most this much.
    unsafe { game::engine()(GAME_CAMERA, index, handle, &raw mut computed) };
    Some(Camera {
        pose: pose(&computed.matrix),
        field_of_view: computed.field_of_view,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_matrix_keeps_the_pose() {
        let there = Pose::upright(Vec3::new(1.0, 2.0, 3.0), 40.0);
        assert_eq!(pose(&matrix(&there)), there);
        assert_eq!(matrix(&there)[1], [0.0, 1.0, 0.0, 2.0]);
    }
}
