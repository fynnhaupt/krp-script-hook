//! Keeps data from clients out that the server can't take. The game copies it into two places of a
//! fixed size, and trusts the size that the packet gives: any changed client could crash the server.
//! See `docs/research/network.md`, "Data of a script".

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::c_int;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use krp_script_hook_host::bytes::int;
use krp_script_hook_host::{game, log, protect};

/// The most that the handler of the game event for data takes.
pub const MOST_DATA: usize = 1000;

/// Handles a packet of a client.
const HANDLER: usize = 0x30A200;
const HANDLER_START: [u8; 14] = [
    0x40, 0x56, 0x41, 0x54, 0xB8, 0x68, 0x16, 0x00, 0x00, 0xE8, 0x82, 0x74, 0x07, 0x00,
];
/// The function that the start calls, which makes room on the stack
const PROBE_STACK: usize = 0x381690;

/// The packet with data for the server or for another client: the target, the kind, the size, and
/// then the data
const DATA: i32 = 0x1F;
const HEAD: usize = 16;

/// How many clients are named in the log for this, at most
const MOST_LOGGED: usize = 100;

/// What the game reads a packet with.
#[repr(C)]
struct Reader {
    data: *const u8,
    room: c_int,
    size: c_int,
    position: c_int,
}

type Handler = unsafe extern "C" fn(*mut c_int, *mut Reader) -> i64;

static HANDLER_BEFORE: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static LOGGED: RefCell<BTreeSet<c_int>> = RefCell::default();
}

/// Puts the check in front of the game's handler.
///
/// # Safety
/// Must run on the main thread of a game that [`game::is_known`].
pub unsafe fn hook() -> Result<(), String> {
    let probe_stack = (game::base() + PROBE_STACK).to_le_bytes();
    // The call goes to an address that is given relative to its place, so the copy reads it from
    // behind itself: `call [rip + 2]`, a jump over the address, the address
    let moved = [
        &HANDLER_START[..9],
        &[0xFF, 0x15, 0x02, 0, 0, 0, 0xEB, 0x08],
        &probe_stack,
    ]
    .concat();
    // SAFETY: guaranteed by the caller; the function has these two arguments.
    let before = unsafe {
        game::detour_moved(
            game::base() + HANDLER,
            &HANDLER_START,
            &moved,
            on_packet as *const () as usize,
        )
    }?;
    HANDLER_BEFORE.store(before, Relaxed);
    Ok(())
}

unsafe extern "C" fn on_packet(client: *mut c_int, reader: *mut Reader) -> i64 {
    let mut is_refused = false;
    protect("a packet", || {
        // SAFETY: the game passes a client, and a reader with this many bytes.
        let (client, packet) = unsafe {
            let Reader {
                data,
                size,
                position,
                ..
            } = *reader;
            let (size, position) = (size.max(0) as usize, position.max(0) as usize);
            let packet = std::slice::from_raw_parts(data, size);
            (*client, packet.get(position..).unwrap_or_default())
        };
        is_refused = !can_take(packet);
        if is_refused {
            note(client);
        }
    });
    if is_refused {
        return 0;
    }
    // SAFETY: the detour stored the original before this could be called.
    unsafe {
        let before: Handler = std::mem::transmute(HANDLER_BEFORE.load(Relaxed));
        before(client, reader)
    }
}

/// Whether the game can handle this packet: other ones than data, and data that is there and not
/// too large. The game itself sends at most 840 bytes, and never none.
fn can_take(packet: &[u8]) -> bool {
    if packet.len() < 4 || int(packet, 0) != DATA {
        return true;
    }
    packet.len() > HEAD
        && usize::try_from(int(packet, 12))
            .is_ok_and(|size| (1..=MOST_DATA.min(packet.len() - HEAD)).contains(&size))
}

/// Logs it once for each client.
fn note(client: c_int) {
    let is_new =
        LOGGED.with_borrow_mut(|logged| logged.len() < MOST_LOGGED && logged.insert(client));
    if is_new {
        log::warning(format!(
            "the player with the number {client} sent data that the server can't take; it is dropped"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(target: i32, kind: i32, size: i32, data: usize) -> Vec<u8> {
        let head = [DATA, target, kind, size].map(i32::to_le_bytes).concat();
        [head, vec![0; data]].concat()
    }

    #[test]
    fn data_up_to_the_games_own_room_passes() {
        for size in [1, 32, 840, 1000] {
            assert!(can_take(&packet(0, 1, size, size as usize)), "{size}");
        }
    }

    #[test]
    fn data_that_is_too_large_is_refused_whatever_its_kind_and_target() {
        for size in [1001, 1112, 1384] {
            for (target, kind) in [(0, 0), (0, 1), (0, 0x4B52), (0, -1), (12, 0)] {
                assert!(!can_take(&packet(target, kind, size, size as usize)));
            }
        }
    }

    #[test]
    fn a_size_that_is_not_that_of_the_data_is_refused() {
        for size in [i32::MIN, -1, 0, 11, 1000, i32::MAX] {
            assert!(!can_take(&packet(0, 1, size, 10)), "{size}");
        }
        let whole = packet(0, 1, 4, 0);
        for size in 4..whole.len() {
            assert!(!can_take(&whole[..size]), "{size} bytes");
        }
    }

    #[test]
    fn other_packets_pass() {
        assert!(can_take(&[]) && can_take(&[0x1F, 0, 0]));
        assert!(can_take(&[&[0x28, 0, 0, 0][..], &[0xFF; 1384]].concat()));
    }
}
