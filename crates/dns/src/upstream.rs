//! Provider endpoints and the plain-UDP fallback sent from the service's own sockets.
use crate::message::{answers, parse_query};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Arc;
use taira_protocol::DnsProvider;
use tokio::net::UdpSocket;
use tokio::time::{timeout_at, Instant};

static CLOUDFLARE: [IpAddr; 3] = [
    IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
    IpAddr::V4(Ipv4Addr::new(1, 0, 0, 1)),
    IpAddr::V6(Ipv6Addr::new(0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1111)),
];
static QUAD9: [IpAddr; 3] = [
    IpAddr::V4(Ipv4Addr::new(9, 9, 9, 9)),
    IpAddr::V4(Ipv4Addr::new(149, 112, 112, 112)),
    IpAddr::V6(Ipv6Addr::new(0x2620, 0xfe, 0, 0, 0, 0, 0, 0xfe)),
];
static GOOGLE: [IpAddr; 3] = [
    IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
    IpAddr::V4(Ipv4Addr::new(8, 8, 4, 4)),
    IpAddr::V6(Ipv6Addr::new(0x2001, 0x4860, 0x4860, 0, 0, 0, 0, 0x8888)),
];

/// The provider's addresses: first IPv4, second IPv4, then IPv6. Empty for `Off`.
pub fn endpoints(provider: DnsProvider) -> &'static [IpAddr] {
    match provider {
        DnsProvider::Off => &[],
        DnsProvider::Cloudflare => &CLOUDFLARE,
        DnsProvider::Quad9 => &QUAD9,
        DnsProvider::Google => &GOOGLE,
    }
}

const SLOTS: usize = 64;
/// Marks a free slot; no bound socket has port 0.
const FREE: u16 = 0;

/// Local ports of the UDP queries in flight, so the capture can tell them from the queries it guards.
pub struct LocalPorts {
    slots: [AtomicU16; SLOTS],
}

impl LocalPorts {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            slots: std::array::from_fn(|_| AtomicU16::new(FREE)),
        })
    }

    pub fn contains(&self, port: u16) -> bool {
        port != FREE
            && self
                .slots
                .iter()
                .any(|slot| slot.load(Ordering::Acquire) == port)
    }

    /// Registers `port` until the returned hold is dropped. `None` when all 64 slots are taken.
    pub fn hold(self: &Arc<Self>, port: u16) -> Option<PortHold> {
        if port == FREE {
            return None;
        }
        let slot = self.slots.iter().position(|slot| {
            slot.compare_exchange(FREE, port, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        })?;
        Some(PortHold {
            ports: Arc::clone(self),
            slot,
        })
    }
}

/// Frees its slot in [`LocalPorts`] on drop.
pub struct PortHold {
    ports: Arc<LocalPorts>,
    slot: usize,
}

impl Drop for PortHold {
    fn drop(&mut self) {
        self.ports.slots[self.slot].store(FREE, Ordering::Release);
    }
}

/// Why an upstream gave no answer. The resolver suspends an upstream according to the class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UpstreamError {
    /// No working connection or socket, or a reply that is not a valid answer.
    Transport,
    /// The query went out, but no matching answer came by the deadline.
    Timeout,
    /// The query was not sent, so it tells nothing about the upstream.
    NotSent,
}

/// Longest reply accepted; a longer datagram is ignored.
const RECEIVE_BUFFER: usize = 4096;
/// Windows fails a receive with this error when the datagram is longer than the buffer.
const WSAEMSGSIZE: i32 = 10040;

