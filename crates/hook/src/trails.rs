//! Trails of scripts. All of them share one of the engine's strip sets, of which there are only
//! ten: `docs/research/world-drawing.md`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_int;
use std::fs;
use std::path::{Path, PathBuf};

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Mount, Pose, TrailLook, Vec3};

use crate::anchors::Anchor;
use crate::particles::{check_color, color_code};
use crate::vehicle::{self, FAR, Refusal};
use crate::{ansi, game, objects, state};

const CREATE: c_int = 198;
const FREE: c_int = 199;
const FILL: c_int = 201;

/// The engine's strip sets, null where a place is free. A set's number is its place + 1.
const SETS: usize = 0x975600;
const SET_COUNT: usize = 10;
/// The places that stay free for the game, which makes the lines of a starting grid only later.
const KEPT_FREE: usize = 2;

const MOST_TRAILS: usize = 16;
const MOST_POINTS: usize = 500;
const MOST_SEGMENTS: usize = MOST_TRAILS * MOST_POINTS;
/// How far apart the points are that a kart draws.
const SPACING: f32 = 0.5;
/// A kart that moves further between two pictures was put elsewhere.
const JUMP: f32 = 10.0;

/// A white picture, 2 pixels wide and high: a strip needs one, and the game has none.
const WHITE: [u8; 34] = {
    let mut file = [0xFF; 34];
    let head = [0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 32, 8];
    let mut index = 0;
    while index < head.len() {
        file[index] = head[index];
        index += 1;
    }
    file
};

/// A piece of a strip, as the engine takes it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Segment {
    is_joined: c_int,
    before: [f32; 3],
    widths: [f32; 2],
    start: [f32; 3],
    end: [f32; 3],
    normals: [[f32; 3]; 2],
    colors: [u32; 2],
    texture: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
struct TrailPoint {
    at: Vec3,
    up: Vec3,
    /// In seconds
    age: f32,
    /// Nothing leads here from the point before.
    is_first: bool,
}

struct Trail {
    script: ScriptId,
    look: TrailLook,
    anchor: Anchor,
    points: VecDeque<TrailPoint>,
    /// The next point begins a new piece.
    is_ended: bool,
}

fn parts(vector: Vec3) -> [f32; 3] {
    [vector.x, vector.y, vector.z]
}

fn unit(vector: Vec3) -> Option<Vec3> {
    let length = vector.length();
    (length > 1e-4).then(|| vector * (1.0 / length))
}

impl Trail {
    fn new(script: ScriptId, look: TrailLook) -> Self {
        Self {
            script,
            look,
            anchor: Anchor::Nothing,
            points: VecDeque::new(),
            is_ended: true,
        }
    }

    fn add(&mut self, at: Vec3, up: Vec3) {
        if self.points.len() >= MOST_POINTS {
            self.points.pop_front();
        }
        let is_first = std::mem::take(&mut self.is_ended);
        self.points.push_back(TrailPoint {
            at,
            up,
            age: 0.0,
            is_first,
        });
    }

    /// Draws on to where the kart is, or breaks off without one.
    fn follow(&mut self, pose: Option<Pose>) {
        let Some(pose) = pose else {
            self.is_ended = true;
            return;
        };
        let (at, up) = (pose.position, pose.up);
        let Some(last) = (!self.is_ended)
            .then(|| self.points.back().copied())
            .flatten()
        else {
            self.is_ended = true;
            self.add(at, up);
            return;
        };
        if (at - last.at).length() > JUMP {
            self.is_ended = true;
            self.add(at, up);
            return;
        }
        // The last point goes along until it is far enough from the one before
        let before = self.points.iter().rev().nth(1);
        let goes_along =
            !last.is_first && before.is_some_and(|before| (last.at - before.at).length() < SPACING);
        if goes_along {
            self.points.pop_back();
        }
        self.add(at, up);
    }

    fn step(&mut self, seconds: f32) {
        for point in &mut self.points {
            point.age += seconds;
        }
        let life = self.look.life;
        while self.points.front().is_some_and(|point| point.age >= life) {
            self.points.pop_front();
        }
    }

