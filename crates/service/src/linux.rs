//! Linux daemon: the same controller as the Windows service, run by systemd as root and
//! reached through a Unix socket that only root and the installing user may use.
use std::{
    fs,
    io::{ErrorKind, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use taira_protocol::{
    parse_stored_settings, read_frame, write_frame, Command, Request, Settings, MAX_FRAME,
    SOCKET_PATH, VERSION,
};
use tokio::{
    io::AsyncReadExt,
    net::{UnixListener, UnixStream},
    signal::unix::{signal, SignalKind},
    sync::watch,
};

#[path = "controller.rs"]
mod controller;
use controller::Controller;

const SETTINGS_DIRECTORY: &str = "/etc/tairadpi";
const SETTINGS_FILE: &str = "/etc/tairadpi/settings.json";
/// The settings a fresh Windows install writes, so both platforms start the same way.
const DEFAULT_SETTINGS: &str = r#"{"autoConnect":false,"method":"auto","manual":{"splitAt":"record2","order":"normal","fakeMode":"off","fakeTtl":3,"tcpReassembly":false},"dns":"cloudflare"}"#;

pub fn run() -> Result<(), String> {
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } != 0 {
        return Err("Hizmet root olarak çalışmalı (systemctl start tairadpi).".into());
    }
    let owner = owner_uid(std::env::args())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let (stop, receiver) = watch::channel(false);
        let mut terminate = signal(SignalKind::terminate()).map_err(|e| e.to_string())?;
        let mut interrupt = signal(SignalKind::interrupt()).map_err(|e| e.to_string())?;
        tokio::spawn(async move {
            tokio::select! { _ = terminate.recv() => {}, _ = interrupt.recv() => {} }
            let _ = stop.send(true);
        });
        serve(Path::new(SOCKET_PATH), owner, receiver).await
    })
}

fn owner_uid(mut args: impl Iterator<Item = String>) -> Result<u32, String> {
    let value = args
        .find_map(|arg| arg.strip_prefix("--owner-uid=").map(str::to_owned))
        .ok_or("Hizmet sahibi kullanıcı (--owner-uid) eksik.")?;
    // Root never needs the grant, and the desktop app refuses to run as root.
    match value.parse::<u32>() {
        Ok(uid) if uid != 0 && (value.len() == 1 || !value.starts_with('0')) => Ok(uid),
        _ => Err("Geçersiz hizmet sahibi kullanıcı.".into()),
    }
}

fn read_settings() -> Result<Settings, String> {
    read_settings_from(Path::new(SETTINGS_FILE))
}

fn save_settings(settings: &Settings) -> Result<(), String> {
    save_settings_to(Path::new(SETTINGS_FILE), settings)
}

fn read_settings_from(path: &Path) -> Result<Settings, String> {
    let text = match fs::read(path) {
        Ok(bytes) if bytes.len() > MAX_FRAME => {
            return Err("Hizmet ayarları boyut sınırını aşıyor.".into())
        }
        Ok(bytes) => String::from_utf8(bytes).map_err(|_| "Hizmet ayarları geçersiz.")?,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let (settings, _) = parse_stored_settings(DEFAULT_SETTINGS)?;
            save_settings_to(path, &settings)?;
            return Ok(settings);
        }
        Err(_) => return Err("Hizmet ayarları okunamadı.".into()),
    };
    let (settings, migrated) = parse_stored_settings(&text)?;
    if migrated {
        // Best effort, as on Windows: a failed write-back is migrated again next time.
        let _ = save_settings_to(path, &settings);
    }
    Ok(settings)
}

fn save_settings_to(path: &Path, settings: &Settings) -> Result<(), String> {
    settings.validate()?;
    let value = serde_json::to_vec(settings).map_err(|_| "Ayarlar kodlanamadı.")?;
    let directory = path.parent().ok_or("Ayar dizini bulunamadı.")?;
    if path == Path::new(SETTINGS_FILE) {
        fs::create_dir_all(SETTINGS_DIRECTORY).map_err(|_| "Ayar dizini oluşturulamadı.")?;
    }
    // Write a temporary file and rename it over the old one, so a crash or power loss
    // leaves either the old settings or the new ones, never half a file.
    let temporary = directory.join(".settings.json.tmp");
    let _ = fs::remove_file(&temporary);
    let written = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&temporary)?;
        file.write_all(&value)?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        fs::File::open(directory)?.sync_all()
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
        return Err("Ayarlar kaydedilemedi.".into());
    }
    Ok(())
}

