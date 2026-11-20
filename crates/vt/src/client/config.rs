//! Establish exactly one TCP/TLS socket under the caller's startup deadline.
//! DNS candidates never change the TLS identity.

use std::{
    fmt,
    future::{Future, poll_fn},
    net::{IpAddr, SocketAddr},
    num::NonZeroU16,
    sync::Arc,
    task::Poll,
    time::Duration,
};

use rustls::{
    ClientConfig, RootCertStore,
    pki_types::{CertificateDer, ServerName},
};
use socket2::{SockRef, TcpKeepalive};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    time::{self, Instant},
};
use tokio_rustls::TlsConnector;
use ts5250_base::native_dns::{DnsError, PreparedDns, valid_ascii_dns_name};

use super::{ClientError, Failure, Phase};

pub(super) trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}
pub(super) type Socket = Box<dyn Stream>;

#[derive(Clone)]
pub struct TlsTrust(Arc<ClientConfig>);

impl fmt::Debug for TlsTrust {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("TlsTrust { redacted }")
    }
}

impl TlsTrust {
    /// Every supplied DER certificate must be accepted before opening a socket.
    pub fn from_der(certificates: &[&[u8]]) -> Result<Self, ClientError> {
        if certificates.is_empty()
            || certificates.len() > 256
            || certificates
                .iter()
                .any(|cert| cert.is_empty() || cert.len() > 65_536)
            || certificates.iter().map(|cert| cert.len()).sum::<usize>() > 4 * 1024 * 1024
        {
            return Err(ClientError::invalid());
        }
        let mut roots = RootCertStore::empty();
        for cert in certificates {
            roots
                .add(CertificateDer::from(*cert))
                .map_err(|_| ClientError::invalid())?;
        }
        let config =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .map_err(|_| ClientError::invalid())?
                .with_root_certificates(roots)
                .with_no_client_auth();
        Ok(Self(Arc::new(config)))
    }
}

#[derive(Clone, Debug)]
pub enum Security {
    Plaintext,
    Tls(TlsTrust),
}

#[derive(Clone)]
enum Endpoint {
    Ip(IpAddr),
    Dns {
        name: String,
        resolver: Arc<PreparedDns>,
    },
}

#[derive(Clone)]
pub(super) struct TlsTarget {
    pub(super) name: ServerName<'static>,
    trust: TlsTrust,
}

/// Local validation and resolver preparation do not perform any network I/O.
#[derive(Clone)]
pub struct ConnectionConfig {
    endpoint: Endpoint,
    port: NonZeroU16,
    pub(super) tls: Option<TlsTarget>,
    keepalive: Option<Duration>,
    write_delay: Option<Duration>,
}

impl fmt::Debug for ConnectionConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConnectionConfig")
            .field("tls", &self.tls.is_some())
            .field("keepalive", &self.keepalive)
            .finish_non_exhaustive()
    }
}

impl ConnectionConfig {
    pub fn prepare(host: &str, port: NonZeroU16, security: Security) -> Result<Self, ClientError> {
        let ip = host.parse::<IpAddr>().ok();
        if ip.is_none() && !valid_ascii_dns_name(host) {
            return Err(ClientError::invalid());
        }
        let tls = match security {
            Security::Plaintext => None,
            Security::Tls(trust) => {
                let name = match ip {
                    Some(ip) => ServerName::IpAddress(ip.into()),
                    None => ServerName::try_from(host.strip_suffix('.').unwrap_or(host).to_owned())
                        .map_err(|_| ClientError::invalid())?,
                };
                Some(TlsTarget { name, trust })
            }
        };
        let endpoint = match ip {
            Some(ip) => Endpoint::Ip(ip),
            None => Endpoint::Dns {
                name: host.to_owned(),
                resolver: Arc::new(PreparedDns::system().map_err(dns_error)?),
            },
        };
        Ok(Self {
            endpoint,
            port,
            tls,
            keepalive: None,
            write_delay: None,
        })
    }

