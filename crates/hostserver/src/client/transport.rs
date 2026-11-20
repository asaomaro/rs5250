//! Discovery fixes one peer before service traffic; mapper and service sockets are never retained together.
use super::{
    config::{ClientConfig, Deadline, PortSelection, Security},
    dns::Prepared,
    error::{ClientError, ClientErrorKind as K, Delivery, Phase},
};
use crate::portmap::{self, Target};
use std::{
    io,
    net::{IpAddr, SocketAddr},
    pin::Pin,
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf},
    net::TcpStream,
};
use tokio_rustls::{TlsConnector, client::TlsStream};

/// One socket with a closed security choice, moved by the framing lease rather than shared.
pub(crate) enum Stream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
    // Explicit fault injection, not an observation of native socket backpressure (20261116-native-hostserver-client D15).
    #[cfg(test)]
    WriteStall {
        stream: TcpStream,
        remaining: usize,
    },
}
impl AsyncRead for Stream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
            #[cfg(test)]
            Self::WriteStall { stream, .. } => Pin::new(stream).poll_read(cx, buf),
        }
    }
}
impl AsyncWrite for Stream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
            #[cfg(test)]
            Self::WriteStall { stream, remaining } => {
                if buf.is_empty() {
                    return Poll::Ready(Ok(0));
                }
                if *remaining == 0 {
                    return Poll::Pending;
                }
                let take = (*remaining).min(buf.len());
                match Pin::new(stream).poll_write(cx, &buf[..take]) {
                    Poll::Ready(Ok(written)) => {
                        *remaining -= written;
                        Poll::Ready(Ok(written))
                    }
                    other => other,
                }
            }
        }
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_flush(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
            #[cfg(test)]
            Self::WriteStall { stream, .. } => Pin::new(stream).poll_flush(cx),
        }
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
            #[cfg(test)]
            Self::WriteStall { stream, .. } => Pin::new(stream).poll_shutdown(cx),
        }
    }
}
/// Chosen peer stays explicit so a later service bootstrap cannot silently rerun DNS selection.
pub(crate) struct Opened {
    pub(crate) stream: Stream,
    pub(crate) peer: IpAddr,
}
/// Drop every failed candidate, selecting another only before any TCP connection has been established.
pub(crate) async fn open(
    config: &ClientConfig,
    dns: Option<&Prepared>,
    target: Target,
    overall: Deadline,
) -> Result<Opened, ClientError> {
    let addresses = if let Some(ip) = config.host.ip() {
        vec![ip]
    } else {
        dns.ok_or_else(|| ClientError::new(K::Resolve, Phase::Dns, Delivery::NotSent))?
            .resolve(&config.host, overall.stage(config.timeouts.dns()))
            .await?
    };
    open_addresses(config, &addresses, target, overall).await
}
/// A service conversation must keep the sign-on peer even when its port is discovered independently.
pub(crate) async fn open_pinned(
    config: &ClientConfig,
    peer: IpAddr,
    target: Target,
    overall: Deadline,
) -> Result<Opened, ClientError> {
    open_addresses(config, &[peer], target, overall).await
}
/// The shared selection/security path gives pinned and first-contact sockets identical admission rules.
async fn open_addresses(
    config: &ClientConfig,
    addresses: &[IpAddr],
    target: Target,
    overall: Deadline,
) -> Result<Opened, ClientError> {
    let selection = config.selection(target);
    let first_port = match selection {
        PortSelection::Discover => config.mapper_port,
        PortSelection::Explicit(port) => port,
    };
    let phase = if selection == PortSelection::Discover {
        Phase::Mapper
    } else {
        Phase::Tcp
    };
    let (first, ip) = first_tcp(
        addresses,
        first_port.get(),
        overall.stage(config.timeouts.tcp()),
        phase,
    )
    .await?;
    let socket = if selection == PortSelection::Discover {
        let security = match &config.security {
            Security::Plaintext => portmap::Security::Plaintext,
            Security::Tls(_) => portmap::Security::Tls,
        };
        let mut mapper = first;
        let request = target.request_bytes(security);
        let deadline = overall.stage(config.timeouts.handshake());
        let port = deadline
            .run(Phase::Mapper, Delivery::PossiblySent, async {
                mapper
                    .write_all(request)
                    .await
                    .map_err(|e| io_error(e, Phase::Mapper, Delivery::PossiblySent))?;
                mapper
                    .flush()
                    .await
                    .map_err(|e| io_error(e, Phase::Mapper, Delivery::PossiblySent))?;
                let mut reply = [0; 5];
                mapper
                    .read_exact(&mut reply)
                    .await
                    .map_err(|e| io_error(e, Phase::Mapper, Delivery::PossiblySent))?;
                portmap::decode_reply(&reply).map_err(|_| {
                    ClientError::new(K::InvalidFrame, Phase::Mapper, Delivery::PossiblySent)
                })
            })
            .await?;
        drop(mapper);
        tcp(
            ip,
            port.get(),
            overall.stage(config.timeouts.tcp()),
            Phase::Tcp,
        )
        .await?
    } else {
        first
    };
    secure_socket(config, socket, ip, overall).await
}

/// DDM uses the sign-on peer and the ACS direct endpoints (DDM F1).
pub(crate) async fn open_ddm(
    config: &ClientConfig,
    peer: IpAddr,
    overall: Deadline,
) -> Result<Opened, ClientError> {
    let socket = tcp(
        peer,
        config.ddm_port(),
        overall.stage(config.timeouts.tcp()),
        Phase::Tcp,
    )
    .await?;
    secure_socket(config, socket, peer, overall).await
}

