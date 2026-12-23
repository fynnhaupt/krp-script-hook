A server script can follow the sessions of an event, read results, judge drivers, order the grid, start sessions, and start the whole event again on another track or with another programme. Drivers go by their race number here.

## Read the session that runs

`context.session()` gives the current [`Session`](Reading-the-Game): its kind, group, state, time and weather. While the server waits for players, the kind is `WAITING`.

```rust
use krp_script_hook_sdk::server::Context;

fn is_race(context: &Context) -> bool {
    context
        .session()
        .is_some_and(|session| session.kind.is_race())
}
```

### The kinds of sessions

| `SessionKind` | What it is | [Can be started](#start-a-session) |
| --- | --- | --- |
| `WAITING` | Before the first session | |
| `TESTING` | The one session of a testing day | |
| `PRACTICE` | Practice | yes |
| `QUALIFYING` | Qualifying | yes |
| `WARMUP` | The warmup | yes |
| `HEAT` | A qualifying heat | |
| `SECOND_CHANCE` | A second-chance heat | |
| `PREFINAL` | The prefinal | yes |
| `FINAL` | The final | yes |

`kind.is_race()` is `true` from `HEAT` on. The others run against the clock.

### The states of a session

`Event::SessionState` tells of each change.

| `SessionState` | What happens |
| --- | --- |
| `NONE` | There are no states, or the session hasn't begun |
| `GRID_EDIT` | An admin orders the grid |
| `GRID_DONE` | The admin is done with the grid |
| `PRE_START` | The karts go to the grid |
| `ROLLING_START` | The rolling start |
| `WARMUP_LAP` | The warm-up lap |
| `LIGHTS` | The start lights of a race |
| `RUNNING` | The session runs |
| `OVER` | It is over, but karts may still be on the track |
| `COMPLETED` | It is completed, and the next one follows |

A race that is ended early goes to `COMPLETED` without `OVER`. After the final, the game starts the same final again by itself while drivers are there.

## Read the standings

`context.standings()` lists the drivers of the session, the leader first. The name isn't in it: `context.drivers()` tells who belongs to a race number.

```rust
use krp_script_hook_sdk::server::Context;
use krp_script_hook_sdk::{DriverState, Result};

/// Writes the first three into the chat.
fn announce_podium(context: &mut Context) -> Result<()> {
    let drivers = context.drivers();
    let standings = context.standings();
    let racing = standings
        .iter()
        .filter(|standing| standing.state == DriverState::RACING);
    for standing in racing.take(3) {
        let driver = drivers
            .iter()
            .find(|driver| driver.number == standing.number);
        if let Some(driver) = driver {
            context.send_chat(&format!("{}. {}", standing.position, driver.name))?;
        }
    }
    Ok(())
}
```

A `Standing` has these fields:

| Field | Meaning |
| --- | --- |
| `number` | The race number |
| `position` | From 1 |
| `state` | A `DriverState`: `RACING` (also outside a race), `DID_NOT_START`, `RETIRED` or `DISQUALIFIED` |
| `laps` | Completed laps |
| `best_lap` | In milliseconds, `0` without one |
| `best_lap_number` | Which lap that was, from 1 |
| `gap` | Behind the leader in milliseconds: in a race at the last crossing of the line, else between the best laps. `0` without a lap |
| `gap_laps` | Behind the leader in laps, in a race |
| `penalty` | Time penalties in a race, in milliseconds |
| `in_pit` | In the pit. Always `false` for a session that doesn't run |

A disqualified driver can keep the place for a while. So go by `state`, not only by the place. Drivers who left with a lap stay in the standings.

A server `Driver` has these fields:

| Field | Meaning |
| --- | --- |
| `number` | The race number |
| `name` | The driver's name |
| `guid` | The licence, as in [`Player::guid`](Server-Players-and-Chat#tell-players-apart) |
| `kart`, `kart_short` | The kart's name, and its short form |
| `categories` | The kart's categories. Several are separated by `/` |
| `is_connected` | Has not left |

`context.laps(number)` lists the laps that a driver has completed in the session, as [`Lap`](Server-Events-and-Karts#the-fields-of-a-lap).

## Read the results of earlier sessions

`standings_of(kind, group)` and `laps_of(kind, group, number)` do the same for any session of this event, also one that is over.

```rust
use krp_script_hook_sdk::SessionKind;
use krp_script_hook_sdk::server::Context;

/// The race number of the fastest driver in the qualifying.
fn pole(context: &Context) -> Option<i32> {
    context
        .standings_of(SessionKind::QUALIFYING, 0)
        .first()
        .filter(|standing| standing.best_lap > 0)
        .map(|standing| standing.number)
}
```

- Most sessions have only the group `0`. Practice, qualifying and warmup get a second one, `1`, when there are more drivers than `series_maxdrivers` in `server.ini`, which is 36 if not set.
- The list is empty if the event doesn't have the session or it hasn't begun yet.
- **When a session begins, its earlier results are gone, and so are those of all sessions that come after it.** A restart of the event clears everything. For the results of a whole evening, keep them when a session reaches `OVER` or `COMPLETED`.

## Order the starting grid

`context.starting_grid()` gives the grid of the race that runs as race numbers, the first place first. It is empty in other sessions. Who had left before the race isn't in it.

`context.set_grid(&first)` gives the drivers in the list the first places, in this order. All others follow in the order they had. So an empty list changes nothing. The players' games get the new grid at once.

Call it as soon as the race begins, with `PRE_START`. This turns the first eight round:

```rust
use krp_script_hook_sdk::SessionState;
use krp_script_hook_sdk::server::{Context, Event};

fn reverse_top_eight(context: &mut Context, event: &Event) {
    if let Event::SessionState(SessionState::PRE_START) = event {
        let mut first = context.starting_grid();
        first.truncate(8);
        first.reverse();
        if let Err(error) = context.set_grid(&first) {
            context.log().warning(error.to_string());
        }
    }
}
```

`set_grid` fails, and the grid stays as it was:

- Outside a race, and in every state but `PRE_START`.
- As soon as one driver is on the track. The game disqualifies whoever isn't on the right place for 5 seconds.
- For a number that isn't on the grid or is in the list twice.

`context.grid()` is something else: the [places on the track](Server-Weather-and-Track#find-places-on-the-track).

## Give a penalty

| Function | What it does |
| --- | --- |
| `give_penalty(number, offence, seconds)` | Adds whole seconds, from 1 to 86,400, to the race time. The players read it with the offence, and `Event::Penalty` tells of it |
| `drop_to_last(number, offence)` | Puts a driver to the last place. It counts only among drivers without a completed lap, so it is for offences at the start. Of several such drivers, the one dropped later is behind |
| `penalties(number)` | The penalties that a driver has got in the race that runs, the oldest first. Empty in other sessions |

**Neither can be taken back.** Both fail outside a race and for a driver who is out of it. They also fail for a driver with five penalties already: the game would disqualify for the sixth, which `disqualify` does openly. `drop_to_last` also fails for a driver who has completed a lap.

```rust
use krp_script_hook_sdk::server::Context;
use krp_script_hook_sdk::{Offence, Result};

/// Five seconds for the first two times, then ten.
fn punish_cut(context: &mut Context, number: i32) -> Result<()> {
    let cuts = context
        .penalties(number)
        .iter()
        .filter(|penalty| penalty.offence == Offence::CUTTING)
        .count();
    let seconds = if cuts < 2 { 5 } else { 10 };
    context.give_penalty(number, Offence::CUTTING, seconds)
}
```

| `Offence` | What for |
| --- | --- |
| `JUMP_START` | A jump start |
| `CUTTING` | Cut the track |
| `TOO_FAST` | Too fast in the rolling start |
| `TOO_SLOW` | Too slow in the rolling start |
| `LEFT_CORRIDOR` | Left the corridor in the rolling start |
| `OVERTAKING` | Overtook in the rolling start |

A `Penalty` has the `offence`, the `lap` it was in, from 1, and the `time` in milliseconds. A time of `0` means that the driver was put to the last place instead.

## Disqualify a driver

`context.disqualify(number)` takes a driver out of the race. The kart is off the track at once. **It can't be undone.** It works only in a race. From other sessions a player can only be [kicked](Server-Players-and-Chat#kick-or-ban-a-player). It fails for somebody who is disqualified already.

`Event::Out` tells when a driver is out, with the reason as a `Disqualification`:

| Value | Meaning |
| --- | --- |
| `JUMP_START` | A jump start. Also what a driver has who was not disqualified |
| `TOO_MANY_OFFENCES` | Too many offences |
| `TOO_FAST` | Too fast in the rolling start |
| `TOO_SLOW` | Too slow in the rolling start |
| `LEFT_CORRIDOR` | Left the corridor in the rolling start |
| `OVERTAKING` | Overtook in the rolling start |
| `RACE_DIRECTOR` | By the race director |

## Read the setup of a driver

`context.setup(number)` gives the setup of a driver's kart, from `Event::SetupChanged` on until the driver leaves. `KartSetup::index(item)` tells which choice is made for a [`SetupItem`](Setups-and-Tyres), counted from `0`.

```rust
use krp_script_hook_sdk::SetupItem;
use krp_script_hook_sdk::server::{Context, Event};

fn log_tyres(context: &Context, event: &Event) {
    if let Event::SetupChanged { number } = event
        && let Some(setup) = context.setup(*number)
        && let Some(index) = setup.index(SetupItem::TYRE_TYPE)
    {
        context
            .log()
            .info(format!("#{number} has tyre type number {index}"));
    }
}
```

- What an index stands for depends on the kart, and only the player's game knows it. A script there can ask with [`Context::setup_choice`](Setups-and-Tyres).
- **It comes from the player's game, so it can be forged** and be any number.
- It has no notes: those are the driver's own.
- `KartSetup::ITEMS` is the number of items, 51. `index` is `None` for an item outside of that.

## Start a session

`context.start_session(kind)` ends the session that runs and starts another one of the event 5 seconds later. While the server waits, the new one starts at once. If you call it again before the new session has begun, the last call counts.

```rust
use krp_script_hook_sdk::server::Context;
use krp_script_hook_sdk::{Result, SessionKind};

fn go_to_qualifying(context: &mut Context) -> Result<()> {
    context.start_session(SessionKind::QUALIFYING)?;
    context.send_chat("The qualifying starts in 5 seconds.")
}
```

- Drivers on the track are back in the pit at once, and have to drive out again.
- It works for practice, qualifying, warmup, prefinal and final, if the event has the session. The length is that in `event_settings`.
- It needs a race event, not a testing day, and at least one driver.
- With `pause_session` in `server.ini`, later sessions than that can't be started.

## Read the programme and the rules

`context.event_settings()` tells what the event has now, as `EventSettings`:

| Field | Meaning |
| --- | --- |
| `name` | The event's name |
| `kind` | An `EventKind`: `RACE`, or `TESTING` for a testing day |
| `is_quick_race` | Has only a qualifying and a final, `quick_race` in `server.ini` |
| `practice`, `qualifying`, `warmup` | Lengths in minutes. `0` means that the event doesn't have the session |
| `prefinal`, `race` | Lengths in laps, `0` as above. Also in laps if `server.ini` gives a share of the usual distance |
| `has_warmup_lap` | A lap to warm up comes before each race |
| `start` | How the races start, `StartKind::STANDING` or `StartKind::ROLLING` |
| `rules` | What players may not do, as `Rules` |

A testing day has no lengths and no start.

The fields of `Rules`, which the players' own games keep to:

| Field | Meaning | In `server.ini` |
| --- | --- | --- |
| `cockpit_only` | Only the view from the seat | `force_cockpit` |
| `no_aids` | No driving aids | `no_aids` |
| `no_tucking` | No tucking in on the straight | `no_tucking` |
| `limited_tyre_sets` | Worn tyres can't be exchanged for fresh ones | `limited_tyre_sets` |

## Start the event again

`context.restart_event(&plan)` starts the event again: on another track, in other weather, or with another name, programme or rules. An `EventPlan` says what is different. What isn't in the plan stays.

> **Warning: a restart can crash the games of the players** who are on the track or watch live. The server refuses it then, but it can't know everything. Read [Restart safely](#restart-safely) before you use it.

```rust
use krp_script_hook_sdk::server::{Context, EventPlan, EventWeather, Rules, StartKind};
use krp_script_hook_sdk::{Conditions, Error, Result};

/// A short wet evening on the same track.
fn start_sprint(context: &mut Context) -> Result<()> {
    let now = context
        .event_settings()
        .ok_or_else(|| Error::new("the server has no event"))?;
    let plan = EventPlan::new()
        .with_name("Rain sprint")
        .with_weather(EventWeather::new(Conditions::RAIN))
        .with_practice(0)
        .with_qualifying(5)
        .with_warmup(0)
        .with_prefinal(0)
        .with_race(6)
        .with_start(StartKind::STANDING)
        .with_rules(Rules {
            no_aids: true,
            ..now.rules
        });
    context.restart_event(&plan)
}
```

What a restart does:

- The results are gone. All players choose their kart again and have to press "Start". Each gets `Event::PlayerLeft` with `LeaveReason::RESTART`, and `Event::PlayerJoined` with the same `PlayerId` later.
- The practice, qualifying or warmup, whichever is first, starts by itself as soon as a driver is there. If the event has only races, it waits for `start_session`.
- What the plan changes stays for later restarts.
- The server stands still for up to 0.4 seconds.
- Weather that a script [holds](Server-Weather-and-Track#change-the-weather) ends.

### The parts of the plan

`EventPlan::new()` is the same event once more. Each function changes one part. The parts are public fields too, all `None` at first.

| Function | Field | What it takes |
| --- | --- | --- |
| `with_track(id, layout)` | `track` | The names of the track's folder and of the layout's, which is empty for the main one |
| `with_weather(weather)` | `weather` | An `EventWeather`, see below |
| `with_name(name)` | `name` | One line with at most 99 bytes, as a [chat text](Server-Players-and-Chat#write-to-the-players) |
| `with_practice(minutes)` | `practice` | 1 to 1,440 minutes, or `0` to leave it out |
| `with_qualifying(minutes)` | `qualifying` | The same |
| `with_warmup(minutes)` | `warmup` | The same |
| `with_prefinal(laps)` | `prefinal` | 1 to 1,000 laps, or `0` to leave it out |
| `with_race(laps)` | `race` | 1 to 1,000 laps for the final, or `0` to leave it out |
| `with_warmup_lap(bool)` | `warmup_lap` | Whether a lap to warm up comes before each race |
| `with_start(kind)` | `start` | A `StartKind` |
| `with_rules(rules)` | `rules` | All `Rules` at once: what isn't set is allowed. To change only one, begin with those of `event_settings` |

- `with_race` changes the event to laps, on every track from then on. A prefinal that neither a plan nor `prefinal_length` in `server.ini` has set gets two thirds of the laps, rounded up.
- Without `race_use_laps` in `server.ini`, the prefinal can't be changed alone, only together with the race.

| `StartKind` | How the races start |
| --- | --- |
| `BY_CATEGORY` | As the category of the karts says, or standing if that says nothing |
| `STANDING` | From the grid |
| `ROLLING` | Behind the leader, from the last lap before the race |

`EventWeather` has only what the settings of a server have. `EventWeather::new(conditions)` gives a usual weather with this sky: 20 °C and dry, a bit colder with clouds, and 14 °C on a wet track in rain, all without wind.

| Field | Range |
| --- | --- |
| `conditions` | `Conditions::CLEAR`, `CLOUDY` or `RAIN` |
| `temperature` | Of the air, -50 to 60 °C |
| `wind_speed` | 0 to 50 metres per second |
| `wind_direction` | In degrees: 0, 45, 90 and so on up to 315 |
| `wetness` | How wet the track is at the start, from `0` to `1` |

To change the weather without a restart, use [`hold_weather`](Server-Weather-and-Track#change-the-weather).

### Restart safely

The restart is refused with an error that says why:

- **Somebody is on the track or may be watching**, `on_track` or `may_watch` of a [`Player`](Server-Players-and-Chat#list-the-players). A spectator always counts as watching.
- **The new track has no file `line.tga` and the current one has.** Of the game's own tracks, only `ring_kartbahn` has none. This never passes, also with nobody connected: whoever was on the current track would crash when joining again. Choose another track, or start the server on this one.
- **The server doesn't have the track**, or the track has a licence (a file `<id>.key`) and isn't the current one. With a licence for another server, the server would end.
- **The event can't have it**: a value outside the ranges above, an event without any session, lengths or a kind of start on a testing day, or other sessions than qualifying and final in a quick race.

So clear the track first:

1. Announce the restart in the chat.
2. Bring the drivers into the pit. `start_session` does that, except on a testing day. In a race, `disqualify` does it for one driver.
3. Who watches can only be asked to stop, or kicked.
4. Wait until nobody drives or watches, and a few seconds longer. After `start_session` restart about 2 seconds later, before the new session begins.

**Don't restart as soon as nobody drives.** The server can't know some things, and these players still crash:

- Who drives out or begins to watch in the very same moment.
- A driver who watches with the free camera right where the pit screen looks from.
- On a track without `line.tga`: a player who joins after being on a track with one elsewhere, such as on another server, and hasn't closed the game since.

This part of a script waits until the track has been empty for 5 seconds:

```rust
use krp_script_hook_sdk::server::{Context, EventPlan};

const EMPTY: f32 = 5.0;

/// A restart that waits for an empty track. Call `frame` in each frame.
struct Restart {
    plan: EventPlan,
    empty_for: f32,
}

impl Restart {
    fn new(context: &mut Context, plan: EventPlan) -> Self {
        let text = "The event changes. Please go to the pit, and don't watch live.";
        if let Err(error) = context.send_chat(text) {
            context.log().warning(error.to_string());
        }
        Self {
            plan,
            empty_for: 0.0,
        }
    }

    /// Returns whether it is done.
    fn frame(&mut self, context: &mut Context) -> bool {
        let is_busy = context
            .players()
            .iter()
            .any(|player| player.on_track || player.may_watch);
        self.empty_for = if is_busy {
            0.0
        } else {
            self.empty_for + context.elapsed()
        };
        if self.empty_for < EMPTY {
            return false;
        }
        self.empty_for = 0.0;
        match context.restart_event(&self.plan) {
            Ok(()) => true,
            Err(error) => {
                context.log().warning(error.to_string());
                false
            }
        }
    }
}
```

With a spectator on the server this waits for ever. The example [`server_track_rotation`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_track_rotation.rs) shows how to ask, wait and then kick.

An [admin](Server-Players-and-Chat#admins) can restart the event from the own game without any of these checks.

## Ask for the track and the tracks of the server

`context.track()` gives the track of the event as a [`TrackInfo`](Reading-the-Game), with its id, layout, name and length. `context.tracks()` lists what the server has installed, each layout for itself:

| Field of `Track` | Meaning |
| --- | --- |
| `id` | The folder's name |
| `layout` | The layout's folder, empty for the main one |
| `name` | The name |

```rust
use krp_script_hook_sdk::server::{Context, EventPlan};
use krp_script_hook_sdk::{Error, Result};

/// A plan for a track whose name has this text in it.
fn plan_for(context: &Context, wanted: &str) -> Result<EventPlan> {
    let wanted = wanted.to_lowercase();
    let track = context
        .tracks()
        .into_iter()
        .find(|track| track.name.to_lowercase().contains(&wanted))
        .ok_or_else(|| Error::new("The server has no such track"))?;
    Ok(EventPlan::new().with_track(&track.id, &track.layout))
}
```

Not every change to one of them is possible, see [Restart safely](#restart-safely).

## See also

- [Weather and track](Server-Weather-and-Track), [Events and karts](Server-Events-and-Karts), [Players and chat](Server-Players-and-Chat)
- [Reading the game](Reading-the-Game) for the fields of `Session` and `TrackInfo`, [Setups and tyres](Setups-and-Tyres) for the items of a setup
- Examples: [`server_sprint_cup`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_sprint_cup.rs) sets a programme, reverses the grid and counts points, [`server_track_rotation`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_track_rotation.rs) changes the track after each final, [`server_marshal`](https://github.com/fynnhaupt/krp-script-hook/blob/main/crates/sdk/examples/server_marshal.rs) gives penalties
- [`server::Context`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/struct.Context.html) and [`EventPlan`](https://docs.rs/krp-script-hook-sdk/latest/krp_script_hook_sdk/server/struct.EventPlan.html) on docs.rs
