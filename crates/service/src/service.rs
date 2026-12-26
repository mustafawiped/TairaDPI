use std::{ffi::OsString, os::windows::ffi::OsStrExt, time::Duration};
use taira_protocol::{
    parse_stored_settings, read_frame, write_frame, Command, Profile, Request, Settings, MAX_FRAME,
    PIPE_CLIENT_ACCESS, PIPE_NAME, SERVICE_NAME, VERSION,
};
use tokio::io::AsyncReadExt;
use tokio::{
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
    sync::watch,
};
use windows_service::{
    define_windows_service,
    service::{
        ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
        ServiceType,
    },
    service_control_handler::{self, ServiceControlHandlerResult},
    service_dispatcher,
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::{
        Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, SECURITY_ATTRIBUTES,
    },
};
use winreg::{
    enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE},
    RegKey,
};

const REGISTRY: &str = r"SYSTEM\CurrentControlSet\Services\TairaDPI\Parameters";
#[path = "controller.rs"]
mod controller;
use controller::Controller;
#[path = "probe.rs"]
mod probe;
#[path = "tuner.rs"]
mod tuner;
define_windows_service!(service_main, run_service);

pub fn dispatch() -> Result<(), String> {
    service_dispatcher::start(SERVICE_NAME, service_main).map_err(|e| e.to_string())
}

fn status(state: ServiceState) -> ServiceStatus {
    ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: if state == ServiceState::Running {
            ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
        } else {
            ServiceControlAccept::empty()
        },
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: if matches!(
            state,
            ServiceState::StartPending | ServiceState::StopPending
        ) {
            Duration::from_secs(5)
        } else {
            Duration::ZERO
        },
        process_id: None,
    }
}

