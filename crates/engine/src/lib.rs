//! Safe, allocation-free packet planning. The capture boundary is per platform: WinDivert on
//! Windows, NFQUEUE with raw-socket injection on Linux.
use taira_protocol::Phase;

#[cfg(windows)]
pub mod divert;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod packet;
pub mod stream;
#[cfg(windows)]
pub mod windivert;

/// The capture handle the DNS guard uses, with the same interface on both platforms.
#[cfg(target_os = "linux")]
pub use linux::divert;
/// The packet engine for this platform.
#[cfg(target_os = "linux")]
pub use linux::Engine;
#[cfg(windows)]
pub use windivert::Engine;

/// Engine state and counters. The service adds its settings and DNS state to build
/// the IPC snapshot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineStatus {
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
    pub driver_ready: bool,
    pub message: Option<String>,
}
