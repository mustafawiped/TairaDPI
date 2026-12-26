//! One-off address lookups over DoH, for the service's own test connections. They never use the
//! system resolver, whose answers the network may poison.
use crate::{
    doh::{DohClient, OnBind, TlsConnect},
    message::{answers, first_a, parse_query},
    resolver::QUERY_BUDGET,
    upstream::endpoints,
};
use std::net::Ipv4Addr;
use taira_protocol::DnsProvider;
use tokio::time::Instant;

const PROVIDERS: [DnsProvider; 3] = [
    DnsProvider::Cloudflare,
    DnsProvider::Quad9,
    DnsProvider::Google,
];

/// `preferred` first, then the others. `Off` prefers none.
fn order(preferred: DnsProvider) -> Vec<DnsProvider> {
    let mut order = PROVIDERS.to_vec();
    order.sort_by_key(|provider| *provider != preferred);
    order
}

/// Asks the providers in turn. Lookups on one value share their connections.
pub struct Lookup {
    clients: Vec<DohClient<TlsConnect>>,
}

impl Lookup {
    /// `on_bind` is told the local address of every connection before it opens; what it returns
    /// is dropped with this value.
    pub fn new(preferred: DnsProvider, on_bind: OnBind) -> Self {
        Self {
            clients: order(preferred)
                .into_iter()
                .map(|provider| {
                    DohClient::new(TlsConnect::marked(on_bind.clone()), endpoints(provider))
                })
                .collect(),
        }
    }

    /// The first IPv4 address of `name`. A provider without a usable answer within two seconds
    /// is followed by the next one.
    pub async fn ipv4(&self, name: &str) -> Option<Ipv4Addr> {
        let wire = a_query(name);
        let query = parse_query(&wire)?;
        for client in &self.clients {
            let answer = client.query(&wire, Instant::now() + QUERY_BUDGET).await;
            let address = answer
                .ok()
                .filter(|answer| answers(&query, answer))
                .and_then(|answer| first_a(&answer));
            if address.is_some() {
                return address;
            }
        }
        None
    }
}

/// A recursive A query for `name` with ID 0.
fn a_query(name: &str) -> Vec<u8> {
    let mut wire = vec![0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in name.split('.') {
        wire.push(label.len() as u8);
        wire.extend_from_slice(label.as_bytes());
    }
    wire.extend_from_slice(&[0, 0, 1, 0, 1]);
    wire
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_provider_is_asked_first_and_off_means_cloudflare() {
        use DnsProvider::*;
        assert_eq!(order(Off), [Cloudflare, Quad9, Google]);
        assert_eq!(order(Quad9), [Quad9, Cloudflare, Google]);
        assert_eq!(order(Google), [Google, Cloudflare, Quad9]);
    }

    #[test]
    fn the_query_is_a_plain_a_question() {
        let wire = a_query("discord.com");
        let query = parse_query(&wire).unwrap();
        assert_eq!((query.name.as_str(), query.qtype), ("discord.com", 1));
        assert_eq!((query.qclass, query.id), (1, 0));
    }

    /// The engine must know the port before the first packet leaves, and until the lookup ends.
    #[tokio::test]
    async fn connections_are_marked_before_they_open() {
        use std::{net::SocketAddr, sync::Arc};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (marked, marks) = std::sync::mpsc::channel::<SocketAddr>();
        let alive = Arc::new(());
        let token = Arc::clone(&alive);
        let connector = TlsConnect::marked(Arc::new(move |local| {
            marked.send(local).unwrap();
            Box::new(Arc::clone(&token))
        }));
        let stream = connector.open(server.local_addr().unwrap()).await.unwrap();
        assert_eq!(
            marks.recv().unwrap().port(),
            stream.local_addr().unwrap().port()
        );
        assert_eq!(Arc::strong_count(&alive), 3);
        drop(connector);
        assert_eq!(Arc::strong_count(&alive), 1);
    }

    /// The first A record is found behind a CNAME; a cut message gives none.
    #[test]
    fn the_first_a_record_is_read_behind_a_cname() {
        let mut answer = a_query("a.test");
        answer[2..4].copy_from_slice(&[0x81, 0x80]);
        answer[7] = 2;
        // a.test CNAME (pointer to the question name), then A 192.0.2.7.
        answer.extend_from_slice(&[0xc0, 12, 0, 5, 0, 1, 0, 0, 0, 60, 0, 2, 0xc0, 12]);
        answer.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 192, 0, 2, 7]);
        assert_eq!(first_a(&answer), Some(Ipv4Addr::new(192, 0, 2, 7)));
        for len in 0..answer.len() {
            assert_eq!(first_a(&answer[..len]), None, "{len}");
        }
    }
}
