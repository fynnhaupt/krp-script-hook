use std::fmt;

use super::poll::{Order, PollState};
use super::programme::{Rules, StartKind};
use crate::data::codes;
use crate::{
    Conditions, Disqualification, DriverState, Lap, Offence, Pose, SessionKind, SessionState, Text,
    Vec3, Weather,
};

/// The number the server knows a player by, from joining until leaving. The next player gets
/// another one, so a script can keep it. Not the race number.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlayerId(pub i32);

/// Somebody who has joined the server, to drive or only to watch.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Player {
    /// Names the player for [`Context::send_chat_to`](super::Context::send_chat_to) and
    /// [`Context::kick`](super::Context::kick).
    pub id: PlayerId,
    /// The player's name.
    pub name: Text<96>,
    /// Names the player's licence, so it is the same on every visit. Written as in the server's
    /// log and the live feed.
    pub guid: Text<32>,
    /// The race number, `0` for a spectator.
    pub number: i32,
    /// Watches and doesn't drive. Who joins during a race is a spectator at first, and can become
    /// a driver later, which gives a [`number`](Self::number): [`Event::BecameDriver`] tells of
    /// that.
    pub is_spectator: bool,
    /// The kart is on the track and not in the pit.
    pub on_track: bool,
    /// May be watching the track live, with the pit's button "Replay". Like for a kart on the
    /// track, [`Context::restart_event`](super::Context::restart_event) would crash that game.
    ///
    /// The server only knows where a player looks from. A driver who isn't on the track either
    /// looks at the own kart in the pit, or watches. A spectator sees the same in both cases, so
    /// this is always `true` for one, as it is for everybody in the first moment after joining.
    pub may_watch: bool,
}

/// Somebody who wants to join the server; see [`Script::refuses`](super::Script::refuses).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Applicant {
    /// Is the [`Player::id`] later, if nobody refuses.
    pub id: PlayerId,
    /// The name. A player can choose any.
    pub name: Text<96>,
    /// As in [`Player::guid`].
    pub guid: Text<32>,
    /// The network address without the port, such as `192.0.2.7` or `2001:db8::7`. Empty if the
    /// server can't tell. Players of one household share one, and most get another one from time to
    /// time.
    pub address: Text<48>,
    /// Wants only to watch.
    pub is_spectator: bool,
}

codes! {
    /// Why somebody may not join: one of the game's own reasons, which his game shows him. It has
    /// no place for another text.
    Refusal {
        /// "Race Already Started".
        RACE_STARTED = 7,
        /// "Not Whitelisted": he isn't on the server's list of those who may join.
        NOT_LISTED = 11,
        /// "Blacklisted": he is on the server's list of those who may not, or banned.
        BLACKLISTED = 12,
        /// "All slots booked".
        SLOTS_BOOKED = 13,
    }
}

/// The server itself; see [`Context::server`](super::Context::server).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ServerInfo {
    /// Its name, as in the list of servers.
    pub name: Text<128>,
    /// How many are connected, spectators too. Unlike [`Context::players`](super::Context::players)
    /// this counts those who are still loading.
    pub players: i32,
    /// How many can be, `maxclient` in the server's settings.
    pub places: i32,
    /// Players need a password.
    pub has_password: bool,
    /// The server was started with `--private`, so it isn't in the public list.
    pub is_private: bool,
}

/// A driver in the results. Those who left stay there while they have a lap.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Driver {
    /// The race number.
    pub number: i32,
    /// The driver's name.
    pub name: Text<128>,
    /// As in [`Player::guid`].
    pub guid: Text<32>,
    /// The kart's name.
    pub kart: Text<128>,
    /// Has not left.
    pub is_connected: bool,
    /// The short form of the kart's name.
    pub kart_short: Text<96>,
    /// The kart's categories, as the kart's file has them: several are separated by `/`.
    pub categories: Text<96>,
}

/// A kart on the track.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Kart {
    /// The race number.
    pub number: i32,
    /// Where it is, as in [`KartState::pose`](crate::KartState::pose).
    pub pose: Pose,
    /// Velocity in the world, in metres per second.
    pub velocity: Vec3,
    /// Speed in metres per second.
    pub speed: f32,
}

