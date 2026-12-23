//! Second pictures of the world, such as mirrors: viewports of the engine beside the game's own. The
//! engine draws all of them in its call for the world. From `docs/research/world-drawing.md`,
//! "Several views".

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::c_int;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use krp_script_hook_host::protect;
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Camera, Picture, SCREEN_HEIGHT};

use crate::vehicle::{self, Refusal};
use crate::{camera, game, objects, scene, screen, state, viewpoint};

const CREATE_VIEWPORT: c_int = 162;
const SHOW: c_int = 163;
const SET_AREA: c_int = 164;
const SET_MIRRORED: c_int = 166;
const FREE_VIEWPORT: c_int = 170;
const CREATE_VIEW: c_int = 178;
const FREE_VIEW: c_int = 179;

/// In a viewport: how near and how far it shows things.
const NEAR: usize = 104;
const FAR: usize = 112;

/// Draws what lies on the lens, after the world in each viewport: `(copy of the viewport)`.
const LENS: usize = 0x2B48A0;
/// How it begins, in whole instructions that work anywhere.
const START: [u8; 15] = [
    0x48, 0x8B, 0xC4, 0x48, 0x89, 0x58, 0x10, 0x48, 0x89, 0x68, 0x18, 0x48, 0x89, 0x70, 0x20,
];

const IS_VR_ON: usize = 0x975E4C;
const IS_HDR_ON: usize = 0x9770DC;

/// The engine has room for nine beside the game's own, but each one costs a whole picture.
const MOST_INSETS: usize = 4;

type Lens = unsafe extern "C" fn(usize) -> i64;

/// The engine's numbers for an inset that it draws.
#[derive(Clone, Copy)]
struct Shown {
    viewport: c_int,
    view: c_int,
}

struct Inset {
    script: ScriptId,
    picture: Picture,
    /// Where it was seen from last
    camera: Camera,
    shown: Option<Shown>,
}

/// The engine's function, once the hook has led it to its own.
static LENS_BEFORE: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static INSETS: RefCell<BTreeMap<u32, Inset>> = const { RefCell::new(BTreeMap::new()) };
    /// Whether the engine draws insets in its current call, and scripts' drawings go into each view.
    static IS_PAINTING: Cell<bool> = const { Cell::new(false) };
}

fn hook() -> Result<(), Refusal> {
    if LENS_BEFORE.load(Relaxed) != 0 {
        return Ok(());
    }
    // SAFETY: an event is open, so this is a known game on its main thread. `lens` fits the
    // function, and scripts never run while the engine draws.
    let before = unsafe { game::detour(game::base() + LENS, &START, lens as *const () as usize) }
        .map_err(|error| {
        Refusal::Failed(format!("the game's views can't be hooked: {error}"))
    })?;
    LENS_BEFORE.store(before, Relaxed);
    Ok(())
}

/// The world is drawn into one viewport, and its depth is still there: the next one clears that of
/// the whole screen.
unsafe extern "C" fn lens(viewport: usize) -> i64 {
    // SAFETY: nothing can call this before `hook` has stored the original, as it runs on the same
    // thread.
    let answer = unsafe {
        let before: Lens = std::mem::transmute(LENS_BEFORE.load(Relaxed));
        before(viewport)
    };
    if IS_PAINTING.get() {
        // SAFETY: the engine passes a viewport.
        protect("drawing in the world", || unsafe {
            crate::draw_into_view(viewport);
        });
    }
    answer
}

fn is_on(switch: usize) -> bool {
    // SAFETY: static data; the callers have an open event.
    unsafe { game::read::<c_int>(switch) != 0 }
}

/// The parts of the screen from the left, the right, the top and the bottom.
fn area(picture: &Picture, screen_width: f32) -> [f32; 4] {
    let Picture {
        corner,
        width,
        height,
        ..
    } = *picture;
    let across = |x: f32| (x / screen_width).clamp(0.0, 1.0);
    let down = |y: f32| (y / SCREEN_HEIGHT).clamp(0.0, 1.0);
    [
        across(corner.x),
        across(corner.x + width),
        down(corner.y),
        down(corner.y + height),
    ]
}

