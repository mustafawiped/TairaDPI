//! DNS over HTTPS (RFC 8484) on one shared HTTP/2 connection, addressed by IP without SNI.
use crate::upstream::UpstreamError;
use bytes::Bytes;
use h2::client::SendRequest;
use http::header::{ACCEPT, CONTENT_LENGTH, CONTENT_TYPE};
use http::{Method, Request, StatusCode, Uri};
use rustls::pki_types::ServerName;
use std::future::{poll_fn, Future};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError};
use std::task::Poll;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpSocket, TcpStream};
use tokio::sync::{Mutex, MutexGuard};
use tokio::time::error::Elapsed;
use tokio::time::{timeout_at, Instant};
use tokio_rustls::TlsConnector;

const MESSAGE: &str = "application/dns-message";
const MAX_BODY: usize = 65535;
const HTTPS_PORT: u16 = 443;
/// A connection idle for longer is not trusted to still be open.
const IDLE: Duration = Duration::from_secs(60);
/// Longest wait for an answer on a connection that is already open.
const REUSE_WAIT: Duration = Duration::from_secs(1);
/// Time each address gets before the next one is tried alongside it.
const CONNECT_STAGGER: Duration = Duration::from_millis(500);

/// Why a DoH query got no answer. Only `Timeout` means the request went out and its answer did
/// not come by the deadline; every other variant is a transport failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DohError {
    /// No connection: every address failed, or none connected before the deadline.
    Connect,
    Tls,
    Protocol,
    Status(u16),
    Timeout,
}

impl From<DohError> for UpstreamError {
    /// Only a response timeout is not a transport failure.
    fn from(error: DohError) -> Self {
        match error {
            DohError::Timeout => UpstreamError::Timeout,
            DohError::Connect | DohError::Tls | DohError::Protocol | DohError::Status(_) => {
                UpstreamError::Transport
            }
        }
    }
}

/// The `:authority` for `address`; IPv6 goes in brackets.
pub(crate) fn authority(address: IpAddr) -> String {
    match address {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    }
}

/// ring provider, safe default TLS versions, webpki-roots anchors and ALPN `h2` only.
pub fn tls_config() -> Arc<rustls::ClientConfig> {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    // ring is required: aws-lc-rs needs cmake and nasm to build. rustls deprecates the ring
    // provider only because it lacks post-quantum key exchange.
    #[expect(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("ring supports the default TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec()];
    Arc::new(config)
}

/// One HTTP/2 connection. Clones share it, so requests from clones run in parallel.
#[derive(Clone)]
pub(crate) struct DohConnection {
    sender: SendRequest<Bytes>,
    uri: Uri,
    /// Shared by every clone.
    liveness: Arc<Liveness>,
}

/// What the requests on one connection have shown about it.
#[derive(Default)]
struct Liveness {
    /// Set once the connection is no longer trusted; it is then replaced.
    failed: AtomicBool,
    /// Requests on the connection that got their answer. Only compared, so wrapping is harmless.
    answered: AtomicUsize,
}

impl Liveness {
    fn answered(&self) -> usize {
        self.answered.load(Ordering::Relaxed)
    }

    fn fail(&self) {
        self.failed.store(true, Ordering::Relaxed);
    }

    /// The result of a request awaited to its deadline; `seen` is [`Self::answered`] from when
    /// it was sent. An error fails the connection, and so does silence while no other request
    /// on it got an answer either. Silence on a connection that answered others is only slow.
    fn settle(
        &self,
        seen: usize,
        result: Result<Result<Vec<u8>, DohError>, Elapsed>,
    ) -> Result<Vec<u8>, DohError> {
        match result {
            Ok(Ok(message)) => Ok(message),
            Ok(Err(error)) => {
                self.fail();
                Err(error)
            }
            Err(_) => {
                if self.answered() == seen {
                    self.fail();
                }
                Err(DohError::Timeout)
            }
        }
    }
}

