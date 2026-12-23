//! The player's saved setups and the kart's tyre sets, with the rules of the game's garage. From
//! `docs/research/setup.md`.

use std::ffi::{CStr, CString, c_char, c_int};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use krp_script_hook_host::bytes::{float, int};
use krp_script_hook_sdk::{EventRules, SavedSetup, SetupChange, SetupItem, Text, TyreSet};

use crate::setup::{self, Description, Record};
use crate::vehicle::{self, Refusal, Vehicle};
use crate::{ansi, game, settings, state};

/// The game's own way to use a setup: it reads the file, applies the server's rules, changes the
/// kart, and tells the server.
const LOAD: usize = 0x84C20;
/// The name of the setup on the kart.
const NAME: usize = 0x66CB64;
/// The game is about to load the setup of a session that begins.
const IS_LOADING: usize = 0x66D150;
const USER_DATA: usize = 0x66D200;
const PROFILE: usize = 0x66DA30;
const TRACK: usize = 0x67B900;
const LAYOUT: usize = 0x67B920;
/// In a slot
const KART: usize = 0x30;
/// In the vehicle
const VEHICLE_KART: usize = 0x10;

const SAVE: c_int = 486;
const TYRES: c_int = 491;
const RENEW_TYRES: c_int = 492;
const TYRES_SIZE: usize = 164;
/// Where the wear is in what [`TYRES`] gives.
const WEAR: usize = 68;

const LONGEST_NAME: usize = 95;
/// The game's buffers for a whole path have 272 bytes, but Windows' functions stop here.
const LONGEST_PATH: usize = 259;
/// A name for what isn't a complete setup yet.
const UNFINISHED: &str = "krp-script-hook.tmp";
const ENDING: &str = "stp";

// ---- Names ----

/// Whether a setup can have this name: one that stays in its folder, that Windows can store, and
/// that means nothing else to the game.
fn check_name(name: &str) -> Result<(), String> {
    const FORBIDDEN: &str = "<>:\"/\\|?*";
    /// The garage's own entries
    const TAKEN: [&str; 3] = ["-Default-", "-None-", "--------"];
    if name.is_empty() {
        return Err("a setup needs a name".into());
    }
    if name.len() > LONGEST_NAME {
        return Err(format!(
            "the name takes {} bytes, more than {LONGEST_NAME}",
            name.len()
        ));
    }
    if name
        .chars()
        .any(|letter| letter.is_control() || FORBIDDEN.contains(letter))
    {
        return Err(format!("{name:?} has a character that a name can't have"));
    }
    if name.starts_with(' ') || name.ends_with([' ', '.']) {
        return Err(format!(
            "{name:?} begins or ends with what a name can't begin or end with"
        ));
    }
    if TAKEN.iter().any(|taken| taken.eq_ignore_ascii_case(name)) || is_device(name) {
        return Err(format!("{name:?} means something else"));
    }
    if ansi::decode(ansi::encode(name).as_bytes()) != name {
        return Err(format!(
            "{name:?} has a character that the game doesn't know"
        ));
    }
    Ok(())
}

/// Whether Windows takes a file of this name for a device, whatever its ending.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_uppercase();
    let port = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || port.is_some_and(|number| {
            let mut letters = number.chars();
            let is_number = |letter: char| letter.is_ascii_digit() || "¹²³".contains(letter);
            letters.next().is_some_and(is_number) && letters.next().is_none()
        })
}

// ---- The folder of a kart and a track ----

/// The player's setups for a kart on a track.
struct Folder(PathBuf);

fn failed(path: &Path, error: &io::Error) -> String {
    format!("{}: {error}", path.display())
}

impl Folder {
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(format!("{name}.{ENDING}"))
    }

    /// The names of the setups, sorted. Files that a script can't load are left out.
    fn names(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(&self.0) else {
            // The game makes it with the first setup
            return vec![];
        };
        let mut names: Vec<_> = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .filter_map(|entry| {
                let file = entry.file_name().into_string().ok()?;
                let (name, ending) = file.rsplit_once('.')?;
                let is_setup = ending.eq_ignore_ascii_case(ENDING) && check_name(name).is_ok();
                is_setup.then(|| name.to_owned())
            })
            .collect();
        names.sort_by_key(|name| name.to_lowercase());
        names
    }

    /// Saves a setup with a function that writes it to a path. What was there stays until the new
    /// one is complete.
    fn save(
        &self,
        name: &str,
        overwrites: bool,
        write: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        let file = self.file(name);
        if !overwrites && fs::symlink_metadata(&file).is_ok() {
            return Err(format!("there is a setup {name:?} already"));
        }
        fs::create_dir_all(&self.0).map_err(|error| failed(&self.0, &error))?;
        let unfinished = self.0.join(UNFINISHED);
        let result = write(&unfinished)
            .and_then(|()| fs::rename(&unfinished, &file).map_err(|error| failed(&file, &error)));
        if result.is_err() {
            let _ = fs::remove_file(&unfinished);
        }
        result
    }
}

