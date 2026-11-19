//! The parent, exchange, and in-flight read successively own the socket; only explicit finish returns it.
use super::{
    config::Deadline,
    error::{ClientError, ClientErrorKind as K, Delivery, Phase, codec},
    frame::{self, Budget},
    transport::{Stream, io_error},
};
use crate::{limits::WireLimits, secret::SecretBytes};
use tokio::io::AsyncWriteExt;

pub(crate) struct FramedConnection {
    stream: Option<Stream>,
    server: u16,
    next: u32,
    limits: WireLimits,
}
impl FramedConnection {
    /// A selected transport starts normal correlations at one; raw bootstrap zero is separate.
    pub(crate) fn new(stream: Stream, server: u16, limits: WireLimits) -> Self {
        Self {
            stream: Some(stream),
            server,
            next: 1,
            limits,
        }
    }
    /// Lower prefix admission without raising caller policy or changing unrelated wire capacities.
    /// Invalid policy consumes the socket before reporting the existing closed-error contract.
    pub(crate) fn lower_frame_limit(
        &mut self,
        requested: usize,
        phase: Phase,
    ) -> Result<usize, ClientError> {
        if requested < 20 {
            self.stream.take();
            return Err(ClientError::new(K::InvalidConfig, phase, Delivery::NotSent));
        }
        if self.stream.is_none() {
            return Err(ClientError::new(K::Closed, phase, Delivery::NotSent));
        }
        let effective = self.limits.max_frame_bytes().min(requested);
        let limits = WireLimits::new(
            effective,
            self.limits.max_parameters(),
            self.limits.max_diagnostics(),
        );
        match limits {
            Ok(limits) => {
                self.limits = limits;
                Ok(effective)
            }
            Err(_) => {
                self.stream.take();
                Err(ClientError::new(K::InvalidConfig, phase, Delivery::NotSent))
            }
        }
    }
    /// A cancelled exchange leaves no stream to admit another operation.
    pub(crate) fn is_open(&self) -> bool {
        self.stream.is_some()
    }
    /// Abort consumes the actual socket even when admission fails before an exchange takes it.
    pub(crate) fn abort(&mut self) {
        self.stream.take();
    }
    /// Keep the charged SQL owner alive through its write, binding without a payload copy.
    pub(crate) async fn begin_database(
        &mut self,
        request: crate::database::wire::OwnedRequest,
        work: &mut crate::database::limits::OperationWork<'_>,
        deadline: Deadline,
        phase: Phase,
    ) -> Result<Exchange<'_>, super::database::exchange::ExchangeError> {
        self.begin_database_with_write_admission(request, work, deadline, phase, || Ok(()))
            .await
    }

    /// The cancellation gate is checked only after all local framing admission and at the first write poll.
    pub(crate) async fn begin_database_with_write_admission(
        &mut self,
        mut request: crate::database::wire::OwnedRequest,
        work: &mut crate::database::limits::OperationWork<'_>,
        deadline: Deadline,
        phase: Phase,
        admit: impl FnOnce() -> crate::database::error::Result<()>,
    ) -> Result<Exchange<'_>, super::database::exchange::ExchangeError> {
        use super::database::exchange::ExchangeError;
        let admission = (|| -> Result<u32, ExchangeError> {
            deadline.check(phase, Delivery::NotSent)?;
            let correlation = self.next;
            let next = correlation
                .checked_add(1)
                .ok_or_else(|| ClientError::new(K::Limit, phase, Delivery::NotSent))?;
            let correlation = std::num::NonZeroU32::new(correlation)
                .ok_or_else(|| ClientError::new(K::Limit, phase, Delivery::NotSent))?;
            request
                .bind_correlation(correlation, work)
                .map_err(ExchangeError::Local)?;
            work.frame(request.expose().len())
                .map_err(ExchangeError::Local)?;
            self.next = next;
            Ok(correlation.get())
        })();
        let correlation = match admission {
            Ok(correlation) => correlation,
            Err(error) => {
                self.abort();
                return Err(error);
            }
        };
        let mut stream = self
            .stream
            .take()
            .ok_or_else(|| ClientError::new(K::Closed, phase, Delivery::NotSent))?;
        frame::send_bytes_with(
            &mut stream,
            request.expose(),
            self.limits,
            deadline,
            phase,
            admit,
        )
        .await?
        .map_err(ExchangeError::Local)?;
        drop(request);
        Ok(Exchange {
            owner: self,
            stream: Some(stream),
            correlation,
            deadline,
            phase,
            budget: Budget::new(),
        })
    }
    /// Test only: place the existing counter at a checked boundary without changing production construction.
    #[cfg(test)]
    pub(crate) fn test_set_next_correlation(&mut self, next: u32) {
        self.next = next;
    }
    /// Test only: reuse the existing eight-byte writer stall with this owner's actual selected TCP socket.
    #[cfg(test)]
    pub(crate) fn test_stall_write_after(&mut self, remaining: usize) {
        self.stream = self.stream.take().map(|stream| match stream {
            Stream::Plain(stream) => Stream::WriteStall { stream, remaining },
            _ => panic!("test requires a plain loopback socket"),
        });
    }
    /// Bootstrap uses a protocol-fixed correlation without consuming the normal counter.
    pub(crate) async fn begin_raw(
        &mut self,
        correlation: u32,
        factory: impl FnOnce(u32) -> Result<SecretBytes, crate::error::Error>,
        deadline: Deadline,
        phase: Phase,
    ) -> Result<Exchange<'_>, ClientError> {
        self.begin(correlation, factory, deadline, phase).await
    }
    /// Never wrap and reuse a correlation; exhaustion closes before another request can be encoded.
    pub(crate) async fn begin_exchange(
        &mut self,
        factory: impl FnOnce(u32) -> Result<SecretBytes, crate::error::Error>,
        deadline: Deadline,
        phase: Phase,
    ) -> Result<Exchange<'_>, ClientError> {
        let correlation = self.next;
        let Some(next) = self.next.checked_add(1) else {
            self.stream.take();
            return Err(ClientError::new(K::Limit, phase, Delivery::NotSent));
        };
        self.next = next;
        self.begin(correlation, factory, deadline, phase).await
    }
    /// The local socket is the lease during construction; every error or cancelled await drops it.
    async fn begin(
        &mut self,
        correlation: u32,
        factory: impl FnOnce(u32) -> Result<SecretBytes, crate::error::Error>,
        deadline: Deadline,
        phase: Phase,
    ) -> Result<Exchange<'_>, ClientError> {
        let mut stream = self
            .stream
            .take()
            .ok_or_else(|| ClientError::new(K::Closed, phase, Delivery::NotSent))?;
        deadline.check(phase, Delivery::NotSent)?;
        let request = factory(correlation).map_err(|e| codec(e, phase, Delivery::NotSent))?;
        frame::send(&mut stream, &request, self.limits, deadline, phase).await?;
        drop(request);
        Ok(Exchange {
            owner: self,
            stream: Some(stream),
            correlation,
            deadline,
            phase,
            budget: Budget::new(),
        })
    }
}
impl FramedConnection {
    /// EndJob is a fresh raw-zero request, not a normal-correlation exchange (20261116-native-hostserver-client F11/D24).
    pub(crate) async fn close(
        &mut self,
        service: Option<crate::handshake::CloseService>,
        deadline: Deadline,
    ) -> Result<(), ClientError> {
        if let Some(service) = service {
            let limits = self.limits;
            self.begin_raw(
                0,
                |correlation| crate::handshake::encode_close(service, correlation, limits),
                deadline,
                Phase::Close,
            )
            .await?
            .shutdown()
            .await
        } else {
            let mut stream = self
                .stream
                .take()
                .ok_or_else(|| ClientError::new(K::Closed, Phase::Close, Delivery::NotSent))?;
            deadline
                .run(Phase::Close, Delivery::NotSent, async {
                    stream
                        .shutdown()
                        .await
                        .map_err(|e| io_error(e, Phase::Close, Delivery::NotSent))
                })
                .await
        }
    }
}
/// An authenticated service owns its stream and reply; neither credentials nor an RNG seed are retained.
/// ```compile_fail
/// use ts5250_hostserver::client::{Connection, Phase};
/// fn handoff(connection: Connection) { let _ = connection.into_database_parts(40, Phase::Exchange); }
/// ```
pub struct Connection {
    framed: FramedConnection,
    service: crate::handshake::Service,
    peer: std::net::IpAddr,
    metadata: crate::handshake::StartServiceReply,
    authenticated_version: u32,
    close_timeout: std::time::Duration,
    context: std::sync::Arc<super::PreparedContext>,
}
impl Connection {
    /// Only a successful bootstrap can construct a public connection.
    pub(crate) fn new(
        framed: FramedConnection,
        service: crate::handshake::Service,
        peer: std::net::IpAddr,
        metadata: crate::handshake::StartServiceReply,
        authenticated_version: u32,
        close_timeout: std::time::Duration,
        context: std::sync::Arc<super::PreparedContext>,
    ) -> Self {
        Self {
            framed,
            service,
            peer,
            metadata,
            authenticated_version,
            close_timeout,
            context,
        }
    }
    /// Explicitly borrow the already validated reply; implicit formatting never exposes its identifiers.
    pub fn metadata(&self) -> &crate::handshake::StartServiceReply {
        &self.metadata
    }
    /// Inspect the typed service without revealing connection identifiers.
    pub const fn service(&self) -> crate::handshake::Service {
        self.service
    }
    /// Explicitly inspect the selected address; it is never included in Debug, errors or automatic serialization.
    pub const fn peer_ip(&self) -> std::net::IpAddr {
        self.peer
    }
    /// Explicitly inspect the exact version required during authentication; implicit formatting stays redacted.
    pub const fn authenticated_version(&self) -> u32 {
        self.authenticated_version
    }
    /// Consume only a Command connection; failure drops its real socket instead of returning a live closed-error.
    pub(crate) fn into_command_parts(
        mut self,
        requested_frame_cap: usize,
        phase: Phase,
    ) -> Result<CommandParts, ClientError> {
        if self.service != crate::handshake::Service::Command {
            return Err(ClientError::new(K::InvalidConfig, phase, Delivery::NotSent));
        }
        let effective_frame_cap = self.framed.lower_frame_limit(requested_frame_cap, phase)?;
        Ok(CommandParts {
            framed: self.framed,
            authenticated_version: self.authenticated_version,
            metadata: self.metadata,
            peer: self.peer,
            close_timeout: self.close_timeout,
            effective_frame_cap,
        })
    }
    /// Transfer a Database socket once; invalid service or cap consumes it without a wire cleanup attempt.
    pub(crate) fn into_database_parts(
        mut self,
        requested_frame_cap: usize,
        phase: Phase,
    ) -> Result<DatabaseParts, ClientError> {
        if self.service != crate::handshake::Service::Database || requested_frame_cap < 40 {
            return Err(ClientError::new(K::InvalidConfig, phase, Delivery::NotSent));
        }
        let effective_frame_cap = self.framed.lower_frame_limit(requested_frame_cap, phase)?;
        if effective_frame_cap < 40 {
            return Err(ClientError::new(K::InvalidConfig, phase, Delivery::NotSent));
        }
        Ok(DatabaseParts {
            framed: self.framed,
            authenticated_version: self.authenticated_version,
            metadata: self.metadata,
            peer: self.peer,
            close_timeout: self.close_timeout,
            effective_frame_cap,
            context: self.context,
        })
    }
    /// Consume the signed-in Print service and apply its smaller framing policy.
    pub(crate) fn into_print_parts(mut self, phase: Phase) -> Result<PrintParts, ClientError> {
        use crate::{
            handshake::Service,
            spool::print_wire::{CP_CAP, FRAME_CAP},
        };
        if self.service != Service::Print {
            return Err(ClientError::new(K::InvalidConfig, phase, Delivery::NotSent));
        }
        let cap = self.framed.lower_frame_limit(FRAME_CAP, phase)?;
        if cap < 32 {
            return Err(ClientError::new(K::InvalidConfig, phase, Delivery::NotSent));
        }
        let limits = WireLimits::new(
            cap,
            self.framed.limits.max_parameters().min(CP_CAP),
            self.framed.limits.max_diagnostics(),
        )
        .expect("lowered validated Print limits");
        // TLV parsing and physical admission use the same cap as the prepared Print frames.
        self.framed.limits = limits;
        Ok(PrintParts {
            framed: self.framed,
            close_timeout: self.close_timeout,
            limits,
        })
    }

