//! Empties the system DNS cache on Linux, so the names it holds are looked up again. Only
//! systemd-resolved keeps a system-wide cache on most distributions; without it there is
//! nothing to flush.
use std::{
    os::unix::fs::MetadataExt,
    path::Path,
    process::{Command, Stdio},
};

/// Runs `resolvectl flush-caches` from a root-owned system directory. False when resolvectl is
/// not installed, systemd-resolved is not running, or the flush fails.
pub(crate) fn flush_resolver_cache() -> bool {
    let Some(resolvectl) = ["/usr/bin/resolvectl", "/bin/resolvectl"]
        .into_iter()
        .map(Path::new)
        .find(|path| {
            std::fs::metadata(path)
                .is_ok_and(|m| m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0)
        })
    else {
        return false;
    };
    Command::new(resolvectl)
        .arg("flush-caches")
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
