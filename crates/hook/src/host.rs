//! The functions that scripts of players get, and what each script owns.

use std::ffi::c_char;
use std::path::{Path, PathBuf};

use krp_script_hook_host::scripts::{
    self, Kind, Script, answer, api_folder, api_last_error, api_log, api_name, ask, attempt, copy,
    give, give_list, taken, with,
};
use krp_script_hook_host::talk::{
    Presence, api_runs_script, api_send_script_message, api_send_script_message_to,
};
use krp_script_hook_sdk::abi::{self, Api, Bytes, Call, Level, NOTHING, OK, ScriptId, Status, Str};
use krp_script_hook_sdk::{
    Aid, BodyworkPart, BoundInput, Button, Camera, ChatLine, Checkpoint, Color, Contact, Control,
    Controller, ControllerInput, Driver, EffectLook, Event, EventRules, Flags, Focus, Font,
    ForceFeedback, GameEffect, GameSound, GhostPose, Ground, Hotkey, HudPart, ImageInfo,
    InstalledBodywork, InstalledHelmet, InstalledKart, InstalledPaint, InstalledTrack, Kart,
    KartControls, KartInfo, KartLook, KartPart, KartState, KartValue, Key, LampLight, Lap, Light,
    Mount, Mouse, ObjectShape, Offence, ParticleFile, ParticleLook, Picture, PitLight, Playback,
    Player, Pose, RayHit, Replay, SavedSetup, Segment, Session, SessionPlan, Settings, SetupChange,
    SetupChoices, SetupItem, Shape, SoundGroup, Standing, StartLights, Telemetry, Text, TimeSpan,
    TorquePoint, TrackInfo, TrackObject, TrackPosition, TrailLook, TyreSet, Vec3, ViewValue,
    Viewpoint, Weather, WorldShape, WorldValue, server,
};

use crate::vehicle::{self, Refusal};
use crate::{
    bindings, camera, chat, contacts, controllers, effects, entrants, flags, force_feedback,
    forces, garage, hidden, input, insets, installed, karts, lamps, log, looks, messages, models,
    objects, particles, parts, pit, places, race, replay, scene, screen, screenshot, settings,
    setup, sounds, state, time, track_objects, trails, view, viewpoint, watch, weather,
};
pub use krp_script_hook_host::scripts::{frame, has_scripts, running, start_all, stop_all};

static API: Api = Api {
    version: abi::VERSION,
    log: api_log,
    last_error: api_last_error,
    name: api_name,
    folder: api_folder,
    screen: api_screen,
    is_paused: api_is_paused,
    is_alone: api_is_alone,
    karts: api_karts,
    kart_state: api_kart_state,
    session: api_session,
    standings: api_standings,
    drivers: api_drivers,
    laps: api_laps,
    players: api_players,
    track: api_track,
    centre_line: api_centre_line,
    ground: api_ground,
    track_position: api_track_position,
    track_pose: api_track_pose,
    register_hotkey: api_register_hotkey,
    release_hotkey: api_release_hotkey,
    key: api_key,
    control: api_control,
    take_input: api_take_input,
    release_input: api_release_input,
    mouse: api_mouse,
    typed_text: api_typed_text,
    draw: api_draw,
    screen_width: api_screen_width,
    text_width: api_text_width,
    load_image: api_load_image,
    create_image: api_create_image,
    free_image: api_free_image,
    hold_control: api_hold_control,
    release_control: api_release_control,
    hold_aid: api_hold_aid,
    release_aid: api_release_aid,
    shift: api_shift,
    place_kart: api_place_kart,
    move_kart: api_move_kart,
    set_velocity: api_set_velocity,
    set_angular_velocity: api_set_angular_velocity,
    kart_value: api_kart_value,
    set_kart_value: api_set_kart_value,
    release_kart_value: api_release_kart_value,
    world_value: api_world_value,
    hold_world_value: api_hold_world_value,
    release_world_value: api_release_world_value,
    setup_item: api_setup_item,
    setup_choice: api_setup_choice,
    change_setup: api_change_setup,
    camera: api_camera,
    hold_camera: api_hold_camera,
    release_camera: api_release_camera,
    game_camera_name: api_game_camera_name,
    game_camera: api_game_camera,
    draw_in_world: api_draw_in_world,
    create_object: api_create_object,
    place_object: api_place_object,
    fade_object: api_fade_object,
    free_object: api_free_object,
    cast_ray: api_cast_ray,
    kart_look: api_kart_look,
    spawn_kart: api_spawn_kart,
    drive_kart: api_drive_kart,
    create_ghost: api_create_ghost,
    place_ghost: api_place_ghost,
    load_sound: api_load_sound,
    create_sound: api_create_sound,
    play_sound: api_play_sound,
    is_sound_playing: api_is_sound_playing,
    change_sound: api_change_sound,
    stop_sound: api_stop_sound,
    play_music: api_play_music,
    is_music_playing: api_is_music_playing,
    set_music_volume: api_set_music_volume,
    stop_music: api_stop_music,
    hold_volume: api_hold_volume,
    release_volume: api_release_volume,
    replace_sound: api_replace_sound,
    restore_sound: api_restore_sound,
    weather: api_weather,
    hold_weather: api_hold_weather,
    release_weather: api_release_weather,
    light: api_light,
    hold_light: api_hold_light,
    release_light: api_release_light,
    hold_time: api_hold_time,
    release_time: api_release_time,
    hold_pause: api_hold_pause,
    release_pause: api_release_pause,
    start_session: api_start_session,
    end_session: api_end_session,
    grid: api_grid,
    chat: api_chat,
    show_chat: api_show_chat,
    send_chat: api_send_chat,
    recording: api_recording,
    save_replay: api_save_replay,
    replay: api_replay,
    open_replay: api_open_replay,
    open_replay_file: api_open_replay_file,
    close_replay: api_close_replay,
    seek_replay: api_seek_replay,
    set_replay_speed: api_set_replay_speed,
    watch_kart: api_watch_kart,
    replay_cameras: api_replay_cameras,
    set_replay_camera: api_set_replay_camera,
    hold_look: api_hold_look,
    release_look: api_release_look,
    hold_paints: api_hold_paints,
    release_paints: api_release_paints,
    send_message: api_send_message,
    state: api_state,
    hold_hud: api_hold_hud,
    release_hud: api_release_hud,
    hold_view_value: api_hold_view_value,
    release_view_value: api_release_view_value,
    hold_hidden: api_hold_hidden,
    release_hidden: api_release_hidden,
    take_screenshot: api_take_screenshot,
    hold_watch_point: api_hold_watch_point,
    release_watch_point: api_release_watch_point,
    hold_force: api_hold_force,
    release_force: api_release_force,
    hold_torque: api_hold_torque,
    release_torque: api_release_torque,
    set_control: api_set_control,
    set_aid: api_set_aid,
    contacts: api_contacts,
    bodywork_parts: api_bodywork_parts,
    kart_info: api_kart_info,
    torque_curve: api_torque_curve,
    find_part: api_find_part,
    show_part: api_show_part,
    pose_part: api_pose_part,
    load_animation: api_load_animation,
    set_animation: api_set_animation,
    set_texture_frame: api_set_texture_frame,
    set_glow: api_set_glow,
    set_paint: api_set_paint,
    attach_object: api_attach_object,
    detach_object: api_detach_object,
    create_lamp: api_create_lamp,
    set_lamp: api_set_lamp,
    update_image: api_update_image,
    flags: api_flags,
    start_lights: api_start_lights,
    pit_light: api_pit_light,
    lap_time: api_lap_time,
    has_finished: api_has_finished,
    rules: api_rules,
    settings: api_settings,
    installed_karts: api_installed_karts,
    installed_tracks: api_installed_tracks,
    installed_bodyworks: api_installed_bodyworks,
    installed_helmets: api_installed_helmets,
    installed_paints: api_installed_paints,
    racing_line: api_racing_line,
    pit_stalls: api_pit_stalls,
    checkpoints: api_checkpoints,
    drive_out: api_drive_out,
    go_to_pit: api_go_to_pit,
    controllers: api_controllers,
    controller_value: api_controller_value,
    controller_button: api_controller_button,
    pressed_inputs: api_pressed_inputs,
    input_name: api_input_name,
    control_inputs: api_control_inputs,
    register_controller_hotkey: api_register_controller_hotkey,
    release_controller_hotkey: api_release_controller_hotkey,
    add_force_feedback: api_add_force_feedback,
    force_feedback: api_force_feedback,
    create_particles: api_create_particles,
    set_particles: api_set_particles,
    burst_particles: api_burst_particles,
    place_particles: api_place_particles,
    attach_particles: api_attach_particles,
    attach_particles_to: api_attach_particles_to,
    create_trail: api_create_trail,
    set_trail: api_set_trail,
    extend_trail: api_extend_trail,
    attach_trail: api_attach_trail,
    end_trail: api_end_trail,
    hold_effect: api_hold_effect,
    release_effect: api_release_effect,
    saved_setups: api_saved_setups,
    load_setup: api_load_setup,
    save_setup: api_save_setup,
    tyre_sets: api_tyre_sets,
    fit_tyre_set: api_fit_tyre_set,
    renew_tyre_set: api_renew_tyre_set,
    runs_script: api_runs_script,
    send_script_message: api_send_script_message,
    send_script_message_to: api_send_script_message_to,
    hold_viewpoint: api_hold_viewpoint,
    viewpoint: api_viewpoint,
    kart_camera_name: api_kart_camera_name,
    create_inset: api_create_inset,
    set_inset: api_set_inset,
    track_objects: api_track_objects,
    hold_track_object: api_hold_track_object,
    release_track_object: api_release_track_object,
    set_friction: api_set_friction,
    enter_session: api_enter_session,
    leave_session: api_leave_session,
    give_penalty: api_give_penalty,
    drop_to_last: api_drop_to_last,
};

