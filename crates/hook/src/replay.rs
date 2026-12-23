//! Saves what the game records, and steers its replays. Addresses and recipes are from
//! `docs/research/replays.md`.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_char, c_int};
use std::fs;
use std::path::{Path, PathBuf};

use krp_script_hook_sdk::{Replay, ReplaySource, Text, TimeSpan};

use crate::game::{self, EngineCall};
use crate::vehicle::{self, Refusal};
use crate::{ansi, state, time};

/// The game asks its plugins on every frame of a replay which kart and which camera to show.
const ASK_KART: u32 = 950;
const ASK_CAMERA: u32 = 951;
/// In the list of karts: a number and the driver's name.
const LISTED_KART: usize = 104;
/// The game's own buffer for the names has less.
const MOST_CAMERAS: usize = 64;

// Functions
const OPEN_SCREEN: usize = 0x11A5D0;
const GO_BACK: usize = 0x11AA10;
const LEAVE_LIVE: usize = 0xF1920;
const RANGE: usize = 0x155AE0;
const SAVE: usize = 0x158510;
const READ_HEADER: usize = 0x1585B0;
const FIND_TRACK: usize = 0x13AA0;

const PANEL: usize = 0x569398;
const FILE: usize = 0x66C200;
const FILE_SIZE: usize = 260;
const SOURCE: usize = 0x56828C;
const CAMERA: usize = 0x56939C;
const SLOT: usize = 0x5693A4;
const LAST: usize = 0x66ECC0;
const IS_SLOW: usize = 0x66ECC8;
const IS_LIVE: usize = 0x66ECD0;
const POSITION: usize = 0x66ECD4;
const REMAINDER: usize = 0x66ECD8;
const SPEED: usize = 0x66ECDC;
const FIRST: usize = 0x66ECE0;

/// The game records every 30 ms.
const STEP: i32 = 30;
const TOP_SPEED: f32 = 16.0;

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    /// The replay of the running session
    Session,
    /// The file whose path is in place
    File,
    Back,
}

thread_local! {
    /// The `replays` folder of the player.
    static FOLDER: RefCell<PathBuf> = RefCell::default();
    /// Where to go once the scripts are done.
    static NEXT: Cell<Option<Screen>> = const { Cell::new(None) };
    static NEXT_KART: Cell<Option<i32>> = const { Cell::new(None) };
    static NEXT_CAMERA: Cell<Option<i32>> = const { Cell::new(None) };
    static CAMERAS: RefCell<Vec<Text<128>>> = const { RefCell::new(vec![]) };
}

macro_rules! function {
    ($rva:expr, fn($($argument:ty),*)) => {
        std::mem::transmute::<usize, unsafe extern "C" fn($($argument),*) -> c_int>(
            game::base() + $rva,
        )
    };
}

pub fn init(user_data_folder: &Path) {
    FOLDER.set(user_data_folder.join("replays"));
}

fn is_open() -> bool {
    game::is_hooked() && state::is_replay(&state::screen())
}

fn seconds(milliseconds: i32) -> f32 {
    milliseconds as f32 / 1000.0
}

fn milliseconds(seconds: f32) -> i32 {
    (f64::from(seconds) * 1000.0).round() as i32
}

/// The first and the last moment, in milliseconds.
fn range() -> Option<(i32, i32)> {
    if !state::is_open() {
        return None;
    }
    let (mut first, mut last) = (0, 0);
    // SAFETY: the function writes two numbers. In an event there is a recorder.
    unsafe { function!(RANGE, fn(*mut i32, *mut i32))(&mut first, &mut last) };
    (first < last).then_some((first, last))
}

pub fn recording() -> Option<TimeSpan> {
    let (first, last) = range()?;
    Some(TimeSpan {
        start: seconds(first),
        end: seconds(last),
    })
}

/// The part to save, in whole steps of the recorder, or nothing if there is none.
fn part((first, last): (i32, i32), part: TimeSpan) -> Option<(i32, i32)> {
    if !part.start.is_finite() || !part.end.is_finite() {
        return None;
    }
    let start = (milliseconds(part.start) / STEP * STEP).max(first);
    // Cut first, as a script may mean the end by a very large number
    let end = ((milliseconds(part.end).min(last) + STEP - 1) / STEP * STEP).min(last);
    (start < end).then_some((start, end))
}

/// The path for the game, which has room for this much.
fn game_path(path: &Path) -> Result<CString, Refusal> {
    ansi::path(path)
        .filter(|path| path.as_bytes().len() < FILE_SIZE)
        .ok_or_else(|| Refusal::Failed(format!("the game can't use the path {}", path.display())))
}

