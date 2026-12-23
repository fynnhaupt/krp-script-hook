//! Asks the engine about the track that a physics world has. See `docs/research/track-files.md`,
//! "Asking the running game". Addresses are RVAs for `release14`.

use std::ffi::c_int;

use krp_script_hook_sdk::{Ground, Pose, Segment, Surface, TrackPosition, Vec3};

use crate::game;

const FIRST_WORLD: usize = 0x95A0A0;
const WORLD_SIZE: usize = 0x6160;

const TRACK_POINT: c_int = 312;
const TRACK_PLACE: c_int = 313;
const TRACK_LENGTH: c_int = 315;
const TRACK_SEGMENTS: c_int = 346;

/// A point as the engine describes it.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    position: Vec3,
    normal: Vec3,
    surface: i32,
    area: i32,
    on_height_map: i32,
    rubber: f32,
    marbles: f32,
    wetness: f32,
    direction: Vec3,
    line: i32,
    along: f32,
    beside: f32,
}

/// The engine makes an index from a number without checking that it is one.
fn is_finite(point: Vec3) -> bool {
    [point.x, point.y, point.z]
        .iter()
        .all(|part| part.is_finite())
}

/// A physics world of the engine. Only for the moment: the event may close.
#[derive(Clone, Copy)]
pub struct World(c_int);

impl World {
    /// That of the player's kart.
    ///
    /// # Safety
    /// Only on the main thread of a hooked game, while an event is open. The result must not be
    /// kept.
    pub unsafe fn client() -> Self {
        Self(1)
    }

    /// That of the server.
    ///
    /// # Safety
    /// As for [`client`](Self::client), with an event of the server.
    pub unsafe fn server() -> Self {
        Self(2)
    }

    fn address(self) -> usize {
        game::base() + FIRST_WORLD + WORLD_SIZE * (self.0 as usize - 1)
    }

    /// The length of the centre line, if a track is loaded.
    pub fn length(self) -> Option<f32> {
        let mut length = 0.0_f32;
        // SAFETY: a world is there only in a hooked game, and the engine checks whether it has a
        // track.
        let failed = unsafe { game::engine()(TRACK_LENGTH, self.0, &raw mut length) };
        (failed == 0 && length > 0.0).then_some(length)
    }

    pub fn centre_line(self) -> Vec<Segment> {
        if self.length().is_none() {
            return vec![];
        }
        let mut count = 0_i32;
        let mut segments = std::ptr::null::<[f32; 7]>();
        let mut unused = [0_i32; 5];
        let [left, right, columns, rows, block] = &mut unused;
        // SAFETY: the engine writes through each pointer, and the track is loaded.
        let failed = unsafe {
            game::engine()(
                TRACK_SEGMENTS,
                self.0,
                0,
                &raw mut count,
                &raw mut segments,
                &raw mut *left,
                &raw mut *right,
                &raw mut *columns,
                &raw mut *rows,
                &raw mut *block,
            )
        };
        if failed != 0 || segments.is_null() || count <= 0 {
            return vec![];
        }
        // SAFETY: the engine gave this many, and they stay as long as the track.
        let segments = unsafe { std::slice::from_raw_parts(segments, count as usize) };
        // Each has the height of its end
        let mut height = segments.last().map_or(0.0, |segment| segment[6]);
        segments
            .iter()
            .map(|[_, length, radius, heading, x, z, end]| Segment {
                length: *length,
                radius: *radius,
                heading: *heading,
                start: Vec3::new(*x, std::mem::replace(&mut height, *end), *z),
            })
            .collect()
    }

    /// The ground under a point, with all that the engine knows of it.
    fn point(self, below: Vec3) -> Option<Point> {
        const GROUND: usize = 0x1E54F0;
        type FindGround = unsafe extern "C" fn(usize, f32, f32, f32, i32, *mut Point) -> i32;
        /// Rubber, marbles and wetness too
        const EVERYTHING: i32 = 0;

        self.length().filter(|_| is_finite(below))?;
        let mut point = Point::default();
        // SAFETY: the track is loaded, and the function has this signature. The engine call for it
        // leaves out what is on the ground.
        let failed = unsafe {
            let find: FindGround = std::mem::transmute(game::base() + GROUND);
            let world = self.address();
            find(world, below.x, below.z, below.y, EVERYTHING, &mut point)
        };
        (failed == 0).then_some(point)
    }

    pub fn ground(self, below: Vec3) -> Option<Ground> {
        let point = self.point(below)?;
        Some(Ground {
            position: point.position,
            normal: point.normal,
            surface: Surface(point.surface),
            rubber: point.rubber,
            marbles: point.marbles,
            wetness: point.wetness,
        })
    }

    /// Whether a point is over the pit lane or its entry or exit, as the game decides it.
    pub fn is_in_pit_lane(self, point: Vec3) -> bool {
        self.point(point)
            .is_some_and(|point| (1..=3).contains(&point.area))
    }

    pub fn position(self, point: Vec3) -> Option<TrackPosition> {
        self.length().filter(|_| is_finite(point))?;
        let [x, y, z] = [point.x, point.y, point.z].map(f64::from);
        let mut position = TrackPosition::default();
        // SAFETY: the track is loaded, and the engine writes one number through each pointer.
        let failed = unsafe {
            game::engine()(
                TRACK_PLACE,
                self.0,
                x,
                z,
                y,
                &raw mut position.along,
                &raw mut position.beside,
            )
        };
        (failed == 0).then_some(position)
    }

    pub fn pose(self, position: TrackPosition) -> Option<Pose> {
        self.length()
            .filter(|_| position.along.is_finite() && position.beside.is_finite())?;
        let mut point = Point::default();
        // SAFETY: the track is loaded, and the engine writes the first 60 bytes of a point.
        let failed = unsafe {
            game::engine()(
                TRACK_POINT,
                self.0,
                0,
                f64::from(position.along),
                f64::from(position.beside),
                &raw mut point,
            )
        };
        (failed == 0).then(|| {
            let Vec3 { x, z, .. } = point.direction;
            Pose::upright(point.position, x.atan2(z).to_degrees())
        })
    }
}