// ---- Setup files ----

/// Everything but the values of the gears and the notes.
const FIXED_SIZE: usize = 210;
const MOST_NOTES: usize = 499;

/// Reads a setup file for a kart with so many gears. The game's own loader checks only the kart,
/// and a damaged file makes it write to foreign memory.
fn parse(file: &[u8], kart: &str, gears: usize) -> Result<Record, String> {
    const START: [u8; 6] = [0x4C, 0x71, 0x7C, 0x6C, 0x14, 0x01];
    const VALUES: usize = 38;
    if !file.starts_with(&START) || file.len() < FIXED_SIZE {
        return Err("it isn't a setup".into());
    }
    let owner = ansi::text(&file[START.len()..VALUES]);
    if owner != kart {
        return Err(format!("it is for the kart {owner}"));
    }
    let order = (3..=13)
        .chain([1, 2])
        .chain(14..14 + gears.min(10))
        .chain(24..=32)
        .chain([0])
        .chain(33..=50);
    let mut record: Record = [0; _];
    let mut place = VALUES;
    let damaged = || "it is damaged".to_owned();
    let end = VALUES + 4 * order.clone().count();
    if file.len() < end + 8 {
        return Err(damaged());
    }
    for item in order {
        record[item] = int(file, place);
        place += 4;
    }
    let notes = usize::try_from(int(file, end)).ok();
    if notes.is_none_or(|notes| notes > MOST_NOTES || file.len() != end + 8 + notes) {
        return Err(damaged());
    }
    Ok(record)
}

/// Whether the kart offers what a setup chooses. Numbers may be too high or low, as the game puts
/// them within their limits.
fn check(description: &Description, record: &Record) -> Result<(), String> {
    const STAGGER: usize = 28;
    if record[STAGGER] != 0 {
        return Err("its tyre stagger isn't one of a kart".into());
    }
    match description.not_offered(record) {
        Some(item) => Err(format!("the kart doesn't offer its {item:?}")),
        None => Ok(()),
    }
}

// ---- The player's kart ----

/// The player's kart in a session.
struct Player {
    number: i32,
    vehicle: Vehicle,
    slot: usize,
}

fn player() -> Result<Player, Refusal> {
    let kart = state::player_vehicle().filter(|_| state::has_sessions());
    let (number, _) = kart.ok_or("the player has no kart")?;
    Ok(Player {
        number,
        vehicle: vehicle::find(number)?,
        slot: state::slot(number).ok_or("the player has no kart")?,
    })
}

fn last_part(screen: &str) -> &str {
    screen.rsplit('/').next().unwrap_or_default()
}

/// The garage works on a copy of its own and writes it back when the player leaves it.
fn not_in_the_garage(screen: &str) -> Result<(), String> {
    if last_part(screen) == "setup" {
        return Err("the player has the garage open".into());
    }
    Ok(())
}

/// What the garage changes, it changes in the pit.
fn in_pit() -> Result<(), String> {
    let screen = state::screen();
    if state::is_player_on_track() || state::is_track(&screen) {
        return Err("the kart isn't in the pit".into());
    }
    // SAFETY: static data; there is a kart.
    if unsafe { game::read::<i32>(IS_LOADING) } != 0 {
        return Err("the session isn't loaded yet".into());
    }
    not_in_the_garage(&screen)
}

/// # Safety
/// A text of the game must be there.
unsafe fn read_text(rva: usize) -> String {
    // SAFETY: guaranteed by the caller.
    ansi::decode(unsafe { CStr::from_ptr((game::base() + rva) as *const c_char) }.to_bytes())
}

/// The name of the setup on the kart, with a sign in front that says where it is from.
fn loaded() -> String {
    // SAFETY: static data; there is a kart.
    unsafe { read_text(NAME) }
}

impl Player {
    fn folder(&self) -> Folder {
        // SAFETY: static data, and a slot of the game.
        let [data, profile, track, layout, kart] =
            [USER_DATA, PROFILE, TRACK, LAYOUT, self.slot + KART]
                .map(|place| unsafe { read_text(place) });
        let mut folder = Path::new(&data).join("profiles").join(profile);
        folder.extend(["setups", &track]);
        if !layout.is_empty() {
            folder.push(layout);
        }
        folder.push(kart);
        Folder(folder)
    }