static KIND: Kind = Kind {
    version: abi::VERSION,
    entry: abi::ENTRY,
    api: (&raw const API).cast(),
    product: "the hook",
    other: (
        server::abi::ENTRY,
        "a script for a dedicated server: put it into the scripts folder of that server",
    ),
    forget,
    tell_presence,
};

/// Sets where the scripts are.
pub fn init(scripts_folder: &Path) {
    scripts::init(scripts_folder, &KIND);
}

/// Frees what a script owned.
fn forget(id: ScriptId) {
    input::remove(id);
    controllers::remove(id);
    force_feedback::remove(id);
    screen::remove(id);
    scene::remove(id);
    camera::release(id);
    insets::remove(id);
    entrants::remove(id);
    karts::remove(id);
    objects::remove(id);
    track_objects::release_all(id);
    lamps::remove(id);
    particles::remove(id);
    trails::remove(id);
    effects::remove(id);
    sounds::remove(id);
    vehicle::remove(id);
    forces::remove(id);
    time::remove(id);
    race::end(id);
    looks::remove(id);
    weather::release_light(id);
    weather::release_weather(id);
    view::remove(id);
    hidden::remove(id);
    watch::release(id);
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

/// Tells every script what happened.
pub fn event(event: Event) {
    scripts::event(event);
}

/// A hotkey of a script was pressed.
pub fn hotkey(script: ScriptId, hotkey: Hotkey) {
    scripts::call(script, Call::Hotkey, &hotkey);
}

/// An input of a controller that is a hotkey of a script was pressed.
pub fn controller_hotkey(script: ScriptId, input: &ControllerInput) {
    scripts::call(script, Call::ControllerHotkey, input);
}

pub fn telemetry(telemetry: &Telemetry) {
    if !scripts::is_calling() {
        scripts::call_all(Call::Telemetry, telemetry);
    }
}

unsafe extern "C" fn api_screen(id: ScriptId, buffer: *mut c_char, size: usize) -> usize {
    // SAFETY: as for the texts above.
    unsafe { copy(id, buffer, size, |_| state::screen()) }
}

unsafe extern "C" fn api_is_paused(_id: ScriptId) -> bool {
    ask(false, state::is_paused)
}

unsafe extern "C" fn api_is_alone(_id: ScriptId) -> bool {
    ask(false, state::is_alone)
}

unsafe extern "C" fn api_register_hotkey(id: ScriptId, hotkey: Hotkey) -> Status {
    let status = answer(id, |host| {
        input::register_hotkey(id, hotkey).map_err(|owner| taken(host, owner))
    });
    if status == abi::OK
        && let Some(purpose) = ask(None, || input::used_by_game(hotkey))
    {
        let text = format!("{hotkey} is also used for {purpose}");
        log::write_as(id, Level::Warning, &text);
    }
    status
}

unsafe extern "C" fn api_release_hotkey(id: ScriptId, hotkey: Hotkey) {
    ask((), || input::release_hotkey(id, hotkey));
}

unsafe extern "C" fn api_key(id: ScriptId, key: Key) -> Button {
    ask(Button::default(), || input::key(id, key))
}

unsafe extern "C" fn api_control(_id: ScriptId, control: Control) -> f32 {
    ask(0.0, || input::control(control))
}

unsafe extern "C" fn api_take_input(id: ScriptId, focus: Focus) -> Status {
    answer(id, |host| {
        if !Focus::ALL.contains(&focus) {
            return Err((abi::FAILED, format!("there is no {focus:?}")));
        }
        input::take(id, focus).map_err(|owner| taken(host, owner))
    })
}

unsafe extern "C" fn api_release_input(id: ScriptId) {
    ask((), || input::release(id));
}

unsafe extern "C" fn api_mouse(id: ScriptId, out: *mut Mouse) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || input::mouse(id)) }
}

