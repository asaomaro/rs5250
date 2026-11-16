//! Anonymous attributes is a complete transport consumer, without credential or service-success placeholders.
use super::{
    Client,
    config::Deadline,
    connection::FramedConnection,
    error::{ClientError, Delivery, Phase, codec},
    transport,
};
use crate::{
    handshake::{self, AttributesReply, CloseService, ReplyStatus},
    portmap::Target,
    secret::SecretBytes,
};

/// Fetch one interpreted reply, then send EndJob with the normal counter and close without an acknowledgement read.
pub(crate) async fn attributes(client: &Client) -> Result<AttributesReply, ClientError> {
    let config = &client.config;
    let overall = Deadline::after(config.timeouts.overall());
    let stream = transport::open(config, client.dns.as_ref(), Target::Signon, overall).await?;
    let mut connection = FramedConnection::new(stream, 0xe009, config.wire_limits);
    let handshake_deadline = overall.stage(config.timeouts.handshake());
    let mut exchange = connection
        .begin_raw(
            0,
            |correlation| {
                handshake::encode_signon_attributes(None, correlation, config.wire_limits)
            },
            handshake_deadline,
            Phase::Attributes,
        )
        .await?;
    let bytes = exchange.next_frame().await?;
    let reply = checked_decode(bytes, handshake_deadline, Phase::Attributes, |bytes| {
        handshake::decode_attributes(bytes, 0, config.wire_limits)
    })?;
    if let ReplyStatus::HostFailure(rc) = reply.status() {
        return Err(ClientError::host(Phase::Attributes, rc));
    }
    overall.check(Phase::Attributes, Delivery::ReplyReceived)?;
    exchange.finish()?;
    let close = connection
        .begin_exchange(
            |correlation| {
                handshake::encode_close(CloseService::Signon, correlation, config.wire_limits)
            },
            overall.stage(config.timeouts.close()),
            Phase::Close,
        )
        .await
        .map_err(|e| e.at_least(Delivery::ReplyReceived))?;
    close
        .shutdown()
        .await
        .map_err(|e| e.at_least(Delivery::ReplyReceived))?;
    Ok(reply)
}

/// A synchronous decoder cannot be preempted by Tokio's timer; retain its stage deadline on both sides.
pub(crate) fn checked_decode<T>(
    bytes: SecretBytes,
    deadline: Deadline,
    phase: Phase,
    decode: impl FnOnce(SecretBytes) -> Result<T, crate::error::Error>,
) -> Result<T, ClientError> {
    deadline.check(phase, Delivery::PossiblySent)?;
    let reply = decode(bytes).map_err(|error| codec(error, phase, Delivery::PossiblySent))?;
    deadline.check(phase, Delivery::ReplyReceived)?;
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, time::Duration};
    /// Deliberate decoder delay tests the post-decode guard; it is not a measurement of host parsing performance.
    #[tokio::test]
    async fn checked_decode_observes_stage_expiry_after_synchronous_work() {
        let bytes = SecretBytes::new(vec![
            0, 0, 0, 42, 0, 0, 224, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 240, 3, 0, 0, 0, 0, 0, 0, 0,
            10, 17, 1, 0, 0, 0, 1, 0, 0, 0, 8, 17, 2, 0, 10,
        ]);
        let decoded = Cell::new(false);
        let result = checked_decode(
            bytes,
            Deadline::after(Duration::from_secs(1)),
            Phase::Attributes,
            |bytes| {
                let reply =
                    handshake::decode_attributes(bytes, 0, crate::limits::WireLimits::default())?;
                decoded.set(true);
                std::thread::sleep(Duration::from_millis(1100));
                Ok(reply)
            },
        );
        assert!(decoded.get());
        let error = result.unwrap_err();
        assert_eq!(error.kind(), super::super::ClientErrorKind::Timeout);
        assert_eq!(error.phase(), Phase::Attributes);
        assert_eq!(error.delivery(), Delivery::ReplyReceived);
    }
}
