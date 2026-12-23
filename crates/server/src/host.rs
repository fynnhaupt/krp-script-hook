//! The functions that server scripts get.

use std::path::Path;

use krp_script_hook_host::scripts::{
    self, Kind, answer, api_folder, api_last_error, api_log, api_name, ask, give, give_list,
};
use krp_script_hook_sdk::abi::{ENTRY as PLAYER_ENTRY, FAILED};
use krp_script_hook_sdk::server::abi::{self, Api, Bytes, Plan, ScriptId, Status, Str};
use krp_script_hook_sdk::server::{
    Driver, EventPlan, EventSettings, Kart, KartSetup, Penalty, Player, PlayerId, ServerInfo, Track,
};
use krp_script_hook_sdk::{Lap, Offence, Session, SessionKind, Standing, TrackInfo};

use crate::{chat, event, messages, penalties, players, server, sessions, setups};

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
    event_settings: api_event_settings,
    standings_of: api_standings_of,
    laps_of: api_laps_of,
    starting_grid: api_starting_grid,
    penalties: api_penalties,
    setup: api_setup,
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
    // A server script owns nothing in the server
    forget: |_| {},
};

/// Sets where the scripts are.
pub fn init(scripts_folder: &Path) {
    scripts::init(scripts_folder, &KIND);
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

/// Does something for a script. The game tells the hook at once what that causes, and may crash,
/// so the state of the scripts must not be borrowed meanwhile.
fn attempt(id: ScriptId, action: impl FnOnce() -> Result<(), String>) -> Status {
    let result = ask(Err("the hook failed".to_owned()), action);
    answer(id, |_| result.map_err(|error| (FAILED, error)))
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
