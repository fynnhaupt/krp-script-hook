//! What the hook tells about the game. These structs are part of the C interface, so both sides
//! use them as they are.

use std::fmt;
use std::ops::{Add, Deref, Mul, Sub};

use crate::kart::Contact;
use crate::session::ChatLine;
use crate::world::HitKind;

/// A short text in a struct of the interface: UTF-8 that ends at the first zero. Use it like a
/// `&str`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Text<const N: usize>([u8; N]);

impl<const N: usize> Default for Text<N> {
    fn default() -> Self {
        Self([0; N])
    }
}

impl<const N: usize> Deref for Text<N> {
    type Target = str;

    fn deref(&self) -> &str {
        let end = self.0.iter().position(|byte| *byte == 0).unwrap_or(N);
        std::str::from_utf8(&self.0[..end]).unwrap_or_default()
    }
}

impl<const N: usize> From<&str> for Text<N> {
    /// Cuts off what doesn't fit.
    fn from(text: &str) -> Self {
        let end = text.floor_char_boundary(N - 1);
        let mut bytes = [0; N];
        bytes[..end].copy_from_slice(&text.as_bytes()[..end]);
        Self(bytes)
    }
}

impl<const N: usize> fmt::Display for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self)
    }
}

impl<const N: usize> fmt::Debug for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<const N: usize> PartialEq<str> for Text<N> {
    fn eq(&self, other: &str) -> bool {
        **self == *other
    }
}

/// Compares the texts, not what lies behind them.
impl<const N: usize> PartialEq for Text<N> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl<const N: usize> PartialEq<&str> for Text<N> {
    fn eq(&self, other: &&str) -> bool {
        **self == **other
    }
}

/// Defines a number with named values. It is no `enum`, because a newer hook may know more values
/// than the script.
macro_rules! codes {
    ($(#[$meta:meta])* $name:ident { $($(#[$value_meta:meta])* $value:ident = $number:literal,)* }) => {
        $(#[$meta])*
        #[repr(transparent)]
        #[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub i32);

        impl $name {
            $($(#[$value_meta])* pub const $value: Self = Self($number);)*

            /// All that this version knows.
            pub const ALL: &[Self] = &[$(Self::$value),*];
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                match *self {
                    $(Self::$value => f.write_str(stringify!($value)),)*
                    Self(number) => write!(f, concat!(stringify!($name), "({})"), number),
                }
            }
        }
    };
}

pub(crate) use codes;

/// A point or a direction in the world: metres, `y` is up. Heading 0° is `+z` and 90° is `+x`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    #[allow(missing_docs)]
    pub x: f32,
    /// Up.
    pub y: f32,
    #[allow(missing_docs)]
    pub z: f32,
}

impl Vec3 {
    /// Makes one from its three parts.
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// The dot product.
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// The length.
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        self + other * -1.0
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;

    fn mul(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }
}

/// Where something is and how it is turned.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Where its right side points.
    pub right: Vec3,
    /// Where its top points.
    pub up: Vec3,
    /// Where its front points.
    pub forward: Vec3,
    /// Where it is.
    pub position: Vec3,
}

impl Default for Pose {
    /// In the origin, facing `+z`.
    fn default() -> Self {
        Self::upright(Vec3::default(), 0.0)
    }
}

impl Pose {
    /// Upright at a place, with a heading in degrees.
    pub fn upright(position: Vec3, heading: f32) -> Self {
        let (sin, cos) = heading.to_radians().sin_cos();
        Self {
            right: Vec3::new(cos, 0.0, -sin),
            up: Vec3::new(0.0, 1.0, 0.0),
            forward: Vec3::new(sin, 0.0, cos),
            position,
        }
    }

    /// The heading in degrees, from -180 to 180.
    pub fn heading(&self) -> f32 {
        self.forward.x.atan2(self.forward.z).to_degrees()
    }

    /// Turns a point given in the thing's own axes (right, up, forward) into one of the world.
    pub fn point(&self, local: Vec3) -> Vec3 {
        self.position + self.right * local.x + self.up * local.y + self.forward * local.z
    }
}

codes! {
    /// What the ground is made of. A kart's wheels report every kind of asphalt and the painted
    /// lines as [`ASPHALT`](Self::ASPHALT); [`Context::ground`](crate::Context::ground) tells them
    /// apart.
    Surface {
        /// Asphalt.
        ASPHALT = 0,
        /// A second kind, with slightly less grip.
        ASPHALT_2 = 1,
        /// A third kind, with a bit less again.
        ASPHALT_3 = 2,
        /// Concrete.
        CONCRETE = 3,
        /// Grass.
        GRASS = 4,
        /// Sand.
        SAND = 5,
        /// A kerb.
        KERB = 6,
        /// Soil.
        SOIL = 7,
        /// A painted line.
        PAINT = 8,
        /// Artificial turf.
        TURF = 9,
    }
}

/// A kart in the session, with or without a place on the track right now.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Kart {
    /// The race number, which names a kart everywhere in this library.
    pub number: i32,
    /// It is the player's own. Nobody is the player in a replay file.
    pub is_player: bool,
    /// Its driver is connected. A driver who left can stay in the list for the replay.
    pub is_connected: bool,
    /// It is on the track and has a [`KartState`].
    pub on_track: bool,
    /// The driver's name.
    pub driver: Text<96>,
    /// The name on the driver's suit.
    pub suit_name: Text<96>,
    /// The kart's folder name.
    pub kart: Text<96>,
    /// The bodywork.
    pub bodywork: Text<96>,
    /// The paint; one that starts with `*` belongs to the bodywork.
    pub paint: Text<96>,
    /// The helmet.
    pub helmet: Text<96>,
    /// The helmet's paint.
    pub helmet_paint: Text<96>,
    /// The suit's paint.
    pub suit_paint: Text<96>,
}