unsafe extern "C" fn api_typed_text(id: ScriptId, buffer: *mut c_char, size: usize) -> usize {
    // SAFETY: as for the texts above.
    unsafe { copy(id, buffer, size, |_| input::typed(id)) }
}

unsafe extern "C" fn api_controllers(_id: ScriptId, out: *mut Controller, room: usize) -> usize {
    // SAFETY: the script passes room for this many.
    unsafe { give_list(out, room, controllers::list) }
}

unsafe extern "C" fn api_controller_value(id: ScriptId, input: *const ControllerInput) -> f32 {
    // SAFETY: the script passes an input.
    ask(0.0, || controllers::value(id, unsafe { &*input }))
}

unsafe extern "C" fn api_controller_button(id: ScriptId, input: *const ControllerInput) -> Button {
    ask(Button::default(), || {
        // SAFETY: as above.
        controllers::button(id, unsafe { &*input })
    })
}

unsafe extern "C" fn api_pressed_inputs(
    id: ScriptId,
    out: *mut ControllerInput,
    room: usize,
) -> usize {
    // SAFETY: the script passes room for this many.
    unsafe { give_list(out, room, || controllers::pressed(id)) }
}

unsafe extern "C" fn api_input_name(
    id: ScriptId,
    input: *const ControllerInput,
    buffer: *mut c_char,
    size: usize,
) -> usize {
    // SAFETY: the script passes an input.
    let name = ask(String::new(), || controllers::name(unsafe { &*input }));
    // SAFETY: as for the texts above.
    unsafe { copy(id, buffer, size, |_| name) }
}

unsafe extern "C" fn api_control_inputs(
    _id: ScriptId,
    control: Control,
    out: *mut BoundInput,
    room: usize,
) -> usize {
    // SAFETY: the script passes room for this many.
    unsafe { give_list(out, room, || bindings::inputs(control)) }
}

unsafe extern "C" fn api_register_controller_hotkey(
    id: ScriptId,
    input: *const ControllerInput,
) -> Status {
    // SAFETY: the script passes an input.
    let input = unsafe { *input };
    let status = attempt(id, || {
        controllers::register_hotkey(id, input).map_err(Refusal::Taken)
    });
    if status == abi::OK
        && let Some(name) = ask(None, || bindings::user(BoundInput::Controller(input)))
    {
        let input = ask(String::new(), || controllers::name(&input));
        let text = format!("{input} is also used for the control {name}");
        log::write_as(id, Level::Warning, &text);
    }
    status
}

unsafe extern "C" fn api_release_controller_hotkey(id: ScriptId, input: *const ControllerInput) {
    // SAFETY: the script passes an input.
    ask((), || controllers::release_hotkey(id, unsafe { *input }));
}

unsafe extern "C" fn api_add_force_feedback(id: ScriptId, force: f32) -> Status {
    attempt(id, || force_feedback::add(id, force))
}

unsafe extern "C" fn api_force_feedback(_id: ScriptId, out: *mut ForceFeedback) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, force_feedback::read) }
}

unsafe extern "C" fn api_draw(id: ScriptId, shape: *const Shape) {
    // SAFETY: the script passes a shape with a valid text.
    ask((), || unsafe { screen::draw(id, &*shape) });
}

unsafe extern "C" fn api_screen_width(_id: ScriptId) -> f32 {
    ask(0.0, screen::width)
}

unsafe extern "C" fn api_text_width(_id: ScriptId, font: Font, size: f32, text: Str) -> f32 {
    ask(0.0, || {
        // SAFETY: the script passes a valid text.
        let text = unsafe { text.read() };
        screen::text_width(font, size, &text)
    })
}

/// Gives a script its new picture, or the error.
///
/// # Safety
/// `out` must be a place for the answer.
unsafe fn give_image(
    id: ScriptId,
    out: *mut ImageInfo,
    make: impl FnOnce(&Script) -> Result<ImageInfo, String>,
) -> Status {
    let mut made = None;
    let status = answer(id, |host| {
        let script = host.script(id).ok_or((abi::FAILED, String::new()))?;
        made = Some(make(script).map_err(|error| (abi::FAILED, error))?);
        Ok(())
    });
    // Not inside `answer`: a fault here would leave the state borrowed
    if let Some(image) = made {
        // SAFETY: guaranteed by the caller.
        unsafe { out.write(image) };
    }
    status
}

unsafe extern "C" fn api_load_image(id: ScriptId, path: Str, out: *mut ImageInfo) -> Status {
    // SAFETY: the script passes a valid text and a place for the answer.
    unsafe {
        let path = path.read();
        give_image(id, out, |script| {
            screen::load_image(id, &script.folder.join(path))
        })
    }
}

unsafe extern "C" fn api_create_image(
    id: ScriptId,
    width: u32,
    height: u32,
    pixels: *const [u8; 4],
    out: *mut ImageInfo,
) -> Status {
    // Copied before the hook's state is borrowed, which a crash here would leave borrowed
    let copied = screen::check_size(width, height).map(|()| {
        // SAFETY: the script passes as many pixels as the size says.
        unsafe { std::slice::from_raw_parts(pixels, width as usize * height as usize) }.to_vec()
    });
    // SAFETY: the script passes a place for the answer.
    unsafe {
        give_image(id, out, |_| {
            copied.and_then(|pixels| screen::add_image(id, width, height, pixels))
        })
    }
}

unsafe extern "C" fn api_free_image(id: ScriptId, image: u32) {
    ask((), || screen::free_image(id, image));
}

unsafe extern "C" fn api_hold_control(id: ScriptId, control: Control, value: f32) -> Status {
    attempt(id, || vehicle::hold_control(id, control, value))
}

unsafe extern "C" fn api_release_control(id: ScriptId, control: Control) {
    ask((), || vehicle::release_control(id, control));
}

