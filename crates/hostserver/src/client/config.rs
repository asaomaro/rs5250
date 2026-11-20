//! Validated immutable configuration keeps TLS trust and deadlines out of the byte codec.
use super::error::{ClientError, ClientErrorKind as K, Delivery, Phase};
use crate::{
    handshake::Service,
    limits::WireLimits,
    portmap::{MAPPER_PORT, Target},
};
use rustls::{RootCertStore, pki_types::CertificateDer};
use std::{fmt, net::IpAddr, num::NonZeroU16, sync::Arc, time::Duration};

/// Validated ASCII DNS name or unbracketed IP literal; formatting never prints its value.
#[derive(Clone)]
pub struct Host {
    value: String,
    ip: Option<IpAddr>,
}
impl Host {
    /// Reject URL, port, whitespace and ambiguous DNS label forms before resolver preparation.
    pub fn new(value: &str) -> Result<Self, ClientError> {
        let ip = value.parse::<IpAddr>().ok();
        if ip.is_none() && !ts5250_base::native_dns::valid_ascii_dns_name(value) {
            return Err(invalid());
        }
        Ok(Self {
            value: value.to_owned(),
            ip,
        })
    }
    /// Borrow the validated name only inside the connection owner.
    pub(crate) fn name(&self) -> &str {
        &self.value
    }
    /// IP literals bypass all resolver configuration and tasks.
    pub(crate) fn ip(&self) -> Option<IpAddr> {
        self.ip
    }
}
impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Host { redacted }")
    }
}
/// A caller may bypass discovery only with a nonzero explicit port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortSelection {
    Discover,
    Explicit(NonZeroU16),
}
/// Validated stage durations; no setter can introduce an unbounded or zero timeout.
#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    overall: Duration,
    dns: Duration,
    tcp: Duration,
    tls: Duration,
    handshake: Duration,
    operation: Duration,
    close: Duration,
}
impl Timeouts {
    /// Apply the same nonzero, at-most-one-day admission to every stage.
    pub fn new(
        overall: Duration,
        dns: Duration,
        tcp: Duration,
        tls: Duration,
        handshake: Duration,
        operation: Duration,
        close: Duration,
    ) -> Result<Self, ClientError> {
        if [overall, dns, tcp, tls, handshake, operation, close]
            .into_iter()
            .any(|d| d.is_zero() || d > Duration::from_secs(86400))
        {
            return Err(invalid());
        }
        Ok(Self {
            overall,
            dns,
            tcp,
            tls,
            handshake,
            operation,
            close,
        })
    }
    /// Overall operation timeout.
    pub const fn overall(self) -> Duration {
        self.overall
    }
    /// Resolver timeout.
    pub const fn dns(self) -> Duration {
        self.dns
    }
    /// TCP establishment timeout.
    pub const fn tcp(self) -> Duration {
        self.tcp
    }
    /// TLS handshake timeout.
    pub const fn tls(self) -> Duration {
        self.tls
    }
    /// Protocol handshake timeout shared by partial reads and writes.
    pub const fn handshake(self) -> Duration {
        self.handshake
    }
    /// Post-bootstrap exchange timeout.
    pub const fn operation(self) -> Duration {
        self.operation
    }
    /// Normal close timeout.
    pub const fn close(self) -> Duration {
        self.close
    }
}
impl Default for Timeouts {
    fn default() -> Self {
        Self {
            overall: Duration::from_secs(30),
            dns: Duration::from_secs(5),
            tcp: Duration::from_secs(5),
            tls: Duration::from_secs(5),
            handshake: Duration::from_secs(5),
            operation: Duration::from_secs(30),
            close: Duration::from_secs(2),
        }
    }
}
/// Explicit roots only; certificate paths and system stores remain outside this library.
#[derive(Clone)]
pub struct TlsTrust {
    roots: Arc<RootCertStore>,
}
impl TlsTrust {
    /// Check all DER sizes before parsing any certificate; invalid entries are never silently ignored.
    pub fn from_der(certs: &[Vec<u8>]) -> Result<Self, ClientError> {
        if certs.is_empty() || certs.len() > 256 {
            return Err(invalid());
        }
        let mut total = 0usize;
        for cert in certs {
            total = total.checked_add(cert.len()).ok_or_else(invalid)?;
            if cert.is_empty() || cert.len() > 65536 || total > 4 * 1024 * 1024 {
                return Err(invalid());
            }
        }
        let mut roots = RootCertStore::empty();
        for cert in certs {
            roots
                .add(CertificateDer::from(cert.as_slice()))
                .map_err(|_| invalid())?;
        }
        Ok(Self {
            roots: Arc::new(roots),
        })
    }
}
impl fmt::Debug for TlsTrust {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TlsTrust { redacted }")
    }
}
#[derive(Clone)]
pub(crate) enum Security {
    Plaintext,
    Tls(Arc<rustls::ClientConfig>),
}
/// Native endpoint configuration contains no credentials and performs no network I/O.
#[derive(Clone)]
pub struct ClientConfig {
    pub(crate) host: Host,
    pub(crate) security: Security,
    ports: [PortSelection; 7],
    pub(crate) mapper_port: NonZeroU16,
    ddm_port: Option<NonZeroU16>,
    pub(crate) timeouts: Timeouts,
    pub(crate) wire_limits: WireLimits,
}
impl ClientConfig {
    /// Plaintext is a separate explicit choice, never a TLS failure fallback.
    pub fn plaintext(host: Host) -> Self {
        Self {
            host,
            security: Security::Plaintext,
            ports: [PortSelection::Discover; 7],
            ddm_port: None,
            mapper_port: NonZeroU16::new(MAPPER_PORT).expect("nonzero protocol constant"),
            timeouts: Timeouts::default(),
            wire_limits: WireLimits::default(),
        }
    }
    /// Build the pinned Ring verifier with explicit roots, normal name/time checks and no custom verifier.
    pub fn tls(host: Host, trust: TlsTrust) -> Result<Self, ClientError> {
        let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|_| invalid())?
        .with_root_certificates(trust.roots)
        .with_no_client_auth();
        let mut config = Self::plaintext(host);
        config.security = Security::Tls(Arc::new(tls));
        Ok(config)
    }
    /// Select discovery or an explicit sign-on port.
    pub fn with_signon_port(mut self, port: PortSelection) -> Self {
        self.ports[0] = port;
        self
    }
    /// Store an independent selection for a general service without exposing arbitrary identifiers.
    pub fn with_service_port(mut self, service: Service, port: PortSelection) -> Self {
        self.ports[index(Target::General(service))] = port;
        self
    }
    /// Select an explicit port for the separate DDM service.
    pub fn with_ddm_port(mut self, port: NonZeroU16) -> Self {
        self.ddm_port = Some(port);
        self
    }
    /// DDM uses its direct standard endpoint when no explicit port was selected (DDM F1).
    pub(crate) fn ddm_port(&self) -> u16 {
        self.ddm_port
            .map(NonZeroU16::get)
            .unwrap_or(match self.security {
                Security::Plaintext => 446,
                Security::Tls(_) => 448,
            })
    }
    /// Override the mapper endpoint without choosing a default service fallback.
    pub fn with_mapper_port(mut self, port: NonZeroU16) -> Self {
        self.mapper_port = port;
        self
    }
    /// Install previously validated durations.
    pub fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }
    /// Permit shrinking the pure codec limits, never expanding the client's hard admission caps.
    pub fn with_wire_limits(mut self, limits: WireLimits) -> Result<Self, ClientError> {
        let max = WireLimits::default();
        if limits.max_frame_bytes() > max.max_frame_bytes()
            || limits.max_parameters() > max.max_parameters()
            || limits.max_diagnostics() > max.max_diagnostics()
        {
            return Err(invalid());
        }
        self.wire_limits = limits;
        Ok(self)
    }
    /// Resolve a typed selection through the single configuration owner.
    pub(crate) fn selection(&self, target: Target) -> PortSelection {
        self.ports[index(target)]
    }
}
impl fmt::Debug for ClientConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ClientConfig { redacted }")
    }
}
/// Give each admitted target one stable slot without accepting source numeric service tags.
fn index(target: Target) -> usize {
    match target {
        Target::Signon => 0,
        Target::General(service) => match service {
            Service::Central => 1,
            Service::File => 2,
            Service::Print => 3,
            Service::Database => 4,
            Service::DataQueue => 5,
            Service::Command => 6,
        },
    }
}
/// Configuration errors never retain the rejected host or certificate.
fn invalid() -> ClientError {
    ClientError::new(K::InvalidConfig, Phase::Prepare, Delivery::NotSent)
}
/// Prepare discards its readiness bytes; bootstrap always requests another fresh seed (20261116-native-hostserver-client D22/D24).
pub(crate) fn entropy(phase: Phase, delivery: Delivery) -> Result<crate::auth::Seed, ClientError> {
    entropy_with(phase, delivery, |bytes| {
        getrandom::fill(bytes).map_err(|_| ())
    })
}
/// Own the buffer before invoking an RNG, including a partially written failure result.
fn entropy_with(
    phase: Phase,
    delivery: Delivery,
    fill: impl FnOnce(&mut [u8]) -> Result<(), ()>,
) -> Result<crate::auth::Seed, ClientError> {
    let mut bytes = zeroize::Zeroizing::new([0u8; 8]);
    fill(&mut bytes[..]).map_err(|_| ClientError::new(K::Entropy, phase, delivery))?;
    Ok(crate::auth::Seed::new(*bytes))
}
/// Absolute monotonic deadline; stage limits cannot extend an overall conversation.
#[derive(Clone, Copy)]
pub(crate) struct Deadline(tokio::time::Instant);
impl Deadline {
    /// Share the already-constrained absolute deadline with the resolver.
    pub(crate) fn instant(self) -> tokio::time::Instant {
        self.0
    }
    /// Start at operation admission, including explicit caller Database deadlines; Client preparation does not start a clock.
    pub(crate) fn after(duration: Duration) -> Self {
        Self(tokio::time::Instant::now() + duration)
    }
    /// Restrict a stage without moving its parent's absolute deadline.
    pub(crate) fn stage(self, duration: Duration) -> Self {
        Self(self.0.min(tokio::time::Instant::now() + duration))
    }
    /// Reject expiry before synchronous codec/allocation work.
    pub(crate) fn check(self, phase: Phase, delivery: Delivery) -> Result<(), ClientError> {
        if tokio::time::Instant::now() >= self.0 {
            Err(ClientError::new(K::Timeout, phase, delivery))
        } else {
            Ok(())
        }
    }
    /// Apply one fixed deadline to an entire future, including all partial I/O.
    pub(crate) async fn run<T>(
        self,
        phase: Phase,
        delivery: Delivery,
        future: impl std::future::Future<Output = Result<T, ClientError>>,
    ) -> Result<T, ClientError> {
        self.check(phase, delivery)?;
        let output = tokio::time::timeout_at(self.0, future)
            .await
            .map_err(|_| ClientError::new(K::Timeout, phase, delivery))??;
        // A final non-yielding poll can finish after the timer; reject and drop its owned result before returning success.
        self.check(phase, delivery)?;
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::AsyncReadExt,
        net::{TcpListener, TcpStream},
    };
    /// Model synchronous final TLS verification, with an owned real socket proving late success is discarded.
    #[tokio::test]
    async fn non_yielding_success_still_obeys_stage_deadline_and_drops_its_socket() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let deadline = Deadline::after(Duration::from_secs(5)).stage(Duration::from_secs(1));
        let result = deadline
            .run(Phase::Tls, Delivery::NotSent, async move {
                std::thread::sleep(Duration::from_millis(1100));
                Ok(stream)
            })
            .await;
        let error = result.unwrap_err();
        assert_eq!(error.kind(), K::Timeout);
        assert_eq!(error.phase(), Phase::Tls);
        assert_eq!(error.delivery(), Delivery::NotSent);
        let mut byte = [0u8; 1];
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), peer.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    }
    /// Controlled input makes failure classification and one fresh allocation per call observable without weakening production RNG.
    #[test]
    fn entropy_failure_is_fixed_and_success_is_not_cached() {
        let error = entropy_with(Phase::Prepare, Delivery::NotSent, |bytes| {
            bytes.fill(0x5a);
            Err(())
        })
        .unwrap_err();
        assert_eq!(error.kind(), K::Entropy);
        assert_eq!(error.phase(), Phase::Prepare);
        assert_eq!(error.delivery(), Delivery::NotSent);
        assert!(!format!("{error:?}").contains("5a"));
        let calls = std::cell::Cell::new(0u8);
        let fill = |bytes: &mut [u8]| {
            calls.set(calls.get() + 1);
            bytes.fill(calls.get());
            Ok(())
        };
        let first = entropy_with(Phase::Seed, Delivery::NotSent, fill).unwrap();
        let second = entropy_with(Phase::Seed, Delivery::NotSent, fill).unwrap();
        assert_eq!(calls.get(), 2);
        assert!(first.expose() != second.expose());
    }
}