/// One wheel of a kart. What is said here about the player's kart and the karts of others holds for
/// a script in a player's game; for one on a server see
/// [`server::Context::kart_state`](crate::server::Context::kart_state).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel {
    /// It touches the ground.
    pub on_ground: bool,
    /// What it stands on.
    pub surface: Surface,
    /// How wet the ground is there, 0 to 1.
    pub wetness: f32,
    /// The load on it, in newtons. Only for the player's kart.
    pub load: f32,
    /// Where it touches the ground.
    pub contact: Vec3,
    /// Where the ground's surface points there.
    pub normal: Vec3,
    /// Its place and direction.
    pub pose: Pose,
    /// Slip along the wheel, as a multiple of where the tyre grips best.
    pub slip_ratio: f32,
    /// Slip to the side, as a multiple of where the tyre grips best.
    pub slip_angle: f32,
    /// How fast it turns, in radians per second.
    pub angular_speed: f32,
    /// Its radius under load, in metres. For the karts of other players the one without load.
    pub radius: f32,
    /// Wear of the tread's three zones. `0` for the karts of other players.
    pub wear: [f32; 3],
    /// Temperature of the tread's three zones, in °C. Only for the player's kart.
    pub tread_temperature: [f32; 3],
    /// Temperature inside the tyre, in °C. Only for the player's kart.
    pub inner_temperature: f32,
    /// The pressure as it is now, so with a warm tyre more than in the setup, in kPa. Only for the
    /// player's kart.
    pub pressure: f32,
    /// How far it leans against the ground, in degrees; negative if its top leans towards the
    /// kart. Only for the player's kart.
    pub camber: f32,
    /// The load on it as a multiple of a quarter of the kart's weight.
    pub relative_load: f32,
    /// What sticks to it, 0 to 1 each: dust, grass and sand. Only for the player's kart.
    pub dirt: [f32; 3],
}

