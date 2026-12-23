//! What karts touch. Read from the engine's own lists, whose layouts are in
//! `docs/research/physics-worlds.md`, "Current contacts" and "Hit records". The engine calls that
//! give the same take it away from the game, so they aren't used.

use std::cell::RefCell;

use krp_script_hook_host::bytes::{float, int, vector};
use krp_script_hook_host::game::EngineCall;
use krp_script_hook_sdk::{Contact, Event, HitKind, Vec3};

use crate::objects::{in_world, remote_object};
use crate::{game, karts, objects, state, vehicle};

// In the physics world
const CONTACTS: usize = 0x60;
const CONTACT_COUNT: usize = 20;
const CONTACT_SIZE: usize = 160;
const OBJECT_COUNT: usize = 0x32C4;
const OBJECTS: usize = 0x32D0;
const OBJECT_SIZE: usize = 64;
const WALLS: usize = 0x3360;
const TIME: usize = 0x6144;
const HIT_COUNT: usize = 0x614C;
const OPEN_HIT_COUNT: usize = 0x6150;
const HITS: usize = 0x6158;
const HIT_SIZE: usize = 36;

/// What the engine notes in a vehicle for the collisions of its body and wheels lies before this.
const VEHICLE_SIZE: usize = 0x37E98;
// In a vehicle: how many parts its bodywork has, followed by their place
const PLAYER_PARTS: usize = 0x23318;
const REMOTE_PARTS: usize = 0x235E8;
// In a part
const PART_SIZE: usize = 0x6E0;
const PART_NOTE: usize = 0x358;
const PART_IS_LOOSE: usize = 0x610;

/// Asks for the contacts of a world: the world, the list, its length, and room for how many.
const ASK: u32 = 417;
const MOST: usize = 3;
/// The game has room for the sparks of this many, and crashes with more.
const MOST_SPARKS: i32 = 10;

/// Lets the game see only as many contacts as it can cope with. Without karts of scripts there are
/// hardly ever that many.
pub fn change(call: &mut EngineCall) {
    if call.id() == ASK && call.argument(MOST) as i32 > MOST_SPARKS {
        call.set_int(MOST, MOST_SPARKS);
    }
}

/// One side of a contact.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Player(i32),
    Kart(i32),
    Object(i32),
    Wall,
}

/// The kart that touches something, what that is and which one.
type Pair = (i32, HitKind, i32);

/// How two things meet; the normal points away from the second one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Meeting {
    point: Vec3,
    normal: Vec3,
    closing_speed: f32,
}

/// A contact of the engine: one part of a kart with one other thing.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Touch {
    pair: Pair,
    /// Stays the same for the same two parts
    id: i32,
    /// For how long, in steps; `0` if they no longer touch
    steps: i32,
    /// The first moment, as long as the game hasn't used it for a sound. It does so whenever it
    /// draws the track, which comes after the hook's look, so even the shortest hit is seen here.
    hit: Option<Meeting>,
    now: Meeting,
}

/// Puts a kart first, and the player's before another one. Also tells whether that swapped them.
fn pair(first: Side, second: Side) -> Option<(Pair, bool)> {
    let of = |kart: i32, other: Side| match other {
        Side::Player(number) | Side::Kart(number) => (kart, HitKind::KART, number),
        Side::Object(index) => (kart, HitKind::OBJECT, index),
        Side::Wall => (kart, HitKind::WALL, 0),
    };
    match (first, second) {
        // A kart and the part that it has just lost
        _ if first == second => None,
        (Side::Player(kart), other) => Some((of(kart, other), false)),
        (other, Side::Player(kart)) => Some((of(kart, other), true)),
        // The same way round every time
        (Side::Kart(first), Side::Kart(second)) if first < second => {
            Some((of(second, Side::Kart(first)), true))
        }
        (Side::Kart(kart), other) => Some((of(kart, other), false)),
        (other, Side::Kart(kart)) => Some((of(kart, other), true)),
        _ => None,
    }
}

impl Meeting {
    /// The engine's speed is negative while the two approach.
    fn read(entry: &[u8], point: usize, normal: usize, speed: usize, is_swapped: bool) -> Self {
        let sign = if is_swapped { -1.0 } else { 1.0 };
        Self {
            point: vector(entry, point),
            normal: vector(entry, normal) * sign,
            closing_speed: -float(entry, speed),
        }
    }

    fn contact(self, (number, kind, other): Pair) -> Contact {
        Contact {
            number,
            kind,
            other,
            point: self.point,
            normal: self.normal,
            closing_speed: self.closing_speed,
        }
    }
}

