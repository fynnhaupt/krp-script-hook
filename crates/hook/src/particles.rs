//! Particles of scripts. The hook moves them itself, and the engine draws them. Its own simulation
//! would rest in replays, move them only every 30 ms and give all of a set the same colours. The
//! engine calls and the layout are from `docs/research/effects-and-weather.md`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::c_int;
use std::mem::transmute;
use std::path::Path;

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Color, Mount, ParticleLook, Pose, Vec3};

use crate::anchors::Anchor;
use crate::vehicle::{self, Refusal, cross};
use crate::{game, objects, state};

const CREATE: c_int = 191;
const DRAW: c_int = 192;
const TEXTURE: c_int = 193;
const STREAKS: c_int = 194;
const FREE: c_int = 195;
/// Takes the light of the scene off a drawer. No engine call leads here.
const GLOW: usize = 0x2A3DA0;

const MOST_SOURCES: usize = 64;
/// In each source, as many as the game has of a kind.
const MOST_PARTICLES: usize = 1_000;
const LARGEST: f32 = 20.0;
/// How much all particles of a source may cover at a time, in square metres. What costs time is
/// drawing one over the other: 64,000 of 20 m each left 9 frames per second of 165.
const MOST_AREA: f32 = 2_000.0;
/// How much of the life and the speed is up to chance.
const VARIATION: f32 = 0.2;
/// The longest step, for a game that stood still.
const LONGEST_STEP: f32 = 0.1;
/// A source that moves further in one step was put elsewhere.
const JUMP: f32 = 10.0;

/// A particle as the engine draws it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Drawn {
    position: [f32; 3],
    color: u32,
    velocity: [f32; 3],
    size: f32,
    /// Its upper bits pick one of the pictures side by side in the texture.
    frame: u8,
}

#[derive(Clone, Copy, Debug)]
struct Particle {
    position: Vec3,
    velocity: Vec3,
    /// In seconds
    age: f32,
    /// Which part of the look's life it has
    life: f32,
    frame: u8,
}

impl Particle {
    fn step(&mut self, look: &ParticleLook, seconds: f32) {
        self.age += seconds;
        let fall = Vec3::new(0.0, -look.gravity * seconds, 0.0);
        // Dividing keeps a strong drag from throwing them back
        self.velocity = (self.velocity + fall) * (1.0 / (1.0 + look.drag * seconds));
        self.position = self.position + self.velocity * seconds;
    }

    fn drawn(&self, look: &ParticleLook) -> Drawn {
        let part = (self.age / (look.life * self.life)).clamp(0.0, 1.0);
        let between = |start: f32, end: f32| start + (end - start) * part;
        let (start, end) = (look.start_color, look.end_color);
        let Vec3 { x, y, z } = self.position;
        Drawn {
            position: [x, y, z],
            color: color_code(Color {
                red: between(start.red, end.red),
                green: between(start.green, end.green),
                blue: between(start.blue, end.blue),
                alpha: between(start.alpha, end.alpha),
            }),
            velocity: [self.velocity.x, self.velocity.y, self.velocity.z],
            size: between(look.start_size, look.end_size),
            frame: self.frame,
        }
    }
}

/// A colour as particles and strips have it.
pub fn color_code(color: Color) -> u32 {
    let part = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    u32::from_le_bytes([color.red, color.green, color.blue, color.alpha].map(part))
}

pub fn check_color(color: Color) -> Result<(), Refusal> {
    for part in [color.red, color.green, color.blue, color.alpha] {
        vehicle::check_range(part, 0.0..=1.0)?;
    }
    Ok(())
}

/// How many particles of this look a source has room for.
fn room(look: &ParticleLook) -> usize {
    let size = look.start_size.max(look.end_size);
    let speed = look.velocity.length() + look.gravity.abs() * look.life;
    let area = size * (size + speed * look.streak);
    // Without a size it is infinite, which becomes the largest number
    MOST_PARTICLES.min((MOST_AREA / area) as usize)
}

