//! The C interface between the server hook and a server script. A script written with the crate
//! doesn't need it.
//!
//! It works like [that for players' scripts](crate::abi) and shares its types, but has a version
//! and an entry of its own.

use std::ffi::{c_char, c_void};

use super::acting::Tone;
use super::data::{
    Applicant, Driver, EventWeather, HookVersion, Kart, Player, PlayerId, Refusal, ServerInfo,
    Track,
};
use super::poll::PollState;
use super::programme::{EventSettings, KartSetup, Penalty, Rules, StartKind};
use crate::{
    Align, Checkpoint, Color, Font, Ground, HudPart, KartState, KartValue, Lap, Offence, Point,
    Pose, Segment, Session, SessionKind, Standing, Text, TrackInfo, TrackPosition, Vec3, Weather,
};

pub use crate::abi::{
    Ask, Bytes, Call, Frame, List, ScriptId, ScriptMessage, Status, Str, Version,
};

/// The version of the interface in this crate.
pub const VERSION: Version = Version {
    major: 0,
    minor: 14,
};

/// The name of the function that a server script exports; see [`Entry`].
pub const ENTRY: &std::ffi::CStr = c"krp_script_hook_server_script";

/// The function that a server script exports as [`ENTRY`].
pub type Entry = unsafe extern "C" fn() -> *const Descriptor;

/// What a server script tells the hook about itself. Differs from
/// [`Descriptor`](crate::abi::Descriptor) only in what `api` leads to.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Descriptor {
    /// The interface the script was built with. Stays the first field in every version.
    pub version: Version,
    /// Starts the script and writes its state, which the hook passes back to `call`.
    pub load:
        unsafe extern "C" fn(api: *const Api, script: ScriptId, state: *mut *mut c_void) -> Status,
    /// Calls the script. `data` depends on the kind. Of the kinds, a server script gets
    /// [`Call::Unload`], [`Call::Frame`], [`Call::Event`] with an [`Event`](super::Event),
    /// [`Call::Message`] with a [`Message`], [`Call::Command`] with a [`CommandCall`],
    /// [`Call::Applicant`] with a [`Question`], and [`Call::ScriptMessage`] with a
    /// [`ScriptMessage`].
    pub call: unsafe extern "C" fn(state: *mut c_void, kind: u32, data: *const c_void) -> Status,
}

/// The data of [`Call::Message`] for a server script.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Message {
    /// Whose script has sent it.
    pub player: Player,
    /// The message's name.
    pub name: Str,
    /// What was sent with it.
    pub data: Bytes,
}

/// What an argument of a command can be. It is no `enum`, because it comes from a script.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArgumentKind(pub u32);

impl ArgumentKind {
    /// See [`Argument::word`](super::Argument::word).
    pub const WORD: Self = Self(0);
    /// See [`Argument::number`](super::Argument::number).
    pub const NUMBER: Self = Self(1);
    /// See [`Argument::text`](super::Argument::text).
    pub const TEXT: Self = Self(2);
}

/// An [`Argument`](super::Argument) of a command.
#[expect(missing_docs, reason = "the fields are those of the argument")]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Argument {
    pub name: Str,
    pub kind: ArgumentKind,
    pub is_optional: bool,
}

/// A [`Command`](super::Command) of a script.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Command {
    /// Its name.
    pub name: Str,
    /// What it does.
    pub help: Str,
    /// The first argument.
    pub arguments: *const Argument,
    /// The number of arguments.
    pub argument_count: usize,
}

/// The data of [`Call::Command`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CommandCall {
    /// Who has written the command.
    pub player: Player,
    /// Its name.
    pub name: Str,
    /// The first of the arguments that were given.
    pub values: *const Value,
    /// The number of arguments that were given.
    pub value_count: usize,
}

/// An argument that was given.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Value {
    /// The name of the argument.
    pub name: Str,
    /// What was written for it.
    pub text: Str,
}

/// A [`Poll`](super::Poll) of a script.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Poll {
    /// What it asks.
    pub question: Str,
    /// How long players can vote.
    pub seconds: u32,
    /// The first answer.
    pub answers: *const Str,
    /// The number of answers.
    pub answer_count: usize,
}

/// The data of [`Call::Applicant`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Question {
    /// Who wants to join.
    pub applicant: Applicant,
    /// Where the script writes a refusal. It stays as it is if the script lets him in.
    pub refusal: *mut Refusal,
}

