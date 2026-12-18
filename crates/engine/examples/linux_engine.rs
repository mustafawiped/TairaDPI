//! Runs the Linux engine in the foreground for manual and integration tests (root only).
//! Usage: `linux_engine '<profile JSON>'`; it runs until stdin closes, then prints the
//! final counters as `key=value` lines.
#[cfg(target_os = "linux")]
fn main() {
    use std::io::BufRead;
    let profile = std::env::args()
        .nth(1)
        .map(|json| serde_json::from_str(&json).expect("profile JSON"))
        .unwrap_or_default();
    let mut engine = taira_engine::Engine::new(std::path::PathBuf::new());
    if let Err(error) = engine.start(&profile) {
        eprintln!("start failed: {error}");
        std::process::exit(1);
    }
    println!("started");
    for line in std::io::stdin().lock().lines() {
        if line.map_or(true, |line| line.trim() == "stop") {
            break;
        }
    }
    let status = engine.status();
    engine.stop();
    println!("phase={:?}", status.phase);
    println!("captured={}", status.captured);
    println!("split={}", status.split);
    println!("first_segment={}", status.first_segment);
    println!("reassembled={}", status.reassembled);
    println!("fake_sent={}", status.fake_sent);
    println!("errors={}", status.errors);
    println!("pending_flows={}", status.pending_flows);
}

#[cfg(not(target_os = "linux"))]
fn main() {}
