use super::*;
use crate::packet::tests::fixture;
use taira_protocol::SplitAt;

#[test]
fn reverse_profiles_send_later_bytes_first_and_preserve_stream() {
    for ipv6 in [false, true] {
        for (split_at, order) in [
            (SplitAt::Record2, SplitOrder::Reverse),
            (SplitAt::Sni, SplitOrder::Reverse),
        ] {
            let original = fixture(ipv6);
            let mut p = Processor::new(Profile {
                split_at,
                order,
                ..enabled()
            })
            .unwrap();
            let mut out = vec![];
            assert!(collect(&mut p, &mut original.clone(), 0, &mut out));
            assert_stream(&original, &out);
            let base = packet::tcp_view(&original, 7).unwrap().sequence;
            assert!(
                packet::tcp_view(&out[0].0, 7)
                    .unwrap()
                    .sequence
                    .wrapping_sub(base)
                    > 0
            );
            assert_eq!(packet::tcp_view(&out[1].0, 7).unwrap().sequence, base);
            if split_at == SplitAt::Record2 {
                assert_eq!(packet::tcp_view(&out[1].0, 7).unwrap().payload.len(), 2);
            }
            let len = packet::tcp_view(&original, 7).unwrap().payload.len();
            for split in 1..len {
                let mut p = Processor::new(Profile {
                    split_at,
                    order,
                    ..enabled()
                })
                .unwrap();
                let mut out = vec![];
                collect(&mut p, &mut part(&original, 0, split), 0, &mut out);
                collect(&mut p, &mut part(&original, split, len), 1, &mut out);
                assert_stream(&original, &out);
                assert_eq!(p.counters().reassembled, 1);
                let offsets: Vec<_> = out
                    .iter()
                    .map(|(bytes, _, _)| {
                        packet::tcp_view(bytes, 7)
                            .unwrap()
                            .sequence
                            .wrapping_sub(base)
                    })
                    .collect();
                assert!(offsets.windows(2).all(|w| w[0] >= w[1]));
            }
        }
    }
}

#[test]
fn checksum_and_sequence_fakes_are_separate_and_budget_counts_packets() {
    for mode in [FakeMode::WrongChecksum, FakeMode::SequenceAndChecksum] {
        let original = fixture(false);
        let mut p = Processor::new(Profile {
            split_at: SplitAt::Record2,
            order: SplitOrder::Reverse,
            fake_mode: mode,
            ..enabled()
        })
        .unwrap();
        let mut out = vec![];
        collect(&mut p, &mut original.clone(), 0, &mut out);
        let count = if mode == FakeMode::WrongChecksum {
            1
        } else {
            2
        };
        assert_eq!(p.counters().fake_sent, count);
        assert_stream(&original, &out[count as usize..]);
        let seq = packet::tcp_view(&original, 7).unwrap().sequence;
        assert_eq!(packet::tcp_view(&out[0].0, 7).unwrap().sequence, seq);
        if count == 2 {
            assert_eq!(
                packet::tcp_view(&out[1].0, 7).unwrap().sequence,
                seq.wrapping_sub(1 << 30)
            );
        }
        for port in 11000u16..11600 {
            let mut bytes = original.clone();
            bytes[20..22].copy_from_slice(&port.to_be_bytes());
            p.process(&mut bytes, 42, 7, 0, &mut |_, _, _| true);
        }
        let expected = if mode == FakeMode::WrongChecksum {
            601
        } else {
            1024
        };
        assert_eq!(p.counters().fake_sent, expected);
    }
}

#[test]
fn reverse_send_failure_reinjects_full_original() {
    let original = fixture(false);
    let mut p = Processor::new(Profile {
        split_at: SplitAt::Record2,
        order: SplitOrder::Reverse,
        ..enabled()
    })
    .unwrap();
    let mut emitted = vec![];
    assert!(
        !p.process(&mut original.clone(), (), 0, 0, &mut |bytes, _, _| {
            emitted.push(bytes.to_vec());
            emitted.len() != 2
        })
    );
    assert_eq!(emitted.last().unwrap(), &original);
    assert_eq!(p.counters().split, 0);
}

