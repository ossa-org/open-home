//! One port for everybody. It speaks HTTPS with the certificate of the portal, and sends whoever
//! comes with plain HTTP there. Keys are agreed with ML-KEM beside X25519, so what somebody records
//! today stays closed to a quantum computer. HTTP/2 carries everything a browser asks over one
//! connection: over HTTP/1.1 it opens six at most, and each widget keeps one for its changes.

use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Redirect, Response};
use axum::serve::Listener;
use open_home_app::{Certificate, Certificates};
use rustls::crypto::{CryptoProvider, aws_lc_rs};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::{ServerConfig, version};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, mpsc};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;

const HANDSHAKE: Duration = Duration::from_secs(10);
const HANDSHAKES_AT_ONCE: usize = 256;
const PAUSE: Duration = Duration::from_secs(1);
const TLS: u8 = 0x16;
const HEALTH: &str = "/health";

/// The certificates to choose from, the best one first.
#[derive(Debug, Default)]
struct Choice(RwLock<Vec<Arc<CertifiedKey>>>);

impl Choice {
    fn take(&self, certificates: &[Certificate]) {
        let keys = certificates.iter().filter_map(|one| match certified(one) {
            Ok(key) => Some(Arc::new(key)),
            Err(error) => {
                tracing::error!(error, "a certificate cannot be used");
                None
            }
        });
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = keys.collect();
    }
}

impl ResolvesServerCert for Choice {
    fn resolve(&self, hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let all = self.0.read().unwrap_or_else(PoisonError::into_inner);
        let fits = |one: &&Arc<CertifiedKey>| {
            let scheme = one.key.choose_scheme(hello.signature_schemes());
            scheme.is_some()
        };
        all.iter().find(fits).cloned()
    }
}

fn certified(certificate: &Certificate) -> Result<CertifiedKey, String> {
    let chain = CertificateDer::pem_slice_iter(certificate.chain.as_bytes());
    let chain = chain.collect::<Result<Vec<_>, _>>();
    let key = PrivateKeyDer::from_pem_slice(certificate.key.as_bytes());
    let key = key.map_err(|error| error.to_string())?;
    let key = provider().key_provider.load_private_key(key);
    Ok(CertifiedKey::new(
        chain.map_err(|error| error.to_string())?,
        key.map_err(|error| error.to_string())?,
    ))
}

/// Connections that are ready for a request.
#[derive(Debug)]
struct Ready<S> {
    next: mpsc::Receiver<(S, SocketAddr)>,
    address: SocketAddr,
}

impl<S: AsyncRead + AsyncWrite + Unpin + Send + 'static> Listener for Ready<S> {
    type Io = S;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.next.recv().await {
            Some(next) => next,
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        Ok(self.address)
    }
}

/// The two kinds of guests of one port.
#[derive(Debug)]
pub struct Door {
    safe: Ready<TlsStream<TcpStream>>,
    plain: Ready<TcpStream>,
}

impl Door {
    /// Opens the port. A new certificate is used from the next connection on.
    pub async fn open(address: SocketAddr, certificates: &Certificates) -> Result<Self, String> {
        let choice = Arc::new(Choice::default());
        let mut news = certificates.follow();
        choice.take(&news.borrow_and_update().clone());
        let config = config(choice.clone())?;
        let listener = TcpListener::bind(address).await;
        let door = listener.and_then(|listener| Self::around(listener, config));
        let door = door.map_err(|error| format!("{address}: {error}"))?;
        tokio::spawn(async move {
            while news.changed().await.is_ok() {
                choice.take(&news.borrow_and_update().clone());
            }
        });
        Ok(door)
    }

    /// Shakes hands with many at a time, so that one who is slow keeps nobody waiting.
    fn around(listener: TcpListener, config: Arc<ServerConfig>) -> io::Result<Self> {
        let address = listener.local_addr()?;
        let acceptor = TlsAcceptor::from(config);
        let (safe, next_safe) = mpsc::channel(HANDSHAKES_AT_ONCE);
        let (plain, next_plain) = mpsc::channel(HANDSHAKES_AT_ONCE);
        let turns = Arc::new(Semaphore::new(HANDSHAKES_AT_ONCE));
        tokio::spawn(async move {
            while let Ok(turn) = turns.clone().acquire_owned().await {
                let (stream, from) = match listener.accept().await {
                    Ok(next) => next,
                    Err(error) => {
                        tracing::warn!(%error, "a connection was lost");
                        tokio::time::sleep(PAUSE).await;
                        continue;
                    }
                };
                let (safe, plain, acceptor) = (safe.clone(), plain.clone(), acceptor.clone());
                tokio::spawn(async move {
                    match tokio::time::timeout(HANDSHAKE, greet(stream, &acceptor)).await {
                        Ok(Ok(Guest::Safe(stream))) => drop(safe.send((*stream, from)).await),
                        Ok(Ok(Guest::Plain(stream))) => drop(plain.send((stream, from)).await),
                        _ => {}
                    }
                    drop(turn);
                });
            }
        });
        Ok(Self {
            safe: Ready {
                next: next_safe,
                address,
            },
            plain: Ready {
                next: next_plain,
                address,
            },
        })
    }

