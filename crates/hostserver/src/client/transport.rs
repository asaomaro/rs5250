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
/// Drop every failed candidate, selecting another only before any TCP connection has been established.
pub(crate) async fn open(
    config: &ClientConfig,
    dns: Option<&Prepared>,
    target: Target,
    overall: Deadline,
) -> Result<Stream, ClientError> {
    let addresses = if let Some(ip) = config.host.ip() {
        vec![ip]
    } else {
        dns.ok_or_else(|| ClientError::new(K::Resolve, Phase::Dns, Delivery::NotSent))?
            .resolve(&config.host, overall.stage(config.timeouts.dns()))
            .await?
    };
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
        &addresses,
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
    match &config.security {
        Security::Plaintext => Ok(Stream::Plain(socket)),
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
            Ok(Stream::Tls(Box::new(stream)))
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
