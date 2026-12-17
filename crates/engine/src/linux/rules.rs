//! Firewall rules that send the packets the engine needs to an NFQUEUE. nftables is used
//! first; kernels built without nft's queue expression fall back to iptables/ip6tables.
//! Every rule uses the queue's bypass flag, so traffic flows unchanged when no program is
//! bound to the queue (for example after a crash). The rules only live while their owner
//! does: dropping a [`Rules`] removes them.
use super::inject::INJECTED_MARK;
use std::{
    io::Write,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Kernel queue numbers. They only need to be unused by other programs.
pub const ENGINE_QUEUE: u16 = 7701;
pub const DNS_QUEUE: u16 = 7702;
/// Reassembly mode queues the first bytes of each HTTPS connection, like the Windows
/// filter's TCP/443 data; a ClientHello is at most one TLS record of 16 KiB plus headers.
const REASSEMBLY_BYTES: u32 = 65_536;
const DIRECTORIES: [&str; 4] = ["/usr/sbin", "/sbin", "/usr/bin", "/bin"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// TLS ClientHello packets (or, with reassembly, the start of every HTTPS connection).
    Engine { reassembly: bool },
    /// Outgoing plain DNS queries.
    Dns,
}

impl Kind {
    fn queue(self) -> u16 {
        match self {
            Kind::Engine { .. } => ENGINE_QUEUE,
            Kind::Dns => DNS_QUEUE,
        }
    }
    fn table(self) -> &'static str {
        match self {
            Kind::Engine { .. } => "tairadpi_engine",
            Kind::Dns => "tairadpi_dns",
        }
    }
    fn chain(self) -> &'static str {
        match self {
            Kind::Engine { .. } => "TAIRADPI_ENGINE",
            Kind::Dns => "TAIRADPI_DNS",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Backend {
    Nft(PathBuf),
    Xtables { v4: PathBuf, v6: PathBuf },
}

/// Installed rules; removed on drop.
pub struct Rules {
    kind: Kind,
    backend: Backend,
}

impl Rules {
    /// Installs the rules, replacing any left behind by an earlier run.
    pub fn install(kind: Kind) -> Result<Self, String> {
        let mut errors = Vec::new();
        if let Some(nft) = tool("nft") {
            let backend = Backend::Nft(nft);
            match apply(&backend, kind) {
                Ok(()) => return Ok(Self { kind, backend }),
                Err(error) => errors.push(error),
            }
            // A failed transaction changes nothing, but an earlier run may have left a table.
            let _ = remove(&backend, kind);
        }
        if let (Some(v4), Some(v6)) = (tool("iptables"), tool("ip6tables")) {
            let backend = Backend::Xtables { v4, v6 };
            match apply(&backend, kind) {
                Ok(()) => return Ok(Self { kind, backend }),
                Err(error) => errors.push(error),
            }
            let _ = remove(&backend, kind);
        }
        if errors.is_empty() {
            return Err("nftables (nft) ya da iptables bulunamadı.".into());
        }
        Err(format!(
            "Güvenlik duvarı kuralları kurulamadı: {}",
            errors.join(" / ")
        ))
    }

    /// Removes every rule this kind installs, also ones left behind by a crashed run.
    pub fn clear(kind: Kind) {
        if let Some(nft) = tool("nft") {
            let _ = remove(&Backend::Nft(nft), kind);
        }
        if let (Some(v4), Some(v6)) = (tool("iptables"), tool("ip6tables")) {
            let _ = remove(&Backend::Xtables { v4, v6 }, kind);
        }
    }

    pub fn backend_name(&self) -> &'static str {
        match self.backend {
            Backend::Nft(_) => "nftables",
            Backend::Xtables { .. } => "iptables",
        }
    }
}

impl Drop for Rules {
    fn drop(&mut self) {
        let _ = remove(&self.backend, self.kind);
    }
}

/// True when a supported rule tool is installed.
pub fn available() -> bool {
    tool("nft").is_some() || (tool("iptables").is_some() && tool("ip6tables").is_some())
}

/// A root-owned executable in a system directory, never one found through `PATH`.
fn tool(name: &str) -> Option<PathBuf> {
    DIRECTORIES
        .iter()
        .map(|d| Path::new(d).join(name))
        .find(|path| trusted(path))
}

fn trusted(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    let mode = metadata.mode();
    metadata.is_file() && metadata.uid() == 0 && mode & 0o022 == 0 && mode & 0o111 != 0
}

fn apply(backend: &Backend, kind: Kind) -> Result<(), String> {
    match backend {
        Backend::Nft(nft) => run(nft, &["-f", "-"], Some(&nft_ruleset(kind))),
        Backend::Xtables { v4, v6 } => {
            for (tool, ipv6) in xtables_families(v4, v6) {
                let _ = remove_xtables(tool, kind);
                for rule in xtables_rules(kind, ipv6) {
                    let arguments: Vec<&str> = rule.iter().map(String::as_str).collect();
                    run(tool, &arguments, None)?;
                }
            }
            Ok(())
        }
    }
}

fn remove(backend: &Backend, kind: Kind) -> Result<(), String> {
    match backend {
        Backend::Nft(nft) => {
            let table = kind.table();
            // Adding first makes the delete succeed whether or not the table exists.
            run(
                nft,
                &["-f", "-"],
                Some(&format!(
                    "add table inet {table}\ndelete table inet {table}\n"
                )),
            )
        }
        Backend::Xtables { v4, v6 } => {
            let mut result = Ok(());
            for (tool, _) in xtables_families(v4, v6) {
                result = result.and(remove_xtables(tool, kind));
            }
            result
        }
    }
}

/// iptables, and ip6tables unless the kernel has IPv6 turned off.
fn xtables_families<'a>(v4: &'a Path, v6: &'a Path) -> Vec<(&'a Path, bool)> {
    let mut families = vec![(v4, false)];
    if super::ipv6_enabled() {
        families.push((v6, true));
    }
    families
}