fn in_folder(path: &str) -> PathBuf {
    FOLDER.with_borrow(|folder| folder.join(path))
}

/// The track and layout of a replay file.
fn header(path: &CStr) -> Option<([c_char; 32], [c_char; 32])> {
    #[repr(C)]
    struct Header {
        track: [c_char; 32],
        layout: [c_char; 32],
        seconds: i32,
        time: i32,
    }
    let mut header = Header {
        track: [0; 32],
        layout: [0; 32],
        seconds: 0,
        time: 0,
    };
    // SAFETY: the function reads the file and fills such a struct.
    let failed = unsafe {
        function!(READ_HEADER, fn(*const c_char, *mut Header))(path.as_ptr(), &mut header)
    };
    (failed == 0).then_some((header.track, header.layout))
}

pub fn save(path: &str, span: Option<TimeSpan>) -> Result<(), Refusal> {
    let Some(range) = range() else {
        return Err("nothing is recorded".into());
    };
    let (start, end) = match span {
        None => (-1, -1),
        Some(span) => part(range, span).ok_or("this part is not in the recording")?,
    };
    let path = in_folder(path);
    if FOLDER.with_borrow(|folder| path.parent() == Some(folder)) {
        // The game makes it itself when the player saves the first one
        let _ = fs::create_dir_all(path.parent().unwrap_or(Path::new("")));
    }
    // The game doesn't tell whether it could write
    fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|error| Refusal::Failed(format!("{}: {error}", path.display())))?;
    let name = game_path(&path)?;
    // SAFETY: the function takes a path and two times, and there is a recorder.
    unsafe { function!(SAVE, fn(*const c_char, i32, i32))(name.as_ptr(), start, end) };
    if header(&name).is_some() {
        Ok(())
    } else {
        Err(Refusal::Failed(format!(
            "the game could not save {}",
            path.display()
        )))
    }
}

fn check_open() -> Result<(), Refusal> {
    if is_open() {
        Ok(())
    } else {
        Err("no replay is open".into())
    }
}

/// The speed from the game's two numbers.
fn speed((speed, is_slow): (i32, bool)) -> f32 {
    if is_slow && speed != 0 {
        1.0 / speed as f32
    } else {
        speed as f32
    }
}

/// The game's two numbers for a speed: how fast, or in slow motion by how much slower.
fn game_speed(speed: f32) -> (i32, bool) {
    if speed == 0.0 {
        return (0, false);
    }
    if speed.abs() >= 1.0 {
        return (speed.round() as i32, false);
    }
    let divisor = (1.0 / speed).clamp(-TOP_SPEED, TOP_SPEED).round() as i32;
    (divisor, divisor.abs() > 1)
}

pub fn replay() -> Option<Replay> {
    if !is_open() {
        return None;
    }
    // SAFETY: static data of the replay screen, which is open.
    unsafe {
        let read = |rva: usize| game::read::<i32>(rva);
        Some(Replay {
            source: ReplaySource(read(SOURCE)),
            span: TimeSpan {
                start: seconds(read(FIRST)),
                end: seconds(read(LAST)),
            },
            position: seconds(read(POSITION)),
            speed: speed((read(SPEED), read(IS_SLOW) != 0)),
            is_live: read(IS_LIVE) != 0,
            kart: state::kart_in_slot(read(SLOT)).unwrap_or(-1),
            camera: read(CAMERA),
        })
    }
}

/// Where the replay of the running session can be opened from.
fn source(screen: &str, is_alone: bool) -> Result<ReplaySource, Refusal> {
    if state::is_replay(screen) {
        return Err("a replay is open already".into());
    }
    if state::is_track(screen) {
        return if is_alone {
            Ok(ReplaySource::INSTANT)
        } else {
            Err("on a server, a replay can only be opened in the pit".into())
        };
    }
    // On a server, the chat may come before the names
    let mut names = screen.split('/');
    names.next_back();
    if names.any(|name| name == "pit") {
        Ok(ReplaySource::SESSION)
    } else {
        Err("a replay can only be opened on the track or in the pit".into())
    }
}

fn session_source() -> Result<ReplaySource, Refusal> {
    if range().is_none() || !state::has_sessions() {
        return Err("nothing is recorded".into());
    }
    source(&state::screen(), state::is_alone())
}

pub fn open() -> Result<(), Refusal> {
    session_source()?;
    NEXT.set(Some(Screen::Session));
    Ok(())
}