fn check(look: &ParticleLook) -> Result<(), Refusal> {
    vehicle::check_range(look.rate, 0.0..=MOST_PARTICLES as f32)?;
    vehicle::check_range(look.life, 0.05..=60.0)?;
    for size in [look.start_size, look.end_size] {
        vehicle::check_range(size, 0.0..=LARGEST)?;
    }
    for color in [look.start_color, look.end_color] {
        check_color(color)?;
    }
    vehicle::check_vector(look.velocity, 200.0)?;
    vehicle::check_range(look.spread, 0.0..=180.0)?;
    for length in [look.area.x, look.area.y, look.area.z] {
        vehicle::check_range(length, 0.0..=1_000.0)?;
    }
    vehicle::check_range(look.gravity, -100.0..=100.0)?;
    vehicle::check_range(look.drag, 0.0..=100.0)?;
    vehicle::check_range(look.streak, 0.0..=1.0)?;
    let room = room(look);
    if look.rate * look.life > room as f32 {
        return Err(Refusal::Failed(format!(
            "{} particles per second for {} seconds are more than the {room} that a source has \
             room for in their size",
            look.rate, look.life
        )));
    }
    Ok(())
}

thread_local! {
    static CHANCE: Cell<u32> = const { Cell::new(0x9E37_79B9) };
}

/// A number from 0 to 1.
fn chance() -> f32 {
    // Xorshift: quick, and nobody has to guess it
    let mut bits = CHANCE.get();
    bits ^= bits << 13;
    bits ^= bits >> 17;
    bits ^= bits << 5;
    CHANCE.set(bits);
    (bits >> 8) as f32 / (1 << 24) as f32
}

fn vary(value: f32) -> f32 {
    value * (1.0 - VARIATION * chance())
}