impl DohConnection {
    /// Starts HTTP/2 on `io`; a spawned task drives the connection until it closes.
    pub(crate) async fn handshake<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
        io: S,
        address: IpAddr,
    ) -> Result<Self, DohError> {
        let uri = Uri::try_from(format!("https://{}/dns-query", authority(address)))
            .map_err(|_| DohError::Protocol)?;
        let (sender, connection) = h2::client::Builder::new()
            .enable_push(false)
            .handshake(io)
            .await
            .map_err(|_| DohError::Protocol)?;
        tokio::spawn(connection);
        Ok(Self {
            sender,
            uri,
            liveness: Arc::default(),
        })
    }

    /// Sends `wire` as an RFC 8484 POST and returns the DNS message in the response body.
    pub(crate) async fn query(&mut self, wire: &[u8]) -> Result<Vec<u8>, DohError> {
        let request = Request::builder()
            .method(Method::POST)
            .uri(self.uri.clone())
            .header(CONTENT_TYPE, MESSAGE)
            .header(ACCEPT, MESSAGE)
            .header(CONTENT_LENGTH, wire.len())
            .body(())
            .map_err(|_| DohError::Protocol)?;
        poll_fn(|cx| self.sender.poll_ready(cx))
            .await
            .map_err(|_| DohError::Protocol)?;
        let (response, mut request_body) = self
            .sender
            .send_request(request, false)
            .map_err(|_| DohError::Protocol)?;
        request_body
            .send_data(Bytes::copy_from_slice(wire), true)
            .map_err(|_| DohError::Protocol)?;
        let response = response.await.map_err(|_| DohError::Protocol)?;
        if response.status() != StatusCode::OK {
            return Err(DohError::Status(response.status().as_u16()));
        }
        let content_type = response.headers().get(CONTENT_TYPE);
        if content_type.map(|value| value.as_bytes()) != Some(MESSAGE.as_bytes()) {
            return Err(DohError::Protocol);
        }
        let mut body = response.into_body();
        let mut message = Vec::new();
        while let Some(chunk) = body.data().await {
            let chunk = chunk.map_err(|_| DohError::Protocol)?;
            if message.len() + chunk.len() > MAX_BODY {
                return Err(DohError::Protocol);
            }
            message.extend_from_slice(&chunk);
            let _ = body.flow_control().release_capacity(chunk.len());
        }
        self.liveness.answered.fetch_add(1, Ordering::Relaxed);
        Ok(message)
    }
}

/// Opens a DoH connection to one address.
pub(crate) trait Connect: Send + Sync + 'static {
    fn connect(
        &self,
        address: IpAddr,
    ) -> impl Future<Output = Result<DohConnection, DohError>> + Send;
}

/// TCP to port 443, then TLS checked against the IP address itself (so no SNI), then HTTP/2.
pub(crate) struct TlsConnect {
    tls: TlsConnector,
    /// Told the local address of every connection before it opens.
    on_bind: Option<OnBind>,
    /// What `on_bind` returned, kept as long as the connections may be in use.
    held: std::sync::Mutex<Vec<Box<dyn Send>>>,
}

/// Marks a connection by its local address until the returned value is dropped.
pub type OnBind = Arc<dyn Fn(SocketAddr) -> Box<dyn Send> + Send + Sync>;

impl TlsConnect {
    pub(crate) fn new() -> Self {
        Self {
            tls: TlsConnector::from(tls_config()),
            on_bind: None,
            held: Default::default(),
        }
    }

    pub(crate) fn marked(on_bind: OnBind) -> Self {
        Self {
            on_bind: Some(on_bind),
            ..Self::new()
        }
    }