/// The state of a kart on the track.
///
/// The game knows less about other players' karts and karts in a replay: fields marked "only for
/// the player's kart" are `0` for them, but a spawned kart has these too. What a server knows is
/// told at [`server::Context::kart_state`](crate::server::Context::kart_state).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct KartState {
    /// Where it is: a point on the chassis a few centimetres above the ground, not the centre of
    /// gravity.
    pub pose: Pose,
    /// Velocity in the world, in metres per second.
    pub velocity: Vec3,
    /// Speed in metres per second.
    pub speed: f32,
    /// How fast it turns about its axes (right, up, forward), in radians per second. `0` in a
    /// replay.
    pub angular_velocity: Vec3,
    /// Acceleration along its axes (right, up, forward) in g, without gravity. Only for the
    /// player's kart.
    pub acceleration: Vec3,
    /// From -1 (left) to 1 (right).
    pub steering: f32,
    /// 0 to 1, after the driving aids.
    pub throttle: f32,
    /// 0 to 1.
    pub brake: f32,
    /// 0 to 1.
    pub front_brake: f32,
    /// 0 to 1; `0` is engaged.
    pub clutch: f32,
    /// Engine speed in revolutions per minute.
    pub rpm: f32,
    /// The gear; `0` is neutral, or a kart without a gearbox.
    pub gear: i32,
    /// The engine doesn't run.
    pub is_stalled: bool,
    /// The driver is tucked in. He does that while [`TUCK`](crate::Control::TUCK) is on, but starts
    /// only with the wheel almost straight, the head turned to neither side and no gesture going
    /// on. Never where the server forbids tucking.
    pub is_tucked: bool,
    /// In litres. Only for the player's kart.
    pub fuel: f32,
    /// In °C. Only for the player's kart.
    pub cylinder_temperature: f32,
    /// In °C. Only for the player's kart.
    pub engine_temperature: f32,
    /// In °C. Only for the player's kart.
    pub water_temperature: f32,
    /// In percent. Only for the player's kart.
    pub engine_damage: f32,
    /// Driven since it went on the track, in metres. Only for the player's kart.
    pub distance: f32,
    /// Simulated time since it went on the track, in milliseconds. Only for the player's kart.
    pub time: i32,
    /// Front left, front right, rear left, rear right.
    pub wheels: [Wheel; 4],
    /// How high the chassis is above the ground at the front and at the rear, in metres. Only for
    /// the player's kart.
    pub ride_height: [f32; 2],
    /// How far the chassis bends at each corner, as an angle in radians. In the order of the wheels.
    pub flex: [f32; 4],
}

/// The player's kart at one step of the simulation; see
/// [`Script::telemetry`](crate::Script::telemetry).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Telemetry {
    /// Simulated time since the kart went on the track, in seconds.
    pub time: f32,
    /// The part of the lap that is done, 0 to 1 from the finish line.
    pub lap_position: f32,
    /// Torque that the front tyres put on the steering, in Nm, averaged since the last telemetry.
    pub steering_torque: f32,
    /// Everything else.
    pub state: KartState,
}

codes! {
    /// The kind of event the game is in.
    EventKind {
        /// None.
        NONE = 0,
        /// A replay from a file.
        REPLAY = -1,
        /// Testing: alone, or a server's testing day.
        TESTING = 1,
        /// A race event.
        RACE = 2,
        /// A challenge.
        CHALLENGE = 4,
    }
}

codes! {
    /// The kind of a session.
    SessionKind {
        /// Before the first session.
        WAITING = 0,
        /// Testing.
        TESTING = 1,
        /// Practice.
        PRACTICE = 2,
        /// Qualifying.
        QUALIFYING = 3,
        /// The warmup.
        WARMUP = 4,
        /// A qualifying heat.
        HEAT = 5,
        /// A second-chance heat.
        SECOND_CHANCE = 6,
        /// The prefinal.
        PREFINAL = 7,
        /// The final, or a challenge's race.
        FINAL = 8,
    }
}

impl SessionKind {
    /// It is a race and not run against the clock.
    pub fn is_race(self) -> bool {
        self >= Self::HEAT
    }
}

codes! {
    /// How far a session is. A test session has [`NONE`](Self::NONE) all the time.
    SessionState {
        /// There are no states, or it hasn't begun.
        NONE = 0,
        /// It runs.
        RUNNING = 16,
        /// The start lights of a race.
        LIGHTS = 32,
        /// The warm-up lap.
        WARMUP_LAP = 128,
        /// The karts go to the grid.
        PRE_START = 256,
        /// It is over, but the karts may still be on the track.
        OVER = 512,
        /// It is completed, and the next one follows.
        COMPLETED = 1024,
        /// The rolling start.
        ROLLING_START = 2048,
        /// An admin orders the grid.
        GRID_EDIT = 4096,
        /// The admin is done with the grid.
        GRID_DONE = 8192,
    }
}

codes! {
    /// The sky.
    Conditions {
        /// Clear.
        CLEAR = 0,
        /// Cloudy.
        CLOUDY = 1,
        /// Rain.
        RAIN = 2,
    }
}

