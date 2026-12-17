//! Only byte offsets leave the parser; names are never decoded or logged.
//! Packet bytes remain transiently in the caller's reusable buffers.
use taira_protocol::SplitAt;

/// Largest supported ordinary IPv6 packet (40-byte header + u16 payload length).
pub const MAX_PACKET_LEN: usize = 40 + u16::MAX as usize;
const MAX_TLS_PLAINTEXT: usize = 1 << 14;
pub(crate) const MAX_TLS_RECORD: usize = MAX_TLS_PLAINTEXT + 5;

#[derive(Clone, Copy, Debug)]
struct Layout {
    tcp: usize,
    payload: usize,
    ipv6: bool,
}

fn be16(bytes: &[u8], offset: usize) -> Option<usize> {
    Some(u16::from_be_bytes(bytes.get(offset..offset + 2)?.try_into().ok()?) as usize)
}

fn transport_layout(packet: &[u8]) -> Option<Layout> {
    let (tcp, ipv6) = match packet.first()? >> 4 {
        4 => {
            let header = (packet[0] as usize & 15) * 4;
            // IPv4 options (e.g. source routing) can change checksum semantics.
            if header != 20
                || packet.len() < header
                || be16(packet, 2)? != packet.len()
                || packet[9] != 6
                || be16(packet, 6)? & 0x3fff != 0
            {
                return None;
            }
            (header, false)
        }
        6 => {
            // Extension headers and jumbograms deliberately pass through unchanged.
            if packet.len() < 40 || packet[6] != 6 || be16(packet, 4)? + 40 != packet.len() {
                return None;
            }
            (40, true)
        }
        _ => return None,
    };
    let header = ((*packet.get(tcp + 12)? >> 4) as usize) * 4;
    if header < 20 || tcp + header > packet.len() {
        return None;
    }
    let mut option = tcp + 20;
    while option < tcp + header {
        match packet[option] {
            0 => break,
            1 => option += 1,
            19 | 29 => return None, // TCP MD5/TCP-AO would need a new authentication tag.
            _ => {
                let len = *packet.get(option + 1)? as usize;
                if len < 2 || option + len > tcp + header {
                    return None;
                }
                option += len;
            }
        }
    }
    if be16(packet, tcp + 2)? != 443 {
        return None;
    }
    Some(Layout {
        tcp,
        payload: tcp + header,
        ipv6,
    })
}

fn layout(packet: &[u8]) -> Option<Layout> {
    let meta = transport_layout(packet)?;
    // Only established, non-empty data. SYN/RST/URG pass unchanged.
    let flags = packet[meta.tcp + 13];
    (flags & (0x02 | 0x04 | 0x20) == 0 && flags & 0x10 != 0 && meta.payload < packet.len())
        .then_some(meta)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FlowKey {
    source: [u8; 16],
    destination: [u8; 16],
    source_port: u16,
    ipv6: bool,
    scope: u64,
}
impl FlowKey {
    /// Interface scope the flow was captured on.
    pub(crate) fn scope(&self) -> u64 {
        self.scope
    }
}
pub(crate) struct TcpView<'a> {
    pub key: FlowKey,
    pub sequence: u32,
    pub flags: u8,
    pub payload: &'a [u8],
}
pub(crate) fn tcp_view(packet: &[u8], scope: u64) -> Option<TcpView<'_>> {
    let meta = transport_layout(packet)?;
    let (mut source, mut destination) = ([0; 16], [0; 16]);
    if meta.ipv6 {
        source.copy_from_slice(&packet[8..24]);
        destination.copy_from_slice(&packet[24..40]);
    } else {
        source[..4].copy_from_slice(&packet[12..16]);
        destination[..4].copy_from_slice(&packet[16..20]);
    }
    Some(TcpView {
        key: FlowKey {
            source,
            destination,
            source_port: be16(packet, meta.tcp)? as u16,
            ipv6: meta.ipv6,
            scope,
        },
        sequence: u32::from_be_bytes(packet[meta.tcp + 4..meta.tcp + 8].try_into().ok()?),
        flags: packet[meta.tcp + 13],
        payload: &packet[meta.payload..],
    })
}

