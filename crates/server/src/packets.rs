//! Keeps data from clients out that is too large for the server. The game trusts the sizes that a
//! packet gives, first when it takes a packet apart into client messages, then when it copies the
//! data of one into two places of a fixed size: any changed client could crash the server.
//! See `docs/research/network.md`, "Data of a script".
//!
//! A client message is one of the game's own network messages, not a message of a script. Only the
//! one that carries data is checked: others also have sizes and indexes that the game trusts.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::c_int;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use krp_script_hook_host::bytes::int;
use krp_script_hook_host::{game, log, protect};
use krp_script_hook_sdk::server::PlayerId;

use crate::{admins, chat};

/// The most that the handler of the game event for data takes.
pub const MOST_DATA: usize = 1000;

/// Takes a packet of a client apart, if it holds client messages that must arrive, and keeps them
/// until it is their turn. It has the state of the delivery and the packet.
const RECEIVER: usize = 0x2FA940;
const RECEIVER_START: [u8; 14] = [
    0x40, 0x53, 0x56, 0x57, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x8B, 0xF9, 0x48, 0x8B, 0xCA,
];
/// Where the state of the delivery is in the record of a client
const DELIVERY: usize = 0x10F0;
/// The state of the delivery that belongs to no client, but to the connection to the master server
const MASTER_DELIVERY: usize = 0x9A2168;

/// The packet with client messages: its number, then for each the size and the bytes, then -1
const DELIVERED: i32 = 0x3001;
/// The room that the game has for a client message
const MOST_CLIENT_MESSAGE: usize = 1400;

/// Handles a client message.
const HANDLER: usize = 0x30A200;
const HANDLER_START: [u8; 14] = [
    0x40, 0x56, 0x41, 0x54, 0xB8, 0x68, 0x16, 0x00, 0x00, 0xE8, 0x82, 0x74, 0x07, 0x00,
];
/// The function that the start calls, which makes room on the stack
const PROBE_STACK: usize = 0x381690;

/// The client message with data for the server or for another client: the target, the kind, the size, and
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

impl Reader {
    /// # Safety
    /// The reader must be one of the game's, with this many bytes.
    unsafe fn all(&self) -> &[u8] {
        // SAFETY: guaranteed by the caller.
        unsafe { std::slice::from_raw_parts(self.data, self.size.max(0) as usize) }
    }
}

type Receiver = unsafe extern "C" fn(*mut u8, *mut Reader) -> i64;
type Handler = unsafe extern "C" fn(*mut c_int, *mut Reader) -> i64;

static RECEIVER_BEFORE: AtomicUsize = AtomicUsize::new(0);
static HANDLER_BEFORE: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static LOGGED: RefCell<BTreeSet<c_int>> = RefCell::default();
}

/// Puts the checks in front of the game's functions.
///
/// # Safety
/// Must run on the main thread of a game that [`game::is_known`].
pub unsafe fn hook() -> Result<(), String> {
    // SAFETY: guaranteed by the caller; the function has these two arguments.
    let before = unsafe {
        game::detour(
            game::base() + RECEIVER,
            &RECEIVER_START,
            on_receive as *const () as usize,
        )
    }?;
    RECEIVER_BEFORE.store(before, Relaxed);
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
            on_client_message as *const () as usize,
        )
    }?;
    HANDLER_BEFORE.store(before, Relaxed);
    Ok(())
}

unsafe extern "C" fn on_receive(delivery: *mut u8, reader: *mut Reader) -> i64 {
    let mut is_refused = false;
    protect("a packet", || {
        if delivery as usize == game::base() + MASTER_DELIVERY {
            return;
        }
        // SAFETY: the game passes a whole packet, and the delivery inside the record of a client,
        // which starts with its number.
        unsafe {
            is_refused = !fits_together((*reader).all());
            if is_refused {
                note(*delivery.sub(DELIVERY).cast());
            }
        }
    });
    if is_refused {
        return 0;
    }
    // SAFETY: the detour stored the original before this could be called.
    unsafe {
        let before: Receiver = std::mem::transmute(RECEIVER_BEFORE.load(Relaxed));
        before(delivery, reader)
    }
}

