//! The player's saved setups and the kart's tyre sets, with the rules of the game's garage. From
//! `docs/research/setup.md`.

use std::ffi::{CStr, CString, c_char, c_int};
use std::fs;
use std::path::Path;

use krp_script_hook_host::bytes::float;
use krp_script_hook_sdk::{EventRules, SavedSetup, SetupChange, SetupItem, Text, TyreSet};

use crate::setup::{self, Description, FIRST_GEAR, MOST_GEARS, Record};
use crate::setup_files::{self, Folder, check_name, failed};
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
/// The game's buffers for a whole path have 272 bytes, but Windows' functions stop here.
const LONGEST_PATH: usize = 259;

// ---- The player's kart ----

/// Whether the kart offers what a setup chooses.
fn check(vehicle: Vehicle, record: &Record) -> Result<(), String> {
    const STAGGER: usize = 28;
    if record[STAGGER] != 0 {
        return Err("its tyre stagger isn't one of a kart".into());
    }
    let refuse = |item: SetupItem| Err(format!("the kart doesn't offer its {item:?}"));
    let present = Description::new(vehicle, &setup::record(vehicle));
    if !present.offers(record, SetupItem::TYRE_TYPE) {
        return refuse(SetupItem::TYRE_TYPE);
    }
    // The pressures are those of the tyre type, which the engine doesn't check
    let of_type = Description::new(vehicle, record);
    let wrong = SetupItem::ALL
        .iter()
        .find(|item| !of_type.offers(record, **item));
    wrong.map_or(Ok(()), |item| refuse(*item))
}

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
    is_settled(&screen)
}

/// Whether the kart has the player's setup and nobody else is changing it.
fn is_settled(screen: &str) -> Result<(), String> {
    // SAFETY: static data; there is a kart.
    if unsafe { game::read::<i32>(IS_LOADING) } != 0 {
        return Err("the session isn't loaded yet".into());
    }
    not_in_the_garage(screen)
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
        let [data, profile, track, layout, kart] = [
            USER_DATA,
            PROFILE,
            state::TRACK_ID,
            state::TRACK_LAYOUT,
            self.slot + KART,
        ]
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
        let size = fs::metadata(file).map_err(|error| failed(file, &error))?;
        if size.len() > setup_files::LARGEST as u64 {
            return Err("it isn't a setup".into());
        }
        let data = fs::read(file).map_err(|error| failed(file, &error))?;
        setup_files::parse(&data, &self.id(), description.gears())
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
    let mut name = name.to_owned();
    if !name.is_empty() {
        let folder = player.folder();
        // The garage knows a setup only by its exact name
        name = folder.spelling(&name).unwrap_or(name);
        let file = folder.file(&name);
        game_path(&file)?;
        let description = Description::new(player.vehicle, &setup::record(player.vehicle));
        player
            .read(&file, &description)
            .and_then(|record| check(player.vehicle, &record))
            .map_err(|reason| format!("can't load {name:?}: {reason}"))?;
    }
    let text = ansi::encode(&name);
    // SAFETY: the function has this signature, the player has a kart, and the game's buffer has
    // room for the path.
    unsafe {
        let load: unsafe extern "C" fn(*const c_char) -> c_int =
            std::mem::transmute(game::base() + LOAD);
        load(text.as_ptr());
    }
    if loaded() != name {
        return Err(Refusal::Failed(format!("the game didn't load {name:?}")));
    }
    Ok(())
}

pub fn save(name: &str, overwrites: bool) -> Result<(), Refusal> {
    check_name(name)?;
    let player = player()?;
    is_settled(&state::screen())?;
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
        let gears = FIRST_GEAR + description.gears()..FIRST_GEAR + MOST_GEARS;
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
