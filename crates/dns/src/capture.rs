//! Sorts captured outbound DNS packets and, on Windows, runs the capture loop that answers them.
use crate::message::{fit, is_local, parse_query, set_id, Query};
use crate::packet::{build_reply, parse_udp};
use crate::pending::Entry;
use crate::resolver::{PassReason, Via};
use crate::upstream::LocalPorts;
#[cfg(any(windows, target_os = "linux"))]
use crate::{
    flush::flush_resolver_cache,
    interfaces::Interfaces,
    pending::{Pending, Ticket},
    resolver::Outcome,
};
use std::time::{Duration, Instant};
#[cfg(any(windows, target_os = "linux"))]
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Mutex, MutexGuard, PoisonError,
    },
    thread,
};
#[cfg(any(windows, target_os = "linux"))]
use taira_engine::divert::{Divert, Receiver, Route, Signal, Wake};
use taira_protocol::{DnsState, DnsStatus};

/// Why a captured packet goes on untouched.
pub(crate) enum PassKind {
    /// One of the service's own plain-UDP fallback queries.
    Own,
    /// It leaves through a tunnel, whose own DNS answers it.
    Tunnel,
    /// Not a plain UDP packet carrying one plain DNS query.
    Invalid,
    /// A name only a local resolver can answer.
    Local,
}

pub(crate) enum Decision<'a> {
    Pass(PassKind),
    Resolve { query: Query<'a> },
}

/// Sorts a captured outbound packet. `tunnel` tells whether an interface index is a tunnel; it is
/// asked only about UDP packets that are not the service's own.
pub(crate) fn classify<'a>(
    packet: &'a [u8],
    interface: u32,
    ports: &LocalPorts,
    mut tunnel: impl FnMut(u32) -> bool,
) -> Decision<'a> {
    let Some(datagram) = parse_udp(packet) else {
        return Decision::Pass(PassKind::Invalid);
    };
    if ports.contains(datagram.source_port) {
        return Decision::Pass(PassKind::Own);
    }
    if tunnel(interface) {
        return Decision::Pass(PassKind::Tunnel);
    }
    let Some(query) = parse_query(datagram.payload) else {
        return Decision::Pass(PassKind::Invalid);
    };
    if is_local(&query) {
        return Decision::Pass(PassKind::Local);
    }
    Decision::Resolve { query }
}

/// Writes into `out` the reply to `entry`'s query, from the server the client asked: `answer`,
/// cut to the client's UDP limit and given its query ID. False when no reply could be built.
pub(crate) fn reply_to<R>(entry: &Entry<R>, mut answer: Vec<u8>, out: &mut Vec<u8>) -> bool {
    fit(&mut answer, entry.udp_limit);
    set_id(&mut answer, entry.id);
    let Some(datagram) = parse_udp(&entry.packet) else {
        return false;
    };
    build_reply(&datagram, &answer, out);
    !out.is_empty()
}

/// Counts an injected answer and sets the state its source shows: `Protected` for DoH or the
/// cache, `Fallback` for plain UDP, which also counts as a fallback.
pub(crate) fn record_answer(status: &mut DnsStatus, via: Via) {
    status.answered += 1;
    match via {
        Via::Doh | Via::Cache => status.state = DnsState::Protected,
        Via::Udp => {
            status.state = DnsState::Fallback;
            status.fallback += 1;
        }
    }
}

/// Sets the state a verdict to pass shows: `Unprotected` when no upstream answered, unchanged
/// after NXDOMAIN. The pass itself is counted where the original goes out.
pub(crate) fn record_pass(status: &mut DnsStatus, reason: PassReason) {
    if reason == PassReason::Failed {
        status.state = DnsState::Unprotected;
    }
}

/// True for an answer from an upstream, DoH or plain UDP: only such an answer shows the
/// upstreams work again, so only it may trigger a recovery flush. A cache hit says nothing
/// about upstream health.
pub(crate) fn shows_recovery(via: Via) -> bool {
    match via {
        Via::Doh | Via::Udp => true,
        Via::Cache => false,
    }
}

/// Least time from the latest unprotected pass to a recovery flush: by then the network's
/// answers to the passed queries have arrived, and Windows has cached them.
const QUIET: Duration = Duration::from_secs(2);
/// Shortest time between two recovery flushes.
const MIN_GAP: Duration = Duration::from_secs(30);

