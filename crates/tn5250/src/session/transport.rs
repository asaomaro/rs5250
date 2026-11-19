//! Direct TCP and verified TLS share the same close and partial-write contract.
use rustls::{
    RootCertStore,
    pki_types::{CertificateDer, ServerName},
};
use std::{
    fmt,
    net::{IpAddr, SocketAddr},
    num::NonZeroU16,
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    time::{self, Instant},
};
use tokio_rustls::TlsConnector;
use ts5250_base::native_dns::{DnsError, PreparedDns, valid_ascii_dns_name};

use super::replay::{ReplayReader, ReplayScript};
use super::trace::{Recorder, TraceCapture, TraceEnd, TraceKind, TraceWriteOutcome};

/// The stage where a connection stopped, independent of the address or OS message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportPhase {
    Prepare,
    Resolve,
    Connect,
    Tls,
    Read,
    Write,
    Close,
}

/// Fixed diagnostics avoid retaining network, certificate or target strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportFailure {
    InvalidConfiguration,
    Resolve,
    Limit,
    Connect,
    Tls,
    Io,
    Timeout,
    Eof,
    Closed,
}

/// A write failure cannot prove what the peer received, even if its first partial write failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportDelivery {
    NotSent,
    PossiblySent,
}

/// Safe diagnostic data suitable for an application event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransportError {
    pub phase: TransportPhase,
    pub failure: TransportFailure,
    pub delivery: TransportDelivery,
}
impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TN5250 transport {:?} in {:?}", self.failure, self.phase)
    }
}
impl std::error::Error for TransportError {}

impl TransportError {
    fn local(phase: TransportPhase, failure: TransportFailure) -> Self {
        Self {
            phase,
            failure,
            delivery: TransportDelivery::NotSent,
        }
    }

    fn invalid() -> Self {
        Self::local(
            TransportPhase::Prepare,
            TransportFailure::InvalidConfiguration,
        )
    }

    fn dns(error: DnsError) -> Self {
        let failure = match error {
            DnsError::InvalidConfig => TransportFailure::InvalidConfiguration,
            DnsError::Resolve => TransportFailure::Resolve,
            DnsError::Limit | DnsError::Allocation => TransportFailure::Limit,
            DnsError::Timeout => TransportFailure::Timeout,
        };
        Self::local(TransportPhase::Resolve, failure)
    }

    fn writing(failure: TransportFailure) -> Self {
        Self {
            phase: TransportPhase::Write,
            failure,
            delivery: TransportDelivery::PossiblySent,
        }
    }
}

/// Individual establishment phases can shorten the operation's absolute deadline.
#[derive(Debug, Clone, Copy)]
pub struct ConnectTimeouts {
    dns: Duration,
    tcp: Duration,
    tls: Duration,
}
impl ConnectTimeouts {
    /// All phase limits must be positive and finite before an address can be opened.
    pub fn new(dns: Duration, tcp: Duration, tls: Duration) -> Result<Self, TransportError> {
        if [dns, tcp, tls]
            .into_iter()
            .any(|value| value.is_zero() || value > Duration::from_secs(86_400))
        {
            return Err(TransportError::invalid());
        }
        Ok(Self { dns, tcp, tls })
    }
}
impl Default for ConnectTimeouts {
    fn default() -> Self {
        Self {
            dns: Duration::from_secs(5),
            tcp: Duration::from_secs(10),
            tls: Duration::from_secs(10),
        }
    }
}

/// A connection's security choice is explicit, including the trust roots for TLS.
#[derive(Debug, Clone)]
pub enum TransportSecurity {
    Plaintext,
    Tls(TlsTrust),
}

/// Trust roots are parsed once, before they can participate in a handshake.
#[derive(Clone)]
pub struct TlsTrust(Arc<rustls::ClientConfig>);
impl fmt::Debug for TlsTrust {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TlsTrust { redacted }")
    }
}
impl TlsTrust {
    /// Require every supplied DER certificate to be accepted by the verifier.
    pub fn from_der(certs: &[&[u8]]) -> Result<Self, TransportError> {
        if certs.is_empty() || certs.len() > 256 {
            return Err(TransportError::invalid());
        }
        let mut total = 0usize;
        for cert in certs {
            if cert.is_empty() || cert.len() > 65_536 {
                return Err(TransportError::invalid());
            }
            total += cert.len();
        }
        if total > 4 * 1024 * 1024 {
            return Err(TransportError::invalid());
        }
        let mut roots = RootCertStore::empty();
        for cert in certs {
            roots
                .add(CertificateDer::from(*cert))
                .map_err(|_| TransportError::invalid())?;
        }
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|_| TransportError::invalid())?
        .with_root_certificates(roots)
        .with_no_client_auth();
        Ok(Self(Arc::new(config)))
    }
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
struct TlsTarget {
    name: ServerName<'static>,
    trust: TlsTrust,
}

