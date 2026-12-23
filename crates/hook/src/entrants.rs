//! Spawned karts that take part in the session: the hook enters them on the client's side of the
//! event only, times their laps as the server does, and reports them through the functions that the
//! game has for the server's reports. The recipes are from `docs/research/result-exports.md`,
//! "Karts of scripts in a session".

use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_char, c_int};

use krp_script_hook_host::penalties;
use krp_script_hook_host::results::{
    CLIENT, Current, ENTRIES, ENTRY_COUNT, ENTRY_SIZE, MOST_KARTS, SERVER,
};
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{
    Disqualification, DriverState, EventKind, KartState, Offence, SessionKind, SessionState, Vec3,
};

use crate::timing::{LapDone, Lines, Report, Rules, Sample, Timer};
use crate::vehicle::Refusal;
use crate::{ansi, game, karts, setup, state};

// Functions of the game
const ADD_ENTRY: usize = 0x1412E0;
const ADD_TO_SESSION: usize = 0x1487D0;
const FREE_RESULT: usize = 0x14D100;
const SORT_BY_TIME: usize = 0x14C590;
const SORT_RACE: usize = 0x14C800;
const MOVE_ENTRY: usize = 0x142C20;
const TELL_PLUGINS_ADDED: usize = 0x164B80;
const TELL_PLUGINS_REMOVED: usize = 0x164BB0;
/// What the client does with the reports of its server.
const LAP_STARTED: usize = 0x85C80;
const LAP: usize = 0x85DB0;
const SPLIT: usize = 0x86300;
const SPEED: usize = 0x864D0;
const COMMUNICATION: usize = 0x86580;

/// In an entry of the event
const ENTRY_NUMBER: usize = 0xC4;
/// In a record: how long a timed session takes and how long the race took, in milliseconds.
const LENGTH: usize = 0x2828;
const RACE_TIME: usize = 0x281C;
/// In a record: how many drivers were put to the last place.
const DROPPED: usize = 0x2818;
/// The setting `[export] auto`: the game writes every result into a file.
const AUTO_EXPORT: usize = 0x66E0A0;

/// How long a step of the server takes, in seconds.
const TICK: f32 = 0.03;

const LONGEST_NAME: usize = 31;

/// Which entrant it is. A script may give the kart or the number to another one at any time, but
/// the id is never used again.
#[derive(Clone, Copy, PartialEq)]
struct Who {
    id: u64,
    /// Its number as a spawned kart
    kart: i32,
    race_number: i32,
}

struct Entrant {
    script: ScriptId,
    who: Who,
    /// The session that it takes part in, and its group
    session: (i32, i32),
    timer: Timer,
    has_begun: bool,
    /// It has finished the race, and no lap counts any more
    is_done: bool,
}

thread_local! {
    static ENTRANTS: RefCell<Vec<Entrant>> = const { RefCell::new(vec![]) };
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
    /// A kart of a script takes or took part in the session
    static TOOK_PART: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    /// The state and time of the session at the last look
    static LAST: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    /// The player's setting, while the game must not write a result
    static EXPORT: Cell<Option<i32>> = const { Cell::new(None) };
}

fn has_entrant(fits: impl Fn(Who) -> bool) -> bool {
    ENTRANTS.with_borrow(|entrants| entrants.iter().any(|entrant| fits(entrant.who)))
}

/// The session of the player who is alone, on the client's and the server's side.
fn sessions() -> Option<(Current, Current)> {
    if !state::is_alone() {
        return None;
    }
    let client = state::current()?;
    // SAFETY: the player is alone, so the server runs in this game.
    let server = unsafe { SERVER.current() }?;
    let is_same = |now: Current| (now.session, now.group) == (client.session, client.group);
    (is_same(server) && server.is_in_use).then_some((client, server))
}

fn check_name(name: &str) -> Result<CString, String> {
    let name = ansi::encode(name.trim());
    match name.as_bytes().len() {
        0 => Err("a driver needs a name".into()),
        1..=LONGEST_NAME => Ok(name),
        _ => Err(format!(
            "the name of a driver has at most {LONGEST_NAME} characters"
        )),
    }
}