    /// Enable OS keepalive after the specified idle interval. Each OS controls
    /// its probe cadence and retry defaults.
    pub fn with_keepalive(mut self, idle: Duration) -> Result<Self, ClientError> {
        if !(1..=86_400).contains(&idle.as_secs()) || idle.subsec_nanos() != 0 {
            return Err(ClientError::invalid());
        }
        self.keepalive = Some(idle);
        Ok(self)
    }

    /// Override the interval between adjacent user input units, including
    /// units from separate calls. Zero disables pacing.
    pub fn with_write_delay(mut self, delay: Duration) -> Self {
        self.write_delay = Some(delay);
        self
    }

    pub(super) fn write_delay(&self, ibm_i: bool) -> Duration {
        self.write_delay.unwrap_or_else(|| {
            if ibm_i {
                Duration::from_millis(20)
            } else {
                Duration::ZERO
            }
        })
    }

    pub(super) async fn open(&self, deadline: Instant) -> Result<Socket, ClientError> {
        let addresses = match &self.endpoint {
            Endpoint::Ip(ip) => vec![*ip],
            Endpoint::Dns { name, resolver } => {
                resolver.resolve(name, deadline).await.map_err(dns_error)?
            }
        };
        let socket = before(deadline, Phase::Connect, async {
            for ip in addresses {
                if Instant::now() >= deadline {
                    return Err(ClientError::local(Phase::Connect, Failure::Timeout));
                }
                if let Ok(socket) = TcpStream::connect(SocketAddr::new(ip, self.port.get())).await {
                    return Ok(socket);
                }
            }
            Err(ClientError::local(Phase::Connect, Failure::Connect))
        })
        .await?;
        if Instant::now() >= deadline {
            return Err(ClientError::local(Phase::Connect, Failure::Timeout));
        }
        let failure = |_| ClientError::local(Phase::Connect, Failure::Io);
        socket.set_nodelay(true).map_err(failure)?;
        if let Some(idle) = self.keepalive {
            SockRef::from(&socket)
                .set_tcp_keepalive(&TcpKeepalive::new().with_time(idle))
                .map_err(failure)?;
        }
        let Some(tls) = &self.tls else {
            return Ok(Box::new(socket));
        };
        let connector = TlsConnector::from(tls.trust.0.clone());
        let stream = before(deadline, Phase::Tls, async {
            connector
                .connect_with(tls.name.clone(), socket, |connection| {
                    connection.set_buffer_limit(Some(65_536));
                })
                .await
                .map_err(|_| ClientError::local(Phase::Tls, Failure::Tls))
        })
        .await?;
        if Instant::now() >= deadline {
            return Err(ClientError::local(Phase::Tls, Failure::Timeout));
        }
        Ok(Box::new(stream))
    }
}

pub(super) async fn before<T>(
    deadline: Instant,
    phase: Phase,
    operation: impl Future<Output = Result<T, ClientError>>,
) -> Result<T, ClientError> {
    let timeout = ClientError::local(phase, Failure::Timeout);
    if Instant::now() >= deadline {
        return Err(timeout);
    }
    let mut operation = std::pin::pin!(operation);
    // A previously blocked write can become ready after its timer. Check the
    // clock before polling the I/O again, even if both have just been woken.
    let checked = poll_fn(|context| {
        if Instant::now() >= deadline {
            return Poll::Ready(Err(timeout));
        }
        operation.as_mut().poll(context)
    });
    tokio::select! {
        biased;
        () = time::sleep_until(deadline) => Err(timeout),
        result = checked => result,
    }
}

fn dns_error(error: DnsError) -> ClientError {
    let failure = match error {
        DnsError::InvalidConfig => Failure::InvalidConfiguration,
        DnsError::Resolve => Failure::Resolve,
        DnsError::Limit | DnsError::Allocation => Failure::Limit,
        DnsError::Timeout => Failure::Timeout,
    };
    ClientError::local(Phase::Resolve, failure)
}