    /// Move one authenticated File service into IFS with its physical admission limits.
    pub(crate) fn into_file_parts(mut self, phase: Phase) -> Result<FileParts, ClientError> {
        use crate::{handshake::Service, ifs::wire};
        if self.service != Service::File {
            return Err(ClientError::new(K::InvalidConfig, phase, Delivery::NotSent));
        }
        let cap = self.framed.lower_frame_limit(wire::FRAME_CAP, phase)?;
        let limits = WireLimits::new(
            cap,
            self.framed.limits.max_parameters().min(wire::CP_CAP),
            self.framed.limits.max_diagnostics(),
        )
        .expect("validated File limits");
        self.framed.limits = limits;
        Ok(FileParts {
            framed: self.framed,
            authenticated_version: self.authenticated_version,
            close_timeout: self.close_timeout,
            limits,
        })
    }

    /// Consume only the signed-in Data Queue service and lower its physical frame policy.
    pub(crate) fn into_data_queue_parts(
        mut self,
        phase: Phase,
    ) -> Result<DataQueueParts, ClientError> {
        use crate::{data_queue::wire, handshake::Service};
        if self.service != Service::DataQueue {
            return Err(ClientError::new(K::InvalidConfig, phase, Delivery::NotSent));
        }
        let cap = self.framed.lower_frame_limit(wire::FRAME_CAP, phase)?;
        if cap < wire::EXCHANGE_REPLY_BYTES {
            return Err(ClientError::new(K::InvalidConfig, phase, Delivery::NotSent));
        }
        let limits = WireLimits::new(
            cap,
            self.framed.limits.max_parameters().min(wire::CP_CAP),
            self.framed.limits.max_diagnostics(),
        )
        .expect("validated Data Queue limits");
        self.framed.limits = limits;
        Ok(DataQueueParts {
            framed: self.framed,
            close_timeout: self.close_timeout,
            limits,
        })
    }

