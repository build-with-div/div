//! The byte stream under a socket: TCP, or TLS over one, and the ways to
//! open it.
//!
//! TLS and proxies work as [`http`](crate::http) does them: rustls with the
//! ring provider and the operating system's certificate store, and the proxy
//! that `ALL_PROXY`, `HTTPS_PROXY`, `HTTP_PROXY` and `NO_PROXY` name.

use super::handshake::{self, Head};
use super::url::{without_brackets, Url};
use async_io::{Async, Timer};
use futures_lite::future::{block_on, or};
use futures_lite::io::{AsyncRead, AsyncWrite};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection};
use std::collections::VecDeque;
use std::future::{poll_fn, Future};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::task::{ready, Context, Poll};
use std::time::{Duration, Instant};
use ureq::ProxyProtocol;

/// How long one address may take before the next is tried beside it (RFC
/// 8305, section 5, the "Connection Attempt Delay").
const ATTEMPT_DELAY: Duration = Duration::from_millis(250);

pub(super) enum Transport {
    Tcp(Async<TcpStream>),
    Tls(Box<Tls>),
}

pub(super) struct Tls {
    inner: Transport,
    session: ClientConnection,
}

impl Transport {
    /// Read some bytes; 0 at the end of the stream.
    pub(super) fn poll_read(
        &mut self,
        cx: &mut Context<'_>,
        buffer: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        match self {
            Self::Tcp(socket) => Pin::new(socket).poll_read(cx, buffer),
            Self::Tls(tls) => loop {
                match tls.session.reader().read(buffer) {
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                    result => return Poll::Ready(result),
                }
                ready!(tls.poll_receive(cx))?;
            },
        }
    }

    /// Write some of `bytes`, which is not empty. A TLS stream takes them
    /// into its own buffer; [`Self::poll_flush`] sends them.
    pub(super) fn poll_write(
        &mut self,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self {
            Self::Tcp(socket) => Pin::new(socket).poll_write(cx, bytes),
            Self::Tls(tls) => loop {
                let written = tls.session.writer().write(bytes)?;
                if written > 0 {
                    return Poll::Ready(Ok(written));
                }
                ready!(tls.poll_send(cx))?;
            },
        }
    }

    pub(super) fn poll_flush(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self {
            Self::Tcp(_) => Poll::Ready(Ok(())),
            Self::Tls(tls) => tls.poll_send(cx),
        }
    }

    async fn write_all(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            let written = poll_fn(|cx| self.poll_write(cx, bytes)).await?;
            if written == 0 {
                return Err(ErrorKind::WriteZero.into());
            }
            bytes = &bytes[written..];
        }
        poll_fn(|cx| self.poll_flush(cx)).await
    }

    /// Say that nothing more will be written. What the peer still sends can
    /// be read.
    pub(super) async fn finish_writing(&mut self) -> io::Result<()> {
        if let Self::Tls(tls) = self {
            tls.session.send_close_notify();
        }
        poll_fn(|cx| self.poll_flush(cx)).await?;
        self.tcp().get_ref().shutdown(Shutdown::Write)
    }

    fn tcp(&self) -> &Async<TcpStream> {
        match self {
            Self::Tcp(socket) => socket,
            Self::Tls(tls) => tls.inner.tcp(),
        }
    }

    /// Send `request` and read the head of the response. Returns the head and
    /// what followed it.
    pub(super) async fn exchange(&mut self, request: &[u8]) -> Result<(Head, Vec<u8>), String> {
        let lost = |error: io::Error| format!("the connection was lost: {error}");
        self.write_all(request).await.map_err(lost)?;
        let mut received = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            let read = poll_fn(|cx| self.poll_read(cx, &mut buffer))
                .await
                .map_err(lost)?;
            if read == 0 {
                return Err("the server closed the connection before it answered".into());
            }
            received.extend_from_slice(&buffer[..read]);
            if let Some((head, length)) = Head::parse(&received)? {
                return Ok((head, received.split_off(length)));
            }
        }
    }

    /// Start TLS over this stream with the server `host`.
    ///
    /// The handshake runs on the blocking pool, because checking a
    /// certificate against the system's store may block.
    async fn secure(
        self,
        host: &str,
        config: Arc<ClientConfig>,
        deadline: Instant,
    ) -> Result<Self, String> {
        let name = ServerName::try_from(host.to_owned())
            .map_err(|_| format!("{host:?} cannot have a TLS certificate"))?;
        crate::task::spawn_blocking(move || {
            let session = ClientConnection::new(config, name).map_err(tls_error)?;
            let mut tls = Box::new(Tls {
                inner: self,
                session,
            });
            block_on(or(
                async {
                    poll_fn(|cx| tls.poll_handshake(cx))
                        .await
                        .map_err(tls_error)
                },
                async {
                    Timer::at(deadline).await;
                    Err(timed_out())
                },
            ))?;
            Ok(Self::Tls(tls))
        })
        .await
    }
}