/// When to flush the Windows DNS cache after unprotected passes: queries the guard meant to
/// answer that went to the network's own DNS. Its answers may be poisoned, and Windows keeps
/// them for their TTL after the upstreams answer again.
#[derive(Default)]
pub(crate) struct Recovery {
    /// The latest unprotected pass since the last recovery flush.
    unprotected: Option<Instant>,
    /// The last recovery flush.
    flushed: Option<Instant>,
}

impl Recovery {
    /// Records an unprotected pass at `now`.
    pub(crate) fn unprotected(&mut self, now: Instant) {
        self.unprotected = Some(now);
    }

    /// Called when an upstream answer was injected at `now` (see [`shows_recovery`]); true when
    /// a flush is due. It is due when an unprotected pass came since the last recovery flush,
    /// the latest one at least [`QUIET`] before `now`, and the last recovery flush, if any, is
    /// at least [`MIN_GAP`] old. A due flush counts as done, and the pass is cleared.
    pub(crate) fn flush_due(&mut self, now: Instant) -> bool {
        let Some(passed) = self.unprotected else {
            return false;
        };
        let quiet = now.saturating_duration_since(passed) >= QUIET;
        let spaced = self
            .flushed
            .is_none_or(|flushed| now.saturating_duration_since(flushed) >= MIN_GAP);
        if !(quiet && spaced) {
            return false;
        }
        self.unprotected = None;
        self.flushed = Some(now);
        true
    }
}

/// A captured query for the resolver thread.
#[cfg(any(windows, target_os = "linux"))]
pub(crate) struct Job {
    pub(crate) ticket: Ticket,
    pub(crate) wire: Vec<u8>,
}

/// The resolver thread's outcome for a [`Job`].
#[cfg(any(windows, target_os = "linux"))]
pub(crate) struct Verdict {
    pub(crate) ticket: Ticket,
    pub(crate) outcome: Outcome,
}

/// What the guard shares with its threads.
#[cfg(any(windows, target_os = "linux"))]
pub(crate) struct Shared {
    status: Mutex<DnsStatus>,
    /// Set by the guard to end the capture; `signal` then wakes the loop to see it.
    pub(crate) stop: AtomicBool,
    /// Wakes the capture loop: set after each verdict and to stop.
    pub(crate) signal: Signal,
}

#[cfg(any(windows, target_os = "linux"))]
impl Shared {
    /// The state starts as `Protected` before any thread runs, so an update from the capture
    /// thread is never overwritten by the start.
    pub(crate) fn new(signal: Signal) -> Self {
        Self {
            status: Mutex::new(DnsStatus {
                state: DnsState::Protected,
                ..DnsStatus::default()
            }),
            stop: AtomicBool::new(false),
            signal,
        }
    }

    pub(crate) fn status(&self) -> DnsStatus {
        *self.lock()
    }

    pub(crate) fn update(&self, change: impl FnOnce(&mut DnsStatus)) {
        change(&mut self.lock());
    }

    fn lock(&self) -> MutexGuard<'_, DnsStatus> {
        self.status.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Longest wait for a packet or a signal; a wait that times out sweeps expired queries.
#[cfg(any(windows, target_os = "linux"))]
const WAIT_MS: u32 = 500;
/// Steady traffic keeps the wait from timing out, so any wake this long after the last sweep
/// sweeps as well.
#[cfg(any(windows, target_os = "linux"))]
const SWEEP_EVERY: Duration = Duration::from_millis(500);

/// The capture thread's body; the thread is `divert`'s only owner. The receiver is made here,
/// as it cannot leave the thread that makes it, and `ready` reports whether that worked.
///
/// The loop runs until the guard stops it or the handle fails. Then every waiting original goes
/// out untouched and counts as passed, the handle shuts down, the receiver and the handle close,
/// and the job sender drops, which ends the resolver thread.
#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn serve(
    divert: Divert,
    shared: &Shared,
    ports: &LocalPorts,
    jobs: tokio::sync::mpsc::Sender<Job>,
    verdicts: mpsc::Receiver<Verdict>,
    ready: mpsc::Sender<Result<(), String>>,
) {
    let mut receiver = match divert.receiver() {
        Ok(receiver) => receiver,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    let mut capture = Capture {
        divert: &divert,
        shared,
        ports,
        jobs: &jobs,
        verdicts,
        pending: Pending::default(),
        interfaces: Interfaces::default(),
        reply: Vec::new(),
        recovery: Recovery::default(),
    };
    // A handle error ends the capture as well; the guard then reports `Faulted`.
    let _ = capture.run(&mut receiver);
    for mut entry in capture.pending.drain() {
        capture.pass(&mut entry.packet, &entry.route);
    }
    drop(capture);
    divert.shutdown();
    drop(receiver);
    drop(divert);
    drop(jobs);
}

/// The capture loop's state, on the capture thread.
#[cfg(any(windows, target_os = "linux"))]
struct Capture<'a> {
    divert: &'a Divert,
    shared: &'a Shared,
    ports: &'a LocalPorts,
    jobs: &'a tokio::sync::mpsc::Sender<Job>,
    verdicts: mpsc::Receiver<Verdict>,
    pending: Pending<Route>,
    interfaces: Interfaces,
    /// Reused for every injected answer.
    reply: Vec<u8>,
    /// Decides when an injected upstream answer flushes the Windows DNS cache.
    recovery: Recovery,
}

