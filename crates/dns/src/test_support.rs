//! Wire-format builders shared by the unit tests.
use std::net::IpAddr;

const DEFAULT_ID: u16 = 0x4242;

fn push_name(out: &mut Vec<u8>, name: &str) {
    for label in name.split('.').filter(|l| !l.is_empty()) {
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
}

/// Builds a query with RD set. `edns` is `(udp size, DO bit)`.
pub fn query_with_id(name: &str, qtype: u16, id: u16) -> Vec<u8> {
    build_query(name, qtype, id, None)
}

pub fn query(name: &str, qtype: u16, edns: Option<(u16, bool)>) -> Vec<u8> {
    build_query(name, qtype, DEFAULT_ID, edns)
}

fn build_query(name: &str, qtype: u16, id: u16, edns: Option<(u16, bool)>) -> Vec<u8> {
    let mut wire = Vec::new();
    wire.extend_from_slice(&id.to_be_bytes());
    wire.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0]);
    wire.extend_from_slice(&[0, u8::from(edns.is_some())]);
    push_name(&mut wire, name);
    wire.extend_from_slice(&qtype.to_be_bytes());
    wire.extend_from_slice(&1u16.to_be_bytes());
    if let Some((size, dnssec_ok)) = edns {
        wire.push(0);
        wire.extend_from_slice(&41u16.to_be_bytes());
        wire.extend_from_slice(&size.to_be_bytes());
        wire.extend_from_slice(&[0, 0, if dnssec_ok { 0x80 } else { 0 }, 0]);
        wire.extend_from_slice(&0u16.to_be_bytes());
    }
    wire
}

/// Builds an answer to `query_wire` with one A record per TTL. An OPT in the query is echoed.
pub fn answer(query_wire: &[u8], rcode: u8, ttls: &[u32]) -> Vec<u8> {
    let has_opt = query_wire[11] != 0;
    let opt_len = 11;
    let question_end = if has_opt {
        query_wire.len() - opt_len
    } else {
        query_wire.len()
    };
    let mut out = Vec::new();
    out.extend_from_slice(&query_wire[..2]);
    out.extend_from_slice(&[0x81, 0x80 | rcode]);
    out.extend_from_slice(&[0, 1]);
    out.extend_from_slice(&(ttls.len() as u16).to_be_bytes());
    out.extend_from_slice(&[0, 0, 0, u8::from(has_opt)]);
    out.extend_from_slice(&query_wire[12..question_end]);
    for ttl in ttls {
        out.extend_from_slice(&[0xc0, 0x0c, 0, 1, 0, 1]);
        out.extend_from_slice(&ttl.to_be_bytes());
        out.extend_from_slice(&[0, 4, 192, 0, 2, 1]);
    }
    if has_opt {
        out.extend_from_slice(&query_wire[question_end..]);
    }
    out
}

/// TTLs of every non-OPT record of a well-formed answer built by [`answer`].
pub fn ttls(answer: &[u8]) -> Vec<u32> {
    let mut pos = 12;
    while answer[pos] != 0 {
        pos += 1 + answer[pos] as usize;
    }
    pos += 1 + 4;
    let count = u16::from_be_bytes([answer[6], answer[7]]) as usize;
    let mut out = Vec::new();
    for _ in 0..count {
        pos += 2 + 4;
        out.push(u32::from_be_bytes(answer[pos..pos + 4].try_into().unwrap()));
        let rdlen = u16::from_be_bytes([answer[pos + 4], answer[pos + 5]]) as usize;
        pos += 6 + rdlen;
    }
    out
}

/// Builds an IP+UDP packet with zeroed checksums.
pub fn udp(src: &str, dst: &str, sport: u16, dport: u16, payload: &[u8]) -> Vec<u8> {
    let src: IpAddr = src.parse().unwrap();
    let dst: IpAddr = dst.parse().unwrap();
    let udp_len = (8 + payload.len()) as u16;
    let mut out = Vec::new();
    match (src, dst) {
        (IpAddr::V4(s), IpAddr::V4(d)) => {
            out.extend_from_slice(&[0x45, 0]);
            out.extend_from_slice(&(20 + udp_len).to_be_bytes());
            out.extend_from_slice(&[0, 0, 0, 0, 64, 17, 0, 0]);
            out.extend_from_slice(&s.octets());
            out.extend_from_slice(&d.octets());
        }
        (IpAddr::V6(s), IpAddr::V6(d)) => {
            out.extend_from_slice(&[0x60, 0, 0, 0]);
            out.extend_from_slice(&udp_len.to_be_bytes());
            out.extend_from_slice(&[17, 64]);
            out.extend_from_slice(&s.octets());
            out.extend_from_slice(&d.octets());
        }
        _ => panic!("mixed address families"),
    }
    out.extend_from_slice(&sport.to_be_bytes());
    out.extend_from_slice(&dport.to_be_bytes());
    out.extend_from_slice(&udp_len.to_be_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(payload);
    out
}

/// Reverse-lookup name (`ip6.arpa`) of an IPv6 address.
pub fn reverse6(address: &str) -> String {
    let address: std::net::Ipv6Addr = address.parse().unwrap();
    let mut labels = Vec::new();
    for byte in address.octets().iter().rev() {
        labels.push(format!("{:x}", byte & 0xf));
        labels.push(format!("{:x}", byte >> 4));
    }
    format!("{}.ip6.arpa", labels.join("."))
}
