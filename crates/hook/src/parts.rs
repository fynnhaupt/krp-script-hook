//! The parts of karts that a crash can break off.

use std::cell::RefCell;

use krp_script_hook_sdk::{BodyworkPart, Event};

use crate::{karts, state};

/// The parts of the karts on the track, by race number.
type Karts = Vec<(i32, Vec<BodyworkPart>)>;

thread_local! {
    static WATCHED: RefCell<Karts> = const { RefCell::new(vec![]) };
}

pub fn parts(number: i32) -> Vec<BodyworkPart> {
    state::bodywork_parts(number).unwrap_or_default()
}

/// What has come off since the last look. A kart that is seen for the first time may have lost
/// parts long ago.
fn lost(before: &Karts, now: &Karts) -> Vec<Event> {
    let mut events = vec![];
    for (number, parts) in now {
        let Some((_, old)) = before.iter().find(|(other, _)| other == number) else {
            continue;
        };
        for (part, old) in parts.iter().zip(old) {
            if part.came_off && !old.came_off && part.name == old.name {
                events.push(Event::PartLost {
                    number: *number,
                    name: part.name,
                });
            }
        }
    }
    events
}

/// For every frame.
pub fn watch() -> Vec<Event> {
    let drivers = state::connected();
    // A replay of the running session shows the karts as they were
    if !drivers.is_empty() && state::is_replay(&state::screen()) {
        return vec![];
    }
    let spawned = karts::handles().into_iter().map(|(number, _)| number);
    let now: Karts = drivers
        .into_iter()
        .chain(spawned)
        .filter_map(|number| Some((number, state::bodywork_parts(number)?)))
        .collect();
    WATCHED.with_borrow_mut(|watched| {
        let events = lost(watched, &now);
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

    fn kart(number: i32, came_off: [bool; 2]) -> (i32, Vec<BodyworkPart>) {
        let part = |(name, came_off): (&str, bool)| BodyworkPart {
            name: name.into(),
            came_off,
            ..BodyworkPart::default()
        };
        let parts = ["fbumper", "rbumper"].into_iter().zip(came_off);
        (number, parts.map(part).collect())
    }

    #[test]
    fn tells_a_part_once_when_it_comes_off() {
        let whole = vec![kart(7, [false, false])];
        let broken = vec![kart(7, [false, true])];
        let events = lost(&whole, &broken);
        assert!(matches!(
            events[..],
            [Event::PartLost { number: 7, name }] if name == "rbumper"
        ));
        assert!(lost(&broken, &broken).is_empty());
        // The kart was made whole again
        assert!(lost(&broken, &whole).is_empty());
    }

    #[test]
    fn what_a_new_kart_has_lost_before_is_not_told() {
        assert!(lost(&vec![kart(7, [false; 2])], &vec![kart(8, [true; 2])]).is_empty());
    }
}
