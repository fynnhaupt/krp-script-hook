//! The functions that server scripts get.

use std::path::Path;

use krp_script_hook_host::scripts::{
    self, Kind, api_folder, api_last_error, api_log, api_name, ask, attempt, give, give_list,
};
use krp_script_hook_host::talk::{
    Presence, api_runs_script, api_send_script_message, api_send_script_message_to,
};
use krp_script_hook_sdk::abi::ENTRY as PLAYER_ENTRY;
use krp_script_hook_sdk::server::abi::{
    self, Api, Bytes, Call, Command, Plan, Poll, ScreenText, ScriptId, Status, Str, Target,
};
use krp_script_hook_sdk::server::{
    Driver, Event, EventPlan, EventSettings, HookVersion, Kart, KartSetup, Penalty, Player,
    PlayerId, PollState, ServerInfo, Tone, Track,
};
use krp_script_hook_sdk::{
    Checkpoint, Ground, HudPart, KartState, KartValue, Lap, Offence, Pose, Segment, Session,
    SessionKind, Standing, TrackInfo, TrackPosition, Vec3, Weather,
};

use crate::acts::{self, Name};
use crate::{
    admins, chat, commands, event, game_polls, grid, messages, mutes, penalties, players, polls,
    server, sessions, setups, state, track, weather,
};

pub use krp_script_hook_host::scripts::{event_later, frame, running, start_all, stop_all};

static API: Api = Api {
    version: abi::VERSION,
    log: api_log,
    name: api_name,
    folder: api_folder,
    last_error: api_last_error,
    players: api_players,
    karts: api_karts,
    session: api_session,
    standings: api_standings,
    drivers: api_drivers,
    laps: api_laps,
    track: api_track,
    tracks: api_tracks,
    send_chat: api_send_chat,
    send_chat_to: api_send_chat_to,
    kick: api_kick,
    disqualify: api_disqualify,
    start_session: api_start_session,
    restart_event: api_restart_event,
    send_message: api_send_message,
    send_message_to: api_send_message_to,
    runs_counterpart: api_runs_counterpart,
    give_penalty: api_give_penalty,
    drop_to_last: api_drop_to_last,
    ban: api_ban,
    is_away: api_is_away,
    server: api_server,
    close_server: api_close_server,
    set_state: api_set_state,
    clear_state: api_clear_state,
    set_player_state: api_set_player_state,
    clear_player_state: api_clear_player_state,
    hook_version: api_hook_version,
    kart_state: api_kart_state,
    centre_line: api_centre_line,
    ground: api_ground,
    track_position: api_track_position,
    track_pose: api_track_pose,
    checkpoints: api_checkpoints,
    pit_stalls: api_pit_stalls,
    grid: api_grid,
    event_settings: api_event_settings,
    standings_of: api_standings_of,
    laps_of: api_laps_of,
    starting_grid: api_starting_grid,
    penalties: api_penalties,
    setup: api_setup,
    track_wetness: api_track_wetness,
    set_track_wetness: api_set_track_wetness,
    reset_track_surface: api_reset_track_surface,
    hold_weather: api_hold_weather,
    release_weather: api_release_weather,
    register_command: api_register_command,
    refuse_command: api_refuse_command,
    mute: api_mute,
    unmute: api_unmute,
    is_muted: api_is_muted,
    set_grid: api_set_grid,
    can_act_on: api_can_act_on,
    show_text: api_show_text,
    hide_text: api_hide_text,
    play_tone: api_play_tone,
    hold_kart_value: api_hold_kart_value,
    release_kart_value: api_release_kart_value,
    hide_hud: api_hide_hud,
    release_hud: api_release_hud,
    runs_script: api_runs_script,
    send_script_message: api_send_script_message,
    send_script_message_to: api_send_script_message_to,
    start_poll: api_start_poll,
    poll: api_poll,
    end_poll: api_end_poll,
    cancel_poll: api_cancel_poll,
    stop_game_poll: api_stop_game_poll,
    is_admin: api_is_admin,
    set_admin: api_set_admin,
};

static KIND: Kind = Kind {
    version: abi::VERSION,
    entry: abi::ENTRY,
    api: (&raw const API).cast(),
    product: "krp-server",
    other: (
        PLAYER_ENTRY,
        "a script for players: it belongs into the scripts folder of a player's game",
    ),
    forget,
    tell_presence,
};

/// Frees what a script owned.
fn forget(id: ScriptId) {
    weather::release(id);
    commands::forget(id);
    mutes::forget(id);
    acts::forget(id);
    polls::cancel(id);
}