unsafe extern "C" fn api_hold_aid(id: ScriptId, aid: Aid, is_on: bool) -> Status {
    attempt(id, || vehicle::hold_aid(id, aid, is_on))
}

unsafe extern "C" fn api_release_aid(id: ScriptId, aid: Aid) {
    ask((), || vehicle::release_aid(id, aid));
}

unsafe extern "C" fn api_shift(id: ScriptId, kart: i32, up: bool) -> Status {
    attempt(id, || vehicle::shift(kart, up))
}

unsafe extern "C" fn api_place_kart(
    id: ScriptId,
    kart: i32,
    position: Vec3,
    heading: f32,
    reset: bool,
) -> Status {
    attempt(id, || vehicle::place(kart, position, heading, reset))
}

unsafe extern "C" fn api_move_kart(id: ScriptId, kart: i32, pose: *const Pose) -> Status {
    // SAFETY: the script passes a pose.
    attempt(id, || vehicle::move_to(kart, unsafe { &*pose }))
}

unsafe extern "C" fn api_set_velocity(id: ScriptId, kart: i32, velocity: Vec3) -> Status {
    attempt(id, || vehicle::set_velocity(kart, velocity))
}

unsafe extern "C" fn api_set_angular_velocity(id: ScriptId, kart: i32, velocity: Vec3) -> Status {
    attempt(id, || vehicle::set_angular_velocity(kart, velocity))
}

unsafe extern "C" fn api_hold_force(id: ScriptId, kart: i32, force: Vec3) -> Status {
    attempt(id, || forces::hold_force(id, kart, force))
}

unsafe extern "C" fn api_release_force(id: ScriptId, kart: i32) {
    ask((), || forces::release_force(id, kart));
}

unsafe extern "C" fn api_hold_torque(id: ScriptId, kart: i32, torque: Vec3) -> Status {
    attempt(id, || forces::hold_torque(id, kart, torque))
}

unsafe extern "C" fn api_release_torque(id: ScriptId, kart: i32) {
    ask((), || forces::release_torque(id, kart));
}

unsafe extern "C" fn api_kart_value(
    _id: ScriptId,
    kart: i32,
    value: KartValue,
    out: *mut f32,
) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || vehicle::value(kart, value)) }
}

unsafe extern "C" fn api_set_kart_value(
    id: ScriptId,
    kart: i32,
    value: KartValue,
    amount: f32,
) -> Status {
    attempt(id, || vehicle::set_value(id, kart, value, amount))
}

unsafe extern "C" fn api_release_kart_value(id: ScriptId, kart: i32, value: KartValue) {
    ask((), || vehicle::release_value(id, kart, value));
}

unsafe extern "C" fn api_world_value(_id: ScriptId, value: WorldValue, out: *mut f32) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || vehicle::world_value(value)) }
}

unsafe extern "C" fn api_hold_world_value(id: ScriptId, value: WorldValue, amount: f32) -> Status {
    attempt(id, || vehicle::hold_world_value(id, value, amount))
}

unsafe extern "C" fn api_release_world_value(id: ScriptId, value: WorldValue) {
    ask((), || vehicle::release_world_value(id, value));
}

unsafe extern "C" fn api_setup_item(
    _id: ScriptId,
    kart: i32,
    item: SetupItem,
    out: *mut SetupChoices,
) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, || setup::item(kart, item)) }
}

unsafe extern "C" fn api_setup_choice(
    id: ScriptId,
    kart: i32,
    item: SetupItem,
    index: i32,
    buffer: *mut c_char,
    size: usize,
) -> usize {
    let name = ask(None, || setup::choice(kart, item, index)).unwrap_or_default();
    // SAFETY: as for the texts above.
    unsafe { copy(id, buffer, size, |_| name) }
}

unsafe extern "C" fn api_change_setup(
    id: ScriptId,
    kart: i32,
    changes: *const SetupChange,
    count: usize,
) -> Status {
    attempt(id, || {
        // SAFETY: the script passes as many changes as it says.
        let changes = unsafe { std::slice::from_raw_parts(changes, count) };
        setup::change(kart, changes)
    })
}

unsafe extern "C" fn api_load_setup(id: ScriptId, name: Str) -> Status {
    // SAFETY: the script passes a valid text.
    attempt(id, || garage::load(&unsafe { name.read() }))
}

unsafe extern "C" fn api_save_setup(id: ScriptId, name: Str, overwrites: bool) -> Status {
    // SAFETY: the script passes a valid text.
    attempt(id, || garage::save(&unsafe { name.read() }, overwrites))
}

unsafe extern "C" fn api_fit_tyre_set(id: ScriptId, set: i32) -> Status {
    attempt(id, || garage::fit(set))
}

unsafe extern "C" fn api_renew_tyre_set(id: ScriptId, set: i32) -> Status {
    attempt(id, || garage::renew(set))
}

unsafe extern "C" fn api_hold_camera(id: ScriptId, camera: *const Camera) -> Status {
    // SAFETY: the script passes a camera.
    let camera = unsafe { *camera };
    attempt(id, || camera::hold(id, &Viewpoint::World(camera)))
}

unsafe extern "C" fn api_release_camera(id: ScriptId) {
    ask((), || camera::release(id));
}

unsafe extern "C" fn api_game_camera_name(
    id: ScriptId,
    index: i32,
    buffer: *mut c_char,
    size: usize,
) -> usize {
    let name = ask(None, || viewpoint::player_camera_name(index)).unwrap_or_default();
    // SAFETY: as for the texts above.
    unsafe { copy(id, buffer, size, |_| name) }
}

unsafe extern "C" fn api_hold_viewpoint(id: ScriptId, from: *const Viewpoint) -> Status {
    // SAFETY: the script passes a viewpoint.
    attempt(id, || camera::hold(id, unsafe { &*from }))
}

unsafe extern "C" fn api_viewpoint(
    _id: ScriptId,
    from: *const Viewpoint,
    out: *mut Camera,
) -> Status {
    // SAFETY: the script passes a viewpoint and a place for the answer.
    unsafe { give(out, || viewpoint::find(&viewpoint::check(&*from).ok()?)) }
}

unsafe extern "C" fn api_kart_camera_name(
    id: ScriptId,
    kart: i32,
    index: i32,
    buffer: *mut c_char,
    size: usize,
) -> usize {
    let name = ask(None, || viewpoint::camera_name(kart, index)).unwrap_or_default();
    // SAFETY: as for the texts above.
    unsafe { copy(id, buffer, size, |_| name) }
}

