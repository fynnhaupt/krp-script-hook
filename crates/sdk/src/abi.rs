//! The C interface between the hook and a script. The rest of this crate wraps it; a script
//! written with the crate doesn't need it.
//!
//! Before 1.0 a script needs a hook with the same version of the interface. From 1.0 on the
//! interface only grows: new fields go to the end of [`Api`], and new kinds of [`Call`] are ones a
//! script may ignore.

use std::ffi::{c_char, c_void};

use crate::change::{Aid, KartValue, SetupChange, SetupChoices, SetupItem, WorldValue};
use crate::content::{
    InstalledBodywork, InstalledHelmet, InstalledKart, InstalledPaint, InstalledTrack,
};
use crate::controller::{BoundInput, Controller, ControllerInput, ForceFeedback};
use crate::data::{
    Checkpoint, Driver, Ground, Kart, KartState, Lap, Offence, Player, Pose, Segment, Session,
    Standing, Text, TrackInfo, TrackPosition, Vec3,
};
use crate::draw::{Color, Font, ImageInfo, Shape};
use crate::effects::{EffectLook, GameEffect, ParticleFile, ParticleLook, TrailLook};
use crate::event::{EventRules, Flags, PitLight, StartLights};
use crate::garage::{SavedSetup, TyreSet};
use crate::input::{Button, Control, Focus, Hotkey, Key, Mouse};
use crate::kart::{BodyworkPart, Contact, KartInfo, TorquePoint};
use crate::object::{LampLight, Mount};
use crate::replay::{Replay, TimeSpan};
use crate::session::{ChatLine, Light, SessionPlan, Weather};
use crate::settings::Settings;
use crate::sound::{GameSound, Playback, SoundGroup};
use crate::track_object::TrackObject;
use crate::view::{HudPart, KartPart, ViewValue};
use crate::viewpoint::{Picture, Viewpoint};
use crate::world::{Camera, GhostPose, KartControls, KartLook, ObjectShape, RayHit, WorldShape};

/// The version of this interface, as a script and the hook each were built with it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    /// Changes when old scripts stop working.
    pub major: u32,
    /// Changes when something is added; before 1.0 also when old scripts stop working.
    pub minor: u32,
}

/// The version of the interface in this crate.
pub const VERSION: Version = Version {
    major: 0,
    minor: 22,
};

/// In place of a kart's number: no kart in particular.
pub const NO_KART: i32 = i32::MIN;

impl Version {
    /// Whether a hook with this version can run a script built with `script`.
    pub fn runs(self, script: Self) -> bool {
        if self.major == 0 {
            self == script
        } else {
            self.major == script.major && self.minor >= script.minor
        }
    }
}

/// UTF-8 text, borrowed for the length of a call.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Str {
    /// The first byte.
    pub data: *const u8,
    /// The number of bytes.
    pub size: usize,
}

impl Str {
    /// Borrows a text. The result must not outlive it.
    pub fn new(text: &str) -> Self {
        Self {
            data: text.as_ptr(),
            size: text.len(),
        }
    }

    /// The text, with a replacement character for what isn't UTF-8.
    ///
    /// # Safety
    /// `data` must be null or lead to `size` bytes.
    pub unsafe fn read(self) -> String {
        if self.data.is_null() {
            return String::new();
        }
        // SAFETY: guaranteed by the caller.
        let bytes = unsafe { std::slice::from_raw_parts(self.data, self.size) };
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// Bytes, borrowed for the length of a call.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Bytes {
    /// The first byte.
    pub data: *const u8,
    /// The number of bytes.
    pub size: usize,
}

impl Bytes {
    /// Borrows bytes. The result must not outlive them.
    pub fn new(bytes: &[u8]) -> Self {
        Self {
            data: bytes.as_ptr(),
            size: bytes.len(),
        }
    }

    /// A copy of the bytes.
    ///
    /// # Safety
    /// `data` must be null or lead to `size` bytes.
    pub unsafe fn read(self) -> Vec<u8> {
        if self.data.is_null() {
            return vec![];
        }
        // SAFETY: guaranteed by the caller.
        unsafe { std::slice::from_raw_parts(self.data, self.size) }.to_vec()
    }
}

/// What a function of either side returns.
pub type Status = i32;
/// It worked.
pub const OK: Status = 0;
/// It failed; [`Api::last_error`] has the text.
pub const FAILED: Status = 1;
/// Another script has it; [`Api::last_error`] has that script's name.
pub const TAKEN: Status = 2;
/// The script panicked. The hook doesn't call it again.
pub const PANICKED: Status = 3;
/// There is nothing to tell, such as about a session when none runs.
pub const NOTHING: Status = 4;

/// The number the hook knows a script by.
pub type ScriptId = u32;

/// The name of the function that a script exports; see [`Entry`].
pub const ENTRY: &std::ffi::CStr = c"krp_script_hook_script";

/// The function that a script exports as [`ENTRY`].
pub type Entry = unsafe extern "C" fn() -> *const Descriptor;

/// What a script tells the hook about itself. Lives as long as the script's DLL.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Descriptor {
    /// The interface the script was built with. Stays the first field in every version.
    pub version: Version,
    /// Starts the script and writes its state, which the hook passes back to `call`.
    pub load:
        unsafe extern "C" fn(api: *const Api, script: ScriptId, state: *mut *mut c_void) -> Status,
    /// Calls the script. `data` depends on the kind; see [`Call`].
    pub call: unsafe extern "C" fn(state: *mut c_void, kind: u32, data: *const c_void) -> Status,
}

