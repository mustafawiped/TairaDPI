//! One bounded, serial owner of the engine. Blocking driver/registry operations
//! never run on the Tokio thread that handles IPC deadlines and SCM shutdown.
use super::tuner::{Event, Outcome, Tuner, CANDIDATES};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use taira_engine::{windivert::Engine, EngineStatus};
use taira_protocol::{
    Command, DnsProvider, DnsState, DnsStatus, Method, Phase, Profile, Response, Settings,
    Snapshot, Tuning, TuningResult, TuningState, VERSION,
};
use tokio::sync::oneshot;

const QUEUE_CAPACITY: usize = 4;
/// How often a running measurement is attended to.
const TUNING_TICK: Duration = Duration::from_millis(100);
struct Job {
    command: Command,
    reply: oneshot::Sender<Response>,
}
trait Backend: Send + 'static {
    fn execute(&mut self, command: Command) -> Response;
    /// Moves background work along. While it returns a wait, it is called again after that
    /// long even without a command.
    fn attend(&mut self) -> Option<Duration> {
        None
    }
}

pub(super) struct Controller {
    sender: Option<mpsc::SyncSender<Job>>,
    stopping: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Controller {
    pub(super) fn launch(
        directory: PathBuf,
    ) -> Result<(Self, oneshot::Receiver<Result<(), String>>), String> {
        Self::spawn(move || {
            let settings = super::read_settings()?;
            Ok(State::launch(Windows::new(directory), settings))
        })
    }

    fn spawn<B: Backend>(
        initialize: impl FnOnce() -> Result<B, String> + Send + 'static,
    ) -> Result<(Self, oneshot::Receiver<Result<(), String>>), String> {
        let (sender, receiver) = mpsc::sync_channel::<Job>(QUEUE_CAPACITY);
        let (ready, initialized) = oneshot::channel();
        let stopping = Arc::new(AtomicBool::new(false));
        let worker_stop = stopping.clone();
        let worker = thread::Builder::new()
            .name("taira-control".into())
            .spawn(move || {
                let mut backend = match initialize() {
                    Ok(backend) => backend,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return;
                    }
                };
                if ready.send(Ok(())).is_err() {
                    return;
                }
                while !worker_stop.load(Ordering::Acquire) {
                    // Without background work this waits for a command: no idle polling.
                    let received = match backend.attend() {
                        Some(wait) => match receiver.recv_timeout(wait) {
                            Err(mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(mpsc::RecvTimeoutError::Disconnected) => Err(mpsc::RecvError),
                            Ok(job) => Ok(job),
                        },
                        None => receiver.recv(),
                    };
                    match received {
                        Ok(job)
                            if !worker_stop.load(Ordering::Acquire) && !job.reply.is_closed() =>
                        {
                            let response = backend.execute(job.command);
                            let _ = job.reply.send(response);
                        }
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
                // Dropping the sole engine owner shuts down capture and drains the packet worker.
            })
            .map_err(|_| "The control thread could not start.")?;
        Ok((
            Self {
                sender: Some(sender),
                stopping,
                worker: Some(worker),
            },
            initialized,
        ))
    }

    pub(super) async fn request(&self, command: Command) -> Result<Response, String> {
        if self.stopping.load(Ordering::Acquire) {
            return Err("The service is stopping.".into());
        }
        let (reply, received) = oneshot::channel();
        self.sender
            .as_ref()
            .ok_or("The service is stopping.")?
            .try_send(Job { command, reply })
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => {
                    "The control queue is full. Refresh the status and try again."
                }
                mpsc::TrySendError::Disconnected(_) => "The control thread has ended.",
            })?;
        received
            .await
            .map_err(|_| "The control operation did not complete.".into())
    }

    pub(super) async fn shutdown(mut self) -> Result<(), String> {
        self.stopping.store(true, Ordering::Release);
        // Closing the sole sender wakes an idle worker immediately: no idle polling.
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            tokio::task::spawn_blocking(move || worker.join())
                .await
                .map_err(|_| "The shutdown task of the service did not complete.")?
                .map_err(|_| "The control thread ended unexpectedly.")?;
        }
        Ok(())
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
    }
}

/// The engine and DNS protection behind one seam, so `State` is testable without a driver.
pub(crate) trait Platform: Send + 'static {
    fn start_engine(&mut self, profile: &Profile) -> Result<(), String>;
    fn stop_engine(&mut self);
    fn engine_status(&self) -> EngineStatus;
    /// Starts DNS protection for `provider` and replaces a running guard.
    fn start_dns(&mut self, provider: DnsProvider) -> Result<(), String>;
    fn stop_dns(&mut self);
    fn dns_status(&self) -> DnsStatus;
    fn save(&mut self, settings: &Settings) -> Result<(), String>;
    /// Starts measuring the network; addresses are looked up at `provider` first. `kept` is
    /// the profile to stay with where nothing is blocked, if it breaks nothing there.
    fn start_tuner(
        &mut self,
        provider: DnsProvider,
        kept: Option<Profile>,
    ) -> Result<Tuner, String>;
    fn load_tuning(&mut self) -> Option<Profile>;
    fn save_tuning(&mut self, profile: &Profile) -> Result<(), String>;
}

