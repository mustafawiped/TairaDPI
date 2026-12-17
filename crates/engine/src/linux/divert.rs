//! The Linux counterpart of the WinDivert handle that the DNS guard uses: receive, wait with a
//! signal, send. Packets come from an NFQUEUE and stay in the kernel until they get a verdict:
//! sending a captured packet unchanged along its own route accepts it, and sending a packet
//! along an inbound route injects it and drops the captured original (the query it answers).
use super::{
    inject::Injector,
    nfqueue::{Queue, Verdict},
    rules::{Kind, Rules, DNS_QUEUE},
};
use std::{
    cell::RefCell,
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
};
use zeroize::Zeroizing;

/// An NFQUEUE with its rules and a raw sender. Dropping it removes the rules first and then
/// accepts every packet still queued, so closing never drops traffic.
pub struct Divert {
    queue: RefCell<Queue>,
    injector: RefCell<Injector>,
    rules: RefCell<Option<Rules>>,
}

impl Divert {
    /// Binds the DNS queue and installs the rules that send outgoing UDP/53 queries to it.
    pub fn open_dns() -> Result<Self, String> {
        Self::open(DNS_QUEUE, Kind::Dns)
    }

    fn open(queue: u16, kind: Kind) -> Result<Self, String> {
        // The queue is bound before the rules exist, so no packet waits for a missing reader.
        let queue = Queue::open(queue)?;
        let injector = Injector::open()?;
        let rules = Rules::install(kind)?;
        Ok(Self {
            queue: RefCell::new(queue),
            injector: RefCell::new(injector),
            rules: RefCell::new(Some(rules)),
        })
    }

    pub fn receiver(&self) -> Result<Receiver<'_>, String> {
        Ok(Receiver {
            divert: self,
            packet: Zeroizing::new(Vec::with_capacity(2048)),
            route: None,
        })
    }

    /// Sends `packet` along `route`. A captured route accepts the original, which must be
    /// unchanged; an inbound route fills the checksums of the UDP answer `packet`, injects it
    /// towards this host and drops the original.
    pub fn send(&self, packet: &mut [u8], route: &Route) -> bool {
        if route.inbound {
            // No interface binding: a packet to a local address is delivered through loopback.
            if !crate::packet::fill_udp_checksums(packet)
                || !self.injector.borrow_mut().send(packet, 0, 0)
            {
                return false;
            }
            self.queue.borrow_mut().verdict(route.id, Verdict::Drop);
            true
        } else {
            self.queue.borrow_mut().verdict(route.id, Verdict::Accept)
        }
    }

    /// Stops queuing new packets; packets already queued can still be received.
    pub fn shutdown(&self) {
        self.rules.borrow_mut().take();
    }
}

impl Drop for Divert {
    fn drop(&mut self) {
        self.shutdown();
        accept_remaining(self.queue.get_mut());
    }
}

/// Accepts every packet still waiting in `queue`. Called after the rules are gone, so the
/// queue only drains; rule removal waits for packets already in flight to reach it.
pub(crate) fn accept_remaining(queue: &mut Queue) {
    // A bounded loop: the queue holds at most QUEUE_LENGTH packets once the rules are gone.
    for _ in 0..(super::nfqueue::QUEUE_LENGTH as usize * 2 + 16) {
        match queue.read() {
            Ok(Some(message)) => {
                queue.verdict(message.id, Verdict::Accept);
            }
            _ => break,
        }
    }
}

/// Receives one packet at a time into its own buffer.
pub struct Receiver<'a> {
    divert: &'a Divert,
    packet: Zeroizing<Vec<u8>>,
    route: Option<Route>,
}

impl Receiver<'_> {
    /// Starts the next receive; the previous packet is no longer valid.
    pub fn begin(&mut self) -> Result<(), u32> {
        self.route = None;
        Ok(())
    }

    /// Waits for a packet, the signal or the timeout. When both a packet and the signal are
    /// ready, the signal wins and the packet stays ready for the next call.
    pub fn wait(&mut self, signal: &Signal, timeout_ms: u32) -> Result<Wake, u32> {
        if self.route.is_some() {
            return Ok(if signal.take() {
                Wake::Signal
            } else {
                Wake::Packet
            });
        }
        let deadline =
            std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms.into());
        loop {
            let ready = self.divert.queue.borrow().buffered();
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            let timeout = if ready {
                0
            } else {
                remaining.as_millis().min(i32::MAX as u128) as i32
            };
            let fd = self.divert.queue.borrow().as_raw_fd();
            let (signaled, readable) = poll_two(signal.fd(), fd, timeout).map_err(errno)?;
            if signaled && signal.take() {
                return Ok(Wake::Signal);
            }
            if ready || readable {
                let mut queue = self.divert.queue.borrow_mut();
                if let Some(message) = queue.read().map_err(errno)? {
                    self.packet.clear();
                    self.packet.extend_from_slice(queue.bytes(&message));
                    self.route = Some(Route {
                        id: message.id,
                        mark: message.mark,
                        interface: message.output,
                        ipv6: self.packet.first().is_some_and(|byte| byte >> 4 == 6),
                        inbound: false,
                    });
                    return Ok(Wake::Packet);
                }
            }
            if !readable && !ready && remaining.is_zero() {
                return Ok(Wake::Timeout);
            }
        }
    }

    /// The received packet and its route; valid from `Wake::Packet` until the next `begin`.
    pub fn packet(&mut self) -> (&mut [u8], Route) {
        let route = self
            .route
            .expect("packet() is valid only after Wake::Packet");
        (&mut self.packet, route)
    }
}

