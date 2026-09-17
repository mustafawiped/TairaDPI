//! Local acceptance-test client. Uses the same authenticated IPC as the desktop.
//! No driver loading, elevation, arbitrary filters or registry writes here.
#[cfg(windows)]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(error) = execute().await {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
async fn execute() -> Result<(), String> {
    use taira_protocol::{call, Command, FakeMode, Strategy};
    let args: Vec<_> = std::env::args().skip(1).collect();
    let command = match args.as_slice() {
        [verb] if verb == "status" => Command::Status,
        [verb] if verb == "start" => Command::Start,
        [verb] if verb == "stop" => Command::Stop,
        [verb, profile] if verb == "profile" => {
            let (strategy, reassembly, mode) = match profile.as_str() {
                "sni" => (Strategy::SniSplit, false, FakeMode::Off),
                "record" => (Strategy::TlsRecordSplit, false, FakeMode::Off),
                "reassembly" => (Strategy::SniSplit, true, FakeMode::Off),
                "wrong-sequence" => (Strategy::SniSplit, true, FakeMode::WrongSequence),
                "ttl" => (Strategy::SniSplit, true, FakeMode::Ttl),
                "reverse" => (Strategy::ReverseTlsSplit, false, FakeMode::Off),
                "reverse-sni" => (Strategy::ReverseSniSplit, false, FakeMode::Off),
                "reverse-seq" => (Strategy::ReverseTlsSplit, false, FakeMode::WrongSequence),
                "reverse-checksum" => (Strategy::ReverseTlsSplit, false, FakeMode::WrongChecksum),
                "reverse-combined" => (
                    Strategy::ReverseTlsSplit,
                    false,
                    FakeMode::SequenceAndChecksum,
                ),
                "reverse-ttl" => (Strategy::ReverseTlsSplit, false, FakeMode::Ttl),
                _ => return Err("Profile: sni | record | reassembly | wrong-sequence | ttl | reverse | reverse-sni | reverse-seq | reverse-checksum | reverse-combined | reverse-ttl".into()),
            };
            let response = call(Command::Status).await?;
            if let Some(error) = response.error {
                return Err(error);
            }
            let mut settings = response.snapshot.settings;
            settings.strategy = strategy;
            settings.tcp_reassembly = reassembly;
            settings.fake_mode = mode;
            Command::Configure(settings)
        }
        _ => return Err("Usage: control status | start | stop | profile <name>".into()),
    };
    let response = call(command).await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&response).map_err(|e| e.to_string())?
    );
    if let Some(error) = response.error {
        return Err(error);
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This acceptance-test client requires Windows.");
    std::process::exit(1);
}