/// The packet profile a setting selects. Auto uses the measured profile, or the default one
/// until a measurement has selected any.
pub(crate) fn active_profile(settings: &Settings, tuned: Option<Profile>) -> Profile {
    match settings.method {
        Method::Auto => tuned.unwrap_or_default(),
        Method::Manual => settings.manual,
    }
}

/// The real platform: the packet engine plus the DNS guard.
/// Both block on the driver, so they only run on the control thread.
struct Windows {
    // Declared first so it drops first: DNS stops before the engine.
    dns: Option<taira_dns::Guard>,
    engine: Engine,
    directory: PathBuf,
}
impl Windows {
    fn new(directory: PathBuf) -> Self {
        Self {
            dns: None,
            engine: Engine::new(directory.clone()),
            directory,
        }
    }
}
impl Drop for Windows {
    fn drop(&mut self) {
        // DNS first; the engine field drops (and stops itself) right after this.
        self.stop_dns();
    }
}
impl Platform for Windows {
    fn start_engine(&mut self, profile: &Profile) -> Result<(), String> {
        self.engine.start(profile)
    }
    fn stop_engine(&mut self) {
        self.engine.stop();
    }
    fn engine_status(&self) -> EngineStatus {
        self.engine.status()
    }
    fn start_dns(&mut self, provider: DnsProvider) -> Result<(), String> {
        self.stop_dns();
        self.dns = Some(taira_dns::Guard::start(&self.directory, provider)?);
        Ok(())
    }
    fn stop_dns(&mut self) {
        if let Some(guard) = self.dns.take() {
            guard.stop();
        }
    }
    fn dns_status(&self) -> DnsStatus {
        self.dns
            .as_ref()
            .map_or_else(DnsStatus::default, taira_dns::Guard::status)
    }
    fn save(&mut self, settings: &Settings) -> Result<(), String> {
        super::save_settings(settings)
    }
    fn start_tuner(
        &mut self,
        provider: DnsProvider,
        kept: Option<Profile>,
    ) -> Result<Tuner, String> {
        Tuner::spawn(self.engine.probes(), provider, kept)
    }
    fn load_tuning(&mut self) -> Option<Profile> {
        super::read_tuning()
    }
    fn save_tuning(&mut self, profile: &Profile) -> Result<(), String> {
        super::save_tuning(profile)
    }
}

struct State<P: Platform> {
    /// The running measurement. Declared first so it ends before the engine does.
    tuner: Option<Tuner>,
    tuning_step: u8,
    tuning_result: Option<TuningResult>,
    /// The profile the last successful measurement selected.
    tuned: Option<Profile>,
    platform: P,
    settings: Settings,
    active: Option<Profile>,
    start_error: Option<String>,
    dns_error: Option<String>,
}
impl<P: Platform> State<P> {
    /// An engine that starts with Windows does not measure: the network may not be up yet.
    fn launch(mut platform: P, settings: Settings) -> Self {
        let auto_connect = settings.auto_connect;
        let mut state = Self {
            tuner: None,
            tuning_step: 0,
            tuning_result: None,
            tuned: platform.load_tuning(),
            platform,
            settings,
            active: None,
            start_error: None,
            dns_error: None,
        };
        if auto_connect {
            let _ = state.start();
        }
        state
    }

    fn start(&mut self) -> Result<(), String> {
        if self.platform.engine_status().phase == Phase::Running {
            return Ok(());
        }
        // A measurement on an engine that has failed measures nothing.
        self.tuner = None;
        let profile = active_profile(&self.settings, self.tuned);
        if let Err(error) = self.platform.start_engine(&profile) {
            self.start_error = Some(error.clone());
            return Err(error);
        }
        self.start_error = None;
        self.active = Some(profile);
        self.apply_dns(self.settings.dns);
        Ok(())
    }

    /// Restarts the engine with `profile`, unless it was started with that one already.
    fn switch(&mut self, profile: Profile) -> Result<(), String> {
        if self.active == Some(profile) {
            return Ok(());
        }
        self.platform.stop_engine();
        self.active = Some(profile);
        self.start_error = self.platform.start_engine(&profile).err();
        self.start_error.clone().map_or(Ok(()), Err)
    }

    /// Starts the engine if needed, then measures the network. The user's connections keep the
    /// current profile meanwhile, only without reassembly until a candidate needs it: the wider
    /// capture would change what the lighter candidates are measured on.
    fn tune(&mut self) -> Result<(), String> {
        if self.settings.method != Method::Auto {
            return Err("Choose the Automatic method to reconfigure it.".into());
        }
        self.start()?;
        if self.tuner.is_some() {
            return Ok(());
        }
        self.tuning_step = 0;
        self.tuning_result = None;
        let started = self
            .switch(self.measuring_profile(false))
            .and_then(|()| self.platform.start_tuner(self.settings.dns, self.tuned));
        match started {
            Ok(tuner) => {
                self.tuner = Some(tuner);
                Ok(())
            }
            Err(error) => {
                self.finish(Outcome::Failed);
                Err(error)
            }
        }
    }