/// Checks what the game doesn't when a driver enters.
fn check_entry(
    race_number: i32,
    is_taken: bool,
    drivers: usize,
    event: EventKind,
    (kind, _, step): (SessionKind, i32, SessionState),
) -> Result<(), String> {
    if !(1..=999).contains(&race_number) {
        Err(format!("{race_number} is not from 1 to 999"))
    } else if ![EventKind::TESTING, EventKind::RACE].contains(&event)
        || kind == SessionKind::WAITING
    {
        Err("no session runs that a kart can take part in".into())
    } else if [SessionState::OVER, SessionState::COMPLETED].contains(&step) {
        Err("the session is over".into())
    } else if is_taken {
        Err(format!("{race_number} is another driver's"))
    } else if drivers >= MOST_KARTS as usize {
        Err("the session is full".into())
    } else {
        Ok(())
    }
}

/// Calls a function of the game with these types. All of them answer a number.
macro_rules! call {
    ($rva:expr, $($argument:expr => $kind:ty),*) => {{
        let function: unsafe extern "C" fn($($kind),*) -> c_int =
            std::mem::transmute(game::base() + $rva);
        function($($argument),*)
    }};
}

pub fn enter(script: ScriptId, kart: i32, name: &str, race_number: i32) -> Result<(), Refusal> {
    let name = check_name(name)?;
    if !karts::is_own(script, kart) {
        return Err("the kart is gone".into());
    }
    let (client, _) =
        sessions().ok_or("a kart can be entered only while the player is alone in a session")?;
    // SAFETY: a session runs.
    let event = unsafe { CLIENT.event_kind() };
    let drivers = state::drivers();
    let is_taken = drivers.iter().any(|driver| driver.number == race_number)
        || state::slot(race_number).is_some()
        || client.has(race_number);
    let count = drivers.len().max(client.count());
    check_entry(race_number, is_taken, count, event, client.step())?;
    if has_entrant(|who| who.kart == kart) {
        return Err("the kart takes part already".into());
    }
    let texts = karts::texts(kart).ok_or("the kart is gone")?;
    let info = setup::kart_info(kart).unwrap_or_default();
    let is_race = client.kind().is_race();
    // SAFETY: the game does the same for a driver whom the server reports. The texts fit into the
    // entry, and there is room for one more in the event and the session.
    unsafe {
        let [kart, short, category] =
            [&texts.name, &texts.short, &texts.category].map(|text| text.as_ptr());
        call!(ADD_ENTRY, race_number => c_int, name.as_ptr() => *const c_char, kart => *const c_char,
            short => *const c_char, category => *const c_char, 0 => c_int);
        call!(ADD_TO_SESSION, client.session => c_int, client.group => c_int,
            race_number => c_int);
        if is_race {
            // The game takes the place of those without a lap from there
            let mut grid = client.grid();
            grid[client.count() - 1] = race_number;
            client.set_grid(grid);
        }
    }
    let session = (client.session, client.group);
    TOOK_PART.set(Some(session));
    let id = NEXT_ID.replace(NEXT_ID.get() + 1);
    ENTRANTS.with_borrow_mut(|entrants| {
        entrants.push(Entrant {
            script,
            who: Who {
                id,
                kart,
                race_number,
            },
            session,
            timer: Timer::default(),
            has_begun: false,
            is_done: false,
        });
    });
    // SAFETY: the session has the driver now.
    unsafe { sort(is_race, client.session, client.group) };
    let data = added(race_number, &name, &texts, info.gears, info.max_rpm);
    // SAFETY: the function passes the data on to the plugins.
    unsafe {
        call!(TELL_PLUGINS_ADDED, data.as_ptr() => *const u8, data.len() as c_int => c_int);
    }
    Ok(())
}

/// What plugins are told of a new driver.
fn added(
    race_number: i32,
    name: &CString,
    texts: &karts::Texts,
    gears: i32,
    max_rpm: f32,
) -> [u8; 0x1A0] {
    let mut data = [0; 0x1A0];
    data[..4].copy_from_slice(&race_number.to_le_bytes());
    let places = [
        (0x4, name),
        (0x68, &texts.name),
        (0xCC, &texts.short),
        (0x130, &texts.category),
    ];
    for (place, text) in places {
        // They are all shorter than their room of 100 bytes
        let text = text.as_bytes();
        data[place..place + text.len()].copy_from_slice(text);
    }
    data[0x198..0x19C].copy_from_slice(&gears.to_le_bytes());
    data[0x19C..].copy_from_slice(&(max_rpm as i32).to_le_bytes());
    data
}

