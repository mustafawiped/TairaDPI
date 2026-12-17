//! The Linux packet engine: NFQUEUE capture, the shared [`Processor`], raw-socket injection.
//!
//! Every queued packet gets exactly one verdict. An original the processor sends unchanged is
//! accepted, so it continues through the firewall as if it had never been queued. Packets the
//! processor builds (split halves and fakes) are sent through raw sockets with the injected
//! mark, on the original's output interface, and the original they replace is dropped. A
//! packet the processor holds for reassembly keeps waiting in the kernel until it is released.
use super::{
    divert::{poll_two, Signal},
    inject::Injector,
    nfqueue::{Queue, Verdict},
    rules::{self, Kind, Rules, ENGINE_QUEUE},
};
use crate::{stream::Processor, EngineStatus};
use std::{
    os::fd::AsRawFd,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Instant,
};
use taira_protocol::{Phase, Profile};
use zeroize::Zeroizing;

/// What the processor keeps for each packet: its queue id and how it was going out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Meta {
    id: u32,
    mark: u32,
    interface: u32,
}

#[derive(Default)]
struct Stats {
    captured: AtomicU64,
    split: AtomicU64,
    errors: AtomicU64,
    fault: AtomicU32,
    fake_sent: AtomicU64,
    reassembled: AtomicU64,
    first_segment: AtomicU64,
    pending_flows: AtomicU64,
    buffered_bytes: AtomicU64,
}

struct Running {
    stop: Arc<AtomicBool>,
    signal: Arc<Signal>,
    thread: JoinHandle<()>,
    since: Instant,
}

/// Same interface as the Windows engine. `directory` is unused on Linux: there is no driver
/// to load, only the kernel's NFQUEUE and the system's firewall tool.
pub struct Engine {
    running: Option<Running>,
    stats: Arc<Stats>,
    driver_ready: bool,
}

impl Engine {
    pub fn new(_directory: PathBuf) -> Self {
        Self {
            running: None,
            stats: Arc::new(Stats::default()),
            driver_ready: rules::available(),
        }
    }

