//! The resolution policy: cache, then DoH, then plain UDP, else the query passes untouched.
use crate::cache::{Cache, Hit};
use crate::doh::{DohClient, TlsConnect};
use crate::message::{answers, rcode, set_id, Query};
use crate::upstream::{endpoints, udp_query, LocalPorts, UpstreamError};
use std::future::Future;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use taira_protocol::DnsProvider;
use tokio::time::Instant;

/// Time allowed for each upstream exchange.
pub(crate) const QUERY_BUDGET: Duration = Duration::from_secs(2);
/// How long a suspended upstream is skipped.
pub(crate) const SUSPEND: Duration = Duration::from_secs(30);
/// Response timeouts in a row, each on a different name, that suspend an upstream.
pub(crate) const TIMEOUTS_TO_SUSPEND: usize = 3;

const NOERROR: u8 = 0;
const NXDOMAIN: u8 = 3;
const DNS_PORT: u16 = 53;

/// Where a query goes when the cache cannot answer it. The error class decides whether the
/// resolver suspends the upstream.
pub(crate) trait Upstream: Send + Sync + 'static {
    fn doh(
        &self,
        wire: &[u8],
        deadline: Instant,
    ) -> impl Future<Output = Result<Vec<u8>, UpstreamError>> + Send;
    fn udp(
        &self,
        wire: &[u8],
        deadline: Instant,
    ) -> impl Future<Output = Result<Vec<u8>, UpstreamError>> + Send;
}

/// The real upstreams: DoH to the provider, plain UDP to its first IPv4 address on port 53.
pub(crate) struct Network {
    doh: DohClient<TlsConnect>,
    udp: Option<SocketAddr>,
    ports: Arc<LocalPorts>,
}

impl Network {
    pub(crate) fn new(provider: DnsProvider, ports: Arc<LocalPorts>) -> Self {
        let addresses = endpoints(provider);
        Self {
            doh: DohClient::new(TlsConnect::new(), addresses),
            udp: addresses
                .iter()
                .find(|address| address.is_ipv4())
                .map(|&address| SocketAddr::new(address, DNS_PORT)),
            ports,
        }
    }
}

impl Upstream for Network {
    async fn doh(&self, wire: &[u8], deadline: Instant) -> Result<Vec<u8>, UpstreamError> {
        Ok(self.doh.query(wire, deadline).await?)
    }