/// Inspects only the contiguous stream prefix, including a split TLS header.
pub(crate) fn record_target(prefix: &[u8]) -> Result<Option<usize>, ()> {
    if prefix.is_empty()
        || prefix[0] != 22
        || (prefix.len() > 1 && prefix[1] != 3)
        || (prefix.len() > 2 && !(1..=3).contains(&prefix[2]))
        || (prefix.len() > 5 && prefix[5] != 1)
    {
        return Err(());
    }
    if prefix.len() < 5 {
        return Ok(None);
    }
    let size = be16(prefix, 3).ok_or(())?;
    if !(38..=MAX_TLS_PLAINTEXT).contains(&size) {
        return Err(());
    }
    Ok(Some(5 + size))
}

/// Split offset in bytes that hold a whole TLS record: one segment or a reassembled
/// prefix. `None` means the record is not a valid, complete ClientHello.
pub(crate) fn split_point(payload: &[u8], split_at: SplitAt) -> Option<usize> {
    let sni = hello_split_offset(payload, true)?;
    Some(offset_for(split_at, sni))
}

/// Split offset in the first segment of a ClientHello whose record continues in
/// later segments, so the rest of the record is never awaited. `None` unless the
/// payload starts a handshake record that ends past it. `Sni` uses the server name
/// only when the whole name is in this segment; otherwise it falls back to record2.
pub(crate) fn first_segment_point(payload: &[u8], split_at: SplitAt) -> Option<usize> {
    if !matches!(record_target(payload), Ok(Some(end)) if end > payload.len()) {
        return None;
    }
    let sni = match split_at {
        SplitAt::Sni => hello_split_offset(payload, false).flatten(),
        SplitAt::Record1 | SplitAt::Record2 => None,
    };
    Some(offset_for(split_at, sni)).filter(|point| *point < payload.len())
}

fn offset_for(split_at: SplitAt, sni: Option<usize>) -> usize {
    match split_at {
        SplitAt::Record1 => 1,
        SplitAt::Record2 => 2,
        // No server name, or a one-byte name: fall back to record2.
        SplitAt::Sni => sni.unwrap_or(2),
    }
}

/// ClientHello body. A complete body must end inside `payload`. Otherwise `payload`
/// is the first segment of a longer record and the body is cut where it ends.
fn client_hello(payload: &[u8], complete: bool) -> Option<&[u8]> {
    if payload.len() < 9
        || payload[0] != 22
        || payload[1] != 3
        || !(1..=3).contains(&payload[2])
        || payload[5] != 1
    {
        return None;
    }
    let record_len = be16(payload, 3)?;
    if record_len > MAX_TLS_PLAINTEXT {
        return None;
    }
    let record_end = 5 + record_len;
    if complete && record_end > payload.len() {
        return None;
    }
    let hello_len =
        ((payload[6] as usize) << 16) | ((payload[7] as usize) << 8) | payload[8] as usize;
    let hello_end = 9usize.checked_add(hello_len)?;
    if hello_end > record_end || hello_len < 34 {
        return None;
    }
    payload.get(9..hello_end.min(payload.len()))
}

