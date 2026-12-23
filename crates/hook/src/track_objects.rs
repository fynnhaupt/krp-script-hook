//! The objects of the track, such as cones and barriers: moves and hides them for scripts, and puts
//! them back. What is drawn and what karts run into are separate things in the engine, so both move.
//! From `docs/research/physics-worlds.md`, "Track objects".

use std::cell::RefCell;
use std::ffi::c_int;
use std::mem::transmute;

use krp_script_hook_host::ansi;
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Pose, Text, TrackObject, Vec3};

use crate::objects::{self, in_world, read};
use crate::vehicle::{self, Refusal};
use crate::{camera, game, state};

// In the physics world
const TYPE_COUNT: usize = 0x1830;
const TYPES: usize = 0x1834;
const TYPE_SIZE: usize = 136;
const PLACED_COUNT: usize = 0x32C4;
const PLACED: usize = 0x32D0;
const PLACED_SIZE: usize = 64;
const SOFT_COUNT: usize = 0x14E8;
const SOFT: usize = 0x14F0;
const SOFT_SIZE: usize = 232;

// In a type
const NAME_SIZE: usize = 100;
const BOX_COUNT: usize = 100;
const SOFTNESS: usize = 132;
/// In a placed object: the space with its boxes. Only set for hard objects that have some.
const SPACE: usize = 0x20;

// In a soft object
const MIDDLE: usize = 0x8;
const UP: usize = 0x14;
const FORWARD: usize = 0x20;

/// The engine's models of the placed objects, in the same order.
const MODEL_COUNT: usize = 0x8F28C8;
const MODELS: usize = 0x8F28D0;
/// In a model.
const MATRIX: usize = 284;

// In the physics engine
const FIRST_GEOM: usize = 0x88;
const NEXT_GEOM: usize = 0x38;
const GEOM_PLACE: usize = 0x28;
const SWITCH_ON: usize = 0x30F6B0;
const SWITCH_OFF: usize = 0x30F6C0;
/// Works out a soft object's bounds from its place.
const FINISH_SOFT: usize = 0x2557B0;

/// Where a soft object goes that nothing should drive through.
const AWAY: Vec3 = Vec3::new(0.0, -10_000.0, 0.0);

/// What an object is made of, in the engine and its physics.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Parts {
    model: c_int,
    /// Null if karts don't run into it
    space: usize,
    /// Null if it doesn't slow karts down
    soft: usize,
}

#[derive(Clone)]
struct Held {
    script: ScriptId,
    index: i32,
    parts: Parts,
    /// Where it belongs
    home: Pose,
    geoms: Vec<(usize, Pose)>,
    soft: Option<Pose>,
    is_hidden: bool,
}

thread_local! {
    static HELD: RefCell<Vec<Held>> = const { RefCell::new(vec![]) };
}

/// A kind of object, as far as it matters here.
#[derive(Clone, Copy)]
struct Kind {
    has_boxes: bool,
    is_soft: bool,
}

/// The places in the list of soft objects of those that are, by the kinds of all objects in their
/// order. The track's own soft blocks come before them.
fn soft_places(kinds: &[Kind], soft_count: usize) -> Option<Vec<Option<usize>>> {
    let is_listed = |kind: &Kind| kind.has_boxes && kind.is_soft;
    let mut next = soft_count.checked_sub(kinds.iter().filter(|kind| is_listed(kind)).count())?;
    let places = kinds.iter().map(|kind| {
        is_listed(kind).then(|| {
            next += 1;
            next - 1
        })
    });
    Some(places.collect())
}

fn address(offset: usize) -> usize {
    game::base() + objects::WORLD + offset
}

/// All objects with their names, or none if the engine's lists don't fit together.
fn objects() -> Vec<(Text<128>, Parts)> {
    if !state::is_open() {
        return vec![];
    }
    let count = |offset| in_world::<c_int>(offset).max(0) as usize;
    let (types, placed, soft_count) = (count(TYPE_COUNT), count(PLACED_COUNT), count(SOFT_COUNT));
    let (list, soft): (usize, usize) = (in_world(PLACED), in_world(SOFT));
    // SAFETY: static data.
    let (models, model_count) = unsafe {
        (
            game::read::<usize>(MODELS),
            game::read::<c_int>(MODEL_COUNT),
        )
    };
    if list == 0 || models == 0 || usize::try_from(model_count) != Ok(placed) {
        return vec![];
    }
    // SAFETY: the track is open, so the lists have the lengths they say.
    let found: Option<Vec<_>> = (0..placed)
        .map(|index| unsafe {
            let object = list + PLACED_SIZE * index;
            let kind = usize::try_from(read::<c_int>(object)).ok()?;
            let kind = (kind < types).then(|| address(TYPES) + TYPE_SIZE * kind)?;
            let name: [u8; NAME_SIZE] = read(kind);
            let kind = Kind {
                has_boxes: read::<c_int>(kind + BOX_COUNT) > 0,
                is_soft: read::<c_int>(kind + SOFTNESS) != 0,
            };
            let is_hard = kind.has_boxes && !kind.is_soft;
            let parts = Parts {
                model: read(models + 4 * index),
                space: if is_hard { read(object + SPACE) } else { 0 },
                soft: 0,
            };
            Some((Text::from(ansi::text(&name).as_str()), parts, kind))
        })
        .collect();
    let Some(found) = found else { return vec![] };
    let kinds: Vec<_> = found.iter().map(|(.., kind)| *kind).collect();
    let Some(places) = soft_places(&kinds, soft_count) else {
        return vec![];
    };
    found
        .into_iter()
        .zip(places)
        .map(|((name, parts, _), place)| {
            let soft = place.map_or(0, |place| soft + SOFT_SIZE * place);
            (name, Parts { soft, ..parts })
        })
        .collect()
}