/// A direction that is up to so many degrees away from another one.
fn scatter(velocity: Vec3, spread: f32) -> Vec3 {
    let speed = velocity.length();
    if speed < 1e-6 {
        return velocity;
    }
    let ahead = velocity * (1.0 / speed);
    let other = if ahead.y.abs() < 0.9 {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let side = cross(other, ahead);
    let side = side * (1.0 / side.length());
    // Even over the part of the ball that they can fly to
    let least = spread.to_radians().cos();
    let along = 1.0 - (1.0 - least) * chance();
    let (sin, cos) = (std::f32::consts::TAU * chance()).sin_cos();
    let aside = side * cos + cross(ahead, side) * sin;
    (ahead * along + aside * (1.0 - along * along).max(0.0).sqrt()) * speed
}

struct Source {
    script: ScriptId,
    /// The engine's number of what draws it
    drawer: c_int,
    look: ParticleLook,
    anchor: Anchor,
    /// Where it was in the last step
    last: Option<Vec3>,
    /// The part of a particle that is still to come
    due: f32,
    burst: usize,
    particles: Vec<Particle>,
}

impl Source {
    fn new(script: ScriptId, drawer: c_int, look: ParticleLook, anchor: Anchor) -> Self {
        Self {
            script,
            drawer,
            look,
            anchor,
            last: None,
            due: 0.0,
            burst: 0,
            particles: vec![],
        }
    }

    fn step(&mut self, seconds: f32, pose: Option<Pose>) {
        let look = self.look;
        for particle in &mut self.particles {
            particle.step(&look, seconds);
        }
        self.particles
            .retain(|particle| particle.age < look.life * particle.life);
        let burst = std::mem::take(&mut self.burst);
        let Some(pose) = pose else {
            self.last = None;
            self.due = 0.0;
            return;
        };
        let last = self.last.replace(pose.position).unwrap_or(pose.position);
        let way = pose.position - last;
        let way = if way.length() > JUMP {
            Vec3::default()
        } else {
            way
        };
        self.due += look.rate * seconds;
        let count = self.due as usize;
        self.due = self.due.fract();
        for index in 0..count {
            // Along the way since the last step, or a fast source would leave heaps
            let before = 1.0 - (index as f32 + chance()) / count as f32;
            let from = pose.position - way * before;
            self.add(&pose, from, before * seconds);
        }
        for _ in 0..burst {
            self.add(&pose, pose.position, 0.0);
        }
    }

    fn add(&mut self, pose: &Pose, from: Vec3, age: f32) {
        if self.particles.len() >= room(&self.look) {
            return;
        }
        let look = &self.look;
        let direction = |local: Vec3| pose.point(local) - pose.position;
        let within = |length: f32| length * (chance() - 0.5);
        let area = Vec3::new(
            within(look.area.x),
            within(look.area.y),
            within(look.area.z),
        );
        let mut particle = Particle {
            position: from + direction(area),
            velocity: scatter(direction(look.velocity), look.spread) * vary(1.0),
            age: 0.0,
            life: vary(1.0),
            frame: (chance() * 256.0) as u8,
        };
        particle.step(look, age);
        self.particles.push(particle);
    }
}

thread_local! {
    static SOURCES: RefCell<BTreeMap<u32, Source>> = RefCell::default();
    /// The time that the next picture is further on.
    static STEP: Cell<f32> = const { Cell::new(0.0) };
}

fn free_drawer(drawer: c_int) {
    // SAFETY: the engine looks the number up.
    unsafe { game::engine()(FREE, drawer) };
}

/// Draws streaks, or without a length squares that face the camera.
fn set_streak(drawer: c_int, seconds: f32) {
    const DRAWERS: usize = 0x625288;
    const FIND: usize = 0x1C0910;
    /// In the flags, which a drawer begins with
    const HAS_STREAKS: u32 = 4;
    // SAFETY: the engine looks the number up. No call of it takes the flag off again.
    unsafe {
        if seconds > 0.0 {
            game::engine()(STREAKS, drawer, f64::from(seconds));
            return;
        }
        let find: unsafe extern "C" fn(usize, c_int) -> usize = transmute(game::base() + FIND);
        let flags = find(game::read(DRAWERS), drawer) as *mut u32;
        if !flags.is_null() {
            flags.write(flags.read() & !HAS_STREAKS);
        }
    }
}

/// Makes what the engine draws a source with.
fn make_drawer(path: &str, frames: u32, glows: bool, folder: &Path) -> Result<c_int, Refusal> {
    if !(frames.is_power_of_two() && frames <= 256) {
        return Err(Refusal::Failed(format!(
            "{frames} pictures can't lie side by side: take 1, 2, 4 and so on up to 256"
        )));
    }
    let file = match path {
        "" => None,
        path => Some(objects::find_file(path, folder)?),
    };
    let mut drawer: c_int = 0;
    // SAFETY: the engine writes a number. It copies a texture, which it looks up by a text that
    // lives until the call returns, and says so if it can't.
    unsafe {
        let call = game::engine();
        if call(CREATE, &raw mut drawer, MOST_PARTICLES as c_int) != 0 {
            return Err("the game can't make this".into());
        }
        if let Some(file) = file
            && call(TEXTURE, drawer, file.as_ptr(), frames.ilog2() as c_int) != 0
        {
            free_drawer(drawer);
            return Err(Refusal::Failed(format!("the game can't load {path}")));
        }
        if glows {
            let glow: unsafe extern "C" fn(c_int) -> i64 = transmute(game::base() + GLOW);
            glow(drawer);
        }
    }
    Ok(drawer)
}

pub fn create(
    script: ScriptId,
    (path, frames, glows): (&str, u32, bool),
    folder: &Path,
    look: &ParticleLook,
    pose: &Pose,
) -> Result<u32, Refusal> {
    check(look)?;
    let pose = vehicle::check_pose(pose)?;
    if !state::is_open() {
        return Err("particles need an event or a replay".into());
    }
    if SOURCES.with_borrow(BTreeMap::len) >= MOST_SOURCES {
        return Err(Refusal::Failed(format!(
            "there are {MOST_SOURCES} sources of particles already"
        )));
    }
    let drawer = make_drawer(path, frames, glows, folder)?;
    set_streak(drawer, look.streak);
    let source = Source::new(script, drawer, *look, Anchor::Place(pose));
    let number = objects::next_number();
    SOURCES.with_borrow_mut(|sources| sources.insert(number, source));
    Ok(number)
}

fn change<R>(
    script: ScriptId,
    number: u32,
    change: impl FnOnce(&mut Source) -> R,
) -> Result<R, Refusal> {
    SOURCES
        .with_borrow_mut(|sources| {
            let source = sources.get_mut(&number)?;
            (source.script == script).then(|| change(source))
        })
        .ok_or_else(|| "the particles are gone".into())
}

pub fn set(script: ScriptId, number: u32, look: &ParticleLook) -> Result<(), Refusal> {
    check(look)?;
    let drawer = change(script, number, |source| {
        source.look = *look;
        source.particles.truncate(room(look));
        source.drawer
    })?;
    set_streak(drawer, look.streak);
    Ok(())
}

pub fn burst(script: ScriptId, number: u32, count: u32) {
    let _ = change(script, number, |source| {
        source.burst = (source.burst + count as usize).min(MOST_PARTICLES);
    });
}

fn set_anchor(script: ScriptId, number: u32, anchor: Anchor) -> Result<(), Refusal> {
    change(script, number, |source| {
        source.anchor = anchor;
    })
}

pub fn place(script: ScriptId, number: u32, pose: &Pose) {
    if let Ok(pose) = vehicle::check_pose(pose) {
        let _ = set_anchor(script, number, Anchor::Place(pose));
    }
}

pub fn attach(
    script: ScriptId,
    number: u32,
    kart: i32,
    mount: Mount,
    pose: &Pose,
) -> Result<(), Refusal> {
    set_anchor(script, number, Anchor::on_kart(kart, mount, pose)?)
}

pub fn attach_to(script: ScriptId, number: u32, object: u32, pose: &Pose) -> Result<(), Refusal> {
    set_anchor(script, number, Anchor::on_object(script, object, pose)?)
}

/// Asking where one is calls the engine. That must not happen while the sources are borrowed: a
/// crash there would leave them so.
fn anchors() -> Vec<(u32, Anchor)> {
    SOURCES.with_borrow(|sources| {
        let anchors = sources
            .iter()
            .map(|(number, source)| (*number, source.anchor));
        anchors.collect()
    })
}

/// For every frame, with the time that the world is further on.
pub fn frame(seconds: f32) {
    STEP.set((STEP.get() + seconds).min(LONGEST_STEP));
    for (number, anchor) in anchors() {
        if anchor.is_gone() {
            SOURCES.with_borrow_mut(|sources| {
                if let Some(source) = sources.get_mut(&number) {
                    source.anchor = Anchor::Nothing;
                }
            });
        }
    }
}

/// Moves the particles and hands them to the engine. After the game has posed the karts, and before
/// the engine draws the world.
pub fn draw() {
    let seconds = STEP.take();
    let mut drawn = vec![];
    for (number, anchor) in anchors() {
        let pose = anchor.find();
        let drawer = SOURCES.with_borrow_mut(|sources| {
            let source = sources.get_mut(&number)?;
            source.step(seconds, pose);
            drawn.clear();
            drawn.extend(source.particles.iter().map(|one| one.drawn(&source.look)));
            Some(source.drawer)
        });
        if let Some(drawer) = drawer {
            // SAFETY: the engine copies the list, which is never longer than what it has room for.
            unsafe { game::engine()(DRAW, drawer, drawn.as_ptr(), drawn.len() as c_int) };
        }
    }
}

fn free_all(fits: impl Fn(ScriptId, u32) -> bool) {
    let gone: Vec<_> = SOURCES.with_borrow_mut(|sources| {
        sources
            .extract_if(.., |number, source| fits(source.script, *number))
            .collect()
    });
    for (_, source) in gone {
        free_drawer(source.drawer);
    }
}

/// Frees a source, if this script has it.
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
    use super::*;

    const STILL: ParticleLook = ParticleLook {
        rate: 100.0,
        life: 1.0,
        start_size: 0.5,
        end_size: 0.5,
        velocity: Vec3::new(0.0, 0.0, 0.0),
        area: Vec3::new(0.0, 0.0, 0.0),
        gravity: 0.0,
        drag: 0.0,
        ..ParticleLook::SMOKE
    };

    fn at(x: f32) -> Option<Pose> {
        Some(Pose::upright(Vec3::new(x, 0.0, 0.0), 0.0))
    }

    fn source(look: ParticleLook) -> Source {
        Source::new(1, 0, look, Anchor::Nothing)
    }

    #[test]
    fn a_particle_has_the_layout_of_the_engine() {
        assert_eq!(size_of::<Drawn>(), 36);
        assert_eq!(std::mem::offset_of!(Drawn, color), 12);
        assert_eq!(std::mem::offset_of!(Drawn, velocity), 16);
        assert_eq!(std::mem::offset_of!(Drawn, size), 28);
        assert_eq!(std::mem::offset_of!(Drawn, frame), 32);
        assert_eq!(color_code(Color::rgb(1.0, 0.0, 0.0).alpha(0.0)), 0xFF);
        assert_eq!(color_code(Color::BLACK), 0xFF00_0000);
    }

    #[test]
    fn as_many_come_as_the_rate_says_and_they_go_after_their_life() {
        let mut source = source(STILL);
        for _ in 0..50 {
            source.step(0.01, at(0.0));
        }
        assert!((49..=50).contains(&source.particles.len()));
        // Nothing new comes without a place, and the old ones end
        source.step(0.0, None);
        assert!(source.particles.len() >= 49);
        source.step(1.0, None);
        assert_eq!(source.particles.len(), 0);
    }

    #[test]
    fn a_fast_source_leaves_no_gaps_and_a_moved_one_no_line() {
        let mut source = source(STILL);
        source.step(0.0, at(0.0));
        source.step(0.1, at(4.0));
        let mut places: Vec<_> = source.particles.iter().map(|one| one.position.x).collect();
        places.sort_by(f32::total_cmp);
        assert_eq!(places.len(), 10);
        assert!(places[0] < 0.8 && places[9] > 3.2, "{places:?}");
        source.particles.clear();
        source.step(0.1, at(500.0));
        assert!(source.particles.iter().all(|one| one.position.x == 500.0));
    }

    #[test]
    fn a_burst_comes_at_once_and_never_overflows() {
        let mut source = source(ParticleLook { rate: 0.0, ..STILL });
        source.burst = 30;
        source.step(0.0, at(0.0));
        assert_eq!(source.particles.len(), 30);
        source.burst = MOST_PARTICLES;
        source.step(0.01, at(0.0));
        assert_eq!(source.particles.len(), MOST_PARTICLES);
    }

    #[test]
    fn large_ones_have_less_room() {
        let sized = |end_size: f32| ParticleLook { end_size, ..STILL };
        assert_eq!(room(&sized(0.0)), MOST_PARTICLES);
        assert_eq!(room(&sized(1.0)), MOST_PARTICLES);
        assert_eq!(room(&sized(10.0)), 20);
        assert_eq!(room(&sized(20.0)), 5);
        let streaks = ParticleLook {
            streak: 1.0,
            velocity: Vec3::new(0.0, 199.0, 0.0),
            ..sized(1.0)
        };
        assert_eq!(room(&streaks), 10);
        assert!(check(&sized(10.0)).is_err(), "100 would be there");
        let mut source = source(ParticleLook {
            rate: 0.0,
            ..sized(10.0)
        });
        source.burst = 30;
        source.step(0.0, at(0.0));
        assert_eq!(source.particles.len(), 20);
    }

    #[test]
    fn drag_and_gravity_end_in_an_even_fall() {
        let look = ParticleLook {
            gravity: 9.81,
            drag: 9.0,
            ..STILL
        };
        let mut particle = Particle {
            position: Vec3::default(),
            velocity: Vec3::new(5.0, 0.0, 0.0),
            age: 0.0,
            life: 1.0,
            frame: 0,
        };
        for _ in 0..300 {
            particle.step(&look, 0.01);
        }
        assert!((particle.velocity.y + 1.09).abs() < 0.01);
        assert!(particle.velocity.x.abs() < 0.01);
    }

    #[test]
    fn they_fly_within_the_spread() {
        let up = Vec3::new(0.0, 3.0, 0.0);
        for _ in 0..1_000 {
            let flight = scatter(up, 30.0);
            assert!((flight.length() - 3.0).abs() < 1e-3);
            assert!(flight.y / 3.0 >= 30_f32.to_radians().cos() - 1e-3);
        }
        assert_eq!(scatter(Vec3::default(), 30.0), Vec3::default());
        assert!((0..1_000).any(|_| scatter(up, 180.0).y < 0.0));
    }

    #[test]
    fn color_and_size_change_with_the_age() {
        let look = ParticleLook {
            start_size: 1.0,
            end_size: 3.0,
            start_color: Color::WHITE,
            end_color: Color::BLACK.alpha(0.0),
            ..STILL
        };
        let mut particle = Particle {
            position: Vec3::default(),
            velocity: Vec3::default(),
            age: 0.5,
            life: 1.0,
            frame: 7,
        };
        let half = particle.drawn(&look);
        assert_eq!((half.size, half.color, half.frame), (2.0, 0x8080_8080, 7));
        // A look with a shorter life came meanwhile
        particle.age = 5.0;
        assert_eq!(particle.drawn(&look).color, 0);
    }

    #[test]
    fn refuses_what_is_no_look() {
        for look in [
            ParticleLook::SMOKE,
            ParticleLook::DUST,
            ParticleLook::SPARKS,
            ParticleLook::CONFETTI,
        ] {
            assert!(check(&look).is_ok(), "{look:?}");
        }
        let wrong = [
            ParticleLook {
                rate: 1001.0,
                ..STILL
            },
            ParticleLook {
                life: 11.0,
                ..STILL
            },
            ParticleLook { life: 0.0, ..STILL },
            ParticleLook {
                end_size: f32::NAN,
                ..STILL
            },
            ParticleLook {
                drag: -1.0,
                ..STILL
            },
            ParticleLook {
                start_color: Color::rgb(2.0, 0.0, 0.0),
                ..STILL
            },
        ];
        for look in wrong {
            assert!(check(&look).is_err(), "{look:?}");
        }
        let plain = ("", 1, false);
        let made = create(1, plain, Path::new(""), &STILL, &Pose::default());
        assert!(made.is_err(), "there is no event");
        assert!(set(1, 1, &STILL).is_err());
        assert!(make_drawer("", 3, false, Path::new("")).is_err());
    }
}
