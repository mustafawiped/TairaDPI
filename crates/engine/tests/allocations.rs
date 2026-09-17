mod support;

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    hint::black_box,
};
use taira_engine::packet::{split_into, MAX_PACKET_LEN};
use taira_protocol::Strategy;

struct CountingAllocator;

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

fn record_allocation() {
    let _ = ENABLED.try_with(|enabled| {
        if enabled.get() {
            let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        }
    });
}

// SAFETY: every operation forwards the unchanged allocation contract to System.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_allocation();
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_allocation();
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record_allocation();
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn complete_hello_processor_with_fake_modes_has_no_per_packet_allocations() {
    use taira_engine::stream::Processor;
    use taira_protocol::{FakeMode, Settings};
    for mode in [
        FakeMode::Off,
        FakeMode::WrongSequence,
        FakeMode::Ttl,
        FakeMode::WrongChecksum,
        FakeMode::SequenceAndChecksum,
    ] {
        let mut processor = Processor::new(Settings {
            tcp_reassembly: true,
            fake_mode: mode,
            ..Settings::default()
        })
        .unwrap();
        let mut packet = support::packet(false, 512);
        ALLOCATIONS.with(|count| count.set(0));
        ENABLED.with(|enabled| enabled.set(true));
        let mut success = true;
        for now in 0..1000u64 {
            success &= processor.process(
                black_box(&mut packet),
                (),
                0,
                now * 1000,
                &mut |bytes, _, _| {
                    black_box(bytes);
                    true
                },
            );
        }
        ENABLED.with(|enabled| enabled.set(false));
        assert!(success);
        assert_eq!(ALLOCATIONS.with(Cell::get), 0, "mode {mode:?}");
    }
}

#[test]
fn reusable_packet_path_makes_no_heap_allocations() {
    let packets = [support::packet(false, 512), support::packet(true, 1400)];
    let (mut first, mut second) = (
        Vec::with_capacity(MAX_PACKET_LEN),
        Vec::with_capacity(MAX_PACKET_LEN),
    );
    ALLOCATIONS.with(|count| count.set(0));
    ENABLED.with(|enabled| enabled.set(true));
    let mut success = true;
    for _ in 0..1000 {
        for packet in &packets {
            for strategy in [Strategy::SniSplit, Strategy::TlsRecordSplit] {
                success &= split_into(black_box(packet), strategy, &mut first, &mut second);
                success &= !split_into(
                    &packet[..packet.len() - 1],
                    strategy,
                    &mut first,
                    &mut second,
                );
                black_box((&first, &second));
            }
        }
    }
    ENABLED.with(|enabled| enabled.set(false));
    assert!(success);
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
}