    /// Consume the connection for bounded local close, without claiming that the remote job acknowledged termination.
    pub async fn close(mut self) -> Result<(), ClientError> {
        use crate::handshake::{CloseService, Service};
        let service = match self.service {
            Service::Central => Some(CloseService::Central),
            Service::Database => Some(CloseService::Database),
            Service::Command => Some(CloseService::Command),
            Service::File | Service::Print | Service::DataQueue => None,
        };
        self.framed
            .close(service, Deadline::after(self.close_timeout))
            .await
    }
}
impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Connection { redacted }")
    }
}

/// A crate-private ownership handoff has no raw socket accessor and cannot authenticate again.
/// Producer and receiver share the effective cap so a later input refusal can precede leasing (architecture C10).
pub(crate) struct CommandParts {
    pub(crate) framed: FramedConnection,
    pub(crate) authenticated_version: u32,
    pub(crate) metadata: crate::handshake::StartServiceReply,
    pub(crate) peer: std::net::IpAddr,
    pub(crate) close_timeout: std::time::Duration,
    pub(crate) effective_frame_cap: usize,
}
impl std::fmt::Debug for CommandParts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CommandParts { redacted }")
    }
}

pub(crate) struct PrintParts {
    pub(crate) framed: FramedConnection,
    pub(crate) close_timeout: std::time::Duration,
    pub(crate) limits: WireLimits,
}

pub(crate) struct FileParts {
    pub(crate) framed: FramedConnection,
    pub(crate) authenticated_version: u32,
    pub(crate) close_timeout: std::time::Duration,
    pub(crate) limits: WireLimits,
}

pub(crate) struct DataQueueParts {
    pub(crate) framed: FramedConnection,
    pub(crate) close_timeout: std::time::Duration,
    pub(crate) limits: WireLimits,
}

/// Database-only consuming handoff; the context carries identity without configuration or credentials.
pub(crate) struct DatabaseParts {
    pub(crate) framed: FramedConnection,
    pub(crate) authenticated_version: u32,
    pub(crate) metadata: crate::handshake::StartServiceReply,
    pub(crate) peer: std::net::IpAddr,
    pub(crate) close_timeout: std::time::Duration,
    pub(crate) effective_frame_cap: usize,
    pub(crate) context: std::sync::Arc<super::PreparedContext>,
}
impl std::fmt::Debug for DatabaseParts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DatabaseParts { redacted }")
    }
}

