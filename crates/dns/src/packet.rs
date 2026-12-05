//! Minimal IPv4/IPv6 + UDP packet parsing and reply building. No options, fragments or extension headers.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const UDP: u8 = 17;

#[derive(Debug)]
pub struct Datagram<'a> {
    pub source: IpAddr,
    pub destination: IpAddr,
    pub source_port: u16,
    pub destination_port: u16,
    pub payload: &'a [u8],
}

fn array<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let mut out = [0; N];
    out.copy_from_slice(bytes);
    out
}

/// Accepts only a plain, unfragmented UDP packet whose lengths match the buffer exactly.
pub fn parse_udp(packet: &[u8]) -> Option<Datagram<'_>> {
    let (source, destination, header) = match packet.first()? >> 4 {
        4 => {
            if packet.len() < 20 || packet[0] != 0x45 || packet[9] != UDP {
                return None;
            }
            if u16::from_be_bytes([packet[6], packet[7]]) & 0x3fff != 0
                || usize::from(u16::from_be_bytes([packet[2], packet[3]])) != packet.len()
            {
                return None;
            }
            (
                IpAddr::V4(Ipv4Addr::from(array::<4>(&packet[12..16]))),
                IpAddr::V4(Ipv4Addr::from(array::<4>(&packet[16..20]))),
                20,
            )
        }
        6 => {
            if packet.len() < 40 || packet[6] != UDP {
                return None;
            }
            if usize::from(u16::from_be_bytes([packet[4], packet[5]])) + 40 != packet.len() {
                return None;
            }
            (
                IpAddr::V6(Ipv6Addr::from(array::<16>(&packet[8..24]))),
                IpAddr::V6(Ipv6Addr::from(array::<16>(&packet[24..40]))),
                40,
            )
        }
        _ => return None,
    };
    let udp = packet.get(header..)?;
    if udp.len() < 8 || usize::from(u16::from_be_bytes([udp[4], udp[5]])) != udp.len() {
        return None;
    }
    Some(Datagram {
        source,
        destination,
        source_port: u16::from_be_bytes([udp[0], udp[1]]),
        destination_port: u16::from_be_bytes([udp[2], udp[3]]),
        payload: &udp[8..],
    })
}

/// Writes the reply to `query` (addresses and ports swapped) into `out`, replacing its content.
/// Checksums are left zero for `Divert::send` to fill. `out` stays empty when the payload cannot fit.
pub fn build_reply(query: &Datagram, payload: &[u8], out: &mut Vec<u8>) {
    out.clear();
    let Ok(udp_len) = u16::try_from(payload.len() + 8) else {
        return;
    };
    match (query.destination, query.source) {
        (IpAddr::V4(source), IpAddr::V4(destination)) => {
            let Some(total) = udp_len.checked_add(20) else {
                return;
            };
            out.extend_from_slice(&[0x45, 0]);
            out.extend_from_slice(&total.to_be_bytes());
            out.extend_from_slice(&[0, 0, 0, 0, 64, UDP, 0, 0]);
            out.extend_from_slice(&source.octets());
            out.extend_from_slice(&destination.octets());
        }
        (IpAddr::V6(source), IpAddr::V6(destination)) => {
            out.extend_from_slice(&[0x60, 0, 0, 0]);
            out.extend_from_slice(&udp_len.to_be_bytes());
            out.extend_from_slice(&[UDP, 64]);
            out.extend_from_slice(&source.octets());
            out.extend_from_slice(&destination.octets());
        }
        _ => return,
    }
    out.extend_from_slice(&query.destination_port.to_be_bytes());
    out.extend_from_slice(&query.source_port.to_be_bytes());
    out.extend_from_slice(&udp_len.to_be_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(payload);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn reply_swaps_endpoints() {
        for (client, server) in [("192.0.2.10", "192.168.1.1"), ("2001:db8::10", "fe80::1")] {
            let packet = udp(client, server, 50000, 53, b"query");
            let d = parse_udp(&packet).unwrap();
            let mut out = Vec::new();
            build_reply(&d, b"answer!", &mut out);
            let r = parse_udp(&out).unwrap();
            assert_eq!((r.source, r.destination), (d.destination, d.source));
            assert_eq!(
                (r.source_port, r.destination_port, r.payload),
                (53, 50000, &b"answer!"[..])
            );
        }
    }

    #[test]
    fn rejects_ip_options_fragments_and_extension_headers() {
        let v4 = udp("192.0.2.10", "192.168.1.1", 50000, 53, b"q");
        let mut options = v4.clone();
        options[0] = 0x46;
        let mut fragment = v4.clone();
        fragment[6] = 0x20;
        let mut short_udp = v4.clone();
        short_udp[25] = 0;
        let mut hop_by_hop = udp("2001:db8::10", "fe80::1", 50000, 53, b"q");
        hop_by_hop[6] = 0;
        for p in [options, fragment, short_udp, hop_by_hop] {
            assert!(parse_udp(&p).is_none());
        }
    }
}
