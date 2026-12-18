//! Sends prepared IP packets through raw sockets. The kernel fills in the IPv4 header
//! checksum and length only; transport checksums (including a deliberately wrong one in a
//! fake) go out as prepared. Every injected packet carries [`INJECTED_MARK`], which the
//! capture rules skip, so the engine never sees its own packets again.
use std::{
    io,
    net::{Ipv4Addr, Ipv6Addr},
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
};

/// Firewall mark bit set on every packet the engine sends itself. The capture rules return
/// early for it, like WinDivert's `!impostor`. The other bits of the original mark are kept,
/// so policy routing still sees them.
pub const INJECTED_MARK: u32 = 0x1000_0000;
const SO_BINDTOIFINDEX: i32 = 62;

struct Socket {
    fd: OwnedFd,
    /// Current `SO_MARK` and bound interface; changed only when a packet needs another one.
    mark: Option<u32>,
    interface: Option<u32>,
}

impl Socket {
    fn open(family: i32) -> Result<Self, String> {
        // SAFETY: plain socket creation; the result is checked and owned below.
        let fd = unsafe {
            libc::socket(
                family,
                libc::SOCK_RAW | libc::SOCK_CLOEXEC,
                libc::IPPROTO_RAW,
            )
        };
        if fd < 0 {
            return Err(format!(
                "Ham soket açılamadı ({}). Hizmetin root olarak çalıştığını kontrol edin.",
                io::Error::last_os_error()
            ));
        }
        // SAFETY: a new descriptor that nothing else owns.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        if family == libc::AF_INET {
            // IPPROTO_RAW implies IP_HDRINCL; setting it keeps the intent explicit.
            set_int(&fd, libc::IPPROTO_IP, libc::IP_HDRINCL, 1)
                .map_err(|_| "Ham soket ayarlanamadı.")?;
        }
        Ok(Self {
            fd,
            mark: None,
            interface: None,
        })
    }

    fn prepare(&mut self, mark: u32, interface: u32) -> io::Result<()> {
        if self.mark != Some(mark) {
            set_int(&self.fd, libc::SOL_SOCKET, libc::SO_MARK, mark as i32)?;
            self.mark = Some(mark);
        }
        if self.interface != Some(interface) {
            // Interface 0 unbinds, so routing picks the interface (used for local delivery).
            if set_int(
                &self.fd,
                libc::SOL_SOCKET,
                SO_BINDTOIFINDEX,
                interface as i32,
            )
            .is_err()
            {
                bind_by_name(&self.fd, interface)?;
            }
            self.interface = Some(interface);
        }
        Ok(())
    }
}

/// Raw IPv4 and IPv6 senders.
pub struct Injector {
    v4: Socket,
    /// None when the kernel has IPv6 turned off; there is no IPv6 traffic to answer then.
    v6: Option<Socket>,
}

impl Injector {
    pub fn open() -> Result<Self, String> {
        Ok(Self {
            v4: Socket::open(libc::AF_INET)?,
            v6: if super::ipv6_enabled() {
                Some(Socket::open(libc::AF_INET6)?)
            } else {
                None
            },
        })
    }

    /// Sends `packet` with `mark | INJECTED_MARK`. `interface` binds the send to the output
    /// interface the original packet had; 0 lets routing choose (a reply to a local address
    /// is then delivered through loopback).
    pub fn send(&mut self, packet: &[u8], mark: u32, interface: u32) -> bool {
        let mark = mark | INJECTED_MARK;
        match packet.first().map(|byte| byte >> 4) {
            Some(4) if packet.len() >= 20 => {
                let destination = Ipv4Addr::new(packet[16], packet[17], packet[18], packet[19]);
                if self.v4.prepare(mark, interface).is_err() {
                    return false;
                }
                // SAFETY: a zeroed sockaddr_in with family and address set.
                let address = unsafe {
                    let mut address: libc::sockaddr_in = std::mem::zeroed();
                    address.sin_family = libc::AF_INET as u16;
                    address.sin_addr.s_addr = u32::from_ne_bytes(destination.octets());
                    address
                };
                send_to(&self.v4.fd, packet, &address)
            }
            Some(6) if packet.len() >= 40 => {
                let destination =
                    Ipv6Addr::from(<[u8; 16]>::try_from(&packet[24..40]).expect("16 bytes"));
                let Some(v6) = self.v6.as_mut() else {
                    return false;
                };
                if v6.prepare(mark, interface).is_err() {
                    return false;
                }
                // SAFETY: a zeroed sockaddr_in6 with family and address set; port must be 0.
                let address = unsafe {
                    let mut address: libc::sockaddr_in6 = std::mem::zeroed();
                    address.sin6_family = libc::AF_INET6 as u16;
                    address.sin6_addr.s6_addr = destination.octets();
                    if is_link_local(&destination) {
                        address.sin6_scope_id = interface;
                    }
                    address
                };
                send_to(&v6.fd, packet, &address)
            }
            _ => false,
        }
    }
}

fn is_link_local(address: &Ipv6Addr) -> bool {
    address.segments()[0] & 0xffc0 == 0xfe80
}

fn send_to<T>(fd: &OwnedFd, packet: &[u8], address: &T) -> bool {
    loop {
        // SAFETY: the packet and the address are live for the call; the size is exact.
        let sent = unsafe {
            libc::sendto(
                fd.as_raw_fd(),
                packet.as_ptr().cast(),
                packet.len(),
                0,
                (address as *const T).cast(),
                std::mem::size_of::<T>() as u32,
            )
        };
        if sent >= 0 {
            return sent as usize == packet.len();
        }
        if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return false;
        }
    }
}

fn set_int(fd: &OwnedFd, level: i32, name: i32, value: i32) -> io::Result<()> {
    // SAFETY: an i32 option value with its exact size.
    let result = unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            level,
            name,
            (&value as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// `SO_BINDTODEVICE` for kernels older than 5.0, which lack `SO_BINDTOIFINDEX`.
fn bind_by_name(fd: &OwnedFd, interface: u32) -> io::Result<()> {
    let mut name = [0 as libc::c_char; libc::IF_NAMESIZE];
    let length = if interface == 0 {
        0
    } else {
        // SAFETY: the buffer holds IF_NAMESIZE bytes as the call requires.
        if unsafe { libc::if_indextoname(interface, name.as_mut_ptr()) }.is_null() {
            return Err(io::Error::last_os_error());
        }
        name.iter()
            .position(|byte| *byte == 0)
            .unwrap_or(name.len())
    };
    // SAFETY: the name buffer is live and `length` is within it.
    let result = unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_BINDTODEVICE,
            name.as_ptr().cast(),
            length as u32,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_local_addresses_need_a_scope() {
        assert!(is_link_local(&"fe80::1".parse().unwrap()));
        assert!(!is_link_local(&"2001:db8::1".parse().unwrap()));
    }

    #[test]
    fn injected_mark_is_a_single_high_bit() {
        assert_eq!(INJECTED_MARK.count_ones(), 1);
        assert_eq!(INJECTED_MARK & 0xffff, 0);
    }
}