fn part(packet: &[u8], start: usize, end: usize) -> Vec<u8> {
    let tcp = if packet[0] >> 4 == 6 { 40 } else { 20 };
    let header = tcp + 20;
    let mut bytes = packet[..header].to_vec();
    bytes.extend_from_slice(&packet[header + start..header + end]);
    let length = bytes.len();
    if tcp == 20 {
        bytes[2..4].copy_from_slice(&(length as u16).to_be_bytes());
    } else {
        bytes[4..6].copy_from_slice(&((length - 40) as u16).to_be_bytes());
    }
    let sequence = u32::from_be_bytes(packet[tcp + 4..tcp + 8].try_into().unwrap());
    bytes[tcp + 4..tcp + 8].copy_from_slice(&sequence.wrapping_add(start as u32).to_be_bytes());
    bytes[tcp + 13] = 0x18;
    bytes
}
fn enabled() -> Profile {
    Profile {
        tcp_reassembly: true,
        ..Profile::default()
    }
}
/// Fixture ClientHello whose record claims 1700 bytes: the first segment of a large hello.
fn incomplete(ipv6: bool) -> Vec<u8> {
    let mut packet = fixture(ipv6);
    let at = if ipv6 { 60 } else { 40 };
    packet[at + 3..at + 5].copy_from_slice(&1700u16.to_be_bytes());
    packet[at + 6..at + 9].copy_from_slice(&[0, 0x06, 0xa0]);
    packet
}
fn profile(split_at: SplitAt, order: SplitOrder) -> Profile {
    Profile {
        split_at,
        order,
        ..Profile::default()
    }
}
fn payload_len(bytes: &[u8]) -> usize {
    packet::tcp_view(bytes, 7).unwrap().payload.len()
}
fn first_segment(ipv6: bool) -> Vec<u8> {
    part(&incomplete(ipv6), 0, payload_len(&fixture(ipv6)))
}
fn collect(
    p: &mut Processor<u32>,
    bytes: &mut [u8],
    now: u64,
    out: &mut Vec<(Vec<u8>, u32, bool)>,
) -> bool {
    p.process(bytes, 42, 7, now, &mut |b, m, c| {
        out.push((b.to_vec(), m, c));
        true
    })
}
fn assert_stream(original: &[u8], output: &[(Vec<u8>, u32, bool)]) {
    let expected = packet::tcp_view(original, 7).unwrap();
    let mut assembled = vec![None; expected.payload.len()];
    for (bytes, metadata, _) in output {
        assert_eq!(*metadata, 42);
        let segment = packet::tcp_view(bytes, 7).unwrap();
        let offset = segment.sequence.wrapping_sub(expected.sequence) as usize;
        for (at, byte) in segment.payload.iter().enumerate() {
            if let Some(previous) = assembled[offset + at] {
                assert_eq!(previous, *byte);
            }
            assembled[offset + at] = Some(*byte);
        }
        assert!(bytes.len() <= original.len());
    }
    assert_eq!(
        assembled,
        expected
            .payload
            .iter()
            .copied()
            .map(Some)
            .collect::<Vec<_>>()
    );
}

#[test]
fn first_segment_is_split_without_reassembly() {
    for ipv6 in [false, true] {
        for (split_at, order, head) in [
            (SplitAt::Record1, SplitOrder::Normal, 1),
            (SplitAt::Record2, SplitOrder::Normal, 2),
            (SplitAt::Record2, SplitOrder::Reverse, 2),
        ] {
            let first = first_segment(ipv6);
            let mut p = Processor::new(profile(split_at, order)).unwrap();
            let mut out = vec![];
            assert!(collect(&mut p, &mut first.clone(), 0, &mut out));
            assert_eq!(out.len(), 2);
            let (lead, tail) = if order == SplitOrder::Reverse {
                (&out[1], &out[0])
            } else {
                (&out[0], &out[1])
            };
            assert_eq!(payload_len(&lead.0), head);
            assert_eq!(
                payload_len(&lead.0) + payload_len(&tail.0),
                payload_len(&first)
            );
            assert_stream(&first, &out);
            assert_eq!((p.counters().split, p.counters().first_segment), (1, 1));
            assert_eq!(p.pending_flows(), 0);
        }
    }
}

#[test]
fn first_segment_sequence_wraps() {
    let mut first = first_segment(false);
    first[24..28].copy_from_slice(&(u32::MAX - 1).to_be_bytes());
    let mut p = Processor::new(Profile::default()).unwrap();
    let mut out = vec![];
    collect(&mut p, &mut first, 0, &mut out);
    assert_eq!(packet::tcp_view(&out[1].0, 7).unwrap().sequence, 0);
}

