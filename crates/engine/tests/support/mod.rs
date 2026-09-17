//! Synthetic TLS 1.3-like ClientHello. No browsing data or real host is captured.

fn extension(extensions: &mut Vec<u8>, kind: u16, bytes: &[u8]) {
    extensions.extend(kind.to_be_bytes());
    extensions.extend((bytes.len() as u16).to_be_bytes());
    extensions.extend(bytes);
}

pub fn packet(ipv6: bool, tls_payload_len: usize) -> Vec<u8> {
    let mut extensions = Vec::new();
    extension(&mut extensions, 0x0a0a, &[]); // GREASE
    let host = b"benchmark.example.org";
    let mut sni = Vec::new();
    sni.extend(((host.len() + 3) as u16).to_be_bytes());
    sni.push(0);
    sni.extend((host.len() as u16).to_be_bytes());
    sni.extend(host);
    extension(&mut extensions, 0, &sni);
    extension(&mut extensions, 10, &[0, 6, 0, 29, 0, 23, 0, 24]);
    extension(&mut extensions, 13, &[0, 8, 4, 3, 8, 4, 4, 1, 8, 7]);
    extension(&mut extensions, 43, &[4, 3, 4, 3, 3]);
    extension(&mut extensions, 45, &[1, 1]);
    extension(&mut extensions, 16, b"\0\x0c\x02h2\x08http/1.1");
    let mut key_share = vec![0, 36, 0, 29, 0, 32];
    key_share.extend([0x5a; 32]);
    extension(&mut extensions, 51, &key_share);

    let mut hello = vec![3, 3];
    hello.extend([0x42; 32]);
    hello.push(32);
    hello.extend([0x24; 32]);
    hello.extend([0, 6, 0x13, 1, 0x13, 2, 0x13, 3]);
    hello.extend([1, 0]);
    let padding = tls_payload_len
        .checked_sub(9 + hello.len() + 2 + extensions.len() + 4)
        .expect("fixture target too small");
    extension(&mut extensions, 21, &vec![0; padding]);
    hello.extend((extensions.len() as u16).to_be_bytes());
    hello.extend(extensions);

    let mut tls = vec![22, 3, 1];
    tls.extend(((hello.len() + 4) as u16).to_be_bytes());
    tls.push(1);
    tls.extend(&((hello.len() as u32).to_be_bytes())[1..]);
    tls.extend(hello);
    assert_eq!(tls.len(), tls_payload_len);

    let tcp = if ipv6 { 40 } else { 20 };
    let mut packet = vec![0; tcp + 20];
    if ipv6 {
        packet[0] = 0x60;
        packet[4..6].copy_from_slice(&((20 + tls.len()) as u16).to_be_bytes());
        packet[6] = 6;
        packet[7] = 64;
        packet[8..12].copy_from_slice(&[0x20, 1, 0x0d, 0xb8]);
        packet[24..28].copy_from_slice(&[0x20, 1, 0x0d, 0xb8]);
        packet[23] = 1;
        packet[39] = 2;
    } else {
        packet[0] = 0x45;
        packet[2..4].copy_from_slice(&((40 + tls.len()) as u16).to_be_bytes());
        packet[6] = 0x40; // Do not fragment.
        packet[8] = 64;
        packet[9] = 6;
        packet[12..20].copy_from_slice(&[192, 0, 2, 1, 198, 51, 100, 1]);
    }
    packet[tcp..tcp + 2].copy_from_slice(&50000u16.to_be_bytes());
    packet[tcp + 2..tcp + 4].copy_from_slice(&443u16.to_be_bytes());
    packet[tcp + 4..tcp + 8].copy_from_slice(&1234567u32.to_be_bytes());
    packet[tcp + 12] = 0x50;
    packet[tcp + 13] = 0x18; // ACK + PSH
    packet[tcp + 14..tcp + 16].copy_from_slice(&65535u16.to_be_bytes());
    packet.extend(tls);
    packet
}