    pub fn start(&mut self, profile: &Profile) -> Result<(), String> {
        profile.validate()?;
        if self
            .running
            .as_ref()
            .is_some_and(|r| !r.thread.is_finished())
        {
            return Ok(());
        }
        self.stop();
        self.driver_ready = rules::available();
        let queue = Queue::open(ENGINE_QUEUE)?;
        let injector = Injector::open()?;
        let rules = Rules::install(Kind::Engine {
            reassembly: profile.tcp_reassembly,
        })?;
        self.driver_ready = true;
        let signal = Arc::new(Signal::new()?);
        self.stats = Arc::new(Stats::default());
        let stats = self.stats.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let worker_signal = signal.clone();
        let profile = *profile;
        let thread = thread::Builder::new()
            .name("taira-packets".into())
            .spawn(move || {
                let mut worker = Worker {
                    queue,
                    injector,
                    replaced: Vec::new(),
                    accepted: Vec::new(),
                };
                let mut rules = Some(rules);
                // Catch unwinding so a fault cannot leave rules pointing at a dead queue.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(
                        &mut worker,
                        &mut rules,
                        &worker_stop,
                        &worker_signal,
                        &stats,
                        profile,
                    )
                }));
                if result.is_err() {
                    stats.fault.store(1, Ordering::Release);
                    stats.errors.fetch_add(1, Ordering::Relaxed);
                }
                drop(rules);
                super::divert::accept_remaining(&mut worker.queue);
            })
            .map_err(|_| "Paket işleme iş parçacığı başlatılamadı.")?;
        self.running = Some(Running {
            stop,
            signal,
            thread,
            since: Instant::now(),
        });
        Ok(())
    }

    /// Also clears a fault: a stopped engine reports `Phase::Stopped` and no message.
    pub fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop.store(true, Ordering::Release);
            running.signal.set();
            let _ = running.thread.join();
        }
        self.stats.fault.store(0, Ordering::Release);
    }

    pub fn status(&self) -> EngineStatus {
        let fault = self.stats.fault.load(Ordering::Acquire);
        let phase = if fault != 0 {
            Phase::Faulted
        } else if self.running.is_some() {
            Phase::Running
        } else {
            Phase::Stopped
        };
        EngineStatus {
            phase,
            captured: self.stats.captured.load(Ordering::Relaxed),
            split: self.stats.split.load(Ordering::Relaxed),
            first_segment: self.stats.first_segment.load(Ordering::Relaxed),
            errors: self.stats.errors.load(Ordering::Relaxed),
            fake_sent: self.stats.fake_sent.load(Ordering::Relaxed),
            reassembled: self.stats.reassembled.load(Ordering::Relaxed),
            pending_flows: self.stats.pending_flows.load(Ordering::Relaxed),
            buffered_bytes: self.stats.buffered_bytes.load(Ordering::Relaxed),
            uptime_seconds: self
                .running
                .as_ref()
                .filter(|_| phase == Phase::Running)
                .map_or(0, |r| r.since.elapsed().as_secs()),
            driver_ready: self.driver_ready,
            message: (fault != 0).then(|| {
                "Paket işleme hatası. Yakalama kapatıldı; motoru yeniden başlatabilirsiniz.".into()
            }),
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Worker {
    queue: Queue,
    injector: Injector,
    /// Originals the processor replaced with injected packets during the current call.
    replaced: Vec<u32>,
    /// Originals accepted during the current call.
    accepted: Vec<u32>,
}

impl Worker {
    /// The processor's send callback.
    fn send(&mut self, bytes: &mut [u8], meta: Meta, ready: bool) -> bool {
        if ready {
            let sent = self.injector.send(bytes, meta.mark, meta.interface);
            if sent {
                self.replaced.push(meta.id);
            }
            sent
        } else {
            self.accepted.push(meta.id);
            self.queue.verdict(meta.id, Verdict::Accept)
        }
    }

    /// Drops the originals that were replaced and not accepted. Called after every processor
    /// call; a packet the processor still holds was not sent at all, so it keeps waiting.
    fn settle(&mut self) {
        self.replaced.sort_unstable();
        self.replaced.dedup();
        for index in 0..self.replaced.len() {
            let id = self.replaced[index];
            if !self.accepted.contains(&id) {
                self.queue.verdict(id, Verdict::Drop);
            }
        }
        self.replaced.clear();
        self.accepted.clear();
    }
}

fn update_stats(stats: &Stats, processor: &Processor<Meta>) {
    let counters = processor.counters();
    stats.split.store(counters.split, Ordering::Relaxed);
    stats.fake_sent.store(counters.fake_sent, Ordering::Relaxed);
    stats
        .reassembled
        .store(counters.reassembled, Ordering::Relaxed);
    stats
        .first_segment
        .store(counters.first_segment, Ordering::Relaxed);
    stats
        .pending_flows
        .store(processor.pending_flows() as u64, Ordering::Relaxed);
    stats
        .buffered_bytes
        .store(processor.buffered_bytes() as u64, Ordering::Relaxed);
}

fn run(
    worker: &mut Worker,
    rules: &mut Option<Rules>,
    stop: &AtomicBool,
    signal: &Signal,
    stats: &Stats,
    profile: Profile,
) {
    let mut processor = Processor::<Meta>::new(profile).expect("validated profile");
    let since = Instant::now();
    let now = || since.elapsed().as_millis().min(u64::MAX as u128) as u64;
    let mut packet = Zeroizing::new(Vec::with_capacity(crate::packet::MAX_PACKET_LEN));
    // A failed injection or verdict is counted and the packet's fallback goes out; only a
    // failing queue socket stops the engine.
    let call = |worker: &mut Worker, result: bool| {
        worker.settle();
        if !result {
            stats.errors.fetch_add(1, Ordering::Relaxed);
        }
    };
    let fault = loop {
        if stop.load(Ordering::Acquire) {
            break None;
        }
        if !worker.queue.buffered() {
            let wait = processor
                .wait_ms(now())
                .map_or(-1, |ms| ms.min(i32::MAX as u32) as i32);
            match poll_two(signal.fd(), worker.queue.as_raw_fd(), wait) {
                Ok((true, _)) => {
                    signal.take();
                    continue;
                }
                Ok((false, false)) => {
                    let expired = processor.expire(now(), &mut |b, m, r| worker.send(b, m, r));
                    call(worker, expired);
                    update_stats(stats, &processor);
                    continue;
                }
                Ok(_) => {}
                Err(error) => break Some(error.raw_os_error().unwrap_or(1) as u32),
            }
        }
        // Take every packet that is waiting before polling again.
        loop {
            let message = match worker.queue.read() {
                Ok(Some(message)) => message,
                Ok(None) => break,
                Err(error) => return fail(stats, &mut processor, worker, rules, error),
            };
            packet.clear();
            packet.extend_from_slice(worker.queue.bytes(&message));
            let meta = Meta {
                id: message.id,
                mark: message.mark,
                interface: message.output,
            };
            stats.captured.fetch_add(1, Ordering::Relaxed);
            let processed = processor.process(
                &mut packet,
                meta,
                u64::from(meta.interface),
                now(),
                &mut |b, m, r| worker.send(b, m, r),
            );
            call(worker, processed);
            if stop.load(Ordering::Acquire) {
                break;
            }
        }
        update_stats(stats, &processor);
    };
    if let Some(error) = fault {
        stats.fault.store(error, Ordering::Release);
        stats.errors.fetch_add(1, Ordering::Relaxed);
    }
    // Rules go first, so the queue only drains; then held packets and queued ones go on.
    rules.take();
    let flushed = processor.flush(&mut |b, m, r| worker.send(b, m, r));
    call(worker, flushed);
    update_stats(stats, &processor);
}

fn fail(
    stats: &Stats,
    processor: &mut Processor<Meta>,
    worker: &mut Worker,
    rules: &mut Option<Rules>,
    error: std::io::Error,
) {
    stats
        .fault
        .store(error.raw_os_error().unwrap_or(1) as u32, Ordering::Release);
    stats.errors.fetch_add(1, Ordering::Relaxed);
    rules.take();
    let _ = processor.flush(&mut |b, m, r| worker.send(b, m, r));
    worker.settle();
    update_stats(stats, processor);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_clears_fault() {
        let mut engine = Engine::new(PathBuf::new());
        engine.stats.fault.store(5, Ordering::Release);
        assert_eq!(engine.status().phase, Phase::Faulted);
        assert!(engine.status().message.is_some());
        engine.stop();
        let status = engine.status();
        assert_eq!(status.phase, Phase::Stopped);
        assert_eq!(status.message, None);
    }
}