fn model_pose(model: c_int) -> Option<Pose> {
    let model = objects::find_model(model)?;
    // SAFETY: the model exists.
    Some(camera::pose(&unsafe { read(model + MATRIX) }))
}

pub fn list() -> Vec<TrackObject> {
    let is_hidden = |index: i32| {
        HELD.with_borrow(|held| {
            held.iter()
                .any(|held| held.index == index && held.is_hidden)
        })
    };
    let objects = objects().into_iter().zip(0..);
    objects
        .filter_map(|((name, parts), index)| {
            Some(TrackObject {
                index,
                name,
                pose: model_pose(parts.model)?,
                is_solid: parts.space != 0,
                is_soft: parts.soft != 0,
                is_hidden: is_hidden(index),
            })
        })
        .collect()
}

/// The boxes of an object and where they are.
fn geoms(space: usize) -> Vec<(usize, Pose)> {
    /// No object has more
    const MOST: usize = 8;
    let mut geoms = vec![];
    if space == 0 {
        return geoms;
    }
    // SAFETY: the space exists as long as the track. Each geom leads to the next and to its place:
    // the position in four numbers, and three rows with the axes.
    unsafe {
        let mut geom: usize = read(space + FIRST_GEOM);
        while geom != 0 && geoms.len() < MOST {
            let [position, x, y, z]: [[f32; 4]; 4] = read(read::<usize>(geom + GEOM_PLACE));
            let axis = |index: usize| Vec3::new(x[index], y[index], z[index]);
            let pose = Pose {
                right: axis(0),
                up: axis(1),
                forward: axis(2),
                position: Vec3::new(position[0], position[1], position[2]),
            };
            geoms.push((geom, pose));
            geom = read(geom + NEXT_GEOM);
        }
    }
    geoms
}

/// Where something is that belongs to an object, after that has moved from its home.
fn moved(part: &Pose, home: &Pose, to: &Pose) -> Pose {
    let turn = |axis: Vec3| {
        to.right * axis.dot(home.right)
            + to.up * axis.dot(home.up)
            + to.forward * axis.dot(home.forward)
    };
    Pose {
        right: turn(part.right),
        up: turn(part.up),
        forward: turn(part.forward),
        position: to.position + turn(part.position - home.position),
    }
}

fn soft_pose(soft: usize) -> Pose {
    // SAFETY: the entry exists as long as the track.
    let [position, up, forward] = [MIDDLE, UP, FORWARD].map(|place| unsafe { read(soft + place) });
    Pose {
        right: vehicle::cross(up, forward),
        up,
        forward,
        position,
    }
}

fn place_soft(soft: usize, pose: &Pose) {
    // SAFETY: as above, and the function takes an entry.
    unsafe {
        for (place, vector) in [
            (MIDDLE, pose.position),
            (UP, pose.up),
            (FORWARD, pose.forward),
        ] {
            ((soft + place) as *mut Vec3).write_unaligned(vector);
        }
        let finish: unsafe extern "C" fn(usize) -> i64 = transmute(game::base() + FINISH_SOFT);
        finish(soft);
    }
}

fn switch(geom: usize, is_on: bool) {
    let function = if is_on { SWITCH_ON } else { SWITCH_OFF };
    // SAFETY: the geom exists, and the functions take one.
    unsafe {
        let switch: unsafe extern "C" fn(usize) = transmute(game::base() + function);
        switch(geom);
    }
}

impl Held {
    fn new(script: ScriptId, index: i32, parts: Parts) -> Option<Self> {
        Some(Self {
            script,
            index,
            parts,
            home: model_pose(parts.model)?,
            geoms: geoms(parts.space),
            soft: (parts.soft != 0).then(|| soft_pose(parts.soft)),
            is_hidden: false,
        })
    }

