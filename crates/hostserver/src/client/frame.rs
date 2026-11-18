//! Transport reconstructs exactly one frame; service-specific template/TLV semantics stay in the pure codec.
use super::{
    config::Deadline,
    error::{ClientError, ClientErrorKind as K, Delivery, Phase, codec},
    transport::{Stream, io_error},
};
use crate::{limits::WireLimits, secret::SecretBytes, wire::Header};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zeroize::Zeroizing;

/// Per-exchange aggregate admission does not claim to bound OS or TLS internal buffers.
pub(crate) struct Budget {
    frames: usize,
    bytes: usize,
}
impl Budget {
    /// A new exchange owns fresh count/aggregate bounds; partial reads never reset them.
    pub(crate) fn new() -> Self {
        Self {
            frames: 0,
            bytes: 0,
        }
    }
    /// Reserve advertised bytes before allocating any body storage.
    fn receive(
        &mut self,
        size: usize,
        phase: Phase,
        delivery: Delivery,
    ) -> Result<(), ClientError> {
        let bytes = self
            .bytes
            .checked_add(size)
            .ok_or_else(|| ClientError::new(K::Limit, phase, delivery))?;
        if self.frames >= 64 || bytes > 32 * 1024 * 1024 {
            return Err(ClientError::new(K::Limit, phase, delivery));
        }
        self.frames += 1;
        self.bytes = bytes;
        Ok(())
    }
}
/// Write attempts conservatively count as possibly delivered, even if the first write reports an error.
pub(crate) async fn send(
    stream: &mut Stream,
    bytes: &SecretBytes,
    limits: WireLimits,
    deadline: Deadline,
    phase: Phase,
) -> Result<(), ClientError> {
    match send_bytes_with(stream, bytes.expose(), limits, deadline, phase, || {
        Ok::<(), std::convert::Infallible>(())
    })
    .await?
    {
        Ok(()) => Ok(()),
        Err(impossible) => match impossible {},
    }
}