/// Validate the ClientHello envelope and optionally return an SNI split offset.
/// The outer Option rejects malformed/unsupported input; the inner one allows no SNI.
/// A partial hello (`complete` false) is scanned only as far as its bytes go: its
/// extension list may end in a later segment, so the scan stops at the first
/// extension that has not fully arrived.
fn hello_split_offset(payload: &[u8], complete: bool) -> Option<Option<usize>> {
    let hello = client_hello(payload, complete)?;
    if hello.len() < 2 || hello[0] != 3 || !(1..=3).contains(&hello[1]) {
        return None;
    }
    let mut pos = 34; // legacy_version + random
    let session_len = *hello.get(pos)? as usize;
    if session_len > 32 {
        return None;
    }
    pos += 1 + session_len;
    let ciphers = be16(hello, pos)?;
    if ciphers < 2 || ciphers % 2 != 0 {
        return None;
    }
    pos += 2 + ciphers;
    let compression = *hello.get(pos)? as usize;
    if compression == 0 {
        return None;
    }
    // Every supported TLS version requires the null compression method.
    if !hello.get(pos + 1..pos + 1 + compression)?.contains(&0) {
        return None;
    }
    pos += 1 + compression;
    // TLS 1.0-1.2 permits a ClientHello with no extensions.
    if pos == hello.len() {
        return Some(None);
    }
    let extensions = be16(hello, pos)?;
    pos += 2;
    if complete && pos + extensions != hello.len() {
        return None;
    }
    let mut found = None;
    let mut seen_sni = false;
    while pos < hello.len() {
        let ext = be16(hello, pos + 2).and_then(|size| hello.get(pos + 4..pos + 4 + size));
        let Some(ext) = ext else {
            if complete {
                return None;
            }
            break; // This extension ends in a later segment.
        };
        let kind = be16(hello, pos)?;
        pos += 4;
        if kind == 0 {
            if seen_sni || ext.len() < 3 || be16(ext, 0)? + 2 != ext.len() {
                return None;
            }
            seen_sni = true;
            let mut at = 2;
            while at < ext.len() {
                let name_kind = *ext.get(at)?;
                let len = be16(ext, at + 1)?;
                at += 3;
                ext.get(at..at + len)?;
                if name_kind == 0 {
                    if found.is_some() || !(1..=253).contains(&len) {
                        return None;
                    }
                    // A one-byte hostname has no internal byte boundary to split.
                    found = Some((9 + pos + at, len));
                }
                at += len;
            }
        }
        pos += ext.len();
    }
    Some(found.and_then(|(start, len)| (len > 1).then_some(start + len / 2)))
}

/// Reuses caller-owned buffers. Reserve MAX_PACKET_LEN bytes in both buffers for
/// allocation-free operation. Unsupported traffic clears the outputs and returns false.
pub fn split_into(
    packet: &[u8],
    split_at: SplitAt,
    first: &mut Vec<u8>,
    second: &mut Vec<u8>,
) -> bool {
    first.clear();
    second.clear();
    let Some(meta) = layout(packet) else {
        return false;
    };
    let payload = &packet[meta.payload..];
    let Some(offset) = split_point(payload, split_at) else {
        return false;
    };
    split_payload_into(packet, offset, first, second)
}

/// Split a verified stream boundary within an ORIGINAL segment: never coalesce
/// packets into an oversized synthetic segment and never change stream bytes.
pub(crate) fn split_payload_into(
    packet: &[u8],
    offset: usize,
    first: &mut Vec<u8>,
    second: &mut Vec<u8>,
) -> bool {
    first.clear();
    second.clear();
    let Some(meta) = layout(packet) else {
        return false;
    };
    let payload = &packet[meta.payload..];
    if offset == 0 || offset >= payload.len() {
        return false;
    }
    first.extend_from_slice(&packet[..meta.payload + offset]);
    second.extend_from_slice(&packet[..meta.payload]);
    second.extend_from_slice(&payload[offset..]);
    // FIN/PSH belong to the final segment; CWR belongs to the first segment.
    first[meta.tcp + 13] &= !(0x01 | 0x08);
    second[meta.tcp + 13] &= !0x80;
    let seq = u32::from_be_bytes(
        packet[meta.tcp + 4..meta.tcp + 8]
            .try_into()
            .expect("validated TCP header"),
    );
    second[meta.tcp + 4..meta.tcp + 8]
        .copy_from_slice(&seq.wrapping_add(offset as u32).to_be_bytes());
    if !meta.ipv6 {
        let id = be16(packet, 4).expect("validated IPv4 header") as u16;
        second[4..6].copy_from_slice(&id.wrapping_add(1).to_be_bytes());
    }
    finish(first, meta);
    finish(second, meta);
    true
}

/// An independently generated TLS 1.2 ClientHello, carrying only a reserved
/// example hostname. Never copies the real SNI, random, session ID or key share.
const fn fake_hello() -> [u8; 76] {
    let mut p = [0u8; 76];
    p[0] = 22;
    p[1] = 3;
    p[2] = 1;
    p[4] = 71;
    p[5] = 1;
    p[8] = 67;
    p[9] = 3;
    p[10] = 3;
    let mut i = 11;
    while i < 43 {
        p[i] = 0xa5;
        i += 1;
    }
    p[45] = 2;
    p[47] = 0x2f;
    p[48] = 1;
    p[51] = 24;
    p[55] = 20;
    p[57] = 18;
    p[60] = 15;
    let host = *b"www.example.com";
    i = 0;
    while i < 15 {
        p[61 + i] = host[i];
        i += 1;
    }
    p
}

