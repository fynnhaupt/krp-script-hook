//! Particles and trails that a script puts into the world, and how the game's own smoke and dust
//! look.

use crate::abi::Str;
use crate::context::{Context, check};
use crate::data::codes;
use crate::object::Mount;
use crate::world::{Handle, WorldObject};
use crate::{Color, Pose, Result, Vec3};

/// What the particles of one [source](Context::create_particles) look like and how they fly. Start
/// from one of the ready ones, such as [`SMOKE`](Self::SMOKE), and change what you want.
///
/// A source has room for 1,000 particles at a time, and for fewer large ones, as all of them
/// together cover at most 2,000 square metres: 320 of 2.5 metres, or 5 of 20. A streak counts with
/// its length. [`rate`](Self::rate) times [`life`](Self::life) may be at most what there is room for.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleLook {
    /// How many come per second, up to 1,000. With `0` only [bursts](Particles::burst) do.
    pub rate: f32,
    /// How many seconds each is there, from 0.05 to 60. Some are gone a fifth earlier.
    pub life: f32,
    /// How wide and high each is at first, in metres, up to 20.
    pub start_size: f32,
    /// How wide and high it is in the end.
    pub end_size: f32,
    /// The colour at first, which tints a picture. Alpha is how much it covers.
    pub start_color: Color,
    /// The colour in the end. With an alpha of `0` the particle fades out.
    pub end_color: Color,
    /// Where they fly and how fast, in metres per second along the axes of the source's pose:
    /// `(0, 1, 0)` is up for one that stands upright. Some are up to a fifth slower.
    pub velocity: Vec3,
    /// How far they fly to the sides of that, in degrees: `0` is a straight jet, `180` all
    /// directions.
    pub spread: f32,
    /// The box in which they start, in metres along the axes of the source's pose. The pose is in
    /// its middle; zero is a point.
    pub area: Vec3,
    /// How much faster they fall, in metres per second in each second: 9.81 is that of the earth.
    /// Below `0` they rise.
    pub gravity: f32,
    /// How much the air holds them back, per second. Falling ones end up with a speed of
    /// [`gravity`](Self::gravity) divided by this.
    pub drag: f32,
    /// Draws each as a streak, as long as it flies in this many seconds, up to 1. `0` is none.
    pub streak: f32,
}

impl ParticleLook {
    /// Light smoke that rises slowly and spreads. It goes with [`ParticleImage::SMOKE`].
    pub const SMOKE: Self = Self {
        rate: 40.0,
        life: 4.0,
        start_size: 0.4,
        end_size: 2.5,
        start_color: Color::WHITE,
        end_color: Color::WHITE.alpha(0.0),
        velocity: Vec3::new(0.0, 1.5, 0.0),
        spread: 15.0,
        area: Vec3::new(0.1, 0.0, 0.1),
        gravity: -0.2,
        drag: 0.5,
        streak: 0.0,
    };
    /// Dust that is thrown up and stays above the ground. It goes with [`ParticleImage::DUST`].
    pub const DUST: Self = Self {
        rate: 30.0,
        life: 4.0,
        start_size: 0.5,
        end_size: 3.0,
        start_color: Color::WHITE.alpha(0.8),
        end_color: Color::WHITE.alpha(0.0),
        velocity: Vec3::new(0.0, 1.0, 0.0),
        spread: 60.0,
        area: Vec3::new(0.3, 0.0, 0.3),
        gravity: 0.1,
        drag: 0.8,
        streak: 0.0,
    };
    /// Sparks that fly up and to all sides, and fall. It goes with [`ParticleImage::GLOWING`].
    pub const SPARKS: Self = Self {
        rate: 200.0,
        life: 0.8,
        start_size: 0.02,
        end_size: 0.01,
        start_color: Color::rgb(1.0, 0.9, 0.5),
        end_color: Color::rgb(1.0, 0.2, 0.0).alpha(0.0),
        velocity: Vec3::new(0.0, 4.0, 0.0),
        spread: 60.0,
        area: Vec3::new(0.0, 0.0, 0.0),
        gravity: 9.81,
        drag: 0.3,
        streak: 0.05,
    };
    /// Confetti that falls from an area of 6 by 6 metres, so put it some metres up. It goes with
    /// [`ParticleImage::PLAIN`]; make a source for each colour.
    pub const CONFETTI: Self = Self {
        rate: 60.0,
        life: 6.0,
        start_size: 0.05,
        end_size: 0.05,
        start_color: Color::WHITE,
        end_color: Color::WHITE,
        velocity: Vec3::new(0.0, 0.5, 0.0),
        spread: 180.0,
        area: Vec3::new(6.0, 0.5, 6.0),
        gravity: 9.81,
        drag: 9.0,
        streak: 0.0,
    };
}

