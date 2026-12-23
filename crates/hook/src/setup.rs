//! Reads and changes the setup of the player's kart. The layout of the setup and of the kart's
//! description is from `docs/research/setup.md`.

use krp_script_hook_sdk::{
    EventRules, KartInfo, SetupChange, SetupChoices, SetupItem, TorquePoint,
};

use crate::game;
use crate::settings;
use crate::state;
use crate::vehicle::{self, Refusal, Vehicle};

/// The game's own copy, which the garage opens with. It is longer than what the engine returns.
const GAME_COPY: usize = 0x66C8A0;
const GAME_COPY_SIZE: i32 = 708;
const FULL_COUNT: usize = GAME_COPY_SIZE as usize / 4;

const APPLY: i32 = 488;
const READ: i32 = 489;
const DESCRIBE: i32 = 490;
/// The same as [`DESCRIBE`] for the descriptions that the game keeps of all karts
const DESCRIBE_OTHER: i32 = 527;
const BRAKE_BIAS: i32 = 502;
const RADIATOR_COVER: i32 = 503;
const SEND: i32 = 860;

// Values in use, in the vehicle
const FUEL: usize = 0x23958;
const PRESSURES: [usize; 4] = [0x25528, 0x25D90, 0x265F8, 0x26E60];
const IDLE: usize = 0x23C6C;
const CARBURETTOR: usize = 0x23CD0;
const SPROCKETS: usize = 0x24690;

const ITEM_COUNT: usize = 51;
/// Where the gears begin in a record, and how many have room there.
pub const FIRST_GEAR: usize = 14;
pub const MOST_GEARS: usize = 10;
pub type Record = [i32; ITEM_COUNT];

const DESCRIPTION_SIZE: usize = 7520;
/// In the description: how many gears the kart has.
const GEARS: usize = 7440;

/// What a kart offers, as the engine describes it.
pub struct Description([u8; DESCRIPTION_SIZE]);

/// Where the choices for an item are in the description.
#[derive(Clone, Copy)]
enum Choices {
    /// Numbers with a fixed step
    Range(usize),
    /// Texts: the offset of their number, of the first one, and how far they are apart
    Names(usize, usize, usize),
    /// Numbers of teeth: the offsets of how many, and of the first
    Teeth(usize, usize),
    /// Pairs of teeth
    Ratios,
    Axles,
    Fixed(&'static [&'static str]),
    /// The kart doesn't have it
    Nothing,
}

impl Description {
    /// The record says for which tyre type the pressures are.
    pub fn new(vehicle: Vehicle, record: &Record) -> Self {
        let mut description = Self([0; DESCRIPTION_SIZE]);
        // SAFETY: the vehicle exists, and the engine writes a description of this size.
        unsafe {
            game::engine()(
                DESCRIBE,
                vehicle.handle,
                record.as_ptr(),
                description.0.as_mut_ptr(),
            );
        }
        description
    }

    fn int(&self, offset: usize) -> i32 {
        let bytes = self.0[offset..offset + 4].try_into().unwrap_or_default();
        i32::from_le_bytes(bytes)
    }

    fn float(&self, offset: usize) -> f32 {
        f32::from_bits(self.int(offset) as u32)
    }