    pub(crate) async fn open(&self, address: SocketAddr) -> io::Result<TcpStream> {
        let Some(on_bind) = &self.on_bind else {
            return TcpStream::connect(address).await;
        };
        let (socket, any): (_, IpAddr) = match address {
            SocketAddr::V4(_) => (TcpSocket::new_v4()?, Ipv4Addr::UNSPECIFIED.into()),
            SocketAddr::V6(_) => (TcpSocket::new_v6()?, Ipv6Addr::UNSPECIFIED.into()),
        };
        socket.bind((any, 0).into())?;
        let hold = on_bind(socket.local_addr()?);
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(hold);
        socket.connect(address).await
    }
}

impl Connect for TlsConnect {
    async fn connect(&self, address: IpAddr) -> Result<DohConnection, DohError> {
        let tcp = self
            .open(SocketAddr::new(address, HTTPS_PORT))
            .await
            .map_err(|_| DohError::Connect)?;
        let _ = tcp.set_nodelay(true);
        let name = ServerName::IpAddress(address.into());
        let tls = self
            .tls
            .connect(name, tcp)
            .await
            .map_err(|_| DohError::Tls)?;
        if tls.get_ref().1.alpn_protocol() != Some(&b"h2"[..]) {
            return Err(DohError::Tls);
        }
        DohConnection::handshake(tls, address).await
    }
}

type Shared = Option<(DohConnection, Instant)>;
/// One connect in flight while a connection is established.
type Attempt<'a> = Pin<Box<dyn Future<Output = Result<DohConnection, DohError>> + Send + 'a>>;

/// DoH over one shared connection, replaced when it fails, stalls or sits idle.
pub(crate) struct DohClient<C: Connect> {
    connector: C,
    endpoints: &'static [IpAddr],
    /// The connection and when it was last handed out. Locked only to pick or establish one.
    shared: Mutex<Shared>,
}

impl<C: Connect> DohClient<C> {
    pub(crate) fn new(connector: C, endpoints: &'static [IpAddr]) -> Self {
        Self {
            connector,
            endpoints,
            shared: Mutex::new(None),
        }
    }

    #[cfg(test)]
    pub(crate) fn connector(&self) -> &C {
        &self.connector
    }

    /// Sends `wire` on the shared connection, or on a new one when there is none.
    ///
    /// On a reused connection the answer is awaited for `min(REUSE_WAIT, remaining)`. If it has
    /// not come and no other request on the connection got an answer since this one was sent,
    /// the connection is dropped and the query is sent once more on a new connection. If another
    /// request did get one, the connection is alive and this request is awaited to `deadline`.
    ///
    /// `Timeout` means the request went out but its answer did not come by `deadline`. Every
    /// other error is a transport failure; no connection before `deadline` is `Connect`.
    pub(crate) async fn query(&self, wire: &[u8], deadline: Instant) -> Result<Vec<u8>, DohError> {
        let reused = usable(&mut *self.lock(deadline).await?);
        if let Some(mut connection) = reused {
            let liveness = Arc::clone(&connection.liveness);
            let seen = liveness.answered();
            let wait = deadline.min(Instant::now() + REUSE_WAIT);
            let request = connection.query(wire);
            tokio::pin!(request);
            match timeout_at(wait, &mut request).await {
                Ok(Ok(message)) => return Ok(message),
                Err(_) if liveness.answered() != seen => {
                    return liveness.settle(seen, timeout_at(deadline, request).await);
                }
                // The wait took the rest of the budget: no time is left for a new connection.
                Err(_) if wait == deadline => {
                    liveness.fail();
                    return Err(DohError::Timeout);
                }
                _ => liveness.fail(),
            }
        }
        let mut connection = {
            let mut shared = self.lock(deadline).await?;
            match usable(&mut shared) {
                Some(connection) => connection,
                None => {
                    let connection = self.establish(deadline).await?;
                    *shared = Some((connection.clone(), Instant::now()));
                    connection
                }
            }
        };
        let liveness = Arc::clone(&connection.liveness);
        let seen = liveness.answered();
        liveness.settle(seen, timeout_at(deadline, connection.query(wire)).await)
    }

