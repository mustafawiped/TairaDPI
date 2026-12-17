//! Runs the DNS guard in the foreground for manual and integration tests (root only).
//! Usage: `linux_dns [cloudflare|quad9|google]`; it runs until stdin closes, then prints the
//! final status.
#[cfg(target_os = "linux")]
fn main() {
    use std::io::BufRead;
    use taira_protocol::DnsProvider;
    let provider = match std::env::args().nth(1).as_deref() {
        Some("quad9") => DnsProvider::Quad9,
        Some("google") => DnsProvider::Google,
        _ => DnsProvider::Cloudflare,
    };
    let guard = match taira_dns::Guard::start(std::path::Path::new(""), provider) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("start failed: {error}");
            std::process::exit(1);
        }
    };
    println!("started");
    for line in std::io::stdin().lock().lines() {
        if line.map_or(true, |line| line.trim() == "stop") {
            break;
        }
    }
    println!("{:?}", guard.status());
    guard.stop();
}

#[cfg(not(target_os = "linux"))]
fn main() {}