fn check_menu() -> Result<(), Refusal> {
    if game::is_hooked() && !state::is_open() && state::screen().starts_with("home/") {
        Ok(())
    } else {
        Err("a replay file can only be opened in the menu".into())
    }
}

pub fn open_file(path: &str) -> Result<(), Refusal> {
    check_menu()?;
    let path = in_folder(path);
    let name = game_path(&path)?;
    let unreadable = || Refusal::Failed(format!("{} is no replay", path.display()));
    if !path.is_file() {
        return Err(Refusal::Failed(format!(
            "{} does not exist",
            path.display()
        )));
    }
    let (track, layout) = header(&name).ok_or_else(unreadable)?;
    let mut index = 0;
    // SAFETY: the function looks for two texts, which end with zeros, and writes a number. The
    // path has room.
    unsafe {
        type Find = unsafe extern "C" fn(*mut c_int, *const c_char, *const c_char) -> c_int;
        let find: Find = std::mem::transmute(game::base() + FIND_TRACK);
        if find(&mut index, track.as_ptr(), layout.as_ptr()) != 0 {
            let track = CStr::from_ptr(track.as_ptr()).to_bytes();
            return Err(Refusal::Failed(format!(
                "the track {} is not installed",
                ansi::decode(track)
            )));
        }
        let mut place = [0_u8; FILE_SIZE];
        place[..name.as_bytes().len()].copy_from_slice(name.as_bytes());
        game::write(FILE, place);
    }
    NEXT.set(Some(Screen::File));
    Ok(())
}

fn check_way_back() -> Result<(), Refusal> {
    check_open()?;
    if state::can_go_back() {
        Ok(())
    } else {
        Err("there is nothing to go back to".into())
    }
}

pub fn close() -> Result<(), Refusal> {
    check_way_back()?;
    NEXT.set(Some(Screen::Back));
    Ok(())
}

/// Live, the replay only follows the session.
fn leave_live() {
    // SAFETY: the function takes the replay's panel, which exists while the screen is open.
    unsafe { function!(LEAVE_LIVE, fn(c_int))(game::read(PANEL)) };
}

pub fn seek(position: f32) -> Result<(), Refusal> {
    check_open()?;
    if !position.is_finite() {
        return Err("this is no time".into());
    }
    leave_live();
    // SAFETY: static data of the open screen.
    unsafe {
        let (first, last) = (game::read(FIRST), game::read::<i32>(LAST));
        let position = milliseconds(position).max(first).min(last);
        game::write(POSITION, position);
        game::write(REMAINDER, 0_i32);
    }
    Ok(())
}

pub fn set_speed(speed: f32) -> Result<(), Refusal> {
    check_open()?;
    vehicle::check_range(speed, -TOP_SPEED..=TOP_SPEED)?;
    leave_live();
    let (speed, is_slow) = game_speed(speed);
    // SAFETY: static data of the open screen, which can't see one without the other. Slow motion
    // divides by the speed, which isn't zero then.
    unsafe {
        game::write(SPEED, speed);
        game::write(IS_SLOW, i32::from(is_slow));
        game::write(REMAINDER, 0_i32);
    }
    Ok(())
}

pub fn watch(kart: i32) -> Result<(), Refusal> {
    check_open()?;
    if kart < 0 || state::karts().iter().all(|other| other.number != kart) {
        return Err(Refusal::Failed(format!("there is no kart {kart}")));
    }
    NEXT_KART.set(Some(kart));
    Ok(())
}

pub fn cameras() -> Vec<Text<128>> {
    if is_open() {
        CAMERAS.with_borrow(Clone::clone)
    } else {
        vec![]
    }
}

pub fn set_camera(index: i32) -> Result<(), Refusal> {
    check_open()?;
    let count = CAMERAS.with_borrow(Vec::len);
    if usize::try_from(index).is_ok_and(|index| index < count) {
        NEXT_CAMERA.set(Some(index));
        Ok(())
    } else {
        Err(Refusal::Failed(format!("there is no camera {index}")))
    }
}