#[test]
fn sni_position_inside_first_segment_or_record2() {
    let whole = first_segment(false);
    let host = packet::tcp_view(&whole, 7)
        .unwrap()
        .payload
        .windows(11)
        .position(|w| w == b"example.org")
        .unwrap();
    let mut p = Processor::new(profile(SplitAt::Sni, SplitOrder::Normal)).unwrap();
    let mut out = vec![];
    collect(&mut p, &mut whole.clone(), 0, &mut out);
    assert_eq!(payload_len(&out[0].0), host + 5);
    let cut = part(&incomplete(false), 0, host + 4); // hostname not complete in this segment
    let mut p = Processor::new(profile(SplitAt::Sni, SplitOrder::Normal)).unwrap();
    out.clear();
    collect(&mut p, &mut cut.clone(), 0, &mut out);
    assert_eq!(payload_len(&out[0].0), 2);
}

#[test]
fn reassembly_timeout_releases_through_first_segment() {
    let first = first_segment(false);
    let mut p = Processor::new(enabled()).unwrap();
    let mut out = vec![];
    assert!(collect(&mut p, &mut first.clone(), 0, &mut out));
    assert!(out.is_empty());
    assert!(p.expire(HOLD_TIMEOUT_MS, &mut |b, m, c| {
        out.push((b.to_vec(), m, c));
        true
    }));
    assert_eq!(out.len(), 2);
    assert_eq!(payload_len(&out[0].0), 2);
    assert_eq!(
        (p.counters().first_segment, p.counters().reassembled),
        (1, 0)
    );
}

#[test]
fn fake_precedes_first_segment_pieces() {
    let first = first_segment(false);
    let mut p = Processor::new(Profile {
        fake_mode: FakeMode::Ttl,
        fake_ttl: 32,
        ..Profile::default()
    })
    .unwrap();
    let mut out = vec![];
    collect(&mut p, &mut first.clone(), 0, &mut out);
    assert_eq!(out.len(), 3);
    assert_eq!(out[0].0[8], 32);
    assert_stream(&first, &out[1..]);
}

#[test]
fn fake_budget_is_1024_packets_per_second() {
    let original = fixture(false);
    let mut p = Processor::new(Profile {
        fake_mode: FakeMode::WrongSequence,
        ..Profile::default()
    })
    .unwrap();
    let mut out = vec![];
    for port in 10_000..11_100u16 {
        let mut bytes = original.clone();
        bytes[20..22].copy_from_slice(&port.to_be_bytes());
        collect(&mut p, &mut bytes, 0, &mut out);
    }
    assert_eq!(p.counters().fake_sent, 1024);
    assert_eq!(p.counters().split, 1100);
}

#[test]
fn every_tcp_boundary_and_sequence_wrap_preserve_original_stream() {
    for ipv6 in [false, true] {
        let original = fixture(ipv6);
        let len = packet::tcp_view(&original, 7).unwrap().payload.len();
        for split in 1..len {
            let mut p = Processor::new(enabled()).unwrap();
            let mut out = vec![];
            assert!(collect(&mut p, &mut part(&original, 0, split), 0, &mut out));
            assert!(out.is_empty());
            assert!(collect(
                &mut p,
                &mut part(&original, split, len),
                1,
                &mut out
            ));
            assert_stream(&original, &out);
            assert_eq!(p.counters().reassembled, 1);
            assert_eq!(p.pending_flows(), 0);
            assert_eq!(p.buffered_bytes(), 0);
            assert!(p.scratch.iter().all(|b| *b == 0));
        }
    }
}

#[test]
fn out_of_order_continuations_and_identical_overlap_are_supported() {
    let original = fixture(false);
    let len = packet::tcp_view(&original, 7).unwrap().payload.len();
    let mut p = Processor::new(enabled()).unwrap();
    let mut out = vec![];
    for (index, (start, end)) in [(0, 9), (30, len), (4, 20), (20, 35)]
        .into_iter()
        .enumerate()
    {
        assert!(collect(
            &mut p,
            &mut part(&original, start, end),
            index as u64,
            &mut out
        ));
    }
    assert_stream(&original, &out);
    assert_eq!(p.counters().reassembled, 1);
}

#[test]
fn conflicting_overlap_releases_through_first_segment() {
    let original = fixture(false);
    let mut a = part(&original, 0, 20);
    let mut b = part(&original, 10, 30);
    b[40] ^= 1;
    let mut p = Processor::new(enabled()).unwrap();
    let mut out = vec![];
    collect(&mut p, &mut a, 0, &mut out);
    collect(&mut p, &mut b, 1, &mut out);
    assert_eq!(out.len(), 3);
    assert_stream(&a, &out[..2]);
    assert_eq!(out[2].0, b);
    assert_eq!(p.counters().first_segment, 1);
    assert_eq!(p.pending_flows(), 0);
}