    /// Waits for the slot, which is held long only while a connection is established. Waiting
    /// past `deadline` therefore means no connection came in time: `Connect`.
    async fn lock(&self, deadline: Instant) -> Result<MutexGuard<'_, Shared>, DohError> {
        timeout_at(deadline, self.shared.lock())
            .await
            .map_err(|_| DohError::Connect)
    }

    /// Starts a connect to each endpoint in order: the next one starts when the one before it
    /// fails or [`CONNECT_STAGGER`] passes, whichever is first. Started attempts race on until
    /// `deadline`; the first connection wins and the others are dropped.
    async fn establish(&self, deadline: Instant) -> Result<DohConnection, DohError> {
        let mut addresses = self.endpoints.iter();
        let mut attempts: Vec<Option<Attempt<'_>>> = Vec::with_capacity(self.endpoints.len());
        let mut error = DohError::Connect;
        let stagger = tokio::time::sleep(CONNECT_STAGGER);
        tokio::pin!(stagger);
        let race = poll_fn(|cx| loop {
            for slot in &mut attempts {
                if let Some(attempt) = slot {
                    match attempt.as_mut().poll(cx) {
                        Poll::Ready(Ok(connection)) => return Poll::Ready(Ok(connection)),
                        Poll::Ready(Err(failure)) => {
                            error = failure;
                            *slot = None;
                        }
                        Poll::Pending => {}
                    }
                }
            }
            if addresses.as_slice().is_empty() {
                if attempts.iter().all(Option::is_none) {
                    return Poll::Ready(Err(error));
                }
                return Poll::Pending;
            }
            let latest_failed = attempts.last().is_none_or(Option::is_none);
            if !latest_failed && stagger.as_mut().poll(cx).is_pending() {
                return Poll::Pending;
            }
            if let Some(&address) = addresses.next() {
                attempts.push(Some(Box::pin(self.connector.connect(address))));
                stagger.as_mut().reset(Instant::now() + CONNECT_STAGGER);
            }
        });
        timeout_at(deadline, race)
            .await
            .unwrap_or(Err(DohError::Connect))
    }
}

