//! Tells tunnel interfaces (VPNs and other virtual links) from the rest. A query that leaves
//! through a tunnel is left untouched: the tunnel's own DNS answers it.
#[cfg(windows)]
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::NO_ERROR,
    NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2},
};

const IF_TYPE_PPP: u32 = 23;
const IF_TYPE_PROP_VIRTUAL: u32 = 53;
const IF_TYPE_TUNNEL: u32 = 131;
/// Lower-case description parts of the common VPN adapters.
const TUNNEL_ADAPTERS: [&str; 10] = [
    "tap-windows",
    "wintun",
    "wireguard",
    "openvpn",
    "anyconnect",
    "pangp",
    "fortinet",
    "juniper",
    "pulse secure",
    "check point virtual network",
];
/// Lower-case start of the TAP adapters that VPN clients name after themselves, such as
/// "TAP-NordVPN Windows Adapter V9".
const TAP_PREFIX: &str = "tap-";

/// True for a tunnel: a virtual or tunnel interface type, PPP other than PPPoE, or a known VPN
/// adapter by its description (case-insensitive).
pub(crate) fn is_tunnel(if_type: u32, description: &str) -> bool {
    let description = description.to_ascii_lowercase();
    match if_type {
        IF_TYPE_PROP_VIRTUAL | IF_TYPE_TUNNEL => true,
        IF_TYPE_PPP if !description.contains("pppoe") => true,
        _ => {
            description.starts_with(TAP_PREFIX)
                || TUNNEL_ADAPTERS
                    .iter()
                    .any(|adapter| description.contains(adapter))
        }
    }
}

/// How long a read interface kind is used before the interface is read again.
#[cfg(windows)]
const KEEP: Duration = Duration::from_secs(60);

/// Interface kinds by interface index, each read with `GetIfEntry2` and kept for [`KEEP`].
#[cfg(windows)]
#[derive(Default)]
pub(crate) struct Interfaces {
    known: HashMap<u32, (bool, Instant)>,
}

#[cfg(windows)]
impl Interfaces {
    /// True for a tunnel, and also when the interface cannot be read, so its queries are left
    /// alone. A failed read is not kept: the next query reads the interface again.
    pub(crate) fn is_tunnel(&mut self, index: u32) -> bool {
        let now = Instant::now();
        if let Some(&(tunnel, read_at)) = self.known.get(&index) {
            if now.duration_since(read_at) < KEEP {
                return tunnel;
            }
        }
        let Some((if_type, description)) = read(index) else {
            return true;
        };
        let tunnel = is_tunnel(if_type, &description);
        self.known
            .retain(|_, &mut (_, read_at)| now.duration_since(read_at) < KEEP);
        self.known.insert(index, (tunnel, now));
        tunnel
    }
}

/// The interface's type and description, or `None` when `GetIfEntry2` fails.
#[cfg(windows)]
fn read(index: u32) -> Option<(u32, String)> {
    let mut row = MIB_IF_ROW2 {
        InterfaceIndex: index,
        ..MIB_IF_ROW2::default()
    };
    // SAFETY: `row` is a live, zeroed MIB_IF_ROW2 with only the index set, which selects the
    // interface; the call writes only into `row`.
    if unsafe { GetIfEntry2(&mut row) } != NO_ERROR {
        return None;
    }
    let length = row
        .Description
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(row.Description.len());
    Some((
        row.Type,
        String::from_utf16_lossy(&row.Description[..length]),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tunnel_interfaces_are_classified() {
        for (if_type, description) in [
            (6, "Intel(R) Ethernet Controller I225-V"),
            (71, "Intel(R) Wi-Fi 6E AX211 160MHz"),
            (23, "WAN Miniport (PPPOE)"),
            (243, "Generic Mobile Broadband Adapter"),
            (6, "Intel(R) Ethernet Connection (7) I219-V"),
            (6, "Realtek PCIe GbE Family Controller"),
        ] {
            assert!(!is_tunnel(if_type, description), "{description}");
        }
        for (if_type, description) in [
            (53, "WireGuard Tunnel"),
            (6, "TAP-Windows Adapter V9"),
            (6, "Wintun Userspace Tunnel"),
            (6, "OpenVPN Data Channel Offload"),
            (23, "WAN Miniport (IKEv2)"),
            (131, "Teredo Tunneling Pseudo-Interface"),
            (6, "TAP-NordVPN Windows Adapter V9"),
            (
                6,
                "Cisco AnyConnect Secure Mobility Client Virtual Miniport Adapter for Windows x64",
            ),
            (6, "PANGP Virtual Ethernet Adapter"),
            (6, "Fortinet SSL VPN Virtual Ethernet Adapter"),
        ] {
            assert!(is_tunnel(if_type, description), "{description}");
        }
    }

    /// Reads the loopback pseudo-interface, which Windows always numbers 1. Read-only.
    #[cfg(windows)]
    #[test]
    fn loopback_interface_is_read_and_is_not_a_tunnel() {
        let (if_type, description) = read(1).expect("interface 1");
        assert_eq!(if_type, 24, "{description}");
        assert!(!description.is_empty());
        assert!(!Interfaces::default().is_tunnel(1));
    }

    #[cfg(windows)]
    #[test]
    fn an_unreadable_interface_counts_as_a_tunnel() {
        // Index 0 is NET_IFINDEX_UNSPECIFIED: no interface has it, so GetIfEntry2 fails.
        assert!(read(0).is_none());
        assert!(Interfaces::default().is_tunnel(0));
    }
}