impl Touch {
    /// An entry of the engine's list; nothing if it isn't in use. Of the sides it wants to know
    /// whether that is a part that has just broken off.
    fn decode(
        entry: &[u8; CONTACT_SIZE],
        side: impl Fn(usize) -> Option<(Side, bool)>,
    ) -> Option<Self> {
        /// The first moment, kept for the game's sounds
        const FIRST: usize = 0x74;
        let steps = int(entry, 0x14);
        let has_hit = int(entry, FIRST) != 0;
        if steps == 0 && !has_hit {
            return None;
        }
        let place = |offset: usize| {
            let bytes = entry[offset..offset + 8].try_into().unwrap_or_default();
            usize::from_le_bytes(bytes)
        };
        let [(first, first_broke), (second, second_broke)] = [side(place(0))?, side(place(8))?];
        let (pair, is_swapped) = pair(first, second)?;
        let has_broken = first_broke || second_broke;
        Some(Self {
            pair,
            id: int(entry, 0x10),
            // What the part touches now is no longer up to the kart
            steps: if has_broken { 0 } else { steps },
            hit: has_hit
                .then(|| Meeting::read(entry, FIRST + 0xC, FIRST + 0x18, FIRST + 0x24, is_swapped)),
            now: Meeting::read(entry, 0x28, 0x34, 0x24, is_swapped),
        })
    }
}

/// The hardest one.
fn hardest(meetings: impl Iterator<Item = Meeting>) -> Option<Meeting> {
    meetings.max_by(|a, b| a.closing_speed.total_cmp(&b.closing_speed))
}

/// What has begun and ended for one pair since the last look.
fn changes(pair: Pair, before: &[Touch], now: &[Touch]) -> Vec<Event> {
    let of = |list: &[Touch]| -> Vec<Touch> {
        let own = list.iter().filter(|touch| touch.pair == pair);
        own.copied().collect()
    };
    let (before, now) = (of(before), of(now));
    let touches = |list: &[Touch]| list.iter().any(|touch| touch.steps > 0);
    let old = |touch: &Touch| before.iter().find(|old| old.id == touch.id);
    let new_hit = |touch: &Touch| {
        let known = old(touch).and_then(|old| old.hit);
        touch.hit.filter(|hit| known != Some(*hit))
    };
    let has_bounced = |touch: &Touch| {
        let old = old(touch).filter(|old| old.steps > 0);
        old.is_some_and(|old| new_hit(touch).is_some() || old.steps > touch.steps)
    };
    let goes_on = now
        .iter()
        .any(|touch| touch.steps > 0 && !has_bounced(touch));
    if touches(&before) && goes_on {
        return vec![];
    }
    let ended = Event::ContactEnded {
        number: pair.0,
        kind: pair.1,
        other: pair.2,
    };
    let hit = hardest(now.iter().filter_map(new_hit));
    // In the pit the game makes no sounds, so an old first moment can hide a new one
    let begun = hit.or_else(|| {
        let touching = now.iter().filter(|touch| touch.steps > 0);
        hardest(touching.map(|touch| touch.now))
    });
    let mut events = vec![];
    if touches(&before) {
        events.push(ended);
    }
    if let Some(begun) = begun {
        events.push(Event::Contact(begun.contact(pair)));
        if !touches(&now) {
            events.push(ended);
        }
    }
    events
}

fn all_changes(before: &[Touch], now: &[Touch]) -> Vec<Event> {
    let mut pairs = vec![];
    for touch in before.iter().chain(now) {
        if !pairs.contains(&touch.pair) {
            pairs.push(touch.pair);
        }
    }
    pairs
        .into_iter()
        .flat_map(|pair| changes(pair, before, now))
        .collect()
}

/// A part of a kart's bodywork, which the engine notes on its own.
struct Part {
    place: usize,
    side: Side,
    is_loose: bool,
}

/// # Safety
/// There must be a vehicle at this place, with its parts at this offset.
unsafe fn parts(vehicle: usize, offset: usize, side: Side) -> Vec<Part> {
    // As many as the engine's state of a vehicle has room for
    const MOST: i32 = 15;
    // SAFETY: guaranteed by the caller; the list has as many parts as it says.
    unsafe {
        let count = (vehicle + offset) as *const i32;
        let list = ((vehicle + offset + 8) as *const usize).read_unaligned();
        let count = if list == 0 { 0 } else { count.read_unaligned() };
        (0..count.clamp(0, MOST) as usize)
            .map(|index| list + PART_SIZE * index)
            .map(|part| Part {
                place: part + PART_NOTE,
                side,
                is_loose: ((part + PART_IS_LOOSE) as *const i32).read_unaligned() != 0,
            })
            .collect()
    }
}

