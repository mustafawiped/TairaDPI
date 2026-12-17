//! Small, versioned, local-only IPC contract. No paths, shell strings or arbitrary filters.
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const VERSION: u32 = 3;
pub const SERVICE_NAME: &str = "TairaDPI";
pub const PIPE_NAME: &str = r"\\.\pipe\TairaDPI.v3";
/// The Linux service's control socket. Its directory belongs to root, and the service gives
/// the socket to the installing user alone.
pub const SOCKET_PATH: &str = "/run/tairadpi/control.sock";
pub const MAX_FRAME: usize = 4096;
// FILE_READ_DATA | FILE_WRITE_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE.
// FILE_READ_ATTRIBUTES is required when registering the pipe with Windows IOCP.
// Do not grant GENERIC_WRITE:
// its FILE_APPEND_DATA bit is also FILE_CREATE_PIPE_INSTANCE on named pipes.
pub const PIPE_CLIENT_ACCESS: u32 = 0x0010_0083;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SplitAt {
    Record1,
    #[default]
    Record2,
    Sni,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SplitOrder {
    #[default]
    Normal,
    Reverse,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FakeMode {
    #[default]
    Off,
    WrongSequence,
    Ttl,
    WrongChecksum,
    SequenceAndChecksum,
}

fn default_fake_ttl() -> u8 {
    3
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Profile {
    pub split_at: SplitAt,
    pub order: SplitOrder,
    pub fake_mode: FakeMode,
    pub fake_ttl: u8,
    pub tcp_reassembly: bool,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            split_at: SplitAt::default(),
            order: SplitOrder::default(),
            fake_mode: FakeMode::Off,
            fake_ttl: default_fake_ttl(),
            tcp_reassembly: false,
        }
    }
}
impl Profile {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=32).contains(&self.fake_ttl) {
            return Err("Sahte paket TTL değeri 1–32 arasında olmalıdır.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    #[default]
    Auto,
    Manual,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DnsProvider {
    Off,
    #[default]
    Cloudflare,
    Quad9,
    Google,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Settings {
    pub auto_connect: bool,
    #[serde(default)]
    pub method: Method,
    #[serde(default)]
    pub manual: Profile,
    #[serde(default)]
    pub dns: DnsProvider,
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        self.manual.validate()
    }
}

// Private v2 shape, kept only to migrate stored settings.
#[derive(Clone, Copy, Deserialize)]
enum LegacyStrategy {
    #[serde(rename = "sni_split")]
    Sni,
    #[serde(rename = "tls_record_split")]
    TlsRecord,
    #[serde(rename = "reverse_tls_split")]
    ReverseTls,
    #[serde(rename = "reverse_sni_split")]
    ReverseSni,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct LegacySettings {
    auto_connect: bool,
    strategy: LegacyStrategy,
    #[serde(default)]
    tcp_reassembly: bool,
    #[serde(default)]
    fake_mode: FakeMode,
    #[serde(default = "default_fake_ttl")]
    fake_ttl: u8,
}
impl From<LegacySettings> for Settings {
    fn from(old: LegacySettings) -> Self {
        let (split_at, order) = match old.strategy {
            LegacyStrategy::Sni => (SplitAt::Sni, SplitOrder::Normal),
            LegacyStrategy::TlsRecord => (SplitAt::Record1, SplitOrder::Normal),
            LegacyStrategy::ReverseTls => (SplitAt::Record2, SplitOrder::Reverse),
            LegacyStrategy::ReverseSni => (SplitAt::Sni, SplitOrder::Reverse),
        };
        Self {
            auto_connect: old.auto_connect,
            method: Method::Auto,
            dns: DnsProvider::Cloudflare,
            manual: Profile {
                split_at,
                order,
                fake_mode: old.fake_mode,
                fake_ttl: old.fake_ttl,
                tcp_reassembly: old.tcp_reassembly,
            },
        }
    }
}

/// Parses stored settings. The flag is true when the text was a v2 file that got migrated.
pub fn parse_stored_settings(text: &str) -> Result<(Settings, bool), String> {
    if let Ok(settings) = serde_json::from_str::<Settings>(text) {
        settings.validate()?;
        return Ok((settings, false));
    }
    if let Ok(old) = serde_json::from_str::<LegacySettings>(text) {
        let settings = Settings::from(old);
        settings.validate()?;
        return Ok((settings, true));
    }
    Err("Hizmet ayarları geçersiz.".into())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Command {
    Status,
    Start,
    Stop,
    Configure(Settings),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u32,
    pub command: Command,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DnsState {
    #[default]
    Off,
    Protected,
    Fallback,
    Unprotected,
    Faulted,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DnsStatus {
    pub state: DnsState,
    pub answered: u64,
    pub fallback: u64,
    pub passed: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Snapshot {
    pub phase: Phase,
    pub uptime_seconds: u64,
    pub captured: u64,
    pub split: u64,
    pub first_segment: u64,
    pub reassembled: u64,
    pub fake_sent: u64,
    pub errors: u64,
    pub pending_flows: u64,
    pub buffered_bytes: u64,
    pub settings: Settings,
    pub profile: Profile,
    pub dns: DnsStatus,
    pub driver_ready: bool,
    pub message: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Stopped,
    Running,
    Faulted,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    pub version: u32,
    pub snapshot: Snapshot,
    pub error: Option<String>,
}

pub async fn read_frame<R: AsyncRead + Unpin>(stream: &mut R) -> std::io::Result<Vec<u8>> {
    let len = stream.read_u32_le().await? as usize;
    if len == 0 || len > MAX_FRAME {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "IPC frame size rejected",
        ));
    }
    let mut frame = vec![0; len];
    stream.read_exact(&mut frame).await?;
    Ok(frame)
}

pub async fn write_frame<W: AsyncWrite + Unpin>(
    stream: &mut W,
    bytes: &[u8],
) -> std::io::Result<()> {
    if bytes.is_empty() || bytes.len() > MAX_FRAME {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "IPC frame size rejected",
        ));
    }
    stream.write_u32_le(bytes.len() as u32).await?;
    stream.write_all(bytes).await?;
    stream.flush().await
}

#[cfg(windows)]
pub fn open_local_pipe(
    name: &str,
) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    use std::{
        fs::OpenOptions,
        os::windows::{fs::OpenOptionsExt, io::IntoRawHandle},
    };
    use tokio::net::windows::named_pipe::NamedPipeClient;

    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .access_mode(PIPE_CLIENT_ACCESS)
        .share_mode(0)
        .custom_flags(0x4000_0000) // FILE_FLAG_OVERLAPPED, required by Tokio.
        .security_qos_flags(0x0001_0000) // SECURITY_IDENTIFICATION; std adds SQOS_PRESENT.
        .open(name)?;
    // SAFETY: this is a uniquely owned overlapped named-pipe handle, transferred
    // into Tokio. from_raw_handle owns and closes it, including registration failure.
    unsafe { NamedPipeClient::from_raw_handle(file.into_raw_handle()) }
}

#[cfg(windows)]
pub async fn call(command: Command) -> Result<Response, String> {
    use std::{os::windows::io::AsRawHandle, time::Duration};
    use windows_service::{
        service::{ServiceAccess, ServiceState},
        service_manager::{ServiceManager, ServiceManagerAccess},
    };
    use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut client = loop {
            // SECURITY_IDENTIFICATION stops a pipe impersonator from acquiring our user token.
            match open_local_pipe(PIPE_NAME) {
                Ok(pipe) => break pipe,
                Err(e) if e.raw_os_error() == Some(231) => {
                    tokio::time::sleep(Duration::from_millis(50)).await
                }
                Err(_) => {
                    return Err(
                        "TairaDPI hizmetine ulaşılamadı. Hizmet kurulumunu kontrol edin.".into(),
                    )
                }
            }
        };
        let status = {
            // SCM handles must be closed on this thread before the next await.
            let manager =
                ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
                    .map_err(|_| "Hizmet yöneticisine erişilemedi.")?;
            let service = manager
                .open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS)
                .map_err(|_| "TairaDPI hizmeti kurulu değil.")?;
            service
                .query_status()
                .map_err(|_| "Hizmet kimliği doğrulanamadı.")?
        };
        let mut pid = 0;
        // SAFETY: the pipe remains alive; pid points to a writable u32.
        if unsafe { GetNamedPipeServerProcessId(client.as_raw_handle(), &mut pid) } == 0
            || status.process_id != Some(pid)
            || pid == 0
            || status.current_state != ServiceState::Running
        {
            return Err("IPC sunucusunun Windows hizmeti kimliği doğrulanamadı.".into());
        }
        let bytes = serde_json::to_vec(&Request {
            version: VERSION,
            command,
        })
        .map_err(|_| "Komut kodlanamadı.")?;
        write_frame(&mut client, &bytes)
            .await
            .map_err(|_| "Komut gönderilemedi.")?;
        let frame = read_frame(&mut client)
            .await
            .map_err(|_| "Hizmet yanıtı okunamadı.")?;
        let response: Response =
            serde_json::from_slice(&frame).map_err(|_| "Geçersiz hizmet yanıtı.")?;
        if response.version != VERSION {
            return Err("Hizmet ve arayüz sürümleri uyumsuz.".into());
        }
        // Acknowledge receipt before the server disconnects its reusable pipe instance.
        client
            .write_all(&[1])
            .await
            .map_err(|_| "Hizmet yanıtı onaylanamadı.")?;
        Ok(response)
    })
    .await
    .map_err(|_| "Hizmet yanıtı zaman aşımına uğradı.".to_string())?
}