/// Binds the control socket. Only root and `owner` can connect: the socket belongs to the
/// owner with mode 0600, and every connection's peer is checked again.
fn bind(path: &Path, owner: u32) -> Result<UnixListener, String> {
    let directory = path.parent().ok_or("IPC dizini bulunamadı.")?;
    match fs::symlink_metadata(directory) {
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs::DirBuilder::new()
                .mode(0o755)
                .create(directory)
                .map_err(|_| "IPC dizini oluşturulamadı.")?;
            // Clients must reach the socket inside, whatever the umask was.
            fs::set_permissions(directory, fs::Permissions::from_mode(0o755))
                .map_err(|_| "IPC dizini oluşturulamadı.")?;
        }
        Err(_) => return Err("IPC dizini okunamadı.".into()),
    }
    let info = fs::symlink_metadata(directory).map_err(|_| "IPC dizini okunamadı.")?;
    // SAFETY: geteuid has no preconditions.
    let me = unsafe { libc::geteuid() };
    if !info.is_dir() || info.uid() != me || info.mode() & 0o022 != 0 {
        return Err("IPC dizini güvenli değil (sahibi root olmalı, başkası yazamamalı).".into());
    }
    match fs::symlink_metadata(path) {
        Ok(_) => {
            // A previous run that died leaves its socket behind. A live one still answers.
            if std::os::unix::net::UnixStream::connect(path).is_ok() {
                return Err("TairaDPI hizmeti zaten çalışıyor.".into());
            }
            fs::remove_file(path).map_err(|_| "Eski IPC soketi kaldırılamadı.")?;
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(_) => return Err("IPC soketi okunamadı.".into()),
    }
    // The socket is created 0600 and only then handed to the owner, so no other user can
    // connect in between.
    // SAFETY: umask has no preconditions; the old mask is restored right after.
    let previous = unsafe { libc::umask(0o177) };
    let listener = UnixListener::bind(path);
    // SAFETY: as above.
    unsafe { libc::umask(previous) };
    let listener = listener.map_err(|_| "IPC soketi açılamadı.")?;
    let name = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
        .map_err(|_| "IPC soketi açılamadı.")?;
    // SAFETY: name is a valid C string; lchown does not follow links. The group stays.
    if unsafe { libc::lchown(name.as_ptr(), owner, libc::gid_t::MAX) } != 0 {
        let _ = fs::remove_file(path);
        return Err("IPC soketinin sahibi ayarlanamadı.".into());
    }
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|_| "IPC soketinin izinleri ayarlanamadı.")?;
    Ok(listener)
}

fn allowed(stream: &UnixStream, owner: u32) -> bool {
    stream
        .peer_cred()
        .is_ok_and(|peer| peer.uid() == 0 || peer.uid() == owner)
}

async fn serve(path: &Path, owner: u32, mut stop: watch::Receiver<bool>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let directory: PathBuf = exe
        .parent()
        .ok_or("Hizmet dizini bulunamadı.")?
        .to_path_buf();
    // Do not start interception until our control socket is secured.
    let listener = bind(path, owner)?;
    // A run that was killed (kill -9, power loss) leaves its firewall rules. They let traffic
    // through without a listener, but the next run removes them before anything else.
    clear_rules();
    let (controller, initialized) = match Controller::launch(directory) {
        Ok(launched) => launched,
        Err(error) => {
            let _ = fs::remove_file(path);
            return Err(error);
        }
    };
    let outcome = async {
        let mut initialized = initialized;
        tokio::select! {
            biased;
            _ = stop.changed() => return Ok(()),
            result = &mut initialized => {
                result.map_err(|_| "Kontrol iş parçacığı başlatılamadı.")??;
            }
        }
        loop {
            if *stop.borrow() {
                break;
            }
            let mut stream = tokio::select! {
                biased;
                _ = stop.changed() => break,
                accepted = listener.accept() => match accepted {
                    Ok((stream, _)) => stream,
                    // A client that hangs up before accept is its own problem.
                    Err(_) => continue,
                },
            };
            if !allowed(&stream, owner) {
                continue;
            }
            let transaction = async {
                let frame = read_frame(&mut stream).await.map_err(|_| ())?;
                let request: Request = serde_json::from_slice(&frame).map_err(|_| ())?;
                let incompatible = request.version != VERSION;
                let command = if incompatible {
                    Command::Status
                } else {
                    request.command
                };
                let mut response = controller.request(command).await.map_err(|_| ())?;
                if incompatible {
                    response.error = Some("Hizmet ve arayüz sürümleri uyumsuz.".into());
                }
                let bytes = serde_json::to_vec(&response).map_err(|_| ())?;
                write_frame(&mut stream, &bytes).await.map_err(|_| ())?;
                // The client acknowledges receipt, as on Windows.
                if stream.read_u8().await.map_err(|_| ())? != 1 {
                    return Err(());
                }
                Ok::<(), ()>(())
            };
            tokio::select! {
                biased;
                _ = stop.changed() => {},
                _ = tokio::time::timeout(Duration::from_secs(3), transaction) => {},
            }
        }
        Ok(())
    }
    .await;
    drop(listener);
    let _ = fs::remove_file(path);
    let shutdown = controller.shutdown().await;
    clear_rules();
    outcome.and(shutdown)
}