/// Apply one trust and server-name policy to every service, including direct DDM.
async fn secure_socket(
    config: &ClientConfig,
    socket: TcpStream,
    ip: IpAddr,
    overall: Deadline,
) -> Result<Opened, ClientError> {
    match &config.security {
        Security::Plaintext => Ok(Opened {
            stream: Stream::Plain(socket),
            peer: ip,
        }),
        Security::Tls(tls) => {
            let name = rustls::pki_types::ServerName::try_from(config.host.name().to_owned())
                .map_err(|_| ClientError::new(K::InvalidConfig, Phase::Tls, Delivery::NotSent))?;
            let connector = TlsConnector::from(tls.clone());
            let stream = overall
                .stage(config.timeouts.tls())
                .run(Phase::Tls, Delivery::NotSent, async {
                    connector
                        .connect_with(name, socket, |connection| {
                            connection.set_buffer_limit(Some(65536))
                        })
                        .await
                        .map_err(|_| ClientError::new(K::Tls, Phase::Tls, Delivery::NotSent))
                })
                .await?;
            Ok(Opened {
                stream: Stream::Tls(Box::new(stream)),
                peer: ip,
            })
        }
    }
}
/// The whole address attempt sequence shares one absolute TCP deadline.
async fn first_tcp(
    addresses: &[IpAddr],
    port: u16,
    deadline: Deadline,
    phase: Phase,
) -> Result<(TcpStream, IpAddr), ClientError> {
    let mut last = ClientError::new(K::Connect, phase, Delivery::NotSent);
    for &ip in addresses {
        match tcp(ip, port, deadline, phase).await {
            Ok(socket) => return Ok((socket, ip)),
            Err(error) if error.kind() == K::Timeout => return Err(error),
            Err(error) => last = error,
        }
    }
    Err(last)
}
/// Establish a socket without credentials, with no OS error string crossing the boundary.
async fn tcp(
    ip: IpAddr,
    port: u16,
    deadline: Deadline,
    phase: Phase,
) -> Result<TcpStream, ClientError> {
    deadline
        .run(phase, Delivery::NotSent, async {
            TcpStream::connect(SocketAddr::new(ip, port))
                .await
                .map_err(|_| ClientError::new(K::Connect, phase, Delivery::NotSent))
        })
        .await
}
/// Classify only the OS error kind; dropping the original removes addresses and TLS/DNS diagnostic strings.
pub(crate) fn io_error(error: io::Error, phase: Phase, delivery: Delivery) -> ClientError {
    let kind = match error.kind() {
        io::ErrorKind::UnexpectedEof => K::UnexpectedEof,
        io::ErrorKind::TimedOut => K::Timeout,
        _ => K::Connect,
    };
    ClientError::new(kind, phase, delivery)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{Host, TlsTrust};
    use std::{num::NonZeroU16, sync::Arc, time::Duration};
    /// Pinned transport does not consult the configured hostname, but TLS still verifies that original name.
    #[tokio::test]
    async fn pinned_peer_bypasses_dns_without_replacing_tls_verification_name() {
        for name in [
            "no-resolution.example.test",
            "localhost",
            "wrong.example.test",
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let plain = name == "no-resolution.example.test";
            let allowed = name != "wrong.example.test";
            let peer = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                if plain {
                    let mut byte = [0; 1];
                    assert_eq!(socket.read(&mut byte).await.unwrap(), 0);
                } else {
                    let tls = rustls::ServerConfig::builder_with_provider(Arc::new(
                        rustls::crypto::ring::default_provider(),
                    ))
                    .with_safe_default_protocol_versions()
                    .unwrap()
                    .with_no_client_auth()
                    .with_single_cert(
                        vec![rustls::pki_types::CertificateDer::from(
                            include_bytes!("../../tests/data/client_tls/server.der").to_vec(),
                        )],
                        rustls::pki_types::PrivateKeyDer::try_from(
                            include_bytes!("../../tests/data/client_tls/server-key.der").to_vec(),
                        )
                        .unwrap(),
                    )
                    .unwrap();
                    let result = tokio_rustls::TlsAcceptor::from(Arc::new(tls))
                        .accept(socket)
                        .await;
                    if allowed {
                        let mut socket = result.unwrap();
                        let mut byte = [0; 1];
                        let result = socket.read(&mut byte).await;
                        assert!(matches!(result, Ok(0)) || result.is_err());
                    } else {
                        assert!(result.is_err());
                    }
                }
            });
            let cfg = if plain {
                ClientConfig::plaintext(Host::new(name).unwrap())
            } else {
                ClientConfig::tls(
                    Host::new(name).unwrap(),
                    TlsTrust::from_der(&[
                        include_bytes!("../../tests/data/client_tls/ca.der").to_vec()
                    ])
                    .unwrap(),
                )
                .unwrap()
            }
            .with_signon_port(PortSelection::Explicit(NonZeroU16::new(port).unwrap()));
            let ip = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
            let result = open_pinned(
                &cfg,
                ip,
                Target::Signon,
                Deadline::after(Duration::from_secs(3)),
            )
            .await;
            if allowed {
                let opened = result.unwrap();
                assert_eq!(opened.peer, ip);
                drop(opened);
            } else {
                match result {
                    Err(error) => assert_eq!(error.kind(), K::Tls),
                    Ok(_) => panic!("original TLS name was ignored"),
                }
            }
            tokio::time::timeout(Duration::from_secs(3), peer)
                .await
                .unwrap()
                .unwrap();
        }
    }
}