/// The session that runs.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Session {
    /// The kind of the event it belongs to.
    pub event: EventKind,
    /// The kind of the session.
    pub kind: SessionKind,
    /// Which one of several of its kind, from 0.
    pub group: i32,
    /// How far it is.
    pub state: SessionState,
    /// In milliseconds. Passed in a test session; left in a timed session that runs and in the
    /// states before a race; passed in a race that runs, and in every state after the end.
    pub time: i32,
    /// Its length in minutes, `0` if it is given in laps or has none.
    pub minutes: i32,
    /// Its length in laps, `0` if it is given in minutes or has none.
    pub laps: i32,
    /// The sky.
    pub conditions: Conditions,
    /// In °C.
    pub air_temperature: f32,
    /// In °C.
    pub track_temperature: f32,
    /// In metres per second.
    pub wind_speed: f32,
    /// The wind's direction in degrees.
    pub wind_direction: f32,
}

codes! {
    /// Whether a driver is still in a race.
    DriverState {
        /// Racing, or not a race.
        RACING = 0,
        /// Did not start.
        DID_NOT_START = 1,
        /// Retired.
        RETIRED = 2,
        /// Disqualified.
        DISQUALIFIED = 3,
    }
}

/// A driver's place in the session.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Standing {
    /// The kart's race number.
    pub number: i32,
    /// From 1.
    pub position: i32,
    /// Whether the driver is still in the race.
    pub state: DriverState,
    /// Completed laps.
    pub laps: i32,
    /// The best lap in milliseconds, `0` without one.
    pub best_lap: i32,
    /// The number of the best lap, from 1.
    pub best_lap_number: i32,
    /// Behind the leader in milliseconds: in a race at the last crossing of the line, else between
    /// the best laps. `0` without a lap.
    pub gap: i32,
    /// Behind the leader in laps, in a race.
    pub gap_laps: i32,
    /// Time penalties in a race, in milliseconds.
    pub penalty: i32,
    /// In the pit.
    pub in_pit: bool,
}

/// Who drives.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Driver {
    /// The kart's race number.
    pub number: i32,
    /// The driver's name.
    pub name: Text<128>,
    /// The kart's name.
    pub kart: Text<128>,
    /// The kart's short name.
    pub kart_short: Text<128>,
    /// The kart's categories.
    pub categories: Text<128>,
}

/// A completed lap.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Lap {
    /// The kart's race number.
    pub number: i32,
    /// Which lap, from 1.
    pub lap: i32,
    /// It counts. A lap with a missed checkpoint doesn't.
    pub is_valid: bool,
    /// In milliseconds. An invalid lap has one only in a race.
    pub time: i32,
    /// From the start of the lap, in milliseconds; `0` if it wasn't timed.
    pub splits: [i32; 2],
    /// At the speed trap, in metres per second.
    pub speed: f32,
}

/// Somebody on the server, who may only watch.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Player {
    /// The number the server knows the player by. Not the race number.
    pub id: i32,
    /// The player's name.
    pub name: Text<96>,
    /// It is the player at this computer.
    pub is_me: bool,
    /// Watches and doesn't drive.
    pub is_spectator: bool,
    /// The race number of the player's kart, `0` without one.
    pub number: i32,
}

/// The track of the open event.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TrackInfo {
    /// The folder's name.
    pub id: Text<96>,
    /// The layout's folder, empty for the main one.
    pub layout: Text<96>,
    /// The name.
    pub name: Text<128>,
    /// The length of the centre line in metres.
    pub length: f32,
    /// The finish line, in metres along the centre line.
    pub finish: f32,
    /// The two splits, in metres along the centre line.
    pub splits: [f32; 2],
    /// The speed trap, in metres along the centre line.
    pub speed_trap: f32,
}

/// A piece of the centre line.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Segment {
    /// In metres.
    pub length: f32,
    /// In metres, positive for a curve to the right, negative to the left, `0` for a straight.
    pub radius: f32,
    /// The heading at its start, in degrees.
    pub heading: f32,
    /// Where it starts. `y` is the height of the centre line there.
    pub start: Vec3,
}

