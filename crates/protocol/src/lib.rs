//! Small, versioned, local-only IPC contract. No paths, shell strings or arbitrary filters.
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const VERSION: u32 = 2;
pub const SERVICE_NAME: &str = "TairaDPI";
pub const PIPE_NAME: &str = r"\\.\pipe\TairaDPI.v2";
pub const MAX_FRAME: usize = 4096;
// FILE_READ_DATA | FILE_WRITE_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE.
// FILE_READ_ATTRIBUTES is required when registering the pipe with Windows IOCP.
// Do not grant GENERIC_WRITE:
// its FILE_APPEND_DATA bit is also FILE_CREATE_PIPE_INSTANCE on named pipes.
pub const PIPE_CLIENT_ACCESS: u32 = 0x0010_0083;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    #[default]
    SniSplit,
    TlsRecordSplit,
    ReverseTlsSplit,
    ReverseSniSplit,
}
impl Strategy {
    pub fn reverse(self) -> bool {
        matches!(self, Self::ReverseTlsSplit | Self::ReverseSniSplit)
    }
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

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Settings {
    pub auto_connect: bool,
    pub strategy: Strategy,
    #[serde(default)]
    pub tcp_reassembly: bool,
    #[serde(default)]
    pub fake_mode: FakeMode,
    #[serde(default = "default_fake_ttl")]
    pub fake_ttl: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_connect: false,
            strategy: Strategy::default(),
            tcp_reassembly: false,
            fake_mode: FakeMode::Off,
            fake_ttl: default_fake_ttl(),
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=32).contains(&self.fake_ttl) {
            return Err("Sahte paket TTL değeri 1–32 arasında olmalıdır.".into());
        }
        Ok(())
    }
    pub fn same_packet_policy(&self, other: &Self) -> bool {
        self.strategy == other.strategy
            && self.tcp_reassembly == other.tcp_reassembly
            && self.fake_mode == other.fake_mode
            && self.fake_ttl == other.fake_ttl
    }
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Snapshot {
    pub phase: Phase,
    pub captured: u64,
    pub split: u64,
    pub errors: u64,
    pub fake_sent: u64,
    pub reassembled: u64,
    pub reassembly_bypassed: u64,
    pub pending_flows: u64,
    pub buffered_bytes: u64,
    pub uptime_seconds: u64,
    pub settings: Settings,
    pub driver_ready: bool,
    pub message: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_settings_migrate_with_advanced_modes_off_and_ttl_is_bounded() {
        let settings: Settings =
            serde_json::from_str(r#"{"autoConnect":false,"strategy":"sni_split"}"#).unwrap();
        assert_eq!(settings, Settings::default());
        for ttl in 0..=255 {
            let value = Settings {
                fake_ttl: ttl,
                ..settings.clone()
            };
            assert_eq!(value.validate().is_ok(), (1..=32).contains(&ttl));
            let json = serde_json::to_vec(&value).unwrap();
            assert_eq!(serde_json::from_slice::<Settings>(&json).unwrap(), value);
        }
        assert!(serde_json::from_str::<Settings>(
            r#"{"autoConnect":false,"strategy":"sni_split","fakeMode":"arbitrary"}"#
        )
        .is_err());
    }

    #[test]
    fn packet_policy_tracks_every_engine_setting_but_not_autostart() {
        let base = Settings::default();
        assert!(base.same_packet_policy(&Settings {
            auto_connect: true,
            ..base.clone()
        }));
        for changed in [
            Settings {
                tcp_reassembly: true,
                ..base.clone()
            },
            Settings {
                fake_mode: FakeMode::Ttl,
                ..base.clone()
            },
            Settings {
                fake_ttl: 4,
                ..base.clone()
            },
            Settings {
                strategy: Strategy::TlsRecordSplit,
                ..base.clone()
            },
        ] {
            assert!(!base.same_packet_policy(&changed));
        }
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
            r#"{"version":1,"command":{"type":"shell","value":"cmd"}}"#
        )
        .is_err());
        assert!(serde_json::from_str::<Settings>(
            r#"{"autoConnect":true,"strategy":"sni_split","dllPath":"evil"}"#
        )
        .is_err());
        for value in [
            r#"{"version":1,"version":1,"command":{"type":"status"}}"#,
            r#"{"version":1,"command":{"type":"start"},"path":"anything"}"#,
            r#"{"version":1,"command":{"type":"status","value":"anything"}}"#,
            r#"{"version":1,"command":{"type":"configure","value":{"autoConnect":true,"strategy":"custom"}}}"#,
        ] {
            assert!(
                serde_json::from_str::<Request>(value).is_err(),
                "accepted {value}"
            );
        }
    }
}