    async fn udp(&self, wire: &[u8], deadline: Instant) -> Result<Vec<u8>, UpstreamError> {
        let server = self.udp.ok_or(UpstreamError::NotSent)?;
        udp_query(server, wire, &self.ports, deadline).await
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    Doh,
    Cache,
    Udp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassReason {
    /// The provider says the name does not exist; the original server may still know it.
    NxDomain,
    /// No upstream gave a usable answer.
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A reply for the client, carrying its query ID.
    Answer { bytes: Vec<u8>, via: Via },
    /// Leave the query untouched for the original server.
    Pass(PassReason),
}

#[derive(Default)]
struct State {
    cache: Cache,
    doh: Health,
    udp: Health,
}

/// Whether an upstream may be asked, and the response timeouts it has run up.
#[derive(Default)]
struct Health {
    /// The upstream is skipped until this instant.
    suspended_until: Option<Instant>,
    /// Names whose queries timed out since the upstream last answered, each listed once.
    timed_out: Vec<String>,
}

impl Health {
    fn available(&self, now: Instant) -> bool {
        self.suspended_until.is_none_or(|until| now >= until)
    }

    /// A reply that answers the question shows the upstream works: a run of timeouts ends.
    fn answered(&mut self) {
        self.timed_out.clear();
    }

    /// A transport failure suspends at once. A response timeout suspends once
    /// [`TIMEOUTS_TO_SUSPEND`] different names have timed out with no answer in between; one
    /// name timing out again does not add to the count. A query never sent counts for nothing.
    fn failed(&mut self, error: UpstreamError, name: &str, now: Instant) {
        match error {
            UpstreamError::Transport => self.suspend(now),
            UpstreamError::Timeout => {
                if !self.timed_out.iter().any(|timed_out| timed_out == name) {
                    self.timed_out.push(name.to_owned());
                }
                if self.timed_out.len() >= TIMEOUTS_TO_SUSPEND {
                    self.suspend(now);
                }
            }
            UpstreamError::NotSent => {}
        }
    }

    fn suspend(&mut self, now: Instant) {
        self.suspended_until = Some(now + SUSPEND);
        self.timed_out.clear();
    }
}

pub(crate) struct Resolver<U: Upstream> {
    upstream: U,
    state: Mutex<State>,
}

impl<U: Upstream> Resolver<U> {
    pub(crate) fn new(upstream: U) -> Self {
        Self {
            upstream,
            state: Mutex::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn upstream(&self) -> &U {
        &self.upstream
    }

    /// Answers `query` from the cache, then DoH, then plain UDP; otherwise it passes untouched.
    ///
    /// A transport failure suspends that upstream for [`SUSPEND`] at once, and so does a DoH
    /// reply that does not answer the question. A response timeout suspends it only once
    /// [`TIMEOUTS_TO_SUSPEND`] different names have timed out in a row with no answer from it
    /// in between. A DoH response timeout still goes on to UDP. A query never sent counts for
    /// nothing.
    pub(crate) async fn resolve(&self, query: &Query<'_>) -> Outcome {
        let hit = self.state().cache.get(query, Instant::now().into_std());
        match hit {
            Some(Hit::Answer(bytes)) => {
                return Outcome::Answer {
                    bytes,
                    via: Via::Cache,
                }
            }
            Some(Hit::Pass) => return Outcome::Pass(PassReason::NxDomain),
            None => {}
        }
        if self.state().doh.available(Instant::now()) {
            let mut wire = query.wire.to_vec();
            set_id(&mut wire, 0);
            match self
                .upstream
                .doh(&wire, Instant::now() + QUERY_BUDGET)
                .await
            {
                Ok(mut answer) if answers(query, &answer) => {
                    self.state().doh.answered();
                    match rcode(&answer) {
                        Some(NOERROR) => {
                            self.store(query, &answer);
                            set_id(&mut answer, query.id);
                            return Outcome::Answer {
                                bytes: answer,
                                via: Via::Doh,
                            };
                        }
                        Some(NXDOMAIN) => return self.pass_nxdomain(query),
                        _ => {}
                    }
                }
                Ok(_) => {
                    self.state()
                        .doh
                        .failed(UpstreamError::Transport, &query.name, Instant::now())
                }
                Err(error) => self.state().doh.failed(error, &query.name, Instant::now()),
            }
        }
        if !self.state().udp.available(Instant::now()) {
            return Outcome::Pass(PassReason::Failed);
        }
        match self
            .upstream
            .udp(query.wire, Instant::now() + QUERY_BUDGET)
            .await
        {
            Ok(answer) => {
                self.state().udp.answered();
                match rcode(&answer) {
                    Some(NOERROR) => {
                        self.store(query, &answer);
                        Outcome::Answer {
                            bytes: answer,
                            via: Via::Udp,
                        }
                    }
                    Some(NXDOMAIN) => self.pass_nxdomain(query),
                    _ => Outcome::Pass(PassReason::Failed),
                }
            }
            Err(error) => {
                self.state().udp.failed(error, &query.name, Instant::now());
                Outcome::Pass(PassReason::Failed)
            }
        }
    }

    fn store(&self, query: &Query, answer: &[u8]) {
        let now = Instant::now().into_std();
        self.state().cache.put_answer(query, answer, now);
    }

    fn pass_nxdomain(&self, query: &Query) -> Outcome {
        let now = Instant::now().into_std();
        self.state().cache.put_pass(query, now);
        Outcome::Pass(PassReason::NxDomain)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::parse_query;
    use crate::test_support::*;
    use crate::upstream::UpstreamError::{NotSent, Timeout, Transport};
    use std::collections::VecDeque;

    type Script = Vec<Result<Vec<u8>, UpstreamError>>;

    /// Answers from scripted queues and records every call.
    #[derive(Default)]
    struct FakeUpstream {
        doh: Mutex<VecDeque<Result<Vec<u8>, UpstreamError>>>,
        udp: Mutex<VecDeque<Result<Vec<u8>, UpstreamError>>>,
        calls: Mutex<Vec<&'static str>>,
        doh_ids: Mutex<Vec<u16>>,
    }

    impl FakeUpstream {
        fn calls(&self) -> Vec<&'static str> {
            self.calls.lock().unwrap().clone()
        }

        fn doh_ids(&self) -> Vec<u16> {
            self.doh_ids.lock().unwrap().clone()
        }
    }

    impl Upstream for FakeUpstream {
        async fn doh(&self, wire: &[u8], _deadline: Instant) -> Result<Vec<u8>, UpstreamError> {
            self.calls.lock().unwrap().push("doh");
            self.doh_ids
                .lock()
                .unwrap()
                .push(u16::from_be_bytes([wire[0], wire[1]]));
            self.doh
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Err(Transport))
        }

        async fn udp(&self, _wire: &[u8], _deadline: Instant) -> Result<Vec<u8>, UpstreamError> {
            self.calls.lock().unwrap().push("udp");
            self.udp
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Err(Transport))
        }
    }

    fn resolver(doh: Script, udp: Script) -> Resolver<FakeUpstream> {
        Resolver::new(FakeUpstream {
            doh: Mutex::new(doh.into()),
            udp: Mutex::new(udp.into()),
            ..FakeUpstream::default()
        })
    }

    async fn ask(resolver: &Resolver<FakeUpstream>, name: &str, id: u16) -> Outcome {
        let wire = query_with_id(name, 1, id);
        resolver.resolve(&parse_query(&wire).unwrap()).await
    }

    /// An upstream reply to `name` carrying `id`, with one A record when `rcode` is 0.
    fn reply(name: &str, id: u16, rcode: u8) -> Vec<u8> {
        let ttls: &[u32] = if rcode == 0 { &[60] } else { &[] };
        answer(&query_with_id(name, 1, id), rcode, ttls)
    }

    fn answered(name: &str, id: u16, via: Via) -> Outcome {
        Outcome::Answer {
            bytes: reply(name, id, 0),
            via,
        }
    }

    async fn advance(secs: u64) {
        tokio::time::advance(Duration::from_secs(secs)).await;
    }

    #[tokio::test(start_paused = true)]
    async fn doh_answer_is_cached_and_sent_with_id_zero() {
        let resolver = resolver(vec![Ok(reply("discord.com", 0, 0))], vec![]);
        assert_eq!(
            ask(&resolver, "discord.com", 0x1111).await,
            answered("discord.com", 0x1111, Via::Doh)
        );
        assert_eq!(
            ask(&resolver, "discord.com", 0x2222).await,
            answered("discord.com", 0x2222, Via::Cache)
        );
        assert_eq!(resolver.upstream().calls(), ["doh"]);
        assert_eq!(resolver.upstream().doh_ids(), [0]);
    }

    #[tokio::test(start_paused = true)]
    async fn nxdomain_passes_to_original_server_for_60_seconds() {
        let resolver = resolver(
            vec![
                Ok(reply("gone.example", 0, 3)),
                Ok(reply("gone.example", 0, 3)),
            ],
            vec![],
        );
        let nxdomain = Outcome::Pass(PassReason::NxDomain);
        assert_eq!(ask(&resolver, "gone.example", 1).await, nxdomain);
        assert_eq!(ask(&resolver, "gone.example", 2).await, nxdomain);
        assert_eq!(resolver.upstream().calls(), ["doh"]);
        advance(61).await;
        assert_eq!(ask(&resolver, "gone.example", 3).await, nxdomain);
        assert_eq!(resolver.upstream().calls(), ["doh", "doh"]);
    }

    #[tokio::test(start_paused = true)]
    async fn doh_failure_falls_back_to_udp() {
        let resolver = resolver(vec![Err(Transport)], vec![Ok(reply("a.com", 7, 0))]);
        assert_eq!(
            ask(&resolver, "a.com", 7).await,
            answered("a.com", 7, Via::Udp)
        );
        assert_eq!(resolver.upstream().calls(), ["doh", "udp"]);
    }

    #[tokio::test(start_paused = true)]
    async fn doh_failure_skips_doh_for_30_seconds() {
        let resolver = resolver(
            vec![Err(Transport), Ok(reply("c.com", 0, 0))],
            vec![Ok(reply("a.com", 1, 0)), Ok(reply("b.com", 2, 0))],
        );
        assert_eq!(
            ask(&resolver, "a.com", 1).await,
            answered("a.com", 1, Via::Udp)
        );
        assert_eq!(resolver.upstream().calls(), ["doh", "udp"]);
        advance(10).await;
        assert_eq!(
            ask(&resolver, "b.com", 2).await,
            answered("b.com", 2, Via::Udp)
        );
        assert_eq!(resolver.upstream().calls(), ["doh", "udp", "udp"]);
        advance(21).await;
        assert_eq!(
            ask(&resolver, "c.com", 3).await,
            answered("c.com", 3, Via::Doh)
        );
        assert_eq!(resolver.upstream().calls().last(), Some(&"doh"));
    }

    #[tokio::test(start_paused = true)]
    async fn both_upstreams_failing_passes_immediately() {
        let resolver = resolver(vec![Err(Transport)], vec![Err(Transport)]);
        let failed = Outcome::Pass(PassReason::Failed);
        assert_eq!(ask(&resolver, "a.com", 1).await, failed);
        advance(1).await;
        let started = Instant::now();
        assert_eq!(ask(&resolver, "b.com", 2).await, failed);
        assert_eq!(started.elapsed(), Duration::ZERO);
        assert_eq!(resolver.upstream().calls(), ["doh", "udp"]);
    }

    #[tokio::test(start_paused = true)]
    async fn servfail_from_doh_goes_to_udp_without_suspending_doh() {
        let resolver = resolver(
            vec![Ok(reply("a.com", 0, 2)), Ok(reply("b.com", 0, 0))],
            vec![Ok(reply("a.com", 1, 0))],
        );
        assert_eq!(
            ask(&resolver, "a.com", 1).await,
            answered("a.com", 1, Via::Udp)
        );
        assert_eq!(
            ask(&resolver, "b.com", 2).await,
            answered("b.com", 2, Via::Doh)
        );
        assert_eq!(resolver.upstream().calls(), ["doh", "udp", "doh"]);
    }

    #[tokio::test(start_paused = true)]
    async fn mismatched_answer_counts_as_doh_failure() {
        let resolver = resolver(
            vec![Ok(reply("other.com", 0, 0))],
            vec![Ok(reply("a.com", 1, 0)), Ok(reply("b.com", 2, 0))],
        );
        assert_eq!(
            ask(&resolver, "a.com", 1).await,
            answered("a.com", 1, Via::Udp)
        );
        advance(29).await;
        assert_eq!(
            ask(&resolver, "b.com", 2).await,
            answered("b.com", 2, Via::Udp)
        );
        assert_eq!(resolver.upstream().calls(), ["doh", "udp", "udp"]);
    }

    /// A SERVFAIL answers the question, so its upstream is alive; it is neither cached nor
    /// passed as NXDOMAIN, so the next query for the name goes upstream again.
    fn servfail(name: &str, id: u16) -> Result<Vec<u8>, UpstreamError> {
        Ok(reply(name, id, 2))
    }

    #[tokio::test(start_paused = true)]
    async fn same_name_timing_out_repeatedly_does_not_suspend_doh() {
        let resolver = resolver(
            vec![Err(Timeout); 4],
            (1..=4).map(|id| servfail("slow.com", id)).collect(),
        );
        for id in 1..=4 {
            assert_eq!(
                ask(&resolver, "slow.com", id).await,
                Outcome::Pass(PassReason::Failed)
            );
        }
        assert_eq!(resolver.upstream().calls(), ["doh", "udp"].repeat(4));
    }

    #[tokio::test(start_paused = true)]
    async fn three_different_names_timing_out_suspends_doh() {
        let resolver = resolver(
            vec![
                Err(Timeout),
                Err(Timeout),
                Err(Timeout),
                Ok(reply("e.com", 0, 0)),
            ],
            vec![
                servfail("a.com", 1),
                servfail("b.com", 2),
                servfail("c.com", 3),
                servfail("d.com", 4),
            ],
        );
        for (name, id) in [("a.com", 1), ("b.com", 2), ("c.com", 3), ("d.com", 4)] {
            assert_eq!(
                ask(&resolver, name, id).await,
                Outcome::Pass(PassReason::Failed)
            );
        }
        assert_eq!(
            resolver.upstream().calls(),
            ["doh", "udp", "doh", "udp", "doh", "udp", "udp"]
        );
        advance(30).await;
        assert_eq!(
            ask(&resolver, "e.com", 5).await,
            answered("e.com", 5, Via::Doh)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn an_answer_resets_the_doh_timeout_count() {
        let resolver = resolver(
            vec![
                Err(Timeout),
                Err(Timeout),
                Ok(reply("c.com", 0, 0)),
                Err(Timeout),
                Err(Timeout),
                Ok(reply("f.com", 0, 0)),
            ],
            vec![
                servfail("a.com", 1),
                servfail("b.com", 2),
                servfail("d.com", 4),
                servfail("e.com", 5),
            ],
        );
        let failed = Outcome::Pass(PassReason::Failed);
        assert_eq!(ask(&resolver, "a.com", 1).await, failed);
        assert_eq!(ask(&resolver, "b.com", 2).await, failed);
        assert_eq!(
            ask(&resolver, "c.com", 3).await,
            answered("c.com", 3, Via::Doh)
        );
        assert_eq!(ask(&resolver, "d.com", 4).await, failed);
        assert_eq!(ask(&resolver, "e.com", 5).await, failed);
        assert_eq!(
            ask(&resolver, "f.com", 6).await,
            answered("f.com", 6, Via::Doh)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_transport_error_still_suspends_at_once() {
        // One response timeout each, then a transport error each: both upstreams are skipped next.
        let resolver = resolver(
            vec![Err(Timeout), Err(Transport)],
            vec![Err(Timeout), Err(Transport)],
        );
        let failed = Outcome::Pass(PassReason::Failed);
        assert_eq!(ask(&resolver, "a.com", 1).await, failed);
        assert_eq!(ask(&resolver, "b.com", 2).await, failed);
        assert_eq!(ask(&resolver, "c.com", 3).await, failed);
        assert_eq!(resolver.upstream().calls(), ["doh", "udp", "doh", "udp"]);
    }

    #[tokio::test(start_paused = true)]
    async fn udp_response_timeouts_suspend_only_after_three_different_names() {
        // A transport error suspends DoH at once, so every query here goes to UDP.
        let resolver = resolver(
            vec![Err(Transport)],
            vec![
                Err(Timeout),
                Err(Timeout),
                Err(Timeout),
                Ok(reply("c.com", 4, 0)),
                Err(Timeout),
                Err(Timeout),
                Err(Timeout),
            ],
        );
        let failed = Outcome::Pass(PassReason::Failed);
        assert_eq!(ask(&resolver, "a.com", 1).await, failed);
        assert_eq!(ask(&resolver, "a.com", 2).await, failed);
        assert_eq!(ask(&resolver, "b.com", 3).await, failed);
        assert_eq!(
            ask(&resolver, "c.com", 4).await,
            answered("c.com", 4, Via::Udp)
        );
        for (name, id) in [("d.com", 5), ("e.com", 6), ("f.com", 7)] {
            assert_eq!(ask(&resolver, name, id).await, failed);
        }
        let expected = [vec!["doh"], vec!["udp"; 7]].concat();
        assert_eq!(resolver.upstream().calls(), expected);
        assert_eq!(ask(&resolver, "g.com", 8).await, failed);
        assert_eq!(resolver.upstream().calls(), expected);
    }

    #[tokio::test(start_paused = true)]
    async fn no_free_port_slot_passes_without_suspending_udp() {
        let resolver = resolver(
            vec![Err(Transport)],
            vec![
                Err(NotSent),
                Err(NotSent),
                Err(NotSent),
                Ok(reply("d.com", 4, 0)),
            ],
        );
        for (name, id) in [("a.com", 1), ("b.com", 2), ("c.com", 3)] {
            assert_eq!(
                ask(&resolver, name, id).await,
                Outcome::Pass(PassReason::Failed)
            );
        }
        assert_eq!(
            ask(&resolver, "d.com", 4).await,
            answered("d.com", 4, Via::Udp)
        );
        assert_eq!(
            resolver.upstream().calls(),
            ["doh", "udp", "udp", "udp", "udp"]
        );
    }
}
