//! The real test connections: a verified TLS handshake with each fixed site, from a port whose
//! engine rule is set before the connection opens. No request is sent.
use super::tuner::{Event, Hello, Lab, Probe, CONTROL, TARGETS};
use rustls::{client::Resumption, pki_types::ServerName, ClientConfig};
use std::{
    collections::HashMap,
    io,
    net::{Ipv4Addr, SocketAddr},
    sync::{mpsc, Arc},
    time::Duration,
};
use taira_dns::lookup::Lookup;
use taira_engine::probe::{ProbeRules, Rule};
use taira_protocol::DnsProvider;
use tokio::{
    net::TcpSocket,
    sync::oneshot,
    task::JoinSet,
    time::{timeout, Instant},
};
use tokio_rustls::TlsConnector;

const HTTPS_PORT: u16 = 443;
/// Limit for the TCP connect, and again for the handshake.
const WAIT: Duration = Duration::from_secs(2);
/// Unknown ALPN names that grow a ClientHello past one segment; servers skip them (RFC 7301).
const PADDING_NAMES: usize = 6;

pub(crate) struct Network {
    rules: Arc<ProbeRules>,
    addresses: HashMap<&'static str, Ipv4Addr>,
    small: Arc<ClientConfig>,
    large: Arc<ClientConfig>,
    events: mpsc::Sender<Event>,
}

impl Network {
    /// Looks up every site over DoH. The engine leaves these connections alone, or a profile
    /// that does not work on this network could keep it from being replaced. A site without an address fails its probes.
    pub(crate) async fn prepare(
        rules: Arc<ProbeRules>,
        provider: DnsProvider,
        events: mpsc::Sender<Event>,
    ) -> Self {
        let marks = Arc::clone(&rules);
        let on_bind = Arc::new(move |local| {
            let hold = marks.hold(local, Rule::Untouched);
            Box::new(hold) as Box<dyn Send>
        });
        let lookup = Arc::new(Lookup::new(provider, on_bind));
        let mut lookups = JoinSet::new();
        for host in [CONTROL].into_iter().chain(TARGETS) {
            let lookup = Arc::clone(&lookup);
            lookups.spawn(async move { Some((host, lookup.ipv4(host).await?)) });
        }
        Self {
            rules,
            addresses: lookups.join_all().await.into_iter().flatten().collect(),
            small: config(Hello::Small),
            large: config(Hello::Large),
            events,
        }
    }
}

fn config(hello: Hello) -> Arc<ClientConfig> {
    let mut config = ClientConfig::clone(&taira_dns::tls_config());
    // A resumed handshake sends another ClientHello, so every try starts afresh.
    config.resumption = Resumption::disabled();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    if hello == Hello::Large {
        config
            .alpn_protocols
            .extend((0..PADDING_NAMES).map(|index| vec![b'a' + index as u8; 255]));
    }
    Arc::new(config)
}

impl Lab for Network {
    async fn probe(&self, probe: Probe) -> Option<Duration> {
        let address = *self.addresses.get(probe.host)?;
        let config = match probe.hello {
            Hello::Small => &self.small,
            Hello::Large => &self.large,
        };
        let mut config = ClientConfig::clone(config);
        config.enable_sni = probe.named;
        let name = ServerName::try_from(probe.host).ok()?;

        let socket = TcpSocket::new_v4().ok()?;
        socket.bind((Ipv4Addr::UNSPECIFIED, 0).into()).ok()?;
        // Declared before the stream, so the rule outlives the connection.
        let _rule = self.rules.hold(socket.local_addr().ok()?, probe.rule);
        let tcp = timeout(
            WAIT,
            socket.connect(SocketAddr::from((address, HTTPS_PORT))),
        )
        .await
        .ok()?
        .ok()?;
        let _ = tcp.set_nodelay(true);
        let since = Instant::now();
        let handshake = TlsConnector::from(Arc::new(config)).connect(name, tcp);
        match timeout(WAIT, handshake).await.ok()? {
            Ok(_) => Some(since.elapsed()),
            // Without a name a server may refuse, or show another certificate. It still answered,
            // which is all the baseline asks; a named site must prove who it is.
            Err(error) if !probe.named && error.kind() == io::ErrorKind::InvalidData => {
                Some(since.elapsed())
            }
            Err(_) => None,
        }
    }

    async fn reassemble(&self, on: bool) -> bool {
        let (reply, restarted) = oneshot::channel();
        self.events.send(Event::Reassemble(on, reply)).is_ok() && restarted.await.unwrap_or(false)
    }

    fn step(&self, step: u8) {
        let _ = self.events.send(Event::Step(step));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes rustls would send first.
    fn hello(size: Hello, host: &'static str) -> Vec<u8> {
        let name = ServerName::try_from(host).unwrap();
        let mut client = rustls::ClientConnection::new(config(size), name).unwrap();
        let mut bytes = Vec::new();
        client.write_tls(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn hello_sizes_match_one_and_two_segments() {
        for host in [CONTROL].into_iter().chain(TARGETS) {
            let small = hello(Hello::Small, host).len();
            assert!(small < 1200, "{host}: {small}");
            let large = hello(Hello::Large, host).len();
            assert!((1500..2700).contains(&large), "{host}: {large}");
        }
    }

    /// Prints what this network does to each site. The engine has no part in it: the rules here
    /// reach no driver, so an engine that runs on this computer applies its own profile.
    #[tokio::test]
    #[ignore = "opens connections to the fixed test sites"]
    async fn live_sites_answer_both_hello_sizes() {
        let (events, _receiver) = mpsc::channel();
        let lab = Network::prepare(Arc::default(), DnsProvider::Cloudflare, events).await;
        assert_eq!(lab.addresses.len(), 1 + TARGETS.len());
        for host in [CONTROL].into_iter().chain(TARGETS) {
            for hello in [Hello::Small, Hello::Large] {
                for named in [false, true] {
                    let probe = Probe {
                        host,
                        named,
                        hello,
                        rule: Rule::Untouched,
                    };
                    let time = lab.probe(probe).await;
                    println!("{host} {hello:?} named={named}: {time:?}");
                    if !named || host == CONTROL {
                        assert!(time.is_some(), "{host} {hello:?} named={named}");
                    }
                }
            }
        }
    }
}