impl Tls {
    /// Take what has arrived into the session, and answer what TLS itself
    /// has to answer.
    fn poll_receive(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let mut stream = InOnePoll {
            inner: &mut self.inner,
            cx,
        };
        match self.session.read_tls(&mut stream) {
            // At the end of the stream the session's reader says whether the
            // peer ended it properly.
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock => return Poll::Pending,
            Err(error) => return Poll::Ready(Err(error)),
        }
        let processed = self.session.process_new_packets();
        // An alert or a key update. A stream that cannot take it now takes
        // it with the next write.
        if let Poll::Ready(Err(error)) = self.poll_send(cx) {
            if processed.is_ok() {
                return Poll::Ready(Err(error));
            }
        }
        Poll::Ready(
            processed
                .map(|_| ())
                .map_err(|error| io::Error::new(ErrorKind::InvalidData, error)),
        )
    }

    fn poll_send(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        while self.session.wants_write() {
            let mut stream = InOnePoll {
                inner: &mut self.inner,
                cx,
            };
            match self.session.write_tls(&mut stream) {
                Ok(0) => return Poll::Ready(Err(ErrorKind::WriteZero.into())),
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Poll::Pending,
                Err(error) => return Poll::Ready(Err(error)),
            }
        }
        self.inner.poll_flush(cx)
    }

    fn poll_handshake(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        while self.session.is_handshaking() {
            // Pending until what we have to say is out: the server waits for
            // it, so there is nothing to read before.
            ready!(self.poll_send(cx))?;
            if !self.session.is_handshaking() {
                break;
            }
            ready!(self.poll_receive(cx))?;
            if self.session.is_handshaking() && self.ended() {
                return Poll::Ready(Err(ErrorKind::UnexpectedEof.into()));
            }
        }
        self.poll_send(cx)
    }

    /// Whether the stream ended, for a session that is still handshaking and
    /// so has no data to read.
    fn ended(&mut self) -> bool {
        !matches!(self.session.reader().read(&mut [0; 1]),
            Err(error) if error.kind() == ErrorKind::WouldBlock)
    }
}

/// A transport as rustls reads and writes it, within one poll: "not ready"
/// is [`ErrorKind::WouldBlock`], and the task is woken when it is.
struct InOnePoll<'a, 'b> {
    inner: &'a mut Transport,
    cx: &'a mut Context<'b>,
}

fn would_block<T>(poll: Poll<io::Result<T>>) -> io::Result<T> {
    match poll {
        Poll::Ready(result) => result,
        Poll::Pending => Err(ErrorKind::WouldBlock.into()),
    }
}

impl Read for InOnePoll<'_, '_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        would_block(self.inner.poll_read(self.cx, buffer))
    }
}

impl Write for InOnePoll<'_, '_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        would_block(self.inner.poll_write(self.cx, bytes))
    }

    fn flush(&mut self) -> io::Result<()> {
        would_block(self.inner.poll_flush(self.cx))
    }
}