    fn measuring_profile(&self, tcp_reassembly: bool) -> Profile {
        Profile {
            tcp_reassembly,
            ..active_profile(&self.settings, self.tuned)
        }
    }

    /// Ends the measurement and runs the profile it leaves. Only a profile that was saved
    /// replaces the previous one, so a failed measurement changes nothing.
    fn finish(&mut self, outcome: Outcome) {
        self.tuner = None;
        let running = self.platform.engine_status().phase == Phase::Running;
        let (mut result, selected) = match outcome {
            _ if !running => (TuningResult::Failed, None),
            Outcome::Selected(profile) => (TuningResult::Selected, Some(profile)),
            Outcome::Slow(profile) => (TuningResult::Slow, Some(profile)),
            Outcome::NotBlocked(profile) => (TuningResult::NotBlocked, Some(profile)),
            Outcome::NotFound => (TuningResult::NotFound, None),
            Outcome::Unreachable => (TuningResult::Unreachable, None),
            Outcome::Failed => (TuningResult::Failed, None),
        };
        if let Some(profile) = selected {
            match self.platform.save_tuning(&profile) {
                Ok(()) => self.tuned = Some(profile),
                Err(_) => result = TuningResult::Failed,
            }
        }
        // A failure is kept for the snapshot, like any failed start.
        let _ = self.switch(active_profile(&self.settings, self.tuned));
        self.tuning_result = Some(result);
    }

    /// DNS failure never stops the engine: it is kept for the snapshot.
    fn apply_dns(&mut self, provider: DnsProvider) {
        self.dns_error = if provider == DnsProvider::Off {
            None
        } else {
            self.platform.start_dns(provider).err()
        };
    }

    fn configure(&mut self, next: Settings) -> Result<(), String> {
        next.validate()?;
        self.platform.save(&next)?;
        let mut result = Ok(());
        if self.active.is_some() {
            if next.method != Method::Auto {
                self.tuner = None;
            }
            // A running measurement picks the engine's profile itself when it ends.
            if self.tuner.is_none() {
                result = self.switch(active_profile(&next, self.tuned));
            }
            if next.dns != self.settings.dns {
                self.platform.stop_dns();
                self.apply_dns(next.dns);
            }
        }
        self.settings = next;
        result
    }

    fn snapshot(&self) -> Snapshot {
        let engine = self.platform.engine_status();
        let mut dns = self.platform.dns_status();
        if self.dns_error.is_some() {
            dns.state = DnsState::Faulted;
        }
        let mut phase = engine.phase;
        if self.start_error.is_some() {
            phase = Phase::Faulted;
        }
        let message = self
            .start_error
            .clone()
            .or(engine.message)
            .or_else(|| self.dns_error.clone());
        Snapshot {
            phase,
            uptime_seconds: engine.uptime_seconds,
            captured: engine.captured,
            split: engine.split,
            first_segment: engine.first_segment,
            reassembled: engine.reassembled,
            fake_sent: engine.fake_sent,
            errors: engine.errors,
            pending_flows: engine.pending_flows,
            buffered_bytes: engine.buffered_bytes,
            settings: self.settings.clone(),
            profile: self
                .active
                .unwrap_or_else(|| active_profile(&self.settings, self.tuned)),
            dns,
            tuning: Tuning {
                state: if self.tuner.is_some() {
                    TuningState::Running
                } else if self.tuned.is_some() {
                    TuningState::Ready
                } else {
                    TuningState::Needed
                },
                step: self.tuning_step,
                steps: CANDIDATES.len() as u8,
                result: self.tuning_result,
            },
            driver_ready: engine.driver_ready,
            message,
        }
    }
}
impl<P: Platform> Backend for State<P> {
    fn execute(&mut self, command: Command) -> Response {
        let result = match command {
            Command::Status => Ok(()),
            Command::Start => {
                let stopped = self.platform.engine_status().phase != Phase::Running;
                let started = self.start();
                let first = stopped && self.tuned.is_none() && self.settings.method == Method::Auto;
                if started.is_ok() && first {
                    // The engine runs either way; the snapshot says that measuring failed.
                    let _ = self.tune();
                }
                started
            }
            Command::Tune => self.tune(),
            Command::Stop => {
                self.tuner = None;
                self.platform.stop_dns();
                self.platform.stop_engine();
                self.active = None;
                self.start_error = None;
                self.dns_error = None;
                Ok(())
            }
            Command::Configure(next) => self.configure(next),
        };
        Response {
            version: VERSION,
            snapshot: self.snapshot(),
            error: result.err(),
        }
    }

