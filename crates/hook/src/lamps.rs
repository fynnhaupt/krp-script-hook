//! Lamps that scripts put into the world. The engine's record of a light is from
//! `docs/research/effects-and-weather.md`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::c_int;

use krp_script_hook_sdk::LampLight;
use krp_script_hook_sdk::abi::ScriptId;

use crate::vehicle::{self, FAR, Refusal};
use crate::{game, objects, state};

const CREATE: c_int = 182;
const FREE: c_int = 183;
const POINT: c_int = 1;
const SPOT: c_int = 2;

/// The number that the sun has to get
const SUN: c_int = 0;

const RECORDS: usize = 0x96F540;
const RECORD_SIZE: usize = 60;

/// The engine has 100 lights, with the sun.
const MOST_LAMPS: usize = 64;
const MOST_COLOR: f32 = 100.0;
/// The part of a beam that has the full strength
const INNER: f32 = 0.7;

/// The engine's record of a light.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Record {
    is_on: c_int,
    kind: c_int,
    position: [f32; 3],
    /// 1 divided by the square of the distance with the full strength
    weakening: f32,
    /// Towards the lamp
    direction: [f32; 3],
    color: [f32; 3],
    /// The cosines of half the angles
    inner: f32,
    outer: f32,
    falloff: f32,
}

impl Record {
    fn new(light: &LampLight) -> Result<Self, Refusal> {
        let LampLight {
            position,
            color,
            radius,
            direction,
            angle,
        } = *light;
        vehicle::check_vector(position, FAR)?;
        vehicle::check_range(radius, 0.01..=1000.0)?;
        vehicle::check_range(angle, 0.0..=180.0)?;
        let color = [color.red, color.green, color.blue];
        for part in color {
            vehicle::check_range(part, 0.0..=MOST_COLOR)?;
        }
        let mut record = Self {
            is_on: 1,
            kind: POINT,
            position: [position.x, position.y, position.z],
            weakening: 1.0 / (radius * radius),
            direction: [0.0, 1.0, 0.0],
            color,
            inner: 0.0,
            outer: 0.0,
            falloff: 0.0,
        };
        if angle > 0.0 {
            let length = direction.length();
            if !(length > 1e-6 && length.is_finite()) {
                return Err("a lamp with an angle needs a direction".into());
            }
            let back = direction * (-1.0 / length);
            let half = angle.to_radians() / 2.0;
            record.kind = SPOT;
            record.direction = [back.x, back.y, back.z];
            record.inner = (half * INNER).cos();
            record.outer = half.cos();
            record.falloff = 1.0;
        }
        Ok(record)
    }
}

thread_local! {
    /// The scripts' lamps with the engine's numbers for them.
    static LAMPS: RefCell<BTreeMap<u32, (ScriptId, c_int)>> = RefCell::default();
}

fn write(light: c_int, record: Record) {
    // SAFETY: the engine gave this number, so the record is one of its table, which is static data.
    unsafe { game::write(RECORDS + RECORD_SIZE * light as usize, record) };
}

fn create_light(kind: c_int) -> Option<c_int> {
    let mut handle: c_int = 0;
    // SAFETY: the engine writes a number.
    let failed = unsafe { game::engine()(CREATE, &raw mut handle, kind) };
    (failed == 0).then_some(handle)
}

fn free_light(handle: c_int) {
    // SAFETY: the engine gave this number.
    unsafe { game::engine()(FREE, handle) };
}

/// Creates a light, but never the first of the engine's: it takes the direction of all shadows from
/// that one, so it must stay free for the sun, which comes only after the event has opened.
fn beside_sun(create: impl Fn() -> Option<c_int>, free: impl Fn(c_int)) -> Option<c_int> {
    let first = create()?;
    if first != SUN {
        return Some(first);
    }
    let next = create();
    free(first);
    next
}

pub fn create(script: ScriptId, light: &LampLight) -> Result<u32, Refusal> {
    let record = Record::new(light)?;
    if !state::is_open() {
        return Err("a lamp needs an event or a replay".into());
    }
    if LAMPS.with_borrow(BTreeMap::len) >= MOST_LAMPS {
        return Err(Refusal::Failed(format!(
            "there are {MOST_LAMPS} lamps already"
        )));
    }
    let handle = beside_sun(|| create_light(record.kind), free_light)
        .ok_or("the game has no room for another lamp")?;
    write(handle, record);
    let number = objects::next_number();
    LAMPS.with_borrow_mut(|lamps| lamps.insert(number, (script, handle)));
    Ok(number)
}

