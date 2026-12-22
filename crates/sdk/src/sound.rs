//! Sounds of a script's own, and the game's. As in `data`, the types are part of the C interface.

use std::path::Path;

use crate::abi::{self, Api, ScriptId, Str};
use crate::data::{Vec3, codes};
use crate::world::Handle;
use crate::{Context, Result};

codes! {
    /// Some of the game's sounds, for [`Context::hold_volume`].
    SoundGroup {
        /// All of them. For all karts that is the player's master volume, which covers everything
        /// that the game and the scripts play.
        EVERYTHING = 0,
        /// The engine with its limiter.
        ENGINE = 1,
        /// Shifting.
        GEARS = 2,
        /// The starter.
        STARTER = 3,
        /// The brakes.
        BRAKES = 4,
        /// The tyres, rolling and sliding.
        TYRES = 5,
        /// Hits and scrapes. They belong to no kart.
        IMPACTS = 6,
        /// The wind in the cockpit view. It belongs to no kart.
        WIND = 7,
        /// The signal at the start of a race. It belongs to no kart.
        SIGNAL = 8,
        /// The menus. They belong to no kart.
        INTERFACE = 9,
    }
}

codes! {
    /// A sound of the game that [`Context::replace_sound`] can replace. Many are mixed from several
    /// samples, for example one for each range of engine speed.
    GameSound {
        /// The engine on the throttle: 10 samples, from low to high engine speed.
        ENGINE = 0,
        /// The engine off the throttle: 10 samples, as above.
        ENGINE_OFF_THROTTLE = 1,
        /// The rev limiter, if the engine has a sound for it.
        LIMITER = 2,
        /// A gear goes in, if the kart has gears.
        SHIFT = 3,
        /// A gear doesn't go in.
        MISSED_SHIFT = 4,
        /// The starter, if the kart has one.
        STARTER = 5,
        /// The brakes: 2 samples, from slow to fast wheels.
        BRAKES = 6,
        /// The tyres while they roll: 3 samples for each ground, from little to much slip.
        TYRES_ROLLING = 7,
        /// The tyres while they slide, as above.
        TYRES_SLIDING = 8,
        /// A kart hits concrete, a kerb or the asphalt: 4 samples, from a light to a hard hit. All
        /// impacts belong to no kart.
        HIT_CONCRETE = 20,
        /// A kart hits grass or soil, as above.
        HIT_GRASS = 21,
        /// A kart hits sand, as above.
        HIT_SAND = 22,
        /// A kart hits a metal barrier or hay bales, as above.
        HIT_BARRIER = 23,
        /// A kart hits tyres, as above.
        HIT_TYRES = 24,
        /// A kart hits a wire fence, as above.
        HIT_FENCE = 25,
        /// A kart hits another, as above.
        HIT_KART = 26,
        /// A kart scrapes along concrete, a kerb or the asphalt.
        SCRAPE_CONCRETE = 30,
        /// A kart scrapes over grass or soil.
        SCRAPE_GRASS = 31,
        /// A kart scrapes over sand.
        SCRAPE_SAND = 32,
        /// A kart scrapes along a metal barrier or hay bales.
        SCRAPE_BARRIER = 33,
        /// A kart scrapes along tyres.
        SCRAPE_TYRES = 34,
        /// A kart scrapes along a wire fence.
        SCRAPE_FENCE = 35,
        /// A kart scrapes along another.
        SCRAPE_KART = 36,
        /// The signal at the start of a race. It belongs to no kart.
        SIGNAL = 40,
    }
}

/// How a sound plays.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    /// From 0 to 1, where 1 is as loud as the file.
    pub volume: f32,
    /// How much faster and higher: 1 is as in the file, 2 an octave higher.
    pub pitch: f32,
    /// Starts again whenever it ends. Can't change while it plays.
    pub is_looped: bool,
    /// Comes from [`position`](Self::position), and gets quieter with the distance. Otherwise it
    /// is equally loud everywhere. Can't change while it plays.
    pub is_placed: bool,
    /// Where it comes from.
    pub position: Vec3,
    /// How fast that place moves, in metres per second. What comes closer sounds higher.
    pub velocity: Vec3,
    /// Up to this distance in metres it has its full volume, at twice the distance half of it.
    pub reach: f32,
}

impl Default for Playback {
    /// Once, as in the file, and equally loud everywhere.
    fn default() -> Self {
        Self {
            volume: 1.0,
            pitch: 1.0,
            is_looped: false,
            is_placed: false,
            position: Vec3::default(),
            velocity: Vec3::default(),
            reach: 5.0,
        }
    }
}

impl Playback {
    /// Once and as in the file, from a place in the world.
    pub fn at(position: Vec3) -> Self {
        Self {
            is_placed: true,
            position,
            ..Self::default()
        }
    }

    /// The same in a loop.
    pub fn looped(self) -> Self {
        Self {
            is_looped: true,
            ..self
        }
    }
}

/// A sound that is ready to play, from [`Context::load_sound`] or [`Context::create_sound`].
/// Dropping it stops it wherever it plays, and gives back what it replaces.
#[derive(Debug)]
pub struct Sound(Handle);

/// A sound that is playing, from [`Context::play_sound`]. It goes on without this, so drop it if
/// you don't want to change anything.
#[derive(Debug)]
pub struct PlayingSound {
    number: u32,
    script: ScriptId,
    api: &'static Api,
    /// The engine is only called on the game's main thread
    main_thread: std::marker::PhantomData<*const ()>,
}

impl PlayingSound {
    /// Whether it hasn't ended yet.
    pub fn is_playing(&self) -> bool {
        // SAFETY: on the main thread, because this can't leave it.
        unsafe { (self.api.is_sound_playing)(self.script, self.number) }
    }