fn run_service(_: Vec<OsString>) {
    let (stop, receiver) = watch::channel(false);
    let Ok(handle) =
        service_control_handler::register(SERVICE_NAME, move |control| match control {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                let _ = stop.send(true);
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        })
    else {
        return;
    };
    let _ = handle.set_service_status(status(ServiceState::StartPending));
    let outcome = (|| -> Result<(), String> {
        let sid = std::env::args()
            .find_map(|arg| arg.strip_prefix("--owner-sid=").map(str::to_owned))
            .ok_or("The SID of the service owner is missing.")?;
        if !valid_sid(&sid) {
            return Err("The SID of the service owner is invalid.".into());
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        runtime.block_on(serve(
            &sid,
            receiver,
            || {
                handle
                    .set_service_status(status(ServiceState::Running))
                    .map_err(|e| e.to_string())
            },
            |state, checkpoint| {
                let mut pending = status(state);
                pending.checkpoint = checkpoint;
                let _ = handle.set_service_status(pending);
            },
        ))
    })();
    let mut stopped = status(ServiceState::Stopped);
    if outcome.is_err() {
        stopped.exit_code = ServiceExitCode::ServiceSpecific(1);
    }
    let _ = handle.set_service_status(stopped);
}

fn valid_sid(sid: &str) -> bool {
    // Only an ordinary user/account SID; disallow SDDL metacharacters and broad aliases.
    if sid.len() > 68 {
        return false;
    }
    let Some(rest) = sid.strip_prefix("S-1-5-21-") else {
        return false;
    };
    let parts: Vec<_> = rest.split('-').collect();
    parts.len() == 4
        && parts.iter().all(|part| {
            !part.is_empty()
                && (part.len() == 1 || !part.starts_with('0'))
                && part.bytes().all(|b| b.is_ascii_digit())
                && part.parse::<u32>().is_ok()
        })
}

fn read_settings() -> Result<Settings, String> {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(REGISTRY, KEY_READ)
        .map_err(|_| "The service settings could not be read.")?;
    let value: String = key
        .get_value("Settings")
        .map_err(|_| "The service settings are missing.")?;
    if value.len() > MAX_FRAME {
        return Err("The service settings exceed the size limit.".into());
    }
    let (settings, migrated) = parse_stored_settings(&value)?;
    if migrated {
        // Best effort: a failed write-back leaves the v2 value to be migrated again next time.
        let _ = save_settings(&settings);
    }
    Ok(settings)
}

fn save_settings(settings: &Settings) -> Result<(), String> {
    settings.validate()?;
    let value =
        serde_json::to_string(settings).map_err(|_| "The settings could not be encoded.")?;
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(REGISTRY, KEY_SET_VALUE)
        .map_err(|_| "The service settings could not be written.")?;
    // A single registry value update commits both settings together.
    key.set_value("Settings", &value)
        .map_err(|_| "The settings could not be saved.".into())
}

/// The profile the last measurement selected. A missing or damaged value means none did.
fn read_tuning() -> Option<Profile> {
    let value: String = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(REGISTRY, KEY_READ)
        .ok()?
        .get_value("Tuning")
        .ok()?;
    parse_tuning(&value)
}

fn parse_tuning(value: &str) -> Option<Profile> {
    if value.len() > MAX_FRAME {
        return None;
    }
    serde_json::from_str::<Profile>(value)
        .ok()
        .filter(|profile| profile.validate().is_ok())
}

fn save_tuning(profile: &Profile) -> Result<(), String> {
    const FAILED: &str = "The tuning result could not be saved.";
    let value = serde_json::to_string(profile).map_err(|_| FAILED)?;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(REGISTRY, KEY_SET_VALUE)
        .map_err(|_| FAILED)?
        .set_value("Tuning", &value)
        .map_err(|_| FAILED.into())
}

fn create_pipe(sid: &str, name: &str, first_instance: bool) -> Result<NamedPipeServer, String> {
    // Protected DACL grants only LocalSystem and the installing user read/write access.
    pipe_with_security(
        &format!("D:P(A;;GA;;;SY)(A;;0x{PIPE_CLIENT_ACCESS:08x};;;{sid})"),
        name,
        first_instance,
    )
}

fn pipe_with_security(
    sddl: &str,
    name: &str,
    first_instance: bool,
) -> Result<NamedPipeServer, String> {
    let sddl: Vec<u16> = OsString::from(sddl).encode_wide().chain(Some(0)).collect();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: terminated SDDL input and writable descriptor output; LocalFree below releases it.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err("The IPC access list could not be created.".into());
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    // First creation reserves the name. Replacement is created before dropping
    // the old instance, so another process can never claim an unowned pipe name.
    let pipe_result = unsafe {
        ServerOptions::new()
            .first_pipe_instance(first_instance)
            .reject_remote_clients(true)
            .max_instances(2)
            .in_buffer_size(4096)
            .out_buffer_size(4096)
            .create_with_security_attributes_raw(
                name,
                (&attributes as *const SECURITY_ATTRIBUTES)
                    .cast_mut()
                    .cast(),
            )
    };
    unsafe {
        LocalFree(descriptor);
    }
    pipe_result.map_err(|_| {
        "The IPC channel could not be opened; another channel may have the same name.".into()
    })
}

async fn serve(
    sid: &str,
    mut stop: watch::Receiver<bool>,
    ready: impl FnOnce() -> Result<(), String>,
    mut pending: impl FnMut(ServiceState, u32),
) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let directory = exe
        .parent()
        .ok_or("The service folder could not be found.")?
        .to_path_buf();
    let mut pipe = create_pipe(sid, PIPE_NAME, true)?;
    let (controller, initialized) = Controller::launch(directory)?;
    let outcome = async {
    // Do not start interception until our unique control pipe has been secured.
    let mut initialized = initialized;
    let mut startup_ticks = tokio::time::interval(Duration::from_secs(1));
    let mut startup_checkpoint = 1u32;
    loop {
        tokio::select! {
            biased;
            _ = stop.changed() => return Ok(()),
            result = &mut initialized => { result.map_err(|_| "The control thread could not start.")??; break; }
            _ = startup_ticks.tick() => {
                pending(ServiceState::StartPending, startup_checkpoint);
                startup_checkpoint = startup_checkpoint.saturating_add(1);
            }
        }
    }
    if *stop.borrow() { return Ok(()); }
    ready()?;
    loop {
        if *stop.borrow() { break; }
        tokio::select! {
            biased;
            _ = stop.changed() => break,
            connected = pipe.connect() => { connected.map_err(|_| "The IPC connection could not be made.")?; }
        }
        let transaction = async {
            let frame = read_frame(&mut pipe).await.map_err(|_| ())?;
            let request: Request = serde_json::from_slice(&frame).map_err(|_| ())?;
            let incompatible = request.version != VERSION;
            let command = if incompatible { Command::Status } else { request.command };
            let mut response = controller.request(command).await.map_err(|_| ())?;
            if incompatible { response.error = Some("The versions of the service and the interface do not match.".into()); }
            let bytes = serde_json::to_vec(&response).map_err(|_| ())?;
            write_frame(&mut pipe, &bytes).await.map_err(|_| ())?;
            // Windows discards unread data on DisconnectNamedPipe. Wait for bounded receipt ACK.
            if pipe.read_u8().await.map_err(|_| ())? != 1 {
                return Err(());
            }
            Ok::<(), ()>(())
        };
        tokio::select! { biased; _ = stop.changed() => {}, _ = tokio::time::timeout(Duration::from_secs(3), transaction) => {} }
        if *stop.borrow() { break; }
        // Fresh Tokio I/O state prevents old prefetched bytes/errors crossing clients.
        // Keep the old kernel instance alive until this replacement owns the name.
        let next = create_pipe(sid, PIPE_NAME, false)?;
        // Drop cancels outstanding reads and closes the old connected instance.
        // Do not DisconnectNamedPipe first: its handle may outlive this wrapper
        // until an IOCP callback, briefly making it available to a new client.
        pipe = next;
        if *stop.borrow() {
            break;
        }
    }
    Ok(())
    }.await;
    // Report real SCM progress while the engine drains. Never report Stopped
    // while an interception worker still owns a driver handle.
    pending(ServiceState::StopPending, 1);
    let shutdown = controller.shutdown();
    tokio::pin!(shutdown);
    let mut ticks = tokio::time::interval(Duration::from_secs(1));
    let mut checkpoint = 1u32;
    let shutdown_result = loop {
        tokio::select! {
            result = &mut shutdown => break result,
            _ = ticks.tick() => { checkpoint = checkpoint.saturating_add(1); pending(ServiceState::StopPending, checkpoint); }
        }
    };
    outcome.and(shutdown_result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_writes_v3_default_settings() {
        let script = include_str!("../../../scripts/install-service.ps1");
        let json = script
            .split("SetValue('Settings', '")
            .nth(1)
            .unwrap()
            .split('\'')
            .next()
            .unwrap();
        assert_eq!(
            taira_protocol::parse_stored_settings(json).unwrap(),
            (Settings::default(), false)
        );
    }

    #[test]
    fn a_damaged_tuning_value_counts_as_none() {
        let profile = tuner::CANDIDATES[5];
        let json = serde_json::to_string(&profile).unwrap();
        assert_eq!(parse_tuning(&json), Some(profile));
        for damaged in ["", "{}", &json[1..], &json.replace("32", "99")] {
            assert_eq!(parse_tuning(damaged), None, "{damaged}");
        }
    }

    #[test]
    fn sid_cannot_inject_an_acl() {
        assert!(valid_sid("S-1-5-21-111-222-333-1001"));
        assert!(!valid_sid("S-1-1-0"));
        assert!(!valid_sid("S-1-5-21-1)(A;;GA;;;WD)"));
        assert!(!valid_sid("S-1-5-21-01-2-3-1001"));
        assert!(!valid_sid("S-1-5-21-1-2-3-4294967296"));
        assert!(!valid_sid("S-1-5-21-1-2-3-4-5"));
    }

    #[tokio::test]
    async fn minimal_pipe_rights_support_data_but_not_generic_access_or_new_instances() {
        let name = format!(r"\\.\pipe\TairaDPI.access.test.{}", std::process::id());
        let mut server = create_pipe("WD", &name, true).unwrap();
        assert_eq!(
            tokio::net::windows::named_pipe::ClientOptions::new()
                .open(&name)
                .unwrap_err()
                .raw_os_error(),
            Some(5)
        );
        assert!(create_pipe("WD", &name, false).is_err());
        let mut client = taira_protocol::open_local_pipe(&name).unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            server.connect().await.unwrap();
            write_frame(&mut client, b"request").await.unwrap();
            assert_eq!(read_frame(&mut server).await.unwrap(), b"request");
            write_frame(&mut server, b"response").await.unwrap();
            assert_eq!(read_frame(&mut client).await.unwrap(), b"response");
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn fresh_pipe_instances_preserve_frames_across_32_clients() {
        use tokio::io::AsyncWriteExt;
        let name = format!(
            r"\\.\pipe\TairaDPI.test.{}.{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        // The ephemeral test pipe also permits restricted CI tokens to create
        // replacements. Production reserves that permission for SYSTEM, tested above.
        let make = |first| pipe_with_security("D:P(A;;GA;;;WD)", &name, first).unwrap();
        let mut server = make(true);
        tokio::time::timeout(Duration::from_secs(3), async {
            for _ in 0..32 {
                let (connected, client) = tokio::join!(server.connect(), async {
                    taira_protocol::open_local_pipe(&name).expect("client open")
                });
                connected.unwrap();
                let mut client = client;
                write_frame(&mut client, b"request").await.unwrap();
                assert_eq!(read_frame(&mut server).await.unwrap(), b"request");
                write_frame(&mut server, b"response").await.unwrap();
                assert_eq!(read_frame(&mut client).await.unwrap(), b"response");
                client.write_u8(1).await.unwrap();
                assert_eq!(server.read_u8().await.unwrap(), 1);
                let next = make(false);
                server = next;
            }
        })
        .await
        .unwrap();
    }
}
