//! What the game shows over the world, and how the player sees it. Addresses are from
//! `docs/research/ui.md`, `camera.md` and `profile-and-config.md`.
//!
//! Most of it are the player's own settings, which the game saves to the profile: when the player
//! confirms the options, and when the track closes. So a script's values are in their place only
//! while the game draws the track, and the player's are back before anything else runs.

use std::cell::{Cell, RefCell};

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{HudPart, ViewValue};

use crate::game::{self, EngineCall};
use crate::vehicle::{self, Refusal};
use crate::{camera, state};

/// Begins the drawing of the track. The game reads no setting before it.
const DRAW_BEGINS: u32 = 164;
/// The plugins may draw: the game's own drawing over the world is done.
const DRAW_ENDS: u32 = 948;
/// The game sends whether to show the frame rate in every frame.
const FRAME_RATE: u32 = 20;
/// Draws a picture over the world, given by its handle.
const PICTURE: u32 = 235;
/// Centres the mouse. The game does so right after the player's key has changed the view.
const VIEW_CHANGED: u32 = 711;

const HIDE_NAMES: usize = 0x66DE7C;
/// Whether flags always show on the HUD. If not, they do where no marshal's flag is near.
const FLAGS_ON_HUD: usize = 0x66DE78;
/// Names and pictures of the flags, up to a name that is null.
const FLAG_PICTURES: usize = 0x3EB980;
const MOST_FLAGS: usize = 16;
const DASH_IN_COCKPIT: usize = 0x66E080;
/// How many pages the dash on the HUD has. Without any, the game draws nothing of it.
const DASH_PAGES: usize = 0x9501AC;

/// Which view the player has chosen for driving: 0 is the cockpit, 1 behind the kart. From inside,
/// the driver has no head and the visor's dirt lies over the picture.
const CHOSEN_VIEW: usize = 0x408860;
const BEHIND: u32 = 1;
const FIELD_OF_VIEW: usize = 0x66E040;
/// How much the driver's head shifts to the side, up, and forward, and how much it nods.
const HEAD_MOVEMENTS: [usize; 4] = [0x66E04C, 0x66E050, 0x66E054, 0x66E058];
const CORNER_LOOK: usize = 0x66E064;
/// Hides the driver too.
const HIDE_WHEEL: usize = 0x66E078;
const HIDE_DRIVER: usize = 0x66E07C;

/// What scripts hold, each with its owner.
struct Held<Key, Value>(Vec<(ScriptId, Key, Value)>);

impl<Key: Copy + PartialEq, Value: Copy> Held<Key, Value> {
    fn get(&self, key: Key) -> Option<Value> {
        let mut all = self.0.iter();
        all.find(|(_, other, _)| *other == key)
            .map(|(_, _, value)| *value)
    }

    fn hold(&mut self, script: ScriptId, key: Key, value: Value) -> Result<(), Refusal> {
        vehicle::hold(&mut self.0, script, key, value)
    }

    fn release(&mut self, script: ScriptId, key: Key) {
        self.0
            .retain(|(owner, other, _)| (*owner, *other) != (script, key));
    }

    fn remove(&mut self, script: ScriptId) {
        self.0.retain(|(owner, ..)| *owner != script);
    }
}

/// One of the game's settings, as its bits.
type Setting = (usize, u32);

/// A setting that has a script's value while the game draws.
#[derive(Clone, Copy)]
struct Changed {
    place: usize,
    value: u32,
    before: u32,
}

thread_local! {
    static HUD: RefCell<Held<HudPart, bool>> = const { RefCell::new(Held(vec![])) };
    static VALUES: RefCell<Held<ViewValue, f32>> = const { RefCell::new(Held(vec![])) };
    /// The settings for the next picture of the track. Empty while the track isn't open, as the
    /// game also makes the engine call that begins the drawing while it opens it, and then loads
    /// the settings.
    static NEXT: RefCell<Vec<Setting>> = const { RefCell::new(vec![]) };
    static CHANGED: RefCell<Vec<Changed>> = const { RefCell::new(vec![]) };
    static HIDES_FLAGS: Cell<bool> = const { Cell::new(false) };
    static SHOWS_FRAME_RATE: Cell<Option<bool>> = const { Cell::new(None) };
}