unsafe extern "C" fn api_create_inset(
    id: ScriptId,
    picture: *const Picture,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes a picture and a place for the answer.
    unsafe { create(id, out, || insets::create(id, &*picture)) }
}

unsafe extern "C" fn api_set_inset(id: ScriptId, inset: u32, picture: *const Picture) -> Status {
    // SAFETY: the script passes a picture.
    attempt(id, || insets::set(id, inset, unsafe { &*picture }))
}

unsafe extern "C" fn api_hold_track_object(id: ScriptId, index: i32, pose: *const Pose) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a pose or null.
        track_objects::hold(id, index, unsafe { pose.as_ref() })
    })
}

unsafe extern "C" fn api_release_track_object(id: ScriptId, index: i32) {
    ask((), || track_objects::release(id, index));
}

unsafe extern "C" fn api_set_friction(id: ScriptId, object: u32, friction: f32) -> Status {
    attempt(id, || objects::set_friction(id, object, friction))
}

unsafe extern "C" fn api_draw_in_world(
    id: ScriptId,
    shape: *const WorldShape,
    through_walls: bool,
) {
    // SAFETY: the script passes a shape with a valid text.
    ask((), || unsafe { scene::draw(id, &*shape, through_walls) });
}

/// A path from a script, which may start in its folder. Only inside [`ask`], which makes sure that
/// the stack is long enough: the hook's state is borrowed meanwhile.
///
/// # Safety
/// The text must be valid.
unsafe fn in_folder(id: ScriptId, path: Str) -> PathBuf {
    // SAFETY: guaranteed by the caller.
    folder(id).join(unsafe { path.read() })
}

/// The script's folder. Only inside [`ask`], as above.
fn folder(id: ScriptId) -> PathBuf {
    let folder = with(|host| host.script(id).map(|script| script.folder.clone()));
    folder.unwrap_or_default()
}

unsafe extern "C" fn api_load_sound(id: ScriptId, path: Str, out: *mut u32) -> Status {
    // SAFETY: the script passes a valid text and a place for the answer.
    unsafe { create(id, out, || sounds::load(id, &in_folder(id, path))) }
}

unsafe extern "C" fn api_create_sound(
    id: ScriptId,
    samples: *const f32,
    count: usize,
    rate: u32,
    channels: u32,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes as many samples as it says and a place for the answer.
    unsafe {
        create(id, out, || {
            let samples = std::slice::from_raw_parts(samples, count);
            sounds::create(id, samples, rate, channels)
        })
    }
}

unsafe extern "C" fn api_play_sound(
    id: ScriptId,
    sound: u32,
    playback: *const Playback,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes a playback and a place for the answer.
    unsafe { create(id, out, || sounds::play(id, sound, &*playback)) }
}

unsafe extern "C" fn api_is_sound_playing(id: ScriptId, playing: u32) -> bool {
    ask(false, || sounds::is_playing(id, playing))
}

unsafe extern "C" fn api_change_sound(id: ScriptId, playing: u32, playback: *const Playback) {
    // SAFETY: the script passes a playback.
    let playback = unsafe { *playback };
    ask((), || sounds::change_playing(id, playing, &playback));
}

unsafe extern "C" fn api_stop_sound(id: ScriptId, playing: u32) {
    ask((), || sounds::stop(id, playing));
}

unsafe extern "C" fn api_play_music(id: ScriptId, path: Str, volume: f32) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a valid text.
        let path = unsafe { in_folder(id, path) };
        sounds::play_music(id, &path, volume)
    })
}

unsafe extern "C" fn api_is_music_playing(id: ScriptId) -> bool {
    ask(false, || sounds::is_music_playing(id))
}

unsafe extern "C" fn api_set_music_volume(id: ScriptId, volume: f32) {
    ask((), || sounds::set_music_volume(id, volume));
}

unsafe extern "C" fn api_stop_music(id: ScriptId) {
    ask((), || sounds::stop_music(id));
}

unsafe extern "C" fn api_hold_volume(
    id: ScriptId,
    kart: i32,
    group: SoundGroup,
    volume: f32,
) -> Status {
    attempt(id, || sounds::hold_volume(id, kart, group, volume))
}

unsafe extern "C" fn api_release_volume(id: ScriptId, kart: i32, group: SoundGroup) {
    ask((), || sounds::release_volume(id, kart, group));
}

unsafe extern "C" fn api_replace_sound(
    id: ScriptId,
    kart: i32,
    what: GameSound,
    sample: i32,
    sound: u32,
) -> Status {
    attempt(id, || sounds::replace(id, kart, what, sample, sound))
}

unsafe extern "C" fn api_weather(_id: ScriptId, out: *mut Weather) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, weather::weather) }
}

unsafe extern "C" fn api_hold_weather(id: ScriptId, to: *const Weather) -> Status {
    // SAFETY: the script passes weather.
    attempt(id, || weather::hold_weather(id, unsafe { &*to }))
}

unsafe extern "C" fn api_release_weather(id: ScriptId) {
    ask((), || weather::release_weather(id));
}

unsafe extern "C" fn api_light(_id: ScriptId, out: *mut Light) -> Status {
    // SAFETY: the script passes a place for the answer.
    unsafe { give(out, weather::light) }
}

unsafe extern "C" fn api_hold_light(id: ScriptId, light: *const Light) -> Status {
    // SAFETY: the script passes a light.
    attempt(id, || weather::hold_light(id, unsafe { &*light }))
}

unsafe extern "C" fn api_release_light(id: ScriptId) {
    ask((), || weather::release_light(id));
}

unsafe extern "C" fn api_hold_time(id: ScriptId, speed: f32) -> Status {
    attempt(id, || time::hold(id, speed))
}

unsafe extern "C" fn api_release_time(id: ScriptId) {
    ask((), || time::release(id));
}

unsafe extern "C" fn api_hold_pause(id: ScriptId) -> Status {
    attempt(id, || time::hold_pause(id))
}

unsafe extern "C" fn api_release_pause(id: ScriptId) {
    ask((), || time::release_pause(id));
}

unsafe extern "C" fn api_start_session(id: ScriptId, plan: *const SessionPlan) -> Status {
    // SAFETY: the script passes a plan.
    attempt(id, || race::start(id, unsafe { &*plan }))
}

unsafe extern "C" fn api_end_session(id: ScriptId) {
    ask((), || race::end(id));
}

unsafe extern "C" fn api_drive_out(id: ScriptId) -> Status {
    attempt(id, pit::drive_out)
}

