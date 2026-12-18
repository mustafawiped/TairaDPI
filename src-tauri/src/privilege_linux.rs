/// The desktop app never runs as root: the WebView would then run as root too.
/// Only the separately installed systemd service needs root.
pub fn require_standard_user() -> Result<(), &'static str> {
    // SAFETY: geteuid and getuid have no preconditions.
    if unsafe { libc::geteuid() } == 0 || unsafe { libc::getuid() } == 0 {
        return Err(
            "TairaDPI arayüzünü normal kullanıcı olarak açın; sudo ya da root kullanmayın. \
                    Yalnızca ayrı motor hizmetinin kurulumu root yetkisi gerektirir.",
        );
    }
    Ok(())
}

/// No message box toolkit is linked on Linux; the terminal or the desktop's log shows it.
pub fn show_startup_error(message: &str) {
    eprintln!("TairaDPI: {message}");
}