/// # Safety
/// The client's event must have this session.
unsafe fn sort(is_race: bool, session: i32, group: i32) {
    let sort = if is_race { SORT_RACE } else { SORT_BY_TIME };
    // SAFETY: the function has these arguments; the rest is guaranteed by the caller.
    unsafe {
        call!(sort, game::base() + CLIENT.event => usize, session => c_int, group => c_int);
    }
}

/// Takes a driver out of the client's event. The game's own function crashes if a session that has
/// begun lacks the driver.
fn erase(race_number: i32) {
    if !state::has_sessions() {
        return;
    }
    // SAFETY: an event is open, and each session has the driver. The list of entries is static
    // data, and moved within its length.
    unsafe {
        for (session, group) in CLIENT.sessions_with(race_number) {
            let event = game::base() + CLIENT.event;
            call!(FREE_RESULT, event => usize, race_number => c_int, session => c_int,
                group => c_int);
        }
        if let Some(now) = CLIENT.current()
            && now.kind().is_race()
        {
            now.set_grid(without(now.grid(), race_number));
        }
        let count_place = CLIENT.event + ENTRY_COUNT;
        let count = game::read::<i32>(count_place).clamp(0, MOST_KARTS) as usize;
        let entry = |index: usize| CLIENT.event + ENTRIES + ENTRY_SIZE * index;
        let mut places = 0..count;
        if let Some(index) =
            places.find(|index| game::read::<i32>(entry(*index) + ENTRY_NUMBER) == race_number)
        {
            for next in index + 1..count {
                game::write(entry(next - 1), game::read::<[u8; ENTRY_SIZE]>(entry(next)));
            }
            game::write(entry(count - 1), [0_u8; ENTRY_SIZE]);
            game::write(count_place, count as i32 - 1);
        }
        if let Some(now) = CLIENT.current()
            && now.is_in_use
            && now.kind() != SessionKind::WAITING
        {
            sort(now.kind().is_race(), now.session, now.group);
        }
        call!(TELL_PLUGINS_REMOVED, &raw const race_number => *const i32, 4 => c_int);
    }
}

/// The list without a number, and with those behind it one place further ahead.
fn without<const N: usize>(mut numbers: [i32; N], number: i32) -> [i32; N] {
    if let Some(place) = numbers.iter().position(|other| *other == number) {
        numbers.copy_within(place + 1.., place);
        numbers[N - 1] = 0;
    }
    numbers
}

/// Takes the karts that fit out of the session.
fn remove_all(mut fits: impl FnMut(&Entrant) -> bool) {
    let gone: Vec<_> = ENTRANTS.with_borrow_mut(|entrants| {
        entrants
            .extract_if(.., |entrant| fits(entrant))
            .map(|entrant| entrant.who.race_number)
            .collect()
    });
    if gone.is_empty() {
        return;
    }
    gone.into_iter().for_each(erase);
    take_back_win();
}

/// Lets the race go on if whoever has won it is gone. Otherwise the player would finish at the next
/// crossing of the line, without a winner in the standings.
fn take_back_win() {
    let Some((client, server)) = sessions() else {
        return;
    };
    let (kind, _, step) = server.step();
    if !kind.is_race() || step != SessionState::RUNNING {
        return;
    }
    let is_won = client.leader_has_finished() || server.leader_has_finished();
    let has_finisher = [client, server].iter().any(|side| {
        let mut numbers = side.numbers().into_iter();
        numbers.any(|number| side.has_finished(number))
    });
    if is_won && !has_finisher {
        // SAFETY: it is a race.
        unsafe {
            client.forget_leader();
            server.forget_leader();
        }
    }
}

pub fn leave(script: ScriptId, kart: i32) {
    remove_all(|entrant| (entrant.script, entrant.who.kart) == (script, kart));
}

/// Before the karts of a stopped script are freed.
pub fn remove(script: ScriptId) {
    remove_all(|entrant| entrant.script == script);
}

/// Before the event becomes another one: its sessions are kept elsewhere then.
pub fn clear() {
    remove_all(|_| true);
    TOOK_PART.set(None);
}

/// The event closes, and the game frees what it has of it.
pub fn close() {
    clear();
    release_export();
}