    fn segments(&self) -> impl Iterator<Item = Segment> {
        let color = |point: &TrailPoint| {
            let left = (1.0 - point.age / self.look.life).clamp(0.0, 1.0);
            color_code(self.look.color.alpha(self.look.color.alpha * left))
        };
        let points = &self.points;
        (1..points.len()).filter_map(move |index| {
            let (start, end) = (&points[index - 1], &points[index]);
            if end.is_first {
                return None;
            }
            let ahead = unit(end.at - start.at)?;
            // The engine takes it for upright on the way, and would make the band narrower
            let upright = |up: Vec3| unit(up - ahead * up.dot(ahead));
            // Only read for a joined one. The first point of a piece has none before it, and what
            // is as good as the same point gives no direction
            let before = (index >= 2 && !start.is_first)
                .then(|| points[index - 2].at)
                .filter(|before| (start.at - *before).length() > 0.01);
            Some(Segment {
                is_joined: before.is_some().into(),
                before: before.map(parts).unwrap_or_default(),
                widths: [self.look.width; 2],
                start: parts(start.at),
                end: parts(end.at),
                normals: [parts(upright(start.up)?), parts(upright(end.up)?)],
                colors: [color(start), color(end)],
                texture: [0.0, 1.0],
            })
        })
    }
}

thread_local! {
    static TRAILS: RefCell<BTreeMap<u32, Trail>> = RefCell::default();
    /// The engine's number of the strip set, or `0` while there are no trails.
    static SET: Cell<c_int> = const { Cell::new(0) };
    /// The time that the next picture is further on.
    static ELAPSED: Cell<f32> = const { Cell::new(0.0) };
    static PICTURE: RefCell<PathBuf> = RefCell::default();
}

/// Sets where the hook can put the picture for the strips.
pub fn init(folder: &Path) {
    PICTURE.set(folder.join("white.tga"));
}

fn sets() -> [usize; SET_COUNT] {
    // SAFETY: static data.
    unsafe { game::read(SETS) }
}

fn make_set() -> Result<c_int, Refusal> {
    let before = sets();
    if before.iter().filter(|set| **set == 0).count() <= KEPT_FREE {
        return Err("the game has no room for trails".into());
    }
    let picture = PICTURE.with_borrow(Clone::clone);
    if fs::read(&picture).ok().as_deref() != Some(&WHITE) {
        fs::write(&picture, WHITE)
            .map_err(|error| Refusal::Failed(format!("{}: {error}", picture.display())))?;
    }
    let file = ansi::path(&picture).ok_or_else(|| {
        Refusal::Failed(format!("the game can't use the path {}", picture.display()))
    })?;
    let mut set: c_int = 0;
    let none: *const [f32; 3] = std::ptr::null();
    // SAFETY: the engine writes a number and reads a path that lives until the call returns. Null
    // for both corners is a set without bounds, for which the size of the cells doesn't count.
    let failed = unsafe {
        game::engine()(
            CREATE,
            &raw mut set,
            MOST_SEGMENTS as c_int,
            file.as_ptr(),
            1.0_f64,
            none,
            none,
            100.0_f64,
            0,
        )
    };
    if failed != 0 {
        // The engine leaves its place taken
        for (index, (before, after)) in before.into_iter().zip(sets()).enumerate() {
            if before == 0 && after != 0 {
                free_set(index as c_int + 1);
            }
        }
        return Err("the game can't make trails".into());
    }
    Ok(set)
}

fn free_set(set: c_int) {
    // SAFETY: a set has this number: the engine gave it, or its place in the table is taken.
    unsafe { game::engine()(FREE, set) };
}

fn check(look: &TrailLook) -> Result<(), Refusal> {
    check_color(look.color)?;
    vehicle::check_range(look.width, 0.001..=20.0)?;
    vehicle::check_range(look.life, 0.05..=600.0)
}

pub fn create(script: ScriptId, look: &TrailLook) -> Result<u32, Refusal> {
    check(look)?;
    if !state::is_open() {
        return Err("a trail needs an event or a replay".into());
    }
    if TRAILS.with_borrow(BTreeMap::len) >= MOST_TRAILS {
        return Err(Refusal::Failed(format!(
            "there are {MOST_TRAILS} trails already"
        )));
    }
    if SET.get() == 0 {
        SET.set(make_set()?);
    }
    let number = objects::next_number();
    TRAILS.with_borrow_mut(|trails| trails.insert(number, Trail::new(script, *look)));
    Ok(number)
}

