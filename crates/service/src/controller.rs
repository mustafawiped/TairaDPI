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
use taira_engine::windivert::Engine;
use taira_protocol::{Command, Phase, Response, Settings, VERSION};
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
            let mut engine = Engine::new(directory);
            let start_error = if settings.auto_connect {
                engine.start(&settings).err()
            } else {
                None
            };
            Ok(State {
                engine,
                settings,
                start_error,
            })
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

struct State {
    engine: Engine,
    settings: Settings,
    start_error: Option<String>,
}
impl Backend for State {
    fn execute(&mut self, command: Command) -> Response {
        let result = match command {
            Command::Status => Ok(()),
            Command::Start => {
                let result = self.engine.start(&self.settings);
                self.start_error = result.as_ref().err().cloned();
                result
            }
            Command::Stop => {
                self.engine.stop();
                self.start_error = None;
                Ok(())
            }
            Command::Configure(next) => {
                if let Err(error) = next.validate() {
                    Err(error)
                } else if self.engine.snapshot(self.settings.clone()).phase == Phase::Running
                    && !next.same_packet_policy(&self.settings)
                {
                    Err("Profili değiştirmeden önce DPI motorunu durdurun.".into())
                } else {
                    super::save_settings(&next).map(|()| self.settings = next)
                }
            }
        };
        let mut snapshot = self.engine.snapshot(self.settings.clone());
        if let Some(message) = &self.start_error {
            snapshot.phase = Phase::Faulted;
            snapshot.message = Some(message.clone());
        }
        Response {
            version: VERSION,
            snapshot,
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
                snapshot: taira_protocol::Snapshot {
                    phase: Phase::Stopped,
                    captured: 0,
                    split: 0,
                    errors: 0,
                    fake_sent: 0,
                    reassembled: 0,
                    reassembly_bypassed: 0,
                    pending_flows: 0,
                    buffered_bytes: 0,
                    uptime_seconds: 0,
                    settings: Settings::default(),
                    driver_ready: false,
                    message: None,
                },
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
}