/// A track that is installed on the server, or one layout of it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Track {
    /// The folder's name.
    pub id: Text<96>,
    /// The layout's folder, empty for the main one.
    pub layout: Text<96>,
    /// The name.
    pub name: Text<128>,
}

/// The weather that an event has from its start. Unlike [`Weather`] it has only what the settings
/// of a server have.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EventWeather {
    /// The sky.
    pub conditions: Conditions,
    /// Of the air in °C, -50 to 60.
    pub temperature: i32,
    /// In metres per second, 0 to 50.
    pub wind_speed: i32,
    /// In degrees: 0, 45, 90 and so on up to 315.
    pub wind_direction: i32,
    /// How wet the track is at the start, from `0` to `1`.
    pub wetness: f32,
}

impl EventWeather {
    /// A usual weather with this sky: 20 °C and dry, a bit colder with clouds, and 14 °C on a wet
    /// track in rain; no wind.
    pub fn new(conditions: Conditions) -> Self {
        let weather = Weather::new(conditions);
        Self {
            conditions,
            temperature: weather.air_temperature as i32,
            wetness: weather.wetness,
            ..Self::default()
        }
    }
}

/// What is different when the event starts again; see
/// [`Context::restart_event`](super::Context::restart_event). What isn't given stays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EventPlan {
    /// The track. Its name doesn't count.
    pub track: Option<Track>,
    /// The weather.
    pub weather: Option<EventWeather>,
    /// The name.
    pub name: Option<Text<300>>,
    /// Length of the practice in minutes.
    pub practice: Option<i32>,
    /// Length of the qualifying in minutes.
    pub qualifying: Option<i32>,
    /// Length of the warmup in minutes.
    pub warmup: Option<i32>,
    /// Length of the prefinal in laps.
    pub prefinal: Option<i32>,
    /// Length of the final in laps.
    pub race: Option<i32>,
    /// Whether a lap to warm up comes before each race.
    pub warmup_lap: Option<bool>,
    /// How the races start.
    pub start: Option<StartKind>,
    /// What players may not do.
    pub rules: Option<Rules>,
}

impl EventPlan {
    /// The same event once more.
    pub fn new() -> Self {
        Self::default()
    }

    /// Goes to another track, given by the names of its folder and of the layout's, which is empty
    /// for the main one.
    pub fn with_track(self, id: &str, layout: &str) -> Self {
        let track = Track {
            id: id.into(),
            layout: layout.into(),
            ..Track::default()
        };
        Self {
            track: Some(track),
            ..self
        }
    }

    /// Changes the weather.
    pub fn with_weather(self, weather: EventWeather) -> Self {
        Self {
            weather: Some(weather),
            ..self
        }
    }

    /// Changes the event's name. It has no line breaks and at most 99 bytes in the code page of the
    /// server's Windows, as a text of [`Context::send_chat`](super::Context::send_chat).
    pub fn with_name(self, name: &str) -> Self {
        Self {
            name: Some(name.into()),
            ..self
        }
    }

    /// Changes the length of the practice: 1 to 1,440 minutes, or `0` to leave it out.
    pub fn with_practice(self, minutes: i32) -> Self {
        Self {
            practice: Some(minutes),
            ..self
        }
    }

    /// Changes the length of the qualifying: 1 to 1,440 minutes, or `0` to leave it out.
    pub fn with_qualifying(self, minutes: i32) -> Self {
        Self {
            qualifying: Some(minutes),
            ..self
        }
    }

    /// Changes the length of the warmup: 1 to 1,440 minutes, or `0` to leave it out.
    pub fn with_warmup(self, minutes: i32) -> Self {
        Self {
            warmup: Some(minutes),
            ..self
        }
    }

    /// Changes the length of the prefinal: 1 to 1,000 laps, or `0` to leave it out.
    ///
    /// Without `race_use_laps` in the server's settings, the race is given as a share of the usual
    /// distance, and the game works the prefinal out from that. It then can't be changed alone, only
    /// together with [the race](Self::with_race).
    pub fn with_prefinal(self, laps: i32) -> Self {
        Self {
            prefinal: Some(laps),
            ..self
        }
    }