/// A validated endpoint. Preparing a DNS name reads OS configuration without initiating network work.
#[derive(Clone)]
pub struct TransportConfig {
    endpoint: Endpoint,
    port: NonZeroU16,
    tls: Option<TlsTarget>,
    timeouts: ConnectTimeouts,
}
impl fmt::Debug for TransportConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TransportConfig")
            .field("tls", &self.tls.is_some())
            .field("timeouts", &self.timeouts)
            .finish_non_exhaustive()
    }
}
impl TransportConfig {
    /// Fix the DNS or IP identity independently of the eventual TCP candidate.
    pub fn prepare(
        host: &str,
        port: NonZeroU16,
        security: TransportSecurity,
        timeouts: ConnectTimeouts,
    ) -> Result<Self, TransportError> {
        let ip = host.parse::<IpAddr>().ok();
        if ip.is_none() && !valid_ascii_dns_name(host) {
            return Err(TransportError::invalid());
        }
        let tls = match security {
            TransportSecurity::Plaintext => None,
            TransportSecurity::Tls(trust) => {
                let name = match ip {
                    Some(ip) => ServerName::IpAddress(ip.into()),
                    None => ServerName::try_from(host.strip_suffix('.').unwrap_or(host).to_owned())
                        .map_err(|_| TransportError::invalid())?,
                };
                Some(TlsTarget { name, trust })
            }
        };
        let endpoint = match ip {
            Some(ip) => Endpoint::Ip(ip),
            None => Endpoint::Dns {
                name: host.to_owned(),
                resolver: Arc::new(PreparedDns::system().map_err(TransportError::dns)?),
            },
        };
        Ok(Self {
            endpoint,
            port,
            tls,
            timeouts,
        })
    }

    /// Open in the current Tokio runtime. Once TCP succeeds, a failed handshake closes that
    /// socket with no further candidate or security downgrade.
    pub async fn open(&self, deadline: Instant) -> Result<Transport, TransportError> {
        match &self.endpoint {
            Endpoint::Ip(ip) => self.open_addresses(&[*ip], deadline).await,
            Endpoint::Dns { name, resolver } => {
                let addresses = resolver
                    .resolve(name, phase_deadline(deadline, self.timeouts.dns))
                    .await
                    .map_err(TransportError::dns)?;
                self.open_addresses(&addresses, deadline).await
            }
        }
    }

    /// Open one connection and record its establishment using a single-use capture.
    pub async fn open_traced(
        &self,
        deadline: Instant,
        capture: TraceCapture,
    ) -> Result<Transport, TransportError> {
        let mut recorder = capture.start();
        match self.open(deadline).await {
            Ok(transport) => Ok(transport.with_trace(recorder)),
            Err(error) => {
                recorder.end(TraceEnd::Failed(error));
                Err(error)
            }
        }
    }

    async fn open_addresses(
        &self,
        addresses: &[IpAddr],
        deadline: Instant,
    ) -> Result<Transport, TransportError> {
        let tcp_deadline = phase_deadline(deadline, self.timeouts.tcp);
        let socket = connect(addresses, self.port, tcp_deadline).await?;
        socket
            .set_nodelay(true)
            .map_err(|_| TransportError::local(TransportPhase::Connect, TransportFailure::Io))?;
        let stream: Box<dyn Stream> = if let Some(target) = &self.tls {
            let tls = TlsConnector::from(target.trust.0.clone());
            let deadline = phase_deadline(deadline, self.timeouts.tls);
            let phase = TransportPhase::Tls;
            Box::new(
                run_until(
                    deadline,
                    TransportError::local(phase, TransportFailure::Timeout),
                    async {
                        tls.connect_with(target.name.clone(), socket, |connection| {
                            connection.set_buffer_limit(Some(65_536))
                        })
                        .await
                        .map_err(|_| TransportError::local(phase, TransportFailure::Tls))
                    },
                )
                .await?,
            )
        } else {
            Box::new(socket)
        };
        Ok(Transport {
            stream: Some(stream),
            trace: None,
        })
    }
}

async fn connect(
    addresses: &[IpAddr],
    port: NonZeroU16,
    deadline: Instant,
) -> Result<TcpStream, TransportError> {
    let phase = TransportPhase::Connect;
    run_until(
        deadline,
        TransportError::local(phase, TransportFailure::Timeout),
        async {
            for address in addresses {
                if Instant::now() >= deadline {
                    return Err(TransportError::local(phase, TransportFailure::Timeout));
                }
                if let Ok(socket) = TcpStream::connect(SocketAddr::new(*address, port.get())).await
                {
                    return Ok(socket);
                }
            }
            Err(TransportError::local(phase, TransportFailure::Connect))
        },
    )
    .await
}

/// One monotonic deadline owns all partial I/O and also rejects a late ready result.
async fn run_until<T>(
    deadline: Instant,
    timeout: TransportError,
    operation: impl Future<Output = Result<T, TransportError>>,
) -> Result<T, TransportError> {
    if Instant::now() >= deadline {
        return Err(timeout);
    }
    let outcome = time::timeout_at(deadline, operation)
        .await
        .map_err(|_| timeout)?;
    if Instant::now() >= deadline {
        return Err(timeout);
    }
    outcome
}

