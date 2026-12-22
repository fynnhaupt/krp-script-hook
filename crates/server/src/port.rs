//! Whether a UDP port is free. With a port that isn't, the server would start all the same, but
//! nobody could join it, and it would say nothing.
//!
//! This asks Windows instead of taking the port for a moment: the firewall asks the user about
//! every program that opens a port to the network, and the launcher needs none.

use std::ffi::c_void;
use std::io::ErrorKind::{AddrInUse, PermissionDenied};
use std::io::{Error, Result};
use std::net::{Ipv4Addr, UdpSocket};

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedUdpTable, MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, UDP_TABLE_OWNER_PID,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};

/// Fails if somebody has the port, at whatever address, or if Windows keeps it for itself.
pub fn check(port: u16) -> Result<()> {
    if taken()?.contains(&port) {
        return Err(AddrInUse.into());
    }
    // Only this tells of a port that Windows keeps. The firewall doesn't mind the own PC
    match UdpSocket::bind((Ipv4Addr::LOCALHOST, port)) {
        Err(error) if matches!(error.kind(), AddrInUse | PermissionDenied) => Err(error),
        _ => Ok(()),
    }
}

/// The ports of all UDP sockets on this PC.
fn taken() -> Result<Vec<u16>> {
    let mut ports = ports_of(AF_INET, |row: &MIB_UDPROW_OWNER_PID| row.dwLocalPort)?;
    // Another error comes from a PC without IPv6, and says nothing about the port
    if let Ok(more) = ports_of(AF_INET6, |row: &MIB_UDP6ROW_OWNER_PID| row.dwLocalPort) {
        ports.extend(more);
    }
    Ok(ports)
}

/// The ports in Windows' table for one kind of address, whose rows are `Row`s.
fn ports_of<Row>(family: u16, port: fn(&Row) -> u32) -> Result<Vec<u16>> {
    let mut size = 0_u32;
    // Numbers of 4 bytes, as which the rows are aligned
    let mut table: Vec<u32> = vec![];
    loop {
        // SAFETY: the table has room for `size` bytes; with none, Windows only tells the size.
        let result = unsafe {
            GetExtendedUdpTable(
                table.as_mut_ptr().cast::<c_void>(),
                &mut size,
                0,
                family.into(),
                UDP_TABLE_OWNER_PID,
                0,
            )
        };
        match result {
            NO_ERROR => break,
            // It may have grown since the last time
            ERROR_INSUFFICIENT_BUFFER => table.resize(size.div_ceil(4) as usize, 0),
            error => return Err(Error::from_raw_os_error(error as i32)),
        }
    }
    let Some((&count, rows)) = table.split_first() else {
        return Ok(vec![]);
    };
    let most = size_of_val(rows) / size_of::<Row>();
    // SAFETY: the table starts with the number of its rows, which follow at once: they are made
    // of numbers of 4 bytes and of bytes. They end within the table.
    let rows = unsafe {
        std::slice::from_raw_parts(rows.as_ptr().cast::<Row>(), most.min(count as usize))
    };
    // The low two bytes hold the port, high byte first
    Ok(rows
        .iter()
        .map(|row| u16::from_be(port(row) as u16))
        .collect())
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv6Addr, SocketAddr};

    use super::*;

    // At addresses of the own PC, or the firewall asks about each new build of the tests

    fn port_of(socket: &UdpSocket) -> u16 {
        socket.local_addr().unwrap().port()
    }

    #[test]
    fn a_port_is_free_until_somebody_has_it() {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = port_of(&socket);
        assert_eq!(check(port).unwrap_err().kind(), AddrInUse);
        drop(socket);
        assert!(check(port).is_ok());
    }

    #[test]
    fn a_port_that_is_taken_for_ipv6_is_not_free() {
        let Ok(socket) = UdpSocket::bind(SocketAddr::from((Ipv6Addr::LOCALHOST, 0))) else {
            // A PC without IPv6
            return;
        };
        assert_eq!(check(port_of(&socket)).unwrap_err().kind(), AddrInUse);
    }
}