fn clear_rules() {
    use taira_engine::linux::rules::{Kind, Rules};
    Rules::clear(Kind::Engine { reassembly: false });
    Rules::clear(Kind::Dns);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("tairadpi-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn owner_uid_must_be_an_ordinary_user() {
        let parse = |arg: &str| owner_uid(["tairadpi-service".into(), arg.to_string()].into_iter());
        assert_eq!(parse("--owner-uid=1000"), Ok(1000));
        assert_eq!(parse("--owner-uid=7"), Ok(7));
        for bad in [
            "--owner-uid=0",
            "--owner-uid=",
            "--owner-uid=-1",
            "--owner-uid=01000",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse("--owner-uid=99999999999").is_err());
        assert!(owner_uid(["x".to_string()].into_iter()).is_err());
    }

    #[test]
    fn missing_settings_become_the_windows_defaults_and_are_written() {
        let directory = scratch("defaults");
        let file = directory.join("settings.json");
        let settings = read_settings_from(&file).unwrap();
        let (expected, _) = parse_stored_settings(DEFAULT_SETTINGS).unwrap();
        assert_eq!(settings, expected);
        let stored = fs::read_to_string(&file).unwrap();
        assert_eq!(parse_stored_settings(&stored).unwrap().0, expected);
        assert!(!directory.join(".settings.json.tmp").exists());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn settings_round_trip_and_v2_files_are_migrated() {
        let directory = scratch("migrate");
        let file = directory.join("settings.json");
        fs::write(&file, r#"{"autoConnect":true,"strategy":"sni_split"}"#).unwrap();
        let settings = read_settings_from(&file).unwrap();
        assert!(settings.auto_connect);
        // The migrated form was written back.
        let (again, migrated) = parse_stored_settings(&fs::read_to_string(&file).unwrap()).unwrap();
        assert!(!migrated);
        assert_eq!(again, settings);

        let mut changed = settings.clone();
        changed.auto_connect = false;
        save_settings_to(&file, &changed).unwrap();
        assert_eq!(read_settings_from(&file).unwrap(), changed);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn broken_or_oversized_settings_are_refused() {
        let directory = scratch("broken");
        let file = directory.join("settings.json");
        fs::write(&file, r#"{"autoConnect":true,"dllPath":"x"}"#).unwrap();
        assert!(read_settings_from(&file).is_err());
        fs::write(&file, vec![b' '; MAX_FRAME + 1]).unwrap();
        assert!(read_settings_from(&file).is_err());
        fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn socket_is_private_and_refuses_a_second_server() {
        // Only root can hand the socket to another uid; this test runs as the caller.
        // SAFETY: geteuid has no preconditions.
        let me = unsafe { libc::geteuid() };
        let directory = scratch("socket");
        let path = directory.join("run").join("control.sock");
        let owner = if me == 0 { 4242 } else { me };
        let listener = bind(&path, owner).unwrap();
        let info = fs::symlink_metadata(&path).unwrap();
        assert_eq!(info.mode() & 0o777, 0o600);
        assert_eq!(info.uid(), owner);
        assert_eq!(
            fs::metadata(path.parent().unwrap()).unwrap().mode() & 0o777,
            0o755
        );
        // A live server keeps its socket.
        let second = bind(&path, owner);
        assert!(second.is_err());
        drop(listener);
        // A dead server's socket is replaced.
        let listener = bind(&path, owner).unwrap();
        let client = UnixStream::connect(&path).await.unwrap();
        let (server, _) = listener.accept().await.unwrap();
        assert!(allowed(&server, me));
        assert_eq!(me == 0, allowed(&server, if me == 1 { 2 } else { 1 }));
        drop(client);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_writable_socket_directory_is_refused() {
        let directory = scratch("unsafe");
        let run = directory.join("run");
        fs::create_dir(&run).unwrap();
        fs::set_permissions(&run, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(bind(&run.join("control.sock"), 1000).is_err());
        fs::remove_dir_all(directory).unwrap();
    }
}