    /// Puts it somewhere, or hides it.
    fn put(&self, to: Option<&Pose>) {
        objects::hide(self.parts.model, to.is_none());
        for (geom, home) in &self.geoms {
            if let Some(to) = to {
                objects::place_solid(*geom, &moved(home, &self.home, to));
            }
            switch(*geom, to.is_some());
        }
        if let Some(to) = to {
            objects::place_model(self.parts.model, to);
        }
        if let Some(home) = &self.soft {
            let pose = match to {
                Some(to) => moved(home, &self.home, to),
                None => Pose {
                    position: AWAY,
                    ..*home
                },
            };
            place_soft(self.parts.soft, &pose);
        }
    }

    /// Puts it back, exactly as it was.
    fn put_back(&self) {
        self.put(Some(&self.home));
        for (geom, home) in &self.geoms {
            objects::place_solid(*geom, home);
        }
        if let Some(home) = &self.soft {
            place_soft(self.parts.soft, home);
        }
    }
}

pub fn hold(script: ScriptId, index: i32, pose: Option<&Pose>) -> Result<(), Refusal> {
    let pose = pose.map(vehicle::check_pose).transpose()?;
    let owner = HELD.with_borrow(|held| {
        let mut held = held.iter().filter(|held| held.index == index);
        held.next().map(|held| held.script)
    });
    match owner {
        Some(owner) if owner != script => return Err(Refusal::Taken(owner)),
        Some(_) => {}
        None => {
            let parts = usize::try_from(index).ok().and_then(|index| {
                let (_, parts) = objects().into_iter().nth(index)?;
                Some(parts)
            });
            let held = parts
                .and_then(|parts| Held::new(script, index, parts))
                .ok_or_else(|| Refusal::Failed(format!("the track has no object {index}")))?;
            HELD.with_borrow_mut(|all| all.push(held));
        }
    }
    // A copy, or the list would stay borrowed after a crash in the engine, and nothing would be put
    // back
    let held = HELD.with_borrow_mut(|held| {
        let held = held.iter_mut().find(|held| held.index == index)?;
        held.is_hidden = pose.is_none();
        Some(held.clone())
    });
    if let Some(held) = held {
        held.put(pose.as_ref());
    }
    Ok(())
}

fn put_back(fits: impl Fn(&Held) -> bool) {
    let released: Vec<_> =
        HELD.with_borrow_mut(|held| held.extract_if(.., |held| fits(held)).collect());
    released.iter().for_each(Held::put_back);
}

pub fn release(script: ScriptId, index: i32) {
    put_back(|held| (held.script, held.index) == (script, index));
}

/// Puts back what a stopped script had.
pub fn release_all(script: ScriptId) {
    put_back(|held| held.script == script);
}

/// Puts everything back before the track closes, as the game may keep it for the next event.
pub fn close() {
    put_back(|_| true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_soft_objects_behind_those_of_the_track() {
        let kind = |has_boxes, is_soft| Kind { has_boxes, is_soft };
        let (cone, bale, marshal) = (kind(true, true), kind(true, false), kind(false, true));
        let kinds = [cone, bale, marshal, cone];
        // Three of the track's own come first
        let places = soft_places(&kinds, 5).unwrap();
        assert_eq!(places, [Some(3), None, None, Some(4)]);
        // The lists don't fit together
        assert!(soft_places(&kinds, 1).is_none());
    }

    #[test]
    fn boxes_move_along_with_their_object() {
        let home = Pose::upright(Vec3::new(10.0, 0.0, 5.0), 0.0);
        let part = Pose::upright(Vec3::new(10.0, 0.5, 6.0), 0.0);
        let to = Pose::upright(Vec3::new(0.0, 1.0, 0.0), 90.0);
        let there = moved(&part, &home, &to);
        let close = |a: Vec3, b: Vec3| assert!((a - b).length() < 1e-5, "{a:?} {b:?}");
        close(there.position, Vec3::new(1.0, 1.5, 0.0));
        close(there.forward, Vec3::new(1.0, 0.0, 0.0));
        let same = moved(&part, &home, &home);
        close(same.position, part.position);
        close(same.right, part.right);
    }

    #[test]
    fn an_object_has_one_owner() {
        HELD.with_borrow_mut(|held| {
            held.push(Held {
                script: 1,
                index: 3,
                parts: Parts {
                    model: 0,
                    space: 0,
                    soft: 0,
                },
                home: Pose::default(),
                geoms: vec![],
                soft: None,
                is_hidden: false,
            });
        });
        let taken = hold(2, 3, Some(&Pose::default()));
        assert!(matches!(taken, Err(Refusal::Taken(1))));
        // Not by a script that doesn't have it
        release(2, 3);
        release_all(2);
        assert_eq!(HELD.take().len(), 1);
    }

    #[test]
    fn without_a_track_there_is_nothing_to_move() {
        assert!(list().is_empty());
        assert!(hold(1, 0, Some(&Pose::default())).is_err());
        assert!(hold(1, 0, None).is_err());
        assert!(hold(1, -1, None).is_err());
        release(1, 0);
        close();
    }
}