    /// Changes the length of the final: 1 to 1,000 laps, or `0` to leave it out. From then on the
    /// settings give it in laps, on every track.
    ///
    /// A prefinal that neither a plan nor `prefinal_length` in the server's settings has set gets
    /// two thirds of the laps, rounded up.
    pub fn with_race(self, laps: i32) -> Self {
        Self {
            race: Some(laps),
            ..self
        }
    }

    /// Changes whether a lap to warm up comes before each race.
    pub fn with_warmup_lap(self, warmup_lap: bool) -> Self {
        Self {
            warmup_lap: Some(warmup_lap),
            ..self
        }
    }

    /// Changes how the races start.
    pub fn with_start(self, start: StartKind) -> Self {
        Self {
            start: Some(start),
            ..self
        }
    }

    /// Changes what players may not do, all of it: what isn't set in these rules is allowed. To
    /// change only one, begin with those of
    /// [`Context::event_settings`](super::Context::event_settings).
    pub fn with_rules(self, rules: Rules) -> Self {
        Self {
            rules: Some(rules),
            ..self
        }
    }
}

/// What a player wrote.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChatMessage {
    /// Who wrote it.
    pub player: Player,
    /// What it says.
    pub text: Text<300>,
}

codes! {
    /// Why a player isn't there any more.
    LeaveReason {
        /// Left.
        LEFT = 0,
        /// The connection broke.
        TIMED_OUT = 1,
        /// An error of the game.
        ERROR = 2,
        /// The player's track or karts differ from the server's.
        DIFFERENT_DATA = 3,
        /// Kicked by a script or an admin.
        KICKED = 4,
        /// Kicked by a poll.
        KICKED_BY_POLL = 5,
        /// Banned by a script or an admin.
        BANNED = 6,
        /// Banned by a poll.
        BANNED_BY_POLL = 7,
        /// The ping was too high.
        PING = 8,
        /// A check of the player's data failed.
        FAILED_CHECK = 9,
        /// The event starts again. The player is still connected and joins once more, with the
        /// same [`PlayerId`], after pressing "Start".
        RESTART = 100,
    }
}

/// The version of a player's krp-script-hook. Later ones are greater.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HookVersion {
    /// The first number.
    pub major: u32,
    /// The second number.
    pub minor: u32,
    /// The third number.
    pub patch: u32,
}

