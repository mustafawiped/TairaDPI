//! DNS message parsing and TTL policy. Only what the guard needs; no general-purpose decoder.
use std::{net::Ipv4Addr, ops::Range};

/// Longest time any answer is cached or aged against.
pub const MAX_TTL: u32 = 300;
/// Lifetime of NODATA answers.
pub const NEGATIVE_TTL: u32 = 60;

const HEADER: usize = 12;
const OPT: u16 = 41;

/// A plain single-question query, borrowed from its wire bytes.
#[derive(Debug)]
pub struct Query<'a> {
    pub wire: &'a [u8],
    pub id: u16,
    /// Lower-case, without a trailing dot.
    pub name: String,
    pub qtype: u16,
    pub qclass: u16,
    /// Byte range of the question section inside `wire`.
    pub question: Range<usize>,
    /// EDNS payload size clamped to 512..=4096 (512 without an OPT record).
    pub udp_limit: usize,
    pub dnssec_ok: bool,
    pub checking_disabled: bool,
}

fn u16_at(msg: &[u8], pos: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*msg.get(pos)?, *msg.get(pos + 1)?]))
}

/// Reads an uncompressed name at `pos`. Returns the lower-case text and the position after it.
fn read_name(msg: &[u8], mut pos: usize) -> Option<(String, usize)> {
    let start = pos;
    let mut name = String::new();
    loop {
        let len = *msg.get(pos)? as usize;
        pos += 1;
        if len == 0 {
            break;
        }
        if len > 63 {
            return None;
        }
        let label = msg.get(pos..pos + len)?;
        if label.contains(&b'.') {
            return None;
        }
        if !name.is_empty() {
            name.push('.');
        }
        name.extend(label.iter().map(|b| b.to_ascii_lowercase() as char));
        pos += len;
    }
    (pos - start <= 255).then_some((name, pos))
}

/// Reads the question section at the start of a message body.
fn read_question(msg: &[u8]) -> Option<(String, u16, u16, usize)> {
    let (name, pos) = read_name(msg, HEADER)?;
    Some((name, u16_at(msg, pos)?, u16_at(msg, pos + 2)?, pos + 4))
}

pub fn parse_query(wire: &[u8]) -> Option<Query<'_>> {
    if wire.len() < HEADER || wire[2] & 0xf8 != 0 {
        return None;
    }
    let ar = u16_at(wire, 10)?;
    if u16_at(wire, 4)? != 1 || u16_at(wire, 6)? != 0 || u16_at(wire, 8)? != 0 || ar > 1 {
        return None;
    }
    let (name, qtype, qclass, end) = read_question(wire)?;
    let (mut udp_limit, mut dnssec_ok, mut tail) = (512, false, end);
    if ar == 1 {
        if *wire.get(end)? != 0 || u16_at(wire, end + 1)? != OPT {
            return None;
        }
        udp_limit = usize::from(u16_at(wire, end + 3)?).clamp(512, 4096);
        dnssec_ok = u16_at(wire, end + 7)? & 0x8000 != 0;
        tail = end + 11 + usize::from(u16_at(wire, end + 9)?);
    }
    if tail != wire.len() {
        return None;
    }
    Some(Query {
        wire,
        id: u16_at(wire, 0)?,
        name,
        qtype,
        qclass,
        question: HEADER..end,
        udp_limit,
        dnssec_ok,
        checking_disabled: wire[3] & 0x10 != 0,
    })
}

const LOCAL_SUFFIXES: [&str; 6] = [
    "local",
    "lan",
    "home",
    "home.arpa",
    "internal",
    "localdomain",
];

/// True for names that only a local resolver can answer; the guard leaves them alone.
pub fn is_local(query: &Query) -> bool {
    let name = query.name.as_str();
    if name.is_empty() {
        return false;
    }
    if !name.contains('.') || name == "localhost" || name.ends_with(".localhost") {
        return true;
    }
    if LOCAL_SUFFIXES
        .iter()
        .any(|s| name == *s || name.strip_suffix(s).is_some_and(|rest| rest.ends_with('.')))
    {
        return true;
    }
    query.qtype == 12
        && (name
            .strip_suffix(".in-addr.arpa")
            .is_some_and(private_v4_prefix)
            || name
                .strip_suffix(".ip6.arpa")
                .is_some_and(private_v6_prefix))
}