fn timed_out() -> String {
    "connecting took too long".into()
}

fn tls_error(error: impl std::fmt::Display) -> String {
    format!("TLS failed: {error}")
}

/// The settings every `wss:` socket shares.
fn system_tls() -> Result<Arc<ClientConfig>, String> {
    static CONFIG: OnceLock<Result<Arc<ClientConfig>, String>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let verifier =
                rustls_platform_verifier::Verifier::new(provider.clone()).map_err(tls_error)?;
            let config = ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map_err(tls_error)?
                // The system's own verifier replaces rustls's.
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(verifier))
                .with_no_client_auth();
            Ok(Arc::new(for_websocket(config)))
        })
        .clone()
}

/// The opening handshake is HTTP/1.1, so no server may choose HTTP/2.
fn for_websocket(mut config: ClientConfig) -> ClientConfig {
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    config
}

/// Open the stream to `url`'s server, through a proxy if one is set, and
/// with TLS for `wss:`. Fails at `deadline`.
pub(super) async fn open(url: &Url, deadline: Instant) -> Result<Transport, String> {
    let secured = url.secure || proxy_for(url).is_some_and(|proxy| is_https(&proxy));
    let config = if secured {
        // Reads the system's certificates the first time.
        Some(crate::task::spawn_blocking(system_tls).await?)
    } else {
        None
    };
    open_with(url, proxy_for(url), config, deadline).await
}

async fn open_with(
    url: &Url,
    proxy: Option<ureq::Proxy>,
    config: Option<Arc<ClientConfig>>,
    deadline: Instant,
) -> Result<Transport, String> {
    let config = || config.clone().ok_or_else(|| "TLS is not set up".to_owned());
    let mut transport = match proxy {
        None => open_tcp(url.connect_host(), url.connect_port()).await?,
        Some(proxy) => {
            let host = without_brackets(proxy.host());
            let mut transport = open_tcp(host, proxy.port())
                .await
                .map_err(|error| format!("the proxy: {error}"))?;
            if is_https(&proxy) {
                transport = transport.secure(host, config()?, deadline).await?;
            }
            tunnel(&mut transport, &proxy, url).await?;
            transport
        }
    };
    if url.secure {
        transport = transport
            .secure(url.connect_host(), config()?, deadline)
            .await?;
    }
    Ok(transport)
}

fn is_https(proxy: &ureq::Proxy) -> bool {
    proxy.protocol() == ProxyProtocol::Https
}

/// The proxy for `url`, from the environment. Only the proxies that take
/// `CONNECT` are used, as in the HTTP client, which has no SOCKS.
fn proxy_for(url: &Url) -> Option<ureq::Proxy> {
    let proxy = ureq::Proxy::try_from_env()?;
    if !matches!(proxy.protocol(), ProxyProtocol::Http | ProxyProtocol::Https) {
        return None;
    }
    let target: ureq::http::Uri = format!("http://{}/", url.host_and_port()).parse().ok()?;
    (!proxy.is_no_proxy(&target)).then_some(proxy)
}

/// Ask `proxy` for a connection to `url`'s server (RFC 9110, section 9.3.6).
/// RFC 6455, section 4.1, does this for `ws:` as well as `wss:`.
async fn tunnel(transport: &mut Transport, proxy: &ureq::Proxy, url: &Url) -> Result<(), String> {
    let host = url.connect_host();
    let target = if host.contains(':') {
        format!("[{host}]:{}", url.connect_port())
    } else {
        format!("{host}:{}", url.connect_port())
    };
    let mut request = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n");
    if proxy.username().is_some() || proxy.password().is_some() {
        let credentials = format!(
            "{}:{}",
            proxy.username().unwrap_or(""),
            proxy.password().unwrap_or("")
        );
        request.push_str(&format!(
            "Proxy-Authorization: {}\r\n",
            handshake::basic(credentials.as_bytes())
        ));
    }
    request.push_str("\r\n");
    let (head, rest) = transport
        .exchange(request.as_bytes())
        .await
        .map_err(|error| format!("the proxy: {error}"))?;
    if !(200..300).contains(&head.status) {
        return Err(format!("the proxy answered {}", head.status));
    }
    if !rest.is_empty() {
        return Err("the proxy sent data before the server could".into());
    }
    Ok(())
}