    fn choices(&self, item: SetupItem) -> Choices {
        const TIGHT: &[&str] = &["tight", "loose"];
        match item.0 {
            0 => Choices::Range(8),
            1 if self.int(1936) == 2 => Choices::Range(1940),
            2 => Choices::Names(1956, 1960, 100),
            3 => Choices::Names(24, 28, 20),
            4 => Choices::Names(108, 112, 20),
            5 => Choices::Range(192),
            6 => Choices::Range(208),
            7 => Choices::Range(224),
            8 => Choices::Range(272),
            9 => Choices::Range(288),
            10 => Choices::Range(240),
            11 => Choices::Range(256),
            12 => Choices::Range(368),
            13 => Choices::Range(384),
            gear @ 14..=23 if gear - 14 < self.int(GEARS) => Choices::Ratios,
            24 => Choices::Teeth(6608, 6612),
            25 => Choices::Teeth(7012, 7016),
            26 => Choices::Names(2308, 2312, 148),
            27 => Choices::Names(3200, 3204, 100),
            tyre @ 29..=32 => Choices::Range(304 + 16 * (tyre as usize - 29)),
            33 => Choices::Names(400, 404, 20),
            34 => Choices::Names(604, 608, 20),
            35 => Choices::Axles,
            36 => Choices::Names(1292, 1296, 20),
            37 => Choices::Names(1496, 1500, 20),
            38 => Choices::Names(1700, 1704, 20),
            39..=43 => Choices::Fixed(TIGHT),
            44 => Choices::Range(1904),
            45 => Choices::Range(1920),
            46 => Choices::Fixed(&["0", "2", "4"]),
            47 => Choices::Range(2260),
            48 => Choices::Range(2276),
            49 if self.int(7472) != 0 => Choices::Range(2292),
            _ => Choices::Nothing,
        }
    }

    fn count(&self, choices: Choices) -> i32 {
        match choices {
            Choices::Range(at) => {
                let is_there = self.float(at) != 0.0 || self.float(at + 4) != 0.0;
                if is_there { self.int(at + 8) + 1 } else { 0 }
            }
            Choices::Names(count, ..) | Choices::Teeth(count, _) => self.int(count),
            Choices::Ratios => self.int(5804),
            Choices::Axles => self.int(808),
            Choices::Fixed(names) => names.len() as i32,
            Choices::Nothing => 0,
        }
        .max(0)
    }

    fn text(&self, offset: usize, size: usize) -> String {
        let bytes = &self.0[offset..offset + size];
        let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(size);
        crate::ansi::decode(&bytes[..end])
    }

    pub fn name(&self, item: SetupItem, index: i32) -> Option<String> {
        let choices = self.choices(item);
        if !(0..self.count(choices)).contains(&index) {
            return None;
        }
        let nth = index as usize;
        Some(match choices {
            Choices::Range(_) => {
                let text = format!("{:.4}", self.value(item, index)?);
                let text = text.trim_end_matches('0').trim_end_matches('.');
                if text == "-0" { "0" } else { text }.to_owned()
            }
            Choices::Names(_, first, apart) => self.text(first + apart * nth, apart.min(100)),
            Choices::Teeth(_, first) => self.int(first + 4 * nth).to_string(),
            Choices::Ratios => {
                let pair = 5808 + 8 * nth;
                format!("{}/{}", self.int(pair), self.int(pair + 4))
            }
            Choices::Axles => {
                let axle = 812 + 24 * nth;
                format!("{} mm {}", self.int(axle), self.text(axle + 4, 20))
            }
            Choices::Fixed(names) => names[nth].to_owned(),
            Choices::Nothing => return None,
        })
    }

    /// The number behind an index of an item with a range.
    fn value(&self, item: SetupItem, index: i32) -> Option<f32> {
        match self.choices(item) {
            Choices::Range(at) => Some(self.float(at) + self.float(at + 4) * index as f32),
            _ => None,
        }
    }

    pub fn set_count(&self) -> i32 {
        self.count(self.choices(SetupItem::TYRE_SET))
    }

    pub fn type_of_set(&self, set: i32) -> i32 {
        self.int(5704 + 4 * set as usize)
    }

    pub fn gears(&self) -> usize {
        self.int(GEARS).clamp(0, MOST_GEARS as i32) as usize
    }

    /// The index that a new kart starts with, for items with a range.
    pub fn default_index(&self, item: SetupItem) -> i32 {
        match self.choices(item) {
            Choices::Range(at) => self.int(at + 12),
            _ => 0,
        }
    }

    /// Whether a setup's choice for an item is one of the kart's. What the kart doesn't have, it
    /// ignores.
    pub fn offers(&self, record: &Record, item: SetupItem) -> bool {
        let count = self.count(self.choices(item));
        count == 0 || (0..count).contains(&record[item.0 as usize])
    }

