//! Changes the starting grid of a race; see "The starting grid" in
//! `docs/research/server-scripting.md`.

use std::ffi::c_int;

use krp_script_hook_host::game;
use krp_script_hook_host::results::{Current, MOST_KARTS};
use krp_script_hook_sdk::{EventKind, SessionState};

use crate::{MESSAGE, events, players, sessions};

const PLACES: usize = MOST_KARTS as usize;

/// In the record of a session: the race numbers in the order of the grid
const GRID: usize = 0x24D0;
/// How many of them are there. Behind them are those who had left before the race
const PRESENT: usize = 0x2598;
/// The game has made the grid
const IS_MADE: usize = 0x259C;
/// Two lists that an admin's order leaves behind: by how many places each one was moved
const MOVED: [usize; 2] = [0x2670, 0x2738];

type Numbers = [i32; PLACES];

/// The session message with a new grid. The players' games take it in any state of the race.
#[repr(C)]
struct Message {
    session: i32,
    group: i32,
    grid: Numbers,
    moved: [Numbers; 2],
}
const NEW_GRID: c_int = 10;

/// Puts `first` on the first places of a grid with this many who are there. The others follow in the
/// order they had.
fn reorder(grid: &Numbers, present: usize, first: &[i32]) -> Result<Numbers, String> {
    let (present, left) = grid.split_at(present.min(PLACES));
    for (index, number) in first.iter().enumerate() {
        if !present.contains(number) {
            return Err(format!("no driver on the grid has the number {number}"));
        }
        if first[..index].contains(number) {
            return Err(format!("the number {number} is there twice"));
        }
    }
    let others = present.iter().filter(|number| !first.contains(number));
    let mut places = first.iter().chain(others).chain(left);
    Ok(std::array::from_fn(|_| {
        places.next().copied().unwrap_or_default()
    }))
}

/// Whether the grid can change now. Once karts are on the track, the game disqualifies whoever isn't
/// on his place for 5 seconds.
fn check(state: SessionState, is_made: bool, on_track: Option<i32>) -> Result<(), String> {
    if state != SessionState::PRE_START {
        Err(format!(
            "the grid is only open before the start, in PRE_START, and the race is in {state:?}"
        ))
    } else if !is_made {
        Err("this race has no grid yet".into())
    } else if let Some(number) = on_track {
        Err(format!(
            "the driver with the number {number} is on the track already"
        ))
    } else {
        Ok(())
    }
}

fn race() -> Result<Current, String> {
    if sessions::event_kind() == EventKind::NONE {
        return Err("there is no server".into());
    }
    sessions::race().ok_or_else(|| "only a race has a grid, and none runs".into())
}

pub fn set(first: &[i32]) -> Result<(), String> {
    let race = race()?;
    // SAFETY: the race has a record, in which these are numbers.
    let (grid, present, is_made, moved): (Numbers, i32, i32, [Numbers; 2]) = unsafe {
        (
            race.read_record(GRID),
            race.read_record(PRESENT),
            race.read_record(IS_MADE),
            MOVED.map(|list| race.read_record(list)),
        )
    };
    let on_track = players::on_track().map(|player| player.number);
    check(race.step().2, is_made != 0, on_track)?;
    let new_grid = reorder(&grid, present.max(0) as usize, first)?;
    let message = Message {
        session: race.session,
        group: race.group,
        grid: new_grid,
        moved,
    };
    // SAFETY: the server sends a message of this kind from a place like this one.
    let failed = unsafe {
        game::engine()(
            MESSAGE as c_int,
            events::NEWS,
            NEW_GRID,
            &raw const message,
            size_of::<Message>() as c_int,
        ) != 0
    };
    if failed {
        return Err("the game didn't send the grid to the players".into());
    }
    // SAFETY: as above.
    unsafe { race.write_record(GRID, new_grid) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(numbers: &[i32]) -> Numbers {
        std::array::from_fn(|place| numbers.get(place).copied().unwrap_or_default())
    }

    #[test]
    fn the_named_go_first_and_the_others_keep_their_order() {
        // 9 had left before the race
        let before = grid(&[1, 2, 3, 4, 9]);
        let order = |first: &[i32]| reorder(&before, 4, first).unwrap();
        assert_eq!(order(&[4, 3, 2, 1]), grid(&[4, 3, 2, 1, 9]));
        assert_eq!(order(&[3]), grid(&[3, 1, 2, 4, 9]));
        assert_eq!(order(&[]), before);
        let full: Numbers = std::array::from_fn(|place| place as i32 + 1);
        assert_eq!(reorder(&full, PLACES, &[50]).unwrap()[..2], [50, 1]);
    }

    #[test]
    fn only_those_on_the_grid_have_a_place_and_only_one() {
        let before = grid(&[1, 2, 9]);
        for (first, reason) in [
            (&[2, 5][..], "number 5"),
            (&[9], "number 9"),
            (&[0], "number 0"),
            (&[2, 1, 2], "number 2 is there twice"),
        ] {
            let error = reorder(&before, 2, first).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn the_grid_is_open_until_somebody_drives() {
        assert!(check(SessionState::PRE_START, true, None).is_ok());
        for (state, is_made, on_track, reason) in [
            (SessionState::LIGHTS, true, None, "LIGHTS"),
            (SessionState::GRID_EDIT, true, None, "GRID_EDIT"),
            (SessionState::PRE_START, false, None, "no grid"),
            (SessionState::PRE_START, true, Some(7), "number 7"),
        ] {
            let error = check(state, is_made, on_track).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn the_message_has_the_size_of_the_games_own() {
        assert_eq!(size_of::<Message>(), 608);
    }
}