/// A local refusal inside the first write poll leaves physical delivery at NotSent.
pub(crate) async fn send_bytes_with<E>(
    stream: &mut Stream,
    bytes: &[u8],
    limits: WireLimits,
    deadline: Deadline,
    phase: Phase,
    admit: impl FnOnce() -> Result<(), E>,
) -> Result<Result<(), E>, ClientError> {
    deadline.check(phase, Delivery::NotSent)?;
    let header =
        Header::decode_prefix(bytes, limits).map_err(|e| codec(e, phase, Delivery::NotSent))?;
    if usize::try_from(header.total_length()).ok() != Some(bytes.len()) {
        return Err(ClientError::new(K::InvalidFrame, phase, Delivery::NotSent));
    }
    // A deadline may expire before the write future is ever polled; only an actual attempt upgrades delivery.
    let mut attempted = false;
    let result = deadline
        .run(phase, Delivery::NotSent, async {
            if let Err(error) = admit() {
                return Ok(Err(error));
            }
            attempted = true;
            stream
                .write_all(bytes)
                .await
                .map_err(|e| io_error(e, phase, Delivery::PossiblySent))?;
            stream
                .flush()
                .await
                .map_err(|e| io_error(e, phase, Delivery::PossiblySent))?;
            Ok(Ok(()))
        })
        .await;
    result.map_err(|error| {
        if attempted {
            error.at_least(Delivery::PossiblySent)
        } else {
            error
        }
    })
}
/// Expected numeric identity belongs to the current exchange, without carrying a peer or payload.
#[derive(Clone, Copy)]
pub(crate) struct Expectation {
    pub(crate) server: u16,
    pub(crate) correlation: u32,
    pub(crate) phase: Phase,
}
/// Read the header on the stack, reject foreign/over-budget frames, then allocate the owned secret body.
pub(crate) async fn receive(
    stream: &mut Stream,
    expected: Expectation,
    limits: WireLimits,
    budget: &mut Budget,
    deadline: Deadline,
) -> Result<SecretBytes, ClientError> {
    receive_with(
        stream,
        expected,
        limits,
        budget,
        deadline,
        |length, _header| {
            let mut storage = Zeroizing::new(Vec::new());
            storage.try_reserve_exact(length).map_err(|_| {
                ClientError::new(K::Allocation, expected.phase, Delivery::PossiblySent)
            })?;
            storage.resize(length, 0);
            Ok(SecretFrame(storage))
        },
    )
    .await
}
/// Sealed receive storage is admitted before transport writes its body.
pub(crate) trait FrameBuffer {
    type Output;
    fn bytes_mut(&mut self) -> &mut [u8];
    fn finish(self) -> Self::Output;
}
struct SecretFrame(Zeroizing<Vec<u8>>);
impl FrameBuffer for SecretFrame {
    type Output = SecretBytes;
    fn bytes_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
    fn finish(mut self) -> SecretBytes {
        SecretBytes::new(std::mem::take(&mut *self.0))
    }
}
/// Header validation and transport bounds are shared; the service admits its own buffer/work.
/// An admission error retains its typed service classification and never reads a body.
pub(crate) async fn receive_with<B: FrameBuffer, E: From<ClientError>>(
    stream: &mut Stream,
    expected: Expectation,
    limits: WireLimits,
    budget: &mut Budget,
    deadline: Deadline,
    allocate: impl FnOnce(usize, &Header) -> Result<B, E>,
) -> Result<B::Output, E> {
    let Expectation {
        server,
        correlation,
        phase,
    } = expected;
    let (header, length, decoded) = deadline
        .run(phase, Delivery::PossiblySent, async {
            let mut header = Zeroizing::new([0u8; 20]);
            stream
                .read_exact(&mut header[..])
                .await
                .map_err(|e| io_error(e, phase, Delivery::PossiblySent))?;
            let decoded = Header::decode_prefix(&header[..], limits)
                .map_err(|e| codec(e, phase, Delivery::PossiblySent))?;
            if decoded.server_id() != server {
                return Err(ClientError::new(
                    K::InvalidFrame,
                    phase,
                    Delivery::PossiblySent,
                ));
            }
            if decoded.correlation() != correlation {
                return Err(ClientError::new(
                    K::CorrelationMismatch,
                    phase,
                    Delivery::PossiblySent,
                ));
            }
            let length = usize::try_from(decoded.total_length())
                .map_err(|_| ClientError::new(K::Limit, phase, Delivery::PossiblySent))?;
            budget.receive(length, phase, Delivery::PossiblySent)?;
            Ok((header, length, decoded))
        })
        .await
        .map_err(E::from)?;
    let mut storage = allocate(length, &decoded)?;
    if storage.bytes_mut().len() != length {
        return Err(E::from(ClientError::new(
            K::InvalidFrame,
            phase,
            Delivery::PossiblySent,
        )));
    }
    storage.bytes_mut()[..20].copy_from_slice(&header[..]);
    deadline
        .run(phase, Delivery::PossiblySent, async {
            stream
                .read_exact(&mut storage.bytes_mut()[20..])
                .await
                .map_err(|e| io_error(e, phase, Delivery::PossiblySent))?;
            deadline.check(phase, Delivery::PossiblySent)
        })
        .await
        .map_err(E::from)?;
    Ok(storage.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aggregate_and_frame_count_admission_are_exact_and_never_reset_by_partial_frames() {
        let mut budget = Budget::new();
        for _ in 0..64 {
            budget
                .receive(20, Phase::Exchange, Delivery::PossiblySent)
                .unwrap();
        }
        assert_eq!(
            budget
                .receive(20, Phase::Exchange, Delivery::PossiblySent)
                .unwrap_err()
                .kind(),
            K::Limit
        );
        let mut budget = Budget::new();
        budget
            .receive(32 * 1024 * 1024, Phase::Exchange, Delivery::PossiblySent)
            .unwrap();
        assert_eq!(
            budget
                .receive(20, Phase::Exchange, Delivery::PossiblySent)
                .unwrap_err()
                .kind(),
            K::Limit
        );
    }
    /// Precharge prior aggregate cost, then pass real headers through receive without allocating a 32MiB test payload.
    #[tokio::test]
    async fn aggregate_limit_is_enforced_by_real_receive_before_the_next_body() {
        use std::time::Duration;
        use tokio::net::{TcpListener, TcpStream};
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let task = tokio::spawn(async move {
            let mut header = [0u8; 20];
            header[..4].copy_from_slice(&20u32.to_be_bytes());
            header[6..8].copy_from_slice(&0xe009u16.to_be_bytes());
            peer.write_all(&header).await.unwrap();
            header[..4].copy_from_slice(&21u32.to_be_bytes());
            peer.write_all(&header).await.unwrap();
            let mut byte = [0; 1];
            let closed = tokio::time::timeout(Duration::from_secs(3), peer.read(&mut byte))
                .await
                .unwrap();
            assert!(matches!(closed, Ok(0)) || closed.is_err());
        });
        let mut budget = Budget::new();
        budget
            .receive(33_554_412, Phase::Exchange, Delivery::PossiblySent)
            .unwrap();
        let mut stream = Stream::Plain(client);
        let limits = WireLimits::default();
        let deadline = Deadline::after(Duration::from_secs(3));
        let expected = || Expectation {
            server: 0xe009,
            correlation: 0,
            phase: Phase::Exchange,
        };
        assert_eq!(
            receive(&mut stream, expected(), limits, &mut budget, deadline)
                .await
                .unwrap()
                .len(),
            20
        );
        let error = tokio::time::timeout(
            Duration::from_secs(1),
            receive(&mut stream, expected(), limits, &mut budget, deadline),
        )
        .await
        .unwrap()
        .unwrap_err();
        assert_eq!(error.kind(), K::Limit);
        assert_eq!(error.delivery(), Delivery::PossiblySent);
        drop(stream);
        task.await.unwrap();
    }
}
