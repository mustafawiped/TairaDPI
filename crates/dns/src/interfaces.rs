//! Tells tunnel interfaces (VPNs and other virtual links) from the rest. A query that leaves
//! through a tunnel is left untouched: the tunnel's own DNS answers it.
#[cfg(target_os = "linux")]
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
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

#[cfg(any(windows, test))]
const IF_TYPE_PPP: u32 = 23;
#[cfg(any(windows, test))]
const IF_TYPE_PROP_VIRTUAL: u32 = 53;
#[cfg(any(windows, test))]
const IF_TYPE_TUNNEL: u32 = 131;
#[cfg(any(windows, test))]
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
#[cfg(any(windows, test))]
/// Lower-case start of the TAP adapters that VPN clients name after themselves, such as
/// "TAP-NordVPN Windows Adapter V9".
const TAP_PREFIX: &str = "tap-";

#[cfg(any(windows, test))]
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

#[cfg(any(target_os = "linux", test))]
/// Linux interface types (`ARPHRD_*` in `/sys/class/net/<name>/type`) that are tunnels: no
/// link layer (tun, WireGuard), PPP, and the IP-in-IP and GRE families.
const LINUX_TUNNEL_TYPES: [u32; 9] = [65534, 512, 768, 769, 776, 778, 823, 783, 784];
#[cfg(any(target_os = "linux", test))]
const LINUX_PPP: u32 = 512;
#[cfg(any(target_os = "linux", test))]
/// Name starts of the common Linux VPN interfaces, for tap devices and other ones with an
/// Ethernet type.
const LINUX_TUNNEL_NAMES: [&str; 12] = [
    "tun",
    "tap",
    "wg",
    "tailscale",
    "nordlynx",
    "proton",
    "zt",
    "cscotun",
    "gpd",
    "vpn",
    "ipsec",
    "nebula",
];

#[cfg(any(target_os = "linux", test))]
/// True for a Linux tunnel: a tunnel interface type, a tun/tap device, or a known VPN
/// interface name. A PPP link is a tunnel unless PPPoE sessions are up, because then it is
/// most likely the internet connection itself (as Windows treats PPPoE).
pub(crate) fn is_linux_tunnel(if_type: u32, name: &str, tun_device: bool, pppoe: bool) -> bool {
    if if_type == LINUX_PPP {
        return !pppoe;
    }
    let name = name.to_ascii_lowercase();
    tun_device
        || LINUX_TUNNEL_TYPES.contains(&if_type)
        || LINUX_TUNNEL_NAMES
            .iter()
            .any(|start| name.starts_with(start))
}

/// Interface kinds by interface index, each read from sysfs and kept for [`KEEP`].
#[cfg(target_os = "linux")]
#[derive(Default)]
pub(crate) struct Interfaces {
    known: HashMap<u32, (bool, Instant)>,
}

#[cfg(target_os = "linux")]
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
        let Some(tunnel) = read_linux(index) else {
            return true;
        };
        self.known
            .retain(|_, &mut (_, read_at)| now.duration_since(read_at) < KEEP);
        self.known.insert(index, (tunnel, now));
        tunnel
    }
}

/// Reads the interface's name, type and tun flag; `None` when the interface is gone.
#[cfg(target_os = "linux")]
fn read_linux(index: u32) -> Option<bool> {
    let mut buffer = [0 as libc::c_char; libc::IF_NAMESIZE];
    // SAFETY: the buffer holds IF_NAMESIZE bytes as the call requires.
    if index == 0 || unsafe { libc::if_indextoname(index, buffer.as_mut_ptr()) }.is_null() {
        return None;
    }
    let bytes: Vec<u8> = buffer
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| *c as u8)
        .collect();
    let name = String::from_utf8(bytes).ok()?;
    // Interface names never contain '/' or start with '.', but a path is built from it.
    if name.is_empty() || name.contains('/') || name.starts_with('.') {
        return None;
    }
    let directory = std::path::Path::new("/sys/class/net").join(&name);
    let if_type = std::fs::read_to_string(directory.join("type"))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let tun_device = directory.join("tun_flags").exists();
    let pppoe = std::fs::read_to_string("/proc/net/pppoe")
        .is_ok_and(|sessions| sessions.lines().count() > 1);
    Some(is_linux_tunnel(if_type, &name, tun_device, pppoe))
}

/// How long a read interface kind is used before the interface is read again.
#[cfg(any(windows, target_os = "linux"))]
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
    fn linux_tunnel_interfaces_are_classified() {
        for (if_type, name) in [
            (1, "eth0"),
            (1, "enp3s0"),
            (1, "wlan0"),
            (1, "wlp2s0"),
            (1, "br0"),
        ] {
            assert!(!is_linux_tunnel(if_type, name, false, false), "{name}");
        }
        for (if_type, name, tun) in [
            (65534, "wg0", false),
            (65534, "tun0", true),
            (1, "tap0", true),
            (65534, "tailscale0", true),
            (1, "nordlynx", false),
            (776, "sit1", false),
            (778, "gre1", false),
            (1, "cscotun0", false),
            (512, "ppp0", false),
        ] {
            assert!(is_linux_tunnel(if_type, name, tun, false), "{name}");
        }
        // With PPPoE sessions up, ppp0 is the internet link, not a VPN.
        assert!(!is_linux_tunnel(512, "ppp0", false, true));
        assert!(is_linux_tunnel(65534, "wg0", false, true));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_loopback_is_read_and_unknown_interfaces_count_as_tunnels() {
        // The loopback device is always index 1 and has the loopback type (772).
        assert_eq!(read_linux(1), Some(false));
        assert!(!Interfaces::default().is_tunnel(1));
        assert!(Interfaces::default().is_tunnel(0));
        assert!(Interfaces::default().is_tunnel(u32::MAX));
    }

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