pub fn hold_hud(script: ScriptId, part: HudPart, is_shown: bool) -> Result<(), Refusal> {
    if !HudPart::ALL.contains(&part) {
        return Err(Refusal::Failed(format!("there is no {part:?}")));
    }
    HUD.with_borrow_mut(|held| held.hold(script, part, is_shown))
}

pub fn release_hud(script: ScriptId, part: HudPart) {
    HUD.with_borrow_mut(|held| held.release(script, part));
}

#[cfg(test)]
pub fn is_held_by(script: ScriptId, part: HudPart) -> bool {
    HUD.with_borrow(|held| {
        let mut all = held.0.iter();
        all.any(|(owner, held, _)| (*owner, *held) == (script, part))
    })
}

pub fn hold_value(script: ScriptId, value: ViewValue, amount: f32) -> Result<(), Refusal> {
    let (range, is_whole) = match value {
        ViewValue::VIEW | ViewValue::DRIVER | ViewValue::STEERING_WHEEL => (0.0..=1.0, true),
        ViewValue::CORNER_LOOK => (0.0..=2.0, true),
        ViewValue::FIELD_OF_VIEW => (1.0..=170.0, false),
        ViewValue::HEAD_MOVEMENT => (0.0..=10.0, false),
        _ => return Err(Refusal::Failed(format!("there is no {value:?}"))),
    };
    vehicle::check_range(amount, range)?;
    if is_whole {
        vehicle::check_whole(amount)?;
    }
    VALUES.with_borrow_mut(|held| held.hold(script, value, amount))
}

pub fn release_value(script: ScriptId, value: ViewValue) {
    VALUES.with_borrow_mut(|held| held.release(script, value));
}

pub fn remove(script: ScriptId) {
    HUD.with_borrow_mut(|held| held.remove(script));
    VALUES.with_borrow_mut(|held| held.remove(script));
}

/// What the settings have to be for what is held.
fn settings(
    hud: &Held<HudPart, bool>,
    values: &Held<ViewValue, f32>,
    is_camera_held: bool,
) -> Vec<Setting> {
    let mut settings = vec![];
    if let Some(is_shown) = hud.get(HudPart::NAMES) {
        settings.push((HIDE_NAMES, u32::from(!is_shown)));
    }
    if let Some(is_shown) = hud.get(HudPart::FLAGS) {
        settings.push((FLAGS_ON_HUD, u32::from(is_shown)));
    }
    match hud.get(HudPart::DASH) {
        Some(true) => settings.push((DASH_IN_COCKPIT, 1)),
        Some(false) => settings.push((DASH_PAGES, 0)),
        None => {}
    }
    // A script's camera is outside, where the kart has to look as from there
    let view = if is_camera_held {
        Some(BEHIND)
    } else {
        values.get(ViewValue::VIEW).map(|view| view as u32)
    };
    settings.extend(view.map(|view| (CHOSEN_VIEW, view)));
    if let Some(degrees) = values.get(ViewValue::FIELD_OF_VIEW) {
        settings.push((FIELD_OF_VIEW, degrees.to_bits()));
    }
    if let Some(amount) = values.get(ViewValue::HEAD_MOVEMENT) {
        settings.extend(HEAD_MOVEMENTS.map(|place| (place, amount.to_bits())));
    }
    if let Some(kind) = values.get(ViewValue::CORNER_LOOK) {
        settings.push((CORNER_LOOK, kind as u32));
    }
    for (value, place) in [
        (ViewValue::DRIVER, HIDE_DRIVER),
        (ViewValue::STEERING_WHEEL, HIDE_WHEEL),
    ] {
        if let Some(is_shown) = values.get(value) {
            settings.push((place, u32::from(is_shown == 0.0)));
        }
    }
    settings
}

/// After the scripts have run, before the picture is made.
pub fn frame() {
    end_drawing();
    let (settings, hides_flags, frame_rate) = HUD.with_borrow(|hud| {
        (
            VALUES.with_borrow(|values| settings(hud, values, camera::is_held())),
            hud.get(HudPart::FLAGS) == Some(false),
            hud.get(HudPart::FRAME_RATE),
        )
    });
    HIDES_FLAGS.set(hides_flags);
    SHOWS_FRAME_RATE.set(frame_rate);
    // The game draws only the open screen
    let is_on_track = !settings.is_empty() && state::is_track(&state::screen());
    NEXT.set(if is_on_track { settings } else { vec![] });
}