/// The kinds of calls into a script. A script returns [`OK`] for kinds it doesn't know.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// The last call; the state is gone afterwards. No data.
    Unload = 0,
    /// Once per frame, with a [`Frame`].
    Frame = 1,
    /// Something happened in the game, with an [`Event`](crate::Event).
    Event = 2,
    /// The player's kart was simulated for another 10 ms, with a
    /// [`Telemetry`](crate::Telemetry).
    Telemetry = 3,
    /// A hotkey of the script was pressed, with a [`Hotkey`].
    Hotkey = 4,
    /// The script's counterpart has sent a message, with a [`Message`], or on a server with a
    /// [`server::abi::Message`](crate::server::abi::Message).
    Message = 5,
    /// A player has written a command of the server script, with a
    /// [`server::abi::CommandCall`](crate::server::abi::CommandCall).
    Command = 6,
    /// Somebody wants to join the server, with a
    /// [`server::abi::Question`](crate::server::abi::Question). Only for server scripts.
    Applicant = 7,
    /// An input that the script has registered as a hotkey was pressed, with a
    /// [`ControllerInput`].
    ControllerHotkey = 8,
    /// Another script in the same process has sent a message, with a [`ScriptMessage`].
    ScriptMessage = 9,
}

/// The data of [`Call::Message`] for a script of a player.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Message {
    /// The message's name.
    pub name: Str,
    /// What was sent with it.
    pub data: Bytes,
}

/// The data of [`Call::ScriptMessage`], for scripts of players and for server scripts.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ScriptMessage {
    /// The name of the script that has sent it.
    pub script: Str,
    /// The message's name.
    pub name: Str,
    /// What was sent with it.
    pub data: Bytes,
}

impl ScriptMessage {
    /// A copy of the script's name, the message's name and the data.
    ///
    /// # Safety
    /// All parts must be valid.
    pub(crate) unsafe fn read(&self) -> (String, String, Vec<u8>) {
        // SAFETY: guaranteed by the caller.
        unsafe { (self.script.read(), self.name.read(), self.data.read()) }
    }
}

/// The data of [`Call::Frame`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// The time since the last frame, in seconds.
    pub elapsed: f32,
}

/// How serious a log line is.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Normal output.
    Info = 0,
    /// Something is off, but it goes on.
    Warning = 1,
    /// Something failed.
    Error = 2,
}

/// Changes something about a kart, given by its race number.
pub type SetKart<T> = unsafe extern "C" fn(ScriptId, kart: i32, T) -> Status;

/// Writes one thing, or returns [`NOTHING`].
pub type Ask<T> = unsafe extern "C" fn(ScriptId, out: *mut T) -> Status;
/// Asks something about an input of a controller.
pub type AskInput<T> = unsafe extern "C" fn(ScriptId, *const ControllerInput) -> T;
/// Writes at most `room` things and returns how many there are.
pub type List<T> = unsafe extern "C" fn(ScriptId, out: *mut T, room: usize) -> usize;