/// Takes out who isn't in the session any more, because it is another one. Before scripts are told
/// of that, so that they can enter their karts again.
pub fn tidy() {
    release_export();
    if TOOK_PART.get().is_none() {
        return;
    }
    if state::current().map(|now| (now.session, now.group)) != TOOK_PART.get() {
        TOOK_PART.set(None);
    }
    let now = sessions().map(|(client, _)| client);
    remove_all(|entrant| {
        !now.is_some_and(|now| {
            (now.session, now.group) == entrant.session && now.has(entrant.who.race_number)
        })
    });
}

/// The game is about to write the results into a file if the player wants that. With karts that
/// scripts made they are no real ones, also if the karts have left.
pub fn hold_export() {
    if EXPORT.get().is_none() && TOOK_PART.get().is_some() {
        // SAFETY: static data; karts take part only in a hooked game.
        unsafe {
            EXPORT.set(Some(game::read(AUTO_EXPORT)));
            game::write(AUTO_EXPORT, 0_i32);
        }
    }
}

fn release_export() {
    if let Some(value) = EXPORT.take() {
        // SAFETY: static data.
        unsafe { game::write(AUTO_EXPORT, value) };
    }
}

/// What the clock of a session says for timing, in seconds. Nothing while no lap counts.
fn clock(kind: SessionKind, step: SessionState, time: i32, race_time: i32) -> Option<f32> {
    let time = match step {
        SessionState::NONE if kind == SessionKind::TESTING => time,
        SessionState::RUNNING => time,
        // Whoever is behind the winner finishes the lap
        SessionState::OVER if kind.is_race() => race_time.saturating_add(time),
        _ => return None,
    };
    let time = time as f32 / 1000.0;
    // In a race the server moves the clock on before it looks at the karts, elsewhere afterwards
    Some(if kind.is_race() { time + TICK } else { time })
}

/// When the race began for a kart, by the first look at it. The green light comes within a step.
fn green(clock: f32) -> f32 {
    let time = clock - TICK;
    if time < TICK { time } else { 0.0 }
}

/// Moves the entries to where the karts are, and times them. Once per step of the server, which
/// has the clock.
pub fn frame() {
    if ENTRANTS.with_borrow(Vec::is_empty) {
        return;
    }
    tidy();
    let Some((client, server)) = sessions() else {
        return;
    };
    let (kind, _, step) = server.step();
    let now = (server.state, server.time_in_state());
    if LAST.replace(now) == now {
        return;
    }
    // SAFETY: the record of a session has these.
    let (length, race_time) = unsafe {
        (
            server.read_record::<i32>(LENGTH),
            server.read_record::<i32>(RACE_TIME),
        )
    };
    let rules = if kind.is_race() {
        Rules::Race
    } else {
        let has_length = kind != SessionKind::TESTING && length > 0;
        Rules::Timed(has_length.then_some(length as f32 / 1000.0))
    };
    let clock = clock(kind, step, now.1, race_time);
    // SAFETY: a session runs, which only an open event has.
    let lines = unsafe { Lines::new(SERVER.lines(), SERVER.checkpoint_lines()) };
    let entered: Vec<_> =
        ENTRANTS.with_borrow(|entrants| entrants.iter().map(|entrant| entrant.who).collect());
    // The game's functions call scripts, which may take karts out: nothing stays borrowed
    for who in entered {
        if !has_entrant(|other| other == who) {
            continue;
        }
        let state = state::kart_state(who.kart);
        move_entry(who.race_number, state.as_ref());
        for report in advance(&client, who, state.as_ref(), clock, rules, &lines) {
            if has_entrant(|other| other == who) {
                tell(who, report, step);
            }
        }
    }
}

fn front_axle(state: &KartState) -> Vec3 {
    let [left, right, ..] = state.wheels.map(|wheel| wheel.pose.position);
    (left + right) * 0.5
}

fn speed(state: &KartState) -> f32 {
    state.velocity.x.hypot(state.velocity.z)
}

/// What the kart has done since the last step.
fn advance(
    client: &Current,
    who: Who,
    state: Option<&KartState>,
    clock: Option<f32>,
    rules: Rules,
    lines: &Lines,
) -> Vec<Report> {
    let is_racing =
        rules != Rules::Race || client.driver_state(who.race_number).0 == DriverState::RACING;
    ENTRANTS.with_borrow_mut(|entrants| {
        let Some(entrant) = entrants.iter_mut().find(|entrant| entrant.who == who) else {
            return vec![];
        };
        let mut reports = vec![];
        let Some(time) = clock.filter(|_| is_racing && !entrant.is_done) else {
            entrant.timer.interrupt();
            return reports;
        };
        if rules == Rules::Race && !entrant.has_begun {
            entrant.has_begun = true;
            let start = green(time);
            entrant.timer.begin(start);
            reports.push(Report::Started(start));
        }
        let Some(state) = state else {
            entrant.timer.interrupt();
            return reports;
        };
        let sample = Sample {
            time,
            position: front_axle(state),
            speed: speed(state),
        };
        reports.extend(entrant.timer.advance(lines, rules, sample));
        reports
    })
}

