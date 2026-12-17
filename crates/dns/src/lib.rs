//! DNS protection. On Windows and Linux the [`Guard`] captures outbound UDP/53 queries, resolves them over
//! DoH (plain UDP to the same provider as the fallback) and injects the answers back; a query
//! that cannot be resolved goes on untouched. The building blocks need no driver: message
//! parsing, UDP/IP packets, a bounded answer cache, and the upstreams with the resolution policy
//! over them.
pub mod cache;
mod capture;
mod doh;
#[cfg(windows)]
mod flush;
#[cfg(target_os = "linux")]
#[path = "flush_linux.rs"]
mod flush;
mod interfaces;
pub mod message;
pub mod packet;
mod pending;
pub mod resolver;
pub mod upstream;

#[cfg(test)]
mod test_support;

#[cfg(any(windows, target_os = "linux"))]
use crate::{
    capture::{Job, Shared, Verdict},
    flush::flush_resolver_cache,
    message::parse_query,
    resolver::{Network, Outcome, PassReason, Resolver},
    upstream::LocalPorts,
};
#[cfg(any(windows, target_os = "linux"))]
use std::{
    path::Path,
    sync::{atomic::Ordering, mpsc, Arc},
    thread::{self, JoinHandle},
};
#[cfg(any(windows, target_os = "linux"))]
use taira_engine::divert::{Divert, Signal};
#[cfg(any(windows, target_os = "linux"))]
use taira_protocol::{DnsProvider, DnsState, DnsStatus};
#[cfg(any(windows, target_os = "linux"))]
use tokio::runtime::Runtime;

/// The outbound DNS-over-UDP packets the guard captures.
pub const DNS_FILTER: &str =
    "outbound and !loopback and !impostor and !fragment and udp and udp.DstPort == 53";

/// Jobs the resolver thread may have waiting; when it is full a query goes on untouched.
#[cfg(any(windows, target_os = "linux"))]
const JOB_QUEUE: usize = 256;
#[cfg(any(windows, target_os = "linux"))]
const THREAD_FAILED: &str = "İş parçacığı başlatılamadı.";

/// DNS protection while it lives. A capture thread owns the WinDivert handle and a resolver
/// thread answers its queries; stopping or dropping the guard ends both.
#[cfg(any(windows, target_os = "linux"))]
pub struct Guard {
    shared: Arc<Shared>,
    /// The capture and resolver threads; `None` once stopped.
    threads: Option<(JoinHandle<()>, JoinHandle<()>)>,
}

#[cfg(any(windows, target_os = "linux"))]
impl Guard {
    /// Captures DNS with the verified WinDivert files in `directory` and answers it from
    /// `provider`. Then the Windows DNS cache is flushed, so cached names are looked up again.
    pub fn start(directory: &Path, provider: DnsProvider) -> Result<Self, String> {
        let guard = Self::launch(directory, provider)
            .map_err(|error| format!("DNS koruması başlatılamadı: {error}"))?;
        // A failed flush only leaves the cached names to expire on their own.
        flush_resolver_cache();
        Ok(guard)
    }

    /// Opens the handle, then starts the resolver and capture threads in state `Protected`.
    fn launch(directory: &Path, provider: DnsProvider) -> Result<Self, String> {
        #[cfg(windows)]
        let divert = Divert::open(directory, DNS_FILTER)?;
        // Linux captures the same packets with an NFQUEUE rule; there are no driver files.
        #[cfg(target_os = "linux")]
        let divert = {
            let _ = directory;
            Divert::open_dns()?
        };
        let shared = Arc::new(Shared::new(Signal::new()?));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| "Çözümleyici başlatılamadı.")?;
        let ports = LocalPorts::new();
        let resolver = Resolver::new(Network::new(provider, Arc::clone(&ports)));
        let (jobs, job_queue) = tokio::sync::mpsc::channel(JOB_QUEUE);
        let (verdicts, verdict_queue) = mpsc::channel();
        let resolving = spawn("taira-dns-resolve", {
            let shared = Arc::clone(&shared);
            move || resolve_jobs(runtime, resolver, job_queue, verdicts, &shared)
        })?;
        let (ready, receiver_made) = mpsc::channel();
        let capturing = spawn("taira-dns-capture", {
            let shared = Arc::clone(&shared);
            move || capture::serve(divert, &shared, &ports, jobs, verdict_queue, ready)
        });
        // A capture thread that did not start, or ended at once, has dropped the job sender:
        // the resolver thread ends too.
        let capturing = match capturing {
            Ok(capturing) => capturing,
            Err(error) => {
                let _ = resolving.join();
                return Err(error);
            }
        };
        let made = receiver_made
            .recv()
            .unwrap_or_else(|_| Err(THREAD_FAILED.into()));
        if let Err(error) = made {
            let _ = capturing.join();
            let _ = resolving.join();
            return Err(error);
        }
        Ok(Self {
            shared,
            threads: Some((capturing, resolving)),
        })
    }

    /// The counters and state. `Faulted` once a thread has ended on its own: a handle error
    /// stopped the capture, or a thread panicked.
    pub fn status(&self) -> DnsStatus {
        let mut status = self.shared.status();
        let ended = self.threads.as_ref().is_some_and(|(capturing, resolving)| {
            capturing.is_finished() || resolving.is_finished()
        });
        if ended {
            status.state = DnsState::Faulted;
        }
        status
    }

    /// Stops the protection. The waiting queries go on untouched, both threads end, and the
    /// Windows DNS cache is flushed.
    pub fn stop(mut self) {
        self.halt();
    }

    fn halt(&mut self) {
        let Some((capturing, resolving)) = self.threads.take() else {
            return;
        };
        self.shared.stop.store(true, Ordering::Release);
        self.shared.signal.set();
        let _ = capturing.join();
        let _ = resolving.join();
        flush_resolver_cache();
        self.shared.update(|status| status.state = DnsState::Off);
    }
}

