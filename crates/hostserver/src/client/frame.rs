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
    deadline.check(phase, Delivery::NotSent)?;
    let header = Header::decode_prefix(bytes.expose(), limits)
        .map_err(|e| codec(e, phase, Delivery::NotSent))?;
    if usize::try_from(header.total_length()).ok() != Some(bytes.len()) {
        return Err(ClientError::new(K::InvalidFrame, phase, Delivery::NotSent));
    }
    // A deadline may expire before the write future is ever polled; only an actual attempt upgrades delivery.
    let mut attempted = false;
    let result = deadline
        .run(phase, Delivery::NotSent, async {
            attempted = true;
            stream
                .write_all(bytes.expose())
                .await
                .map_err(|e| io_error(e, phase, Delivery::PossiblySent))?;
            stream
                .flush()
                .await
                .map_err(|e| io_error(e, phase, Delivery::PossiblySent))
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
    let Expectation {
        server,
        correlation,
        phase,
    } = expected;
    deadline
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
            let len = usize::try_from(decoded.total_length())
                .map_err(|_| ClientError::new(K::Limit, phase, Delivery::PossiblySent))?;
            budget.receive(len, phase, Delivery::PossiblySent)?;
            let mut bytes = Zeroizing::new(Vec::new());
            bytes
                .try_reserve_exact(len)
                .map_err(|_| ClientError::new(K::Allocation, phase, Delivery::PossiblySent))?;
            bytes.extend_from_slice(&header[..]);
            bytes.resize(len, 0);
            stream
                .read_exact(&mut bytes[20..])
                .await
                .map_err(|e| io_error(e, phase, Delivery::PossiblySent))?;
            deadline.check(phase, Delivery::PossiblySent)?;
            Ok(SecretBytes::new(std::mem::take(&mut *bytes)))
        })
        .await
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
}