/// Sends one command to the Linux service and returns its response. The server must run as
/// root: a socket that another user's process answers is refused.
#[cfg(target_os = "linux")]
pub async fn call(command: Command) -> Result<Response, String> {
    use std::time::Duration;
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut client = tokio::net::UnixStream::connect(SOCKET_PATH)
            .await
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::PermissionDenied => {
                    "TairaDPI hizmetine erişim izni yok. Hizmeti bu kullanıcıyla kurun.".to_string()
                }
                _ => "TairaDPI hizmetine ulaşılamadı. Hizmetin çalıştığını kontrol edin \
                      (systemctl status tairadpi)."
                    .to_string(),
            })?;
        let server = client
            .peer_cred()
            .map_err(|_| "Hizmet kimliği doğrulanamadı.")?;
        if server.uid() != 0 {
            return Err("IPC sunucusunun hizmet kimliği doğrulanamadı.".into());
        }
        let bytes = serde_json::to_vec(&Request {
            version: VERSION,
            command,
        })
        .map_err(|_| "Komut kodlanamadı.")?;
        write_frame(&mut client, &bytes)
            .await
            .map_err(|_| "Komut gönderilemedi.")?;
        let frame = read_frame(&mut client)
            .await
            .map_err(|_| "Hizmet yanıtı okunamadı.")?;
        let response: Response =
            serde_json::from_slice(&frame).map_err(|_| "Geçersiz hizmet yanıtı.")?;
        if response.version != VERSION {
            return Err("Hizmet ve arayüz sürümleri uyumsuz.".into());
        }
        // The same receipt as on Windows, so both services share one protocol.
        client
            .write_all(&[1])
            .await
            .map_err(|_| "Hizmet yanıtı onaylanamadı.")?;
        Ok(response)
    })
    .await
    .map_err(|_| "Hizmet yanıtı zaman aşımına uğradı.".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn v2_settings_migrate_to_auto_and_keep_old_profile_as_manual() {
        let (s, migrated) = parse_stored_settings(
            r#"{"autoConnect":true,"strategy":"reverse_tls_split","tcpReassembly":true,"fakeMode":"ttl","fakeTtl":32}"#,
        )
        .unwrap();
        assert!(migrated);
        assert_eq!(
            s,
            Settings {
                auto_connect: true,
                method: Method::Auto,
                dns: DnsProvider::Cloudflare,
                manual: Profile {
                    split_at: SplitAt::Record2,
                    order: SplitOrder::Reverse,
                    fake_mode: FakeMode::Ttl,
                    fake_ttl: 32,
                    tcp_reassembly: true,
                },
            }
        );
        for (old, at, order) in [
            ("sni_split", SplitAt::Sni, SplitOrder::Normal),
            ("tls_record_split", SplitAt::Record1, SplitOrder::Normal),
            ("reverse_sni_split", SplitAt::Sni, SplitOrder::Reverse),
        ] {
            let json = format!(r#"{{"autoConnect":false,"strategy":"{old}"}}"#);
            let (s, _) = parse_stored_settings(&json).unwrap();
            assert_eq!((s.manual.split_at, s.manual.order), (at, order));
            assert_eq!((s.manual.fake_mode, s.manual.fake_ttl), (FakeMode::Off, 3));
        }
    }

    #[test]
    fn v3_defaults_and_bounds() {
        let (s, migrated) = parse_stored_settings(r#"{"autoConnect":false}"#).unwrap();
        assert!(!migrated);
        assert_eq!(s, Settings::default());
        assert_eq!(s.dns, DnsProvider::Cloudflare);
        assert_eq!(
            s.manual,
            Profile {
                split_at: SplitAt::Record2,
                order: SplitOrder::Normal,
                fake_mode: FakeMode::Off,
                fake_ttl: 3,
                tcp_reassembly: false,
            }
        );
        for ttl in [0, 33] {
            let v3 = format!(
                r#"{{"autoConnect":false,"manual":{{"splitAt":"record2","order":"normal","fakeMode":"ttl","fakeTtl":{ttl},"tcpReassembly":false}}}}"#
            );
            assert!(parse_stored_settings(&v3).is_err());
            let v2 = format!(r#"{{"autoConnect":false,"strategy":"sni_split","fakeTtl":{ttl}}}"#);
            assert!(parse_stored_settings(&v2).is_err());
        }
        assert!(parse_stored_settings(r#"{"autoConnect":false,"dns":"8.8.8.8"}"#).is_err());
        assert!(parse_stored_settings(r#"{"autoConnect":false,"filter":"udp"}"#).is_err());
    }

    #[test]
    fn largest_response_fits_one_frame() {
        let snapshot = Snapshot {
            uptime_seconds: u64::MAX,
            captured: u64::MAX,
            split: u64::MAX,
            first_segment: u64::MAX,
            reassembled: u64::MAX,
            fake_sent: u64::MAX,
            errors: u64::MAX,
            pending_flows: u64::MAX,
            buffered_bytes: u64::MAX,
            dns: DnsStatus {
                state: DnsState::Unprotected,
                answered: u64::MAX,
                fallback: u64::MAX,
                passed: u64::MAX,
            },
            message: Some("ğ".repeat(400)),
            ..Snapshot::default()
        };
        let response = Response {
            version: VERSION,
            snapshot,
            error: Some("ş".repeat(400)),
        };
        assert!(serde_json::to_vec(&response).unwrap().len() <= MAX_FRAME);
    }

    #[tokio::test]
    async fn rejects_oversized_frames_before_allocation() {
        let mut input = &((MAX_FRAME + 1) as u32).to_le_bytes()[..];
        assert_eq!(
            read_frame(&mut input).await.unwrap_err().kind(),
            std::io::ErrorKind::InvalidData
        );
    }
    #[tokio::test]
    async fn rejects_truncated_frames() {
        let mut input = &[5, 0, 0, 0, 1][..];
        assert_eq!(
            read_frame(&mut input).await.unwrap_err().kind(),
            std::io::ErrorKind::UnexpectedEof
        );
    }
    #[tokio::test]
    async fn rejects_empty_frames_and_writes_nothing_for_invalid_output() {
        assert_eq!(
            read_frame(&mut &[0, 0, 0, 0][..]).await.unwrap_err().kind(),
            std::io::ErrorKind::InvalidData
        );
        let mut output = Vec::new();
        assert!(write_frame(&mut output, &[]).await.is_err());
        assert!(write_frame(&mut output, &vec![0; MAX_FRAME + 1])
            .await
            .is_err());
        assert!(output.is_empty());
    }
    #[tokio::test]
    async fn reads_exactly_one_frame_and_roundtrips_maximum_payload() {
        let bytes = vec![0x5a; MAX_FRAME];
        let mut output = Vec::new();
        write_frame(&mut output, &bytes).await.unwrap();
        write_frame(&mut output, b"second").await.unwrap();
        let mut input = output.as_slice();
        assert_eq!(read_frame(&mut input).await.unwrap(), bytes);
        assert_eq!(read_frame(&mut input).await.unwrap(), b"second");
        assert!(input.is_empty());
    }
    #[test]
    fn rejects_arbitrary_commands_and_settings() {
        assert!(serde_json::from_str::<Request>(
            r#"{"version":3,"command":{"type":"shell","value":"cmd"}}"#
        )
        .is_err());
        assert!(
            serde_json::from_str::<Settings>(r#"{"autoConnect":true,"dllPath":"evil"}"#).is_err()
        );
        for value in [
            r#"{"version":3,"version":3,"command":{"type":"status"}}"#,
            r#"{"version":3,"command":{"type":"start"},"path":"anything"}"#,
            r#"{"version":3,"command":{"type":"status","value":"anything"}}"#,
            r#"{"version":3,"command":{"type":"configure","value":{"autoConnect":true,"strategy":"sni_split"}}}"#,
            r#"{"version":3,"command":{"type":"configure","value":{"autoConnect":true,"strategy":"custom"}}}"#,
        ] {
            assert!(
                serde_json::from_str::<Request>(value).is_err(),
                "accepted {value}"
            );
        }
    }
}