    /// The id that the engine writes into the files.
    fn id(&self) -> String {
        ansi::text(&self.vehicle.read::<[u8; 32]>(VEHICLE_KART))
    }

    fn read(&self, file: &Path, description: &Description) -> Result<Record, String> {
        let most = FIXED_SIZE + 40 + MOST_NOTES;
        let size = fs::metadata(file).map_err(|error| failed(file, &error))?;
        if size.len() > most as u64 {
            return Err("it isn't a setup".into());
        }
        let data = fs::read(file).map_err(|error| failed(file, &error))?;
        parse(&data, &self.id(), description.gears())
    }
}

/// A path for the game, if it can use it.
fn game_path(path: &Path) -> Result<CString, String> {
    ansi::path(path)
        .filter(|path| path.as_bytes().len() <= LONGEST_PATH)
        .ok_or_else(|| format!("the game can't use the path {}", path.display()))
}

pub fn saved() -> Vec<SavedSetup> {
    let Ok(player) = player() else {
        return vec![];
    };
    let loaded = loaded();
    let loaded = loaded.strip_prefix('*').unwrap_or(&loaded).to_lowercase();
    let names = player.folder().names().into_iter();
    names
        .map(|name| SavedSetup {
            name: Text::from(name.as_str()),
            is_loaded: name.to_lowercase() == loaded,
        })
        .collect()
}

/// An empty name stands for the kart's own setup.
pub fn load(name: &str) -> Result<(), Refusal> {
    if !name.is_empty() {
        check_name(name)?;
    }
    let player = player()?;
    in_pit()?;
    if !name.is_empty() {
        let file = player.folder().file(name);
        game_path(&file)?;
        let description = Description::new(player.vehicle, &setup::record(player.vehicle));
        player
            .read(&file, &description)
            .and_then(|record| check(&description, &record))
            .map_err(|reason| format!("can't load {name:?}: {reason}"))?;
    }
    let text = ansi::encode(name);
    // SAFETY: the function has this signature, the player has a kart, and the game's buffer has
    // room for the path.
    unsafe {
        let load: unsafe extern "C" fn(*const c_char) -> c_int =
            std::mem::transmute(game::base() + LOAD);
        load(text.as_ptr());
    }
    if loaded().to_lowercase() != name.to_lowercase() {
        return Err(Refusal::Failed(format!("the game didn't load {name:?}")));
    }
    Ok(())
}

pub fn save(name: &str, overwrites: bool) -> Result<(), Refusal> {
    check_name(name)?;
    let player = player()?;
    not_in_the_garage(&state::screen())?;
    let folder = player.folder();
    // The game must be able to load it later
    game_path(&folder.file(name))?;
    let record = setup::full_record(player.vehicle);
    let values = setup::record(player.vehicle);
    let description = Description::new(player.vehicle, &values);
    folder.save(name, overwrites, |file| {
        // Its folder is there only now, so the short name of the path too
        let path = game_path(file)?;
        // SAFETY: the vehicle exists, the record has the size that the engine reads, and the path
        // ends with a zero.
        let failed =
            unsafe { game::engine()(SAVE, player.vehicle.handle, record.as_ptr(), path.as_ptr()) };
        if failed != 0 {
            return Err(format!("the game can't write {}", file.display()));
        }
        let written = player.read(file, &description)?;
        // The engine leaves out the gears that the kart hasn't
        let gears = 14 + description.gears()..24;
        let is_same = (0..written.len())
            .filter(|item| !gears.contains(item))
            .all(|item| written[item] == values[item]);
        is_same
            .then_some(())
            .ok_or_else(|| "the setup wasn't saved completely".to_owned())
    })?;
    let mut field = [0_u8; 100];
    let text = ansi::encode(name);
    field[..text.as_bytes().len()].copy_from_slice(text.as_bytes());
    // The garage then shows this name for the setup
    // SAFETY: static data of this size.
    unsafe { game::write(NAME, field) };
    Ok(())
}

// ---- Tyre sets ----

/// How worn a set is, whether it is on the kart or not.
fn wear(vehicle: Vehicle, set: i32) -> [[f32; 3]; 4] {
    let mut data = [0_u8; TYRES_SIZE];
    // SAFETY: the vehicle exists and has this set, and the engine writes this many bytes.
    unsafe { game::engine()(TYRES, vehicle.handle, data.as_mut_ptr(), set + 1) };
    std::array::from_fn(|wheel| {
        std::array::from_fn(|zone| float(&data, WEAR + 12 * wheel + 4 * zone))
    })
}