/// Everything in the world that can touch something, by where the engine notes it.
struct Sides {
    vehicles: Vec<(usize, Side)>,
    parts: Vec<Part>,
    walls: usize,
    objects: usize,
    object_count: usize,
}

impl Sides {
    fn new() -> Self {
        let player = state::player_vehicle().map(|(number, _)| (number, Side::Player(number)));
        let spawned = karts::handles().into_iter();
        let mut vehicles: Vec<_> = player
            .into_iter()
            .chain(spawned.map(|(number, _)| (number, Side::Kart(number))))
            .filter_map(|(number, side)| {
                // What a kart touched when it left the track stays in the list
                let vehicle = vehicle::on_track(number).ok()?;
                Some((vehicle.address(), side))
            })
            .collect();
        // SAFETY: the vehicles are on the track.
        let mut all_parts: Vec<_> = vehicles
            .iter()
            .flat_map(|(vehicle, side)| unsafe { parts(*vehicle, PLAYER_PARTS, *side) })
            .collect();
        for (number, body) in state::remote_bodies() {
            let is_on_track = state::kart_state(number).is_some();
            let Some(object) = remote_object(body).filter(|_| is_on_track) else {
                continue;
            };
            let side = Side::Kart(number);
            vehicles.push((object, side));
            // SAFETY: the engine has just found it.
            all_parts.extend(unsafe { parts(object, REMOTE_PARTS, side) });
        }
        Self {
            vehicles,
            parts: all_parts,
            walls: game::base() + objects::WORLD + WALLS,
            objects: in_world(OBJECTS),
            object_count: in_world::<i32>(OBJECT_COUNT).max(0) as usize,
        }
    }

    /// Also tells whether it is a part that no longer hangs on its kart. The list can still have a
    /// kart that is gone, so nothing is read from the place itself.
    fn find(&self, place: usize) -> Option<(Side, bool)> {
        let part = self.parts.iter().find(|part| part.place == place);
        part.map(|part| (part.side, part.is_loose))
            .or_else(|| Some((self.find_whole(place)?, false)))
    }

    /// The places of the parts that lie around.
    fn loose(&self) -> Vec<usize> {
        let loose = self.parts.iter().filter(|part| part.is_loose);
        loose.map(|part| part.place).collect()
    }

    fn find_whole(&self, place: usize) -> Option<Side> {
        if place == self.walls {
            return Some(Side::Wall);
        }
        let inside = |start: usize, size: usize| (start..start + size).contains(&place);
        if inside(self.objects, OBJECT_SIZE * self.object_count) {
            return Some(Side::Object(((place - self.objects) / OBJECT_SIZE) as i32));
        }
        let mut vehicles = self.vehicles.iter();
        vehicles
            .find(|(start, _)| inside(*start, VEHICLE_SIZE))
            .map(|(_, side)| *side)
    }
}

/// A hit between the karts of two other players, which the engine keeps out of its list.
fn decode_hit(
    hit: &[u8; HIT_SIZE],
    time: i32,
    kart: impl Fn(i32) -> Option<(i32, Vec3)>,
) -> Option<Touch> {
    const REMOTE: i32 = 7;
    if (int(hit, 0), int(hit, 8)) != (REMOTE, REMOTE) {
        return None;
    }
    let (first, first_place) = kart(int(hit, 4))?;
    let (second, second_place) = kart(int(hit, 0xC))?;
    let (pair, is_swapped) = pair(Side::Kart(first), Side::Kart(second))?;
    let away = if is_swapped {
        second_place - first_place
    } else {
        first_place - second_place
    };
    let begun = int(hit, 0x14);
    Some(Touch {
        pair,
        id: begun,
        steps: (time - begun).max(0) + 1,
        hit: None,
        now: Meeting {
            point: (first_place + second_place) * 0.5,
            normal: away * (1.0 / away.length().max(f32::EPSILON)),
            closing_speed: -float(hit, 0x10),
        },
    })
}

fn remote_hits() -> Vec<Touch> {
    let count = in_world::<i32>(HIT_COUNT);
    let open = in_world::<i32>(OPEN_HIT_COUNT);
    // Grows, and moves when it does
    let list: usize = in_world(HITS);
    if list == 0 || !(1..=count).contains(&open) {
        return vec![];
    }
    let remote = state::remote_bodies();
    let kart = |body: i32| {
        let (number, _) = remote.iter().find(|(_, other)| *other == body)?;
        Some((*number, state::kart_state(*number)?.pose.position))
    };
    // The open ones come last
    (count - open..count)
        .filter_map(|index| {
            // SAFETY: the list has this many hits.
            let hit = unsafe {
                ((list + HIT_SIZE * index as usize) as *const [u8; HIT_SIZE]).read_unaligned()
            };
            decode_hit(&hit, in_world(TIME), kart)
        })
        .collect()
}

