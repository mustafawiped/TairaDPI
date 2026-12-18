//! Local acceptance-test client. Uses the same authenticated IPC as the desktop.
//! No driver loading, elevation, arbitrary filters or registry writes here.
#[cfg(any(windows, target_os = "linux"))]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(error) = execute().await {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(any(windows, target_os = "linux"))]
async fn execute() -> Result<(), String> {
    use taira_protocol::{call, Command, DnsProvider, FakeMode, Method, SplitAt, SplitOrder};
    let args: Vec<_> = std::env::args().skip(1).collect();
    let command = match args.as_slice() {
        [verb] if verb == "status" => Command::Status,
        [verb] if verb == "start" => Command::Start,
        [verb] if verb == "stop" => Command::Stop,
        [verb, profile] if verb == "profile" => {
            let (strategy, reassembly, mode) = match profile.as_str() {
                "sni" => ((SplitAt::Sni, SplitOrder::Normal), false, FakeMode::Off),
                "record" => ((SplitAt::Record1, SplitOrder::Normal), false, FakeMode::Off),
                "reassembly" => ((SplitAt::Sni, SplitOrder::Normal), true, FakeMode::Off),
                "wrong-sequence" => ((SplitAt::Sni, SplitOrder::Normal), true, FakeMode::WrongSequence),
                "ttl" => ((SplitAt::Sni, SplitOrder::Normal), true, FakeMode::Ttl),
                "reverse" => ((SplitAt::Record2, SplitOrder::Reverse), false, FakeMode::Off),
                "reverse-sni" => ((SplitAt::Sni, SplitOrder::Reverse), false, FakeMode::Off),
                "reverse-seq" => ((SplitAt::Record2, SplitOrder::Reverse), false, FakeMode::WrongSequence),
                "reverse-checksum" => ((SplitAt::Record2, SplitOrder::Reverse), false, FakeMode::WrongChecksum),
                "reverse-combined" => (
                    (SplitAt::Record2, SplitOrder::Reverse),
                    false,
                    FakeMode::SequenceAndChecksum,
                ),
                "reverse-ttl" => ((SplitAt::Record2, SplitOrder::Reverse), false, FakeMode::Ttl),
                _ => return Err("Profile: sni | record | reassembly | wrong-sequence | ttl | reverse | reverse-sni | reverse-seq | reverse-checksum | reverse-combined | reverse-ttl".into()),
            };
            let response = call(Command::Status).await?;
            if let Some(error) = response.error {
                return Err(error);
            }
            let mut settings = response.snapshot.settings;
            settings.method = Method::Manual;
            settings.manual.split_at = strategy.0;
            settings.manual.order = strategy.1;
            settings.manual.tcp_reassembly = reassembly;
            settings.manual.fake_mode = mode;
            Command::Configure(settings)
        }
        [verb] if verb == "auto" => {
            let response = call(Command::Status).await?;
            if let Some(error) = response.error {
                return Err(error);
            }
            let mut settings = response.snapshot.settings;
            settings.method = Method::Auto;
            Command::Configure(settings)
        }
        [verb, value] if verb == "autoconnect" => {
            let enabled = match value.as_str() {
                "on" => true,
                "off" => false,
                _ => return Err("autoconnect on|off".into()),
            };
            let response = call(Command::Status).await?;
            if let Some(error) = response.error {
                return Err(error);
            }
            let mut settings = response.snapshot.settings;
            settings.auto_connect = enabled;
            Command::Configure(settings)
        }
        [verb, provider] if verb == "dns" => {
            let provider = match provider.as_str() {
                "off" => DnsProvider::Off,
                "cloudflare" => DnsProvider::Cloudflare,
                "quad9" => DnsProvider::Quad9,
                "google" => DnsProvider::Google,
                _ => return Err("DNS: off | cloudflare | quad9 | google".into()),
            };
            let response = call(Command::Status).await?;
            if let Some(error) = response.error {
                return Err(error);
            }
            let mut settings = response.snapshot.settings;
            settings.dns = provider;
            Command::Configure(settings)
        }
        _ => {
            return Err(
                "Usage: control status | start | stop | auto | autoconnect <on|off> | dns <off|cloudflare|quad9|google> | profile <name>"
                    .into(),
            )
        }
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

#[cfg(not(any(windows, target_os = "linux")))]
fn main() {
    eprintln!("This acceptance-test client requires Windows.");
    std::process::exit(1);
}
