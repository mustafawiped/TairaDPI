//! Chooses the packet profile that works on the current network. The probes carry their own
//! rules, so the user's connections keep the engine's profile while candidates are tried.
use super::probe::Network;
use std::{
    collections::HashMap,
    future::Future,
    sync::{mpsc, Arc},
    thread::{self, JoinHandle},
    time::Duration,
};
use taira_engine::probe::{ProbeRules, Rule};
use taira_protocol::{DnsProvider, FakeMode, Profile, SplitAt, SplitOrder};
use tokio::{sync::oneshot, task::JoinSet, time::Instant};

/// Answers without a server name even where a name is blocked, so it tells whether the
/// internet works at all.
pub(crate) const CONTROL: &str = "www.cloudflare.com";
/// Sites blocked by server name on some networks.
pub(crate) const TARGETS: [&str; 5] = [
    "discord.com",
    "gateway.discord.gg",
    "updates.discord.com",
    "cdn.discordapp.com",
    "www.roblox.com",
];

/// Longest measurement.
const LIMIT: Duration = Duration::from_secs(30);
/// Longest one round of probes takes: a connect and a handshake that both time out.
const ROUND: Duration = Duration::from_secs(4);
/// Left at the end of the limit, so the last round's result is never cut off.
const SPARE: Duration = Duration::from_millis(500);
/// Delay over the site's own response time that a candidate may add.
const ALLOWED_DELAY: Duration = Duration::from_millis(150);
/// Tries of each ClientHello size for each site.
const TRIES: usize = 2;

const fn candidate(
    split_at: SplitAt,
    order: SplitOrder,
    fake_mode: FakeMode,
    whole: bool,
) -> Profile {
    Profile {
        split_at,
        order,
        fake_mode,
        fake_ttl: if matches!(fake_mode, FakeMode::Ttl) {
            32
        } else {
            3
        },
        tcp_reassembly: whole,
    }
}