    /// Puts the changes into a record, if the kart offers all of them.
    fn change(&self, record: &mut Record, changes: &[SetupChange]) -> Result<(), String> {
        for SetupChange { item, index } in changes {
            let count = self.count(self.choices(*item));
            if count == 0 {
                return Err(format!("the kart has no {item:?} to choose"));
            }
            if !(0..count).contains(index) {
                let last = count - 1;
                return Err(format!("{item:?} goes from 0 to {last}, not to {index}"));
            }
            record[item.0 as usize] = *index;
        }
        let tyre_type = record[SetupItem::TYRE_TYPE.0 as usize];
        let set = &mut record[SetupItem::TYRE_SET.0 as usize];
        let sets = self.count(self.choices(SetupItem::TYRE_SET));
        if sets > 0 && self.type_of_set((*set).clamp(0, sets - 1)) != tyre_type {
            if has(changes, SetupItem::TYRE_SET) {
                return Err("the tyre set is of another type".to_owned());
            }
            *set = (0..sets)
                .find(|set| self.type_of_set(*set) == tyre_type)
                .ok_or("there is no set of that tyre type")?;
        }
        Ok(())
    }
}

fn has(changes: &[SetupChange], item: SetupItem) -> bool {
    changes.iter().any(|change| change.item == item)
}

pub fn record(vehicle: Vehicle) -> Record {
    let mut record = [0; ITEM_COUNT];
    // SAFETY: the vehicle exists, and the engine writes this many numbers.
    unsafe { game::engine()(READ, vehicle.handle, record.as_mut_ptr()) };
    record
}

/// The setup with the player's notes and the garage's switches, as the engine saves it.
pub fn full_record(vehicle: Vehicle) -> [i32; FULL_COUNT] {
    // SAFETY: static data of this size.
    let mut full: [i32; FULL_COUNT] = unsafe { game::read(GAME_COPY) };
    full[..ITEM_COUNT].copy_from_slice(&record(vehicle));
    full
}

pub fn item(kart: i32, item: SetupItem) -> Option<SetupChoices> {
    let vehicle = vehicle::find(kart).ok()?;
    let record = record(vehicle);
    let description = Description::new(vehicle, &record);
    let choices = description.choices(item);
    let count = description.count(choices);
    let (minimum, step) = match choices {
        Choices::Range(at) => (description.float(at), description.float(at + 4)),
        _ => (0.0, 0.0),
    };
    (count > 0).then(|| SetupChoices {
        index: record[item.0 as usize],
        count,
        minimum,
        step,
    })
}

pub fn choice(kart: i32, item: SetupItem, index: i32) -> Option<String> {
    let vehicle = vehicle::find(kart).ok()?;
    Description::new(vehicle, &record(vehicle)).name(item, index)
}

/// Whether the player may choose an item in the garage. Another tyre set of the same type is always
/// allowed, and one of another type needs a change of the type too.
fn is_free(rules: &EventRules, item: SetupItem) -> bool {
    !rules.has_fixed_setup
        || match item {
            SetupItem::FUEL => rules.can_change_fuel,
            SetupItem::FRONT_SPROCKET | SetupItem::REAR_SPROCKET => rules.can_change_final_ratio,
            SetupItem::TYRE_TYPE
            | SetupItem::PRESSURE_FRONT_LEFT
            | SetupItem::PRESSURE_FRONT_RIGHT
            | SetupItem::PRESSURE_REAR_LEFT
            | SetupItem::PRESSURE_REAR_RIGHT => rules.can_change_tyres,
            SetupItem::TYRE_SET => true,
            _ => false,
        }
}

fn check_rules(rules: &EventRules, changes: &[SetupChange]) -> Result<(), String> {
    let fixed = changes.iter().find(|change| !is_free(rules, change.item));
    fixed.map_or(Ok(()), |change| {
        Err(format!(
            "the event has a fixed setup with its own {:?}",
            change.item
        ))
    })
}