fn errno(error: io::Error) -> u32 {
    error.raw_os_error().unwrap_or(1) as u32
}

/// Polls the signal and another descriptor. Returns which of the two are readable.
pub(crate) fn poll_two(signal: i32, other: i32, timeout_ms: i32) -> io::Result<(bool, bool)> {
    let mut entries = [
        libc::pollfd {
            fd: signal,
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: other,
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    loop {
        // SAFETY: two live pollfd entries.
        let ready = unsafe { libc::poll(entries.as_mut_ptr(), 2, timeout_ms) };
        if ready >= 0 {
            let readable =
                |entry: &libc::pollfd| entry.revents & (libc::POLLIN | libc::POLLERR) != 0;
            return Ok((readable(&entries[0]), readable(&entries[1])));
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// Why `Receiver::wait` returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    Packet,
    Signal,
    Timeout,
}

/// An auto-reset event: one `set` wakes one wait, and that wake clears it.
pub struct Signal(OwnedFd);

impl Signal {
    pub fn new() -> Result<Self, String> {
        // SAFETY: a new eventfd; the result is checked and owned below.
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        if fd < 0 {
            return Err(format!(
                "Sinyal olayı oluşturulamadı ({}).",
                io::Error::last_os_error()
            ));
        }
        // SAFETY: a new descriptor that nothing else owns.
        Ok(Self(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    pub fn set(&self) {
        let value = 1u64;
        // SAFETY: an eventfd write takes exactly eight bytes.
        unsafe {
            libc::write(self.0.as_raw_fd(), (&value as *const u64).cast(), 8);
        }
    }

    /// Clears the signal; true if it was set.
    pub(crate) fn take(&self) -> bool {
        let mut value = 0u64;
        // SAFETY: an eventfd read fills exactly eight bytes; the descriptor is non-blocking.
        let read = unsafe { libc::read(self.0.as_raw_fd(), (&mut value as *mut u64).cast(), 8) };
        read == 8 && value > 0
    }

    pub(crate) fn fd(&self) -> i32 {
        self.0.as_raw_fd()
    }
}

/// The queued packet's identity and where it was going.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    id: u32,
    mark: u32,
    interface: u32,
    ipv6: bool,
    inbound: bool,
}

impl Route {
    /// The packet's output interface index.
    pub fn interface(&self) -> u32 {
        self.interface
    }

    pub fn ipv6(&self) -> bool {
        self.ipv6
    }

    /// The route for an answer to the captured packet: injected towards this host, which
    /// drops the captured original.
    pub fn inbound(&self) -> Route {
        Route {
            inbound: true,
            ..*self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_is_auto_reset_and_merges_sets() {
        let signal = Signal::new().unwrap();
        assert!(!signal.take());
        signal.set();
        signal.set();
        assert!(signal.take());
        assert!(!signal.take());
    }

    #[test]
    fn poll_reports_the_signal() {
        let signal = Signal::new().unwrap();
        let other = Signal::new().unwrap();
        assert_eq!(
            poll_two(signal.fd(), other.fd(), 0).unwrap(),
            (false, false)
        );
        signal.set();
        assert_eq!(poll_two(signal.fd(), other.fd(), 0).unwrap(), (true, false));
    }

    #[test]
    fn inbound_route_keeps_the_original_identity() {
        let route = Route {
            id: 9,
            mark: 1,
            interface: 3,
            ipv6: true,
            inbound: false,
        };
        let inbound = route.inbound();
        assert!(inbound.inbound && !route.inbound);
        assert_eq!(
            (inbound.id, inbound.interface(), inbound.ipv6()),
            (9, 3, true)
        );
    }
}
