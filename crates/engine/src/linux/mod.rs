//! Linux capture: an NFQUEUE fed by nftables (or iptables) rules, raw-socket injection.
//! Needs root (CAP_NET_ADMIN and CAP_NET_RAW); the systemd service provides it.
pub mod divert;
mod engine;
pub mod inject;
pub mod nfqueue;
pub mod rules;

pub use engine::Engine;

/// False when the kernel was booted with IPv6 turned off (`ipv6.disable=1`).
pub(crate) fn ipv6_enabled() -> bool {
    std::path::Path::new("/proc/sys/net/ipv6").exists()
}