    fn attend(&mut self) -> Option<Duration> {
        while let Some(event) = self.tuner.as_ref().and_then(Tuner::next) {
            match event {
                Event::Step(step) => self.tuning_step = step,
                Event::Reassemble(on, reply) => {
                    let restarted = self.switch(self.measuring_profile(on)).is_ok();
                    let _ = reply.send(restarted);
                }
                Event::Done(outcome) => self.finish(outcome),
            }
        }
        self.tuner.is_some().then_some(TUNING_TICK)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    struct Fake {
        calls: Arc<Mutex<Vec<&'static str>>>,
        dropped: Arc<AtomicBool>,
        entered: Option<mpsc::SyncSender<()>>,
        release: Option<mpsc::Receiver<()>>,
    }
    impl Backend for Fake {
        fn execute(&mut self, command: Command) -> Response {
            if matches!(command, Command::Start) {
                self.entered.take().unwrap().send(()).unwrap();
                self.release.take().unwrap().recv().unwrap();
            }
            self.calls.lock().unwrap().push(match command {
                Command::Start => "start",
                Command::Stop => "stop",
                _ => "status",
            });
            Response {
                version: VERSION,
                error: None,
                snapshot: Snapshot::default(),
            }
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            self.dropped.store(true, Ordering::Release);
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn blocked_engine_does_not_block_ipc_deadline_and_canceled_commands_are_skipped() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let dropped = Arc::new(AtomicBool::new(false));
        let (entered, entry) = mpsc::sync_channel(1);
        let (release, released) = mpsc::sync_channel(1);
        let fake = Fake {
            calls: calls.clone(),
            dropped: dropped.clone(),
            entered: Some(entered),
            release: Some(released),
        };
        let (controller, ready) = Controller::spawn(move || Ok(fake)).unwrap();
        ready.await.unwrap().unwrap();
        let start = controller.request(Command::Start);
        // This timeout can fire even though the dedicated worker is blocked.
        assert!(tokio::time::timeout(Duration::from_millis(30), start)
            .await
            .is_err());
        entry.try_recv().unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(30), controller.request(Command::Stop))
                .await
                .is_err()
        );
        release.send(()).unwrap();
        controller.request(Command::Status).await.unwrap();
        assert_eq!(*calls.lock().unwrap(), vec!["start", "status"]);
        controller.shutdown().await.unwrap();
        assert!(dropped.load(Ordering::Acquire));
    }

    #[tokio::test]
    async fn shutdown_drops_owner_and_startup_failure_is_reported() {
        let (controller, ready) =
            Controller::spawn::<Fake>(|| Err("invalid settings".into())).unwrap();
        assert_eq!(ready.await.unwrap().unwrap_err(), "invalid settings");
        assert!(controller.request(Command::Status).await.is_err());
        controller.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn queue_is_bounded_and_shutdown_skips_pending_mutations() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let dropped = Arc::new(AtomicBool::new(false));
        let (entered, entry) = mpsc::sync_channel(1);
        let (release, released) = mpsc::sync_channel(1);
        let fake = Fake {
            calls: calls.clone(),
            dropped: dropped.clone(),
            entered: Some(entered),
            release: Some(released),
        };
        let (controller, ready) = Controller::spawn(move || Ok(fake)).unwrap();
        ready.await.unwrap().unwrap();
        let mut receivers = Vec::new();
        let (reply, received) = oneshot::channel();
        receivers.push(received);
        controller
            .sender
            .as_ref()
            .unwrap()
            .try_send(Job {
                command: Command::Start,
                reply,
            })
            .unwrap();
        tokio::task::spawn_blocking(move || entry.recv().unwrap())
            .await
            .unwrap();
        for _ in 0..QUEUE_CAPACITY {
            let (reply, received) = oneshot::channel();
            receivers.push(received);
            controller
                .sender
                .as_ref()
                .unwrap()
                .try_send(Job {
                    command: Command::Stop,
                    reply,
                })
                .unwrap();
        }
        let (reply, _) = oneshot::channel();
        assert!(matches!(
            controller.sender.as_ref().unwrap().try_send(Job {
                command: Command::Start,
                reply
            }),
            Err(mpsc::TrySendError::Full(_))
        ));
        let shutdown = tokio::spawn(controller.shutdown());
        tokio::task::yield_now().await;
        release.send(()).unwrap();
        shutdown.await.unwrap().unwrap();
        assert_eq!(*calls.lock().unwrap(), vec!["start"]);
        assert!(dropped.load(Ordering::Acquire));
    }

    #[derive(Clone, Debug, PartialEq)]
    enum Call {
        StartEngine(Profile),
        StopEngine,
        StartDns(DnsProvider),
        StopDns,
        Save,
        Tune(DnsProvider, Option<Profile>),
        SaveTuning(Profile),
    }
    /// Records calls. start_engine fails with "engine failed" when fail_engine,
    /// start_dns with "dns failed" when fail_dns; engine_status is Running while engine_on.
    /// The network counts as measured, with the default profile, unless `untuned`.
    #[derive(Default)]
    struct FakePlatform {
        calls: Vec<Call>,
        fail_engine: bool,
        fail_dns: bool,
        fail_save: bool,
        engine_on: bool,
        untuned: bool,
        fail_save_tuning: bool,
        /// The running measurement's side of its events.
        tuner: Option<mpsc::Sender<Event>>,
    }