pub fn set(script: ScriptId, number: u32, light: &LampLight) {
    let lamp = LAMPS.with_borrow(|lamps| lamps.get(&number).copied());
    if let (Some((owner, handle)), Ok(record)) = (lamp, Record::new(light))
        && owner == script
    {
        write(handle, record);
    }
}

fn free_all(fits: impl Fn(ScriptId, u32) -> bool) {
    let gone: Vec<_> = LAMPS.with_borrow_mut(|lamps| {
        lamps
            .extract_if(.., |number, (owner, _)| fits(*owner, *number))
            .collect()
    });
    for (_, (_, handle)) in gone {
        free_light(handle);
    }
}

/// Frees a lamp, if this script has it.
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

/// Switches all lamps.
fn switch(is_on: bool) {
    LAMPS.with_borrow(|lamps| {
        for (_, handle) in lamps.values() {
            let place = RECORDS + RECORD_SIZE * *handle as usize;
            // SAFETY: as in `write`; it is the first field.
            unsafe { game::write(place, c_int::from(is_on)) };
        }
    });
}

/// Runs something while all lamps are off.
pub fn darken(run: impl FnOnce()) {
    switch(false);
    run();
    switch(true);
}

/// For every frame: switches on what a crash in [`darken`] has left off, as the engine would give
/// its place to another light.
pub fn frame() {
    switch(true);
}

#[cfg(test)]
mod tests {
    use krp_script_hook_sdk::{Color, Vec3};

    use super::*;

    const LIGHT: LampLight = LampLight {
        position: Vec3::new(1.0, 2.0, 3.0),
        color: Color::rgb(4.0, 3.0, 2.0),
        radius: 5.0,
        direction: Vec3::new(0.0, -2.0, 0.0),
        angle: 0.0,
    };

    #[test]
    fn a_lamp_has_the_layout_of_the_engine() {
        assert_eq!(size_of::<Record>(), RECORD_SIZE);
        assert_eq!(std::mem::offset_of!(Record, weakening), 20);
        assert_eq!(std::mem::offset_of!(Record, color), 36);
        assert_eq!(std::mem::offset_of!(Record, falloff), 56);
        let lamp = Record::new(&LIGHT).unwrap();
        assert_eq!((lamp.kind, lamp.weakening), (POINT, 0.04));
    }

    #[test]
    fn a_beam_has_a_direction_and_two_angles() {
        let beam = Record::new(&LampLight {
            angle: 90.0,
            ..LIGHT
        })
        .unwrap();
        assert_eq!((beam.kind, beam.direction), (SPOT, [0.0, 1.0, 0.0]));
        assert!((beam.outer - 45.0_f32.to_radians().cos()).abs() < 1e-6);
        assert!(beam.inner > beam.outer);
    }

    #[test]
    fn the_first_light_stays_free_for_the_sun() {
        for (size, before, lamp) in [
            (3, vec![], Some(1)),
            (3, vec![0], Some(1)),
            (3, vec![1], Some(2)),
            (1, vec![], None),
            (1, vec![0], None),
        ] {
            let taken = RefCell::new(before.clone());
            let create = || {
                let mut taken = taken.borrow_mut();
                let free = (0..size).find(|light| !taken.contains(light))?;
                taken.push(free);
                Some(free)
            };
            let made = beside_sun(create, |light| {
                taken.borrow_mut().retain(|one| *one != light)
            });
            assert_eq!(made, lamp, "{before:?}");
            assert_eq!(taken.borrow().contains(&SUN), before.contains(&SUN));
        }
    }

    #[test]
    fn refuses_what_is_no_light() {
        let wrong = [
            LampLight {
                radius: 0.0,
                ..LIGHT
            },
            LampLight {
                color: Color::rgb(f32::NAN, 0.0, 0.0),
                ..LIGHT
            },
            LampLight {
                angle: 40.0,
                direction: Vec3::default(),
                ..LIGHT
            },
        ];
        for light in wrong {
            assert!(Record::new(&light).is_err(), "{light:?}");
        }
        assert!(create(1, &LIGHT).is_err(), "there is no event");
        set(1, 1, &LIGHT);
        close();
    }
}