/// `labels` is the reverse name without the `.in-addr.arpa` suffix: most significant octet last.
fn private_v4_prefix(labels: &str) -> bool {
    let mut octets = Vec::new();
    for label in labels.split('.').rev() {
        match label.parse::<u8>() {
            Ok(octet) if !label.is_empty() => octets.push(octet),
            _ => return false,
        }
    }
    if octets.len() > 4 {
        return false;
    }
    match octets[..] {
        [0, ..] | [10, ..] | [127, ..] => true,
        [100, b, ..] => (64..=127).contains(&b),
        [169, 254, ..] | [192, 168, ..] => true,
        [172, b, ..] => (16..=31).contains(&b),
        _ => false,
    }
}

/// `labels` is the reverse name without the `.ip6.arpa` suffix: most significant nibble last.
fn private_v6_prefix(labels: &str) -> bool {
    let mut nibbles = Vec::new();
    for label in labels.split('.').rev() {
        match (label.len(), u8::from_str_radix(label, 16)) {
            (1, Ok(n)) => nibbles.push(n),
            _ => return false,
        }
    }
    // ::1 needs every nibble: a shorter prefix also covers other addresses.
    if nibbles.len() == 32 && nibbles[..31].iter().all(|&n| n == 0) && nibbles[31] == 1 {
        return true;
    }
    if nibbles.len() > 32 {
        return false;
    }
    matches!(
        nibbles[..],
        [0xf, 0xc | 0xd, ..] | [0xf, 0xe, 0x8..=0xb, ..]
    )
}

pub fn rcode(message: &[u8]) -> Option<u8> {
    (message.len() >= HEADER).then(|| message[3] & 0x0f)
}

/// True when `answer` is a response whose single question is the one `query` asked.
pub fn answers(query: &Query, answer: &[u8]) -> bool {
    if answer.len() < HEADER || answer[2] & 0xf8 != 0x80 || u16_at(answer, 4) != Some(1) {
        return false;
    }
    read_question(answer).is_some_and(|(name, qtype, qclass, _)| {
        name == query.name && qtype == query.qtype && qclass == query.qclass
    })
}

/// Calls `visit(section, type, ttl_position)` for every resource record. Section 0 is
/// answer, 1 authority, 2 additional. `None` when the message is malformed.
fn walk_records(msg: &[u8], mut visit: impl FnMut(usize, u16, usize)) -> Option<()> {
    if msg.len() < HEADER {
        return None;
    }
    let (_, _, _, mut pos) = read_question(msg)?;
    for section in 0..3 {
        for _ in 0..u16_at(msg, 6 + 2 * section)? {
            loop {
                let len = *msg.get(pos)?;
                if len == 0 {
                    pos += 1;
                    break;
                }
                if len & 0xc0 == 0xc0 {
                    pos += 2;
                    break;
                }
                if len & 0xc0 != 0 {
                    return None;
                }
                pos += 1 + usize::from(len);
            }
            let rtype = u16_at(msg, pos)?;
            let rdlen = usize::from(u16_at(msg, pos + 8)?);
            visit(section, rtype, pos + 4);
            pos += 10 + rdlen;
        }
    }
    (pos <= msg.len()).then_some(())
}

/// The first A record in the answer section of a NOERROR reply; `None` when it is malformed.
pub fn first_a(answer: &[u8]) -> Option<Ipv4Addr> {
    if rcode(answer)? != 0 {
        return None;
    }
    let mut found = None;
    walk_records(answer, |section, rtype, ttl_pos| {
        // The TTL is followed by the two-byte data length and the data.
        if let (0, 1, None, Some(&[0, 4, a, b, c, d])) =
            (section, rtype, found, answer.get(ttl_pos + 4..ttl_pos + 10))
        {
            found = Some(Ipv4Addr::new(a, b, c, d));
        }
    })?;
    found
}

fn ttl_at(msg: &[u8], pos: usize) -> u32 {
    u32::from_be_bytes([msg[pos], msg[pos + 1], msg[pos + 2], msg[pos + 3]])
}

