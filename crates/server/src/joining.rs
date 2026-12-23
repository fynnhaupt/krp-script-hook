//! Lets the scripts decide who may join. The game asks its server module about each client that logs
//! in, before the client loads anything; see "Refusing somebody" in `docs/research/network.md`.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use krp_script_hook_host::bytes::{int, text};
use krp_script_hook_host::{game, log, scripts};
use krp_script_hook_sdk::Text;
use krp_script_hook_sdk::server::abi::{Call, Question};
use krp_script_hook_sdk::server::{Applicant, PlayerId, Refusal};

use crate::bans;
use crate::players::{self, ADDRESS_SIZE, GUID_SIZE};

/// Engine call: what a player sent to log in
const LOGIN: i32 = 778;
/// The room that the game itself has for it
const LOGIN_SIZE: usize = 656;
/// In it
const NAME: std::ops::Range<usize> = 0..32;
const GUID: std::ops::Range<usize> = 428..428 + GUID_SIZE;
const IS_SPECTATOR: usize = 456;

/// Gives the address that the last packet of a socket came from.
const SENDER: usize = 0x2E6420;
/// The socket of the server
const SOCKET: usize = 0x9954B0;
/// In an address: the kind, as in Windows, and the parts of both kinds
const IPV4: u16 = 2;
const IPV6: u16 = 23;

fn login(client: i32) -> Option<[u8; LOGIN_SIZE]> {
    let mut login = [0_u8; LOGIN_SIZE];
    // SAFETY: the hook sees somebody come only in a hooked game, and the data has as much room as in
    // the game itself.
    let failed = unsafe { game::engine()(LOGIN, client, login.as_mut_ptr()) };
    (failed == 0).then_some(login)
}

fn address(bytes: &[u8; ADDRESS_SIZE]) -> Option<IpAddr> {
    let kind = u16::from_le_bytes([bytes[0], bytes[1]]);
    match kind {
        IPV4 => {
            let parts: [u8; 4] = bytes[4..8].try_into().ok()?;
            Some(Ipv4Addr::from(parts).into())
        }
        IPV6 => {
            let parts: [u8; 16] = bytes[8..24].try_into().ok()?;
            Some(Ipv6Addr::from(parts).to_canonical())
        }
        _ => None,
    }
}

/// Where a client is. For one who logs in for the first time, the game notes it only once he is let
/// in, but his packet is the last one that the server has read.
fn address_of(client: PlayerId) -> Option<IpAddr> {
    let noted = players::address(client).and_then(|bytes| address(&bytes));
    noted.or_else(|| {
        let mut bytes = [0_u8; ADDRESS_SIZE];
        // SAFETY: the function has this signature, only copies the address, and checks the socket.
        let result = unsafe {
            let sender: unsafe extern "C" fn(u32, *mut u8) -> i8 =
                std::mem::transmute(game::base() + SENDER);
            sender(game::read(SOCKET), bytes.as_mut_ptr())
        };
        (result == 1).then(|| address(&bytes)).flatten()
    })
}

fn applicant(id: PlayerId, login: &[u8], address: Option<IpAddr>) -> Applicant {
    let address = address.map(|address| address.to_string());
    Applicant {
        id,
        name: text(&login[NAME]),
        guid: players::guid(&login[GUID]),
        address: Text::from(address.unwrap_or_default().as_str()),
        is_spectator: int(login, IS_SPECTATOR) != 0,
    }
}

/// What stands in a question before a script answers. `Refusal::default()` can be an answer.
const NO_ANSWER: Refusal = Refusal(i32::MIN);

/// Asks the scripts, one after the other, until one refuses.
pub fn ask(applicant: Applicant) -> Option<Refusal> {
    scripts::find_answer(|id| {
        let mut refusal = NO_ANSWER;
        let question = Question {
            applicant,
            refusal: &raw mut refusal,
        };
        scripts::call(id, Call::Applicant, &question);
        // Nothing is there if the script lets him in, or has crashed
        if refusal == NO_ANSWER {
            return None;
        }
        let name = scripts::name(id);
        // Another number would let him in, or tell him something else
        let known = if Refusal::ALL.contains(&refusal) {
            refusal
        } else {
            log::warning(format!("{name} refuses with {refusal:?}, which isn't one"));
            Refusal::NOT_LISTED
        };
        log::info(format!("{name} refused {:?}: {known:?}", applicant.name));
        Some(known)
    })
}

/// What the game answers to somebody who wants in, if he may not. The server has no entry for him
/// yet, but the engine has one.
pub fn refuses(client: i32) -> Option<i32> {
    let login = login(client)?;
    let id = PlayerId(client);
    let applicant = applicant(id, &login, address_of(id));
    if bans::is_banned(applicant.guid) {
        // The game's own number for a banned licence has no text: he would read "Connecting..." for ever
        return Some(Refusal::BLACKLISTED.0);
    }
    ask(applicant).map(|refusal| refusal.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_applicant_is_what_the_login_says() {
        let mut login = [0; LOGIN_SIZE];
        login[..4].copy_from_slice(b"Zo\xEB\0");
        login[428..430].copy_from_slice(&[0x12, 0xAB]);
        login[456] = 1;
        let applicant = applicant(PlayerId(12), &login, Some([10, 0, 0, 7].into()));
        assert_eq!((applicant.id, &*applicant.name), (PlayerId(12), "Zoë"));
        assert_eq!(
            (&*applicant.guid, &*applicant.address),
            ("AB12", "10.0.0.7")
        );
        assert!(applicant.is_spectator);
    }

    #[test]
    fn an_address_is_read_in_both_kinds() {
        let mut bytes = [0; ADDRESS_SIZE];
        assert_eq!(address(&bytes), None);
        bytes[..8].copy_from_slice(&[2, 0, 0xAE, 0x43, 192, 168, 1, 20]);
        assert_eq!(address(&bytes).unwrap().to_string(), "192.168.1.20");
        bytes = [0; ADDRESS_SIZE];
        bytes[0] = 23;
        bytes[23] = 1;
        assert_eq!(address(&bytes).unwrap().to_string(), "::1");
        // How a socket for both kinds names one of the older kind
        bytes[18..24].copy_from_slice(&[0xFF, 0xFF, 127, 0, 0, 1]);
        assert_eq!(address(&bytes).unwrap().to_string(), "127.0.0.1");
    }
}
