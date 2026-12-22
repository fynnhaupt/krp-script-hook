//! Whether a UDP port is free. With a port that isn't, the server would start all the same, but
//! nobody could join it, and it would say nothing.

use std::io::ErrorKind::{AddrInUse, PermissionDenied};
use std::io::{Error, Result};
use std::net::UdpSocket;
use std::os::windows::io::{AsRawSocket, FromRawSocket, OwnedSocket};

use windows_sys::Win32::Networking::WinSock::{
    AF_INET6, INVALID_SOCKET, IPPROTO_IPV6, IPV6_V6ONLY, SOCK_DGRAM, SOCKADDR_IN6, bind,
    setsockopt, socket,
};

/// Fails if somebody has the port. Windows gives one port to a socket for IPv4 and to another for
/// both, so this tries both kinds.
pub fn check(port: u16) -> Result<()> {
    // First, as it also starts Windows' sockets
    UdpSocket::bind(("0.0.0.0", port))?;
    match bind_as_game(port) {
        Err(error) if matches!(error.kind(), AddrInUse | PermissionDenied) => Err(error),
        // Another error comes from a PC without IPv6, and says nothing about the port
        _ => Ok(()),
    }
}

/// Takes the port as the game's server does: one socket for IPv6 and IPv4.
fn bind_as_game(port: u16) -> Result<OwnedSocket> {
    let address = SOCKADDR_IN6 {
        sin6_family: AF_INET6,
        sin6_port: port.to_be(),
        ..Default::default()
    };
    let only_ipv6 = 0_u32;
    // SAFETY: the option and the address have the sizes given, and the new socket has one owner.
    unsafe {
        let new = socket(AF_INET6.into(), SOCK_DGRAM, 0);
        if new == INVALID_SOCKET {
            return Err(Error::last_os_error());
        }
        let socket = OwnedSocket::from_raw_socket(new as u64);
        let new = socket.as_raw_socket() as usize;
        let option = (&raw const only_ipv6).cast();
        let size = size_of_val(&only_ipv6) as i32;
        if setsockopt(new, IPPROTO_IPV6, IPV6_V6ONLY, option, size) != 0
            || bind(
                new,
                (&raw const address).cast(),
                size_of_val(&address) as i32,
            ) != 0
        {
            return Err(Error::last_os_error());
        }
        Ok(socket)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_is_free_until_another_server_has_it() {
        let port = UdpSocket::bind("0.0.0.0:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        assert!(check(port).is_ok());
        let _server = bind_as_game(port).unwrap();
        assert!(check(port).is_err());
    }

    #[test]
    fn a_port_of_another_program_is_not_free() {
        let program = UdpSocket::bind("0.0.0.0:0").unwrap();
        assert!(check(program.local_addr().unwrap().port()).is_err());
    }
}