unsafe extern "C" fn api_go_to_pit(id: ScriptId) -> Status {
    attempt(id, pit::go_to_pit)
}

unsafe extern "C" fn api_has_finished(_id: ScriptId, number: i32) -> bool {
    ask(false, || flags::has_finished(number))
}

unsafe extern "C" fn api_chat(_id: ScriptId, out: *mut ChatLine, room: usize) -> usize {
    // SAFETY: the script passes room for this many.
    unsafe { give_list(out, room, chat::lines) }
}

unsafe extern "C" fn api_show_chat(id: ScriptId, name: Str, text: Str, color: Color) -> Status {
    attempt(id, || {
        // SAFETY: the script passes valid texts.
        let (name, text) = unsafe { (name.read(), text.read()) };
        chat::show(&name, &text, color)
    })
}

unsafe extern "C" fn api_send_chat(id: ScriptId, text: Str) -> Status {
    // SAFETY: the script passes a valid text.
    attempt(id, || chat::send(&unsafe { text.read() }))
}

unsafe extern "C" fn api_send_message(id: ScriptId, name: Str, data: Bytes) -> Status {
    // SAFETY: the script passes a valid text and valid bytes.
    attempt(id, || unsafe {
        messages::send(id, name.read(), data.read())
    })
}

unsafe extern "C" fn api_state(
    id: ScriptId,
    key: Str,
    buffer: *mut u8,
    room: usize,
    size: *mut usize,
) -> Status {
    // SAFETY: the script passes a valid text.
    let Some(value) = ask(None, || messages::state(id, &unsafe { key.read() })) else {
        return NOTHING;
    };
    // SAFETY: the script passes a buffer with this much room, and a place for the size.
    unsafe {
        std::ptr::copy_nonoverlapping(value.as_ptr(), buffer, value.len().min(room));
        size.write(value.len());
    }
    OK
}

unsafe extern "C" fn api_save_replay(id: ScriptId, path: Str, part: *const TimeSpan) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a valid text, and a part or null.
        let (path, part) = unsafe { (path.read(), part.as_ref()) };
        replay::save(&path, part.copied())
    })
}

unsafe extern "C" fn api_open_replay(id: ScriptId) -> Status {
    attempt(id, replay::open)
}

unsafe extern "C" fn api_open_replay_file(id: ScriptId, path: Str) -> Status {
    // SAFETY: the script passes a valid text.
    attempt(id, || replay::open_file(&unsafe { path.read() }))
}

unsafe extern "C" fn api_close_replay(id: ScriptId) -> Status {
    attempt(id, replay::close)
}

unsafe extern "C" fn api_seek_replay(id: ScriptId, position: f32) -> Status {
    attempt(id, || replay::seek(position))
}

unsafe extern "C" fn api_set_replay_speed(id: ScriptId, speed: f32) -> Status {
    attempt(id, || replay::set_speed(speed))
}

unsafe extern "C" fn api_watch_kart(id: ScriptId, kart: i32) -> Status {
    attempt(id, || replay::watch(kart))
}

unsafe extern "C" fn api_set_replay_camera(id: ScriptId, index: i32) -> Status {
    attempt(id, || replay::set_camera(index))
}

unsafe extern "C" fn api_hold_look(id: ScriptId, kart: i32, look: *const KartLook) -> Status {
    // SAFETY: the script passes a look.
    attempt(id, || looks::hold_look(id, kart, unsafe { &*look }))
}

unsafe extern "C" fn api_release_look(id: ScriptId, kart: i32) {
    ask((), || looks::release_look(id, kart));
}

unsafe extern "C" fn api_hold_paints(
    id: ScriptId,
    kart: i32,
    files: *const Str,
    count: usize,
) -> Status {
    attempt(id, || {
        let files: Vec<_> = (0..count)
            // SAFETY: the script passes this many valid texts.
            .map(|index| unsafe { in_folder(id, files.add(index).read()) })
            .collect();
        looks::hold_paints(id, kart, &files)
    })
}

unsafe extern "C" fn api_release_paints(id: ScriptId, kart: i32) {
    ask((), || looks::release_paints(id, kart));
}

unsafe extern "C" fn api_restore_sound(id: ScriptId, kart: i32, what: GameSound, sample: i32) {
    ask((), || sounds::restore(id, kart, what, sample));
}

unsafe extern "C" fn api_hold_hud(id: ScriptId, part: HudPart, is_shown: bool) -> Status {
    attempt(id, || view::hold_hud(id, part, is_shown))
}

unsafe extern "C" fn api_release_hud(id: ScriptId, part: HudPart) {
    ask((), || view::release_hud(id, part));
}

unsafe extern "C" fn api_hold_view_value(id: ScriptId, value: ViewValue, amount: f32) -> Status {
    attempt(id, || view::hold_value(id, value, amount))
}

unsafe extern "C" fn api_release_view_value(id: ScriptId, value: ViewValue) {
    ask((), || view::release_value(id, value));
}

unsafe extern "C" fn api_hold_hidden(id: ScriptId, kart: i32, part: KartPart) -> Status {
    attempt(id, || hidden::hold(id, kart, part))
}

unsafe extern "C" fn api_release_hidden(id: ScriptId, kart: i32, part: KartPart) {
    ask((), || hidden::release(id, kart, part));
}

unsafe extern "C" fn api_take_screenshot(id: ScriptId, folder: Str) -> Status {
    // SAFETY: the script passes a valid text.
    attempt(id, || screenshot::take(&unsafe { in_folder(id, folder) }))
}

unsafe extern "C" fn api_hold_watch_point(id: ScriptId, point: Vec3) -> Status {
    attempt(id, || watch::hold(id, point))
}

unsafe extern "C" fn api_release_watch_point(id: ScriptId) {
    ask((), || watch::release(id));
}

/// Makes something and gives the script its number.
///
/// # Safety
/// `out` must be a place for the answer.
unsafe fn create(
    id: ScriptId,
    out: *mut u32,
    make: impl FnOnce() -> Result<u32, Refusal>,
) -> Status {
    attempt(id, || {
        let number = make()?;
        // SAFETY: guaranteed by the caller.
        unsafe { out.write(number) };
        Ok::<_, Refusal>(())
    })
}

unsafe extern "C" fn api_create_object(
    id: ScriptId,
    shape: *const ObjectShape,
    pose: *const Pose,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes a shape with a valid text, a pose and a place for the answer.
    unsafe {
        create(id, out, || {
            objects::create(id, &*shape, &folder(id), &*pose)
        })
    }
}