/// Tells the game where a kart is, as it does itself for the karts of players.
fn move_entry(race_number: i32, state: Option<&KartState>) {
    const ON_TRACK: c_int = 0;
    const IN_PIT: c_int = 1;
    let mut corners = [[0.0_f32; 3]; 4];
    let mut direction = [0.0_f32; 3];
    let mut kind = IN_PIT;
    let mut fast = 0.0;
    if let Some(state) = state {
        let row = |point: Vec3| [point.x, point.y, point.z];
        corners = state.wheels.map(|wheel| row(wheel.pose.position));
        direction = row(state.pose.forward);
        fast = speed(state);
        kind = ON_TRACK;
    }
    // SAFETY: the function reads the places and changes the entry with this number.
    unsafe {
        call!(MOVE_ENTRY, race_number => c_int, kind => c_int,
            corners.as_ptr().cast() => *const f32, direction.as_ptr() => *const f32,
            fast => f32, 0 => c_int);
    }
}

/// Gives the game a report as if it came from the server. The game tells its plugins of it, and so
/// the scripts.
fn tell(who: Who, report: Report, step: SessionState) {
    let Some((client, server)) = sessions() else {
        return;
    };
    let head = [who.race_number, client.session, client.group];
    let running_lap = client.laps(who.race_number).len() as i32;
    match report {
        Report::Started(time) => {
            let data = message(&head, &[time.to_bits() as i32]);
            // SAFETY: the functions read as many numbers as they get here.
            unsafe { call!(LAP_STARTED, data.as_ptr() => *const i32) };
        }
        Report::Split { index, time } => {
            let data = message(&head, &[running_lap, index, time.to_bits() as i32]);
            // SAFETY: as above.
            unsafe { call!(SPLIT, data.as_ptr() => *const i32) };
        }
        Report::Speed(speed) => {
            let data = message(&head, &[running_lap, speed.to_bits() as i32]);
            // SAFETY: as above.
            unsafe { call!(SPEED, data.as_ptr() => *const i32) };
        }
        Report::Lap(lap) => tell_lap(client, server, who, lap, step),
    }
}

fn message(head: &[i32], rest: &[i32]) -> Vec<i32> {
    [head, rest].concat()
}

/// Whether a lap still counts. After the winner everybody may finish the lap, but the race can also
/// be over without one, when the player is out.
fn takes_lap(is_race: bool, step: SessionState, is_won: bool) -> bool {
    !is_race || step != SessionState::OVER || is_won
}

fn finish(who: Who) {
    ENTRANTS.with_borrow_mut(|entrants| {
        if let Some(entrant) = entrants.iter_mut().find(|entrant| entrant.who == who) {
            entrant.is_done = true;
        }
    });
}

fn tell_lap(client: Current, server: Current, who: Who, lap: LapDone, step: SessionState) {
    /// In a race, for a lap with a missed checkpoint
    const INVALID: i32 = 1;
    let number = who.race_number;
    let is_race = client.kind().is_race();
    let is_won = client.leader_has_finished() || server.leader_has_finished();
    if !takes_lap(is_race, step, is_won) {
        finish(who);
        return;
    }
    if lap.penalty > 0.0 {
        let penalty = Penalty::Time(lap.penalty.ceil() as i32);
        penalize(client, number, Offence::CUTTING, penalty);
        // It may have been the last one, or a script has taken the kart out
        if !has_entrant(|other| other == who)
            || client.driver_state(number).0 != DriverState::RACING
        {
            return;
        }
    }
    let is_late = is_race && step == SessionState::OVER;
    if is_late {
        // SAFETY: the server doesn't have this driver.
        unsafe { client.unfinish(number) };
    }
    let data = message(
        &[number, client.session, client.group],
        &[
            if lap.penalty > 0.0 { INVALID } else { 0 },
            lap.end.to_bits() as i32,
            lap.time.to_bits() as i32,
            lap.splits[0].to_bits() as i32,
            lap.splits[1].to_bits() as i32,
            lap.speed.to_bits() as i32,
            client.laps(number).len() as i32 + 1,
        ],
    );
    // SAFETY: the function reads ten numbers.
    unsafe { call!(LAP, data.as_ptr() => *const i32) };
    if !has_entrant(|other| other == who) {
        // A script has taken the kart out, maybe before the game noted the winner
        take_back_win();
        return;
    }
    // A script may have ended the session
    let Some((client, server)) = sessions().filter(|(now, _)| {
        (now.session, now.group) == (client.session, client.group) && now.has(number)
    }) else {
        return;
    };
    if !is_race || !(is_late || client.has_finished(number)) {
        return;
    }
    finish(who);
    if client.leader_has_finished() && !server.leader_has_finished() {
        // The race is won: the server lets the player finish the lap, and waits no longer than for
        // anybody else
        // SAFETY: it is a race.
        unsafe { server.finish_leader() };
    }
}