/// Answers the game's question to its plugins which kart and camera to show. `true` keeps the call
/// from the engine, and so from the plugins.
pub fn change(call: &mut EngineCall) -> bool {
    if !matches!(call.id(), ASK_KART | ASK_CAMERA) {
        return false;
    }
    let count = call.argument(0) as c_int;
    let list = call.argument(1) as usize;
    let answer = if call.id() == ASK_KART {
        NEXT_KART.take().and_then(|kart| {
            (0..count).find(|index| {
                let place = list + LISTED_KART * *index as usize;
                // SAFETY: the game passes this many entries.
                unsafe { (place as *const i32).read_unaligned() == kart }
            })
        })
    } else {
        let mut names = vec![];
        let mut next = list as *const c_char;
        for _ in 0..usize::try_from(count).unwrap_or(0).min(MOST_CAMERAS) {
            // SAFETY: the game passes this many texts, one behind the other.
            let name = unsafe { CStr::from_ptr(next) }.to_bytes_with_nul();
            // SAFETY: as above.
            next = unsafe { next.add(name.len()) };
            names.push(Text::from(ansi::text(name).as_str()));
        }
        CAMERAS.set(names);
        NEXT_CAMERA.take().filter(|index| *index < count)
    };
    let Some(answer) = answer else { return false };
    // SAFETY: the game passes a place for the answer.
    unsafe { (call.argument(3) as *mut i32).write_unaligned(answer) };
    call.answer = 1;
    true
}

/// Switches the screen as a script wished. No function of a screen may be running.
pub fn frame() {
    if !is_open() {
        NEXT_KART.set(None);
        NEXT_CAMERA.set(None);
    }
    let open = |source: ReplaySource| {
        // SAFETY: the function takes the name of a screen and its argument.
        unsafe {
            function!(OPEN_SCREEN, fn(*const c_char, c_int))(c"replay".as_ptr(), source.0);
        }
    };
    // The game may have gone on since the script asked, so everything is checked again
    match NEXT.take() {
        Some(Screen::Session) => {
            let Ok(source) = session_source() else { return };
            if source == ReplaySource::INSTANT {
                // Without the pause, the kart would start anew afterwards
                time::pause_for_game();
            }
            open(source);
        }
        Some(Screen::File) if check_menu().is_ok() => open(ReplaySource::FILE),
        // SAFETY: there is a screen to go back to.
        Some(Screen::Back) if check_way_back().is_ok() => unsafe {
            function!(GO_BACK, fn())();
        },
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speed_becomes_the_games_numbers_and_back() {
        for (wanted, expected) in [
            (0.0, (0, false)),
            (1.0, (1, false)),
            (0.9, (1, false)),
            (-0.25, (-4, true)),
            (0.01, (16, true)),
            (-7.6, (-8, false)),
            (16.0, (16, false)),
        ] {
            assert_eq!(game_speed(wanted), expected, "{wanted}");
        }
        assert_eq!(speed((-4, true)), -0.25);
        assert_eq!(speed((3, false)), 3.0);
        assert_eq!(speed((0, true)), 0.0);
    }

    #[test]
    fn a_part_is_cut_to_what_is_recorded() {
        let range = (3000, 60_030);
        let part = |start, end| part(range, TimeSpan { start, end });
        assert_eq!(part(10.0, 20.01), Some((9990, 20_010)));
        assert_eq!(part(0.0, 99.0), Some(range));
        assert_eq!(part(f32::MIN, f32::MAX), Some(range));
        assert_eq!(part(20.0, 10.0), None);
        assert_eq!(part(70.0, 80.0), None);
        assert_eq!(part(f32::NAN, 80.0), None);
    }

    #[test]
    fn a_replay_opens_from_the_track_or_the_pit() {
        assert!(matches!(source("mtrack", true), Ok(ReplaySource::INSTANT)));
        for screen in ["pit/time_trial", "pit/multi_pit", "chat/pit/multi_pit"] {
            assert!(matches!(source(screen, false), Ok(ReplaySource::SESSION)));
        }
        for (screen, is_alone) in [
            ("mtrackm", false),
            ("replay", true),
            ("chat/replay", false),
            ("home/main_menu", true),
            ("home/view_replay", true),
        ] {
            assert!(source(screen, is_alone).is_err());
        }
    }

    #[test]
    fn a_replay_is_open_also_beside_the_chat() {
        assert!(state::is_replay("replay") && state::is_replay("chat/replay"));
        assert!(!state::is_replay("home/view_replay") && !state::is_replay(""));
    }

    #[test]
    fn nothing_works_without_the_game() {
        assert!(recording().is_none() && replay().is_none() && cameras().is_empty());
        assert!(save("a.rpy", None).is_err() && open().is_err() && open_file("a.rpy").is_err());
        assert!(close().is_err() && seek(1.0).is_err() && set_speed(1.0).is_err());
        assert!(watch(1).is_err() && set_camera(0).is_err());
        frame();
    }
}