pub(crate) struct Exchange<'a> {
    owner: &'a mut FramedConnection,
    stream: Option<Stream>,
    correlation: u32,
    deadline: Deadline,
    phase: Phase,
    budget: Budget,
}
impl Exchange<'_> {
    /// Borrow the already chosen exchange identity for its service decoder, without exposing a stream.
    pub(crate) const fn correlation(&self) -> u32 {
        self.correlation
    }
    /// Taking a second local lease means cancelling just this future permanently closes the exchange.
    pub(crate) async fn next_frame(&mut self) -> Result<SecretBytes, ClientError> {
        self.receive_frame(self.owner.limits).await
    }

    /// Apply the operation's remaining bytes to header admission before reserving a File reply.
    pub(crate) async fn next_bounded_frame(
        &mut self,
        bytes_remaining: usize,
    ) -> Result<SecretBytes, ClientError> {
        let current = self.owner.limits;
        let bound = WireLimits::new(
            current.max_frame_bytes().min(bytes_remaining),
            current.max_parameters(),
            current.max_diagnostics(),
        )
        .map_err(|_| ClientError::new(K::Limit, self.phase, Delivery::PossiblySent))?;
        self.receive_frame(bound).await
    }

    async fn receive_frame(&mut self, limits: WireLimits) -> Result<SecretBytes, ClientError> {
        let mut stream = self
            .stream
            .take()
            .ok_or_else(|| ClientError::new(K::Closed, self.phase, Delivery::PossiblySent))?;
        let frame = frame::receive(
            &mut stream,
            frame::Expectation {
                server: self.owner.server,
                correlation: self.correlation,
                phase: self.phase,
            },
            limits,
            &mut self.budget,
            self.deadline,
        )
        .await?;
        self.stream = Some(stream);
        Ok(frame)
    }
    /// SQL receives directly into one charged backing after physical-header and work admission.
    pub(crate) async fn next_database_frame(
        &mut self,
        ledger: &crate::database::limits::RetainedLedger,
        work: &mut crate::database::limits::OperationWork<'_>,
    ) -> Result<crate::database::cell::RawRegion, super::database::exchange::ExchangeError> {
        use super::database::exchange::ExchangeError;
        use crate::database::{
            cell::{RawBackingKind, RawRegionBuilder},
            error::DatabaseErrorKind,
        };
        let mut stream = self
            .stream
            .take()
            .ok_or_else(|| ClientError::new(K::Closed, self.phase, Delivery::PossiblySent))?;
        let raw = frame::receive_with(
            &mut stream,
            frame::Expectation {
                server: self.owner.server,
                correlation: self.correlation,
                phase: self.phase,
            },
            self.owner.limits,
            &mut self.budget,
            self.deadline,
            |length, header| -> Result<RawRegionBuilder, ExchangeError> {
                work.frame(length)?;
                if header.request_id() != 0x2800 || header.template_length() != 20 || length < 40 {
                    return Err(ExchangeError::Local(
                        DatabaseErrorKind::UnexpectedReply.into(),
                    ));
                }
                Ok(RawRegionBuilder::new(
                    RawBackingKind::Frame,
                    length,
                    ledger,
                    work,
                )?)
            },
        )
        .await?;
        self.stream = Some(stream);
        Ok(raw)
    }
    /// Only a service that has interpreted its complete reply may return the socket for another request.
    pub(crate) fn finish(mut self) -> Result<(), ClientError> {
        self.owner.stream = Some(
            self.stream
                .take()
                .ok_or_else(|| ClientError::new(K::Closed, self.phase, Delivery::PossiblySent))?,
        );
        Ok(())
    }
    /// EndJob does not have a reply; bounded shutdown consumes the stream rather than returning it.
    pub(crate) async fn shutdown(mut self) -> Result<(), ClientError> {
        let mut stream = self
            .stream
            .take()
            .ok_or_else(|| ClientError::new(K::Closed, Phase::Close, Delivery::PossiblySent))?;
        self.deadline
            .run(Phase::Close, Delivery::PossiblySent, async {
                stream
                    .shutdown()
                    .await
                    .map_err(|e| io_error(e, Phase::Close, Delivery::PossiblySent))
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handshake::encode_signon_attributes;
    use std::time::Duration;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
    };
    /// Use a real socket so lease cancellation is observed as peer EOF, not just an Option assertion.
    #[tokio::test]
    async fn dropping_only_the_inflight_read_closes_exchange_and_parent() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let peer_task = tokio::spawn(async move {
            let mut header = [0; 20];
            peer.read_exact(&mut header).await.unwrap();
            let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
            let mut tail = vec![0; len - 20];
            peer.read_exact(&mut tail).await.unwrap();
            peer.write_all(&[0, 0]).await.unwrap();
            let mut byte = [0; 1];
            assert_eq!(
                tokio::time::timeout(Duration::from_secs(2), peer.read(&mut byte))
                    .await
                    .unwrap()
                    .unwrap(),
                0
            );
        });
        let limits = WireLimits::default();
        let mut connection = FramedConnection::new(Stream::Plain(client), 0xe009, limits);
        let deadline = Deadline::after(Duration::from_secs(2));
        let mut exchange = connection
            .begin_raw(
                0,
                |c| encode_signon_attributes(None, c, limits),
                deadline,
                Phase::Attributes,
            )
            .await
            .unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(50), exchange.next_frame())
                .await
                .is_err()
        );
        assert_eq!(exchange.finish().unwrap_err().kind(), K::Closed);
        assert!(connection.stream.is_none());
        peer_task.await.unwrap();
    }

    /// Inject a stalled writer after eight real TCP bytes; the normal lease/error path must close and retain uncertainty.
    #[tokio::test]
    async fn injected_partial_write_is_possibly_sent_and_drops_the_real_socket() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let peer_task = tokio::spawn(async move {
            let mut total = 0usize;
            let mut bytes = [0u8; 64];
            tokio::time::timeout(Duration::from_secs(2), async {
                loop {
                    match peer.read(&mut bytes).await {
                        Ok(0) => break,
                        Ok(n) => total += n,
                        Err(error) => panic!("unexpected peer error kind: {:?}", error.kind()),
                    }
                }
            })
            .await
            .unwrap();
            assert_eq!(total, 8);
        });
        let limits = WireLimits::default();
        let mut connection = FramedConnection::new(
            Stream::WriteStall {
                stream: client,
                remaining: 8,
            },
            0xe009,
            limits,
        );
        let result = connection
            .begin_raw(
                0,
                |correlation| encode_signon_attributes(None, correlation, limits),
                Deadline::after(Duration::from_millis(100)),
                Phase::Attributes,
            )
            .await;
        let error = match result {
            Err(error) => error,
            Ok(_) => panic!("injected write stall unexpectedly completed"),
        };
        assert_eq!(error.kind(), K::Timeout);
        assert_eq!(error.delivery(), Delivery::PossiblySent);
        assert!(connection.stream.is_none());
        peer_task.await.unwrap();
    }
    /// Small independent generic frames include non-TLV body bytes, so transport cannot assume service parameter layout.
    fn reply(correlation: u32, body: &[u8]) -> Vec<u8> {
        let mut bytes = vec![
            0, 0, 0, 0, 0, 0, 224, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 240, 3,
        ];
        bytes[..4].copy_from_slice(&((20 + body.len()) as u32).to_be_bytes());
        bytes[12..16].copy_from_slice(&correlation.to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    /// Consume the complete synthetic request while checking the correlation independently of the client factory.
    async fn read_request(peer: &mut TcpStream, correlation: u32) -> Vec<u8> {
        tokio::time::timeout(Duration::from_secs(3), async {
            let mut header = [0; 20];
            peer.read_exact(&mut header).await.unwrap();
            assert_eq!(
                u32::from_be_bytes(header[12..16].try_into().unwrap()),
                correlation
            );
            let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
            assert!((20..=128).contains(&len));
            let mut bytes = header.to_vec();
            bytes.resize(len, 0);
            peer.read_exact(&mut bytes[20..]).await.unwrap();
            bytes
        })
        .await
        .unwrap()
    }
    /// A poisoned conversation must disappear at the peer, not only from an internal Option.
    async fn peer_closed(peer: &mut TcpStream) {
        let mut byte = [0; 1];
        let result = tokio::time::timeout(Duration::from_secs(3), peer.read(&mut byte))
            .await
            .unwrap();
        assert!(matches!(result, Ok(0)) || result.is_err());
    }
    #[tokio::test]
    async fn multiple_reply_frames_require_explicit_finish_before_the_next_normal_correlation() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let task = tokio::spawn(async move {
            read_request(&mut peer, 1).await;
            let mut bytes = reply(1, &[0x81]);
            bytes.extend_from_slice(&reply(1, &[0x82, 0x83]));
            peer.write_all(&bytes).await.unwrap();
            read_request(&mut peer, 2).await;
            peer.write_all(&reply(2, &[0x84])).await.unwrap();
            peer_closed(&mut peer).await;
        });
        let limits = WireLimits::default();
        let mut connection = FramedConnection::new(Stream::Plain(client), 0xe009, limits);
        let mut exchange = connection
            .begin_exchange(
                |c| encode_signon_attributes(None, c, limits),
                Deadline::after(Duration::from_secs(3)),
                Phase::Exchange,
            )
            .await
            .unwrap();
        let first = exchange.next_frame().await.unwrap();
        assert!(first.expose()[20..] == [0x81]);
        drop(first);
        let second = exchange.next_frame().await.unwrap();
        assert!(second.expose()[20..] == [0x82, 0x83]);
        drop(second);
        exchange.finish().unwrap();
        let mut exchange = connection
            .begin_exchange(
                |c| encode_signon_attributes(None, c, limits),
                Deadline::after(Duration::from_secs(3)),
                Phase::Exchange,
            )
            .await
            .unwrap();
        assert!(exchange.next_frame().await.unwrap().expose()[20..] == [0x84]);
        exchange.finish().unwrap();
        drop(connection);
        task.await.unwrap();
    }
    #[tokio::test]
    async fn uncompleted_or_failed_multi_reply_exchange_cannot_return_a_socket_for_reuse() {
        for foreign in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let client = TcpStream::connect(listener.local_addr().unwrap())
                .await
                .unwrap();
            let (mut peer, _) = listener.accept().await.unwrap();
            let task = tokio::spawn(async move {
                read_request(&mut peer, 1).await;
                peer.write_all(&reply(1, &[])).await.unwrap();
                if foreign {
                    peer.write_all(&reply(99, &[])).await.unwrap();
                }
                peer_closed(&mut peer).await;
            });
            let limits = WireLimits::default();
            let mut connection = FramedConnection::new(Stream::Plain(client), 0xe009, limits);
            let mut exchange = connection
                .begin_exchange(
                    |c| encode_signon_attributes(None, c, limits),
                    Deadline::after(Duration::from_secs(3)),
                    Phase::Exchange,
                )
                .await
                .unwrap();
            exchange.next_frame().await.unwrap();
            if foreign {
                let error = exchange.next_frame().await.unwrap_err();
                assert_eq!(error.kind(), K::CorrelationMismatch);
                assert_eq!(error.delivery(), Delivery::PossiblySent);
                assert_eq!(exchange.finish().unwrap_err().kind(), K::Closed);
            } else {
                drop(exchange);
            }
            assert!(connection.stream.is_none());
            let called = std::cell::Cell::new(false);
            let result = connection
                .begin_exchange(
                    |c| {
                        called.set(true);
                        encode_signon_attributes(None, c, limits)
                    },
                    Deadline::after(Duration::from_secs(3)),
                    Phase::Exchange,
                )
                .await;
            match result {
                Err(e) => assert_eq!(e.kind(), K::Closed),
                Ok(_) => panic!("poisoned stream was reused"),
            }
            assert!(!called.get());
            task.await.unwrap();
        }
    }
    #[tokio::test]
    async fn counter_exhaustion_and_encoder_failure_close_before_any_request_bytes() {
        for exhausted in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let client = TcpStream::connect(listener.local_addr().unwrap())
                .await
                .unwrap();
            let (mut peer, _) = listener.accept().await.unwrap();
            let task = tokio::spawn(async move {
                peer_closed(&mut peer).await;
            });
            let mut connection =
                FramedConnection::new(Stream::Plain(client), 0xe009, WireLimits::default());
            if exhausted {
                connection.next = u32::MAX;
            }
            let called = std::cell::Cell::new(false);
            let result = connection
                .begin_exchange(
                    |_| {
                        called.set(true);
                        Err(crate::error::Error::new(
                            crate::error::ErrorKind::InvalidField,
                        ))
                    },
                    Deadline::after(Duration::from_secs(3)),
                    Phase::Exchange,
                )
                .await;
            let error = match result {
                Err(e) => e,
                Ok(_) => panic!("failed request factory was accepted"),
            };
            assert_eq!(
                error.kind(),
                if exhausted { K::Limit } else { K::InvalidFrame }
            );
            assert_eq!(error.delivery(), Delivery::NotSent);
            assert_eq!(called.get(), !exhausted);
            assert!(connection.stream.is_none());
            task.await.unwrap();
        }
    }
    #[tokio::test]
    async fn raw_bootstrap_and_fresh_close_work_even_when_normal_counter_is_exhausted() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let task = tokio::spawn(async move {
            read_request(&mut peer, 0).await;
            peer.write_all(&reply(0, &[])).await.unwrap();
            let close = read_request(&mut peer, 0).await;
            assert!(close.len() == 20 && close[18..20] == [0x70, 0x06]);
            peer_closed(&mut peer).await;
        });
        let limits = WireLimits::default();
        let mut connection = FramedConnection::new(Stream::Plain(client), 0xe009, limits);
        connection.next = u32::MAX;
        let mut exchange = connection
            .begin_raw(
                0,
                |c| encode_signon_attributes(None, c, limits),
                Deadline::after(Duration::from_secs(3)),
                Phase::Attributes,
            )
            .await
            .unwrap();
        exchange.next_frame().await.unwrap();
        exchange.finish().unwrap();
        assert_eq!(connection.next, u32::MAX);
        connection
            .close(
                Some(crate::handshake::CloseService::Signon),
                Deadline::after(Duration::from_secs(3)),
            )
            .await
            .unwrap();
        assert_eq!(connection.next, u32::MAX);
        assert!(connection.stream.is_none());
        task.await.unwrap();
    }
    #[tokio::test]
    async fn sixty_fifth_reply_is_rejected_from_header_before_waiting_for_its_missing_body() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let task = tokio::spawn(async move {
            read_request(&mut peer, 1).await;
            for _ in 0..64 {
                peer.write_all(&reply(1, &[])).await.unwrap();
            }
            let mut header = reply(1, &[]);
            header[..4].copy_from_slice(&21u32.to_be_bytes());
            peer.write_all(&header).await.unwrap();
            // No 65th body byte is sent. A late guard would wait rather than return Limit.
            peer_closed(&mut peer).await;
        });
        let limits = WireLimits::default();
        let mut connection = FramedConnection::new(Stream::Plain(client), 0xe009, limits);
        let mut exchange = connection
            .begin_exchange(
                |c| encode_signon_attributes(None, c, limits),
                Deadline::after(Duration::from_secs(3)),
                Phase::Exchange,
            )
            .await
            .unwrap();
        for _ in 0..64 {
            assert_eq!(exchange.next_frame().await.unwrap().len(), 20);
        }
        let error = tokio::time::timeout(Duration::from_secs(1), exchange.next_frame())
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(error.kind(), K::Limit);
        assert_eq!(error.delivery(), Delivery::PossiblySent);
        assert_eq!(exchange.finish().unwrap_err().kind(), K::Closed);
        assert!(connection.stream.is_none());
        task.await.unwrap();
    }

    /// Construct validated synthetic start metadata; no authentication or raw-socket API is added for tests.
    fn handoff_metadata(service: crate::handshake::Service) -> crate::handshake::StartServiceReply {
        let mut job = 37u32.to_be_bytes().to_vec();
        job.extend_from_slice(&[193, 194]);
        let raw = crate::wire::encode_frame(
            crate::wire::HeaderFields {
                attributes: 0,
                server_id: service.server_id(),
                instance: 0,
                correlation: 0,
                request_id: 0xf002,
            },
            &[0; 4],
            &[(0x111f, job.as_slice())],
            WireLimits::default(),
        )
        .unwrap();
        crate::handshake::decode_start_service(raw, service, 0, WireLimits::default()).unwrap()
    }
    /// Wrap an already selected loopback socket so consuming-transfer failures can be measured at its peer.
    fn handoff_connection(
        stream: TcpStream,
        service: crate::handshake::Service,
        version: u32,
    ) -> Connection {
        Connection::new(
            FramedConnection::new(
                Stream::Plain(stream),
                service.server_id(),
                WireLimits::new(128, 7, 3).unwrap(),
            ),
            service,
            std::net::Ipv4Addr::LOCALHOST.into(),
            handoff_metadata(service),
            version,
            Duration::from_secs(2),
            std::sync::Arc::new(super::super::PreparedContext),
        )
    }
    /// A generic transport frame checks correlation ownership without assuming command-service body semantics.
    fn command_transport_request(correlation: u32) -> Result<SecretBytes, crate::error::Error> {
        crate::wire::encode_frame(
            crate::wire::HeaderFields {
                attributes: 0,
                server_id: 0xe008,
                instance: 0,
                correlation,
                request_id: 0x1001,
            },
            &[],
            &[],
            WireLimits::default(),
        )
    }
    #[tokio::test]
    async fn command_handoff_keeps_version_assets_and_counter_and_close_is_still_raw_zero() {
        for (next, requested, effective) in [(1, 64, 64), (7, 4096, 128)] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let client = TcpStream::connect(listener.local_addr().unwrap())
                .await
                .unwrap();
            let (mut peer, _) = listener.accept().await.unwrap();
            let task = tokio::spawn(async move {
                for correlation in [next, next + 1] {
                    let request = read_request(&mut peer, correlation).await;
                    assert!(request[6..8] == [0xe0, 8]);
                    let mut response = reply(correlation, &[]);
                    response[6..8].copy_from_slice(&[0xe0, 8]);
                    peer.write_all(&response).await.unwrap();
                }
                let close = read_request(&mut peer, 0).await;
                assert_eq!(close.len(), 20);
                assert!(close[18..20] == [0x10, 4]);
                peer_closed(&mut peer).await;
            });
            let mut connection =
                handoff_connection(client, crate::handshake::Service::Command, 0x89abcdef);
            connection.framed.next = next;
            assert_eq!(connection.authenticated_version(), 0x89abcdef);
            assert_eq!(format!("{connection:?}"), "Connection { redacted }");
            let mut parts = connection
                .into_command_parts(requested, Phase::Exchange)
                .unwrap();
            assert_eq!(format!("{parts:?}"), "CommandParts { redacted }");
            assert_eq!(parts.authenticated_version, 0x89abcdef);
            assert_eq!(
                parts.peer,
                std::net::IpAddr::from(std::net::Ipv4Addr::LOCALHOST)
            );
            assert_eq!(parts.close_timeout, Duration::from_secs(2));
            assert!(parts.metadata.job().unwrap().expose() == [193, 194]);
            assert_eq!(parts.effective_frame_cap, effective);
            assert_eq!(
                parts.framed.limits,
                WireLimits::new(effective, 7, 3).unwrap()
            );
            assert_eq!(parts.framed.next, next);
            for expected in [next, next + 1] {
                let mut exchange = parts
                    .framed
                    .begin_exchange(
                        command_transport_request,
                        Deadline::after(Duration::from_secs(3)),
                        Phase::Exchange,
                    )
                    .await
                    .unwrap();
                let frame = exchange.next_frame().await.unwrap();
                assert!(frame.expose()[12..16] == expected.to_be_bytes());
                exchange.finish().unwrap();
            }
            parts
                .framed
                .close(
                    Some(crate::handshake::CloseService::Command),
                    Deadline::after(parts.close_timeout),
                )
                .await
                .unwrap();
            assert_eq!(parts.framed.next, next + 2);
            assert!(parts.framed.stream.is_none());
            task.await.unwrap();
        }
    }
    #[tokio::test]
    async fn wrong_service_handoff_consumes_each_socket_without_sending_endjob_or_retry() {
        use crate::handshake::Service;
        for service in [
            Service::Central,
            Service::File,
            Service::Print,
            Service::Database,
            Service::DataQueue,
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let client = TcpStream::connect(listener.local_addr().unwrap())
                .await
                .unwrap();
            let (mut peer, _) = listener.accept().await.unwrap();
            let connection = handoff_connection(client, service, 0x70501);
            let error = connection
                .into_command_parts(64, Phase::Exchange)
                .unwrap_err();
            assert_eq!(error.kind(), K::InvalidConfig);
            assert_eq!(error.phase(), Phase::Exchange);
            assert_eq!(error.delivery(), Delivery::NotSent);
            assert_eq!(
                error.connection_state(),
                super::super::error::ConnectionState::Closed
            );
            peer_closed(&mut peer).await;
        }
    }
    #[tokio::test]
    async fn lower_frame_cap_preserves_other_caps_never_raises_and_accepts_header_minimum() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let mut framed = FramedConnection::new(
            Stream::Plain(client),
            0xe008,
            WireLimits::new(128, 7, 3).unwrap(),
        );
        assert_eq!(framed.lower_frame_limit(64, Phase::Exchange).unwrap(), 64);
        assert_eq!(framed.lower_frame_limit(4096, Phase::Exchange).unwrap(), 64);
        assert_eq!(framed.limits, WireLimits::new(64, 7, 3).unwrap());
        assert_eq!(framed.lower_frame_limit(20, Phase::Exchange).unwrap(), 20);
        assert_eq!(
            framed
                .lower_frame_limit(usize::MAX, Phase::Exchange)
                .unwrap(),
            20
        );
        assert_eq!(framed.limits, WireLimits::new(20, 7, 3).unwrap());
        assert_eq!(framed.next, 1);
        assert!(framed.stream.is_some());
        drop(framed);
        peer_closed(&mut peer).await;
    }
    #[tokio::test]
    async fn invalid_lower_bound_closes_before_returning_a_closed_error_in_both_owners() {
        for limit in [0, 19] {
            for handoff in [false, true] {
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let client = TcpStream::connect(listener.local_addr().unwrap())
                    .await
                    .unwrap();
                let (mut peer, _) = listener.accept().await.unwrap();
                let mut connection =
                    handoff_connection(client, crate::handshake::Service::Command, 0x70501);
                let error = if handoff {
                    connection
                        .into_command_parts(limit, Phase::Exchange)
                        .unwrap_err()
                } else {
                    let error = connection
                        .framed
                        .lower_frame_limit(limit, Phase::Exchange)
                        .unwrap_err();
                    assert!(connection.framed.stream.is_none());
                    assert_eq!(
                        connection
                            .framed
                            .lower_frame_limit(64, Phase::Exchange)
                            .unwrap_err()
                            .kind(),
                        K::Closed
                    );
                    error
                };
                assert_eq!(error.kind(), K::InvalidConfig);
                assert_eq!(error.delivery(), Delivery::NotSent);
                peer_closed(&mut peer).await;
            }
        }
    }
    #[tokio::test]
    async fn lowered_frame_prefix_rejects_oversize_before_waiting_for_any_body() {
        for advertised in [40u32, 41] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let client = TcpStream::connect(listener.local_addr().unwrap())
                .await
                .unwrap();
            let (mut peer, _) = listener.accept().await.unwrap();
            let task = tokio::spawn(async move {
                read_request(&mut peer, 1).await;
                let mut response = reply(1, &[]);
                response[..4].copy_from_slice(&advertised.to_be_bytes());
                peer.write_all(&response).await.unwrap();
                if advertised == 40 {
                    peer.write_all(&[0xA5; 20]).await.unwrap();
                }
                // Oversize sends no body; a timeout would expose failure to reject the prefix first.
                peer_closed(&mut peer).await;
            });
            let limits = WireLimits::new(128, 7, 3).unwrap();
            let mut framed = FramedConnection::new(Stream::Plain(client), 0xe009, limits);
            assert_eq!(framed.lower_frame_limit(40, Phase::Exchange).unwrap(), 40);
            let mut exchange = framed
                .begin_exchange(
                    |c| encode_signon_attributes(None, c, limits),
                    Deadline::after(Duration::from_secs(2)),
                    Phase::Exchange,
                )
                .await
                .unwrap();
            if advertised == 40 {
                assert_eq!(exchange.next_frame().await.unwrap().len(), 40);
                exchange.finish().unwrap();
                assert!(framed.stream.is_some());
                drop(framed);
            } else {
                let error = exchange.next_frame().await.unwrap_err();
                assert_eq!(error.kind(), K::Limit);
                assert_eq!(error.delivery(), Delivery::PossiblySent);
                assert_eq!(exchange.finish().unwrap_err().kind(), K::Closed);
                assert!(framed.stream.is_none());
            }
            task.await.unwrap();
        }
    }
    #[tokio::test]
    async fn database_handoff_transfers_identity_metadata_caps_and_existing_correlation() {
        for (requested, effective) in [(40, 40), (64, 64), (4096, 128)] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let stream = TcpStream::connect(listener.local_addr().unwrap())
                .await
                .unwrap();
            let (mut peer, _) = listener.accept().await.unwrap();
            let mut connection =
                handoff_connection(stream, crate::handshake::Service::Database, 0x70501);
            let identity = std::sync::Arc::clone(&connection.context);
            // Stored synthetic metadata is deliberately distinct from loopback/default close
            // policy, so a fixed-value handoff cannot masquerade as ownership transfer.
            let expected_peer: std::net::IpAddr = "2001:db8::5".parse().unwrap();
            connection.peer = expected_peer;
            connection.close_timeout = Duration::from_millis(750);
            connection.framed.next = 7;
            let parts = connection
                .into_database_parts(requested, Phase::Exchange)
                .unwrap();
            assert_eq!(format!("{parts:?}"), "DatabaseParts { redacted }");
            assert!(std::sync::Arc::ptr_eq(&parts.context, &identity));
            assert_eq!(parts.authenticated_version, 0x70501);
            assert_eq!(parts.close_timeout, Duration::from_millis(750));
            assert_eq!(parts.peer, expected_peer);
            assert!(parts.metadata.job().unwrap().expose() == [193, 194]);
            assert_eq!(parts.effective_frame_cap, effective);
            assert_eq!(
                parts.framed.limits,
                WireLimits::new(effective, 7, 3).unwrap()
            );
            assert_eq!(parts.framed.next, 7);
            drop(parts);
            peer_closed(&mut peer).await;
        }
    }

    #[tokio::test]
    async fn database_handoff_rejects_every_other_service_and_consumes_socket() {
        use crate::handshake::Service;
        for service in [
            Service::Central,
            Service::File,
            Service::Print,
            Service::DataQueue,
            Service::Command,
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let stream = TcpStream::connect(listener.local_addr().unwrap())
                .await
                .unwrap();
            let (mut peer, _) = listener.accept().await.unwrap();
            let error = handoff_connection(stream, service, 0x70501)
                .into_database_parts(64, Phase::Exchange)
                .unwrap_err();
            assert_eq!(error.kind(), K::InvalidConfig);
            assert_eq!(error.delivery(), Delivery::NotSent);
            assert_eq!(error.phase(), Phase::Exchange);
            assert_eq!(
                error.connection_state(),
                super::super::error::ConnectionState::Closed
            );
            peer_closed(&mut peer).await;
        }
    }

    #[tokio::test]
    async fn database_handoff_requires_sql_template_capacity_in_both_transport_and_request() {
        for (existing, requested) in [(128, 0), (128, 20), (128, 39), (32, 64), (39, 40)] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let stream = TcpStream::connect(listener.local_addr().unwrap())
                .await
                .unwrap();
            let (mut peer, _) = listener.accept().await.unwrap();
            let mut connection =
                handoff_connection(stream, crate::handshake::Service::Database, 0x70501);
            connection.framed.limits = WireLimits::new(existing, 7, 3).unwrap();
            let error = connection
                .into_database_parts(requested, Phase::Exchange)
                .unwrap_err();
            assert_eq!(error.kind(), K::InvalidConfig);
            assert_eq!(error.delivery(), Delivery::NotSent);
            peer_closed(&mut peer).await;
        }
    }

    #[tokio::test]
    async fn explicit_connection_close_failure_does_not_inherit_authentication_delivery() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let mut connection =
            handoff_connection(stream, crate::handshake::Service::Command, 0x70501);
        let error = connection
            .framed
            .begin_exchange(
                |_| {
                    Err(crate::error::Error::new(
                        crate::error::ErrorKind::InvalidHeader,
                    ))
                },
                Deadline::after(Duration::from_secs(1)),
                Phase::Exchange,
            )
            .await
            .err()
            .unwrap();
        assert_eq!(error.delivery(), Delivery::NotSent);
        peer_closed(&mut peer).await;
        let error = connection.close().await.unwrap_err();
        assert_eq!(error.kind(), K::Closed);
        assert_eq!(error.phase(), Phase::Close);
        assert_eq!(error.delivery(), Delivery::NotSent);
    }
}