/// Fixed out-of-window sequence protects the real stream even if low TTL reaches
/// the endpoint. 2^30 exceeds the maximum scaled TCP receive window (RFC 7323).
pub(crate) fn fake_into(packet: &[u8], ttl: Option<u8>, out: &mut Vec<u8>) -> bool {
    out.clear();
    let Some(meta) = layout(packet) else {
        return false;
    };
    if ttl.is_some_and(|v| !(1..=32).contains(&v)) {
        return false;
    }
    out.extend_from_slice(&packet[..meta.payload]);
    out.extend_from_slice(&fake_hello());
    let seq = u32::from_be_bytes(
        packet[meta.tcp + 4..meta.tcp + 8]
            .try_into()
            .expect("TCP header"),
    );
    out[meta.tcp + 4..meta.tcp + 8].copy_from_slice(&seq.wrapping_sub(1 << 30).to_be_bytes());
    out[meta.tcp + 13] = 0x18; // ACK/PSH only; never forge SYN, FIN, RST, URG or ECN.
    out[meta.tcp + 18..meta.tcp + 20].fill(0);
    if let Some(ttl) = ttl {
        out[if meta.ipv6 { 7 } else { 8 }] = ttl;
    }
    finish(out, meta);
    true
}

/// Independent checksum-only fake. Real SEQ/ACK are retained so a DPI that
/// ignores TCP checksums may classify it; the endpoint must reject its checksum.
/// This opt-in mode can break a connection if a middlebox repairs the checksum.
pub(crate) fn checksum_fake_into(packet: &[u8], out: &mut Vec<u8>) -> bool {
    if !fake_into(packet, None, out) {
        return false;
    }
    let meta = layout(packet).expect("fake builder validated layout");
    out[meta.tcp + 4..meta.tcp + 12].copy_from_slice(&packet[meta.tcp + 4..meta.tcp + 12]);
    finish(out, meta);
    out[meta.tcp + 17] ^= 1; // Guaranteed different from the valid checksum.
    true
}