fn remove_xtables(tool: &Path, kind: Kind) -> Result<(), String> {
    let chain = kind.chain();
    let jump = ["-w", "-t", "mangle", "-D", "OUTPUT", "-j", chain];
    // One delete per jump left behind; the loop ends when none is left.
    for _ in 0..16 {
        if run(tool, &jump, None).is_err() {
            break;
        }
    }
    let _ = run(tool, &["-w", "-t", "mangle", "-F", chain], None);
    let _ = run(tool, &["-w", "-t", "mangle", "-X", chain], None);
    // The chain is gone when listing it fails.
    match run(tool, &["-w", "-t", "mangle", "-S", chain], None) {
        Ok(()) => Err(format!("{chain} zinciri kaldırılamadı.")),
        Err(_) => Ok(()),
    }
}

/// The nftables ruleset: one table per kind, replaced in a single transaction.
fn nft_ruleset(kind: Kind) -> String {
    let table = kind.table();
    let queue = kind.queue();
    let mut rules = format!(
        "add table inet {table}\n\
         delete table inet {table}\n\
         table inet {table} {{\n\
         \tchain output {{\n\
         \t\ttype filter hook output priority mangle; policy accept;\n\
         \t\tmeta mark & {INJECTED_MARK:#x} != 0 return\n\
         \t\toifname \"lo\" return\n\
         \t\tip frag-off & 0x3fff != 0 return\n\
         \t\texthdr frag exists return\n"
    );
    let verdict = format!("queue num {queue} bypass");
    match kind {
        Kind::Engine { reassembly: false } => {
            rules += "\t\tmeta l4proto != tcp return\n\t\ttcp dport != 443 return\n";
            // TLS record type 22 (handshake) and handshake type 1 (ClientHello) right after
            // the TCP header, for every possible header length.
            for offset in 5u32..=15 {
                let payload = offset * 32;
                rules += &format!(
                    "\t\ttcp doff {offset} @th,{payload},8 0x16 @th,{},8 0x1 {verdict}\n",
                    payload + 40
                );
            }
        }
        Kind::Engine { reassembly: true } => {
            rules += &format!(
                "\t\tmeta l4proto != tcp return\n\t\ttcp dport != 443 return\n\
                 \t\tct original bytes < {REASSEMBLY_BYTES} {verdict}\n"
            );
        }
        Kind::Dns => {
            rules += &format!("\t\tudp dport 53 {verdict}\n");
        }
    }
    rules += "\t}\n}\n";
    rules
}