/// Lightest first. Those that need reassembly come last, because the engine restarts once with
/// the wider capture filter before the first of them.
pub(crate) const CANDIDATES: [Profile; 7] = [
    candidate(SplitAt::Record2, SplitOrder::Normal, FakeMode::Off, false),
    candidate(SplitAt::Record1, SplitOrder::Normal, FakeMode::Off, false),
    candidate(SplitAt::Record2, SplitOrder::Reverse, FakeMode::Off, false),
    candidate(SplitAt::Record2, SplitOrder::Reverse, FakeMode::Off, true),
    candidate(
        SplitAt::Record2,
        SplitOrder::Reverse,
        FakeMode::WrongSequence,
        true,
    ),
    candidate(SplitAt::Record1, SplitOrder::Normal, FakeMode::Ttl, true),
    candidate(
        SplitAt::Record2,
        SplitOrder::Reverse,
        FakeMode::WrongChecksum,
        true,
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Selected(Profile),
    /// Opens every blocked site, but later than [`ALLOWED_DELAY`].
    Slow(Profile),
    /// No site is blocked, and this profile breaks none of them.
    NotBlocked(Profile),
    NotFound,
    Unreachable,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hello {
    /// Fits one TCP segment, like the ones Windows itself sends.
    Small,
    /// Spans two segments, like the ones Chromium and Discord send.
    Large,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Probe {
    pub host: &'static str,
    /// Whether the ClientHello names the host.
    pub named: bool,
    pub hello: Hello,
    pub rule: Rule,
}

/// What a measurement needs from the outside, so the selection is testable without a network.
pub(crate) trait Lab: Send + Sync + 'static {
    /// The site's response time, or `None` when it could not be opened. Takes at most [`ROUND`].
    fn probe(&self, probe: Probe) -> impl Future<Output = Option<Duration>> + Send;
    /// Has the engine capture what profiles with or without reassembly need. False when the
    /// engine did not restart.
    fn reassemble(&self, on: bool) -> impl Future<Output = bool> + Send;
    /// Reports the candidate being tried, from 1.
    fn step(&self, step: u8);
}

/// Measures the network and picks the first candidate that opens every blocked site without a
/// noticeable delay, or else the fastest one that opens them. Where nothing is blocked, a
/// candidate must open every site too: some networks reset connections that are split in a way
/// they do not expect. `kept`, the profile in use so far, then goes first. No round starts that
/// could end after `deadline`.
pub(crate) async fn select<L: Lab>(
    lab: Arc<L>,
    kept: Option<Profile>,
    deadline: Instant,
) -> Outcome {
    let everything: Vec<_> = [CONTROL].into_iter().chain(TARGETS).collect();
    let baseline: HashMap<_, _> = measure(&lab, &everything, false, Rule::Untouched)
        .await
        .into_iter()
        // The fastest try: some networks delay large hellos even without a name.
        .filter_map(|(host, times)| Some((host, times.into_iter().flatten().min()?)))
        .collect();
    if !baseline.contains_key(CONTROL) {
        return Outcome::Unreachable;
    }
    let reachable: Vec<_> = TARGETS
        .into_iter()
        .filter(|host| baseline.contains_key(host))
        .collect();
    if reachable.is_empty() {
        return Outcome::NotFound;
    }
    let mut sites: Vec<_> = measure(&lab, &reachable, true, Rule::Untouched)
        .await
        .into_iter()
        .filter_map(|(host, times)| times.contains(&None).then_some(host))
        .collect();
    let open = sites.is_empty();
    let kept = kept.filter(|_| open);
    if open {
        sites = reachable;
    }
    let found = |profile, outcome: fn(Profile) -> Outcome| {
        if open {
            Outcome::NotBlocked(profile)
        } else {
            outcome(profile)
        }
    };
    // A candidate must not break a site that works without it.
    sites.push(CONTROL);

    let mut reassembling = false;
    let mut slow: Option<(Duration, Profile)> = None;
    let candidates = kept.into_iter().chain(
        CANDIDATES
            .into_iter()
            .filter(|&profile| Some(profile) != kept),
    );
    for (index, profile) in candidates.enumerate() {
        if Instant::now() + ROUND > deadline {
            break;
        }
        if profile.tcp_reassembly != reassembling {
            if !lab.reassemble(profile.tcp_reassembly).await {
                return Outcome::Failed;
            }
            reassembling = profile.tcp_reassembly;
            // The restart took time of its own.
            if Instant::now() + ROUND > deadline {
                break;
            }
        }
        // A kept profile that is not a candidate makes one more.
        lab.step((index + 1).min(CANDIDATES.len()) as u8);
        let Some(times) = open_all(&lab, &sites, Rule::Use(profile)).await else {
            continue;
        };
        let delay = times
            .into_iter()
            .filter_map(|(host, times)| Some(median(times)?.saturating_sub(baseline[host])))
            .max()
            .unwrap_or_default();
        if delay <= ALLOWED_DELAY {
            return found(profile, Outcome::Selected);
        }
        if slow.is_none_or(|(fastest, _)| delay < fastest) {
            slow = Some((delay, profile));
        }
    }
    slow.map_or(Outcome::NotFound, |(_, profile)| {
        found(profile, Outcome::Slow)
    })
}

fn median(mut times: Vec<Duration>) -> Option<Duration> {
    times.sort_unstable();
    times.get(times.len() / 2).copied()
}

type Probes = JoinSet<(&'static str, Option<Duration>)>;

/// Starts both ClientHello sizes [`TRIES`] times for every host, all at once.
fn start<L: Lab>(lab: &Arc<L>, hosts: &[&'static str], named: bool, rule: Rule) -> Probes {
    let mut probes = JoinSet::new();
    for &host in hosts {
        for hello in [Hello::Small, Hello::Large] {
            for _ in 0..TRIES {
                let lab = Arc::clone(lab);
                let probe = Probe {
                    host,
                    named,
                    hello,
                    rule,
                };
                probes.spawn(async move { (host, lab.probe(probe).await) });
            }
        }
    }
    probes
}

/// Every try of every host.
async fn measure<L: Lab>(
    lab: &Arc<L>,
    hosts: &[&'static str],
    named: bool,
    rule: Rule,
) -> HashMap<&'static str, Vec<Option<Duration>>> {
    let mut results = HashMap::<_, Vec<_>>::new();
    for (host, time) in start(lab, hosts, named, rule).join_all().await {
        results.entry(host).or_default().push(time);
    }
    results
}

/// The times when every try opens; `None` at the first one that does not.
async fn open_all<L: Lab>(
    lab: &Arc<L>,
    hosts: &[&'static str],
    rule: Rule,
) -> Option<HashMap<&'static str, Vec<Duration>>> {
    let mut results = HashMap::<_, Vec<_>>::new();
    let mut probes = start(lab, hosts, true, rule);
    while let Some(probe) = probes.join_next().await {
        let (host, time) = probe.ok()?;
        results.entry(host).or_default().push(time?);
    }
    Some(results)
}

/// What the measuring thread tells the control thread, the only one that drives the engine.
pub(crate) enum Event {
    Step(u8),
    /// Restart the engine with or without reassembly, then answer whether it runs.
    Reassemble(bool, oneshot::Sender<bool>),
    Done(Outcome),
}

/// A measurement on its own thread. Dropping it cancels the measurement and joins the thread.
pub(crate) struct Tuner {
    events: mpsc::Receiver<Event>,
    cancel: Option<oneshot::Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl Tuner {
    pub(crate) fn spawn(
        rules: Arc<ProbeRules>,
        provider: DnsProvider,
        kept: Option<Profile>,
    ) -> Result<Self, String> {
        const FAILED: &str = "Tuning could not start.";
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| FAILED)?;
        let (sender, events) = mpsc::channel();
        let (cancel, cancelled) = oneshot::channel();
        let worker = thread::Builder::new()
            .name("taira-tuner".into())
            .spawn(move || {
                runtime.block_on(async {
                    let deadline = Instant::now() + LIMIT;
                    let measured = async {
                        let lab = Network::prepare(rules, provider, sender.clone()).await;
                        select(Arc::new(lab), kept, deadline - SPARE).await
                    };
                    tokio::select! {
                        _ = cancelled => {}
                        outcome = tokio::time::timeout_at(deadline, measured) => {
                            let _ = sender.send(Event::Done(outcome.unwrap_or(Outcome::NotFound)));
                        }
                    }
                });
            })
            .map_err(|_| FAILED)?;
        Ok(Self {
            events,
            cancel: Some(cancel),
            worker: Some(worker),
        })
    }

    /// The next event, if there is one. A thread that ended without a result has failed.
    pub(crate) fn next(&self) -> Option<Event> {
        match self.events.try_recv() {
            Ok(event) => Some(event),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Event::Done(Outcome::Failed)),
        }
    }

    #[cfg(test)]
    pub(crate) fn scripted(events: mpsc::Receiver<Event>) -> Self {
        Self {
            events,
            cancel: None,
            worker: None,
        }
    }
}

impl Drop for Tuner {
    fn drop(&mut self) {
        self.cancel.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A network: how long each probe takes to open, by what the engine does with it.
    struct FakeLab<F> {
        open: F,
        log: Mutex<Vec<String>>,
        engine_restarts: bool,
        restart_takes: Duration,
    }
    impl<F: Fn(Probe) -> Option<u64> + Send + Sync + 'static> Lab for FakeLab<F> {
        async fn probe(&self, probe: Probe) -> Option<Duration> {
            let time = (self.open)(probe).map(Duration::from_millis);
            tokio::time::sleep(time.unwrap_or(ROUND)).await;
            time
        }
        async fn reassemble(&self, on: bool) -> bool {
            let entry = if on { "reassemble" } else { "narrow" };
            self.log.lock().unwrap().push(entry.into());
            tokio::time::sleep(self.restart_takes).await;
            self.engine_restarts
        }
        fn step(&self, step: u8) {
            self.log.lock().unwrap().push(step.to_string());
        }
    }

    async fn run(
        engine_restarts: bool,
        open: impl Fn(Probe) -> Option<u64> + Send + Sync + 'static,
    ) -> (Outcome, Vec<String>) {
        run_with(None, engine_restarts, open).await
    }

    async fn run_with(
        kept: Option<Profile>,
        engine_restarts: bool,
        open: impl Fn(Probe) -> Option<u64> + Send + Sync + 'static,
    ) -> (Outcome, Vec<String>) {
        let lab = Arc::new(FakeLab {
            open,
            log: Mutex::default(),
            engine_restarts,
            restart_takes: Duration::ZERO,
        });
        let outcome = select(lab.clone(), kept, Instant::now() + LIMIT).await;
        let log = lab.log.lock().unwrap().clone();
        (outcome, log)
    }

    /// Blocks named Discord hellos unless `works` says how late the profile opens them.
    fn blocking(
        works: impl Fn(Profile) -> Option<u64> + Send + Sync + 'static,
    ) -> impl Fn(Probe) -> Option<u64> + Send + Sync + 'static {
        move |probe| {
            let blocked = probe.named && probe.host.contains("discord");
            match probe.rule {
                Rule::Untouched if blocked => None,
                Rule::Use(profile) if blocked => works(profile).map(|late| 100 + late),
                _ => Some(100),
            }
        }
    }

    #[test]
    fn the_first_candidate_is_the_default_and_all_are_valid() {
        assert_eq!(CANDIDATES[0], Profile::default());
        assert!(CANDIDATES.iter().all(|profile| profile.validate().is_ok()));
        assert!(CANDIDATES.is_sorted_by_key(|profile| profile.tcp_reassembly));
    }

    #[tokio::test(start_paused = true)]
    async fn the_first_working_candidate_wins_and_the_rest_are_not_tried() {
        let (outcome, log) = run(
            true,
            blocking(|p| (p.order == SplitOrder::Reverse).then_some(20)),
        )
        .await;
        assert_eq!(outcome, Outcome::Selected(CANDIDATES[2]));
        assert_eq!(log, ["1", "2", "3"]);
    }

    #[tokio::test(start_paused = true)]
    async fn the_engine_reassembles_once_and_only_before_the_candidates_that_need_it() {
        let ttl = |p: Profile| (p.fake_mode == FakeMode::Ttl).then_some(0);
        let (outcome, log) = run(true, blocking(ttl)).await;
        assert_eq!(outcome, Outcome::Selected(CANDIDATES[5]));
        assert_eq!(log, ["1", "2", "3", "reassemble", "4", "5", "6"]);
        let (outcome, _) = run(false, blocking(ttl)).await;
        assert_eq!(outcome, Outcome::Failed);
    }

    #[tokio::test(start_paused = true)]
    async fn an_open_network_gets_the_lightest_candidate_that_breaks_nothing() {
        let (outcome, _) = run(true, |_| Some(100)).await;
        assert_eq!(outcome, Outcome::NotBlocked(CANDIDATES[0]));
        // Seen on a real network: every site opens untouched, but not split after two bytes.
        let (outcome, log) = run(true, |probe| match probe.rule {
            Rule::Use(p) if p.split_at == SplitAt::Record2 => None,
            _ => Some(100),
        })
        .await;
        assert_eq!(outcome, Outcome::NotBlocked(CANDIDATES[1]));
        assert_eq!(log, ["1", "2"]);
    }

    #[tokio::test(start_paused = true)]
    async fn an_open_network_keeps_the_previous_profile_only_if_it_breaks_nothing() {
        let kept = CANDIDATES[4];
        let (outcome, log) = run_with(Some(kept), true, |_| Some(100)).await;
        assert_eq!(outcome, Outcome::NotBlocked(kept));
        assert_eq!(log, ["reassemble", "1"]);
        // The light candidate is measured on the narrow capture it would run with.
        let (outcome, log) = run_with(Some(kept), true, move |probe| match probe.rule {
            Rule::Use(p) if p == kept => None,
            _ => Some(100),
        })
        .await;
        assert_eq!(outcome, Outcome::NotBlocked(CANDIDATES[0]));
        assert_eq!(log, ["reassemble", "1", "narrow", "2"]);
    }

    #[tokio::test(start_paused = true)]
    async fn an_open_network_that_every_candidate_breaks_finds_none() {
        let (outcome, _) = run(true, |probe| {
            matches!(probe.rule, Rule::Untouched).then_some(100)
        })
        .await;
        assert_eq!(outcome, Outcome::NotFound);
    }

    #[tokio::test(start_paused = true)]
    async fn without_the_control_site_nothing_is_concluded() {
        let (outcome, log) = run(true, |_| None).await;
        assert_eq!(outcome, Outcome::Unreachable);
        assert!(log.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_site_that_is_down_does_not_count_against_the_candidates() {
        let open = blocking(|_| Some(0));
        let (outcome, _) = run(true, move |probe| {
            (probe.host != "www.roblox.com").then(|| open(probe))?
        })
        .await;
        assert_eq!(outcome, Outcome::Selected(CANDIDATES[0]));
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_works_within_the_limit() {
        let started = Instant::now();
        let (outcome, _) = run(true, blocking(|_| None)).await;
        assert_eq!(outcome, Outcome::NotFound);
        assert!(started.elapsed() <= LIMIT);
    }

    /// One size failing is enough: Discord sends the large hello, Windows the small one.
    #[tokio::test(start_paused = true)]
    async fn a_candidate_must_open_both_hello_sizes() {
        let open = blocking(|_| Some(0));
        let (outcome, _) = run(true, move |probe| match probe.rule {
            Rule::Use(p) if probe.hello == Hello::Large && !p.tcp_reassembly => None,
            _ => open(probe),
        })
        .await;
        assert_eq!(outcome, Outcome::Selected(CANDIDATES[3]));
    }

    #[tokio::test(start_paused = true)]
    async fn a_candidate_that_breaks_the_control_site_is_skipped() {
        let open = blocking(|_| Some(0));
        let (outcome, _) = run(true, move |probe| match probe.rule {
            Rule::Use(p) if probe.host == CONTROL && p == CANDIDATES[0] => None,
            _ => open(probe),
        })
        .await;
        assert_eq!(outcome, Outcome::Selected(CANDIDATES[1]));
    }

    #[tokio::test(start_paused = true)]
    async fn when_every_working_candidate_is_late_the_fastest_is_slow() {
        let (outcome, _) = run(
            true,
            blocking(|p| match p.fake_mode {
                FakeMode::WrongChecksum => Some(300),
                FakeMode::WrongSequence => Some(200),
                _ => None,
            }),
        )
        .await;
        assert_eq!(outcome, Outcome::Slow(CANDIDATES[4]));
    }

    /// The engine's restart uses up the time for another round; the late candidate is kept.
    #[tokio::test(start_paused = true)]
    async fn running_out_of_time_keeps_a_late_candidate() {
        let lab = Arc::new(FakeLab {
            open: blocking(|p| (p == CANDIDATES[0]).then_some(200)),
            log: Mutex::default(),
            engine_restarts: true,
            restart_takes: Duration::from_secs(2),
        });
        let deadline = Instant::now() + Duration::from_secs(17);
        assert_eq!(
            select(lab.clone(), None, deadline).await,
            Outcome::Slow(CANDIDATES[0])
        );
        assert!(Instant::now() <= deadline);
        assert_eq!(lab.log.lock().unwrap().last().unwrap(), "reassemble");
    }

    /// Large hellos take 450 ms here even untouched; that must not hide a candidate's delay.
    #[tokio::test(start_paused = true)]
    async fn a_slow_large_hello_does_not_raise_the_delay_limit() {
        let open = blocking(|p| (p.fake_mode == FakeMode::WrongSequence).then_some(300));
        let (outcome, _) = run(true, move |probe| match (probe.rule, probe.hello) {
            (Rule::Untouched, Hello::Large) => open(probe).map(|_| 450),
            _ => open(probe),
        })
        .await;
        assert_eq!(outcome, Outcome::Slow(CANDIDATES[4]));
    }

    #[test]
    fn a_thread_that_ends_without_a_result_has_failed() {
        let (sender, events) = mpsc::channel();
        let tuner = Tuner::scripted(events);
        assert!(tuner.next().is_none());
        sender.send(Event::Step(2)).unwrap();
        assert!(matches!(tuner.next(), Some(Event::Step(2))));
        drop(sender);
        assert!(matches!(tuner.next(), Some(Event::Done(Outcome::Failed))));
    }
}