async fn open_tcp(host: &str, port: u16) -> Result<Transport, String> {
    let name = host.to_owned();
    let addresses = crate::task::spawn_blocking(move || {
        (name.as_str(), port)
            .to_socket_addrs()
            .map(Iterator::collect::<Vec<_>>)
    })
    .await
    .map_err(|error| format!("could not find {host:?}: {error}"))?;
    let socket = connect_first(in_turns(addresses))
        .await
        .map_err(|error| format!("could not connect to {host:?}: {error}"))?;
    // A small message should not wait for the answer to the one before it.
    // A socket that refuses the option still works.
    let _ = socket.get_ref().set_nodelay(true);
    Ok(Transport::Tcp(socket))
}

/// The resolver's addresses with IPv6 and IPv4 taking turns (RFC 8305,
/// section 4), so one family that goes nowhere costs one delay.
fn in_turns(addresses: Vec<SocketAddr>) -> VecDeque<SocketAddr> {
    let first_is_ipv6 = addresses.first().is_some_and(SocketAddr::is_ipv6);
    let (first, second): (Vec<_>, Vec<_>) = addresses
        .into_iter()
        .partition(|address| address.is_ipv6() == first_is_ipv6);
    let (mut first, mut second) = (first.into_iter(), second.into_iter());
    let mut ordered = VecDeque::new();
    loop {
        let pair = (first.next(), second.next());
        if pair == (None, None) {
            return ordered;
        }
        ordered.extend(pair.0);
        ordered.extend(pair.1);
    }
}