    impl Platform for FakePlatform {
        fn start_engine(&mut self, profile: &Profile) -> Result<(), String> {
            self.calls.push(Call::StartEngine(*profile));
            if self.fail_engine {
                return Err("engine failed".into());
            }
            self.engine_on = true;
            Ok(())
        }
        fn stop_engine(&mut self) {
            self.calls.push(Call::StopEngine);
            self.engine_on = false;
        }
        fn engine_status(&self) -> EngineStatus {
            EngineStatus {
                phase: if self.engine_on {
                    Phase::Running
                } else {
                    Phase::Stopped
                },
                ..EngineStatus::default()
            }
        }
        fn start_dns(&mut self, provider: DnsProvider) -> Result<(), String> {
            self.calls.push(Call::StartDns(provider));
            if self.fail_dns {
                Err("dns failed".into())
            } else {
                Ok(())
            }
        }
        fn stop_dns(&mut self) {
            self.calls.push(Call::StopDns);
        }
        fn dns_status(&self) -> DnsStatus {
            DnsStatus::default()
        }
        fn save(&mut self, _settings: &Settings) -> Result<(), String> {
            self.calls.push(Call::Save);
            if self.fail_save {
                return Err("save failed".into());
            }
            Ok(())
        }
        fn start_tuner(
            &mut self,
            provider: DnsProvider,
            kept: Option<Profile>,
        ) -> Result<Tuner, String> {
            self.calls.push(Call::Tune(provider, kept));
            let (sender, events) = mpsc::channel();
            self.tuner = Some(sender);
            Ok(Tuner::scripted(events))
        }
        fn load_tuning(&mut self) -> Option<Profile> {
            (!self.untuned).then(Profile::default)
        }
        fn save_tuning(&mut self, profile: &Profile) -> Result<(), String> {
            self.calls.push(Call::SaveTuning(*profile));
            if self.fail_save_tuning {
                return Err("save failed".into());
            }
            Ok(())
        }
    }

    fn reverse() -> Profile {
        Profile {
            order: taira_protocol::SplitOrder::Reverse,
            tcp_reassembly: true,
            ..Profile::default()
        }
    }

    #[test]
    fn start_runs_engine_with_active_profile_then_dns() {
        let mut state = State::launch(FakePlatform::default(), Settings::default());
        assert!(state.platform.calls.is_empty());
        let response = state.execute(Command::Start);
        assert_eq!(response.error, None);
        assert_eq!(
            state.platform.calls,
            [
                Call::StartEngine(Profile::default()),
                Call::StartDns(DnsProvider::Cloudflare)
            ]
        );
        assert_eq!(response.snapshot.phase, Phase::Running);
        assert_eq!(response.snapshot.profile, Profile::default());
    }

    #[test]
    fn manual_method_uses_manual_profile_and_dns_off_skips_dns() {
        let settings = Settings {
            method: Method::Manual,
            manual: reverse(),
            dns: DnsProvider::Off,
            ..Settings::default()
        };
        let mut state = State::launch(FakePlatform::default(), settings);
        state.execute(Command::Start);
        assert_eq!(state.platform.calls, [Call::StartEngine(reverse())]);
    }

    #[test]
    fn auto_method_runs_the_measured_profile_not_the_manual_one() {
        assert_ne!(reverse(), Profile::default());
        let settings = Settings {
            method: Method::Auto,
            manual: reverse(),
            ..Settings::default()
        };
        let mut state = State::launch(FakePlatform::default(), settings);
        let response = state.execute(Command::Start);
        assert_eq!(response.error, None);
        assert_eq!(
            state.platform.calls,
            [
                Call::StartEngine(Profile::default()),
                Call::StartDns(DnsProvider::Cloudflare)
            ]
        );
        assert_eq!(response.snapshot.profile, Profile::default());
    }

    #[test]
    fn auto_connect_launch_starts_engine_and_dns() {
        let settings = Settings {
            auto_connect: true,
            ..Settings::default()
        };
        let state = State::launch(FakePlatform::default(), settings);
        assert_eq!(
            state.platform.calls,
            [
                Call::StartEngine(Profile::default()),
                Call::StartDns(DnsProvider::Cloudflare)
            ]
        );
    }

    #[test]
    fn start_while_running_restarts_nothing() {
        let mut state = State::launch(FakePlatform::default(), Settings::default());
        state.execute(Command::Start);
        state.platform.calls.clear();
        state.execute(Command::Start);
        assert!(state.platform.calls.is_empty());
    }

    #[test]
    fn dns_failure_keeps_engine_running_and_reports_dns_fault() {
        let platform = FakePlatform {
            fail_dns: true,
            ..FakePlatform::default()
        };
        let mut state = State::launch(platform, Settings::default());
        let response = state.execute(Command::Start);
        assert_eq!(response.error, None);
        assert_eq!(response.snapshot.phase, Phase::Running);
        assert_eq!(response.snapshot.dns.state, DnsState::Faulted);
        assert_eq!(response.snapshot.message.as_deref(), Some("dns failed"));
    }