/// An [`EventPlan`](super::EventPlan): what is null stays.
#[expect(missing_docs, reason = "the fields are those of the plan")]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub track: *const Track,
    pub weather: *const EventWeather,
    pub name: *const Text<300>,
    pub practice: *const i32,
    pub qualifying: *const i32,
    pub warmup: *const i32,
    pub prefinal: *const i32,
    pub race: *const i32,
    pub warmup_lap: *const bool,
    pub start: *const StartKind,
    pub rules: *const Rules,
}

/// A [`ScreenText`](super::ScreenText). One that stays has an infinite time.
#[expect(missing_docs, reason = "the fields are those of the text")]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ScreenText {
    pub text: Str,
    pub at: Point,
    pub size: f32,
    pub font: Font,
    pub align: Align,
    pub color: Color,
    pub seconds: f32,
}

/// Whom something is for: one player, or everybody if it is null.
pub type Target = *const PlayerId;

/// What the hook offers. All functions but `log` may only be called on the server's main thread,
/// from inside a call into the script.
#[repr(C)]
pub struct Api {
    /// The hook's version of the interface. Stays the first field in every version.
    pub version: Version,
    /// Writes a line into the log, with a [`Level`](crate::abi::Level). Works on every thread.
    pub log: unsafe extern "C" fn(ScriptId, level: u32, text: Str),
    /// Writes the script's name into a buffer and returns the size it needs.
    pub name: unsafe extern "C" fn(ScriptId, buffer: *mut c_char, size: usize) -> usize,
    /// Writes the script's folder into a buffer and returns the size it needs.
    pub folder: unsafe extern "C" fn(ScriptId, buffer: *mut c_char, size: usize) -> usize,
    /// Writes the text of the script's last error into a buffer and returns the size it needs.
    pub last_error: unsafe extern "C" fn(ScriptId, buffer: *mut c_char, size: usize) -> usize,
    /// See [`Context::players`](super::Context::players).
    pub players: List<Player>,
    /// See [`Context::karts`](super::Context::karts).
    pub karts: List<Kart>,
    /// See [`Context::session`](super::Context::session).
    pub session: Ask<Session>,
    /// See [`Context::standings`](super::Context::standings).
    pub standings: List<Standing>,
    /// See [`Context::drivers`](super::Context::drivers).
    pub drivers: List<Driver>,
    /// See [`Context::laps`](super::Context::laps). Works like a [`List`].
    pub laps: unsafe extern "C" fn(ScriptId, number: i32, out: *mut Lap, room: usize) -> usize,
    /// See [`Context::track`](super::Context::track).
    pub track: Ask<TrackInfo>,
    /// See [`Context::tracks`](super::Context::tracks).
    pub tracks: List<Track>,
    /// See [`Context::send_chat`](super::Context::send_chat).
    pub send_chat: unsafe extern "C" fn(ScriptId, text: Str) -> Status,
    /// See [`Context::send_chat_to`](super::Context::send_chat_to).
    pub send_chat_to: unsafe extern "C" fn(ScriptId, PlayerId, text: Str) -> Status,
    /// See [`Context::kick`](super::Context::kick).
    pub kick: unsafe extern "C" fn(ScriptId, PlayerId) -> Status,
    /// See [`Context::disqualify`](super::Context::disqualify).
    pub disqualify: unsafe extern "C" fn(ScriptId, number: i32) -> Status,
    /// See [`Context::start_session`](super::Context::start_session).
    pub start_session: unsafe extern "C" fn(ScriptId, SessionKind) -> Status,
    /// See [`Context::restart_event`](super::Context::restart_event).
    pub restart_event: unsafe extern "C" fn(ScriptId, *const Plan) -> Status,
    /// See [`Context::send_message`](super::Context::send_message).
    pub send_message: unsafe extern "C" fn(ScriptId, name: Str, data: Bytes) -> Status,
    /// See [`Context::send_message_to`](super::Context::send_message_to).
    pub send_message_to: unsafe extern "C" fn(ScriptId, PlayerId, name: Str, data: Bytes) -> Status,
    /// See [`Context::runs_counterpart`](super::Context::runs_counterpart).
    pub runs_counterpart: unsafe extern "C" fn(ScriptId, PlayerId) -> bool,
    /// See [`Context::give_penalty`](super::Context::give_penalty).
    pub give_penalty: unsafe extern "C" fn(ScriptId, number: i32, Offence, seconds: u32) -> Status,
    /// See [`Context::drop_to_last`](super::Context::drop_to_last).
    pub drop_to_last: unsafe extern "C" fn(ScriptId, number: i32, Offence) -> Status,
    /// See [`Context::ban`](super::Context::ban).
    pub ban: unsafe extern "C" fn(ScriptId, PlayerId) -> Status,
    /// See [`Context::is_away`](super::Context::is_away).
    pub is_away: unsafe extern "C" fn(ScriptId, PlayerId) -> bool,
    /// See [`Context::server`](super::Context::server).
    pub server: Ask<ServerInfo>,
    /// See [`Context::close_server`](super::Context::close_server).
    pub close_server: unsafe extern "C" fn(ScriptId) -> Status,
    /// See [`Context::set_state`](super::Context::set_state).
    pub set_state: unsafe extern "C" fn(ScriptId, key: Str, value: Bytes) -> Status,
    /// See [`Context::clear_state`](super::Context::clear_state).
    pub clear_state: unsafe extern "C" fn(ScriptId, key: Str),
    /// See [`Context::set_player_state`](super::Context::set_player_state).
    pub set_player_state:
        unsafe extern "C" fn(ScriptId, PlayerId, key: Str, value: Bytes) -> Status,
    /// See [`Context::clear_player_state`](super::Context::clear_player_state).
    pub clear_player_state: unsafe extern "C" fn(ScriptId, PlayerId, key: Str),
    /// See [`Context::hook_version`](super::Context::hook_version).
    pub hook_version: unsafe extern "C" fn(ScriptId, PlayerId, out: *mut HookVersion) -> Status,
    /// See [`Context::kart_state`](super::Context::kart_state).
    pub kart_state: unsafe extern "C" fn(ScriptId, number: i32, out: *mut KartState) -> Status,
    /// See [`Context::centre_line`](super::Context::centre_line).
    pub centre_line: List<Segment>,
    /// See [`Context::ground`](super::Context::ground).
    pub ground: unsafe extern "C" fn(ScriptId, below: Vec3, out: *mut Ground) -> Status,
    /// See [`Context::track_position`](super::Context::track_position).
    pub track_position:
        unsafe extern "C" fn(ScriptId, point: Vec3, out: *mut TrackPosition) -> Status,
    /// See [`Context::track_pose`](super::Context::track_pose).
    pub track_pose:
        unsafe extern "C" fn(ScriptId, position: TrackPosition, out: *mut Pose) -> Status,
    /// See [`Context::checkpoints`](super::Context::checkpoints).
    pub checkpoints: List<Checkpoint>,
    /// See [`Context::pit_stalls`](super::Context::pit_stalls).
    pub pit_stalls: List<Pose>,
    /// See [`Context::grid`](super::Context::grid).
    pub grid: List<Pose>,
    /// See [`Context::event_settings`](super::Context::event_settings).
    pub event_settings: Ask<EventSettings>,
    /// See [`Context::standings_of`](super::Context::standings_of). Works like a [`List`].
    pub standings_of: unsafe extern "C" fn(
        ScriptId,
        SessionKind,
        group: i32,
        out: *mut Standing,
        room: usize,
    ) -> usize,
    /// See [`Context::laps_of`](super::Context::laps_of). Works like a [`List`].
    pub laps_of: unsafe extern "C" fn(
        ScriptId,
        SessionKind,
        group: i32,
        number: i32,
        out: *mut Lap,
        room: usize,
    ) -> usize,
    /// See [`Context::starting_grid`](super::Context::starting_grid).
    pub starting_grid: List<i32>,
    /// See [`Context::penalties`](super::Context::penalties). Works like a [`List`].
    pub penalties:
        unsafe extern "C" fn(ScriptId, number: i32, out: *mut Penalty, room: usize) -> usize,
    /// See [`Context::setup`](super::Context::setup).
    pub setup: unsafe extern "C" fn(ScriptId, number: i32, out: *mut KartSetup) -> Status,
    /// See [`Context::track_wetness`](super::Context::track_wetness).
    pub track_wetness: Ask<f32>,
    /// See [`Context::set_track_wetness`](super::Context::set_track_wetness).
    pub set_track_wetness: unsafe extern "C" fn(ScriptId, wetness: f32) -> Status,
    /// See [`Context::reset_track_surface`](super::Context::reset_track_surface).
    pub reset_track_surface: unsafe extern "C" fn(ScriptId) -> Status,
    /// See [`Context::hold_weather`](super::Context::hold_weather).
    pub hold_weather: unsafe extern "C" fn(ScriptId, *const Weather) -> Status,
    /// See [`Context::release_weather`](super::Context::release_weather).
    pub release_weather: unsafe extern "C" fn(ScriptId),
    /// See [`Context::register_command`](super::Context::register_command).
    pub register_command: unsafe extern "C" fn(ScriptId, *const Command) -> Status,
    /// Tells a player why the command that the script is called for didn't work, cut to a line.
    pub refuse_command: unsafe extern "C" fn(ScriptId, PlayerId, reason: Str),
    /// See [`Context::mute`](super::Context::mute).
    pub mute: unsafe extern "C" fn(ScriptId, PlayerId) -> Status,
    /// See [`Context::unmute`](super::Context::unmute).
    pub unmute: unsafe extern "C" fn(ScriptId, PlayerId) -> Status,
    /// See [`Context::is_muted`](super::Context::is_muted).
    pub is_muted: unsafe extern "C" fn(ScriptId, PlayerId) -> bool,
    /// See [`Context::set_grid`](super::Context::set_grid). Takes a list of race numbers.
    pub set_grid: unsafe extern "C" fn(ScriptId, first: *const i32, count: usize) -> Status,
    /// See [`Context::can_act_on`](super::Context::can_act_on).
    pub can_act_on: unsafe extern "C" fn(ScriptId, PlayerId) -> bool,
    /// See [`Context::show_text`](super::Context::show_text).
    pub show_text:
        unsafe extern "C" fn(ScriptId, Target, name: Str, text: *const ScreenText) -> Status,
    /// See [`Context::hide_text`](super::Context::hide_text).
    pub hide_text: unsafe extern "C" fn(ScriptId, Target, name: Str),
    /// See [`Context::play_tone`](super::Context::play_tone).
    pub play_tone: unsafe extern "C" fn(ScriptId, Target, *const Tone) -> Status,
    /// See [`Context::hold_kart_value`](super::Context::hold_kart_value).
    pub hold_kart_value: unsafe extern "C" fn(ScriptId, Target, KartValue, amount: f32) -> Status,
    /// See [`Context::release_kart_value`](super::Context::release_kart_value).
    pub release_kart_value: unsafe extern "C" fn(ScriptId, Target, KartValue),
    /// See [`Context::hide_hud`](super::Context::hide_hud).
    pub hide_hud: unsafe extern "C" fn(ScriptId, Target, HudPart) -> Status,
    /// See [`Context::release_hud`](super::Context::release_hud).
    pub release_hud: unsafe extern "C" fn(ScriptId, Target, HudPart),
    /// See [`Context::runs_script`](super::Context::runs_script).
    pub runs_script: unsafe extern "C" fn(ScriptId, script: Str) -> bool,
    /// See [`Context::send_script_message`](super::Context::send_script_message).
    pub send_script_message: unsafe extern "C" fn(ScriptId, name: Str, data: Bytes) -> Status,
    /// See [`Context::send_script_message_to`](super::Context::send_script_message_to).
    pub send_script_message_to:
        unsafe extern "C" fn(ScriptId, script: Str, name: Str, data: Bytes) -> Status,
    /// See [`Context::start_poll`](super::Context::start_poll).
    pub start_poll: unsafe extern "C" fn(ScriptId, *const Poll) -> Status,
    /// See [`Context::poll`](super::Context::poll).
    pub poll: Ask<PollState>,
    /// See [`Context::end_poll`](super::Context::end_poll).
    pub end_poll: unsafe extern "C" fn(ScriptId),
    /// See [`Context::cancel_poll`](super::Context::cancel_poll).
    pub cancel_poll: unsafe extern "C" fn(ScriptId),
    /// See [`Context::stop_game_poll`](super::Context::stop_game_poll).
    pub stop_game_poll: unsafe extern "C" fn(ScriptId) -> Status,
    /// See [`Context::is_admin`](super::Context::is_admin).
    pub is_admin: unsafe extern "C" fn(ScriptId, PlayerId) -> bool,
    /// See [`Context::set_admin`](super::Context::set_admin).
    pub set_admin: unsafe extern "C" fn(ScriptId, PlayerId, is_admin: bool) -> Status,
}

impl std::fmt::Debug for Api {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Api")
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}