unsafe extern "C" fn api_place_object(id: ScriptId, object: u32, pose: *const Pose) {
    // SAFETY: the script passes a pose.
    ask((), || objects::place(id, object, unsafe { &*pose }));
}

unsafe extern "C" fn api_find_part(id: ScriptId, object: u32, name: Str, out: *mut i32) -> Status {
    // SAFETY: the script passes a valid text and a place for the answer.
    unsafe {
        give(out, || {
            let name = name.read();
            models::find_part(id, object, &name)
        })
    }
}

unsafe extern "C" fn api_show_part(id: ScriptId, object: u32, part: i32, is_visible: bool) {
    ask((), || models::show_part(id, object, part, is_visible));
}

unsafe extern "C" fn api_pose_part(id: ScriptId, object: u32, part: i32, pose: *const Pose) {
    ask((), || {
        // SAFETY: the script passes a pose.
        models::pose_part(id, object, part, unsafe { &*pose });
    });
}

unsafe extern "C" fn api_load_animation(id: ScriptId, object: u32, path: Str) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a valid text.
        let path = unsafe { path.read() };
        models::load_animation(id, object, &path, &folder(id))
    })
}

unsafe extern "C" fn api_set_animation(
    id: ScriptId,
    object: u32,
    name: Str,
    position: f32,
) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a valid text.
        let name = unsafe { name.read() };
        models::set_animation(id, object, &name, position)
    })
}

unsafe extern "C" fn api_set_texture_frame(
    id: ScriptId,
    object: u32,
    texture: Str,
    frame: u32,
) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a valid text.
        let texture = unsafe { texture.read() };
        models::set_texture_frame(id, object, &texture, frame)
    })
}

unsafe extern "C" fn api_set_glow(id: ScriptId, object: u32, texture: Str, color: Color) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a valid text.
        let texture = unsafe { texture.read() };
        models::set_glow(id, object, &texture, color)
    })
}

unsafe extern "C" fn api_set_paint(id: ScriptId, object: u32, path: Str) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a valid text.
        let path = unsafe { in_folder(id, path) };
        models::set_paint(id, object, &path)
    })
}

unsafe extern "C" fn api_attach_object(
    id: ScriptId,
    object: u32,
    kart: i32,
    mount: Mount,
    pose: *const Pose,
) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a pose.
        objects::attach(id, object, kart, mount, unsafe { &*pose })
    })
}

unsafe extern "C" fn api_detach_object(id: ScriptId, object: u32) {
    ask((), || objects::detach(id, object));
}

unsafe extern "C" fn api_create_lamp(
    id: ScriptId,
    light: *const LampLight,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes a light and a place for the answer.
    unsafe { create(id, out, || lamps::create(id, &*light)) }
}

unsafe extern "C" fn api_set_lamp(id: ScriptId, lamp: u32, light: *const LampLight) {
    // SAFETY: the script passes a light.
    ask((), || lamps::set(id, lamp, unsafe { &*light }));
}

unsafe extern "C" fn api_create_particles(
    id: ScriptId,
    file: *const ParticleFile,
    look: *const ParticleLook,
    pose: *const Pose,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes a file with a valid text, a look, a pose and a place for the answer.
    unsafe {
        create(id, out, || {
            let ParticleFile {
                path,
                frames,
                glows,
            } = *file;
            let image = (&*path.read(), frames, glows);
            particles::create(id, image, &folder(id), &*look, &*pose)
        })
    }
}

unsafe extern "C" fn api_set_particles(
    id: ScriptId,
    source: u32,
    look: *const ParticleLook,
) -> Status {
    // SAFETY: the script passes a look.
    attempt(id, || particles::set(id, source, unsafe { &*look }))
}

unsafe extern "C" fn api_burst_particles(id: ScriptId, source: u32, count: u32) {
    ask((), || particles::burst(id, source, count));
}

unsafe extern "C" fn api_place_particles(id: ScriptId, source: u32, pose: *const Pose) {
    // SAFETY: the script passes a pose.
    ask((), || particles::place(id, source, unsafe { &*pose }));
}

unsafe extern "C" fn api_attach_particles(
    id: ScriptId,
    source: u32,
    kart: i32,
    mount: Mount,
    pose: *const Pose,
) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a pose.
        particles::attach(id, source, kart, mount, unsafe { &*pose })
    })
}

unsafe extern "C" fn api_attach_particles_to(
    id: ScriptId,
    source: u32,
    object: u32,
    pose: *const Pose,
) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a pose.
        particles::attach_to(id, source, object, unsafe { &*pose })
    })
}

unsafe extern "C" fn api_create_trail(
    id: ScriptId,
    look: *const TrailLook,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes a look and a place for the answer.
    unsafe { create(id, out, || trails::create(id, &*look)) }
}

unsafe extern "C" fn api_set_trail(id: ScriptId, trail: u32, look: *const TrailLook) -> Status {
    // SAFETY: the script passes a look.
    attempt(id, || trails::set(id, trail, unsafe { &*look }))
}

unsafe extern "C" fn api_extend_trail(id: ScriptId, trail: u32, point: Vec3, up: Vec3) {
    ask((), || trails::extend(id, trail, point, up));
}

unsafe extern "C" fn api_attach_trail(
    id: ScriptId,
    trail: u32,
    kart: i32,
    mount: Mount,
    pose: *const Pose,
) -> Status {
    attempt(id, || {
        // SAFETY: the script passes a pose.
        trails::attach(id, trail, kart, mount, unsafe { &*pose })
    })
}

unsafe extern "C" fn api_end_trail(id: ScriptId, trail: u32) {
    ask((), || trails::end(id, trail));
}

unsafe extern "C" fn api_hold_effect(
    id: ScriptId,
    effect: GameEffect,
    look: *const EffectLook,
) -> Status {
    // SAFETY: the script passes a look.
    attempt(id, || effects::hold(id, effect, unsafe { &*look }))
}

unsafe extern "C" fn api_release_effect(id: ScriptId, effect: GameEffect) {
    ask((), || effects::release(id, effect));
}

unsafe extern "C" fn api_update_image(
    id: ScriptId,
    image: u32,
    pixels: *const [u8; 4],
    count: usize,
) -> Status {
    attempt(id, || {
        // Copied before the pictures are borrowed, which a crash here would leave borrowed
        // SAFETY: the script passes as many pixels as it says.
        let pixels = unsafe { std::slice::from_raw_parts(pixels, count) }.to_vec();
        screen::update_image(id, image, pixels).map_err(Refusal::Failed)
    })
}

