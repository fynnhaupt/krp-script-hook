//! Compiles the examples in the project's wiki, `docs/wiki/`, with the doc tests. A new page with
//! Rust code goes into the list.

macro_rules! pages {
    ($($module:ident $page:literal)*) => {
        $(
            #[doc = include_str!(concat!("../../../docs/wiki/", $page, ".md"))]
            mod $module {}
        )*
    };
}

pages! {
    home "Home"
    getting_started "Getting-Started"
    how_scripts_work "How-Scripts-Work"
    events_and_telemetry "Events-and-Telemetry"
    reading_the_game "Reading-the-Game"
    input "Input"
    drawing_on_the_screen "Drawing-on-the-Screen"
    panels "Panels"
    changing_karts "Changing-Karts"
    setups_and_tyres "Setups-and-Tyres"
    spawned_karts_and_ghosts "Spawned-Karts-and-Ghosts"
    objects_in_the_world "Objects-in-the-World"
    particles_and_trails "Particles-and-Trails"
    cameras_and_hud "Cameras-and-HUD"
    sound "Sound"
    weather_light_and_time "Weather-Light-and-Time"
    sessions_and_chat "Sessions-and-Chat"
    replays "Replays"
    content_and_settings "Content-and-Settings"
    messages_and_shared_state "Messages-and-Shared-State"
    server_getting_started "Server-Getting-Started"
    server_events_and_karts "Server-Events-and-Karts"
    server_players_and_chat "Server-Players-and-Chat"
    server_commands_and_polls "Server-Commands-and-Polls"
    server_sessions_and_races "Server-Sessions-and-Races"
    server_weather_and_track "Server-Weather-and-Track"
    server_acting_on_players "Server-Acting-on-Players"
}