/// The picture on each particle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticleImage<'a> {
    /// A `.tga` file with alpha. A relative path starts at the script's
    /// [folder](Context::folder), and then at the game's. An empty one is no picture: each particle
    /// is a plain square, or a line if it is a [streak](ParticleLook::streak).
    pub path: &'a str,
    /// How many pictures lie side by side in the file: 1, 2, 4 and so on up to 256. Each particle
    /// gets one of them by chance.
    pub frames: u32,
    /// The particles have their full colour also in the dark, as sparks and fire do. They light
    /// nothing else.
    pub glows: bool,
}

impl ParticleImage<'static> {
    /// No picture: plain squares, such as confetti.
    pub const PLAIN: Self = Self::of_game("", 1);
    /// No picture and full colour in the dark, such as for sparks.
    pub const GLOWING: Self = Self {
        glows: true,
        ..Self::PLAIN
    };
    /// The game's tyre smoke, which is faint: it takes many to be thick.
    pub const SMOKE: Self = Self::of_game(r"effects\particles\smoke.tga", 1);
    /// The game's exhaust smoke, in four pictures.
    pub const EXHAUST: Self = Self::of_game(r"effects\particles\exhaustsmoke.tga", 4);
    /// The game's dust, which is brown.
    pub const DUST: Self = Self::of_game(r"effects\particles\dust.tga", 1);
    /// The game's sand.
    pub const SAND: Self = Self::of_game(r"effects\particles\sand.tga", 1);
    /// The game's spray on a wet track.
    pub const WATER: Self = Self::of_game(r"effects\particles\water.tga", 1);

    const fn of_game(path: &'static str, frames: u32) -> Self {
        Self {
            path,
            frames,
            glows: false,
        }
    }
}

/// A [`ParticleImage`] as the C interface takes it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ParticleFile {
    /// Its path, or an empty text.
    pub path: Str,
    /// The pictures in it.
    pub frames: u32,
    /// Whether it needs no light.
    pub glows: bool,
}

/// A source of particles, from [`Context::create_particles`]. Dropping it removes it with all its
/// particles; to let them end, set a [`rate`](ParticleLook::rate) of `0` first.
#[derive(Debug)]
pub struct Particles(Handle);

impl Particles {
    /// Changes how they look and fly, also those that are there already.
    pub fn set(&mut self, look: &ParticleLook) -> Result<()> {
        let Handle { script, api, .. } = self.0;
        // SAFETY: on the main thread, and the look lives until the call returns.
        let status = unsafe { (api.set_particles)(script, self.0.number, look) };
        check(script, api.last_error, status)
    }

    /// Makes this many at once, as far as there is room for them. None come while what the source
    /// is on doesn't show.
    pub fn burst(&mut self, count: u32) {
        // SAFETY: on the main thread.
        unsafe { (self.0.api.burst_particles)(self.0.script, self.0.number, count) };
    }

    /// Moves and turns the source; the particles that are there fly on. One that is on a kart or an
    /// object comes off it.
    pub fn place(&mut self, pose: &Pose) {
        // SAFETY: on the main thread, and the pose lives until the call returns.
        unsafe { (self.0.api.place_particles)(self.0.script, self.0.number, pose) };
    }

    /// Fixes the source to a place on a kart, as [`WorldObject::attach`] does with an object. While
    /// the kart doesn't show, no new particles come; when it is gone for good, none come until the
    /// source is attached or [placed](Self::place) again.
    pub fn attach(&mut self, kart: i32, mount: Mount, pose: &Pose) -> Result<()> {
        let Handle { script, api, .. } = self.0;
        // SAFETY: as above.
        let status = unsafe { (api.attach_particles)(script, self.0.number, kart, mount, pose) };
        check(script, api.last_error, status)
    }

    /// Fixes the source to an object of the script, which may be on a kart itself. The pose is seen
    /// from the object. Once the object is dropped, no new particles come. A [solid
    /// box](Context::create_solid_box) can't have one.
    pub fn attach_to(&mut self, object: &WorldObject, pose: &Pose) -> Result<()> {
        let Handle { script, api, .. } = self.0;
        // SAFETY: as above.
        let status =
            unsafe { (api.attach_particles_to)(script, self.0.number, object.0.number(), pose) };
        check(script, api.last_error, status)
    }
}

/// How a [`Trail`] looks.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrailLook {
    /// The colour. Alpha is how much it covers.
    pub color: Color,
    /// In metres, up to 20.
    pub width: f32,
    /// How many seconds a piece of it is there, from 0.05 to 600. It fades meanwhile. There is room
    /// for 500 points: a kart that has drawn 250 m takes the oldest away earlier.
    pub life: f32,
}

/// A band that a script lays through the world, from [`Context::create_trail`]. Dropping it removes
/// it.
///
/// It shows only from the side that `up` of its points is on. Light and shadows fall on it.
#[derive(Debug)]
pub struct Trail(Handle);