fn change<R>(
    script: ScriptId,
    number: u32,
    change: impl FnOnce(&mut Trail) -> R,
) -> Result<R, Refusal> {
    TRAILS
        .with_borrow_mut(|trails| {
            let trail = trails.get_mut(&number)?;
            (trail.script == script).then(|| change(trail))
        })
        .ok_or_else(|| "the trail is gone".into())
}

pub fn set(script: ScriptId, number: u32, look: &TrailLook) -> Result<(), Refusal> {
    check(look)?;
    change(script, number, |trail| trail.look = *look)
}

pub fn extend(script: ScriptId, number: u32, point: Vec3, up: Vec3) {
    let is_place =
        vehicle::check_vector(point, FAR).is_ok() && vehicle::check_vector(up, FAR).is_ok();
    if let (true, Some(up)) = (is_place, unit(up)) {
        let _ = change(script, number, |trail| trail.add(point, up));
    }
}

pub fn attach(
    script: ScriptId,
    number: u32,
    kart: i32,
    mount: Mount,
    pose: &Pose,
) -> Result<(), Refusal> {
    let anchor = Anchor::on_kart(kart, mount, pose)?;
    change(script, number, |trail| {
        trail.anchor = anchor;
        trail.is_ended = true;
    })
}

pub fn end(script: ScriptId, number: u32) {
    let _ = change(script, number, |trail| {
        trail.anchor = Anchor::Nothing;
        trail.is_ended = true;
    });
}

/// Asking where one is calls the engine. That must not happen while the trails are borrowed: a
/// crash there would leave them so.
fn anchors() -> Vec<(u32, Anchor)> {
    TRAILS.with_borrow(|trails| {
        let anchors = trails.iter().map(|(number, trail)| (*number, trail.anchor));
        anchors.collect()
    })
}

/// For every frame, with the time that the world is further on.
pub fn frame(seconds: f32) {
    ELAPSED.set(ELAPSED.get() + seconds);
    for (number, anchor) in anchors() {
        if anchor.is_gone() {
            TRAILS.with_borrow_mut(|trails| {
                if let Some(trail) = trails.get_mut(&number) {
                    trail.anchor = Anchor::Nothing;
                    trail.is_ended = true;
                }
            });
        }
    }
}

/// Lays the trails on and hands them to the engine. After the game has posed the karts, and before
/// the engine draws the world.
pub fn draw() {
    let seconds = ELAPSED.take();
    if SET.get() == 0 {
        return;
    }
    for (number, anchor) in anchors() {
        if anchor == Anchor::Nothing {
            continue;
        }
        let pose = anchor.find();
        TRAILS.with_borrow_mut(|trails| {
            if let Some(trail) = trails.get_mut(&number) {
                trail.follow(pose);
            }
        });
    }
    let segments: Vec<Segment> = TRAILS.with_borrow_mut(|trails| {
        for trail in trails.values_mut() {
            trail.step(seconds);
        }
        let segments = trails.values().flat_map(Trail::segments);
        segments.take(MOST_SEGMENTS).collect()
    });
    // SAFETY: the set exists, has room for this many, and the engine copies them.
    unsafe { game::engine()(FILL, SET.get(), segments.len() as c_int, segments.as_ptr()) };
}

fn free_all(fits: impl Fn(ScriptId, u32) -> bool) {
    let is_empty = TRAILS.with_borrow_mut(|trails| {
        trails.retain(|number, trail| !fits(trail.script, *number));
        trails.is_empty()
    });
    if is_empty {
        match SET.take() {
            0 => {}
            set => free_set(set),
        }
    }
}