/// The picture, if it makes sense.
fn check(picture: &Picture) -> Result<Picture, Refusal> {
    const FAR_AWAY: f32 = 100_000.0;
    let from = viewpoint::check(&picture.from)?;
    for length in [picture.width, picture.height] {
        vehicle::check_range(length, 1.0..=FAR_AWAY)?;
    }
    for place in [picture.corner.x, picture.corner.y] {
        vehicle::check_range(place, -FAR_AWAY..=FAR_AWAY)?;
    }
    if !state::is_open() {
        return Err("there is no world to show outside an event".into());
    }
    Ok(Picture { from, ..*picture })
}

pub fn create(script: ScriptId, picture: &Picture) -> Result<u32, Refusal> {
    let picture = check(picture)?;
    let from = &picture.from;
    let camera = viewpoint::find(from).ok_or_else(|| viewpoint::missing(from))?;
    if is_on(IS_VR_ON) {
        return Err("a VR headset shows no second picture".into());
    }
    if INSETS.with_borrow(BTreeMap::len) >= MOST_INSETS {
        return Err(Refusal::Failed(format!(
            "there are {MOST_INSETS} second pictures already"
        )));
    }
    hook()?;
    let number = objects::next_number();
    let inset = Inset {
        script,
        picture,
        camera,
        shown: None,
    };
    INSETS.with_borrow_mut(|insets| insets.insert(number, inset));
    Ok(number)
}

pub fn set(script: ScriptId, number: u32, picture: &Picture) -> Result<(), Refusal> {
    let is_own = INSETS.with_borrow(|insets| {
        insets
            .get(&number)
            .is_some_and(|inset| inset.script == script)
    });
    if !is_own {
        return Err("the second picture is gone".into());
    }
    let picture = check(picture)?;
    INSETS.with_borrow_mut(|insets| {
        if let Some(inset) = insets.get_mut(&number) {
            inset.picture = picture;
        }
    });
    Ok(())
}

/// Makes a viewport with a view, if the engine has room.
fn make() -> Option<Shown> {
    let (mut viewport, mut view): (c_int, c_int) = (0, 0);
    // SAFETY: the engine writes a number each. The callers give the viewport its area before the
    // next picture.
    unsafe {
        if game::engine()(CREATE_VIEW, &raw mut view) != 0 {
            return None;
        }
        if game::engine()(CREATE_VIEWPORT, &raw mut viewport) != 0 {
            game::engine()(FREE_VIEW, view);
            return None;
        }
        game::engine()(SHOW, viewport, view);
    }
    Some(Shown { viewport, view })
}

fn drop_shown(shown: Shown) {
    // SAFETY: both were made by `make`.
    unsafe {
        game::engine()(FREE_VIEWPORT, shown.viewport);
        game::engine()(FREE_VIEW, shown.view);
    }
}

fn forget_shown(number: u32) -> Option<Shown> {
    INSETS.with_borrow_mut(|insets| insets.get_mut(&number)?.shown.take())
}

/// Whether the game has its own viewport, which must be the engine's first.
fn has_main() -> bool {
    // SAFETY: static data.
    unsafe { game::read::<c_int>(scene::VIEWPORTS) != 0 }
}

/// Right before the engine draws the world, and after the game has posed the karts.
pub fn show() {
    if INSETS.with_borrow(BTreeMap::is_empty) {
        IS_PAINTING.set(false);
        return;
    }
    if is_on(IS_VR_ON) || !has_main() {
        hide();
        return;
    }
    let screen_width = screen::width();
    // SAFETY: static data.
    let [near, far] = [NEAR, FAR].map(|part| unsafe { game::read::<f32>(scene::VIEWPORTS + part) });
    let insets: Vec<_> = INSETS.with_borrow(|insets| {
        insets
            .iter()
            .map(|(number, inset)| (*number, inset.picture, inset.camera, inset.shown))
            .collect()
    });
    for (number, picture, camera, shown) in insets {
        let [left, right, top, bottom] = area(&picture, screen_width).map(f64::from);
        if left >= right || top >= bottom {
            // Outside the screen
            if let Some(shown) = forget_shown(number) {
                drop_shown(shown);
            }
            continue;
        }
        let Some(shown) = shown.or_else(make) else {
            continue;
        };
        let mut camera = viewpoint::find(&picture.from).unwrap_or(camera);
        INSETS.with_borrow_mut(|insets| {
            if let Some(inset) = insets.get_mut(&number) {
                (inset.camera, inset.shown) = (camera, Some(shown));
            }
        });
        if picture.is_mirrored {
            camera.pose.right = camera.pose.right * -1.0;
        }
        // SAFETY: the viewport exists, and the calls take these arguments.
        unsafe {
            let call = game::engine();
            call(
                SET_AREA,
                shown.viewport,
                left,
                right,
                top,
                bottom,
                f64::from(near),
                f64::from(far),
            );
            call(
                SET_MIRRORED,
                shown.viewport,
                c_int::from(picture.is_mirrored),
            );
        }
        camera::send(shown.view, &camera);
    }
    // With HDR the engine draws into a picture of its own, on which the painter can't
    IS_PAINTING.set(!is_on(IS_HDR_ON));
}