#[derive(Clone, Copy)]
enum Penalty {
    /// In seconds
    Time(i32),
    LastPlace,
}

/// Gives one of the scripts' karts a penalty. As with the game's own, the sixth disqualifies.
fn penalize(client: Current, number: i32, offence: Offence, penalty: Penalty) {
    const STATE: i32 = 1;
    const PENALTY: i32 = 2;
    let index = client.penalty_count(number);
    let mut data = [0_i32; 11];
    data[1..4].copy_from_slice(&[number, client.session, client.group]);
    if index >= penalties::MOST {
        data[0] = STATE;
        data[4] = DriverState::DISQUALIFIED.0;
        data[5] = Disqualification::TOO_MANY_OFFENCES.0;
    } else {
        let (kind, value) = match penalty {
            Penalty::Time(seconds) => (0, seconds),
            Penalty::LastPlace => (1, next_dropped()),
        };
        data[0] = PENALTY;
        data[6..].copy_from_slice(&[
            index,
            offence.0,
            client.laps(number).len() as i32,
            kind,
            value,
        ]);
    }
    // SAFETY: the function reads eleven numbers, and there is room for the penalty.
    unsafe { call!(COMMUNICATION, data.as_ptr() => *const i32) };
}

/// The server counts who was put to the last place, so that each comes behind the one before.
fn next_dropped() -> i32 {
    // SAFETY: the player is alone, and the record of a session has the number.
    unsafe {
        SERVER.current().map_or(1, |server| {
            let count = server.read_record::<i32>(DROPPED) + 1;
            server.write_record(DROPPED, count);
            count
        })
    }
}

/// The race that runs with the player alone, and whether this driver, who can get a penalty, is a
/// script's.
fn check_penalty(number: i32, offence: Offence) -> Result<(Current, bool), String> {
    let (client, server) =
        sessions().ok_or("a penalty can be given only while the player is alone in a race")?;
    let (kind, _, step) = client.step();
    if !kind.is_race() {
        return Err("only a race has penalties".into());
    }
    if [SessionState::OVER, SessionState::COMPLETED].contains(&step) {
        return Err("the race is over".into());
    }
    let is_entered = has_entrant(|who| who.race_number == number);
    let side = if is_entered { client } else { server };
    if !side.has(number) {
        return Err(format!("no driver with the number {number} is in the race"));
    }
    if side.has_finished(number) {
        return Err("this driver has finished".into());
    }
    penalties::check(
        side.driver_state(number).0,
        side.penalty_count(number),
        offence,
    )?;
    Ok((client, is_entered))
}

pub fn give_penalty(number: i32, offence: Offence, seconds: u32) -> Result<(), Refusal> {
    penalties::check_seconds(seconds)?;
    let (client, is_entered) = check_penalty(number, offence)?;
    if is_entered {
        penalize(client, number, offence, Penalty::Time(seconds as i32));
        return Ok(());
    }
    // SAFETY: the server runs here and has this driver in a race.
    Ok(unsafe { penalties::give(number, offence, seconds) }?)
}