fn is_players(kart: i32) -> bool {
    state::player_vehicle().is_some_and(|(number, _)| number == kart)
}

/// The rules for the setup of a kart. The karts of scripts are only in this game and have none.
fn rules_for(kart: i32) -> Option<EventRules> {
    is_players(kart).then(settings::rules).flatten()
}

/// Whether the event leaves an item of a kart's setup free.
pub fn leaves_free(kart: i32, item: SetupItem) -> bool {
    rules_for(kart).is_none_or(|rules| is_free(&rules, item))
}

pub fn change(kart: i32, changes: &[SetupChange]) -> Result<(), Refusal> {
    let vehicle = vehicle::find(kart)?;
    if let Some(rules) = rules_for(kart) {
        check_rules(&rules, changes)?;
    }
    let mut record = record(vehicle);
    let mut types = record;
    for change in changes {
        if change.item == SetupItem::TYRE_TYPE {
            types[change.item.0 as usize] = change.index;
        }
    }
    let mut description = Description::new(vehicle, &record);
    if types != record {
        // Only with a type that the kart has
        description
            .change(&mut types, &[])
            .map_err(Refusal::Failed)?;
        description = Description::new(vehicle, &types);
    }
    description
        .change(&mut record, changes)
        .map_err(Refusal::Failed)?;

    let fuel: f64 = vehicle.read(FUEL);
    let pressures: [f32; 4] = PRESSURES.map(|place| vehicle.read(place));
    // SAFETY: the vehicle exists, and every index is one that the kart offers.
    unsafe { game::engine()(APPLY, vehicle.handle, record.as_ptr()) };
    if !has(changes, SetupItem::FUEL) {
        // The engine has filled the tank
        vehicle.write(FUEL, fuel);
    }
    let brings_pressures = |change: &SetupChange| {
        let item = change.item;
        item == SetupItem::TYRE_TYPE || item == SetupItem::TYRE_SET || (29..=32).contains(&item.0)
    };
    if !changes.iter().any(brings_pressures) {
        // The engine has set those of the setup, which a script may have changed since
        for (place, pressure) in PRESSURES.into_iter().zip(pressures) {
            vehicle.write(place, pressure);
        }
    }

    // What the engine only takes over when it places the kart
    for change in changes {
        let value = description.value(change.item, change.index);
        match (change.item, value) {
            (SetupItem::BRAKE_BIAS, Some(value)) => {
                // SAFETY: the vehicle exists, and the call takes one number.
                unsafe { game::engine()(BRAKE_BIAS, vehicle.handle, f64::from(value)) };
            }
            (SetupItem::RADIATOR_COVER, Some(value)) => {
                // SAFETY: as above.
                unsafe { game::engine()(RADIATOR_COVER, vehicle.handle, f64::from(value)) };
            }
            (SetupItem::IDLE, Some(value)) => vehicle.write(IDLE, value),
            (SetupItem::CARBURETTOR, Some(value)) => vehicle.write(CARBURETTOR, value),
            _ => {}
        }
    }
    if has(changes, SetupItem::FRONT_SPROCKET) || has(changes, SetupItem::REAR_SPROCKET) {
        let teeth = |first: usize, item: SetupItem| {
            f64::from(description.int(first + 4 * record[item.0 as usize].max(0) as usize))
        };
        let rear = teeth(7016, SetupItem::REAR_SPROCKET);
        if rear > 0.0 {
            vehicle.write(SPROCKETS, teeth(6612, SetupItem::FRONT_SPROCKET) / rear);
        }
    }

    if !is_players(kart) {
        return Ok(());
    }
    // The garage opens with the game's copy, and the others learn about it from the network
    // SAFETY: static data with room for the record, which starts the longer one that is sent.
    unsafe {
        game::write(GAME_COPY, record);
        if let Some(entity) = state::player_entity() {
            let copy = (game::base() + GAME_COPY) as *const i32;
            game::engine()(SEND, entity, GAME_COPY_SIZE, copy);
        }
    }
    Ok(())
}

// ---- What a kart is built for ----

