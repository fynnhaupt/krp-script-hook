//! Spawned karts that take part in the session: the hook enters them on the client's side of the
//! event only, times their laps as the server does, and reports them through the functions that the
//! game has for the server's reports. The recipes are from `docs/research/result-exports.md`,
//! "Karts of scripts in a session".

use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_char, c_int};

use krp_script_hook_host::penalties;
use krp_script_hook_host::results::{CLIENT, Current, MOST_KARTS, SERVER};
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

/// In the client's event: its entries, one for each driver.
const ENTRY_COUNT: usize = CLIENT.event + 0x2874;
const ENTRIES: usize = CLIENT.event + 0x2878;
const ENTRY_SIZE: usize = 576;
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

struct Entrant {
    script: ScriptId,
    /// Its number as a spawned kart
    kart: i32,
    /// Its race number
    number: i32,
    /// The session that it takes part in, and its group
    session: (i32, i32),
    timer: Timer,
    has_begun: bool,
    /// It has finished the race, and no lap counts any more
    is_done: bool,
}

thread_local! {
    static ENTRANTS: RefCell<Vec<Entrant>> = const { RefCell::new(vec![]) };
    /// The state and time of the session at the last look
    static LAST: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    /// The player's setting, while the game must not write a result
    static EXPORT: Cell<Option<i32>> = const { Cell::new(None) };
}

fn race_number(kart: i32) -> Option<i32> {
    ENTRANTS.with_borrow(|entrants| {
        let entrant = entrants.iter().find(|entrant| entrant.kart == kart)?;
        Some(entrant.number)
    })
}