    #[test]
    fn configure_while_running_restarts_only_changed_components() {
        let mut state = State::launch(FakePlatform::default(), Settings::default());
        state.execute(Command::Start);
        state.platform.calls.clear();
        let quad9 = Settings {
            dns: DnsProvider::Quad9,
            ..Settings::default()
        };
        state.execute(Command::Configure(quad9.clone()));
        assert_eq!(
            state.platform.calls,
            [
                Call::Save,
                Call::StopDns,
                Call::StartDns(DnsProvider::Quad9)
            ]
        );
        state.platform.calls.clear();
        state.execute(Command::Configure(Settings {
            auto_connect: true,
            ..quad9.clone()
        }));
        assert_eq!(state.platform.calls, [Call::Save]);
        state.platform.calls.clear();
        let manual = Settings {
            auto_connect: true,
            method: Method::Manual,
            manual: reverse(),
            ..quad9
        };
        state.execute(Command::Configure(manual));
        assert_eq!(
            state.platform.calls,
            [Call::Save, Call::StopEngine, Call::StartEngine(reverse())]
        );
    }

    #[test]
    fn configure_while_stopped_only_saves_and_invalid_settings_are_not_saved() {
        let mut state = State::launch(FakePlatform::default(), Settings::default());
        state.execute(Command::Configure(Settings {
            dns: DnsProvider::Google,
            ..Settings::default()
        }));
        assert_eq!(state.platform.calls, [Call::Save]);
        state.platform.calls.clear();
        let invalid = Settings {
            manual: Profile {
                fake_ttl: 0,
                ..Profile::default()
            },
            ..Settings::default()
        };
        assert!(state.execute(Command::Configure(invalid)).error.is_some());
        assert!(state.platform.calls.is_empty());
    }

    #[test]
    fn restart_failure_reports_fault_and_stop_clears_it() {
        let mut state = State::launch(FakePlatform::default(), Settings::default());
        state.execute(Command::Start);
        state.platform.fail_engine = true;
        let manual = Settings {
            method: Method::Manual,
            manual: reverse(),
            ..Settings::default()
        };
        let response = state.execute(Command::Configure(manual));
        assert_eq!(response.error.as_deref(), Some("engine failed"));
        assert_eq!(response.snapshot.phase, Phase::Faulted);
        let response = state.execute(Command::Stop);
        assert_eq!(response.snapshot.phase, Phase::Stopped);
        assert_eq!(response.snapshot.message, None);
    }

    fn failed_restart_state() -> State<FakePlatform> {
        let mut state = State::launch(FakePlatform::default(), Settings::default());
        state.execute(Command::Start);
        state.platform.fail_engine = true;
        state
    }
    fn quad9_reverse() -> Settings {
        Settings {
            method: Method::Manual,
            manual: reverse(),
            dns: DnsProvider::Quad9,
            ..Settings::default()
        }
    }

    #[test]
    fn stop_stops_dns_then_engine() {
        let mut state = State::launch(FakePlatform::default(), Settings::default());
        state.execute(Command::Start);
        state.platform.calls.clear();
        state.execute(Command::Stop);
        assert_eq!(state.platform.calls, [Call::StopDns, Call::StopEngine]);
    }

    #[test]
    fn failed_restart_still_applies_settings_and_dns() {
        let mut state = failed_restart_state();
        state.platform.calls.clear();
        let next = quad9_reverse();
        let response = state.execute(Command::Configure(next.clone()));
        assert_eq!(response.error.as_deref(), Some("engine failed"));
        assert_eq!(
            state.platform.calls,
            [
                Call::Save,
                Call::StopEngine,
                Call::StartEngine(reverse()),
                Call::StopDns,
                Call::StartDns(DnsProvider::Quad9)
            ]
        );
        assert_eq!(response.snapshot.settings, next);
        assert_eq!(response.snapshot.profile, reverse());
    }

    #[test]
    fn successful_start_after_failed_restart_clears_fault() {
        let mut state = failed_restart_state();
        state.execute(Command::Configure(quad9_reverse()));
        state.platform.fail_engine = false;
        let response = state.execute(Command::Start);
        assert_eq!(response.error, None);
        assert_eq!(response.snapshot.phase, Phase::Running);
        assert_eq!(response.snapshot.message, None);
    }

    #[test]
    fn successful_restart_after_failed_restart_clears_fault() {
        let mut state = failed_restart_state();
        state.execute(Command::Configure(quad9_reverse()));
        state.platform.fail_engine = false;
        let response = state.execute(Command::Configure(Settings {
            dns: DnsProvider::Quad9,
            ..Settings::default()
        }));
        assert_eq!(response.error, None);
        assert_eq!(response.snapshot.phase, Phase::Running);
        assert_eq!(response.snapshot.message, None);
    }

    #[test]
    fn save_failure_changes_nothing() {
        let mut state = State::launch(FakePlatform::default(), Settings::default());
        state.execute(Command::Start);
        state.platform.calls.clear();
        state.platform.fail_save = true;
        let response = state.execute(Command::Configure(Settings {
            dns: DnsProvider::Quad9,
            ..Settings::default()
        }));
        assert_eq!(response.error.as_deref(), Some("save failed"));
        assert_eq!(state.platform.calls, [Call::Save]);
        assert_eq!(response.snapshot.settings, Settings::default());
    }