/// Sets where the scripts are.
pub fn init(scripts_folder: &Path) {
    scripts::init(scripts_folder, &KIND);
}

/// Tells a script that another one has started or stopped.
fn tell_presence(id: ScriptId, script: &str, presence: Presence) {
    let name = script.into();
    let event = match presence {
        Presence::Started => Event::ScriptStarted { name },
        Presence::Stopped => Event::ScriptStopped { name },
    };
    scripts::call(id, Call::Event, &event);
}

unsafe extern "C" fn api_players(_id: ScriptId, out: *mut Player, room: usize) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, players::all) }
}

unsafe extern "C" fn api_karts(_id: ScriptId, out: *mut Kart, room: usize) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, players::karts) }
}

unsafe extern "C" fn api_session(_id: ScriptId, out: *mut Session) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, sessions::session) }
}

unsafe extern "C" fn api_standings(_id: ScriptId, out: *mut Standing, room: usize) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, sessions::standings) }
}

unsafe extern "C" fn api_drivers(_id: ScriptId, out: *mut Driver, room: usize) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, sessions::drivers) }
}

unsafe extern "C" fn api_laps(_id: ScriptId, number: i32, out: *mut Lap, room: usize) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, || sessions::laps(number)) }
}

unsafe extern "C" fn api_track(_id: ScriptId, out: *mut TrackInfo) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, event::track) }
}

unsafe extern "C" fn api_tracks(_id: ScriptId, out: *mut Track, room: usize) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, event::tracks) }
}

unsafe extern "C" fn api_send_chat(id: ScriptId, text: Str) -> Status {
    // SAFETY: the script passes a valid text.
    attempt(id, || chat::send(None, &unsafe { text.read() }))
}

unsafe extern "C" fn api_send_chat_to(id: ScriptId, player: PlayerId, text: Str) -> Status {
    // SAFETY: as above.
    attempt(id, || chat::send(Some(player), &unsafe { text.read() }))
}

unsafe extern "C" fn api_send_message(id: ScriptId, name: Str, data: Bytes) -> Status {
    // SAFETY: the script passes a valid text and valid bytes.
    attempt(id, || unsafe {
        messages::send(id, None, name.read(), data.read())
    })
}

unsafe extern "C" fn api_send_message_to(
    id: ScriptId,
    player: PlayerId,
    name: Str,
    data: Bytes,
) -> Status {
    // SAFETY: as above.
    attempt(id, || unsafe {
        messages::send(id, Some(player), name.read(), data.read())
    })
}

unsafe extern "C" fn api_runs_counterpart(id: ScriptId, player: PlayerId) -> bool {
    ask(false, || messages::runs_counterpart(id, player))
}

unsafe extern "C" fn api_set_state(id: ScriptId, key: Str, value: Bytes) -> Status {
    // SAFETY: the script passes a valid text and valid bytes.
    attempt(id, || unsafe {
        state::set(id, None, &key.read(), &value.read())
    })
}

unsafe extern "C" fn api_clear_state(id: ScriptId, key: Str) {
    // SAFETY: the script passes a valid text.
    ask((), || state::clear(id, None, &unsafe { key.read() }));
}

unsafe extern "C" fn api_set_player_state(
    id: ScriptId,
    player: PlayerId,
    key: Str,
    value: Bytes,
) -> Status {
    // SAFETY: the script passes a valid text and valid bytes.
    attempt(id, || unsafe {
        state::set(id, Some(player), &key.read(), &value.read())
    })
}

unsafe extern "C" fn api_clear_player_state(id: ScriptId, player: PlayerId, key: Str) {
    ask((), || {
        // SAFETY: the script passes a valid text.
        let key = unsafe { key.read() };
        state::clear(id, Some(player), &key);
    });
}

unsafe extern "C" fn api_hook_version(
    _id: ScriptId,
    player: PlayerId,
    out: *mut HookVersion,
) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || messages::hook_version(player)) }
}

unsafe extern "C" fn api_kick(id: ScriptId, player: PlayerId) -> Status {
    attempt(id, || players::kick(player))
}

unsafe extern "C" fn api_disqualify(id: ScriptId, number: i32) -> Status {
    attempt(id, || sessions::disqualify(number))
}

unsafe extern "C" fn api_start_session(id: ScriptId, kind: SessionKind) -> Status {
    attempt(id, || sessions::start(kind))
}