/// How long `answer` may be cached, or `None` when it must not be.
pub fn cache_ttl(answer: &[u8]) -> Option<u32> {
    // A truncated (TC) reply is incomplete: RFC 1035 7.4 and RFC 2181 9 forbid caching it.
    if rcode(answer)? != 0 || answer[2] & 0x02 != 0 {
        return None;
    }
    let mut smallest: Option<u32> = None;
    let mut extended_rcode = false;
    walk_records(answer, |section, rtype, ttl_pos| {
        if rtype == OPT {
            // The first byte of the OPT TTL is the extended RCODE, such as BADVERS: the reply is
            // an error even though the header RCODE is 0.
            extended_rcode |= answer[ttl_pos] != 0;
        } else if section < 2 {
            let ttl = ttl_at(answer, ttl_pos);
            smallest = Some(smallest.map_or(ttl, |s| s.min(ttl)));
        }
    })?;
    if extended_rcode {
        return None;
    }
    if u16_at(answer, 6)? == 0 {
        return Some(NEGATIVE_TTL);
    }
    Some(smallest?.min(MAX_TTL))
}

/// Lowers every non-OPT TTL by `elapsed_secs`, keeping at least 1.
pub fn age(answer: &mut [u8], elapsed_secs: u32) -> bool {
    let mut positions = Vec::new();
    let walked = walk_records(answer, |_, rtype, ttl_pos| {
        if rtype != OPT {
            positions.push(ttl_pos);
        }
    });
    if walked.is_none() {
        return false;
    }
    for pos in positions {
        let ttl = ttl_at(answer, pos).saturating_sub(elapsed_secs).max(1);
        answer[pos..pos + 4].copy_from_slice(&ttl.to_be_bytes());
    }
    true
}

pub fn set_id(message: &mut [u8], id: u16) {
    if message.len() >= 2 {
        message[..2].copy_from_slice(&id.to_be_bytes());
    }
}