/// The ground at one place.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Ground {
    /// The place.
    pub position: Vec3,
    /// Where its surface points.
    pub normal: Vec3,
    /// What it is made of.
    pub surface: Surface,
    /// Rubber on it, 0 to 1.
    pub rubber: f32,
    /// Marbles on it, 0 to 1.
    pub marbles: f32,
    /// How wet it is, 0 to 1.
    pub wetness: f32,
}

codes! {
    /// Why a driver was disqualified.
    Disqualification {
        /// A jump start. Also what a driver has who was not disqualified.
        JUMP_START = 0,
        /// Too many offences.
        TOO_MANY_OFFENCES = 1,
        /// Too fast in the rolling start.
        TOO_FAST = 2,
        /// Too slow in the rolling start.
        TOO_SLOW = 3,
        /// Left the corridor in the rolling start.
        LEFT_CORRIDOR = 4,
        /// Overtook in the rolling start.
        OVERTAKING = 5,
        /// By the race director.
        RACE_DIRECTOR = 6,
    }
}

codes! {
    /// What a penalty is for.
    Offence {
        /// A jump start.
        JUMP_START = 1,
        /// Cut the track.
        CUTTING = 2,
        /// Too fast in the rolling start.
        TOO_FAST = 3,
        /// Too slow in the rolling start.
        TOO_SLOW = 4,
        /// Left the corridor in the rolling start.
        LEFT_CORRIDOR = 5,
        /// Overtook in the rolling start.
        OVERTAKING = 6,
    }
}

/// Something that happened in the game; see [`Script::event`](crate::Script::event).
///
/// `number` is the race number of the kart it is about, and may be the player's.
///
/// Laps and penalties from before the player joined don't come; ask
/// [`Context::standings`](crate::Context::standings) for them.
//
// The C interface passes it as this tagged union. New ones go to the end.
#[repr(C, u32)]
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
#[expect(
    clippy::large_enum_variant,
    reason = "scripts get a reference, and a box can't cross the C interface"
)]
pub enum Event {
    /// The player joined an event or opened a replay file. The session and the karts follow.
    Opened(EventKind),
    /// The event or the replay file was closed.
    Closed,
    /// Another session runs now, or the same one began again, which clears its laps. Also comes for
    /// the first one after [`Opened`](Self::Opened).
    SessionStarted {
        /// Its kind.
        kind: SessionKind,
        /// Which one of several of its kind, from 0.
        group: i32,
    },
    /// The session went on to another state.
    SessionState(SessionState),
    /// The player's kart was put on the track.
    Entered,
    /// The player's kart left the track.
    Left,
    /// The player can drive: after [`Entered`](Self::Entered), and after a pause.
    Started,
    /// The game was paused while the player was on the track.
    Stopped,
    /// A driver is there, also those who were there before the player and the player.
    DriverJoined {
        #[allow(missing_docs)]
        number: i32,
    },
    /// A driver has left.
    DriverLeft {
        #[allow(missing_docs)]
        number: i32,
    },
    /// A driver completed a lap.
    Lap(Lap),
    /// A driver passed a split.
    Split {
        #[allow(missing_docs)]
        number: i32,
        /// Which lap, from 1.
        lap: i32,
        /// Which split, from 0.
        split: i32,
        /// Since the start of the lap, in milliseconds.
        time: i32,
    },
    /// A driver passed the speed trap.
    Speed {
        #[allow(missing_docs)]
        number: i32,
        /// Which lap, from 1.
        lap: i32,
        /// In metres per second.
        speed: f32,
    },
    /// A driver is out of the race.
    Out {
        #[allow(missing_docs)]
        number: i32,
        /// How.
        state: DriverState,
        /// Why, if disqualified.
        reason: Disqualification,
    },
    /// A driver got a penalty.
    Penalty {
        #[allow(missing_docs)]
        number: i32,
        /// In which lap, from 1.
        lap: i32,
        /// What for.
        offence: Offence,
        /// Added to the race time, in milliseconds; `0` if the driver was put to the last place
        /// instead.
        time: i32,
    },
    /// A line appeared in the chat. Those that scripts write or send don't come.
    Chat(ChatLine),
    /// A value of the [server script's state](crate::server#shared-state) is another one now, or
    /// gone: [`Context::state`](crate::Context::state) gives it. Comes for each value that the
    /// server had set before the player joined, too, and for all of them when the server
    /// script stops, the event starts again or the player leaves. Only the server script's
    /// counterpart gets it.
    StateChanged {
        /// The name of the value.
        key: Text<65>,
    },
    /// A kart has begun to touch a wall, an object or another kart, however short it was. Between
    /// two karts it comes once, and the player's kart is its `number`.
    ///
    /// A kart that slides along a wall can bounce off it, and touches it anew each time. While it
    /// still touches the same thing with one part, hits with another part aren't told. Nor is,
    /// while the game draws no track, as in the pit, a hit shorter than a frame if the same two hit
    /// each other before. While the player watches a replay, contacts aren't told either.
    Contact(Contact),
    /// A kart has stopped touching something, also because one of them has left the track. Always
    /// follows a [`Contact`](Self::Contact), with the same numbers. Doesn't come if the event
    /// closes meanwhile.
    ContactEnded {
        #[allow(missing_docs)]
        number: i32,
        /// What it touched.
        kind: HitKind,
        /// Which one, as in [`Contact::other`].
        other: i32,
    },
    /// A part has come off a kart; see [`Context::bodywork_parts`](crate::Context::bodywork_parts).
    PartLost {
        #[allow(missing_docs)]
        number: i32,
        /// The part's name.
        name: Text<96>,
    },
    /// Another script in the player's game has started, whichever of the two was first. Messages
    /// can go to it, and all of its own come after this.
    ScriptStarted {
        /// Its name.
        name: Text<768>,
    },
    /// Another script in the player's game has crashed, and is switched off. Its last messages came
    /// before this. Doesn't come when all scripts stop together, as when the player
    /// joins [a server](crate#on-a-server).
    ScriptStopped {
        /// Its name.
        name: Text<768>,
    },
}