#[test]
fn idle_timeout_and_stop_flush_without_waiting_for_more_packets() {
    let original = fixture(false);
    let mut p = Processor::new(enabled()).unwrap();
    let mut out = vec![];
    let mut bytes = part(&original, 0, 4);
    collect(&mut p, &mut bytes, 10, &mut out);
    assert_eq!(p.wait_ms(10), Some(120));
    p.expire(129, &mut |_, _, _| panic!("too early"));
    p.expire(130, &mut |b, m, c| {
        out.push((b.to_vec(), m, c));
        true
    });
    assert_eq!(out[0].0, bytes);
    assert_eq!(p.wait_ms(130), None);
    collect(&mut p, &mut bytes, 140, &mut out);
    p.flush(&mut |b, m, c| {
        out.push((b.to_vec(), m, c));
        true
    });
    assert_eq!(p.pending_flows(), 0);
    assert_eq!(p.buffered_bytes(), 0);
    assert_eq!(out.len(), 2);
}

#[test]
fn flow_and_segment_limits_pass_through_without_unbounded_growth() {
    let original = fixture(false);
    let mut p = Processor::new(enabled()).unwrap();
    let mut out = vec![];
    for port in 10000..10000 + MAX_FLOWS as u16 + 1 {
        let mut bytes = part(&original, 0, 1);
        bytes[20..22].copy_from_slice(&port.to_be_bytes());
        collect(&mut p, &mut bytes, 0, &mut out);
    }
    assert_eq!(p.pending_flows(), MAX_FLOWS);
    assert_eq!(out.len(), 1);
    assert!(p.buffered_bytes() <= MAX_BUFFERED_BYTES);
    p.flush(&mut |_, _, _| true);
    out.clear();
    for _ in 0..=MAX_SEGMENTS {
        collect(&mut p, &mut part(&original, 0, 1), 0, &mut out);
    }
    assert_eq!(p.pending_flows(), 0);
    assert_eq!(out.len(), MAX_SEGMENTS + 1);
}

#[test]
fn fin_rst_and_new_syn_release_held_data_through_first_segment() {
    let original = fixture(false);
    for flags in [0x11, 0x14, 0x02] {
        let mut p = Processor::new(enabled()).unwrap();
        let mut out = vec![];
        let mut first = part(&original, 0, 5);
        collect(&mut p, &mut first, 0, &mut out);
        let mut control = part(&original, 5, 5);
        control[33] = flags;
        collect(&mut p, &mut control, 1, &mut out);
        assert_eq!(out.len(), 3);
        assert_stream(&first, &out[..2]);
        assert_eq!(out[2].0, control);
        assert_eq!(p.pending_flows(), 0);
    }
}

#[test]
fn fake_is_first_deduplicated_rate_bounded_and_real_ttl_unchanged() {
    let original = fixture(false);
    let mut p = Processor::new(Profile {
        fake_mode: FakeMode::Ttl,
        fake_ttl: 2,
        ..enabled()
    })
    .unwrap();
    let mut out = vec![];
    let mut bytes = original.clone();
    assert!(collect(&mut p, &mut bytes, 0, &mut out));
    assert_eq!(out[0].0[8], 2);
    assert_eq!(out[1].0[8], 64);
    assert_eq!(out[2].0[8], 64);
    assert_stream(&original, &out[1..]);
    assert_eq!(p.counters().fake_sent, 1);
    collect(&mut p, &mut bytes, 1, &mut out);
    assert_eq!(p.counters().fake_sent, 1);
    for port in 10000..10100 {
        bytes[20..22].copy_from_slice(&(port as u16).to_be_bytes());
        p.process(&mut bytes, 42, 7, 2, &mut |_, _, _| true);
    }
    assert_eq!(p.counters().fake_sent, 101);
    bytes[20..22].copy_from_slice(&11000u16.to_be_bytes());
    p.process(&mut bytes, 42, 7, 1000, &mut |_, _, _| true);
    assert_eq!(p.counters().fake_sent, 102);
}