/// A clone of the shared connection, unless it failed or sat idle too long; then it is dropped.
fn usable(shared: &mut Shared) -> Option<DohConnection> {
    let now = Instant::now();
    match shared {
        Some((connection, used))
            if !connection.liveness.failed.load(Ordering::Relaxed)
                && now.saturating_duration_since(*used) <= IDLE =>
        {
            *used = now;
            Some(connection.clone())
        }
        _ => {
            *shared = None;
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolver::QUERY_BUDGET;
    use crate::upstream::endpoints;
    use h2::server::SendResponse;
    use std::collections::VecDeque;
    use std::sync::atomic::AtomicUsize;
    use std::task::{ready, Poll};
    use taira_protocol::DnsProvider;
    use tokio::io::DuplexStream;
    use tokio::task::JoinHandle;

    /// `discord.com A` with ID 0.
    const QUERY: &[u8] = b"\0\0\x01\0\0\x01\0\0\0\0\0\0\x07discord\x03com\0\0\x01\0\x01";
    /// Its answer: one A record with TTL 60.
    const ANSWER: &[u8] = b"\0\0\x81\x80\0\x01\0\x01\0\0\0\0\x07discord\x03com\0\0\x01\0\x01\
        \xc0\x0c\0\x01\0\x01\0\0\0\x3c\0\x04\xc0\0\x02\x01";

    enum Reply {
        Answer(Vec<u8>),
        Status(u16),
        ContentType(&'static str),
        /// Never answers; the stream and the connection stay open.
        Stall,
        /// Answers after the delay; later requests are served meanwhile.
        Late(Duration, Vec<u8>),
    }

    type Seen = Vec<(http::request::Parts, Vec<u8>)>;

    /// Sends one whole response. Errors are ignored: the client may have given up on the request.
    fn respond_with(
        mut respond: SendResponse<Bytes>,
        status: u16,
        content_type: &str,
        payload: Vec<u8>,
    ) {
        let response = http::Response::builder()
            .status(status)
            .header(CONTENT_TYPE, content_type)
            .body(())
            .unwrap();
        if let Ok(mut stream) = respond.send_response(response, false) {
            let _ = stream.send_data(payload.into(), true);
        }
    }

    /// Serves HTTP/2 on `io`, answering each request with the next reply. The handle yields the
    /// recorded requests once every reply is used; the connection stays open after that.
    fn spawn_server(io: DuplexStream, replies: Vec<Reply>) -> JoinHandle<Seen> {
        tokio::spawn(async move {
            let mut connection = h2::server::handshake(io).await.unwrap();
            let (mut seen, mut stalled) = (Vec::new(), Vec::new());
            for reply in replies {
                let Some(Ok((request, respond))) = connection.accept().await else {
                    break;
                };
                let (parts, mut body) = request.into_parts();
                let mut bytes = Vec::new();
                // The body only arrives while the connection is driven.
                poll_fn(|cx| {
                    let _ = connection.poll_closed(cx);
                    while let Some(Ok(chunk)) = ready!(body.poll_data(cx)) {
                        let _ = body.flow_control().release_capacity(chunk.len());
                        bytes.extend_from_slice(&chunk);
                    }
                    Poll::Ready(())
                })
                .await;
                seen.push((parts, bytes));
                match reply {
                    Reply::Answer(answer) => respond_with(respond, 200, MESSAGE, answer),
                    Reply::Status(status) => respond_with(respond, status, MESSAGE, Vec::new()),
                    Reply::ContentType(content_type) => {
                        respond_with(respond, 200, content_type, ANSWER.to_vec())
                    }
                    Reply::Stall => stalled.push(respond),
                    Reply::Late(delay, answer) => {
                        tokio::spawn(async move {
                            tokio::time::sleep(delay).await;
                            respond_with(respond, 200, MESSAGE, answer);
                        });
                    }
                }
            }
            tokio::spawn(async move {
                while let Some(Ok(_)) = connection.accept().await {}
                drop(stalled);
            });
            seen
        })
    }

    /// Connects to in-memory servers, one script of replies per connection.
    struct ScriptedConnect {
        scripts: std::sync::Mutex<VecDeque<Vec<Reply>>>,
        /// Addresses whose connect never completes, like a SYN that gets no answer.
        stalled: Vec<IpAddr>,
        /// Addresses whose connect fails at once, like a refused SYN.
        refused: Vec<IpAddr>,
        connects: AtomicUsize,
    }

    impl ScriptedConnect {
        fn new(scripts: impl IntoIterator<Item = Vec<Reply>>) -> Self {
            Self {
                scripts: std::sync::Mutex::new(scripts.into_iter().collect()),
                stalled: Vec::new(),
                refused: Vec::new(),
                connects: AtomicUsize::new(0),
            }
        }

        fn stalling(mut self, address: &str) -> Self {
            self.stalled.push(address.parse().unwrap());
            self
        }

        fn refusing(mut self, address: &str) -> Self {
            self.refused.push(address.parse().unwrap());
            self
        }

        fn connects(&self) -> usize {
            self.connects.load(Ordering::SeqCst)
        }
    }

    impl Connect for ScriptedConnect {
        async fn connect(&self, address: IpAddr) -> Result<DohConnection, DohError> {
            self.connects.fetch_add(1, Ordering::SeqCst);
            if self.stalled.contains(&address) {
                return std::future::pending().await;
            }
            if self.refused.contains(&address) {
                return Err(DohError::Connect);
            }
            let script = self.scripts.lock().unwrap().pop_front();
            let (client, server) = tokio::io::duplex(64 * 1024);
            drop(spawn_server(server, script.ok_or(DohError::Connect)?));
            DohConnection::handshake(client, address).await
        }
    }

    #[test]
    fn authority_and_tls_settings() {
        assert_eq!(authority("1.1.1.1".parse().unwrap()), "1.1.1.1");
        assert_eq!(
            authority("2606:4700:4700::1111".parse().unwrap()),
            "[2606:4700:4700::1111]"
        );
        assert_eq!(tls_config().alpn_protocols, vec![b"h2".to_vec()]);
    }

    #[tokio::test]
    async fn post_request_carries_rfc8484_headers() {
        let (client, server) = tokio::io::duplex(64 * 1024);
        let seen = spawn_server(server, vec![Reply::Answer(ANSWER.to_vec())]);
        let address = "2606:4700:4700::1111".parse().unwrap();
        let mut connection = DohConnection::handshake(client, address).await.unwrap();
        assert_eq!(connection.query(QUERY).await.unwrap(), ANSWER);
        let (parts, body) = seen.await.unwrap().remove(0);
        assert_eq!(parts.method, http::Method::POST);
        assert_eq!(parts.uri.path(), "/dns-query");
        assert_eq!(
            parts.uri.authority().unwrap().as_str(),
            "[2606:4700:4700::1111]"
        );
        assert_eq!(parts.headers["content-type"], "application/dns-message");
        assert_eq!(parts.headers["accept"], "application/dns-message");
        assert_eq!(
            parts.headers["content-length"],
            QUERY.len().to_string().as_str()
        );
        assert_eq!(body, QUERY);
    }

    #[tokio::test]
    async fn non_200_or_wrong_content_type_is_an_error() {
        let (client, server) = tokio::io::duplex(64 * 1024);
        let _server = spawn_server(
            server,
            vec![Reply::Status(400), Reply::ContentType("text/html")],
        );
        let address = "1.1.1.1".parse().unwrap();
        let mut connection = DohConnection::handshake(client, address).await.unwrap();
        assert_eq!(connection.query(QUERY).await, Err(DohError::Status(400)));
        assert_eq!(connection.query(QUERY).await, Err(DohError::Protocol));
    }

    #[tokio::test]
    async fn body_over_65535_bytes_is_an_error() {
        let (client, server) = tokio::io::duplex(64 * 1024);
        let _server = spawn_server(
            server,
            vec![Reply::Answer(vec![0; 65535]), Reply::Answer(vec![0; 65536])],
        );
        let address = "1.1.1.1".parse().unwrap();
        let mut connection = DohConnection::handshake(client, address).await.unwrap();
        let first = connection.query(QUERY).await;
        assert_eq!(first.map(|body| body.len()), Ok(65535));
        assert_eq!(connection.query(QUERY).await, Err(DohError::Protocol));
    }

    #[tokio::test(start_paused = true)]
    async fn stalled_connection_is_replaced_within_budget() {
        // Connection 1 answers once, then never again; connection 2 answers.
        let connector = ScriptedConnect::new([
            vec![Reply::Answer(ANSWER.to_vec()), Reply::Stall],
            vec![Reply::Answer(ANSWER.to_vec())],
        ]);
        let client = DohClient::new(connector, endpoints(DnsProvider::Cloudflare));
        client
            .query(QUERY, Instant::now() + QUERY_BUDGET)
            .await
            .unwrap();
        let started = Instant::now();
        client.query(QUERY, started + QUERY_BUDGET).await.unwrap();
        assert!(started.elapsed() >= Duration::from_secs(1) && started.elapsed() < QUERY_BUDGET);
        assert_eq!(client.connector().connects(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn idle_connection_is_not_reused_after_60_seconds() {
        // Reusing connection 1 would stall for a second; only a fresh connection costs no time.
        let connector = ScriptedConnect::new([
            vec![Reply::Answer(ANSWER.to_vec()), Reply::Stall],
            vec![Reply::Answer(ANSWER.to_vec())],
        ]);
        let client = DohClient::new(connector, endpoints(DnsProvider::Cloudflare));
        client
            .query(QUERY, Instant::now() + QUERY_BUDGET)
            .await
            .unwrap();
        tokio::time::advance(Duration::from_secs(61)).await;
        let started = Instant::now();
        assert_eq!(
            client.query(QUERY, started + QUERY_BUDGET).await.unwrap(),
            ANSWER
        );
        assert_eq!(started.elapsed(), Duration::ZERO);
        assert_eq!(client.connector().connects(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_stalled_first_address_does_not_block_the_next() {
        let connector =
            ScriptedConnect::new([vec![Reply::Answer(ANSWER.to_vec())]]).stalling("1.1.1.1");
        let client = DohClient::new(connector, endpoints(DnsProvider::Cloudflare));
        let started = Instant::now();
        assert_eq!(
            client.query(QUERY, started + QUERY_BUDGET).await,
            Ok(ANSWER.to_vec())
        );
        assert!(started.elapsed() >= CONNECT_STAGGER && started.elapsed() < QUERY_BUDGET);
        assert_eq!(client.connector().connects(), 2);

        // Both IPv4 addresses stalled: IPv6 starts one stagger after the second.
        let connector = ScriptedConnect::new([vec![Reply::Answer(ANSWER.to_vec())]])
            .stalling("1.1.1.1")
            .stalling("1.0.0.1");
        let client = DohClient::new(connector, endpoints(DnsProvider::Cloudflare));
        let started = Instant::now();
        assert_eq!(
            client.query(QUERY, started + QUERY_BUDGET).await,
            Ok(ANSWER.to_vec())
        );
        assert_eq!(started.elapsed(), 2 * CONNECT_STAGGER);
        assert_eq!(client.connector().connects(), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_address_moves_on_at_once() {
        let connector =
            ScriptedConnect::new([vec![Reply::Answer(ANSWER.to_vec())]]).refusing("1.1.1.1");
        let client = DohClient::new(connector, endpoints(DnsProvider::Cloudflare));
        let started = Instant::now();
        assert_eq!(
            client.query(QUERY, started + QUERY_BUDGET).await,
            Ok(ANSWER.to_vec())
        );
        assert_eq!(started.elapsed(), Duration::ZERO);
        assert_eq!(client.connector().connects(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn slow_answer_on_a_live_connection_is_awaited() {
        // The second request is answered after 1.5 s; the third, sent meanwhile, at once.
        let connector = ScriptedConnect::new([vec![
            Reply::Answer(ANSWER.to_vec()),
            Reply::Late(Duration::from_millis(1500), ANSWER.to_vec()),
            Reply::Answer(ANSWER.to_vec()),
        ]]);
        let client = DohClient::new(connector, endpoints(DnsProvider::Cloudflare));
        client
            .query(QUERY, Instant::now() + QUERY_BUDGET)
            .await
            .unwrap();
        let started = Instant::now();
        let (slow, fast) = tokio::join!(client.query(QUERY, started + QUERY_BUDGET), async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            client.query(QUERY, Instant::now() + QUERY_BUDGET).await
        });
        assert_eq!(fast, Ok(ANSWER.to_vec()));
        assert_eq!(slow, Ok(ANSWER.to_vec()));
        assert_eq!(started.elapsed(), Duration::from_millis(1500));
        assert_eq!(client.connector().connects(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn connect_failure_and_response_timeout_are_told_apart() {
        // No address connects before the deadline: an establish failure, also for a query that
        // waits past its own deadline for that establish.
        let unreachable = ScriptedConnect::new([])
            .stalling("1.1.1.1")
            .stalling("1.0.0.1")
            .stalling("2606:4700:4700::1111");
        let client = DohClient::new(unreachable, endpoints(DnsProvider::Cloudflare));
        let started = Instant::now();
        let (establishing, waiting) = tokio::join!(
            client.query(QUERY, started + QUERY_BUDGET),
            client.query(QUERY, started + Duration::from_secs(1))
        );
        assert_eq!(establishing, Err(DohError::Connect));
        assert_eq!(waiting, Err(DohError::Connect));
        assert_eq!(started.elapsed(), QUERY_BUDGET);
        assert_eq!(client.connector().connects(), 3);

        // The request went out on a new connection and got no answer: a response timeout.
        let silent = ScriptedConnect::new([vec![Reply::Stall]]);
        let client = DohClient::new(silent, endpoints(DnsProvider::Cloudflare));
        assert_eq!(
            client.query(QUERY, Instant::now() + QUERY_BUDGET).await,
            Err(DohError::Timeout)
        );

        // A reused connection silent to a deadline under a second away: a response timeout too.
        let connector = ScriptedConnect::new([vec![Reply::Answer(ANSWER.to_vec()), Reply::Stall]]);
        let client = DohClient::new(connector, endpoints(DnsProvider::Cloudflare));
        client
            .query(QUERY, Instant::now() + QUERY_BUDGET)
            .await
            .unwrap();
        let deadline = Instant::now() + Duration::from_millis(500);
        assert_eq!(client.query(QUERY, deadline).await, Err(DohError::Timeout));
        assert_eq!(client.connector().connects(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_connection_silent_to_the_deadline_is_replaced() {
        // Reusing the first connection would cost a second of silence before the retry.
        let connector = ScriptedConnect::new([
            vec![Reply::Stall, Reply::Stall],
            vec![Reply::Answer(ANSWER.to_vec())],
        ]);
        let client = DohClient::new(connector, endpoints(DnsProvider::Cloudflare));
        assert_eq!(
            client.query(QUERY, Instant::now() + QUERY_BUDGET).await,
            Err(DohError::Timeout)
        );
        let started = Instant::now();
        assert_eq!(
            client.query(QUERY, started + QUERY_BUDGET).await,
            Ok(ANSWER.to_vec())
        );
        assert_eq!(started.elapsed(), Duration::ZERO);
        assert_eq!(client.connector().connects(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_live_connection_outlasts_a_request_that_times_out() {
        // The second request never gets an answer; the third, sent meanwhile, gets one at once.
        let connector = ScriptedConnect::new([vec![
            Reply::Answer(ANSWER.to_vec()),
            Reply::Stall,
            Reply::Answer(ANSWER.to_vec()),
            Reply::Answer(ANSWER.to_vec()),
        ]]);
        let client = DohClient::new(connector, endpoints(DnsProvider::Cloudflare));
        client
            .query(QUERY, Instant::now() + QUERY_BUDGET)
            .await
            .unwrap();
        let started = Instant::now();
        let (slow, fast) = tokio::join!(client.query(QUERY, started + QUERY_BUDGET), async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            client.query(QUERY, Instant::now() + QUERY_BUDGET).await
        });
        assert_eq!(fast, Ok(ANSWER.to_vec()));
        assert_eq!(slow, Err(DohError::Timeout));
        let started = Instant::now();
        assert_eq!(
            client.query(QUERY, started + QUERY_BUDGET).await,
            Ok(ANSWER.to_vec())
        );
        assert_eq!(started.elapsed(), Duration::ZERO);
        assert_eq!(client.connector().connects(), 1);
    }

    #[test]
    fn only_a_response_timeout_is_not_a_transport_failure() {
        assert_eq!(
            UpstreamError::from(DohError::Timeout),
            UpstreamError::Timeout
        );
        for error in [
            DohError::Connect,
            DohError::Tls,
            DohError::Protocol,
            DohError::Status(503),
        ] {
            assert_eq!(UpstreamError::from(error), UpstreamError::Transport);
        }
    }
}