    fn untuned() -> FakePlatform {
        FakePlatform {
            untuned: true,
            ..FakePlatform::default()
        }
    }
    /// An engine whose first start is measuring, with the calls so far cleared.
    fn measuring(platform: FakePlatform) -> State<FakePlatform> {
        let mut state = State::launch(platform, Settings::default());
        let response = state.execute(Command::Start);
        assert_eq!(response.error, None);
        assert_eq!(response.snapshot.tuning.state, TuningState::Running);
        state.platform.calls.clear();
        state
    }
    fn report(state: &mut State<FakePlatform>, event: Event) -> Snapshot {
        state.platform.tuner.as_ref().unwrap().send(event).unwrap();
        state.attend();
        state.execute(Command::Status).snapshot
    }

    #[test]
    fn the_first_start_measures_and_later_starts_use_the_result() {
        let mut state = State::launch(untuned(), Settings::default());
        assert!(state.attend().is_none());
        let snapshot = state.execute(Command::Start).snapshot;
        assert_eq!(
            state.platform.calls,
            [
                Call::StartEngine(Profile::default()),
                Call::StartDns(DnsProvider::Cloudflare),
                Call::Tune(DnsProvider::Cloudflare, None)
            ]
        );
        assert_eq!(snapshot.phase, Phase::Running);
        assert_eq!(snapshot.tuning.state, TuningState::Running);
        assert_eq!(state.attend(), Some(TUNING_TICK));
        assert_eq!(report(&mut state, Event::Step(3)).tuning.step, 3);

        state.platform.calls.clear();
        let chosen = CANDIDATES[2];
        let snapshot = report(&mut state, Event::Done(Outcome::Selected(chosen)));
        assert_eq!(
            state.platform.calls,
            [
                Call::SaveTuning(chosen),
                Call::StopEngine,
                Call::StartEngine(chosen)
            ]
        );
        assert_eq!(snapshot.profile, chosen);
        assert_eq!(snapshot.tuning.state, TuningState::Ready);
        assert_eq!(snapshot.tuning.result, Some(TuningResult::Selected));
        assert!(state.attend().is_none());

        state.execute(Command::Stop);
        state.platform.calls.clear();
        state.execute(Command::Start);
        assert_eq!(
            state.platform.calls,
            [
                Call::StartEngine(chosen),
                Call::StartDns(DnsProvider::Cloudflare)
            ]
        );
    }

    #[test]
    fn starting_with_windows_or_with_a_manual_profile_does_not_measure() {
        let settings = Settings {
            auto_connect: true,
            ..Settings::default()
        };
        let mut state = State::launch(untuned(), settings);
        let snapshot = state.execute(Command::Start).snapshot;
        assert_eq!(snapshot.phase, Phase::Running);
        assert_eq!(snapshot.tuning.state, TuningState::Needed);

        let settings = Settings {
            method: Method::Manual,
            ..Settings::default()
        };
        let mut state = State::launch(untuned(), settings);
        let snapshot = state.execute(Command::Start).snapshot;
        assert_eq!(snapshot.tuning.state, TuningState::Needed);
        assert!(state.execute(Command::Tune).error.is_some());
        assert!(state.platform.tuner.is_none());
    }

    #[test]
    fn tune_measures_again_from_a_stopped_or_a_running_engine() {
        let mut state = State::launch(FakePlatform::default(), Settings::default());
        let snapshot = state.execute(Command::Tune).snapshot;
        assert_eq!(snapshot.phase, Phase::Running);
        assert_eq!(snapshot.tuning.state, TuningState::Running);
        // A second request does not start over.
        state.platform.calls.clear();
        assert_eq!(state.execute(Command::Tune).error, None);
        assert!(state.platform.calls.is_empty());
        report(&mut state, Event::Done(Outcome::Selected(CANDIDATES[4])));

        // The light candidates are measured without the wider capture of the current profile.
        state.platform.calls.clear();
        state.execute(Command::Tune);
        let light = Profile {
            tcp_reassembly: false,
            ..CANDIDATES[4]
        };
        assert_eq!(
            state.platform.calls,
            [
                Call::StopEngine,
                Call::StartEngine(light),
                Call::Tune(DnsProvider::Cloudflare, Some(CANDIDATES[4]))
            ]
        );
    }

    #[test]
    fn reassembly_is_switched_on_for_the_candidates_that_need_it() {
        let mut state = measuring(untuned());
        let (reply, mut answer) = oneshot::channel();
        report(&mut state, Event::Reassemble(true, reply));
        assert_eq!(answer.try_recv(), Ok(true));
        let wide = Profile {
            tcp_reassembly: true,
            ..Profile::default()
        };
        assert_eq!(
            state.platform.calls,
            [Call::StopEngine, Call::StartEngine(wide)]
        );
        // Nothing worked: back to the narrow capture, and still not measured.
        let snapshot = report(&mut state, Event::Done(Outcome::NotFound));
        assert_eq!(snapshot.profile, Profile::default());
        assert_eq!(snapshot.tuning.state, TuningState::Needed);
        assert_eq!(snapshot.tuning.result, Some(TuningResult::NotFound));
    }