/// Frees a trail, if this script has it.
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
    use krp_script_hook_sdk::Color;

    use super::*;

    const LOOK: TrailLook = TrailLook {
        color: Color::rgb(1.0, 0.0, 0.0),
        width: 0.2,
        life: 10.0,
    };
    const UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);

    fn at(z: f32) -> Option<Pose> {
        Some(Pose::upright(Vec3::new(0.0, 0.0, z), 0.0))
    }

    #[test]
    fn a_segment_has_the_layout_of_the_engine() {
        assert_eq!(size_of::<Segment>(), 88);
        assert_eq!(std::mem::offset_of!(Segment, start), 0x18);
        assert_eq!(std::mem::offset_of!(Segment, normals), 0x30);
        assert_eq!(std::mem::offset_of!(Segment, colors), 0x48);
        assert_eq!(std::mem::offset_of!(Segment, texture), 0x50);
    }

    #[test]
    fn a_kart_draws_a_joined_band_up_to_where_it_is() {
        let mut trail = Trail::new(1, LOOK);
        for step in 0..=52 {
            trail.follow(at(step as f32 * 0.1));
        }
        let segments: Vec<_> = trail.segments().collect();
        assert!((9..=11).contains(&segments.len()), "{}", segments.len());
        assert!((segments.last().unwrap().end[2] - 5.2).abs() < 1e-5);
        assert_eq!(segments[0].is_joined, 0);
        for pair in segments.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
            assert_eq!((pair[1].is_joined, pair[1].before), (1, pair[0].start));
        }
    }

    #[test]
    fn a_band_breaks_where_the_kart_was_gone_or_jumped() {
        let mut trail = Trail::new(1, LOOK);
        let places = [
            at(0.0),
            at(1.0),
            None,
            at(2.0),
            at(3.0),
            at(100.0),
            at(101.0),
        ];
        for place in places {
            trail.follow(place);
        }
        let ends: Vec<_> = trail
            .segments()
            .map(|one| (one.start[2], one.end[2], one.is_joined))
            .collect();
        assert_eq!(ends, [(0.0, 1.0, 0), (2.0, 3.0, 0), (100.0, 101.0, 0)]);
    }

    #[test]
    fn a_kart_that_stood_still_for_long_draws_on() {
        let mut trail = Trail::new(1, LOOK);
        for _ in 0..50 {
            trail.follow(at(0.0));
            trail.step(1.0);
        }
        for step in 1..=20 {
            trail.follow(at(step as f32 * 0.1));
        }
        assert!((4..=6).contains(&trail.segments().count()));
    }

    #[test]
    fn it_fades_and_goes() {
        let mut trail = Trail::new(1, LOOK);
        trail.add(Vec3::default(), UP);
        trail.step(5.0);
        trail.add(Vec3::new(0.0, 0.0, 1.0), UP);
        let colors = trail.segments().next().unwrap().colors;
        assert_eq!(colors, [0x8000_00FF, 0xFF00_00FF]);
        trail.step(5.0);
        assert_eq!(trail.segments().count(), 0);
        trail.step(5.0);
        assert!(trail.points.is_empty());
    }

    #[test]
    fn the_side_that_shows_is_upright_on_the_way() {
        let mut trail = Trail::new(1, LOOK);
        trail.add(Vec3::default(), UP);
        // Up a slope of 45 degrees
        trail.add(Vec3::new(0.0, 1.0, 1.0), UP);
        // Straight up, where `up` is no side
        trail.add(Vec3::new(0.0, 2.0, 1.0), UP);
        let segments: Vec<_> = trail.segments().collect();
        assert_eq!(segments.len(), 1);
        let half = 0.5_f32.sqrt();
        let [x, y, z] = segments[0].normals[1];
        assert!(x == 0.0 && (y - half).abs() < 1e-5 && (z + half).abs() < 1e-5);
    }

    #[test]
    fn it_never_has_more_points_than_room() {
        let mut trail = Trail::new(1, LOOK);
        for step in 0..2 * MOST_POINTS {
            trail.add(Vec3::new(0.0, 0.0, step as f32), UP);
        }
        assert_eq!(trail.segments().count(), MOST_POINTS - 1);
    }

    #[test]
    fn refuses_what_is_no_trail() {
        assert!(check(&LOOK).is_ok());
        for look in [
            TrailLook { width: 0.0, ..LOOK },
            TrailLook {
                life: f32::NAN,
                ..LOOK
            },
            TrailLook {
                color: Color::WHITE.alpha(1.5),
                ..LOOK
            },
        ] {
            assert!(check(&look).is_err(), "{look:?}");
        }
        assert!(create(1, &LOOK).is_err(), "there is no event");
        extend(1, 1, Vec3::default(), UP);
        close();
    }
}
