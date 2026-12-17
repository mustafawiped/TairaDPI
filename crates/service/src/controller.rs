//! One bounded, serial owner of the engine. Blocking driver/registry operations
//! never run on the Tokio thread that handles IPC deadlines and SCM shutdown.
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread::{self, JoinHandle},
};
use taira_engine::{Engine, EngineStatus};
use taira_protocol::{
    Command, DnsProvider, DnsState, DnsStatus, Method, Phase, Profile, Response, Settings,
    Snapshot, VERSION,
};
use tokio::sync::oneshot;

const QUEUE_CAPACITY: usize = 4;
struct Job {
    command: Command,
    reply: oneshot::Sender<Response>,
}
trait Backend: Send + 'static {
    fn execute(&mut self, command: Command) -> Response;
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
            Ok(State::launch(System::new(directory), settings))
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
                    match receiver.recv() {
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
            .map_err(|_| "Kontrol iş parçacığı başlatılamadı.")?;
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
            return Err("Hizmet durduruluyor.".into());
        }
        let (reply, received) = oneshot::channel();
        self.sender
            .as_ref()
            .ok_or("Hizmet durduruluyor.")?
            .try_send(Job { command, reply })
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => {
                    "Kontrol kuyruğu dolu. Durumu yenileyip tekrar deneyin."
                }
                mpsc::TrySendError::Disconnected(_) => "Kontrol iş parçacığı kapandı.",
            })?;
        received
            .await
            .map_err(|_| "Kontrol işlemi tamamlanamadı.".into())
    }

    pub(super) async fn shutdown(mut self) -> Result<(), String> {
        self.stopping.store(true, Ordering::Release);
        // Closing the sole sender wakes an idle worker immediately: no idle polling.
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            tokio::task::spawn_blocking(move || worker.join())
                .await
                .map_err(|_| "Hizmet kapatma görevi tamamlanamadı.")?
                .map_err(|_| "Kontrol iş parçacığı beklenmedik biçimde kapandı.")?;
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
}

/// The packet profile a setting selects. Automatic selection plugs in here later.
pub(crate) fn active_profile(settings: &Settings) -> Profile {
    match settings.method {
        Method::Auto => Profile::default(),
        Method::Manual => settings.manual,
    }
}

/// The real platform: the packet engine plus the DNS guard (WinDivert on Windows, NFQUEUE
/// on Linux). Both block on the driver, so they only run on the control thread.
struct System {
    // Declared first so it drops first: DNS stops before the engine.
    dns: Option<taira_dns::Guard>,
    engine: Engine,
    directory: PathBuf,
}
impl System {
    fn new(directory: PathBuf) -> Self {
        Self {
            dns: None,
            engine: Engine::new(directory.clone()),
            directory,
        }
    }
}
impl Drop for System {
    fn drop(&mut self) {
        // DNS first; the engine field drops (and stops itself) right after this.
        self.stop_dns();
    }
}
impl Platform for System {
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
}

struct State<P: Platform> {
    platform: P,
    settings: Settings,
    active: Option<Profile>,
    start_error: Option<String>,
    dns_error: Option<String>,
}
impl<P: Platform> State<P> {
    fn launch(platform: P, settings: Settings) -> Self {
        let auto_connect = settings.auto_connect;
        let mut state = Self {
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
        let profile = active_profile(&self.settings);
        if let Err(error) = self.platform.start_engine(&profile) {
            self.start_error = Some(error.clone());
            return Err(error);
        }
        self.start_error = None;
        self.active = Some(profile);
        self.apply_dns(self.settings.dns);
        Ok(())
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
        if let Some(active) = self.active {
            let profile = active_profile(&next);
            if profile != active {
                self.platform.stop_engine();
                self.active = Some(profile);
                match self.platform.start_engine(&profile) {
                    Ok(()) => self.start_error = None,
                    Err(error) => {
                        self.start_error = Some(error.clone());
                        result = Err(error);
                    }
                }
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
                .unwrap_or_else(|| active_profile(&self.settings)),
            dns,
            driver_ready: engine.driver_ready,
            message,
        }
    }
}
impl<P: Platform> Backend for State<P> {
    fn execute(&mut self, command: Command) -> Response {
        let result = match command {
            Command::Status => Ok(()),
            Command::Start => self.start(),
            Command::Stop => {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Mutex, time::Duration};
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
    }
    /// Records calls. start_engine fails with "engine failed" when fail_engine,
    /// start_dns with "dns failed" when fail_dns; engine_status is Running while engine_on.
    #[derive(Default)]
    struct FakePlatform {
        calls: Vec<Call>,
        fail_engine: bool,
        fail_dns: bool,
        fail_save: bool,
        engine_on: bool,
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
    fn auto_method_runs_the_default_profile_not_the_manual_one() {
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
}