/// Everything that karts touch, or have touched since the game last drew the track. A part that has
/// come off counts as long as `loose` hasn't it, for the hit that broke it.
fn touches(loose: &mut Vec<usize>) -> Vec<Touch> {
    if !state::has_sessions() {
        return vec![];
    }
    let entries: [[u8; CONTACT_SIZE]; CONTACT_COUNT] = in_world(CONTACTS);
    let sides = Sides::new();
    let mut touches: Vec<_> = entries
        .iter()
        .filter_map(|entry| {
            let find = |place| sides.find(place).filter(|_| !loose.contains(&place));
            Touch::decode(entry, find)
        })
        .collect();
    *loose = sides.loose();
    touches.extend(remote_hits());
    touches
}

/// A replay of the running session shows the karts elsewhere.
fn is_in_replay() -> bool {
    state::has_sessions() && state::is_replay(&state::screen())
}

/// What a kart touches right now.
pub fn contacts(kart: i32) -> Vec<Contact> {
    if is_in_replay() {
        return vec![];
    }
    let touching = touches(&mut vec![])
        .into_iter()
        .filter(|touch| touch.steps > 0);
    let seen_by_kart = touching.filter_map(|touch| {
        let contact = touch.now.contact(touch.pair);
        if contact.number == kart {
            return Some(contact);
        }
        (contact.kind == HitKind::KART && contact.other == kart).then(|| Contact {
            number: kart,
            other: contact.number,
            normal: contact.normal * -1.0,
            ..contact
        })
    });
    seen_by_kart.collect()
}

thread_local! {
    /// What touched at the last look, and which parts were loose.
    static WATCHED: RefCell<(Vec<Touch>, Vec<usize>)> = const { RefCell::new((vec![], vec![])) };
}

/// Looks for what has begun and ended. For every frame, after the physics and before the game draws.
pub fn watch() -> Vec<Event> {
    if is_in_replay() {
        return vec![];
    }
    WATCHED.with_borrow_mut(|(watched, loose)| {
        let now = touches(loose);
        let events = all_changes(watched, &now);
        *watched = now;
        events
    })
}