#[cfg(any(windows, target_os = "linux"))]
impl Drop for Guard {
    fn drop(&mut self) {
        self.halt();
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> Result<JoinHandle<()>, String> {
    thread::Builder::new()
        .name(name.into())
        .spawn(body)
        .map_err(|_| THREAD_FAILED.into())
}

/// The resolver thread's body: a task per job on a single-threaded runtime. Each verdict goes
/// back over `verdicts`, and the signal wakes the capture loop for it. When the capture thread
/// drops the job sender the loop ends, and the runtime drops the jobs still in flight.
#[cfg(any(windows, target_os = "linux"))]
fn resolve_jobs(
    runtime: Runtime,
    resolver: Resolver<Network>,
    mut jobs: tokio::sync::mpsc::Receiver<Job>,
    verdicts: mpsc::Sender<Verdict>,
    shared: &Arc<Shared>,
) {
    let resolver = Arc::new(resolver);
    runtime.block_on(async {
        while let Some(job) = jobs.recv().await {
            let resolver = Arc::clone(&resolver);
            let verdicts = verdicts.clone();
            let shared = Arc::clone(shared);
            tokio::spawn(async move {
                // The capture thread parsed these bytes already.
                let outcome = match parse_query(&job.wire) {
                    Some(query) => resolver.resolve(&query).await,
                    None => Outcome::Pass(PassReason::Failed),
                };
                // After the capture has ended nobody reads the verdict.
                let _ = verdicts.send(Verdict {
                    ticket: job.ticket,
                    outcome,
                });
                shared.signal.set();
            });
        }
    });
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::packet::{build_reply, parse_udp};
    use crate::test_support::*;
    use std::path::PathBuf;

    /// RFC 1071: adds `bytes` to `sum` as big-endian 16-bit words, an odd last byte padded with 0.
    fn add_words(bytes: &[u8], mut sum: u32) -> u32 {
        for pair in bytes.chunks(2) {
            sum += u32::from(u16::from_be_bytes([pair[0], *pair.get(1).unwrap_or(&0)]));
        }
        sum
    }

    /// Folds the carries back in until the sum fits 16 bits.
    fn fold(mut sum: u32) -> u32 {
        while sum > 0xffff {
            sum = (sum & 0xffff) + (sum >> 16);
        }
        sum
    }

    /// True when the IPv4 header sum (IPv4 only) and the UDP sum over the pseudo-header both
    /// fold to 0xFFFF, as they do with valid checksums in place.
    fn checksums_valid(packet: &[u8]) -> bool {
        let (header, addresses) = match packet[0] >> 4 {
            4 => (20, &packet[12..20]),
            6 => (40, &packet[8..40]),
            _ => return false,
        };
        if header == 20 && fold(add_words(&packet[..20], 0)) != 0xffff {
            return false;
        }
        let udp = &packet[header..];
        let pseudo = add_words(addresses, 17 + udp.len() as u32);
        fold(add_words(udp, pseudo)) == 0xffff
    }

    #[test]
    #[ignore = "requires verified vendor/windivert files; never opens the driver"]
    fn dns_filter_compiles_and_reply_checksums_are_valid() {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/windivert")
            .canonicalize()
            .unwrap();
        taira_engine::divert::compile_filter(&directory, DNS_FILTER).unwrap();
        for (client, server) in [("192.0.2.10", "192.168.1.1"), ("2001:db8::10", "fe80::1")] {
            let wire = query("discord.com", 1, None);
            let packet = udp(client, server, 50000, 53, &wire);
            let mut reply = Vec::new();
            build_reply(
                &parse_udp(&packet).unwrap(),
                &answer(&wire, 0, &[60]),
                &mut reply,
            );
            taira_engine::divert::helper_checksums(&directory, &mut reply).unwrap();
            // RFC 1071 reference in the test: the IPv4 header sum and the UDP
            // pseudo-header sum must both fold to 0xFFFF.
            assert!(checksums_valid(&reply));
        }
    }

    #[test]
    fn guard_can_be_held_by_the_service_thread() {
        fn held<T: Send + Sync>() {}
        held::<Guard>();
    }
}