fn phase_deadline(overall: Instant, limit: Duration) -> Instant {
    overall.min(Instant::now() + limit)
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

/// Own a single connection. A polled write owns the stream until it successfully flushes.
pub struct Transport {
    stream: Option<Box<dyn Stream>>,
    trace: Option<Recorder>,
}
impl Transport {
    /// Open a transport from a validated, in-memory script in a Tokio runtime with timers.
    pub fn open_replay(
        script: ReplayScript,
        capture: Option<TraceCapture>,
    ) -> (Self, ReplayReader) {
        let (stream, reader) = script.start();
        let transport = Self {
            stream: Some(Box::new(stream)),
            trace: None,
        };
        let transport = match capture {
            Some(capture) => transport.with_trace(capture.start()),
            None => transport,
        };
        (transport, reader)
    }

    fn with_trace(mut self, recorder: Recorder) -> Self {
        recorder.record(TraceKind::Opened);
        self.trace = Some(recorder);
        self
    }

    #[cfg(test)]
    pub(crate) fn test_stream(stream: tokio::io::DuplexStream) -> Self {
        Self {
            stream: Some(Box::new(stream)),
            trace: None,
        }
    }

    /// A single nonempty read is cancellation-safe while an event owner is idle.
    pub async fn read(&mut self, buffer: &mut [u8]) -> Result<usize, TransportError> {
        let phase = TransportPhase::Read;
        if buffer.is_empty() {
            return Err(TransportError::local(
                phase,
                TransportFailure::InvalidConfiguration,
            ));
        }
        let stream = self
            .stream
            .as_mut()
            .ok_or(TransportError::local(phase, TransportFailure::Closed))?;
        let result = match stream.read(buffer).await {
            Ok(0) => TransportFailure::Eof,
            Ok(length) => {
                if let Some(trace) = &self.trace {
                    trace.record(TraceKind::Read { bytes: length });
                }
                return Ok(length);
            }
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                TransportFailure::Eof
            }
            Err(_) => TransportFailure::Io,
        };
        self.stream.take();
        let error = TransportError::local(phase, result);
        if let Some(trace) = &mut self.trace {
            trace.end(TraceEnd::Failed(error));
        }
        Err(error)
    }

    /// Flush one frame. Any failure or drop after polling ends this stream's lifetime.
    pub async fn write(&mut self, frame: &[u8], deadline: Instant) -> Result<(), TransportError> {
        let phase = TransportPhase::Write;
        let mut stream = self
            .stream
            .take()
            .ok_or(TransportError::local(phase, TransportFailure::Closed))?;
        let write_trace = WriteTrace {
            recorder: self.trace.as_mut(),
            bytes: frame.len(),
        };
        let result = if Instant::now() >= deadline {
            Err(TransportError::local(phase, TransportFailure::Timeout))
        } else {
            run_until(
                deadline,
                TransportError::writing(TransportFailure::Timeout),
                async {
                    stream
                        .write_all(frame)
                        .await
                        .map_err(|_| TransportError::writing(TransportFailure::Io))?;
                    stream
                        .flush()
                        .await
                        .map_err(|_| TransportError::writing(TransportFailure::Io))
                },
            )
            .await
        };
        write_trace.complete(result);
        result?;
        self.stream = Some(stream);
        Ok(())
    }

    /// Bound local shutdown and release the socket even if the peer never replies.
    pub async fn close(mut self, deadline: Instant) -> Result<(), TransportError> {
        let Some(mut stream) = self.stream.take() else {
            return Ok(());
        };
        let phase = TransportPhase::Close;
        let result = run_until(
            deadline,
            TransportError::local(phase, TransportFailure::Timeout),
            async {
                stream
                    .shutdown()
                    .await
                    .map_err(|_| TransportError::local(phase, TransportFailure::Io))
            },
        )
        .await;
        if let Some(trace) = &mut self.trace {
            trace.end(match result {
                Ok(()) => TraceEnd::Closed,
                Err(error) => TraceEnd::Failed(error),
            });
        }
        result
    }
}

// The stream is already owned by the write future. Record its outcome before publishing the end.
struct WriteTrace<'a> {
    recorder: Option<&'a mut Recorder>,
    bytes: usize,
}

impl WriteTrace<'_> {
    fn complete(mut self, result: Result<(), TransportError>) {
        if let Some(recorder) = self.recorder.take() {
            recorder.record(TraceKind::Write {
                bytes: self.bytes,
                outcome: match result {
                    Ok(()) => TraceWriteOutcome::Flushed,
                    Err(error) => TraceWriteOutcome::Failed(error),
                },
            });
            if let Err(error) = result {
                recorder.end(TraceEnd::Failed(error));
            }
        }
    }
}

impl Drop for WriteTrace<'_> {
    fn drop(&mut self) {
        if let Some(recorder) = self.recorder.take() {
            recorder.record(TraceKind::Write {
                bytes: self.bytes,
                outcome: TraceWriteOutcome::CancelledPossiblySent,
            });
            recorder.end(TraceEnd::Dropped);
        }
    }
}

#[cfg(test)]
mod tests;