pub fn tyre_sets() -> Vec<TyreSet> {
    let Ok(player) = player() else {
        return vec![];
    };
    let record = setup::record(player.vehicle);
    let description = Description::new(player.vehicle, &record);
    let fitted = record[SetupItem::TYRE_SET.0 as usize];
    (0..description.set_count())
        .map(|set| TyreSet {
            name: Text::from(
                description
                    .name(SetupItem::TYRE_SET, set)
                    .unwrap_or_default()
                    .as_str(),
            ),
            tyre_type: description.type_of_set(set),
            is_fitted: set == fitted,
            wear: wear(player.vehicle, set),
        })
        .collect()
}

fn check_set(description: &Description, set: i32) -> Result<(), String> {
    let count = description.set_count();
    if !(0..count).contains(&set) {
        return Err(format!("there is no tyre set {set}, the kart has {count}"));
    }
    Ok(())
}

/// In the garage the player can always take another set of the same type.
fn may_change_type(rules: &EventRules) -> bool {
    !rules.has_fixed_setup || rules.can_change_tyres
}

pub fn fit(set: i32) -> Result<(), Refusal> {
    let player = player()?;
    in_pit()?;
    let mut record = setup::record(player.vehicle);
    let description = Description::new(player.vehicle, &record);
    check_set(&description, set)?;
    let change = |item, index| SetupChange { item, index };
    let tyre_type = description.type_of_set(set);
    let mut changes = vec![change(SetupItem::TYRE_SET, set)];
    if tyre_type != record[SetupItem::TYRE_TYPE.0 as usize] {
        if !settings::rules().is_some_and(|rules| may_change_type(&rules)) {
            return Err("the event has a fixed setup with another tyre type".into());
        }
        record[SetupItem::TYRE_TYPE.0 as usize] = tyre_type;
        changes.push(change(SetupItem::TYRE_TYPE, tyre_type));
        // The garage does the same, as every type has pressures of its own
        let of_type = Description::new(player.vehicle, &record);
        let pressures = SetupItem::PRESSURE_FRONT_LEFT.0..=SetupItem::PRESSURE_REAR_RIGHT.0;
        changes.extend(pressures.map(|pressure| {
            let item = SetupItem(pressure);
            change(item, of_type.default_index(item))
        }));
    }
    setup::change(player.number, &changes)
}