/// iptables/ip6tables argument lists for the `mangle` table's OUTPUT hook.
fn xtables_rules(kind: Kind, ipv6: bool) -> Vec<Vec<String>> {
    let chain = kind.chain();
    let queue = kind.queue().to_string();
    let base = |rest: &[&str]| -> Vec<String> {
        ["-w", "-t", "mangle"]
            .iter()
            .chain(rest)
            .map(|s| s.to_string())
            .collect()
    };
    let mark = format!("{INJECTED_MARK:#x}/{INJECTED_MARK:#x}");
    let mut rules = vec![
        base(&["-N", chain]),
        base(&["-A", chain, "-m", "mark", "--mark", &mark, "-j", "RETURN"]),
        base(&["-A", chain, "-o", "lo", "-j", "RETURN"]),
    ];
    if ipv6 {
        rules.push(base(&["-A", chain, "-m", "frag", "-j", "RETURN"]));
    } else {
        rules.push(base(&["-A", chain, "-f", "-j", "RETURN"]));
    }
    let target = ["-j", "NFQUEUE", "--queue-num", &queue, "--queue-bypass"];
    let mut queued = |matches: &[&str]| {
        let mut rule = vec!["-A", chain];
        rule.extend(matches);
        rule.extend(target);
        rules.push(base(&rule));
    };
    match kind {
        Kind::Engine { reassembly: false } => {
            // Byte 0 of the TCP payload is 0x16 and byte 5 is 0x01. IPv4 finds the TCP header
            // from IHL; IPv6 only matches TCP as the first next header (no extension headers).
            let u32 = if ipv6 {
                "4>>8&0xFF=6&&52>>26&0x3C@40>>24=0x16&&52>>26&0x3C@45>>24=0x01"
            } else {
                "0>>22&0x3C@12>>26&0x3C@0>>24=0x16&&0>>22&0x3C@12>>26&0x3C@5>>24=0x01"
            };
            queued(&["-p", "tcp", "--dport", "443", "-m", "u32", "--u32", u32]);
        }
        Kind::Engine { reassembly: true } => {
            let bytes = format!("0:{}", REASSEMBLY_BYTES - 1);
            queued(&[
                "-p",
                "tcp",
                "--dport",
                "443",
                "-m",
                "connbytes",
                "--connbytes",
                &bytes,
                "--connbytes-dir",
                "original",
                "--connbytes-mode",
                "bytes",
            ]);
        }
        Kind::Dns => queued(&["-p", "udp", "--dport", "53"]),
    }
    rules.push(base(&["-I", "OUTPUT", "1", "-j", chain]));
    rules
}

/// Runs a rule tool with an empty environment. Errors carry the tool's first output line.
fn run(tool: &Path, arguments: &[&str], input: Option<&str>) -> Result<(), String> {
    let mut command = Command::new(tool);
    command
        .args(arguments)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let name = tool.file_name().and_then(|n| n.to_str()).unwrap_or("?");
    let mut child = command
        .spawn()
        .map_err(|error| format!("{name} çalıştırılamadı ({error})"))?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        let _ = stdin.write_all(input.as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("{name} beklenemedi ({error})"))?;
    if output.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&output.stderr);
    let line = message
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    let line: String = line.chars().take(200).collect();
    Err(format!("{name}: {}", line.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nft_engine_rules_match_every_tcp_header_length() {
        let rules = nft_ruleset(Kind::Engine { reassembly: false });
        assert!(rules
            .starts_with("add table inet tairadpi_engine\ndelete table inet tairadpi_engine\n"));
        assert!(rules.contains("meta mark & 0x10000000 != 0 return"));
        assert!(rules.contains("oifname \"lo\" return"));
        assert!(rules.contains("tcp doff 5 @th,160,8 0x16 @th,200,8 0x1 queue num 7701 bypass"));
        assert!(rules.contains("tcp doff 15 @th,480,8 0x16 @th,520,8 0x1 queue num 7701 bypass"));
        assert_eq!(rules.matches("queue num").count(), 11);
    }

    #[test]
    fn nft_reassembly_and_dns_rules() {
        let rules = nft_ruleset(Kind::Engine { reassembly: true });
        assert!(rules.contains("ct original bytes < 65536 queue num 7701 bypass"));
        let rules = nft_ruleset(Kind::Dns);
        assert!(rules.contains("table inet tairadpi_dns"));
        assert!(rules.contains("udp dport 53 queue num 7702 bypass"));
        assert!(!rules.contains("443"));
    }

    #[test]
    fn xtables_rules_build_the_chain_before_jumping_to_it() {
        for kind in [
            Kind::Engine { reassembly: false },
            Kind::Engine { reassembly: true },
            Kind::Dns,
        ] {
            for ipv6 in [false, true] {
                let rules = xtables_rules(kind, ipv6);
                assert_eq!(rules.first().unwrap()[3..], ["-N", kind.chain()]);
                assert_eq!(
                    rules.last().unwrap()[3..],
                    ["-I", "OUTPUT", "1", "-j", kind.chain()]
                );
                assert!(rules.iter().all(|r| r[..3] == ["-w", "-t", "mangle"]));
                let queued: Vec<_> = rules
                    .iter()
                    .filter(|r| r.contains(&"NFQUEUE".to_string()))
                    .collect();
                assert_eq!(queued.len(), 1);
                assert!(queued[0].contains(&kind.queue().to_string()));
                assert!(queued[0].contains(&"--queue-bypass".to_string()));
            }
        }
    }

    #[test]
    fn only_root_owned_tools_are_trusted() {
        assert!(!trusted(Path::new("/nonexistent/nft")));
        let directory = std::env::temp_dir().join(format!("taira-rules-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("nft");
        std::fs::write(&file, b"#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(!trusted(&file), "world-writable");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        let owned_by_root = std::fs::metadata(&file).unwrap().uid() == 0;
        assert_eq!(trusted(&file), owned_by_root);
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&directory);
    }
}