fn is_entered(number: i32) -> bool {
    ENTRANTS.with_borrow(|entrants| entrants.iter().any(|entrant| entrant.number == number))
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

/// Calls a function of the game with these types. All of them answer a number.
macro_rules! call {
    ($rva:expr, $($argument:expr => $kind:ty),*) => {{
        let function: unsafe extern "C" fn($($kind),*) -> c_int =
            std::mem::transmute(game::base() + $rva);
        function($($argument),*)
    }};
}

pub fn enter(script: ScriptId, kart: i32, name: &str, number: i32) -> Result<(), Refusal> {
    let name = check_name(name)?;
    if !(1..=999).contains(&number) {
        return Err(Refusal::Failed(format!("{number} is not from 1 to 999")));
    }
    if !karts::is_own(script, kart) {
        return Err("the kart is gone".into());
    }
    let (client, _) =
        sessions().ok_or("a kart can be entered only while the player is alone in a session")?;
    let (kind, _, step) = client.step();
    // SAFETY: a session runs.
    let event = unsafe { CLIENT.event_kind() };
    if ![EventKind::TESTING, EventKind::RACE].contains(&event) || kind == SessionKind::WAITING {
        return Err("no session runs that a kart can take part in".into());
    }
    if [SessionState::OVER, SessionState::COMPLETED].contains(&step) {
        return Err("the session is over".into());
    }
    if race_number(kart).is_some() {
        return Err("the kart takes part already".into());
    }
    let drivers = state::drivers();
    if drivers.iter().any(|driver| driver.number == number)
        || state::slot(number).is_some()
        || client.has(number)
    {
        return Err(Refusal::Failed(format!("{number} is another driver's")));
    }
    // The game checks neither
    if drivers.len() >= MOST_KARTS as usize || client.count() >= MOST_KARTS as usize {
        return Err("the session is full".into());
    }
    let texts = karts::texts(kart).ok_or("the kart is gone")?;
    let info = setup::kart_info(kart).unwrap_or_default();
    // SAFETY: the game does the same for a driver whom the server reports. The texts fit into the
    // entry, and there is room for one more in the event and the session.
    unsafe {
        let [kart, short, category] =
            [&texts.name, &texts.short, &texts.category].map(|text| text.as_ptr());
        call!(ADD_ENTRY, number => c_int, name.as_ptr() => *const c_char, kart => *const c_char,
            short => *const c_char, category => *const c_char, 0 => c_int);
        call!(ADD_TO_SESSION, client.session => c_int, client.group => c_int, number => c_int);
        if kind.is_race() {
            // The game takes the place of those without a lap from there
            let mut grid = client.grid();
            grid[client.count() - 1] = number;
            client.set_grid(grid);
        }
    }
    ENTRANTS.with_borrow_mut(|entrants| {
        entrants.push(Entrant {
            script,
            kart,
            number,
            session: (client.session, client.group),
            timer: Timer::default(),
            has_begun: false,
            is_done: false,
        });
    });
    // SAFETY: the session has the driver now.
    unsafe { sort(kind.is_race(), client.session, client.group) };
    let data = added(number, &name, &texts, info.gears, info.max_rpm);
    // SAFETY: the function passes the data on to the plugins.
    unsafe {
        call!(TELL_PLUGINS_ADDED, data.as_ptr() => *const u8, data.len() as c_int => c_int);
    }
    Ok(())
}

/// What plugins are told of a new driver.
fn added(
    number: i32,
    name: &CString,
    texts: &karts::Texts,
    gears: i32,
    max_rpm: f32,
) -> [u8; 0x1A0] {
    let mut data = [0; 0x1A0];
    data[..4].copy_from_slice(&number.to_le_bytes());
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
fn erase(number: i32) {
    if !state::has_sessions() {
        return;
    }
    // SAFETY: an event is open, and each session has the driver. The list of entries is static
    // data, and moved within its length.
    unsafe {
        for (session, group) in CLIENT.sessions_with(number) {
            let event = game::base() + CLIENT.event;
            call!(FREE_RESULT, event => usize, number => c_int, session => c_int, group => c_int);
        }
        if let Some(now) = CLIENT.current()
            && now.kind().is_race()
        {
            now.set_grid(without(now.grid(), number));
        }
        let count = game::read::<i32>(ENTRY_COUNT).clamp(0, MOST_KARTS) as usize;
        let entry = |index: usize| ENTRIES + ENTRY_SIZE * index;
        let mut places = 0..count;
        if let Some(index) =
            places.find(|index| game::read::<i32>(entry(*index) + ENTRY_NUMBER) == number)
        {
            for next in index + 1..count {
                game::write(entry(next - 1), game::read::<[u8; ENTRY_SIZE]>(entry(next)));
            }
            game::write(entry(count - 1), [0_u8; ENTRY_SIZE]);
            game::write(ENTRY_COUNT, count as i32 - 1);
        }
        if let Some(now) = CLIENT.current()
            && now.is_in_use
            && now.kind() != SessionKind::WAITING
        {
            sort(now.kind().is_race(), now.session, now.group);
        }
        call!(TELL_PLUGINS_REMOVED, &raw const number => *const i32, 4 => c_int);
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
            .map(|entrant| entrant.number)
            .collect()
    });
    gone.into_iter().for_each(erase);
}

pub fn leave(script: ScriptId, kart: i32) {
    remove_all(|entrant| (entrant.script, entrant.kart) == (script, kart));
}

/// Before the karts of a stopped script are freed.
pub fn remove(script: ScriptId) {
    remove_all(|entrant| entrant.script == script);
}

/// Before the event becomes another one: its sessions are kept elsewhere then.
pub fn clear() {
    remove_all(|_| true);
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
    if ENTRANTS.with_borrow(Vec::is_empty) {
        return;
    }
    let now = sessions().map(|(client, _)| client);
    remove_all(|entrant| {
        !now.is_some_and(|now| {
            (now.session, now.group) == entrant.session && now.has(entrant.number)
        })
    });
}

/// The game is about to write the results into a file if the player wants that. With karts that
/// scripts made they are no real ones.
pub fn hold_export() {
    if EXPORT.get().is_none() && !ENTRANTS.with_borrow(Vec::is_empty) {
        // SAFETY: static data; there are entrants only in a hooked game.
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

/// What the clock of a session says for timing, in seconds, and how laps count. Nothing while they
/// don't.
fn clock(kind: SessionKind, step: SessionState, time: i32, race_time: i32) -> Option<f32> {
    let time = match step {
        SessionState::NONE if kind == SessionKind::TESTING => time,
        SessionState::RUNNING => time,
        // Whoever is behind the winner finishes the lap
        SessionState::OVER if kind.is_race() => race_time.saturating_add(time),
        _ => return None,
    };
    let time = time as f32 / 1000.0;
    // In testing the server looks at the karts before it moves the clock on, elsewhere afterwards
    Some(if kind == SessionKind::TESTING {
        time
    } else {
        time + TICK
    })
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
    let entered: Vec<_> = ENTRANTS.with_borrow(|entrants| {
        let numbers = entrants
            .iter()
            .map(|entrant| (entrant.kart, entrant.number));
        numbers.collect()
    });
    // The game's functions call scripts, which may take karts out: nothing stays borrowed
    for (kart, number) in entered {
        if !is_entered(number) {
            continue;
        }
        let state = state::kart_state(kart);
        move_entry(number, state.as_ref());
        for report in advance(&client, number, state.as_ref(), clock, rules, &lines) {
            if is_entered(number) {
                tell(number, report, step);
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
    number: i32,
    state: Option<&KartState>,
    clock: Option<f32>,
    rules: Rules,
    lines: &Lines,
) -> Vec<Report> {
    let is_racing = rules != Rules::Race || client.driver_state(number).0 == DriverState::RACING;
    ENTRANTS.with_borrow_mut(|entrants| {
        let Some(entrant) = entrants.iter_mut().find(|entrant| entrant.number == number) else {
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
fn move_entry(number: i32, state: Option<&KartState>) {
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
        call!(MOVE_ENTRY, number => c_int, kind => c_int,
            corners.as_ptr().cast() => *const f32, direction.as_ptr() => *const f32,
            fast => f32, 0 => c_int);
    }
}

/// Gives the game a report as if it came from the server. The game tells its plugins of it, and so
/// the scripts.
fn tell(number: i32, report: Report, step: SessionState) {
    let Some((client, server)) = sessions() else {
        return;
    };
    let head = [number, client.session, client.group];
    let running_lap = client.laps(number).len() as i32;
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
        Report::Lap(lap) => tell_lap(client, server, number, lap, step),
    }
}

fn message(head: &[i32], rest: &[i32]) -> Vec<i32> {
    [head, rest].concat()
}

fn tell_lap(client: Current, server: Current, number: i32, lap: LapDone, step: SessionState) {
    /// In a race, for a lap with a missed checkpoint
    const INVALID: i32 = 1;
    let is_race = client.kind().is_race();
    if lap.penalty > 0.0 {
        penalize(
            client,
            number,
            Offence::CUTTING,
            Sort::Time(lap.penalty.ceil() as i32),
        );
        // It may have been the last one, or a script has taken the kart out
        if !is_entered(number) || client.driver_state(number).0 != DriverState::RACING {
            return;
        }
    }
    let is_late = is_race && step == SessionState::OVER;
    if is_late {
        if !client.leader_has_finished() {
            return;
        }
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
    if !is_race || !(is_late || client.has_finished(number)) {
        return;
    }
    ENTRANTS.with_borrow_mut(|entrants| {
        if let Some(entrant) = entrants.iter_mut().find(|entrant| entrant.number == number) {
            entrant.is_done = true;
        }
    });
    if client.leader_has_finished() && !server.leader_has_finished() {
        // The race is won: the server lets the player finish the lap, and waits no longer than for
        // anybody else
        // SAFETY: it is a race.
        unsafe { server.finish_leader() };
    }
}

/// What a penalty is.
#[derive(Clone, Copy)]
enum Sort {
    /// In seconds
    Time(i32),
    LastPlace,
}

/// Gives one of the scripts' karts a penalty. As with the game's own, the sixth disqualifies.
fn penalize(client: Current, number: i32, offence: Offence, sort: Sort) {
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
        let (kind, value) = match sort {
            Sort::Time(seconds) => (0, seconds),
            Sort::LastPlace => (1, next_dropped()),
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
    let is_entered = is_entered(number);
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
        penalize(client, number, offence, Sort::Time(seconds as i32));
        return Ok(());
    }
    // SAFETY: the server runs here and has this driver in a race.
    Ok(unsafe { penalties::give(number, offence, seconds) }?)
}

pub fn drop_to_last(number: i32, offence: Offence) -> Result<(), Refusal> {
    let (client, is_entered) = check_penalty(number, offence)?;
    penalties::check_laps(client.laps(number).len() as i32)?;
    if is_entered {
        penalize(client, number, offence, Sort::LastPlace);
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
        assert_eq!(qualifying(SessionState::RUNNING), Some(2.03));
        assert_eq!(qualifying(SessionState::OVER), None);
    }

    #[test]
    fn a_race_begins_with_the_green_light() {
        assert!((green(0.018 + TICK) - 0.018).abs() < 1e-6);
        // For whoever enters later
        assert_eq!(green(20.0), 0.0);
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