/// Whether the scripts' drawings are already in the pictures that the engine has just drawn.
pub fn has_painted() -> bool {
    IS_PAINTING.take()
}

/// Takes all of them away from the engine until the next picture.
fn hide() {
    IS_PAINTING.set(false);
    let shown: Vec<_> = INSETS.with_borrow_mut(|insets| {
        insets
            .values_mut()
            .filter_map(|inset| inset.shown.take())
            .collect()
    });
    shown.into_iter().for_each(drop_shown);
}

/// The game makes and frees its own viewport and view with every screen. It counts on the numbers
/// of the first ones, so it must never find those of an inset there.
pub fn change(id: u32) {
    const GAMES_OWN: [c_int; 4] = [CREATE_VIEWPORT, FREE_VIEWPORT, CREATE_VIEW, FREE_VIEW];
    if GAMES_OWN.contains(&(id as c_int)) {
        hide();
    }
}

fn free_all(fits: impl Fn(ScriptId, u32) -> bool) {
    let gone: Vec<_> = INSETS.with_borrow_mut(|insets| {
        insets
            .extract_if(.., |number, inset| fits(inset.script, *number))
            .collect()
    });
    for (_, inset) in gone {
        inset.shown.into_iter().for_each(drop_shown);
    }
}

/// Frees a second picture, if this script has it.
pub fn free(script: ScriptId, number: u32) {
    free_all(|owner, other| (owner, other) == (script, number));
}

/// Frees what a stopped script had.
pub fn remove(script: ScriptId) {
    free_all(|owner, _| owner == script);
}

/// The event closes.
pub fn close() {
    free_all(|_, _| true);
}

#[cfg(test)]
mod tests {
    use krp_script_hook_sdk::{Point, Viewpoint};

    use super::*;

    fn picture(width: f32) -> Picture {
        Picture {
            corner: Point { x: 480.0, y: 270.0 },
            width,
            height: 540.0,
            from: Viewpoint::Behind { kart: 1 },
            is_mirrored: false,
        }
    }

    #[test]
    fn a_rectangle_is_a_part_of_the_screen() {
        assert_eq!(area(&picture(960.0), 1920.0), [0.25, 0.75, 0.25, 0.75]);
        // It ends at the edge of the screen
        assert_eq!(area(&picture(9000.0), 1920.0), [0.25, 1.0, 0.25, 0.75]);
    }

    #[test]
    fn a_script_frees_only_its_own() {
        let inset = |script| Inset {
            script,
            picture: picture(100.0),
            camera: Camera::default(),
            shown: None,
        };
        let numbers = || INSETS.with_borrow(|insets| insets.keys().copied().collect::<Vec<_>>());
        INSETS.with_borrow_mut(|insets| insets.extend([(7, inset(1)), (8, inset(2))]));
        free(2, 7);
        assert_eq!(numbers(), [7, 8]);
        remove(1);
        assert_eq!(numbers(), [8]);
        close();
        assert_eq!(numbers(), []);
    }

    #[test]
    fn without_an_event_there_is_nothing_to_show() {
        assert!(create(1, &picture(100.0)).is_err());
        assert!(create(1, &picture(f32::NAN)).is_err());
        assert!(set(1, 7, &picture(100.0)).is_err());
        change(CREATE_VIEWPORT as u32);
        close();
    }
}