impl Description {
    fn info(&self) -> KartInfo {
        const DRIVE: usize = 7444;
        let speed = |offset: usize| self.float(offset) * 60.0;
        let limiters = self.int(7452);
        let is_electric = self.int(0) != 0;
        let last = self.count(self.choices(SetupItem::FUEL)) - 1;
        let fullest = self.value(SetupItem::FUEL, last).unwrap_or(0.0);
        KartInfo {
            is_electric,
            has_clutch: self.int(DRIVE) != 0,
            gears: self.int(GEARS),
            idle_rpm: speed(7448),
            shift_rpm: speed(7468),
            max_rpm: speed(7464),
            limiter_rpm: if limiters > 0 { speed(7456) } else { 0.0 },
            best_temperature: self.float(7476),
            alarm_temperatures: [self.float(7480), self.float(7484)],
            // An electric kart has the choices of fuel too
            tank: if is_electric { 0.0 } else { fullest },
        }
    }
}

/// Reads the description of a kart that is there, if the game has one.
fn describe(kart: i32) -> Option<Description> {
    let mut description = Description([0; DESCRIPTION_SIZE]);
    let out = description.0.as_mut_ptr();
    // SAFETY: the handle comes from the game, which answers 1 if there is nothing behind it, and
    // the engine writes a description of this size. Without a record the pressures are for the
    // tyres on the kart.
    let failed = unsafe {
        if kart < 0 {
            let vehicle = vehicle::find(kart).ok()?;
            game::engine()(DESCRIBE, vehicle.handle, std::ptr::null::<i32>(), out)
        } else {
            game::engine()(DESCRIBE_OTHER, state::description(kart)?, out)
        }
    };
    (failed == 0).then_some(description)
}

pub fn kart_info(kart: i32) -> Option<KartInfo> {
    describe(kart).map(|description| description.info())
}