unsafe extern "C" fn api_restart_event(id: ScriptId, plan: *const Plan) -> Status {
    // SAFETY: the script passes a plan, whose parts are null or what they say.
    let plan = unsafe {
        let plan = &*plan;
        EventPlan {
            track: plan.track.as_ref().copied(),
            weather: plan.weather.as_ref().copied(),
            name: plan.name.as_ref().copied(),
            practice: plan.practice.as_ref().copied(),
            qualifying: plan.qualifying.as_ref().copied(),
            warmup: plan.warmup.as_ref().copied(),
            prefinal: plan.prefinal.as_ref().copied(),
            race: plan.race.as_ref().copied(),
            warmup_lap: plan.warmup_lap.as_ref().copied(),
            start: plan.start.as_ref().copied(),
            rules: plan.rules.as_ref().copied(),
        }
    };
    attempt(id, || event::restart(&plan))
}

unsafe extern "C" fn api_event_settings(_id: ScriptId, out: *mut EventSettings) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, event::settings) }
}

unsafe extern "C" fn api_standings_of(
    _id: ScriptId,
    kind: SessionKind,
    group: i32,
    out: *mut Standing,
    room: usize,
) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, || sessions::standings_of(kind, group)) }
}

unsafe extern "C" fn api_laps_of(
    _id: ScriptId,
    kind: SessionKind,
    group: i32,
    number: i32,
    out: *mut Lap,
    room: usize,
) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, || sessions::laps_of(kind, group, number)) }
}

unsafe extern "C" fn api_starting_grid(_id: ScriptId, out: *mut i32, room: usize) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, sessions::starting_grid) }
}

unsafe extern "C" fn api_set_grid(id: ScriptId, first: *const i32, count: usize) -> Status {
    // SAFETY: the script passes this many numbers, which live until the call returns.
    let first = unsafe { std::slice::from_raw_parts(first, count) };
    attempt(id, || grid::set(first))
}

unsafe extern "C" fn api_penalties(
    _id: ScriptId,
    number: i32,
    out: *mut Penalty,
    room: usize,
) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, || penalties::all(number)) }
}

unsafe extern "C" fn api_setup(_id: ScriptId, number: i32, out: *mut KartSetup) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || setups::of(number)) }
}

unsafe extern "C" fn api_give_penalty(
    id: ScriptId,
    number: i32,
    offence: Offence,
    seconds: u32,
) -> Status {
    attempt(id, || penalties::give(number, offence, seconds))
}

unsafe extern "C" fn api_drop_to_last(id: ScriptId, number: i32, offence: Offence) -> Status {
    attempt(id, || penalties::drop_to_last(number, offence))
}

unsafe extern "C" fn api_ban(id: ScriptId, player: PlayerId) -> Status {
    attempt(id, || players::ban(player))
}

unsafe extern "C" fn api_is_away(_id: ScriptId, player: PlayerId) -> bool {
    ask(false, || players::is_away(player))
}

unsafe extern "C" fn api_server(_id: ScriptId, out: *mut ServerInfo) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, server::info) }
}

unsafe extern "C" fn api_close_server(id: ScriptId) -> Status {
    attempt(id, server::close)
}

unsafe extern "C" fn api_kart_state(_id: ScriptId, number: i32, out: *mut KartState) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || players::kart_state(number)) }
}

unsafe extern "C" fn api_centre_line(_id: ScriptId, out: *mut Segment, room: usize) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, track::centre_line) }
}

unsafe extern "C" fn api_ground(_id: ScriptId, below: Vec3, out: *mut Ground) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || track::ground(below)) }
}

unsafe extern "C" fn api_track_position(
    _id: ScriptId,
    point: Vec3,
    out: *mut TrackPosition,
) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || track::track_position(point)) }
}

unsafe extern "C" fn api_track_pose(
    _id: ScriptId,
    position: TrackPosition,
    out: *mut Pose,
) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || track::track_pose(position)) }
}

unsafe extern "C" fn api_checkpoints(_id: ScriptId, out: *mut Checkpoint, room: usize) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, track::checkpoints) }
}

unsafe extern "C" fn api_pit_stalls(_id: ScriptId, out: *mut Pose, room: usize) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, track::pit_stalls) }
}

unsafe extern "C" fn api_grid(_id: ScriptId, out: *mut Pose, room: usize) -> usize {
    // SAFETY: the script passes a list with this much room.
    unsafe { give_list(out, room, track::grid) }
}

unsafe extern "C" fn api_track_wetness(_id: ScriptId, out: *mut f32) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, weather::track_wetness) }
}

unsafe extern "C" fn api_set_track_wetness(id: ScriptId, wetness: f32) -> Status {
    attempt(id, || weather::set_track_wetness(id, wetness))
}