impl Trail {
    /// Changes how it looks, all of it.
    pub fn set(&mut self, look: &TrailLook) -> Result<()> {
        let Handle { script, api, .. } = self.0;
        // SAFETY: on the main thread, and the look lives until the call returns.
        let status = unsafe { (api.set_trail)(script, self.0.number, look) };
        check(script, api.last_error, status)
    }

    /// Lays it on to a point; the first one only begins it. `up` is the side that shows. On the
    /// ground, keep it 4 cm above, or it flickers.
    ///
    /// It has room for 500 points; more take away the oldest.
    pub fn extend(&mut self, point: Vec3, up: Vec3) {
        // SAFETY: on the main thread.
        unsafe { (self.0.api.extend_trail)(self.0.script, self.0.number, point, up) };
    }

    /// Lets a place on a kart draw it from now on, with a point every half metre and the side of
    /// the pose's `up`. For a trail on the ground take [`Mount::CHASSIS`], which is on the ground,
    /// as wheels turn. It breaks off while the kart doesn't show or when it is put elsewhere.
    pub fn attach(&mut self, kart: i32, mount: Mount, pose: &Pose) -> Result<()> {
        let Handle { script, api, .. } = self.0;
        // SAFETY: on the main thread, and the pose lives until the call returns.
        let status = unsafe { (api.attach_trail)(script, self.0.number, kart, mount, pose) };
        check(script, api.last_error, status)
    }

    /// Ends the band here: the next point begins a new piece. It also comes off its kart.
    pub fn end(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.0.api.end_trail)(self.0.script, self.0.number) };
    }
}

codes! {
    /// Particles that the game itself makes, of all karts.
    GameEffect {
        /// The smoke of sliding tyres.
        SMOKE = 0,
        /// Dust from grass, soil and turf.
        DUST = 1,
        /// Sand.
        SAND = 2,
        /// Spray from a wet track.
        WATER = 3,
        /// Sparks from walls and other karts.
        SPARKS = 4,
        /// The smoke of the exhaust.
        EXHAUST = 5,
    }
}

/// How the game's own particles of a kind differ from normal, for
/// [`hold_effect`](Context::hold_effect). [`Default`] is normal.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectLook {
    /// How many there are, from `0`, none, over `1`, as normal, to `10`. The game never has more
    /// than 1,000 of a kind, for all karts.
    pub amount: f32,
    /// How large they are, from `0` to `10`.
    pub size: f32,
    /// How long they last, from `0` to `10`.
    pub life: f32,
    /// Tints them; white is normal. Parts of the colour can only get darker, so tinted smoke is a
    /// bit bluish, as its picture is. Alpha makes them fainter.
    pub color: Color,
}

impl Default for EffectLook {
    fn default() -> Self {
        Self {
            amount: 1.0,
            size: 1.0,
            life: 1.0,
            color: Color::WHITE,
        }
    }
}

/// All of this needs an open event or a replay, and is gone when that closes. It isn't recorded in
/// replays, and other players see it only if their own script does the same.
impl Context {
    /// Puts a source of particles into the world, which gives them off until it is dropped.
    /// Karts, walls and the ground hide particles but don't stop them.
    ///
    /// All scripts together have 64 sources. What costs time is not the number of particles but the
    /// part of the picture they cover, one over the other.
    pub fn create_particles(
        &mut self,
        image: ParticleImage,
        look: &ParticleLook,
        pose: &Pose,
    ) -> Result<Particles> {
        let file = ParticleFile {
            path: Str::new(image.path),
            frames: image.frames,
            glows: image.glows,
        };
        let mut number = 0;
        // SAFETY: on the main thread, with a place for the answer; the rest lives until the call
        // returns.
        let status =
            unsafe { (self.api.create_particles)(self.script, &file, look, pose, &mut number) };
        self.check(status)?;
        Ok(Particles(self.handle(number)))
    }

    /// Makes a trail, which has no points yet. All scripts together have 16. They
    /// share one of ten places that the game has for bands on the ground, and it fails if the game
    /// needs them itself.
    pub fn create_trail(&mut self, look: &TrailLook) -> Result<Trail> {
        let mut number = 0;
        // SAFETY: as above.
        let status = unsafe { (self.api.create_trail)(self.script, look, &mut number) };
        self.check(status)?;
        Ok(Trail(self.handle(number)))
    }

    /// Changes how particles of the game's own look, such as the smoke of the tyres, until
    /// [`release_effect`](Self::release_effect) or the end of the event. It changes those of all
    /// karts, but not what a replay shows, which was recorded.
    ///
    /// One script has a kind at a time; for others this fails with
    /// [`Error::Taken`](crate::Error::Taken).
    pub fn hold_effect(&mut self, effect: GameEffect, look: &EffectLook) -> Result<()> {
        // SAFETY: on the main thread, and the look lives until the call returns.
        self.check(unsafe { (self.api.hold_effect)(self.script, effect, look) })
    }

    /// Brings the game's own look back, if this script holds the kind.
    pub fn release_effect(&mut self, effect: GameEffect) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_effect)(self.script, effect) };
    }
}