pub fn torque_curve(kart: i32) -> Vec<TorquePoint> {
    let vehicle = if kart < 0 {
        vehicle::find(kart).ok()
    } else {
        state::description(kart).and_then(Vehicle::from_description)
    };
    vehicle.map(Vehicle::torque_curve).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kart with two tyre types of two sets each, camber, and no gearbox.
    fn description() -> Description {
        let mut description = Description([0; DESCRIPTION_SIZE]);
        let mut put = |offset: usize, bytes: &[u8]| {
            description.0[offset..offset + bytes.len()].copy_from_slice(bytes);
        };
        put(272, &(-2.0_f32).to_le_bytes());
        put(276, &0.4_f32.to_le_bytes());
        put(280, &7_i32.to_le_bytes());
        put(2308, &2_i32.to_le_bytes());
        put(2312, b"Medium");
        put(2460, b"Wet");
        put(3200, &4_i32.to_le_bytes());
        for (set, tyre_type) in [0_i32, 0, 1, 1].into_iter().enumerate() {
            put(5704 + 4 * set, &tyre_type.to_le_bytes());
        }
        description
    }

    fn change(item: SetupItem, index: i32) -> SetupChange {
        SetupChange { item, index }
    }

    #[test]
    fn tells_what_a_kart_is_built_for() {
        let mut description = Description([0; DESCRIPTION_SIZE]);
        let mut put = |offset: usize, bytes: [u8; 4]| {
            description.0[offset..offset + 4].copy_from_slice(&bytes);
        };
        // From 1 l in steps of 0.5 l
        put(8, 1_f32.to_le_bytes());
        put(12, 0.5_f32.to_le_bytes());
        put(16, 16_i32.to_le_bytes());
        put(7440, 6_i32.to_le_bytes());
        put(7456, 250_f32.to_le_bytes());
        put(7468, 200_f32.to_le_bytes());
        let info = description.info();
        assert_eq!((info.gears, info.shift_rpm, info.tank), (6, 12_000.0, 9.0));
        // The speed of a limiter that isn't there
        assert_eq!(info.limiter_rpm, 0.0);
        // Electric karts have the choices of fuel too
        description.0[0] = 1;
        assert_eq!(description.info().tank, 0.0);
    }

    #[test]
    fn a_fixed_setup_leaves_free_what_the_server_says() {
        let free = |rules: EventRules| -> Vec<_> {
            let items = SetupItem::ALL.iter().copied();
            items.filter(|item| is_free(&rules, *item)).collect()
        };
        assert_eq!(free(EventRules::default()), SetupItem::ALL);
        let fixed = EventRules {
            has_fixed_setup: true,
            ..EventRules::default()
        };
        assert_eq!(free(fixed), [SetupItem::TYRE_SET]);
        let fuel = EventRules {
            can_change_fuel: true,
            ..fixed
        };
        assert_eq!(free(fuel), [SetupItem::FUEL, SetupItem::TYRE_SET]);
        let final_ratio = EventRules {
            can_change_final_ratio: true,
            ..fixed
        };
        let sprockets = [SetupItem::FRONT_SPROCKET, SetupItem::REAR_SPROCKET];
        assert_eq!(free(final_ratio)[..2], sprockets);
        let tyres = EventRules {
            can_change_tyres: true,
            ..fixed
        };
        let tyre_items = [26, 27, 29, 30, 31, 32].map(SetupItem);
        assert_eq!(free(tyres), tyre_items);

        let set = change(SetupItem::TYRE_SET, 1);
        assert_eq!(check_rules(&fixed, &[set]), Ok(()));
        let error = check_rules(&fixed, &[set, change(SetupItem::TOE, 1)]).unwrap_err();
        assert!(error.contains("TOE"), "{error}");
    }

    #[test]
    fn names_the_choices() {
        let description = description();
        let name = |item, index| description.name(item, index);
        assert_eq!(name(SetupItem::TYRE_TYPE, 1).as_deref(), Some("Wet"));
        assert_eq!(name(SetupItem::TYRE_TYPE, 2), None);
        assert_eq!(name(SetupItem::CAMBER_LEFT, 3).as_deref(), Some("-0.8"));
        assert_eq!(name(SetupItem::FLOOR_PAN, 1).as_deref(), Some("loose"));
        assert_eq!(name(SetupItem::GEAR_1, 0), None);
    }

    #[test]
    fn another_tyre_type_brings_a_set_of_its_own() {
        let mut record = [0; ITEM_COUNT];
        let wet = change(SetupItem::TYRE_TYPE, 1);
        description().change(&mut record, &[wet]).unwrap();
        assert_eq!((record[26], record[27]), (1, 2));
        let other_set = change(SetupItem::TYRE_SET, 1);
        assert!(description().change(&mut record, &[other_set]).is_err());
    }

    #[test]
    fn knows_whether_a_setup_fits_the_kart() {
        let offers = |item: SetupItem, index: i32| {
            let mut record = [0; ITEM_COUNT];
            record[item.0 as usize] = index;
            description().offers(&record, item)
        };
        for (item, index) in [
            (SetupItem::TYRE_TYPE, 1),
            (SetupItem::CAMBER_LEFT, 7),
            // The kart has no gears
            (SetupItem::GEAR_1, 5),
        ] {
            assert!(offers(item, index), "{item:?}");
        }
        for (item, index) in [
            (SetupItem::TYRE_TYPE, 2),
            (SetupItem::TYRE_SET, -1),
            (SetupItem::CAMBER_LEFT, 8),
            (SetupItem::FLOOR_PAN, 2),
        ] {
            assert!(!offers(item, index), "{item:?}");
        }
    }

    #[test]
    fn refuses_what_the_kart_does_not_offer() {
        for wrong in [
            change(SetupItem::CAMBER_LEFT, 8),
            change(SetupItem::CAMBER_LEFT, -1),
            change(SetupItem::GEAR_1, 0),
            change(SetupItem(-5), 0),
            change(SetupItem(99), 0),
        ] {
            let mut record = [0; ITEM_COUNT];
            assert!(description().change(&mut record, &[wrong]).is_err());
        }
    }
}