/// Sends `wire` from a fresh socket and returns the first datagram that comes from `server`,
/// carries the query's ID and answers its question (RFC 5452 9.1); every other datagram,
/// including one longer than [`RECEIVE_BUFFER`], is ignored until `deadline`. The socket's port
/// is held in `ports` for the whole exchange.
///
/// `NotSent` when `wire` is not a plain query or no slot is free; `Timeout` when no matching
/// answer came by `deadline`; `Transport` for a socket error, such as the WSAECONNRESET with
/// which Windows reports an ICMP port unreachable for the query.
pub(crate) async fn udp_query(
    server: SocketAddr,
    wire: &[u8],
    ports: &Arc<LocalPorts>,
    deadline: Instant,
) -> Result<Vec<u8>, UpstreamError> {
    let query = parse_query(wire).ok_or(UpstreamError::NotSent)?;
    let id = query.id.to_be_bytes();
    let exchange = async {
        let local = match server {
            SocketAddr::V4(_) => SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
            SocketAddr::V6(_) => SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
        };
        let socket = UdpSocket::bind(local)
            .await
            .map_err(|_| UpstreamError::Transport)?;
        let port = socket
            .local_addr()
            .map_err(|_| UpstreamError::Transport)?
            .port();
        let _hold = ports.hold(port).ok_or(UpstreamError::NotSent)?;
        socket
            .send_to(wire, server)
            .await
            .map_err(|_| UpstreamError::Transport)?;
        // One byte over the limit, so a longer datagram also shows by its length on systems
        // that cut it to the buffer instead of failing the receive like Windows.
        let mut buffer = vec![0; RECEIVE_BUFFER + 1];
        loop {
            let (len, from) = match socket.recv_from(&mut buffer).await {
                Ok(received) => received,
                Err(error) if error.raw_os_error() == Some(WSAEMSGSIZE) => continue,
                Err(_) => return Err(UpstreamError::Transport),
            };
            let reply = &buffer[..len];
            let from_server = from.ip() == server.ip() && from.port() == server.port();
            if len <= RECEIVE_BUFFER
                && from_server
                && reply.get(..2) == Some(&id[..])
                && answers(&query, reply)
            {
                buffer.truncate(len);
                return Ok(buffer);
            }
        }
    };
    timeout_at(deadline, exchange)
        .await
        .unwrap_or(Err(UpstreamError::Timeout))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::set_id;
    use crate::resolver::QUERY_BUDGET;
    use crate::test_support::*;

    #[test]
    fn provider_endpoints_match_spec() {
        let list = |p| {
            endpoints(p)
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            list(DnsProvider::Cloudflare),
            ["1.1.1.1", "1.0.0.1", "2606:4700:4700::1111"]
        );
        assert_eq!(
            list(DnsProvider::Quad9),
            ["9.9.9.9", "149.112.112.112", "2620:fe::fe"]
        );
        assert_eq!(
            list(DnsProvider::Google),
            ["8.8.8.8", "8.8.4.4", "2001:4860:4860::8888"]
        );
        assert!(endpoints(DnsProvider::Off).is_empty());
    }

    #[test]
    fn local_ports_are_held_and_released() {
        let ports = LocalPorts::new();
        let hold = ports.hold(50001).unwrap();
        assert!(ports.contains(50001));
        drop(hold);
        assert!(!ports.contains(50001));
        let holds: Vec<_> = (0..64).map(|i| ports.hold(40_000 + i).unwrap()).collect();
        assert!(ports.hold(50002).is_none());
        drop(holds);
    }

    #[tokio::test]
    async fn udp_query_holds_its_port_and_waits_for_matching_id() {
        let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let target = server.local_addr().unwrap();
        let ports = LocalPorts::new();
        let wire = query_with_id("discord.com", 1, 0x4242);
        let task = tokio::spawn({
            let (ports, wire) = (ports.clone(), wire.clone());
            async move { udp_query(target, &wire, &ports, Instant::now() + QUERY_BUDGET).await }
        });
        let mut buffer = [0; 512];
        let (n, client) = server.recv_from(&mut buffer).await.unwrap();
        assert!(ports.contains(client.port()));
        let mut stranger = answer(&buffer[..n], 0, &[60]);
        set_id(&mut stranger, 0x1111);
        server.send_to(&stranger, client).await.unwrap();
        let right = answer(&buffer[..n], 0, &[60]);
        server.send_to(&right, client).await.unwrap();
        assert_eq!(task.await.unwrap().unwrap(), right);
        assert!(!ports.contains(client.port()));
    }

    #[tokio::test]
    async fn udp_query_ignores_a_reply_to_another_question() {
        let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let target = server.local_addr().unwrap();
        let ports = LocalPorts::new();
        let wire = query_with_id("discord.com", 1, 0x4242);
        let task = tokio::spawn({
            let (ports, wire) = (ports.clone(), wire.clone());
            async move { udp_query(target, &wire, &ports, Instant::now() + QUERY_BUDGET).await }
        });
        let mut buffer = [0; 512];
        let (n, client) = server.recv_from(&mut buffer).await.unwrap();
        let mut other = answer(&query_with_id("other.com", 1, 0), 0, &[60]);
        set_id(&mut other, 0x4242);
        server.send_to(&other, client).await.unwrap();
        let right = answer(&buffer[..n], 0, &[60]);
        server.send_to(&right, client).await.unwrap();
        assert_eq!(task.await.unwrap().unwrap(), right);
        assert!(!ports.contains(client.port()));
    }

    #[tokio::test]
    async fn udp_query_ignores_an_oversized_datagram() {
        let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let target = server.local_addr().unwrap();
        let ports = LocalPorts::new();
        let wire = query_with_id("discord.com", 1, 0x4242);
        let task = tokio::spawn({
            let (ports, wire) = (ports.clone(), wire.clone());
            async move { udp_query(target, &wire, &ports, Instant::now() + QUERY_BUDGET).await }
        });
        let mut buffer = [0; 512];
        let (n, client) = server.recv_from(&mut buffer).await.unwrap();
        let right = answer(&buffer[..n], 0, &[60]);
        // The right ID and question, one byte over the limit: it still fits the buffer.
        let mut over_by_one = right.clone();
        over_by_one.resize(RECEIVE_BUFFER + 1, 0);
        // 300 records: longer than the buffer too, which Windows reports as WSAEMSGSIZE.
        let oversized = answer(&buffer[..n], 0, &[60; 300]);
        assert!(oversized.len() > RECEIVE_BUFFER + 1);
        for datagram in [&over_by_one, &oversized, &right] {
            server.send_to(datagram, client).await.unwrap();
        }
        assert_eq!(task.await.unwrap(), Ok(right));
    }

    #[tokio::test]
    async fn udp_query_without_a_free_slot_is_not_sent() {
        let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let target = server.local_addr().unwrap();
        let ports = LocalPorts::new();
        let _holds: Vec<_> = (0..64).map(|i| ports.hold(40_000 + i).unwrap()).collect();
        let wire = query_with_id("discord.com", 1, 0x4242);
        let deadline = Instant::now() + QUERY_BUDGET;
        assert_eq!(
            udp_query(target, &wire, &ports, deadline).await,
            Err(UpstreamError::NotSent)
        );
        let mut buffer = [0; 512];
        let nothing = tokio::time::timeout(
            std::time::Duration::from_millis(50),
            server.recv_from(&mut buffer),
        )
        .await;
        assert!(nothing.is_err());
    }

    #[tokio::test]
    async fn udp_query_without_an_answer_is_a_response_timeout() {
        let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let target = server.local_addr().unwrap();
        let ports = LocalPorts::new();
        let wire = query_with_id("discord.com", 1, 0x4242);
        let deadline = Instant::now() + std::time::Duration::from_millis(50);
        assert_eq!(
            udp_query(target, &wire, &ports, deadline).await,
            Err(UpstreamError::Timeout)
        );
        let mut buffer = [0; 512];
        let (n, _) = server.recv_from(&mut buffer).await.unwrap();
        assert_eq!(&buffer[..n], wire);
    }

    /// Windows reports the ICMP port unreachable for a sent datagram as WSAECONNRESET.
    #[cfg(windows)]
    #[tokio::test]
    async fn udp_query_reset_by_the_network_is_a_transport_failure() {
        let closed = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let target = closed.local_addr().unwrap();
        drop(closed);
        let ports = LocalPorts::new();
        let wire = query_with_id("discord.com", 1, 0x4242);
        let deadline = Instant::now() + QUERY_BUDGET;
        assert_eq!(
            udp_query(target, &wire, &ports, deadline).await,
            Err(UpstreamError::Transport)
        );
    }
}