unsafe extern "C" fn api_fade_object(id: ScriptId, object: u32, opacity: f32) {
    ask((), || {
        objects::fade(id, object, opacity);
        karts::fade_ghost(id, object, opacity);
    });
}

unsafe extern "C" fn api_free_object(id: ScriptId, object: u32) {
    ask((), || {
        objects::free(id, object);
        lamps::free(id, object);
        particles::free(id, object);
        trails::free(id, object);
        insets::free(id, object);
        entrants::leave(id, karts::kart_number(object));
        karts::free(id, object);
        sounds::free(id, object);
    });
}

unsafe extern "C" fn api_spawn_kart(
    id: ScriptId,
    look: *const KartLook,
    position: Vec3,
    heading: f32,
    out: *mut u32,
) -> Status {
    // SAFETY: the script passes a look and a place for the answer.
    unsafe { create(id, out, || karts::spawn(id, &*look, position, heading)) }
}

unsafe extern "C" fn api_drive_kart(id: ScriptId, kart: i32, controls: KartControls) {
    ask((), || karts::drive(id, kart, controls));
}

unsafe extern "C" fn api_set_control(
    id: ScriptId,
    kart: i32,
    control: Control,
    value: f32,
) -> Status {
    attempt(id, || karts::set_control(id, kart, control, value))
}

unsafe extern "C" fn api_set_aid(id: ScriptId, kart: i32, aid: Aid, is_on: bool) -> Status {
    attempt(id, || karts::set_aid(id, kart, aid, is_on))
}

unsafe extern "C" fn api_enter_session(id: ScriptId, kart: i32, name: Str, number: i32) -> Status {
    // SAFETY: the script passes a valid text.
    let name = unsafe { name.read() };
    attempt(id, || entrants::enter(id, kart, &name, number))
}

unsafe extern "C" fn api_leave_session(id: ScriptId, kart: i32) {
    ask((), || entrants::leave(id, kart));
}

unsafe extern "C" fn api_give_penalty(
    id: ScriptId,
    number: i32,
    offence: Offence,
    seconds: u32,
) -> Status {
    attempt(id, || entrants::give_penalty(number, offence, seconds))
}

unsafe extern "C" fn api_drop_to_last(id: ScriptId, number: i32, offence: Offence) -> Status {
    attempt(id, || entrants::drop_to_last(number, offence))
}

unsafe extern "C" fn api_create_ghost(
    id: ScriptId,
    look: *const KartLook,
    out: *mut u32,
) -> Status {
    // SAFETY: as above.
    unsafe { create(id, out, || karts::create_ghost(id, &*look)) }
}

unsafe extern "C" fn api_place_ghost(id: ScriptId, ghost: u32, pose: *const GhostPose) {
    // SAFETY: the script passes a pose.
    ask((), || karts::place_ghost(id, ghost, unsafe { &*pose }));
}

/// Makes the functions that only pass a question on. In all of them the script passes a place for
/// what it asks for.
macro_rules! questions {
    ($($name:ident($($argument:ident: $kind:ty),*) -> $answer:ty = $question:path;)*) => {
        $(unsafe extern "C" fn $name(
            _id: ScriptId,
            $($argument: $kind,)*
            out: *mut $answer,
        ) -> Status {
            // SAFETY: the script passes a place for the answer.
            unsafe { give(out, || $question($($argument),*)) }
        })*
    };
}

macro_rules! lists {
    ($($name:ident($($argument:ident: $kind:ty),*) -> $item:ty = $question:path;)*) => {
        $(unsafe extern "C" fn $name(
            _id: ScriptId,
            $($argument: $kind,)*
            out: *mut $item,
            room: usize,
        ) -> usize {
            // SAFETY: the script passes a place with this much room.
            unsafe { give_list(out, room, || $question($($argument),*)) }
        })*
    };
}

questions! {
    api_kart_state(number: i32) -> KartState = state::kart_state;
    api_session() -> Session = state::session;
    api_track() -> TrackInfo = state::track;
    api_ground(below: Vec3) -> Ground = state::ground;
    api_track_position(point: Vec3) -> TrackPosition = state::track_position;
    api_track_pose(position: TrackPosition) -> Pose = state::track_pose;
    api_camera() -> Camera = camera::seen;
    api_game_camera(index: i32) -> Camera = viewpoint::player_camera;
    api_kart_look(kart: i32) -> KartLook = state::kart_look;
    api_recording() -> TimeSpan = replay::recording;
    api_replay() -> Replay = replay::replay;
    api_kart_info(number: i32) -> KartInfo = setup::kart_info;
    api_flags(number: i32) -> Flags = flags::flags;
    api_start_lights() -> StartLights = flags::start_lights;
    api_pit_light() -> PitLight = flags::pit_light;
    api_lap_time(number: i32) -> i32 = flags::lap_time;
    api_rules() -> EventRules = settings::rules;
    api_settings() -> Settings = settings::settings;
}

lists! {
    api_replay_cameras() -> Text<128> = replay::cameras;
    api_karts() -> Kart = state::karts;
    api_standings() -> Standing = state::standings;
    api_drivers() -> Driver = state::drivers;
    api_laps(number: i32) -> Lap = state::laps;
    api_players() -> Player = state::players;
    api_centre_line() -> Segment = state::centre_line;
    api_cast_ray(from: Vec3, direction: Vec3, length: f32) -> RayHit = objects::cast_ray;
    api_contacts(number: i32) -> Contact = contacts::contacts;
    api_bodywork_parts(number: i32) -> BodyworkPart = parts::parts;
    api_torque_curve(number: i32) -> TorquePoint = setup::torque_curve;
    api_installed_karts() -> InstalledKart = installed::karts;
    api_installed_tracks() -> InstalledTrack = installed::tracks;
    api_installed_bodyworks() -> InstalledBodywork = installed::bodyworks;
    api_installed_helmets() -> InstalledHelmet = installed::helmets;
    api_installed_paints() -> InstalledPaint = installed::paints;
    api_racing_line() -> TrackPosition = places::racing_line;
    api_pit_stalls() -> Pose = places::pit_stalls;
    api_grid() -> Pose = places::grid;
    api_checkpoints() -> Checkpoint = places::checkpoints;
    api_saved_setups() -> SavedSetup = garage::saved;
    api_tyre_sets() -> TyreSet = garage::tyre_sets;
    api_track_objects() -> TrackObject = track_objects::list;
}
