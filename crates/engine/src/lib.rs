//! Safe, allocation-free packet planning; the small WinDivert boundary is Windows-only.
use taira_protocol::Phase;

#[cfg(windows)]
pub mod divert;
pub mod packet;
pub mod probe;
pub mod stream;
#[cfg(windows)]
pub mod windivert;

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