    /// Changes volume, pitch, place and speed.
    pub fn change(&mut self, playback: &Playback) {
        // SAFETY: as above, and the playback lives until the call returns.
        unsafe { (self.api.change_sound)(self.script, self.number, playback) };
    }

    /// Stops it.
    pub fn stop(self) {
        // SAFETY: as above.
        unsafe { (self.api.stop_sound)(self.script, self.number) };
    }
}

fn kart_code(kart: Option<i32>) -> i32 {
    kart.unwrap_or(abi::NO_KART)
}

fn sample_code(sample: Option<usize>) -> i32 {
    sample.map_or(-1, |sample| i32::try_from(sample).unwrap_or(i32::MAX))
}

/// # Sounds
///
/// The volume of the game's settings applies to all of them. Only the 32 loudest sounds are heard
/// at a time. Sounds of a script go on while the game is paused.
///
/// Scripts start before the game opens its audio. In [`Script::load`](crate::Script::load) they
/// can load sounds and replace those of the game, but nothing plays yet: that is an error until
/// the first menu shows.
impl Context {
    /// Loads a WAV file, from the script's folder or a full path: uncompressed, with 8 to 32 bits,
    /// mono or stereo. The game stands still meanwhile, so load sounds in
    /// [`Script::load`](crate::Script::load).
    pub fn load_sound(&mut self, path: impl AsRef<Path>) -> Result<Sound> {
        let path = path.as_ref().to_string_lossy();
        let mut number = 0;
        // SAFETY: on the main thread; the path and the place for the answer live until the call
        // returns.
        let status = unsafe { (self.api.load_sound)(self.script, Str::new(&path), &mut number) };
        self.check(status).map(|()| Sound(self.handle(number)))
    }

    /// Makes a sound from samples, -1 to 1, so many per second. With 2 channels, left and right
    /// take turns.
    pub fn create_sound(&mut self, samples: &[f32], rate: u32, channels: u32) -> Result<Sound> {
        let mut number = 0;
        // SAFETY: as above, with as many samples as it says.
        let status = unsafe {
            (self.api.create_sound)(
                self.script,
                samples.as_ptr(),
                samples.len(),
                rate,
                channels,
                &mut number,
            )
        };
        self.check(status).map(|()| Sound(self.handle(number)))
    }

    /// Plays a sound. The same one can play several times at once.
    pub fn play_sound(&mut self, sound: &Sound, playback: &Playback) -> Result<PlayingSound> {
        let mut number = 0;
        // SAFETY: on the main thread, and the playback lives until the call returns.
        let status =
            unsafe { (self.api.play_sound)(self.script, sound.0.number(), playback, &mut number) };
        self.check(status).map(|()| PlayingSound {
            number,
            script: self.script,
            api: self.api,
            main_thread: std::marker::PhantomData,
        })
    }

    /// Plays an Ogg Vorbis file from the disk, from the script's folder or a full path, in place
    /// of what this script played before. Only one can play in the whole game: an error if another
    /// script or the game's menu has it.
    pub fn play_music(&mut self, path: impl AsRef<Path>, volume: f32) -> Result<()> {
        let path = path.as_ref().to_string_lossy();
        // SAFETY: on the main thread, and the path lives until the call returns.
        self.check(unsafe { (self.api.play_music)(self.script, Str::new(&path), volume) })
    }

    /// Whether this script's music is still playing.
    pub fn is_music_playing(&self) -> bool {
        // SAFETY: on the main thread.
        unsafe { (self.api.is_music_playing)(self.script) }
    }

    /// Changes the volume of this script's music, from 0 to 1.
    pub fn set_music_volume(&mut self, volume: f32) {
        // SAFETY: on the main thread.
        unsafe { (self.api.set_music_volume)(self.script, volume) };
    }

    /// Stops this script's music.
    pub fn stop_music(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.api.stop_music)(self.script) };
    }

    /// Holds how loud some of the game's sounds are, as a multiple of what the game wants, from 0
    /// to 4: for one kart, or with `None` for everything of this kind. Volumes for one kart and
    /// for all multiply. A single sound doesn't get louder than its
    /// file, nor [`EVERYTHING`](SoundGroup::EVERYTHING) and [`INTERFACE`](SoundGroup::INTERFACE)
    /// louder than the highest setting of the game.
    pub fn hold_volume(&mut self, kart: Option<i32>, group: SoundGroup, volume: f32) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe { (self.api.hold_volume)(self.script, kart_code(kart), group, volume) })
    }

    /// Lets a volume that this script [holds](Self::hold_volume) go back.
    pub fn release_volume(&mut self, kart: Option<i32>, group: SoundGroup) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_volume)(self.script, kart_code(kart), group) };
    }

    /// Lets the game play a sound of the script in place of one of its own: for one kart, or with
    /// `None` for all, also those that come later; one sample counted from 0, or with `None` all of
    /// them. The game sets pitch and volume as for its own sound. Samples that play all the time,
    /// such as the engine's, are looped, so their ends must fit together.
    pub fn replace_sound(
        &mut self,
        kart: Option<i32>,
        what: GameSound,
        sample: Option<usize>,
        sound: &Sound,
    ) -> Result<()> {
        // SAFETY: on the main thread.
        self.check(unsafe {
            (self.api.replace_sound)(
                self.script,
                kart_code(kart),
                what,
                sample_code(sample),
                sound.0.number(),
            )
        })
    }

    /// Gives the game back a sound that this script [replaces](Self::replace_sound), with the same
    /// kart and sample.
    pub fn restore_sound(&mut self, kart: Option<i32>, what: GameSound, sample: Option<usize>) {
        // SAFETY: on the main thread.
        unsafe {
            (self.api.restore_sound)(self.script, kart_code(kart), what, sample_code(sample));
        };
    }
}