impl Event {
    /// How many there are in this version of the interface.
    pub(crate) const COUNT: u32 = 22;
}

/// A place given along the track.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TrackPosition {
    /// Metres from the start of the centre line, which is not the finish line.
    pub along: f32,
    /// Metres to the right of the centre line; negative to the left.
    pub beside: f32,
}

/// A line across the track that a kart must cross on every lap; see
/// [`Context::checkpoints`](crate::Context::checkpoints).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Checkpoint {
    /// Its left end, seen in driving direction, on the ground. If there is no ground, it has the
    /// height of the centre line.
    pub left: Vec3,
    /// Its right end.
    pub right: Vec3,
    /// Where it is along the centre line, in metres, as in
    /// [`TrackPosition::along`].
    pub along: f32,
    /// What it costs in a race to miss it, in milliseconds. The game adds up what was missed in a
    /// lap and rounds that up to whole seconds.
    pub penalty: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_between_characters() {
        assert_eq!(Text::<8>::from("Zoë"), "Zoë");
        assert_eq!(Text::<4>::from("Zoë!"), "Zo");
        assert_eq!(Text::<4>::default(), "");
    }

    #[test]
    fn the_longest_names_of_the_game_fit() {
        // 31 characters of its code page, of which some take three bytes here
        let name = "€".repeat(31);
        let look = crate::KartLook {
            paint: name.as_str().into(),
            ..Default::default()
        };
        assert_eq!(look.paint, name.as_str());
        let kart = Kart {
            driver: name.as_str().into(),
            ..Kart::default()
        };
        assert_eq!(kart.driver, name.as_str());
    }

    #[test]
    fn codes_show_their_names() {
        assert_eq!(format!("{:?}", Surface::KERB), "KERB");
        assert_eq!(format!("{:?}", Surface(12)), "Surface(12)");
    }

    #[test]
    fn a_heading_of_90_degrees_faces_x() {
        let pose = Pose::upright(Vec3::new(1.0, 2.0, 3.0), 90.0);
        assert!((pose.heading() - 90.0).abs() < 1e-3);
        let ahead = pose.point(Vec3::new(0.0, 0.0, 10.0));
        assert!((ahead - Vec3::new(11.0, 2.0, 3.0)).length() < 1e-4);
        // Right of somebody who looks along +x is -z
        let beside = pose.point(Vec3::new(1.0, 0.0, 0.0));
        assert!((beside - Vec3::new(1.0, 2.0, 2.0)).length() < 1e-4);
    }
}