fn sum(bytes: &[u8]) -> u32 {
    // Exact pairs let the compiler vectorize the dominant checksum loop; the
    // optional odd byte is handled once instead of branching for every word.
    let (words, tail) = bytes.as_chunks::<2>();
    let value: u32 = words
        .iter()
        .map(|word| u16::from_be_bytes(*word) as u32)
        .sum();
    value + tail.first().map_or(0, |byte| (*byte as u32) << 8)
}
fn checksum(mut value: u32) -> u16 {
    while value > 0xffff {
        value = (value & 0xffff) + (value >> 16);
    }
    !(value as u16)
}
/// Fills the IPv4 header checksum and the UDP checksum of an IPv4 or IPv6 UDP packet with
/// a 20-byte IPv4 header or a 40-byte IPv6 header. False for anything else. Linux injects DNS
/// answers through a raw socket, which (unlike WinDivert's send) fills no UDP checksum.
#[cfg(any(test, target_os = "linux"))]
pub(crate) fn fill_udp_checksums(packet: &mut [u8]) -> bool {
    const UDP: u8 = 17;
    let (header, pseudo) = match packet.first().copied() {
        Some(0x45) if packet.len() >= 28 && packet[9] == UDP => {
            packet[10..12].fill(0);
            let value = checksum(sum(&packet[..20]));
            packet[10..12].copy_from_slice(&value.to_be_bytes());
            (20, sum(&packet[12..20]))
        }
        Some(byte) if byte >> 4 == 6 && packet.len() >= 48 && packet[6] == UDP => {
            (40, sum(&packet[8..40]))
        }
        _ => return false,
    };
    let length = packet.len() - header;
    if u16::from_be_bytes([packet[header + 4], packet[header + 5]]) as usize != length {
        return false;
    }
    packet[header + 6..header + 8].fill(0);
    let mut value = checksum(pseudo + length as u32 + u32::from(UDP) + sum(&packet[header..]));
    // A computed zero is sent as all ones; zero means "no checksum" (RFC 768).
    if value == 0 {
        value = 0xffff;
    }
    packet[header + 6..header + 8].copy_from_slice(&value.to_be_bytes());
    true
}
fn finish(packet: &mut [u8], meta: Layout) {
    let len = packet.len();
    let tcp_len = (len - meta.tcp) as u32;
    let pseudo = if meta.ipv6 {
        packet[4..6].copy_from_slice(&((len - 40) as u16).to_be_bytes());
        sum(&packet[8..40]) + tcp_len + 6
    } else {
        packet[2..4].copy_from_slice(&(len as u16).to_be_bytes());
        packet[10..12].fill(0);
        let value = checksum(sum(&packet[..meta.tcp]));
        packet[10..12].copy_from_slice(&value.to_be_bytes());
        sum(&packet[12..20]) + tcp_len + 6
    };
    packet[meta.tcp + 16..meta.tcp + 18].fill(0);
    let value = checksum(pseudo + sum(&packet[meta.tcp..]));
    packet[meta.tcp + 16..meta.tcp + 18].copy_from_slice(&value.to_be_bytes());
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use proptest::prelude::*;
    use taira_protocol::SplitAt;

    #[test]
    fn udp_checksums_fold_to_all_ones_for_ipv4_and_ipv6() {
        let mut v4 = vec![0x45, 0, 0, 33, 0, 0, 0, 0, 64, 17, 0xaa, 0xbb];
        v4.extend([192, 0, 2, 1, 192, 0, 2, 10]);
        v4.extend([
            0, 53, 0xc3, 0x50, 0, 13, 0xff, 0xff, b'h', b'e', b'l', b'l', b'o',
        ]);
        assert!(fill_udp_checksums(&mut v4));
        assert_eq!(checksum(sum(&v4[..20])), 0);
        let pseudo = sum(&v4[12..20]) + 13 + 17;
        assert_eq!(checksum(pseudo + sum(&v4[20..])), 0);
        let mut v6 = vec![0x60, 0, 0, 0, 0, 9, 17, 64];
        v6.extend([0x20, 0x01, 0x0d, 0xb8].iter().chain(&[0; 11]).chain(&[1]));
        v6.extend([0xfe, 0x80].iter().chain(&[0; 13]).chain(&[2]));
        v6.extend([0, 53, 0xc3, 0x50, 0, 9, 0, 0, b'x']);
        assert!(fill_udp_checksums(&mut v6));
        let pseudo = sum(&v6[8..40]) + 9 + 17;
        assert_eq!(checksum(pseudo + sum(&v6[40..])), 0);
        assert_ne!(&v6[46..48], &[0, 0]);
        // A wrong UDP length or another protocol is refused.
        let mut wrong = v4.clone();
        wrong[25] = 14;
        assert!(!fill_udp_checksums(&mut wrong));
        let mut tcp = v4.clone();
        tcp[9] = 6;
        assert!(!fill_udp_checksums(&mut tcp));
    }

    #[test]
    fn fake_has_independent_valid_hello_and_preserves_real_packet() {
        for ipv6 in [false, true] {
            let packet = fixture(ipv6);
            let original = packet.clone();
            let meta = layout(&packet).unwrap();
            for ttl in [None, Some(1), Some(32)] {
                let mut fake = Vec::new();
                assert!(fake_into(&packet, ttl, &mut fake));
                assert_eq!(packet, original);
                assert_eq!(&fake[meta.payload..], &fake_hello());
                assert!(hello_split_offset(&fake[meta.payload..], true)
                    .unwrap()
                    .is_some());
                assert!(!fake
                    .windows(b"example.org".len())
                    .any(|w| w == b"example.org"));
                let real_seq = tcp_view(&packet, 0).unwrap().sequence;
                assert_eq!(
                    tcp_view(&fake, 0).unwrap().sequence,
                    real_seq.wrapping_sub(1 << 30)
                );
                let hop = if ipv6 { 7 } else { 8 };
                assert_eq!(fake[hop], ttl.unwrap_or(packet[hop]));
                assert_eq!(fake[meta.tcp + 13], 0x18);
            }
            for ttl in [0, 33, 255] {
                assert!(!fake_into(&packet, Some(ttl), &mut Vec::new()));
            }
        }
    }

    pub(crate) fn fixture(ipv6: bool) -> Vec<u8> {
        let host = b"example.org";
        let mut hello = vec![3, 3];
        hello.extend([0u8; 32]);
        hello.extend([0, 0, 2, 0x13, 1, 1, 0]);
        let size = (host.len() + 9) as u16;
        hello.extend(size.to_be_bytes());
        hello.extend([0, 0]);
        hello.extend(((host.len() + 5) as u16).to_be_bytes());
        hello.extend(((host.len() + 3) as u16).to_be_bytes());
        hello.push(0);
        hello.extend((host.len() as u16).to_be_bytes());
        hello.extend(host);
        let mut tls = vec![22, 3, 1];
        tls.extend(((hello.len() + 4) as u16).to_be_bytes());
        tls.extend([1, 0, 0, hello.len() as u8]);
        tls.extend(hello);
        let tcp = if ipv6 { 40 } else { 20 };
        let mut packet = vec![0; tcp + 20];
        if ipv6 {
            packet[0] = 0x60;
            packet[6] = 6;
            packet[7] = 64;
            packet[8] = 0x20;
            packet[24] = 0x20;
        } else {
            packet[0] = 0x45;
            packet[8] = 64;
            packet[9] = 6;
            packet[12..20].copy_from_slice(&[192, 0, 2, 1, 198, 51, 100, 1]);
        }
        packet[tcp..tcp + 2].copy_from_slice(&50000u16.to_be_bytes());
        packet[tcp + 2..tcp + 4].copy_from_slice(&443u16.to_be_bytes());
        packet[tcp + 4..tcp + 8].copy_from_slice(&(u32::MAX - 5).to_be_bytes());
        packet[tcp + 12] = 0x50;
        packet[tcp + 13] = 0x99;
        packet.extend(tls);
        finish(
            &mut packet,
            Layout {
                tcp,
                payload: tcp + 20,
                ipv6,
            },
        );
        packet
    }
    #[test]
    fn reassembly_sequence_flags_and_checksums_match_for_ipv4_and_ipv6() {
        for ipv6 in [false, true] {
            for split_at in [SplitAt::Sni, SplitAt::Record1] {
                let packet = fixture(ipv6);
                let m = layout(&packet).unwrap();
                let (mut a, mut b) = (Vec::new(), Vec::new());
                assert!(split_into(&packet, split_at, &mut a, &mut b));
                let payload = [&a[m.payload..], &b[m.payload..]].concat();
                assert_eq!(payload, packet[m.payload..]);
                let offset = a.len() - m.payload;
                let seq = u32::from_be_bytes(b[m.tcp + 4..m.tcp + 8].try_into().unwrap());
                assert_eq!(seq, (u32::MAX - 5).wrapping_add(offset as u32));
                assert_eq!(a[m.tcp + 13] & 0x09, 0);
                assert_eq!(b[m.tcp + 13] & 0x09, 0x09);
                assert_eq!(b[m.tcp + 13] & 0x80, 0);
                for segment in [&a, &b] {
                    assert!(layout(segment).is_some());
                    let pseudo = if ipv6 {
                        sum(&segment[8..40])
                    } else {
                        assert_eq!(checksum(sum(&segment[..m.tcp])), 0);
                        sum(&segment[12..20])
                    };
                    assert_eq!(
                        checksum(
                            pseudo + (segment.len() - m.tcp) as u32 + 6 + sum(&segment[m.tcp..])
                        ),
                        0
                    );
                }
            }
        }
    }
    #[test]
    fn every_truncation_is_rejected() {
        let packet = fixture(false);
        for len in 0..packet.len() {
            assert!(!split_into(
                &packet[..len],
                SplitAt::Sni,
                &mut Vec::new(),
                &mut Vec::new()
            ));
        }
    }
    #[test]
    fn fragmented_and_unusual_tcp_packets_pass_through() {
        let mut packet = fixture(false);
        for flags in [0x02, 0x04, 0x20] {
            packet[33] = flags;
            assert!(!split_into(
                &packet,
                SplitAt::Sni,
                &mut Vec::new(),
                &mut Vec::new()
            ));
        }
        packet[33] = 0x18;
        packet[6] = 0x20;
        assert!(!split_into(
            &packet,
            SplitAt::Sni,
            &mut Vec::new(),
            &mut Vec::new()
        ));
    }
    fn assert_unsupported(packet: &[u8]) {
        for split_at in [SplitAt::Sni, SplitAt::Record1] {
            let (mut a, mut b) = (vec![0xaa], vec![0xbb]);
            assert!(!split_into(packet, split_at, &mut a, &mut b));
            assert!(a.is_empty() && b.is_empty());
        }
    }

    #[test]
    fn rejects_malformed_client_hello_envelopes_for_both_strategies() {
        // TLS record, handshake, session id, cipher list, compression and extension lengths.
        for (offset, bytes) in [
            (43, &[0x40, 0x01][..]),
            (46, &[0xff, 0xff, 0xff][..]),
            (49, &[2, 3][..]),
            (83, &[33][..]),
            (84, &[0, 3][..]),
            (88, &[0][..]),
            (89, &[1][..]),
            (90, &[0xff, 0xff][..]),
            (94, &[0xff, 0xff][..]),
            (96, &[0, 0][..]),
            (99, &[0, 0][..]),
        ] {
            let mut packet = fixture(false);
            packet[offset..offset + bytes.len()].copy_from_slice(bytes);
            assert_unsupported(&packet);
        }
    }

    fn update_fixture_lengths(packet: &mut [u8], has_extensions: bool) {
        let len = packet.len();
        packet[2..4].copy_from_slice(&(len as u16).to_be_bytes());
        packet[43..45].copy_from_slice(&((len - 45) as u16).to_be_bytes());
        packet[46..49].copy_from_slice(&((len - 49) as u32).to_be_bytes()[1..]);
        if has_extensions {
            packet[90..92].copy_from_slice(&((len - 92) as u16).to_be_bytes());
        }
    }

    #[test]
    fn rejects_empty_and_duplicate_sni_extensions_even_without_a_first_hostname() {
        let original = fixture(false);
        let mut empty = original.clone();
        empty.splice(92..92, [0, 0, 0, 2, 0, 0]);
        update_fixture_lengths(&mut empty, true);
        assert_unsupported(&empty);

        let mut duplicate = original.clone();
        duplicate[98] = 1; // Unknown name type in the first server_name extension.
        duplicate.extend_from_slice(&original[92..]);
        update_fixture_lengths(&mut duplicate, true);
        assert_unsupported(&duplicate);
    }

    #[test]
    fn record_strategy_accepts_legacy_hello_without_extensions() {
        let mut packet = fixture(false);
        packet.truncate(90);
        update_fixture_lengths(&mut packet, false);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        assert!(split_into(&packet, SplitAt::Record1, &mut a, &mut b));
        assert_eq!([&a[40..], &b[40..]].concat(), packet[40..]);
        // Without a server name, the sni position falls back to record2.
        assert!(split_into(&packet, SplitAt::Sni, &mut a, &mut b));
        assert_eq!(a.len() - 40, 2);
    }

    #[test]
    fn plaintext_record_size_limit_is_enforced_with_full_input_present() {
        let mut packet = fixture(false);
        packet.resize(45 + MAX_TLS_PLAINTEXT + 1, 0);
        let len = packet.len();
        packet[2..4].copy_from_slice(&(len as u16).to_be_bytes());
        packet[43..45].copy_from_slice(&((MAX_TLS_PLAINTEXT + 1) as u16).to_be_bytes());
        assert_unsupported(&packet);
    }

    #[test]
    fn authenticated_tcp_options_and_ipv6_extensions_are_preserved() {
        for option in [19, 29] {
            let mut packet = fixture(false);
            packet.splice(40..40, [option, 4, 0, 0]);
            packet[32] = 0x60;
            let len = packet.len();
            packet[2..4].copy_from_slice(&(len as u16).to_be_bytes());
            assert_unsupported(&packet);
        }
        let mut packet = fixture(true);
        packet[6] = 0; // Hop-by-hop extension header: outside the supported packet layout.
        assert_unsupported(&packet);
    }

    #[test]
    fn split_points_for_complete_and_partial_hellos() {
        let packet = fixture(false);
        let complete = &packet[40..];
        let host = complete
            .windows(11)
            .position(|w| w == b"example.org")
            .unwrap();
        assert_eq!(split_point(complete, SplitAt::Record1), Some(1));
        assert_eq!(split_point(complete, SplitAt::Record2), Some(2));
        assert_eq!(split_point(complete, SplitAt::Sni), Some(host + 5));
        for split_at in [SplitAt::Record1, SplitAt::Record2, SplitAt::Sni] {
            assert_eq!(first_segment_point(complete, split_at), None);
            assert_eq!(first_segment_point(&complete[..2], split_at), None);
        }

        // The first segment of a record that claims 1700 bytes.
        let mut first = complete.to_vec();
        first[3..5].copy_from_slice(&1700u16.to_be_bytes());
        first[6..9].copy_from_slice(&[0, 0x06, 0xa0]);
        assert_eq!(split_point(&first, SplitAt::Record2), None);
        assert_eq!(first_segment_point(&first, SplitAt::Record1), Some(1));
        assert_eq!(first_segment_point(&first, SplitAt::Record2), Some(2));
        assert_eq!(first_segment_point(&first, SplitAt::Sni), Some(host + 5));
        // The hostname continues in the next segment.
        assert_eq!(
            first_segment_point(&first[..host + 4], SplitAt::Sni),
            Some(2)
        );
        // A later extension continues in the next segment; the whole hostname is here.
        first[50..52].copy_from_slice(&1600u16.to_be_bytes());
        first.extend_from_slice(&[0, 21, 0x06, 0x00, 0, 0]);
        assert_eq!(first_segment_point(&first, SplitAt::Sni), Some(host + 5));
    }

    #[test]
    fn checksum_vectorizable_loop_preserves_odd_tail_and_maximum_packet_sums() {
        let bytes: Vec<u8> = (0..MAX_PACKET_LEN)
            .map(|index| (index * 137) as u8)
            .collect();
        for len in (0..129).chain([MAX_PACKET_LEN - 1, MAX_PACKET_LEN]) {
            let reference: u32 = bytes[..len]
                .iter()
                .enumerate()
                .map(|(index, byte)| (*byte as u32) << (if index % 2 == 0 { 8 } else { 0 }))
                .sum();
            assert_eq!(sum(&bytes[..len]), reference, "checksum tail at {len}");
        }
    }
    proptest! {
        #[test]
        fn arbitrary_input_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..70000)) {
            let (mut a, mut b) = (Vec::new(), Vec::new());
            split_into(&bytes, SplitAt::Sni, &mut a, &mut b);
            split_into(&bytes, SplitAt::Record1, &mut a, &mut b);
        }
        #[test]
        fn malformed_hello_lengths_never_escape_bounds(index in 40usize..115, byte in any::<u8>()) {
            let mut packet = fixture(false);
            if index < packet.len() { packet[index] = byte; }
            let (mut a, mut b) = (Vec::new(), Vec::new());
            if split_into(&packet, SplitAt::Sni, &mut a, &mut b) {
                prop_assert_eq!([&a[40..], &b[40..]].concat(), &packet[40..]);
            }
        }
        #[test]
        fn first_segment_points_stay_inside_the_segment(
            len in 0usize..73,
            index in 0usize..72,
            byte in any::<u8>(),
        ) {
            let mut payload = fixture(false)[40..].to_vec();
            payload[3..5].copy_from_slice(&1700u16.to_be_bytes());
            payload[index] = byte;
            for split_at in [SplitAt::Record1, SplitAt::Record2, SplitAt::Sni] {
                if let Some(point) = first_segment_point(&payload[..len], split_at) {
                    prop_assert!(point > 0 && point < len);
                }
            }
        }
    }
}