#[test]
fn fake_failure_reinjects_original_and_does_not_report_success() {
    let mut p = Processor::new(Profile {
        fake_mode: FakeMode::WrongSequence,
        ..enabled()
    })
    .unwrap();
    let mut bytes = fixture(false);
    let original = bytes.clone();
    let mut emitted = vec![];
    assert!(!p.process(&mut bytes, 42, 7, 0, &mut |b, _, _| {
        emitted.push(b.to_vec());
        emitted.len() != 1
    }));
    assert_eq!(emitted[1], original);
    assert_eq!(p.counters().fake_sent, 0);
}

#[test]
fn reassembly_off_does_not_hold_and_interface_scope_isolated() {
    let original = fixture(false);
    let mut bytes = part(&original, 0, 5);
    let mut p = Processor::new(Profile::default()).unwrap();
    let mut out = vec![];
    collect(&mut p, &mut bytes, 0, &mut out);
    assert_eq!(out.len(), 2);
    assert_stream(&bytes, &out);
    assert_eq!(p.pending_flows(), 0);
    let mut p = Processor::new(enabled()).unwrap();
    p.process(&mut bytes, 42, 7, 0, &mut |_, _, _| true);
    p.process(&mut bytes, 42, 8, 0, &mut |_, _, _| true);
    assert_eq!(p.pending_flows(), 2);
}

#[test]
fn retransmissions_do_not_extend_deadline_and_send_failure_drains_all_held_packets() {
    let original = fixture(false);
    let mut p = Processor::new(enabled()).unwrap();
    for now in [0, 40, 80, 119] {
        assert!(p.process(
            &mut part(&original, 0, 5),
            now,
            7,
            now,
            &mut |_, _, _| panic!("still held")
        ));
        assert_eq!(p.wait_ms(now), Some((120 - now) as u32));
    }
    let mut attempts = vec![];
    assert!(!p.expire(120, &mut |bytes, metadata, _| {
        attempts.push((payload_len(bytes), metadata));
        false
    }));
    // The first copy's leading piece, that copy unchanged, then the 3 retransmits.
    assert_eq!(attempts, [(2, 0), (5, 0), (5, 40), (5, 80), (5, 119)]);
    assert_eq!(p.buffered_bytes(), 0);
    assert_eq!(p.pending_flows(), 0);
}

#[test]
fn aggregate_and_per_flow_byte_limits_remain_bounded() {
    let mut original = fixture(false);
    original.resize(40 + 5000, 0);
    original[2..4].copy_from_slice(&(5040u16).to_be_bytes());
    let mut p = Processor::new(enabled()).unwrap();
    let mut forwarded = 0;
    for port in 10000u16..10064 {
        original[20..22].copy_from_slice(&port.to_be_bytes());
        for (start, end) in std::iter::once((0, 1)).chain(std::iter::repeat_n((100, 5000), 16)) {
            assert!(p.process(
                &mut part(&original, start, end),
                (),
                0,
                0,
                &mut |_, _, _| {
                    forwarded += 1;
                    true
                }
            ));
            assert!(p.buffered_bytes() <= MAX_BUFFERED_BYTES);
            assert!(p.flows.values().all(|flow| flow.bytes <= MAX_FLOW_BYTES));
        }
    }
    assert!(forwarded > 0);
    p.flush(&mut |_, _, _| true);
    assert_eq!(p.buffered_bytes(), 0);
}

#[test]
fn aggregate_budget_is_reached_before_flow_count_limit() {
    let mut original = fixture(false);
    original.resize(5040, 0);
    original[2..4].copy_from_slice(&5040u16.to_be_bytes());
    let mut p = Processor::new(enabled()).unwrap();
    let mut forwarded = 0;
    let mut peak = 0;
    for port in 10000u16..10064 {
        original[20..22].copy_from_slice(&port.to_be_bytes());
        for (start, end) in std::iter::once((0, 1)).chain(std::iter::repeat_n((100, 5000), 12)) {
            assert!(p.process(
                &mut part(&original, start, end),
                (),
                0,
                0,
                &mut |_, _, _| {
                    forwarded += 1;
                    true
                }
            ));
            peak = peak.max(p.buffered_bytes());
            assert!(p.buffered_bytes() <= MAX_BUFFERED_BYTES);
        }
    }
    assert!(peak > MAX_BUFFERED_BYTES - MAX_FLOW_BYTES);
    assert!(forwarded > 0);
    assert!(p.pending_flows() < MAX_FLOWS);
    p.flush(&mut |_, _, _| true);
    assert_eq!(p.buffered_bytes(), 0);
}

