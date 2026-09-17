//! Synthetic CPU-only processor benchmark. No driver, sockets or live traffic.
#[path = "../tests/support/mod.rs"]
mod support;
use std::{hint::black_box, time::Instant};
use taira_engine::stream::Processor;
use taira_protocol::{FakeMode, Settings};

fn fragment(packet: &[u8], start: usize, end: usize) -> Vec<u8> {
    let tcp = if packet[0] >> 4 == 6 { 40 } else { 20 };
    let header = tcp + 20;
    let mut out = packet[..header].to_vec();
    out.extend_from_slice(&packet[header + start..header + end]);
    let len = out.len();
    if tcp == 20 {
        out[2..4].copy_from_slice(&(len as u16).to_be_bytes());
    } else {
        out[4..6].copy_from_slice(&((len - 40) as u16).to_be_bytes());
    }
    let seq = u32::from_be_bytes(packet[tcp + 4..tcp + 8].try_into().unwrap());
    out[tcp + 4..tcp + 8].copy_from_slice(&seq.wrapping_add(start as u32).to_be_bytes());
    out
}

fn bench(name: &str, ipv6: bool, size: usize, reassemble: bool, fake: FakeMode) {
    let original = support::packet(ipv6, size);
    let tcp = if ipv6 { 40 } else { 20 };
    let mut packets = if reassemble {
        vec![fragment(&original, 0, 20), fragment(&original, 20, size)]
    } else {
        vec![original]
    };
    let mut processor = Processor::new(Settings {
        tcp_reassembly: reassemble,
        fake_mode: fake,
        ..Settings::default()
    })
    .unwrap();
    let mut tick = 0u64;
    let mut samples = [0f64; 31];
    for round in 0..32 {
        let started = Instant::now();
        for _ in 0..20_000 {
            tick += 1;
            for packet in &mut packets {
                packet[tcp..tcp + 2].copy_from_slice(&((tick as u16) | 1024).to_be_bytes());
                assert!(processor.process(
                    black_box(packet),
                    (),
                    0,
                    tick * 1000,
                    &mut |bytes, _, ready| {
                        black_box((bytes, ready));
                        true
                    }
                ));
            }
        }
        if round > 0 {
            samples[round - 1] = started.elapsed().as_nanos() as f64 / 20_000.0;
        }
    }
    samples.sort_by(f64::total_cmp);
    println!(
        "{name}, {}, {:.1}, {:.1}",
        packets.len(),
        samples[15],
        samples[29]
    );
}
fn main() {
    println!("CPU-only; 20,000 handshakes/batch; one warmup batch + 31 samples; no driver or IO.");
    println!("case, packets_per_handshake, p50_batch_ns_per_handshake, p95_batch_ns_per_handshake");
    bench("ipv4_512_default", false, 512, false, FakeMode::Off);
    bench("ipv6_1400_default", true, 1400, false, FakeMode::Off);
    bench("ipv4_512_ttl", false, 512, false, FakeMode::Ttl);
    bench("ipv4_512_reassemble", false, 512, true, FakeMode::Off);
    bench("ipv6_1400_reassemble_ttl", true, 1400, true, FakeMode::Ttl);
}