pub fn close() {
    WATCHED.take();
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYER: usize = 100;
    /// A part that has just come off the player's kart.
    const BROKEN: usize = 150;
    const WALL: usize = 200;
    const SPAWNED: usize = 300;

    fn side(place: usize) -> Option<(Side, bool)> {
        match place {
            PLAYER => Some((Side::Player(7), false)),
            BROKEN => Some((Side::Player(7), true)),
            WALL => Some((Side::Wall, false)),
            SPAWNED => Some((Side::Kart(-3), false)),
            _ => None,
        }
    }

    /// An entry of the engine: the two sides, the steps, and the speed of a first moment.
    fn entry(sides: [usize; 2], steps: i32, first: Option<f32>) -> [u8; CONTACT_SIZE] {
        let mut entry = [0; CONTACT_SIZE];
        let mut put = |offset: usize, bytes: &[u8]| {
            entry[offset..offset + bytes.len()].copy_from_slice(bytes);
        };
        put(0, &sides[0].to_le_bytes());
        put(8, &sides[1].to_le_bytes());
        put(0x10, &123_i32.to_le_bytes());
        put(0x14, &steps.to_le_bytes());
        put(0x34, &1_f32.to_le_bytes());
        if let Some(speed) = first {
            put(0x74, &1_i32.to_le_bytes());
            put(0x74 + 0x18, &1_f32.to_le_bytes());
            put(0x74 + 0x24, &(-speed).to_le_bytes());
        }
        entry
    }

    fn touch(entry: &[u8; CONTACT_SIZE]) -> Vec<Touch> {
        Touch::decode(entry, side).into_iter().collect()
    }

    fn at_wall(steps: i32, first: Option<f32>) -> Vec<Touch> {
        touch(&entry([PLAYER, WALL], steps, first))
    }

    /// The speeds of what begins, and nothing for what ends.
    fn show(before: &[Touch], now: &[Touch]) -> Vec<Option<f32>> {
        all_changes(before, now)
            .iter()
            .map(|event| match event {
                Event::Contact(contact) => Some(contact.closing_speed),
                Event::ContactEnded { .. } => None,
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_players_kart_comes_first_and_is_pushed_away() {
        let normal = |sides| touch(&entry(sides, 5, None))[0].now.normal.x;
        assert_eq!(normal([PLAYER, WALL]), 1.0);
        assert_eq!(normal([WALL, PLAYER]), -1.0);
        let pair = |sides| touch(&entry(sides, 5, None))[0].pair;
        assert_eq!(pair([SPAWNED, PLAYER]), (7, HitKind::KART, -3));
        assert_eq!(pair([PLAYER, SPAWNED]), (7, HitKind::KART, -3));
        assert_eq!(pair([WALL, SPAWNED]), (-3, HitKind::WALL, 0));
    }

    #[test]
    fn a_kart_that_is_gone_touches_nothing() {
        assert!(touch(&entry([400, WALL], 5, None)).is_empty());
        assert!(touch(&entry([PLAYER, WALL], 0, None)).is_empty());
    }

    #[test]
    fn a_contact_begins_and_ends_once() {
        let first = at_wall(3, Some(5.0));
        assert_eq!(show(&[], &first), [Some(5.0)]);
        // The game has drawn, or it hasn't
        assert!(show(&first, &at_wall(8, None)).is_empty());
        assert!(show(&first, &at_wall(8, Some(5.0))).is_empty());
        assert_eq!(show(&at_wall(8, None), &[]), [None]);
    }

    #[test]
    fn a_hit_shorter_than_a_frame_begins_and_ends() {
        let over = at_wall(0, Some(5.0));
        assert_eq!(show(&[], &over), [Some(5.0), None]);
        // The game keeps the first moment while it doesn't draw
        assert!(show(&over, &over).is_empty());
    }

    #[test]
    fn a_bounce_between_two_looks_is_a_new_contact() {
        let sliding = at_wall(50, None);
        assert_eq!(show(&sliding, &at_wall(3, Some(2.0))), [None, Some(2.0)]);
        assert_eq!(
            show(&sliding, &at_wall(0, Some(2.0))),
            [None, Some(2.0), None]
        );
        // In the pit, where the old first moment is still there
        let old = at_wall(50, Some(5.0));
        assert_eq!(show(&old, &at_wall(3, Some(5.0))).len(), 2);
    }

    #[test]
    fn the_hit_that_breaks_a_part_off_counts() {
        let broken = |steps, first| touch(&entry([BROKEN, WALL], steps, first));
        assert_eq!(show(&[], &broken(3, Some(9.0))), [Some(9.0), None]);
        // What the part then does on its own doesn't
        assert!(show(&[], &broken(3, None)).is_empty());
    }

    #[test]
    fn several_parts_of_a_kart_are_one_contact() {
        let mut both = at_wall(3, Some(2.0));
        both.push(Touch {
            id: 124,
            hit: Some(Meeting {
                closing_speed: 6.0,
                ..both[0].now
            }),
            ..both[0]
        });
        assert_eq!(show(&[], &both), [Some(6.0)]);
        // Another part goes on touching
        let mut other = at_wall(1, Some(1.0));
        other[0].id = 125;
        assert!(show(&both, &other).is_empty());
        let one_left = at_wall(9, None);
        assert!(show(&both, &one_left).is_empty());
        assert_eq!(show(&one_left, &[]), [None]);
    }

    #[test]
    fn a_hit_between_two_others_lasts_as_long_as_its_record() {
        let mut hit = [0; HIT_SIZE];
        let speed = (-9.0_f32).to_bits() as i32;
        let record = [7, 40, 7, 41, speed, 1000, 1, 1200, 0];
        for (place, value) in hit.as_chunks_mut::<4>().0.iter_mut().zip(record) {
            *place = value.to_le_bytes();
        }
        let kart = |body| match body {
            40 => Some((12, Vec3::new(0.0, 0.0, 0.0))),
            41 => Some((77, Vec3::new(0.0, 0.0, 2.0))),
            _ => None,
        };
        let look = |time| vec![decode_hit(&hit, time, kart).unwrap()];
        let contact = look(1010)[0].now.contact(look(1010)[0].pair);
        assert_eq!((contact.number, contact.other), (77, 12));
        assert_eq!((contact.point.z, contact.normal.z), (1.0, 1.0));
        assert_eq!(show(&[], &look(1010)), [Some(9.0)]);
        assert!(show(&look(1010), &look(1500)).is_empty());
        assert_eq!(show(&look(1500), &[]), [None]);
        // Hits with the player's kart are in the other list
        hit[0] = 6;
        assert!(decode_hit(&hit, 1010, kart).is_none());
    }

    #[test]
    fn without_the_game_nothing_is_touched() {
        assert!(contacts(7).is_empty() && watch().is_empty());
    }
}