    /// Answers until something breaks.
    pub async fn serve(self, router: Router) -> io::Result<()> {
        let plain = axum::serve(self.plain, only_https(router.clone()));
        let safe = axum::serve(self.safe, router);
        tokio::select! {
            done = async { safe.await } => done,
            done = async { plain.await } => done,
        }
    }
}

enum Guest {
    Safe(Box<TlsStream<TcpStream>>),
    Plain(TcpStream),
}

/// The first byte tells TLS from HTTP.
async fn greet(stream: TcpStream, acceptor: &TlsAcceptor) -> io::Result<Guest> {
    let mut first = [0];
    if stream.peek(&mut first).await? == 1 && first[0] == TLS {
        let stream = acceptor.accept(stream).await?;
        return Ok(Guest::Safe(Box::new(stream)));
    }
    Ok(Guest::Plain(stream))
}

/// Answers over plain HTTP only to a proxy that has HTTPS on its other side.
fn only_https(router: Router) -> Router {
    router.layer(from_fn(to_https))
}

async fn to_https(request: Request, next: Next) -> Response {
    if came_over_https(request.headers()) || request.uri().path() == HEALTH {
        return next.run(request).await;
    }
    let host = request.headers().get(header::HOST);
    let Some(host) = host.and_then(|host| host.to_str().ok()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let path = request.uri().path_and_query();
    let path = path.map_or("/", |path| path.as_str());
    Redirect::temporary(&format!("https://{host}{path}")).into_response()
}

fn came_over_https(headers: &HeaderMap) -> bool {
    let proxy = headers.get("x-forwarded-proto");
    proxy.is_some_and(|proto| proto == "https")
}

/// TLS 1.3 alone. A browser without ML-KEM falls back to X25519.
fn config(certificate: Arc<dyn ResolvesServerCert>) -> Result<Arc<ServerConfig>, String> {
    let mut config = ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&version::TLS13])
        .map_err(|error| error.to_string())?
        .with_no_client_auth()
        .with_cert_resolver(certificate);
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