unsafe extern "C" fn on_client_message(client: *mut c_int, reader: *mut Reader) -> i64 {
    let mut is_refused = false;
    protect("a client message", || {
        // SAFETY: the game passes a client, and a reader with a whole client message.
        unsafe {
            let position = (*reader).position.max(0) as usize;
            let message = (*reader).all().get(position..).unwrap_or_default();
            is_refused = !can_take(message);
            if is_refused {
                note(*client);
            }
            is_refused |= chat::drops(PlayerId(*client), message);
            if !is_refused {
                admins::hear(PlayerId(*client), message);
            }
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

/// Whether the client messages in this packet are whole, so that the game can take it apart. True for a
/// packet of another type. The game's own client sends one that isn't if a client message is too
/// large for a packet.
fn fits_together(packet: &[u8]) -> bool {
    if packet.len() < 4 || int(packet, 0) != DELIVERED {
        return true;
    }
    let mut rest = packet.get(8..).unwrap_or_default();
    let mut count = 0;
    while rest.len() >= 4 && int(rest, 0) != -1 {
        let Ok(size) = usize::try_from(int(rest, 0)) else {
            return false;
        };
        if size > MOST_CLIENT_MESSAGE || size > rest.len() - 4 {
            return false;
        }
        rest = &rest[4 + size..];
        count += 1;
    }
    count > 0
}

/// Whether the game can take this client message: other ones than data, and data that is there and not
/// too large. The game itself sends at most 840 bytes, and never none.
fn can_take(message: &[u8]) -> bool {
    if message.len() < 4 || int(message, 0) != DATA {
        return true;
    }
    message.len() > HEAD
        && usize::try_from(int(message, 12))
            .is_ok_and(|size| (1..=MOST_DATA.min(message.len() - HEAD)).contains(&size))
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

    fn message(target: i32, kind: i32, size: i32, data: usize) -> Vec<u8> {
        let head = [DATA, target, kind, size].map(i32::to_le_bytes).concat();
        [head, vec![0; data]].concat()
    }

    #[test]
    fn data_up_to_the_games_own_room_passes() {
        for size in [1, 32, 840, 1000] {
            assert!(can_take(&message(0, 1, size, size as usize)), "{size}");
        }
    }

    #[test]
    fn data_that_is_too_large_is_refused_whatever_its_kind_and_target() {
        for size in [1001, 1112, 1384] {
            for (target, kind) in [(0, 0), (0, 1), (0, 0x4B52), (0, -1), (12, 0)] {
                assert!(!can_take(&message(target, kind, size, size as usize)));
            }
        }
    }

    #[test]
    fn a_size_that_is_not_that_of_the_data_is_refused() {
        for size in [i32::MIN, -1, 0, 11, 1000, i32::MAX] {
            assert!(!can_take(&message(0, 1, size, 10)), "{size}");
        }
        let whole = message(0, 1, 4, 0);
        for size in 4..whole.len() {
            assert!(!can_take(&whole[..size]), "{size} bytes");
        }
    }

    #[test]
    fn other_messages_pass() {
        assert!(can_take(&[]) && can_take(&[0x1F, 0, 0]));
        assert!(can_take(&[&[0x28, 0, 0, 0][..], &[0xFF; 1384]].concat()));
    }

    fn packet(messages: &[(i32, usize)], end: &[u8]) -> Vec<u8> {
        let mut packet = [DELIVERED, 7].map(i32::to_le_bytes).concat();
        for (size, bytes) in messages {
            packet.extend(size.to_le_bytes());
            packet.extend(vec![5; *bytes]);
        }
        [&packet, end].concat()
    }

    #[test]
    fn a_packet_with_whole_messages_passes() {
        for end in [&[0xFF; 4][..], &[]] {
            assert!(fits_together(&packet(&[(1, 1)], end)));
            assert!(fits_together(&packet(&[(880, 880), (12, 12)], end)));
            assert!(fits_together(&packet(&[(1384, 1384)], end)));
        }
    }

    #[test]
    fn a_packet_whose_sizes_dont_add_up_is_refused() {
        let end = [0xFF; 4];
        for size in [i32::MIN, -2, 17, 1400, 1401, i32::MAX] {
            assert!(
                !fits_together(&packet(&[(12, 12), (size, 12)], &end)),
                "{size}"
            );
        }
        assert!(!fits_together(&packet(&[(1401, 1401)], &end)));
        assert!(!fits_together(&packet(&[], &end)));
        assert!(!fits_together(&packet(&[], &[])));
        assert!(!fits_together(&DELIVERED.to_le_bytes()));
    }

    #[test]
    fn a_packet_of_another_type_passes() {
        assert!(fits_together(&[]) && fits_together(&[1, 0x30, 0]));
        assert!(fits_together(
            &[&[0x02, 0x30, 0, 0][..], &[0x77; 40]].concat()
        ));
        assert!(fits_together(&[&[0x28, 0, 0, 0][..], &[0x77; 40]].concat()));
    }
}