#[cfg(any(windows, target_os = "linux"))]
impl Capture<'_> {
    /// Serves wakes until the guard stops the capture (`Ok`) or the handle fails (`Err`).
    fn run(&mut self, receiver: &mut Receiver<'_>) -> Result<(), u32> {
        receiver.begin()?;
        let mut swept = Instant::now();
        loop {
            let wake = receiver.wait(&self.shared.signal, WAIT_MS)?;
            // Only a packet is followed by `begin`: after a signal or a timeout the receive is
            // still pending.
            match wake {
                Wake::Packet => {
                    // The packet is valid only until the next `begin`.
                    let (packet, route) = receiver.packet();
                    self.captured(packet, route);
                    receiver.begin()?;
                }
                Wake::Signal => {
                    // Several `set` calls merge into one wake, so take every verdict there is.
                    while let Ok(verdict) = self.verdicts.try_recv() {
                        self.settle(verdict);
                    }
                    if self.shared.stop.load(Ordering::Acquire) {
                        return Ok(());
                    }
                }
                Wake::Timeout => {}
            }
            let now = Instant::now();
            if wake == Wake::Timeout || now.duration_since(swept) >= SWEEP_EVERY {
                // An expired query goes on untouched; the state stays as it is.
                for mut entry in self.pending.expired(now) {
                    self.pass_unprotected(&mut entry.packet, &entry.route, now);
                }
                swept = now;
            }
        }
    }

    /// Passes the packet on untouched, or queues its query for the resolver thread.
    fn captured(&mut self, packet: &mut [u8], route: Route) {
        let interfaces = &mut self.interfaces;
        let decision = classify(packet, route.interface(), self.ports, |index| {
            interfaces.is_tunnel(index)
        });
        match decision {
            Decision::Pass(PassKind::Own) => {
                self.divert.send(packet, &route);
            }
            Decision::Pass(_) => self.pass(packet, &route),
            Decision::Resolve { query } => {
                let now = Instant::now();
                let entry = Entry {
                    packet: packet.to_vec(),
                    route,
                    id: query.id,
                    udp_limit: query.udp_limit,
                };
                let queued = match self.pending.insert(entry, now) {
                    Some(ticket) => {
                        let job = Job {
                            ticket,
                            wire: query.wire.to_vec(),
                        };
                        let sent = self.jobs.try_send(job).is_ok();
                        if !sent {
                            self.pending.take(ticket);
                        }
                        sent
                    }
                    None => false,
                };
                if !queued {
                    // No free slot or a full job queue: the query goes on untouched.
                    self.pass_unprotected(packet, &route, now);
                }
            }
        }
    }

    /// Acts on the verdict for a waiting query, unless its ticket is stale: the query expired
    /// and its original has gone out already.
    fn settle(&mut self, verdict: Verdict) {
        let Some(mut entry) = self.pending.take(verdict.ticket) else {
            return;
        };
        let now = Instant::now();
        match verdict.outcome {
            Outcome::Answer { bytes, via } => {
                let answered = reply_to(&entry, bytes, &mut self.reply)
                    && self.divert.send(&mut self.reply, &entry.route.inbound());
                if !answered {
                    // An answer that cannot be injected leaves the query to its own server.
                    self.pass_unprotected(&mut entry.packet, &entry.route, now);
                    return;
                }
                self.shared.update(|status| record_answer(status, via));
                // A cache hit must not use up the flush: it says nothing about the upstreams.
                if shows_recovery(via) && self.recovery.flush_due(now) {
                    flush_in_background();
                }
            }
            Outcome::Pass(reason) => {
                if reason == PassReason::Failed {
                    self.pass_unprotected(&mut entry.packet, &entry.route, now);
                } else {
                    self.pass(&mut entry.packet, &entry.route);
                }
                self.shared.update(|status| record_pass(status, reason));
            }
        }
    }

    /// Sends the original packet on untouched and counts it as passed; the state is left as it
    /// is. Every original the guard sends on untouched goes through here, apart from the
    /// service's own queries.
    fn pass(&self, packet: &mut [u8], route: &Route) {
        self.divert.send(packet, route);
        self.shared.update(|status| status.passed += 1);
    }

    /// Passes a query the guard meant to answer, so the network's own DNS answers it, and
    /// records the unprotected pass at `now` for the recovery flush.
    fn pass_unprotected(&mut self, packet: &mut [u8], route: &Route, now: Instant) {
        self.recovery.unprotected(now);
        self.pass(packet, route);
    }
}