impl fmt::Display for HookVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Something that happened on the server; see [`Script::event`](super::Script::event).
///
/// `number` is the race number of the driver it is about.
//
// The C interface passes it as this tagged union. New ones go to the end.
#[repr(C, u32)]
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Event {
    /// A player has finished loading and is there. Messages reach the player from now on.
    PlayerJoined(Player),
    /// A player isn't there any more. Comes exactly once after each
    /// [`PlayerJoined`](Self::PlayerJoined); who leaves while loading is never told of.
    PlayerLeft {
        /// The player as last seen.
        player: Player,
        /// Why.
        reason: LeaveReason,
    },
    /// The event has started again, maybe on another track or in other weather: a script, an admin
    /// or the server's own settings did that. Nobody has joined yet, and the results are empty.
    EventStarted,
    /// Another session runs now, or the same one began again, which clears its laps. With
    /// [`WAITING`](SessionKind::WAITING) the server waits, for example since the last player left.
    SessionStarted {
        /// Its kind.
        kind: SessionKind,
        /// Which one of several of its kind, from 0.
        group: i32,
    },
    /// The session went on to another state. A session that is ended early skips some: a race
    /// goes to [`COMPLETED`](SessionState::COMPLETED) without [`OVER`](SessionState::OVER).
    SessionState(SessionState),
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
    /// A player wrote to everybody. Messages of the server and its scripts don't come, nor what
    /// one player writes to another.
    ///
    /// Text that starts with `!` never arrives, as the player's game takes it as a command for the
    /// server. Neither does a [command](super#commands) nor anything else that starts with `/` while
    /// a script has commands or once one has held a [poll](super#polls), nor what a
    /// [muted](super::Context::mute) player writes.
    Chat(ChatMessage),
    /// A player runs the [counterpart](super#messages) of this script from now on, so messages
    /// reach it. Comes after [`PlayerJoined`](Self::PlayerJoined), and only to this script.
    CounterpartStarted(Player),
    /// The player's counterpart doesn't run any more: it crashed, or the player isn't there any
    /// more, and then [`PlayerLeft`](Self::PlayerLeft) follows. Comes exactly once after each
    /// [`CounterpartStarted`](Self::CounterpartStarted).
    CounterpartStopped(Player),
    /// A driver has left the pit and is on the track.
    DroveOut(Player),
    /// A driver's kart isn't on the track any more: back in the pit, disqualified in a race, taken
    /// off as another session began, or gone, and then [`PlayerLeft`](Self::PlayerLeft) follows.
    /// Comes exactly once after each [`DroveOut`](Self::DroveOut), unless the server ends before.
    WentToPit(Player),
    /// A spectator has become a driver, and has a race number from now on.
    BecameDriver(Player),
    /// A driver's setup is known, or another one than before:
    /// [`Context::setup`](super::Context::setup) has it. Comes after
    /// [`PlayerJoined`](Self::PlayerJoined), and when the driver has changed something in the garage
    /// or a session begins for which the driver has another setup.
    SetupChanged {
        #[allow(missing_docs)]
        number: i32,
    },
    /// The operator has typed a line into the server's window, or sent it through the remote admin.
    ///
    /// The game goes on to handle it as always: it writes a plain line to everybody and `@` and a name
    /// to one player, and takes what starts with `!` as a command of its own. With `!` it
    /// ignores what it doesn't know, so let a line that is only for scripts start with that.
    OperatorLine(Text<300>),
    /// A server script can [act on this player's game](super#acting-on-a-players-game) from now on:
    /// it has a krp-script-hook that knows how. Comes a moment after
    /// [`PlayerJoined`](Self::PlayerJoined), or never.
    HookReady(Player),
    /// Another script on this server has started, whichever of the two was first. Messages
    /// can go to it, and all of its own come after this.
    ScriptStarted {
        /// Its name.
        name: Text<768>,
    },
    /// Another script on this server has crashed, and is switched off. Its last messages came
    /// before this. Doesn't come when all scripts stop together, as the server ends.
    ScriptStopped {
        /// Its name.
        name: Text<768>,
    },
    /// The [poll](super#polls) of this script has ended: its time is up, or
    /// [`Context::end_poll`](super::Context::end_poll) ended it. Comes only to this script. A poll
    /// that was [cancelled](super::Context::cancel_poll) has none, but if its time ran out just before, this
    /// still comes.
    PollEnded(PollState),
    /// A player has started one of the [game's own polls](super#polls).
    GamePollStarted {
        /// Who.
        player: Player,
        /// What happens if it is approved.
        order: Order,
    },
    /// One of the [game's own polls](super#polls) has ended. Comes exactly once after each
    /// [`GamePollStarted`](Self::GamePollStarted), unless the server ends before. If it is approved,
    /// the game does what it is about at the same moment.
    GamePollEnded {
        /// What it was about, with the players as they were at its start.
        order: Order,
        /// Votes for it.
        yes: u32,
        /// Votes against it.
        no: u32,
        /// Enough were for it. Always `false` if the event started again during the poll or a script
        /// [stopped](super::Context::stop_game_poll) it.
        is_approved: bool,
    },
    /// An [admin](super#admins) orders something. The game does it at the same moment, without asking
    /// the scripts, or ignores it if it isn't possible.
    AdminOrder {
        /// The admin.
        player: Player,
        /// What.
        order: Order,
    },
}

impl Event {
    /// How many there are in this version of the interface.
    pub(crate) const COUNT: u32 = 24;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_changes_only_what_is_given() {
        let plan = EventPlan::new().with_track("essay", "");
        assert_eq!(plan.track.unwrap().id, "essay");
        assert!(plan.weather.is_none());
        let rain = plan.with_weather(EventWeather::new(Conditions::RAIN));
        assert_eq!(rain.track, plan.track);
        let weather = rain.weather.unwrap();
        assert_eq!((weather.temperature, weather.wetness), (14, 1.0));
        let sprint = EventPlan::new().with_name("Sprint").with_race(5);
        assert_eq!(sprint.name.unwrap(), "Sprint");
        assert_eq!((sprint.race, sprint.practice), (Some(5), None));
        assert!(sprint.rules.is_none() && sprint.start.is_none());
    }
}