/// The first of `addresses` that answers. The next one is tried when the
/// last one failed or took [`ATTEMPT_DELAY`]; the rest are dropped.
async fn connect_first(mut addresses: VecDeque<SocketAddr>) -> io::Result<Async<TcpStream>> {
    type Attempt = Pin<Box<dyn Future<Output = io::Result<Async<TcpStream>>> + Send>>;
    let mut attempts: Vec<Attempt> = Vec::new();
    let mut last_error = io::Error::new(ErrorKind::NotFound, "the name has no address");
    let mut delay: Option<Timer> = None;
    poll_fn(move |cx| loop {
        let mut index = 0;
        while index < attempts.len() {
            match attempts[index].as_mut().poll(cx) {
                Poll::Ready(Ok(socket)) => return Poll::Ready(Ok(socket)),
                Poll::Ready(Err(error)) => {
                    last_error = error;
                    drop(attempts.remove(index));
                    delay = None;
                }
                Poll::Pending => index += 1,
            }
        }
        if let Some(timer) = &mut delay {
            if Pin::new(timer).poll(cx).is_pending() {
                return Poll::Pending;
            }
            delay = None;
        }
        let Some(address) = addresses.pop_front() else {
            if attempts.is_empty() {
                let error = std::mem::replace(&mut last_error, ErrorKind::Other.into());
                return Poll::Ready(Err(error));
            }
            return Poll::Pending;
        };
        attempts.push(Box::pin(Async::<TcpStream>::connect(address)));
        delay = Some(Timer::after(ATTEMPT_DELAY));
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
    use rustls::{ServerConfig, ServerConnection, SignatureScheme};
    use std::net::TcpListener;
    use std::thread;

    /// A DER value: its tag, its length and `parts`.
    fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
        let content = parts.concat();
        let mut value = vec![tag];
        match content.len() {
            length @ 0..=127 => value.push(length as u8),
            length @ 128..=255 => value.extend([0x81, length as u8]),
            length => {
                value.push(0x82);
                value.extend((length as u16).to_be_bytes());
            }
        }
        value.extend(content);
        value
    }

    /// A certificate for `localhost` that signs itself (RFC 5280, section
    /// 4.1), and its key, an Ed25519 key (RFC 8410).
    fn certificate() -> (CertificateDer<'static>, PrivatePkcs8KeyDer<'static>) {
        const SEQUENCE: u8 = 0x30;
        const OID: u8 = 0x06;
        let algorithm = der(SEQUENCE, &[&der(OID, &[&[0x2b, 0x65, 0x70]])]);
        let seed = der(0x04, &[&der(0x04, &[&[7; 32]])]);
        let key = PrivatePkcs8KeyDer::from(der(SEQUENCE, &[&[2, 1, 0], &algorithm, &seed]));
        let signing = rustls::crypto::ring::sign::any_eddsa_type(&key).unwrap();
        let public = signing.public_key().unwrap();
        let name = der(
            SEQUENCE,
            &[&der(
                0x31,
                &[&der(
                    SEQUENCE,
                    &[&der(OID, &[&[0x55, 4, 3]]), &der(0x0c, &[b"localhost"])],
                )],
            )],
        );
        let validity = der(
            SEQUENCE,
            &[
                &der(0x18, &[b"20200101000000Z"]),
                &der(0x18, &[b"21200101000000Z"]),
            ],
        );
        // subjectAltName with one dNSName.
        let names = der(0x04, &[&der(SEQUENCE, &[&der(0x82, &[b"localhost"])])]);
        let extension = der(SEQUENCE, &[&der(OID, &[&[0x55, 0x1d, 17]]), &names]);
        let to_sign = der(
            SEQUENCE,
            &[
                &[0xa0, 3, 2, 1, 2],
                &[2, 1, 1],
                &algorithm,
                &name,
                &validity,
                &name,
                &public,
                &der(0xa3, &[&der(SEQUENCE, &[&extension])]),
            ],
        );
        let signer = signing.choose_scheme(&[SignatureScheme::ED25519]).unwrap();
        let mut signature = vec![0];
        signature.extend(signer.sign(&to_sign).unwrap());
        let certificate = der(SEQUENCE, &[&to_sign, &algorithm, &der(0x03, &[&signature])]);
        (certificate.into(), key)
    }

    fn trusting(roots: Vec<CertificateDer<'static>>) -> Arc<ClientConfig> {
        let mut store = rustls::RootCertStore::empty();
        for root in roots {
            store.add(root).unwrap();
        }
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let verifier =
            rustls::client::WebPkiServerVerifier::builder_with_provider(store.into(), provider)
                .build();
        let config =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .unwrap()
                .dangerous()
                .with_custom_certificate_verifier(verifier.unwrap())
                .with_no_client_auth();
        Arc::new(for_websocket(config))
    }

    /// Accept one TLS connection, answer its request and send back what
    /// follows. Returns whether the client ended TLS properly, or an error.
    fn serve(listener: TcpListener) -> thread::JoinHandle<io::Result<Vec<u8>>> {
        thread::spawn(move || {
            let (certificate, key) = certificate();
            let config = ServerConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![certificate], key.into())
            .unwrap();
            let session = ServerConnection::new(Arc::new(config)).unwrap();
            let (stream, _) = listener.accept()?;
            let mut stream = rustls::StreamOwned::new(session, stream);
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte)?;
                request.push(byte[0]);
            }
            stream.write_all(b"HTTP/1.1 101 Go\r\n\r\nfirst")?;
            let mut buffer = vec![0; 10_000];
            loop {
                // An end without TLS's own is an error here.
                let read = stream.read(&mut buffer)?;
                if read == 0 {
                    return Ok(request);
                }
                stream.write_all(&buffer[..read])?;
            }
        })
    }

    fn open_tls(
        url: &str,
        roots: Vec<CertificateDer<'static>>,
    ) -> (Url, impl Future<Output = Result<Transport, String>>) {
        let url = Url::parse(url).unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        (url.clone(), async move {
            open_with(&url, None, Some(trusting(roots)), deadline).await
        })
    }

    #[test]
    fn a_secure_stream_carries_data_both_ways_and_ends_properly() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = serve(listener);
        block_on(async {
            let (_, opening) = open_tls(&format!("wss://localhost:{port}/"), vec![certificate().0]);
            let mut stream = opening.await.unwrap();
            let (head, mut received) = stream.exchange(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();
            assert_eq!(head.status, 101);
            let data: Vec<u8> = (0..3_000_000_u32)
                .map(|index| (index % 251) as u8)
                .collect();
            let mut written = 0;
            let mut buffer = vec![0; 70_000];
            let whole = b"first".len() + data.len();
            // Both at once: the server stops reading when nobody reads.
            poll_fn(|cx| {
                while received.len() < whole {
                    let mut moved = false;
                    if written < data.len() {
                        if let Poll::Ready(count) = stream.poll_write(cx, &data[written..]) {
                            written += count.unwrap();
                            moved = true;
                        }
                    }
                    if let Poll::Ready(result) = stream.poll_flush(cx) {
                        result.unwrap();
                    }
                    if let Poll::Ready(count) = stream.poll_read(cx, &mut buffer) {
                        let count = count.unwrap();
                        assert!(count > 0, "the stream ended early");
                        received.extend_from_slice(&buffer[..count]);
                        moved = true;
                    }
                    if !moved {
                        return Poll::Pending;
                    }
                }
                Poll::Ready(())
            })
            .await;
            assert!(received[..5] == *b"first" && received[5..] == data);
            stream.finish_writing().await.unwrap();
        });
        assert_eq!(server.join().unwrap().unwrap(), b"GET / HTTP/1.1\r\n\r\n");
    }

    #[test]
    fn an_unknown_certificate_or_another_name_is_refused() {
        for (host, roots) in [
            // Not signed by anyone the client trusts.
            ("localhost", vec![another_certificate()]),
            // The certificate is for "localhost".
            ("127.0.0.1", vec![certificate().0]),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = serve(listener);
            let (_, opening) = open_tls(&format!("wss://{host}:{port}/"), roots);
            let error = block_on(opening).err().expect("the server is not trusted");
            assert!(error.starts_with("TLS failed: "), "{error}");
            assert!(server.join().unwrap().is_err());
        }
    }

    /// Someone else's certificate: the same name with another key.
    fn another_certificate() -> CertificateDer<'static> {
        let mut other = certificate().0.as_ref().to_vec();
        // The public key starts after its algorithm: a BIT STRING of 33 bytes
        // without unused bits.
        let start = other
            .windows(3)
            .position(|bytes| bytes == [0x03, 0x21, 0x00])
            .unwrap();
        other[start + 3] ^= 1;
        other.into()
    }

    #[test]
    fn addresses_take_turns_between_the_families() {
        let of = |text: &str| -> SocketAddr { text.parse().unwrap() };
        let [a, b, c, d] = ["[::1]:1", "[::2]:1", "[::3]:1", "1.2.3.4:1"].map(of);
        assert_eq!(in_turns(vec![a, b, c, d]), [a, d, b, c]);
        assert_eq!(in_turns(vec![d, a, b]), [d, a, b]);
        assert_eq!(in_turns(Vec::new()), []);
    }

    #[test]
    fn the_next_address_is_tried_when_one_refuses() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let good = listener.local_addr().unwrap();
        let bad = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let socket = block_on(connect_first([bad, good].into())).unwrap();
        assert_eq!(socket.get_ref().peer_addr().unwrap(), good);
        assert!(block_on(connect_first([bad].into())).is_err());
        assert!(block_on(connect_first(VecDeque::new())).is_err());
    }
}
