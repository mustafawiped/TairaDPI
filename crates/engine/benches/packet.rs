//! No driver is loaded. This times parsing, copies, TCP segmentation, and checksums only.
#[path = "../tests/support/mod.rs"]
mod support;

use std::{
    hint::black_box,
    time::{Duration, Instant},
};
use taira_engine::packet::{split_into, MAX_PACKET_LEN};
use taira_protocol::Strategy;

fn bench(name: &str, packet: &[u8], strategy: Strategy, expected: bool) {
    let (mut a, mut b) = (
        Vec::with_capacity(MAX_PACKET_LEN),
        Vec::with_capacity(MAX_PACKET_LEN),
    );
    assert_eq!(split_into(packet, strategy, &mut a, &mut b), expected);
    // Amortize clock overhead and warm caches/code before measuring batches.
    let warm = Instant::now();
    let mut warm_iterations = 0u64;
    while warm.elapsed() < Duration::from_millis(100) {
        for _ in 0..1000 {
            black_box(split_into(
                black_box(packet),
                black_box(strategy),
                &mut a,
                &mut b,
            ));
            black_box((&a, &b));
        }
        warm_iterations += 1000;
    }
    let iterations = (warm_iterations / 5).clamp(10_000, 5_000_000);
    let mut nanos = [0f64; 31];
    for sample in &mut nanos {
        let started = Instant::now();
        for _ in 0..iterations {
            black_box(split_into(
                black_box(packet),
                black_box(strategy),
                &mut a,
                &mut b,
            ));
            black_box((&a, &b));
        }
        *sample = started.elapsed().as_nanos() as f64 / iterations as f64;
    }
    nanos.sort_by(f64::total_cmp);
    let median = nanos[15];
    // Percentiles describe batch mean timings, not per-packet latency distributions.
    println!(
        "{name}, {}, {iterations}, {:.1}, {:.1}, {:.0}, {:.1}",
        packet.len(),
        median,
        nanos[29],
        1e9 / median,
        packet.len() as f64 * 1e9 / median / 1_048_576.0
    );
}

fn main() {
    println!("Synthetic CPU-only microbenchmark; 31 batches, 100 ms warmup per case.");
    println!("case, input_bytes, iterations_per_batch, p50_batch_ns_per_packet, p95_batch_ns_per_packet, packets_per_second, input_MiB_per_second");
    for ipv6 in [false, true] {
        for len in [512, 1400] {
            let packet = support::packet(ipv6, len);
            let ip = if ipv6 { "ipv6" } else { "ipv4" };
            for (label, strategy) in [
                ("sni", Strategy::SniSplit),
                ("record", Strategy::TlsRecordSplit),
            ] {
                bench(&format!("{ip}_{len}_{label}"), &packet, strategy, true);
            }
        }
    }
    let mut application_data = support::packet(false, 1400);
    application_data[40] = 23;
    bench(
        "reject_application_data",
        &application_data,
        Strategy::SniSplit,
        false,
    );
    bench(
        "reject_truncated",
        &application_data[..100],
        Strategy::SniSplit,
        false,
    );
}