/// The hook's functions. All but `log` may only be called on the game's main thread, inside a
/// call into the script.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Api {
    /// The interface of the hook. Stays the first field in every version.
    pub version: Version,
    /// Writes a line into the log. Works on every thread.
    pub log: unsafe extern "C" fn(ScriptId, level: u32, text: Str),
    /// Copies the text of the script's last error, at most `size` bytes. Returns its length.
    pub last_error: unsafe extern "C" fn(ScriptId, buffer: *mut c_char, size: usize) -> usize,
    /// Copies the script's name, which is that of its folder. As `last_error`.
    pub name: unsafe extern "C" fn(ScriptId, buffer: *mut c_char, size: usize) -> usize,
    /// Copies the path of the script's folder. As `last_error`.
    pub folder: unsafe extern "C" fn(ScriptId, buffer: *mut c_char, size: usize) -> usize,
    /// Copies the path of the open screen. As `last_error`.
    pub screen: unsafe extern "C" fn(ScriptId, buffer: *mut c_char, size: usize) -> usize,
    /// Whether the game is paused.
    pub is_paused: unsafe extern "C" fn(ScriptId) -> bool,
    /// Whether the player is in a session that nobody else can join.
    pub is_alone: unsafe extern "C" fn(ScriptId) -> bool,
    /// All karts.
    pub karts: List<Kart>,
    /// The state of a kart on the track, by its race number.
    pub kart_state: unsafe extern "C" fn(ScriptId, number: i32, out: *mut KartState) -> Status,
    /// The session.
    pub session: Ask<Session>,
    /// The standings, the leader first.
    pub standings: List<Standing>,
    /// The drivers of the event.
    pub drivers: List<Driver>,
    /// The laps of a driver, by race number.
    pub laps: unsafe extern "C" fn(ScriptId, number: i32, out: *mut Lap, room: usize) -> usize,
    /// The players on the server.
    pub players: List<Player>,
    /// The track.
    pub track: Ask<TrackInfo>,
    /// The centre line of the track.
    pub centre_line: List<Segment>,
    /// The ground below a point.
    pub ground: unsafe extern "C" fn(ScriptId, below: Vec3, out: *mut Ground) -> Status,
    /// Where a point is along the track.
    pub track_position:
        unsafe extern "C" fn(ScriptId, point: Vec3, out: *mut TrackPosition) -> Status,
    /// The place in the world of a position along the track.
    pub track_pose:
        unsafe extern "C" fn(ScriptId, position: TrackPosition, out: *mut Pose) -> Status,
    /// Registers a hotkey.
    pub register_hotkey: unsafe extern "C" fn(ScriptId, Hotkey) -> Status,
    /// Gives a hotkey back.
    pub release_hotkey: unsafe extern "C" fn(ScriptId, Hotkey),
    /// The state of a key.
    pub key: unsafe extern "C" fn(ScriptId, Key) -> Button,
    /// The value of a driving control.
    pub control: unsafe extern "C" fn(ScriptId, Control) -> f32,
    /// Takes the input from the game, or changes how much of it.
    pub take_input: unsafe extern "C" fn(ScriptId, Focus) -> Status,
    /// Gives the input back.
    pub release_input: unsafe extern "C" fn(ScriptId),
    /// The mouse, if the script has the input.
    pub mouse: Ask<Mouse>,
    /// Copies the text typed since the last frame, with `\r` for Enter, `\b` for Backspace and
    /// `\t` for Tab, if the script has all input. As `last_error`.
    pub typed_text: unsafe extern "C" fn(ScriptId, buffer: *mut c_char, size: usize) -> usize,
    /// Draws a shape over this frame's picture. Copies the text in it.
    pub draw: unsafe extern "C" fn(ScriptId, *const Shape),
    /// The width of the screen, which is 1080 high.
    pub screen_width: unsafe extern "C" fn(ScriptId) -> f32,
    /// The width of a line of text of a height.
    pub text_width: unsafe extern "C" fn(ScriptId, Font, size: f32, text: Str) -> f32,
    /// Loads a picture; a relative path starts at the script's folder.
    pub load_image: unsafe extern "C" fn(ScriptId, path: Str, out: *mut ImageInfo) -> Status,
    /// Makes a picture from `width * height` pixels, each with red, green, blue and alpha.
    pub create_image: unsafe extern "C" fn(
        ScriptId,
        width: u32,
        height: u32,
        pixels: *const [u8; 4],
        out: *mut ImageInfo,
    ) -> Status,
    /// Frees a picture.
    pub free_image: unsafe extern "C" fn(ScriptId, image: u32),
    /// Holds a driving control at a value.
    pub hold_control: unsafe extern "C" fn(ScriptId, Control, value: f32) -> Status,
    /// Gives a driving control back to the player.
    pub release_control: unsafe extern "C" fn(ScriptId, Control),
    /// Holds a driving aid on or off.
    pub hold_aid: unsafe extern "C" fn(ScriptId, Aid, is_on: bool) -> Status,
    /// Leaves a driving aid to the player's settings.
    pub release_aid: unsafe extern "C" fn(ScriptId, Aid),
    /// Shifts a kart up or down.
    pub shift: SetKart<bool>,
    /// Puts a kart on the ground, standing; `reset` makes it as new.
    pub place_kart: unsafe extern "C" fn(
        ScriptId,
        kart: i32,
        position: Vec3,
        heading: f32,
        reset: bool,
    ) -> Status,
    /// Moves and turns a kart with its speed.
    pub move_kart: SetKart<*const Pose>,
    /// Sets the velocity of a kart in the world.
    pub set_velocity: SetKart<Vec3>,
    /// Sets the angular velocity of a kart about its axes.
    pub set_angular_velocity: SetKart<Vec3>,
    /// A value of a kart.
    pub kart_value: unsafe extern "C" fn(ScriptId, kart: i32, KartValue, out: *mut f32) -> Status,
    /// Sets or holds a value of a kart.
    pub set_kart_value: unsafe extern "C" fn(ScriptId, kart: i32, KartValue, amount: f32) -> Status,
    /// Lets a held value of a kart go back.
    pub release_kart_value: unsafe extern "C" fn(ScriptId, kart: i32, KartValue),
    /// A value of the world.
    pub world_value: unsafe extern "C" fn(ScriptId, WorldValue, out: *mut f32) -> Status,
    /// Holds a value of the world.
    pub hold_world_value: unsafe extern "C" fn(ScriptId, WorldValue, amount: f32) -> Status,
    /// Lets a value of the world go back.
    pub release_world_value: unsafe extern "C" fn(ScriptId, WorldValue),
    /// What a kart offers for an item of its setup.
    pub setup_item:
        unsafe extern "C" fn(ScriptId, kart: i32, SetupItem, out: *mut SetupChoices) -> Status,
    /// Copies the name of a choice, without a zero at the end. Returns its length, or `0` if there
    /// is no such choice.
    pub setup_choice: unsafe extern "C" fn(
        ScriptId,
        kart: i32,
        SetupItem,
        index: i32,
        buffer: *mut c_char,
        size: usize,
    ) -> usize,
    /// Changes the setup of a kart, all of the changes or none.
    pub change_setup: unsafe extern "C" fn(
        ScriptId,
        kart: i32,
        changes: *const SetupChange,
        count: usize,
    ) -> Status,
    /// Where the last picture of the world was seen from.
    pub camera: Ask<Camera>,
    /// Holds the camera.
    pub hold_camera: unsafe extern "C" fn(ScriptId, *const Camera) -> Status,
    /// Gives the camera back.
    pub release_camera: unsafe extern "C" fn(ScriptId),
    /// Copies the name of one of the game's cameras, as `setup_choice`.
    pub game_camera_name:
        unsafe extern "C" fn(ScriptId, index: i32, buffer: *mut c_char, size: usize) -> usize,
    /// Where one of the game's cameras is.
    pub game_camera: unsafe extern "C" fn(ScriptId, index: i32, out: *mut Camera) -> Status,
    /// Draws a shape into this frame's world. Copies the text in it.
    pub draw_in_world: unsafe extern "C" fn(ScriptId, *const WorldShape, through_walls: bool),
    /// Puts an object into the world and gives its number, which is never `0`.
    pub create_object:
        unsafe extern "C" fn(ScriptId, *const ObjectShape, *const Pose, out: *mut u32) -> Status,
    /// Moves an object.
    pub place_object: unsafe extern "C" fn(ScriptId, object: u32, *const Pose),
    /// Sets how much of an object or a ghost is visible.
    pub fade_object: unsafe extern "C" fn(ScriptId, object: u32, opacity: f32),
    /// Frees an object, a spawned kart, a ghost or a sound.
    pub free_object: unsafe extern "C" fn(ScriptId, object: u32),
    /// What a ray hits, the nearest first.
    pub cast_ray: unsafe extern "C" fn(
        ScriptId,
        from: Vec3,
        direction: Vec3,
        length: f32,
        out: *mut RayHit,
        room: usize,
    ) -> usize,
    /// The parts and paints of a kart.
    pub kart_look: unsafe extern "C" fn(ScriptId, kart: i32, out: *mut KartLook) -> Status,
    /// Makes a simulated kart and gives its object's number. The kart's own number is the same
    /// below zero.
    pub spawn_kart: unsafe extern "C" fn(
        ScriptId,
        *const KartLook,
        position: Vec3,
        heading: f32,
        out: *mut u32,
    ) -> Status,
    /// Sets the controls of a spawned kart.
    pub drive_kart: unsafe extern "C" fn(ScriptId, kart: i32, KartControls),
    /// Makes a ghost and gives its object's number.
    pub create_ghost: unsafe extern "C" fn(ScriptId, *const KartLook, out: *mut u32) -> Status,
    /// Shows a ghost at a place.
    pub place_ghost: unsafe extern "C" fn(ScriptId, ghost: u32, *const GhostPose),
    /// Loads a WAV file and gives the sound's number, which is never `0`. `free_object` frees it.
    pub load_sound: unsafe extern "C" fn(ScriptId, path: Str, out: *mut u32) -> Status,
    /// Makes a sound from samples, -1 to 1. Those of the channels take turns.
    pub create_sound: unsafe extern "C" fn(
        ScriptId,
        samples: *const f32,
        count: usize,
        rate: u32,
        channels: u32,
        out: *mut u32,
    ) -> Status,
    /// Plays a sound and gives a number for this one time.
    pub play_sound:
        unsafe extern "C" fn(ScriptId, sound: u32, *const Playback, out: *mut u32) -> Status,
    /// Whether it hasn't ended yet.
    pub is_sound_playing: unsafe extern "C" fn(ScriptId, playing: u32) -> bool,
    /// Changes a sound that is playing.
    pub change_sound: unsafe extern "C" fn(ScriptId, playing: u32, *const Playback),
    /// Stops a sound that is playing.
    pub stop_sound: unsafe extern "C" fn(ScriptId, playing: u32),
    /// Plays an Ogg Vorbis file.
    pub play_music: unsafe extern "C" fn(ScriptId, path: Str, volume: f32) -> Status,
    /// Whether the script's music is still playing.
    pub is_music_playing: unsafe extern "C" fn(ScriptId) -> bool,
    /// Changes the volume of the script's music.
    pub set_music_volume: unsafe extern "C" fn(ScriptId, volume: f32),
    /// Stops the script's music.
    pub stop_music: unsafe extern "C" fn(ScriptId),
    /// Holds the volume of a group of the game's sounds, for one kart or [`NO_KART`].
    pub hold_volume: unsafe extern "C" fn(ScriptId, kart: i32, SoundGroup, volume: f32) -> Status,
    /// Lets a volume go back.
    pub release_volume: unsafe extern "C" fn(ScriptId, kart: i32, SoundGroup),
    /// Replaces a sound of the game, for one kart or [`NO_KART`], and one sample or `-1` for all.
    pub replace_sound:
        unsafe extern "C" fn(ScriptId, kart: i32, GameSound, sample: i32, sound: u32) -> Status,
    /// Gives the game its own sound back.
    pub restore_sound: unsafe extern "C" fn(ScriptId, kart: i32, GameSound, sample: i32),
    /// The weather.
    pub weather: Ask<Weather>,
    /// Holds the weather.
    pub hold_weather: unsafe extern "C" fn(ScriptId, *const Weather) -> Status,
    /// Gives the weather back.
    pub release_weather: unsafe extern "C" fn(ScriptId),
    /// The light of the world.
    pub light: Ask<Light>,
    /// Holds the light.
    pub hold_light: unsafe extern "C" fn(ScriptId, *const Light) -> Status,
    /// Gives the light back.
    pub release_light: unsafe extern "C" fn(ScriptId),
    /// Holds the speed of time.
    pub hold_time: unsafe extern "C" fn(ScriptId, speed: f32) -> Status,
    /// Lets time go on normally.
    pub release_time: unsafe extern "C" fn(ScriptId),
    /// Pauses the game.
    pub hold_pause: unsafe extern "C" fn(ScriptId) -> Status,
    /// Lets the game go on.
    pub release_pause: unsafe extern "C" fn(ScriptId),
    /// Turns the test session into another one.
    pub start_session: unsafe extern "C" fn(ScriptId, *const SessionPlan) -> Status,
    /// Goes back to the test session.
    pub end_session: unsafe extern "C" fn(ScriptId),
    /// The places on the grid.
    pub grid: List<Pose>,
    /// The lines of the chat, the oldest first.
    pub chat: List<ChatLine>,
    /// Writes a line into the player's own chat.
    pub show_chat: unsafe extern "C" fn(ScriptId, name: Str, text: Str, Color) -> Status,
    /// Sends a message or a command.
    pub send_chat: unsafe extern "C" fn(ScriptId, text: Str) -> Status,
    /// What is recorded of the session.
    pub recording: Ask<TimeSpan>,
    /// Saves the recording as a file; without a part all of it.
    pub save_replay: unsafe extern "C" fn(ScriptId, path: Str, part: *const TimeSpan) -> Status,
    /// The open replay.
    pub replay: Ask<Replay>,
    /// Opens the replay of the running session.
    pub open_replay: unsafe extern "C" fn(ScriptId) -> Status,
    /// Opens a replay file.
    pub open_replay_file: unsafe extern "C" fn(ScriptId, path: Str) -> Status,
    /// Closes the replay.
    pub close_replay: unsafe extern "C" fn(ScriptId) -> Status,
    /// Shows another moment of the replay.
    pub seek_replay: unsafe extern "C" fn(ScriptId, position: f32) -> Status,
    /// Sets the speed of the replay.
    pub set_replay_speed: unsafe extern "C" fn(ScriptId, speed: f32) -> Status,
    /// Watches another kart in the replay.
    pub watch_kart: unsafe extern "C" fn(ScriptId, kart: i32) -> Status,
    /// The names of the replay's cameras.
    pub replay_cameras: List<Text<128>>,
    /// Chooses one of the replay's cameras.
    pub set_replay_camera: unsafe extern "C" fn(ScriptId, index: i32) -> Status,
    /// Holds the parts and paints of a kart.
    pub hold_look: SetKart<*const KartLook>,
    /// Gives a kart its own look back.
    pub release_look: unsafe extern "C" fn(ScriptId, kart: i32),
    /// Puts paint files on a kart.
    pub hold_paints:
        unsafe extern "C" fn(ScriptId, kart: i32, files: *const Str, count: usize) -> Status,
    /// Takes the paint files off a kart.
    pub release_paints: unsafe extern "C" fn(ScriptId, kart: i32),
    /// Sends a message to the server script of the same name.
    pub send_message: unsafe extern "C" fn(ScriptId, name: Str, data: Bytes) -> Status,
    /// Copies a value of the server script's shared state, at most `room` bytes, and writes its
    /// size; or returns [`NOTHING`].
    pub state: unsafe extern "C" fn(
        ScriptId,
        key: Str,
        buffer: *mut u8,
        room: usize,
        size: *mut usize,
    ) -> Status,
    /// Holds a part of the game's HUD shown or hidden.
    pub hold_hud: unsafe extern "C" fn(ScriptId, HudPart, is_shown: bool) -> Status,
    /// Leaves a part of the HUD to the player's choice.
    pub release_hud: unsafe extern "C" fn(ScriptId, HudPart),
    /// Holds a value of the player's view.
    pub hold_view_value: unsafe extern "C" fn(ScriptId, ViewValue, amount: f32) -> Status,
    /// Leaves a value of the view to the player's choice.
    pub release_view_value: unsafe extern "C" fn(ScriptId, ViewValue),
    /// Hides a part of a kart.
    pub hold_hidden: SetKart<KartPart>,
    /// Shows a part of a kart again.
    pub release_hidden: unsafe extern "C" fn(ScriptId, kart: i32, KartPart),
    /// Saves a picture of the screen into a folder; a relative path starts at the script's folder.
    pub take_screenshot: unsafe extern "C" fn(ScriptId, folder: Str) -> Status,
    /// Asks the server for the karts around a point.
    pub hold_watch_point: unsafe extern "C" fn(ScriptId, point: Vec3) -> Status,
    /// Asks the server for the karts around the game's own camera again.
    pub release_watch_point: unsafe extern "C" fn(ScriptId),
    /// Pushes a kart in every step of the simulation, in newtons along the axes of the world.
    pub hold_force: SetKart<Vec3>,
    /// Stops pushing a kart.
    pub release_force: unsafe extern "C" fn(ScriptId, kart: i32),
    /// Turns a kart in every step of the simulation, in newton metres about its axes.
    pub hold_torque: SetKart<Vec3>,
    /// Stops turning a kart.
    pub release_torque: unsafe extern "C" fn(ScriptId, kart: i32),
    /// Sets a control of a spawned kart.
    pub set_control: unsafe extern "C" fn(ScriptId, kart: i32, Control, value: f32) -> Status,
    /// Switches a driving aid of a spawned kart on or off.
    pub set_aid: unsafe extern "C" fn(ScriptId, kart: i32, Aid, is_on: bool) -> Status,
    /// What a kart touches, by its race number.
    pub contacts:
        unsafe extern "C" fn(ScriptId, number: i32, out: *mut Contact, room: usize) -> usize,
    /// The parts of a kart that can be damaged.
    pub bodywork_parts:
        unsafe extern "C" fn(ScriptId, number: i32, out: *mut BodyworkPart, room: usize) -> usize,
    /// What a kart is built for.
    pub kart_info: unsafe extern "C" fn(ScriptId, number: i32, out: *mut KartInfo) -> Status,
    /// The torque of a kart's engine.
    pub torque_curve:
        unsafe extern "C" fn(ScriptId, number: i32, out: *mut TorquePoint, room: usize) -> usize,
    /// Finds a part of an object by its name, or returns [`NOTHING`].
    pub find_part: unsafe extern "C" fn(ScriptId, object: u32, name: Str, out: *mut i32) -> Status,
    /// Shows or hides a part of an object.
    pub show_part: unsafe extern "C" fn(ScriptId, object: u32, part: i32, is_visible: bool),
    /// Moves and turns a part of an object.
    pub pose_part: unsafe extern "C" fn(ScriptId, object: u32, part: i32, *const Pose),
    /// Adds the animations of a file to an object.
    pub load_animation: unsafe extern "C" fn(ScriptId, object: u32, path: Str) -> Status,
    /// Shows a moment of an animation.
    pub set_animation:
        unsafe extern "C" fn(ScriptId, object: u32, name: Str, position: f32) -> Status,
    /// Shows a frame of a texture.
    pub set_texture_frame:
        unsafe extern "C" fn(ScriptId, object: u32, texture: Str, frame: u32) -> Status,
    /// Adds light of its own to a texture.
    pub set_glow: unsafe extern "C" fn(ScriptId, object: u32, texture: Str, Color) -> Status,
    /// Puts a paint file on an object.
    pub set_paint: unsafe extern "C" fn(ScriptId, object: u32, path: Str) -> Status,
    /// Fixes an object to a kart.
    pub attach_object:
        unsafe extern "C" fn(ScriptId, object: u32, kart: i32, Mount, pose: *const Pose) -> Status,
    /// Takes an object off its kart.
    pub detach_object: unsafe extern "C" fn(ScriptId, object: u32),
    /// Makes a lamp and gives its number, which is never `0`. `free_object` frees it.
    pub create_lamp: unsafe extern "C" fn(ScriptId, *const LampLight, out: *mut u32) -> Status,
    /// Changes a lamp.
    pub set_lamp: unsafe extern "C" fn(ScriptId, lamp: u32, *const LampLight),
    /// Replaces the pixels of a picture, as many as it has.
    pub update_image:
        unsafe extern "C" fn(ScriptId, image: u32, pixels: *const [u8; 4], count: usize) -> Status,
    /// The flags that a driver is shown.
    pub flags: unsafe extern "C" fn(ScriptId, number: i32, out: *mut Flags) -> Status,
    /// The lights that start a race.
    pub start_lights: Ask<StartLights>,
    /// The light at the exit of the pit.
    pub pit_light: Ask<PitLight>,
    /// How long a driver has been driving the current lap, in milliseconds.
    pub lap_time: unsafe extern "C" fn(ScriptId, number: i32, out: *mut i32) -> Status,
    /// Whether a driver has finished the session.
    pub has_finished: unsafe extern "C" fn(ScriptId, number: i32) -> bool,
    /// What the event asks of the players.
    pub rules: Ask<EventRules>,
    /// What the player has chosen in the game's options.
    pub settings: Ask<Settings>,
    /// The karts that are installed.
    pub installed_karts: List<InstalledKart>,
    /// The tracks that are installed.
    pub installed_tracks: List<InstalledTrack>,
    /// The bodyworks that are installed.
    pub installed_bodyworks: List<InstalledBodywork>,
    /// The helmets that are installed.
    pub installed_helmets: List<InstalledHelmet>,
    /// The paints that are installed.
    pub installed_paints: List<InstalledPaint>,
    /// The fastest way around the track.
    pub racing_line: List<TrackPosition>,
    /// The places in the pit.
    pub pit_stalls: List<Pose>,
    /// The lines that a kart must cross on every lap.
    pub checkpoints: List<Checkpoint>,
    /// Drives out of the pit.
    pub drive_out: unsafe extern "C" fn(ScriptId) -> Status,
    /// Takes the player's kart into the pit.
    pub go_to_pit: unsafe extern "C" fn(ScriptId) -> Status,
    /// The controllers.
    pub controllers: List<Controller>,
    /// The value of an input.
    pub controller_value: AskInput<f32>,
    /// An input as a button.
    pub controller_button: AskInput<Button>,
    /// The inputs that went down since the last frame.
    pub pressed_inputs: List<ControllerInput>,
    /// Copies the name of an input. As `last_error`.
    pub input_name: unsafe extern "C" fn(
        ScriptId,
        *const ControllerInput,
        buffer: *mut c_char,
        size: usize,
    ) -> usize,
    /// What a driving control is bound to.
    pub control_inputs:
        unsafe extern "C" fn(ScriptId, Control, out: *mut BoundInput, room: usize) -> usize,
    /// Registers an input as a hotkey.
    pub register_controller_hotkey: AskInput<Status>,
    /// Gives an input back.
    pub release_controller_hotkey: AskInput<()>,
    /// Adds to the force on the player's wheel, for this frame.
    pub add_force_feedback: unsafe extern "C" fn(ScriptId, force: f32) -> Status,
    /// The force on the player's wheel.
    pub force_feedback: Ask<ForceFeedback>,
    /// Makes a source of particles and gives its number, which is never `0`. `free_object` frees it.
    pub create_particles: unsafe extern "C" fn(
        ScriptId,
        *const ParticleFile,
        *const ParticleLook,
        *const Pose,
        out: *mut u32,
    ) -> Status,
    /// Changes a source of particles.
    pub set_particles: unsafe extern "C" fn(ScriptId, source: u32, *const ParticleLook) -> Status,
    /// Makes some particles at once.
    pub burst_particles: unsafe extern "C" fn(ScriptId, source: u32, count: u32),
    /// Moves a source, and takes it off what it is on.
    pub place_particles: unsafe extern "C" fn(ScriptId, source: u32, *const Pose),
    /// Fixes a source to a kart.
    pub attach_particles:
        unsafe extern "C" fn(ScriptId, source: u32, kart: i32, Mount, *const Pose) -> Status,
    /// Fixes a source to an object.
    pub attach_particles_to:
        unsafe extern "C" fn(ScriptId, source: u32, object: u32, *const Pose) -> Status,
    /// Makes a trail and gives its number, which is never `0`. `free_object` frees it.
    pub create_trail: unsafe extern "C" fn(ScriptId, *const TrailLook, out: *mut u32) -> Status,
    /// Changes a trail.
    pub set_trail: unsafe extern "C" fn(ScriptId, trail: u32, *const TrailLook) -> Status,
    /// Adds a point to a trail, with the side that shows.
    pub extend_trail: unsafe extern "C" fn(ScriptId, trail: u32, point: Vec3, up: Vec3),
    /// Lets a kart draw a trail.
    pub attach_trail:
        unsafe extern "C" fn(ScriptId, trail: u32, kart: i32, Mount, *const Pose) -> Status,
    /// Ends the piece of a trail, and takes it off its kart.
    pub end_trail: unsafe extern "C" fn(ScriptId, trail: u32),
    /// Changes how particles of the game look.
    pub hold_effect: unsafe extern "C" fn(ScriptId, GameEffect, *const EffectLook) -> Status,
    /// Gives them back.
    pub release_effect: unsafe extern "C" fn(ScriptId, GameEffect),
    /// The player's setups for the kart and the track.
    pub saved_setups: List<SavedSetup>,
    /// Puts a saved setup on the player's kart, or with an empty name the kart's own.
    pub load_setup: unsafe extern "C" fn(ScriptId, name: Str) -> Status,
    /// Saves the setup of the player's kart.
    pub save_setup: unsafe extern "C" fn(ScriptId, name: Str, overwrites: bool) -> Status,
    /// The tyre sets of the player's kart.
    pub tyre_sets: List<TyreSet>,
    /// Puts a tyre set on the player's kart, by its place in the list.
    pub fit_tyre_set: unsafe extern "C" fn(ScriptId, set: i32) -> Status,
    /// Makes a tyre set new.
    pub renew_tyre_set: unsafe extern "C" fn(ScriptId, set: i32) -> Status,
    /// Whether a script with this name runs in the same process.
    pub runs_script: unsafe extern "C" fn(ScriptId, script: Str) -> bool,
    /// Sends a message to all other scripts in the same process.
    pub send_script_message: unsafe extern "C" fn(ScriptId, name: Str, data: Bytes) -> Status,
    /// Sends a message to the script with this name in the same process.
    pub send_script_message_to:
        unsafe extern "C" fn(ScriptId, script: Str, name: Str, data: Bytes) -> Status,
    /// Shows the world from a viewpoint, which it follows by itself. `release_camera` ends it.
    pub hold_viewpoint: unsafe extern "C" fn(ScriptId, *const Viewpoint) -> Status,
    /// Where a viewpoint is right now.
    pub viewpoint: unsafe extern "C" fn(ScriptId, *const Viewpoint, out: *mut Camera) -> Status,
    /// Copies the name of one of a kart's cameras. The size is `0` if there is no such camera.
    pub kart_camera_name:
        unsafe extern "C" fn(ScriptId, kart: i32, index: i32, *mut c_char, usize) -> usize,
    /// Shows a second picture of the world and gives its number, which is never `0`.
    /// `free_object` frees it.
    pub create_inset: unsafe extern "C" fn(ScriptId, *const Picture, out: *mut u32) -> Status,
    /// Changes a second picture.
    pub set_inset: unsafe extern "C" fn(ScriptId, inset: u32, *const Picture) -> Status,
    /// The cones, barriers and the like of the track.
    pub track_objects: List<TrackObject>,
    /// Moves an object of the track; a null pose hides it.
    pub hold_track_object: unsafe extern "C" fn(ScriptId, index: i32, pose: *const Pose) -> Status,
    /// Puts an object of the track back.
    pub release_track_object: unsafe extern "C" fn(ScriptId, index: i32),
    /// Sets how strongly a solid box holds karts back that slide along it.
    pub set_friction: unsafe extern "C" fn(ScriptId, object: u32, friction: f32) -> Status,
    /// Lets a spawned kart take part in the session.
    pub enter_session:
        unsafe extern "C" fn(ScriptId, kart: i32, name: Str, race_number: i32) -> Status,
    /// Takes it out again.
    pub leave_session: unsafe extern "C" fn(ScriptId, kart: i32),
    /// Gives a driver a time penalty, by race number.
    pub give_penalty:
        unsafe extern "C" fn(ScriptId, race_number: i32, Offence, seconds: u32) -> Status,
    /// Puts a driver to the last place, by race number.
    pub drop_to_last: unsafe extern "C" fn(ScriptId, race_number: i32, Offence) -> Status,
}

impl std::fmt::Debug for Api {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Api")
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::Version;

    fn runs(hook: (u32, u32), script: (u32, u32)) -> bool {
        let version = |(major, minor)| Version { major, minor };
        version(hook).runs(version(script))
    }

    #[test]
    fn before_1_0_the_versions_must_be_equal() {
        assert!(runs((0, 3), (0, 3)));
        assert!(!runs((0, 3), (0, 2)));
        assert!(!runs((0, 3), (0, 4)));
        assert!(!runs((0, 3), (1, 3)));
    }

    #[test]
    fn from_1_0_on_a_newer_hook_runs_older_scripts() {
        assert!(runs((1, 4), (1, 4)));
        assert!(runs((1, 4), (1, 2)));
        assert!(!runs((1, 4), (1, 5)));
        assert!(!runs((2, 0), (1, 0)));
    }
}