#[test]
fn fake_cache_expires_and_is_bounded_without_payload_storage() {
    let mut p = Processor::new(Profile {
        fake_mode: FakeMode::WrongSequence,
        ..enabled()
    })
    .unwrap();
    let mut bytes = fixture(false);
    for i in 0..600u32 {
        bytes[20..22].copy_from_slice(&(10000 + i as u16).to_be_bytes());
        assert!(p.process(&mut bytes, (), 0, i as u64 * 40, &mut |_, _, _| true));
        assert!(p.recent.len() <= RECENT_FAKES);
    }
    let before = p.counters().fake_sent;
    assert!(p.process(&mut bytes, (), 0, 30000, &mut |_, _, _| true));
    assert_eq!(p.counters().fake_sent, before + 1);
    assert_eq!(p.recent.len(), 1);
}

proptest::proptest! {
    #[test]
    fn arbitrary_fragment_offsets_and_bytes_preserve_bounds(
        fragments in proptest::collection::vec((0u32..30000, proptest::collection::vec(proptest::num::u8::ANY,0..256)),0..50)
    ) {
        let original=fixture(false);
        let mut p=Processor::new(enabled()).unwrap();
        p.process(&mut part(&original,0,1),(),0,0,&mut |_,_,_|true);
        for (offset,payload) in fragments {
            let mut bytes=part(&original,0,0);
            let seq=packet::tcp_view(&original,0).unwrap().sequence.wrapping_add(offset);
            bytes[24..28].copy_from_slice(&seq.to_be_bytes());
            bytes.extend(payload);
            let len=bytes.len() as u16;
            bytes[2..4].copy_from_slice(&len.to_be_bytes());
            p.process(&mut bytes,(),0,1,&mut |_,_,_|true);
            proptest::prop_assert!(p.buffered_bytes()<=MAX_BUFFERED_BYTES);
            proptest::prop_assert!(p.pending_flows()<=MAX_FLOWS);
        }
        p.flush(&mut |_,_,_|true);
        proptest::prop_assert_eq!(p.buffered_bytes(),0);
    }
}

/// The fixture's local port.
const PORT: u16 = 50000;

#[test]
fn probe_rules_apply_only_to_their_port_and_only_while_held() {
    let probes = Arc::<ProbeRules>::default();
    let mut p = Processor::new(Profile::default())
        .unwrap()
        .with_probes(probes.clone());
    let packet = fixture(false);
    let mut pieces = |now| {
        let mut out = vec![];
        assert!(collect(&mut p, &mut packet.clone(), now, &mut out));
        assert_stream(&packet, &out);
        out.iter()
            .map(|(bytes, _, _)| payload_len(bytes))
            .collect::<Vec<_>>()
    };
    let whole = payload_len(&packet);
    assert_eq!(pieces(0), [2, whole - 2]);

    let untouched = probes.hold(([127, 0, 0, 1], PORT).into(), Rule::Untouched);
    assert_eq!(pieces(1), [whole]);
    drop(untouched);

    let candidate = profile(SplitAt::Record1, SplitOrder::Reverse);
    let other = [
        probes.hold(([127, 0, 0, 1], PORT + 1).into(), Rule::Use(candidate)),
        // The same number on IPv6 is another port.
        probes.hold(
            ([0, 0, 0, 0, 0, 0, 0, 1], PORT).into(),
            Rule::Use(candidate),
        ),
    ];
    assert_eq!(pieces(2), [2, whole - 2]);
    let held = probes.hold(([127, 0, 0, 1], PORT).into(), Rule::Use(candidate));
    assert_eq!(pieces(3), [whole - 1, 1]);
    drop(held);
    drop(other);
    assert_eq!(pieces(4), [2, whole - 2]);
}

#[test]
fn a_held_probe_flow_is_released_with_its_own_profile() {
    let probes = Arc::<ProbeRules>::default();
    let mut p = Processor::new(enabled())
        .unwrap()
        .with_probes(probes.clone());
    let rule = probes.hold(
        ([127, 0, 0, 1], PORT).into(),
        Rule::Use(Profile {
            split_at: SplitAt::Record1,
            ..enabled()
        }),
    );
    let mut out = vec![];
    assert!(collect(&mut p, &mut first_segment(false), 0, &mut out));
    assert!(out.is_empty());
    // The probe ended, but its first segment is still held.
    drop(rule);
    assert!(p.expire(HOLD_TIMEOUT_MS, &mut |b, m, c| {
        out.push((b.to_vec(), m, c));
        true
    }));
    assert_eq!(payload_len(&out[0].0), 1);
}