unsafe extern "C" fn api_reset_track_surface(id: ScriptId) -> Status {
    attempt(id, weather::reset_track_surface)
}

unsafe extern "C" fn api_hold_weather(id: ScriptId, to: *const Weather) -> Status {
    // SAFETY: the script passes weather.
    attempt(id, || weather::hold(id, unsafe { &*to }))
}

unsafe extern "C" fn api_release_weather(id: ScriptId) {
    ask((), || weather::release(id));
}

unsafe extern "C" fn api_register_command(id: ScriptId, command: *const Command) -> Status {
    // SAFETY: the script passes a command with valid parts.
    attempt(id, || unsafe { commands::register(id, &*command) })
}

unsafe extern "C" fn api_refuse_command(_id: ScriptId, player: PlayerId, reason: Str) {
    // SAFETY: the script passes a valid text.
    ask((), || chat::answer(player, &unsafe { reason.read() }));
}

unsafe extern "C" fn api_mute(id: ScriptId, player: PlayerId) -> Status {
    attempt(id, || mutes::mute(id, player))
}

unsafe extern "C" fn api_unmute(id: ScriptId, player: PlayerId) -> Status {
    attempt(id, || mutes::unmute(id, player))
}

unsafe extern "C" fn api_is_muted(_id: ScriptId, player: PlayerId) -> bool {
    ask(false, || mutes::is_muted(player))
}

unsafe extern "C" fn api_can_act_on(_id: ScriptId, player: PlayerId) -> bool {
    ask(false, || messages::check_acts(player).is_ok())
}

unsafe extern "C" fn api_show_text(
    id: ScriptId,
    to: Target,
    name: Str,
    text: *const ScreenText,
) -> Status {
    // SAFETY: the script passes a player or null, a valid name and a text.
    attempt(id, || unsafe {
        acts::show_text(id, to.as_ref().copied(), name.read(), &*text)
    })
}

unsafe extern "C" fn api_hide_text(id: ScriptId, to: Target, name: Str) {
    // SAFETY: as above.
    ask((), || unsafe {
        acts::release(id, to.as_ref().copied(), &Name::Text(name.read()));
    });
}

unsafe extern "C" fn api_play_tone(id: ScriptId, to: Target, tone: *const Tone) -> Status {
    // SAFETY: the script passes a player or null, and a tone.
    attempt(id, || unsafe {
        acts::play_tone(id, to.as_ref().copied(), &*tone)
    })
}

unsafe extern "C" fn api_hold_kart_value(
    id: ScriptId,
    to: Target,
    value: KartValue,
    amount: f32,
) -> Status {
    // SAFETY: the script passes a player or null.
    let to = unsafe { to.as_ref() }.copied();
    attempt(id, || acts::hold_kart_value(id, to, value, amount))
}

unsafe extern "C" fn api_release_kart_value(id: ScriptId, to: Target, value: KartValue) {
    // SAFETY: as above.
    let to = unsafe { to.as_ref() }.copied();
    ask((), || acts::release(id, to, &Name::KartValue(value)));
}

unsafe extern "C" fn api_hide_hud(id: ScriptId, to: Target, part: HudPart) -> Status {
    // SAFETY: as above.
    let to = unsafe { to.as_ref() }.copied();
    attempt(id, || acts::hide_hud(id, to, part))
}

unsafe extern "C" fn api_release_hud(id: ScriptId, to: Target, part: HudPart) {
    // SAFETY: as above.
    let to = unsafe { to.as_ref() }.copied();
    ask((), || acts::release(id, to, &Name::HudPart(part)));
}

unsafe extern "C" fn api_start_poll(id: ScriptId, poll: *const Poll) -> Status {
    // SAFETY: the script passes a poll with valid parts.
    attempt(id, || unsafe { polls::start(id, &*poll) })
}

unsafe extern "C" fn api_poll(id: ScriptId, out: *mut PollState) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || polls::state(id)) }
}

unsafe extern "C" fn api_end_poll(id: ScriptId) {
    ask((), || polls::end(id));
}

unsafe extern "C" fn api_cancel_poll(id: ScriptId) {
    ask((), || polls::cancel(id));
}

unsafe extern "C" fn api_stop_game_poll(id: ScriptId) -> Status {
    attempt(id, game_polls::stop)
}

unsafe extern "C" fn api_is_admin(_id: ScriptId, player: PlayerId) -> bool {
    ask(false, || admins::is_admin(player))
}

unsafe extern "C" fn api_set_admin(id: ScriptId, player: PlayerId, is_admin: bool) -> Status {
    attempt(id, || admins::set(player, is_admin))
}
