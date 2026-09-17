use super::*;
use crate::packet::tests::fixture;
use taira_protocol::Strategy;

#[test]
fn reverse_profiles_send_later_bytes_first_and_preserve_stream() {
    for ipv6 in [false, true] {
        for strategy in [Strategy::ReverseTlsSplit, Strategy::ReverseSniSplit] {
            let original = fixture(ipv6);
            let mut p = Processor::new(Settings {
                strategy,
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
            if strategy == Strategy::ReverseTlsSplit {
                assert_eq!(packet::tcp_view(&out[1].0, 7).unwrap().payload.len(), 2);
            }
            let len = packet::tcp_view(&original, 7).unwrap().payload.len();
            for split in 1..len {
                let mut p = Processor::new(Settings {
                    strategy,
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
        let mut p = Processor::new(Settings {
            strategy: Strategy::ReverseTlsSplit,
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
        for port in 11000u16..11100 {
            let mut bytes = original.clone();
            bytes[20..22].copy_from_slice(&port.to_be_bytes());
            p.process(&mut bytes, 42, 7, 0, &mut |_, _, _| true);
        }
        assert_eq!(p.counters().fake_sent, 32);
    }
}

#[test]
fn reverse_send_failure_reinjects_full_original() {
    let original = fixture(false);
    let mut p = Processor::new(Settings {
        strategy: Strategy::ReverseTlsSplit,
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
fn enabled() -> Settings {
    Settings {
        tcp_reassembly: true,
        ..Settings::default()
    }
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
fn conflicting_overlap_flushes_unmodified_packets() {
    let original = fixture(false);
    let mut a = part(&original, 0, 20);
    let mut b = part(&original, 10, 30);
    b[40] ^= 1;
    let expected = vec![a.clone(), b.clone()];
    let mut p = Processor::new(enabled()).unwrap();
    let mut out = vec![];
    collect(&mut p, &mut a, 0, &mut out);
    collect(&mut p, &mut b, 1, &mut out);
    assert_eq!(
        out.iter().map(|x| x.0.clone()).collect::<Vec<_>>(),
        expected
    );
    assert_eq!(p.counters().reassembly_bypassed, 1);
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
fn fin_rst_and_new_syn_flush_held_data_without_modification() {
    let original = fixture(false);
    for flags in [0x11, 0x14, 0x02] {
        let mut p = Processor::new(enabled()).unwrap();
        let mut out = vec![];
        let mut first = part(&original, 0, 5);
        collect(&mut p, &mut first, 0, &mut out);
        let mut control = part(&original, 5, 5);
        control[33] = flags;
        collect(&mut p, &mut control, 1, &mut out);
        assert_eq!(out[0].0, first);
        assert_eq!(out[1].0, control);
        assert_eq!(p.pending_flows(), 0);
    }
}

#[test]
fn fake_is_first_deduplicated_rate_bounded_and_real_ttl_unchanged() {
    let original = fixture(false);
    let mut p = Processor::new(Settings {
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
    assert_eq!(p.counters().fake_sent, 32);
    bytes[20..22].copy_from_slice(&11000u16.to_be_bytes());
    p.process(&mut bytes, 42, 7, 1000, &mut |_, _, _| true);
    assert_eq!(p.counters().fake_sent, 33);
}

#[test]
fn fake_failure_reinjects_original_and_does_not_report_success() {
    let mut p = Processor::new(Settings {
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
    let mut p = Processor::new(Settings::default()).unwrap();
    let mut out = vec![];
    collect(&mut p, &mut bytes, 0, &mut out);
    assert_eq!(out[0].0, bytes);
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
    let mut attempts = 0;
    assert!(!p.expire(120, &mut |_, _, _| {
        attempts += 1;
        false
    }));
    assert_eq!(attempts, 4);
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
    assert!(p.counters().reassembly_bypassed > 0);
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
    let mut p = Processor::new(Settings {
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