pub fn renew(set: i32) -> Result<(), Refusal> {
    let player = player()?;
    in_pit()?;
    let record = setup::record(player.vehicle);
    check_set(&Description::new(player.vehicle, &record), set)?;
    // SAFETY: the vehicle exists and has this set.
    let refused = unsafe { game::engine()(RENEW_TYRES, player.vehicle.handle, set + 1) };
    if refused != 0 {
        return Err("the event has limited tyre sets".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stays_in_its_folder() {
        for good in [
            "quali",
            "My setup 2.1",
            "Größe",
            "..x",
            "default",
            "COM",
            "com10",
        ] {
            assert_eq!(check_name(good), Ok(()), "{good}");
        }
        for bad in [
            "",
            ".",
            "..",
            "..\\x",
            "../x",
            "a/b",
            "C:x",
            "x:stream",
            "*x",
            "\\x",
            ":x",
            "<x>",
            "a\"b",
            "a|b",
            "a?",
            "a\nb",
            "a\0b",
            " x",
            "x ",
            "x.",
            "NUL",
            "nul.txt",
            "Com1",
            "LPT9.a",
            "COM²",
            "con ",
            "-default-",
            "-NONE-",
            "--------",
            "漢字",
        ] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
        assert!(check_name(&"x".repeat(LONGEST_NAME)).is_ok());
        assert!(check_name(&"x".repeat(LONGEST_NAME + 1)).is_err());
    }

    /// A folder that isn't there yet, for one test.
    fn folder(test: &str) -> Folder {
        let name = format!("krp-script-hook-{test}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        Folder(folder.join("track").join("kart"))
    }

    fn write(text: &'static str) -> impl FnOnce(&Path) -> Result<(), String> {
        move |file| fs::write(file, text).map_err(|error| error.to_string())
    }

    #[test]
    fn a_setup_is_only_overwritten_on_purpose() {
        let folder = folder("overwrite");
        assert!(folder.names().is_empty());
        folder.save("b", false, write("first")).unwrap();
        folder.save("A", false, write("other")).unwrap();
        // Windows takes both for the same name
        for name in ["b", "B"] {
            let refused = folder.save(name, false, |_| panic!("wrote it"));
            assert!(refused.unwrap_err().contains("already"));
        }
        let read = || fs::read_to_string(folder.file("b")).unwrap();
        assert_eq!(read(), "first");
        // An attempt that fails halfway leaves the old one
        let failing = |file: &Path| {
            fs::write(file, "half").unwrap();
            Err("full".to_owned())
        };
        assert_eq!(folder.save("b", true, failing), Err("full".into()));
        assert_eq!(
            (read(), folder.names()),
            ("first".into(), vec!["A".into(), "b".into()])
        );
        assert!(!folder.0.join(UNFINISHED).exists());
        folder.save("b", true, write("second")).unwrap();
        assert_eq!(read(), "second");
        fs::remove_dir_all(folder.0.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn lists_only_setups_that_can_be_loaded() {
        let folder = folder("list");
        fs::create_dir_all(folder.0.join("folder.stp")).unwrap();
        for file in [
            "x.STP",
            "x.stt",
            "default.ini",
            "漢字.stp",
            "stp",
            "v1.2.stp",
        ] {
            fs::write(folder.0.join(file), "").unwrap();
        }
        assert_eq!(folder.names(), ["v1.2", "x"]);
        fs::remove_dir_all(folder.0.parent().unwrap().parent().unwrap()).unwrap();
    }

    /// A file as the engine writes it, whose values are the numbers of their items.
    fn file(gears: usize, notes: &str) -> Vec<u8> {
        let mut file = vec![0x4C, 0x71, 0x7C, 0x6C, 0x14, 0x01];
        let mut kart = [0_u8; 32];
        kart[..5].copy_from_slice(b"c_kf1");
        file.extend(kart);
        let order = [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 1, 2];
        let gears = (14..14 + gears as i32).collect::<Vec<_>>();
        let rest = [24, 25, 26, 27, 28, 29, 30, 31, 32, 0];
        let order = order.into_iter().chain(gears).chain(rest).chain(33..=50);
        file.extend(order.flat_map(i32::to_le_bytes));
        file.extend((notes.len() as i32).to_le_bytes());
        file.extend(notes.as_bytes());
        file.extend(0_i32.to_le_bytes());
        file
    }

    #[test]
    fn reads_a_setup_file() {
        assert_eq!(file(0, "").len(), FIXED_SIZE);
        let record = parse(&file(6, "for rain"), "c_kf1", 6).unwrap();
        for (item, value) in record.into_iter().enumerate() {
            let expected = if (20..24).contains(&item) {
                0
            } else {
                item as i32
            };
            assert_eq!(value, expected);
        }
    }

    #[test]
    fn refuses_files_that_would_harm_the_game() {
        let good = file(0, "notes");
        let read = |file: &[u8]| parse(file, "c_kf1", 0);
        assert!(read(&good).is_ok());
        for size in 0..good.len() {
            assert!(read(&good[..size]).is_err(), "{size} bytes");
        }
        assert!(read(&[good.as_slice(), &[0]].concat()).is_err());
        assert!(read(&file(1, "notes")).is_err());
        assert!(read(&file(0, &"x".repeat(MOST_NOTES))).is_ok());
        assert!(read(&file(0, &"x".repeat(MOST_NOTES + 1))).is_err());
        assert!(parse(&good, "c_kf3", 0).unwrap_err().contains("c_kf1"));
        let mut negative = good.clone();
        let notes = good.len() - 13;
        negative[notes..notes + 4].copy_from_slice(&(-8_i32).to_le_bytes());
        assert!(read(&negative).is_err());
        let mut other = good;
        other[0] = 0;
        assert!(read(&other).is_err());
    }

    #[test]
    fn a_fixed_setup_keeps_its_tyre_type() {
        let rules = |has_fixed_setup, can_change_tyres| EventRules {
            has_fixed_setup,
            can_change_tyres,
            ..EventRules::default()
        };
        assert!(may_change_type(&rules(false, false)));
        assert!(may_change_type(&rules(true, true)));
        assert!(!may_change_type(&rules(true, false)));
    }

    #[test]
    fn the_garage_and_the_hook_keep_out_of_each_others_way() {
        assert!(not_in_the_garage("pit/setup").is_err());
        assert!(not_in_the_garage("chat/pit/setup").is_err());
        assert!(not_in_the_garage("pit/time_trial").is_ok());
    }

    #[test]
    fn without_the_game_there_are_no_setups_and_tyres() {
        assert!(saved().is_empty() && tyre_sets().is_empty());
        assert!(load("x").is_err() && load("").is_err() && save("x", true).is_err());
        assert!(fit(0).is_err() && renew(0).is_err());
    }
}