    #[test]
    fn an_unsuccessful_measurement_keeps_the_previous_profile() {
        let mut state = measuring(untuned());
        report(&mut state, Event::Done(Outcome::Selected(CANDIDATES[3])));
        for (outcome, result) in [
            (Outcome::Unreachable, TuningResult::Unreachable),
            (Outcome::NotFound, TuningResult::NotFound),
            (Outcome::Failed, TuningResult::Failed),
        ] {
            state.execute(Command::Tune);
            let snapshot = report(&mut state, Event::Done(outcome));
            assert_eq!(snapshot.tuning.result, Some(result));
            assert_eq!(snapshot.tuning.state, TuningState::Ready);
            assert_eq!(snapshot.profile, CANDIDATES[3]);
        }
    }

    /// On an open network too, the engine runs what was measured, not what ran before.
    #[test]
    fn an_open_network_uses_the_profile_that_was_measured() {
        let mut state = measuring(untuned());
        report(&mut state, Event::Done(Outcome::Selected(CANDIDATES[3])));
        state.platform.calls.clear();
        state.execute(Command::Tune);
        assert!(state
            .platform
            .calls
            .contains(&Call::Tune(DnsProvider::Cloudflare, Some(CANDIDATES[3]))));
        let snapshot = report(&mut state, Event::Done(Outcome::NotBlocked(CANDIDATES[1])));
        assert_eq!(snapshot.tuning.result, Some(TuningResult::NotBlocked));
        assert_eq!(snapshot.profile, CANDIDATES[1]);
    }

    #[test]
    fn a_result_that_cannot_be_saved_is_not_used() {
        let mut state = measuring(FakePlatform {
            fail_save_tuning: true,
            ..untuned()
        });
        let snapshot = report(&mut state, Event::Done(Outcome::Selected(CANDIDATES[2])));
        assert_eq!(snapshot.tuning.result, Some(TuningResult::Failed));
        assert_eq!(snapshot.profile, Profile::default());
    }

    #[test]
    fn a_result_from_an_engine_that_failed_is_discarded() {
        let mut state = measuring(untuned());
        state.platform.engine_on = false;
        let snapshot = report(&mut state, Event::Done(Outcome::Selected(CANDIDATES[2])));
        assert_eq!(snapshot.tuning.result, Some(TuningResult::Failed));
        assert_eq!(snapshot.tuning.state, TuningState::Needed);
        assert!(state.platform.calls.is_empty());
    }

    #[test]
    fn stopping_or_choosing_manual_cancels_the_measurement() {
        let mut state = measuring(untuned());
        let snapshot = state.execute(Command::Stop).snapshot;
        assert_eq!(snapshot.phase, Phase::Stopped);
        assert_eq!(snapshot.tuning.state, TuningState::Needed);
        assert_eq!(snapshot.tuning.result, None);

        let mut state = measuring(untuned());
        let snapshot = state
            .execute(Command::Configure(Settings {
                method: Method::Manual,
                manual: reverse(),
                ..Settings::default()
            }))
            .snapshot;
        assert_eq!(snapshot.profile, reverse());
        assert_eq!(snapshot.tuning.state, TuningState::Needed);
        assert!(state.attend().is_none());
    }

    #[test]
    fn other_settings_do_not_disturb_the_measurement() {
        let mut state = measuring(untuned());
        let (reply, _answer) = oneshot::channel();
        report(&mut state, Event::Reassemble(true, reply));
        state.platform.calls.clear();
        let snapshot = state
            .execute(Command::Configure(Settings {
                auto_connect: true,
                dns: DnsProvider::Quad9,
                ..Settings::default()
            }))
            .snapshot;
        assert_eq!(snapshot.tuning.state, TuningState::Running);
        assert_eq!(
            state.platform.calls,
            [
                Call::Save,
                Call::StopDns,
                Call::StartDns(DnsProvider::Quad9)
            ]
        );
    }

    /// The window may be closed: a measurement ends without any further command.
    #[tokio::test]
    async fn the_control_thread_applies_a_result_on_its_own() {
        let (sender, events) = mpsc::channel();
        let applied = Arc::new(AtomicBool::new(false));
        struct Measuring(State<FakePlatform>, Arc<AtomicBool>);
        impl Backend for Measuring {
            fn execute(&mut self, command: Command) -> Response {
                self.0.execute(command)
            }
            fn attend(&mut self) -> Option<Duration> {
                let wait = self.0.attend();
                self.1.store(self.0.tuned.is_some(), Ordering::Release);
                wait
            }
        }
        let seen = applied.clone();
        let (controller, ready) = Controller::spawn(move || {
            let mut state = measuring(untuned());
            state.tuner = Some(Tuner::scripted(events));
            Ok(Measuring(state, seen))
        })
        .unwrap();
        ready.await.unwrap().unwrap();
        assert!(!applied.load(Ordering::Acquire));
        sender
            .send(Event::Done(Outcome::Selected(CANDIDATES[1])))
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !applied.load(Ordering::Acquire) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        controller.shutdown().await.unwrap();
    }
}
