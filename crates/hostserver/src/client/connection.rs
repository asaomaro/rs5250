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
pub struct Connection {
    framed: FramedConnection,
    service: crate::handshake::Service,
    peer: std::net::IpAddr,
    metadata: crate::handshake::StartServiceReply,
    close_timeout: std::time::Duration,
}
impl Connection {
    /// Only a successful bootstrap can construct a public connection.
    pub(crate) fn new(
        framed: FramedConnection,
        service: crate::handshake::Service,
        peer: std::net::IpAddr,
        metadata: crate::handshake::StartServiceReply,
        close_timeout: std::time::Duration,
    ) -> Self {
        Self {
            framed,
            service,
            peer,
            metadata,
            close_timeout,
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
            .map_err(|e| e.at_least(Delivery::ReplyReceived))
    }
}
impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Connection { redacted }")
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
    /// Taking a second local lease means cancelling just this future permanently closes the exchange.
    pub(crate) async fn next_frame(&mut self) -> Result<SecretBytes, ClientError> {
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
            self.owner.limits,
            &mut self.budget,
            self.deadline,
        )
        .await?;
        self.stream = Some(stream);
        Ok(frame)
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
}