fn provider() -> Arc<CryptoProvider> {
    use aws_lc_rs::kx_group::{SECP256R1, X25519, X25519MLKEM768};
    Arc::new(CryptoProvider {
        kx_groups: vec![X25519MLKEM768, X25519, SECP256R1],
        ..aws_lc_rs::default_provider()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::routing::get;
    use hyper_util::rt::{TokioExecutor, TokioIo};
    use open_home_app::Certifier;
    use open_home_infrastructure::OwnCertifier;
    use rustls::crypto::{SupportedKxGroup, WebPkiSupportedAlgorithms};
    use rustls::pki_types::ServerName;
    use rustls::{
        ClientConfig, NamedGroup, RootCertStore, SignatureScheme, SupportedProtocolVersion,
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_rustls::TlsConnector;

    struct Home {
        address: SocketAddr,
        roots: RootCertStore,
        certificates: Vec<CertificateDer<'static>>,
        door: Door,
    }

    /// A browser or a proxy, with what it understands.
    struct Visitor {
        groups: Vec<&'static dyn SupportedKxGroup>,
        version: &'static SupportedProtocolVersion,
        knows_ml_dsa: bool,
    }

    impl Default for Visitor {
        fn default() -> Self {
            Self {
                groups: aws_lc_rs::default_provider().kx_groups,
                version: &version::TLS13,
                knows_ml_dsa: true,
            }
        }
    }

    async fn home() -> Home {
        let made = OwnCertifier.make().expect("made");
        let certificates = made.iter().map(|one| {
            let der = CertificateDer::from_pem_slice(one.chain.as_bytes());
            der.expect("certificate")
        });
        let certificates: Vec<_> = certificates.collect();
        let mut roots = RootCertStore::empty();
        for one in &certificates {
            roots.add(one.clone()).expect("root");
        }
        let choice = Arc::new(Choice::default());
        choice.take(&made);
        let tcp = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let door = Door::around(tcp, config(choice).expect("config")).expect("open");
        Home {
            address: door.safe.address,
            roots,
            certificates,
            door,
        }
    }

    impl Home {
        /// Shakes hands, and says how the keys were agreed and which certificate was shown.
        async fn visit(&self, guest: Visitor) -> io::Result<(NamedGroup, usize)> {
            let mut provider = CryptoProvider {
                kx_groups: guest.groups,
                ..aws_lc_rs::default_provider()
            };
            if !guest.knows_ml_dsa {
                let all = provider.signature_verification_algorithms;
                let is_old =
                    |scheme: &SignatureScheme| !format!("{scheme:?}").starts_with("ML_DSA");
                let old = all.mapping.iter().filter(|(scheme, _)| is_old(scheme));
                provider.signature_verification_algorithms = WebPkiSupportedAlgorithms {
                    all: all.all,
                    mapping: old.copied().collect::<Vec<_>>().leak(),
                };
            }
            let client = ClientConfig::builder_with_provider(Arc::new(provider))
                .with_protocol_versions(&[guest.version])
                .expect("client")
                .with_root_certificates(self.roots.clone())
                .with_no_client_auth();
            let stream = TcpStream::connect(self.address).await?;
            let name = ServerName::try_from("open-home").expect("name");
            let connector = TlsConnector::from(Arc::new(client));
            let stream = connector.connect(name, stream).await?;
            let shaken = stream.get_ref().1;
            let group = shaken.negotiated_key_exchange_group().expect("group");
            let shown = &shaken.peer_certificates().expect("certificate")[0];
            let at = self.certificates.iter().position(|one| one == shown);
            Ok((group.name(), at.expect("ours")))
        }
    }

    #[tokio::test]
    async fn everybody_gets_the_best_they_understand() {
        use aws_lc_rs::kx_group::{X25519, X25519MLKEM768};
        let home = home().await;
        let modern = Visitor {
            groups: vec![X25519, X25519MLKEM768],
            ..Visitor::default()
        };
        let modern = home.visit(modern).await.expect("shaken");
        assert_eq!(modern, (NamedGroup::X25519MLKEM768, 0));
        let browser = Visitor {
            knows_ml_dsa: false,
            ..Visitor::default()
        };
        let browser = home.visit(browser).await.expect("shaken");
        assert_eq!(browser, (NamedGroup::X25519MLKEM768, 1));
        let older = Visitor {
            groups: vec![X25519],
            knows_ml_dsa: false,
            ..Visitor::default()
        };
        let older = home.visit(older).await.expect("shaken");
        assert_eq!(older, (NamedGroup::X25519, 1));
        let old = Visitor {
            version: &version::TLS12,
            ..Visitor::default()
        };
        assert!(home.visit(old).await.is_err());
    }

    #[tokio::test]
    async fn a_dashboard_of_many_widgets_leaves_room_for_a_request() {
        let router = Router::new()
            .route(
                "/changes",
                get(|| async {
                    Body::from_stream(futures_util::stream::pending::<io::Result<Vec<u8>>>())
                }),
            )
            .fallback(|| async { "in" });
        let home = home().await;
        let mut client = ClientConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&version::TLS13])
            .expect("client")
            .with_root_certificates(home.roots.clone())
            .with_no_client_auth();
        client.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        let stream = TcpStream::connect(home.address).await.expect("connect");
        tokio::spawn(home.door.serve(router));
        let name = ServerName::try_from("open-home").expect("name");
        let connector = TlsConnector::from(Arc::new(client));
        let stream = connector.connect(name, stream).await.expect("shaken");
        assert_eq!(stream.get_ref().1.alpn_protocol(), Some(&b"h2"[..]));

        let (sender, connection) =
            hyper::client::conn::http2::handshake(TokioExecutor::new(), TokioIo::new(stream))
                .await
                .expect("http/2");
        tokio::spawn(connection);
        let ask = |path: &str| {
            let request = Request::get(format!("https://open-home{path}")).body(Body::empty());
            sender.clone().send_request(request.expect("request"))
        };
        let mut open = Vec::new();
        for _ in 0..40 {
            open.push(ask("/changes").await.expect("changes"));
        }
        let answer = tokio::time::timeout(Duration::from_secs(2), ask("/")).await;
        assert_eq!(
            answer.expect("in time").expect("answer").status(),
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn one_who_says_nothing_keeps_nobody_waiting() {
        let mut home = home().await;
        let _silent = TcpStream::connect(home.address).await.expect("connect");
        home.visit(Visitor::default()).await.expect("shaken");
        let next = tokio::time::timeout(Duration::from_secs(2), home.door.safe.accept());
        next.await.expect("the second one");
    }

    #[tokio::test]
    async fn plain_http_leads_to_https() {
        let router = Router::new()
            .route("/health", get(|| async { "well" }))
            .fallback(|| async { "in" });
        let home = home().await;
        tokio::spawn(home.door.serve(router));
        let ask = |path: &'static str, more: &'static str| async move {
            let mut stream = TcpStream::connect(home.address).await.expect("connect");
            let text = format!("GET {path} HTTP/1.0\r\nHost: nas:8443\r\n{more}\r\n");
            stream.write_all(text.as_bytes()).await.expect("write");
            let mut answer = String::new();
            stream.read_to_string(&mut answer).await.expect("read");
            answer
        };
        let sent = ask("/board?a=b", "").await;
        assert!(sent.contains(" 307 "), "{sent}");
        assert!(
            sent.contains("location: https://nas:8443/board?a=b\r\n"),
            "{sent}"
        );
        let http = ask("/", "X-Forwarded-Proto: http\r\n").await;
        assert!(http.contains("location: https://nas:8443/\r\n"), "{http}");
        assert!(
            ask("/", "X-Forwarded-Proto: https\r\n")
                .await
                .ends_with("in")
        );
        assert!(ask("/health", "").await.ends_with("well"));
    }
}