/// Flushes the Windows DNS cache on a short-lived thread, so the capture loop never waits for
/// it. A thread that cannot start, or a failed flush, leaves the cached answers to expire.
#[cfg(any(windows, target_os = "linux"))]
fn flush_in_background() {
    let _ = thread::Builder::new()
        .name("taira-dns-flush".into())
        .spawn(|| {
            flush_resolver_cache();
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn classify_passes_own_tunnel_invalid_and_local_queries() {
        let ports = LocalPorts::new();
        let _hold = ports.hold(50001).unwrap();
        let dns = |port, name| udp("192.0.2.10", "192.168.1.1", port, 53, &query(name, 1, None));
        let junk = udp("192.0.2.10", "192.168.1.1", 50002, 53, b"junk");
        assert!(matches!(
            classify(&dns(50001, "discord.com"), 7, &ports, |_| false),
            Decision::Pass(PassKind::Own)
        ));
        assert!(matches!(
            classify(&dns(50002, "discord.com"), 9, &ports, |i| i == 9),
            Decision::Pass(PassKind::Tunnel)
        ));
        assert!(matches!(
            classify(&dns(50002, "nas.lan"), 7, &ports, |_| false),
            Decision::Pass(PassKind::Local)
        ));
        assert!(matches!(
            classify(&junk, 7, &ports, |_| false),
            Decision::Pass(PassKind::Invalid)
        ));
        assert!(matches!(
            classify(&dns(50002, "discord.com"), 7, &ports, |_| false),
            Decision::Resolve { .. }
        ));
    }

    #[test]
    fn classify_checks_in_rule_order() {
        let ports = LocalPorts::new();
        let _hold = ports.hold(50001).unwrap();
        let dns = |port, name| udp("192.0.2.10", "192.168.1.1", port, 53, &query(name, 1, None));
        let junk = udp("192.0.2.10", "192.168.1.1", 50002, 53, b"junk");
        // The tunnel check is asked only for UDP packets that are not the service's own.
        let unasked = |_| -> bool { panic!("tunnel asked") };
        assert!(matches!(
            classify(b"not a packet", 9, &ports, unasked),
            Decision::Pass(PassKind::Invalid)
        ));
        assert!(matches!(
            classify(&dns(50001, "discord.com"), 9, &ports, unasked),
            Decision::Pass(PassKind::Own)
        ));
        // On a tunnel even a local name or a payload that is no query passes as a tunnel's.
        assert!(matches!(
            classify(&dns(50002, "nas.lan"), 9, &ports, |_| true),
            Decision::Pass(PassKind::Tunnel)
        ));
        assert!(matches!(
            classify(&junk, 9, &ports, |_| true),
            Decision::Pass(PassKind::Tunnel)
        ));
    }

    #[test]
    fn reply_fits_the_client_limit_and_carries_its_id() {
        let wire = query_with_id("discord.com", 1, 0x1234);
        let entry = Entry {
            packet: udp("192.0.2.10", "192.168.1.1", 50000, 53, &wire),
            route: (),
            id: 0x1234,
            udp_limit: 512,
        };
        // As DoH returns it: ID 0, and too long for a client without EDNS.
        let mut long = answer(&wire, 0, &[60; 100]);
        set_id(&mut long, 0);
        assert!(long.len() > 512);
        let mut out = Vec::new();
        assert!(reply_to(&entry, long, &mut out));
        let reply = parse_udp(&out).unwrap();
        assert_eq!(
            (reply.source, reply.destination),
            (
                "192.168.1.1".parse().unwrap(),
                "192.0.2.10".parse().unwrap()
            )
        );
        assert_eq!((reply.source_port, reply.destination_port), (53, 50000));
        assert!(reply.payload.len() <= 512);
        assert_eq!(&reply.payload[..2], &[0x12, 0x34]);
        assert_ne!(reply.payload[2] & 0x02, 0, "TC");
    }

    #[test]
    fn no_flush_without_an_unprotected_pass() {
        let t0 = Instant::now();
        let mut recovery = Recovery::default();
        assert!(!recovery.flush_due(t0));
        assert!(!recovery.flush_due(t0 + Duration::from_secs(60)));
    }

    #[test]
    fn flush_comes_quiet_after_the_latest_unprotected_pass() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut recovery = Recovery::default();
        recovery.unprotected(t0);
        recovery.unprotected(t0 + ms(1000));
        // The network's answers to the passed queries may still be on their way.
        assert!(!recovery.flush_due(t0 + ms(2999)));
        assert!(recovery.flush_due(t0 + ms(3000)));
        // The flush cleared the pass.
        assert!(!recovery.flush_due(t0 + ms(60_000)));
    }

    #[test]
    fn at_most_one_flush_per_min_gap() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let mut recovery = Recovery::default();
        recovery.unprotected(t0);
        assert!(recovery.flush_due(t0 + s(2)));
        recovery.unprotected(t0 + s(3));
        // Quiet long enough, but the last flush is only 29 s old: the pass stays armed.
        assert!(!recovery.flush_due(t0 + s(31)));
        assert!(recovery.flush_due(t0 + s(32)));
    }

    #[test]
    fn a_new_unprotected_pass_after_a_flush_arms_the_next_one() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let mut recovery = Recovery::default();
        recovery.unprotected(t0);
        assert!(recovery.flush_due(t0 + s(2)));
        assert!(!recovery.flush_due(t0 + s(40)));
        recovery.unprotected(t0 + s(40));
        assert!(!recovery.flush_due(t0 + s(41)));
        assert!(recovery.flush_due(t0 + s(42)));
    }

    #[test]
    fn only_an_upstream_answer_shows_recovery() {
        assert!(shows_recovery(Via::Doh));
        assert!(shows_recovery(Via::Udp));
        // A cache hit says nothing about upstream health.
        assert!(!shows_recovery(Via::Cache));
    }

    #[test]
    fn answers_set_the_state_of_their_source_and_count() {
        let mut status = DnsStatus {
            state: DnsState::Unprotected,
            ..DnsStatus::default()
        };
        let expect = |state, answered, fallback| DnsStatus {
            state,
            answered,
            fallback,
            passed: 0,
        };
        record_answer(&mut status, Via::Udp);
        assert_eq!(status, expect(DnsState::Fallback, 1, 1));
        record_answer(&mut status, Via::Doh);
        assert_eq!(status, expect(DnsState::Protected, 2, 1));
        record_answer(&mut status, Via::Udp);
        record_answer(&mut status, Via::Cache);
        assert_eq!(status, expect(DnsState::Protected, 4, 2));
    }

    #[test]
    fn a_failed_pass_shows_unprotected_and_nxdomain_changes_nothing() {
        for state in [
            DnsState::Protected,
            DnsState::Fallback,
            DnsState::Unprotected,
        ] {
            let before = DnsStatus {
                state,
                answered: 3,
                fallback: 1,
                passed: 2,
            };
            let mut status = before;
            record_pass(&mut status, PassReason::NxDomain);
            assert_eq!(status, before);
            // The pass itself is counted where the original goes out, not here.
            record_pass(&mut status, PassReason::Failed);
            assert_eq!(
                status,
                DnsStatus {
                    state: DnsState::Unprotected,
                    ..before
                }
            );
        }
    }
}