pub fn drop_to_last(number: i32, offence: Offence) -> Result<(), Refusal> {
    let (client, is_entered) = check_penalty(number, offence)?;
    penalties::check_laps(client.laps(number).len() as i32)?;
    if is_entered {
        penalize(client, number, offence, Penalty::LastPlace);
        return Ok(());
    }
    // SAFETY: as above.
    Ok(unsafe { penalties::drop_to_last(number, offence) }?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_fits_into_the_game() {
        assert_eq!(check_name(" Zo\u{eb} ").unwrap().as_bytes(), b"Zo\xEB");
        assert!(check_name(&"x".repeat(31)).is_ok());
        for wrong in ["", "  ", &"x".repeat(32)] {
            assert!(check_name(wrong).is_err());
        }
    }

    #[test]
    fn whoever_leaves_the_grid_makes_room() {
        assert_eq!(without([4, 7, 9, 0], 7), [4, 9, 0, 0]);
        assert_eq!(without([4, 7, 9, 0], 5), [4, 7, 9, 0]);
        assert_eq!(without([4, 7], 7), [4, 0]);
    }

    #[test]
    fn laps_count_while_the_session_runs_and_after_the_winner() {
        let race = |step| clock(SessionKind::FINAL, step, 2000, 60_000);
        assert_eq!(race(SessionState::RUNNING), Some(2.03));
        assert_eq!(race(SessionState::OVER), Some(62.03));
        assert_eq!(race(SessionState::LIGHTS), None);
        let testing = clock(SessionKind::TESTING, SessionState::NONE, 2000, 0);
        assert_eq!(testing, Some(2.0));
        let qualifying = |step| clock(SessionKind::QUALIFYING, step, 2000, 0);
        assert_eq!(qualifying(SessionState::RUNNING), Some(2.0));
        assert_eq!(qualifying(SessionState::OVER), None);
    }

    #[test]
    fn a_race_begins_with_the_green_light() {
        assert!((green(0.018 + TICK) - 0.018).abs() < 1e-6);
        // For whoever enters later
        assert_eq!(green(20.0), 0.0);
    }

    #[test]
    fn only_a_free_number_enters_a_session_that_runs() {
        let running = (SessionKind::FINAL, 0, SessionState::RUNNING);
        let check = |number, is_taken, drivers, event, step| {
            check_entry(number, is_taken, drivers, event, step).map_err(|error| error.to_string())
        };
        let fine = |number| check(number, false, 49, EventKind::RACE, running);
        assert!(fine(1).is_ok() && fine(999).is_ok());
        assert!(fine(0).is_err() && fine(1000).is_err());
        let error = check(7, true, 2, EventKind::RACE, running).unwrap_err();
        assert!(error.contains("another driver's"), "{error}");
        let error = check(7, false, 50, EventKind::RACE, running).unwrap_err();
        assert!(error.contains("full"), "{error}");
        for (event, step) in [
            (EventKind::CHALLENGE, running),
            (
                EventKind::RACE,
                (SessionKind::WAITING, 0, SessionState::NONE),
            ),
            (EventKind::RACE, (SessionKind::FINAL, 0, SessionState::OVER)),
            (
                EventKind::RACE,
                (SessionKind::QUALIFYING, 0, SessionState::COMPLETED),
            ),
        ] {
            assert!(check(7, false, 2, event, step).is_err());
        }
    }

    #[test]
    fn after_a_race_without_a_winner_no_lap_counts() {
        assert!(takes_lap(true, SessionState::RUNNING, false));
        assert!(takes_lap(true, SessionState::OVER, true));
        assert!(!takes_lap(true, SessionState::OVER, false));
        assert!(takes_lap(false, SessionState::OVER, false));
    }

    #[test]
    fn plugins_are_told_of_a_driver_in_their_layout() {
        let texts = karts::Texts {
            name: c"Long name".into(),
            short: c"Short".into(),
            category: c"KZ".into(),
        };
        let data = added(7, &c"Zoe".into(), &texts, 6, 14_000.0);
        assert_eq!((data[0], &data[4..8]), (7, &b"Zoe\0"[..]));
        assert_eq!(
            (&data[0x68..0x6C], &data[0xCC..0xCF]),
            (&b"Long"[..], &b"Sho"[..])
        );
        assert_eq!((&data[0x130..0x133], data[0x198]), (&b"KZ\0"[..], 6));
        assert_eq!(data[0x19C..], 14_000_i32.to_le_bytes());
    }

    #[test]
    fn without_the_game_nobody_takes_part() {
        assert!(enter(1, -1, "Zoe", 7).is_err());
        assert!(give_penalty(7, Offence::CUTTING, 5).is_err());
        assert!(drop_to_last(7, Offence::CUTTING).is_err());
        frame();
        close();
    }
}