/// Cuts an oversized answer down to header and question with TC set.
pub fn fit(answer: &mut Vec<u8>, limit: usize) {
    if answer.len() <= limit || answer.len() < HEADER {
        return;
    }
    let end = read_question(answer).map_or(HEADER, |(_, _, _, end)| end);
    answer.truncate(end);
    answer[2] |= 0x02;
    answer[6..HEADER].fill(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn parses_query_with_edns() {
        let wire = query("Discord.COM", 1, Some((1232, true)));
        let q = parse_query(&wire).unwrap();
        assert_eq!(
            (q.name.as_str(), q.qtype, q.qclass, q.udp_limit, q.dnssec_ok),
            ("discord.com", 1, 1, 1232, true)
        );
        assert_eq!(
            parse_query(&query("discord.com", 28, None))
                .unwrap()
                .udp_limit,
            512
        );
        assert_eq!(
            parse_query(&query("discord.com", 1, Some((100, false))))
                .unwrap()
                .udp_limit,
            512
        );
        assert_eq!(
            parse_query(&query("discord.com", 1, Some((65000, false))))
                .unwrap()
                .udp_limit,
            4096
        );
    }

    #[test]
    fn rejects_anything_but_one_plain_question() {
        let base = query("discord.com", 1, None);
        let mut response = base.clone();
        response[2] |= 0x80;
        let mut notify = base.clone();
        notify[2] |= 4 << 3;
        let mut two = base.clone();
        two[5] = 2;
        let mut trailing = base.clone();
        trailing.push(0);
        let mut pointer = base.clone();
        pointer[12] = 0xc0;
        for wire in [
            response,
            notify,
            two,
            trailing,
            pointer,
            base[..15].to_vec(),
        ] {
            assert!(parse_query(&wire).is_none());
        }
    }

    #[test]
    fn local_names_are_excluded() {
        for name in [
            "router",
            "localhost",
            "a.localhost",
            "printer.local",
            "nas.lan",
            "box.home",
            "x.home.arpa",
            "svc.internal",
            "pc.localdomain",
        ] {
            assert!(
                is_local(&parse_query(&query(name, 1, None)).unwrap()),
                "{name}"
            );
        }
        let private_v6 = [reverse6("fe80::1"), reverse6("fd00::1"), reverse6("::1")];
        for name in [
            "4.3.2.10.in-addr.arpa",
            "1.0.16.172.in-addr.arpa",
            "1.0.31.172.in-addr.arpa",
            "1.1.168.192.in-addr.arpa",
            "168.192.in-addr.arpa",
            "1.0.254.169.in-addr.arpa",
            "1.0.0.127.in-addr.arpa",
            "1.0.64.100.in-addr.arpa",
        ]
        .into_iter()
        .map(String::from)
        .chain(private_v6)
        {
            assert!(
                is_local(&parse_query(&query(&name, 12, None)).unwrap()),
                "{name}"
            );
        }
        for (name, qtype) in [
            ("discord.com".to_string(), 1),
            ("updates.discord.com".to_string(), 28),
            ("1.0.32.172.in-addr.arpa".to_string(), 12),
            ("8.8.8.8.in-addr.arpa".to_string(), 12),
            ("172.in-addr.arpa".to_string(), 12),
            (reverse6("2606:4700:4700::1111"), 12),
        ] {
            assert!(
                !is_local(&parse_query(&query(&name, qtype, None)).unwrap()),
                "{name}"
            );
        }
    }

    #[test]
    fn ttl_policy_aging_and_truncation() {
        let q = query("discord.com", 1, None);
        assert_eq!(cache_ttl(&answer(&q, 0, &[600, 120])), Some(120));
        assert_eq!(cache_ttl(&answer(&q, 0, &[900])), Some(300));
        assert_eq!(cache_ttl(&answer(&q, 0, &[])), Some(60));
        assert_eq!(cache_ttl(&answer(&q, 3, &[])), None);
        assert_eq!(cache_ttl(&answer(&q, 2, &[])), None);
        let mut aged = answer(&q, 0, &[120, 50]);
        assert!(age(&mut aged, 100));
        assert_eq!(ttls(&aged), [20, 1]);
        let mut big = answer(&q, 0, &[60; 100]);
        fit(&mut big, 512);
        assert_eq!(big.len(), q.len());
        assert_ne!(big[2] & 0x02, 0);
        assert_eq!(&big[6..12], &[0; 6]);
    }

    #[test]
    fn truncated_answers_are_never_cacheable() {
        let q = query("discord.com", 1, None);
        let mut tc = answer(&q, 0, &[120]);
        tc[2] |= 0x02;
        assert_eq!(cache_ttl(&tc), None);
        let mut stub = answer(&q, 0, &[60; 100]);
        fit(&mut stub, 512);
        assert_eq!(cache_ttl(&stub), None);
    }

    #[test]
    fn replies_with_an_extended_rcode_are_never_cacheable() {
        let q = query("discord.com", 1, Some((1232, false)));
        // The echoed OPT record ends the reply; its TTL field starts 5 bytes in, and the
        // TTL's first byte is the extended RCODE (RFC 6891 6.1.3).
        let extended = |reply: &[u8]| reply.len() - 11 + 5;
        for reply in [answer(&q, 0, &[]), answer(&q, 0, &[90])] {
            assert!(cache_ttl(&reply).is_some());
            // BADVERS: header RCODE 0, extended RCODE 1.
            let mut badvers = reply.clone();
            badvers[extended(&reply)] = 1;
            assert_eq!(cache_ttl(&badvers), None);
        }
    }

    #[test]
    fn answers_match_question_and_opt_is_ignored_for_ttl() {
        let wire = query("Discord.com", 1, Some((1232, true)));
        let q = parse_query(&wire).unwrap();
        let reply = answer(&wire, 0, &[90]);
        assert!(answers(&q, &reply));
        assert_eq!(cache_ttl(&reply), Some(90));
        let other = answer(&query("other.com", 1, None), 0, &[90]);
        assert!(!answers(&q, &other));
        let mut as_query = reply.clone();
        as_query[2] &= 0x7f;
        assert!(!answers(&q, &as_query));
        assert_eq!(rcode(&answer(&wire, 3, &[])), Some(3));
        let mut aged = reply.clone();
        assert!(age(&mut aged, 1000));
        assert_eq!(ttls(&aged), [1]);
        let mut id = reply;
        set_id(&mut id, 0xbeef);
        assert_eq!(&id[..2], &[0xbe, 0xef]);
    }
}