pub fn change(call: &mut EngineCall) -> bool {
    match call.id() {
        DRAW_BEGINS => begin_drawing(),
        VIEW_CHANGED => keep_view(),
        FRAME_RATE => {
            if let Some(is_shown) = SHOWS_FRAME_RATE.get() {
                call.set_int(0, i32::from(is_shown));
            }
        }
        PICTURE if HIDES_FLAGS.get() && is_flag(call.argument(0) as i32) => {
            call.answer = 0;
            return true;
        }
        DRAW_ENDS => end_drawing(),
        _ => {}
    }
    false
}

fn begin_drawing() {
    let next = NEXT.take();
    if next.is_empty() {
        return;
    }
    let changed = next.into_iter().map(|(place, value)| {
        // SAFETY: static data that the game itself changes on this thread.
        let before = unsafe { game::read(place) };
        // SAFETY: as above, and the game copes with the value: the player can choose it too, or it
        // is a number of pages, which only the dash's own drawing reads.
        unsafe { game::write(place, value) };
        Changed {
            place,
            value,
            before,
        }
    });
    let changed = changed.collect();
    CHANGED.set(changed);
}

/// Puts the player's settings back.
pub fn end_drawing() {
    for changed in CHANGED.take() {
        // SAFETY: static data; the value was there before.
        unsafe { game::write(changed.place, changed.before) };
    }
}

/// While a script holds the view, the player's key doesn't change it.
fn keep_view() {
    CHANGED.with_borrow(|all| {
        if let Some(view) = all.iter().find(|changed| changed.place == CHOSEN_VIEW) {
            // SAFETY: static data that the game has just written on this thread.
            unsafe { game::write(view.place, view.value) };
        }
    });
}

fn is_flag(picture: i32) -> bool {
    (0..MOST_FLAGS)
        .map(|index| FLAG_PICTURES + 16 * index)
        // SAFETY: static data, up to the null that ends it.
        .take_while(|row| unsafe { game::read::<usize>(*row) } != 0)
        // SAFETY: as above.
        .any(|row| unsafe { game::read::<i32>(row + 8) } == picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing<Key, Value>() -> Held<Key, Value> {
        Held(vec![])
    }

    #[test]
    fn nothing_held_changes_nothing() {
        assert_eq!(settings(&nothing(), &nothing(), false), []);
    }

    #[test]
    fn the_dash_has_a_setting_only_for_the_cockpit() {
        let dash = |is_shown| {
            let hud = Held(vec![(1, HudPart::DASH, is_shown)]);
            settings(&hud, &nothing(), false)
        };
        assert_eq!(dash(true), [(DASH_IN_COCKPIT, 1)]);
        assert_eq!(dash(false), [(DASH_PAGES, 0)]);
    }

    #[test]
    fn a_held_camera_goes_before_a_held_view() {
        let values = Held(vec![(1, ViewValue::VIEW, 0.0)]);
        assert_eq!(settings(&nothing(), &values, false), [(CHOSEN_VIEW, 0)]);
        assert_eq!(settings(&nothing(), &values, true), [(CHOSEN_VIEW, BEHIND)]);
    }

    #[test]
    fn each_part_has_one_owner() {
        assert_eq!(hold_hud(1, HudPart::DASH, false), Ok(()));
        assert_eq!(hold_hud(1, HudPart::DASH, true), Ok(()));
        assert_eq!(hold_hud(2, HudPart::DASH, true), Err(Refusal::Taken(1)));
        assert_eq!(hold_hud(2, HudPart::NAMES, true), Ok(()));
        release_hud(2, HudPart::DASH);
        assert_eq!(hold_hud(2, HudPart::DASH, true), Err(Refusal::Taken(1)));
        remove(1);
        assert_eq!(hold_hud(2, HudPart::DASH, true), Ok(()));
    }

    #[test]
    fn values_out_of_range_are_refused() {
        for (value, amount) in [
            (ViewValue::VIEW, 0.5),
            (ViewValue::VIEW, 2.0),
            (ViewValue::FIELD_OF_VIEW, 0.0),
            (ViewValue::FIELD_OF_VIEW, f32::NAN),
            (ViewValue::HEAD_MOVEMENT, -1.0),
            (ViewValue::CORNER_LOOK, 3.0),
            (ViewValue(99), 1.0),
        ] {
            assert!(hold_value(1, value, amount).is_err(), "{value:?} {amount}");
        }
        assert_eq!(hold_value(1, ViewValue::FIELD_OF_VIEW, 80.0), Ok(()));
    }
}
