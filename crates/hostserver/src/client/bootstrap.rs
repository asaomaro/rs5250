//! Authentication orchestrates existing pure codecs; live streams remain under the same cancellation lease.
use super::{
    Client,
    config::{self, Deadline},
    connection::{Connection, FramedConnection},
    error::{ClientError, ClientErrorKind as K, Delivery, Phase, authentication, codec},
    transport,
};
use crate::{
    auth::{AdditionalFactor, Credentials, PasswordLevel, Seed, password_substitute},
    handshake::{self, AttributesReply, CloseService, ReplyStatus, Service, SignonReply},
    limits::WireLimits,
    portmap::Target,
    secret::SecretBytes,
};

/// Fetch anonymous attributes and perform a fresh EndJob0 close; no credential is authenticated by this operation.
pub(crate) async fn attributes(client: &Client) -> Result<AttributesReply, ClientError> {
    let config = &client.config;
    let overall = Deadline::after(config.timeouts.overall());
    let opened = transport::open(config, client.dns.as_ref(), Target::Signon, overall).await?;
    let mut connection = FramedConnection::new(opened.stream, 0xe009, config.wire_limits);
    let reply = fetch_attributes(
        &mut connection,
        None,
        config.wire_limits,
        overall.stage(config.timeouts.handshake()),
    )
    .await?;
    overall.check(Phase::Attributes, Delivery::ReplyReceived)?;
    close_signon(&mut connection, overall.stage(config.timeouts.close())).await?;
    Ok(reply)
}
/// Verify one owned credential set; each network and synchronous step shares the enclosing conversation deadline.
pub(crate) async fn verify_signon(
    client: &Client,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
) -> Result<SignonReply, ClientError> {
    let config = &client.config;
    let overall = Deadline::after(config.timeouts.overall());
    let opened = transport::open(config, client.dns.as_ref(), Target::Signon, overall).await?;
    let mut connection = FramedConnection::new(opened.stream, 0xe009, config.wire_limits);
    let attributes_deadline = overall.stage(config.timeouts.handshake());
    let client_seed = fresh_seed(attributes_deadline, Phase::Attributes)?;
    let attributes = fetch_attributes(
        &mut connection,
        Some(&client_seed),
        config.wire_limits,
        attributes_deadline,
    )
    .await?;
    let (server_level, level, server_seed) = checked(
        attributes_deadline,
        Phase::Attributes,
        Delivery::ReplyReceived,
        || {
            Ok((
                required(attributes.server_level(), Phase::Attributes)?,
                password_level(&attributes)?,
                Seed::new(*required(attributes.expose_seed(), Phase::Attributes)?),
            ))
        },
    )?;
    drop(attributes);
    let authenticate = overall.stage(config.timeouts.handshake());
    let substitute = checked(authenticate, Phase::Authenticate, Delivery::NotSent, || {
        if factor.is_some() && server_level < 18 {
            return Err(unsupported(Phase::Authenticate, Delivery::NotSent));
        }
        password_substitute(&credentials, level, &client_seed, &server_seed)
            .map_err(|e| authentication(e, Phase::Authenticate))
    })?;
    drop(client_seed);
    drop(server_seed);
    let mut exchange = connection
        .begin_exchange(
            |correlation| {
                handshake::encode_signon(
                    credentials.user_id(),
                    &substitute,
                    server_level,
                    factor.as_ref(),
                    correlation,
                    config.wire_limits,
                )
            },
            authenticate,
            Phase::Authenticate,
        )
        .await?;
    drop(substitute);
    drop(credentials);
    drop(factor);
    let bytes = exchange.next_frame().await?;
    let reply = checked_decode(bytes, authenticate, Phase::Authenticate, |bytes| {
        handshake::decode_signon(bytes, 1, config.wire_limits)
    })?;
    success(reply.status(), Phase::Authenticate)?;
    authenticate.check(Phase::Authenticate, Delivery::ReplyReceived)?;
    exchange.finish()?;
    close_signon(&mut connection, overall.stage(config.timeouts.close())).await?;
    Ok(reply)
}
/// Anonymous sign-on attributes and the one peer permitted for a subsequent service handshake.
pub(crate) struct ServiceAttributes {
    pub(crate) peer: std::net::IpAddr,
    pub(crate) level: PasswordLevel,
    pub(crate) version: u32,
    pub(crate) mfa: Option<bool>,
}

pub(crate) async fn service_attributes(
    client: &Client,
    overall: Deadline,
) -> Result<ServiceAttributes, ClientError> {
    let config = &client.config;
    let opened = transport::open(config, client.dns.as_ref(), Target::Signon, overall).await?;
    let peer = opened.peer;
    let mut signon = FramedConnection::new(opened.stream, 0xe009, config.wire_limits);
    let attributes_deadline = overall.stage(config.timeouts.handshake());
    let attributes_seed = fresh_seed(attributes_deadline, Phase::Attributes)?;
    let attributes = fetch_attributes(
        &mut signon,
        Some(&attributes_seed),
        config.wire_limits,
        attributes_deadline,
    )
    .await?;
    drop(attributes_seed);
    let value = checked(
        attributes_deadline,
        Phase::Attributes,
        Delivery::ReplyReceived,
        || {
            Ok(ServiceAttributes {
                peer,
                level: password_level(&attributes)?,
                version: required(attributes.version(), Phase::Attributes)?,
                mfa: attributes.mfa(),
            })
        },
    )?;
    drop(attributes);
    close_signon(&mut signon, overall.stage(config.timeouts.close())).await?;
    Ok(value)
}

/// Resolve/select once, close sign-on, then bootstrap the requested service on exactly that selected peer.
pub(crate) async fn connect(
    client: &Client,
    service: Service,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
) -> Result<Connection, ClientError> {
    let config = &client.config;
    let overall = Deadline::after(config.timeouts.overall());
    let ServiceAttributes {
        peer,
        level,
        version,
        ..
    } = service_attributes(client, overall).await?;
    let opened = transport::open_pinned(config, peer, Target::General(service), overall).await?;
    let mut framed = FramedConnection::new(opened.stream, service.server_id(), config.wire_limits);
    let seed_deadline = overall.stage(config.timeouts.handshake());
    let client_seed = fresh_seed(seed_deadline, Phase::Seed)?;
    let mut exchange = framed
        .begin_raw(
            0,
            |correlation| {
                handshake::encode_seed_exchange(
                    service,
                    &client_seed,
                    correlation,
                    config.wire_limits,
                )
            },
            seed_deadline,
            Phase::Seed,
        )
        .await?;
    let bytes = exchange.next_frame().await?;
    let seed_reply = checked_decode(bytes, seed_deadline, Phase::Seed, |bytes| {
        handshake::decode_seed_exchange(bytes, service, 0, config.wire_limits)
    })?;
    success(seed_reply.status(), Phase::Seed)?;
    let (server_seed, supported) =
        checked(seed_deadline, Phase::Seed, Delivery::ReplyReceived, || {
            Ok((
                Seed::new(*required(seed_reply.expose_seed(), Phase::Seed)?),
                factor_supported(Some(version), seed_reply.mfa()),
            ))
        })?;
    drop(seed_reply);
    exchange.finish()?;
    let authenticate = overall.stage(config.timeouts.handshake());
    let substitute = checked(authenticate, Phase::Authenticate, Delivery::NotSent, || {
        if factor.is_some() && !supported {
            return Err(unsupported(Phase::Authenticate, Delivery::NotSent));
        }
        password_substitute(&credentials, level, &client_seed, &server_seed)
            .map_err(|e| authentication(e, Phase::Authenticate))
    })?;
    drop(client_seed);
    drop(server_seed);
    let mut exchange = framed
        .begin_raw(
            0,
            |correlation| {
                handshake::encode_start_service(
                    service,
                    credentials.user_id(),
                    &substitute,
                    factor.as_ref(),
                    Some(supported),
                    correlation,
                    config.wire_limits,
                )
            },
            authenticate,
            Phase::Authenticate,
        )
        .await?;
    drop(substitute);
    drop(credentials);
    drop(factor);
    let bytes = exchange.next_frame().await?;
    let metadata = checked_decode(bytes, authenticate, Phase::Authenticate, |bytes| {
        handshake::decode_start_service(bytes, service, 0, config.wire_limits)
    })?;
    success(metadata.status(), Phase::Authenticate)?;
    authenticate.check(Phase::Authenticate, Delivery::ReplyReceived)?;
    exchange.finish()?;
    Ok(Connection::new(
        framed,
        service,
        peer,
        metadata,
        version,
        config.timeouts.close(),
        std::sync::Arc::clone(&client.context),
    ))
}
/// Reuse the raw bootstrap codec while retaining one deadline through I/O and synchronous reply validation.
async fn fetch_attributes(
    connection: &mut FramedConnection,
    seed: Option<&Seed>,
    limits: WireLimits,
    deadline: Deadline,
) -> Result<AttributesReply, ClientError> {
    let mut exchange = connection
        .begin_raw(
            0,
            |correlation| handshake::encode_signon_attributes(seed, correlation, limits),
            deadline,
            Phase::Attributes,
        )
        .await?;
    let bytes = exchange.next_frame().await?;
    let reply = checked_decode(bytes, deadline, Phase::Attributes, |bytes| {
        handshake::decode_attributes(bytes, 0, limits)
    })?;
    success(reply.status(), Phase::Attributes)?;
    deadline.check(Phase::Attributes, Delivery::ReplyReceived)?;
    exchange.finish()?;
    Ok(reply)
}
/// Close uses its own raw-zero request and never downgrades an already interpreted reply.
async fn close_signon(
    connection: &mut FramedConnection,
    deadline: Deadline,
) -> Result<(), ClientError> {
    connection
        .close(Some(CloseService::Signon), deadline)
        .await
        .map_err(|e| e.at_least(Delivery::ReplyReceived))
}
/// Unknown password levels are insufficient capability, not a guessed legacy default.
fn password_level(attributes: &AttributesReply) -> Result<PasswordLevel, ClientError> {
    PasswordLevel::try_from(required(attributes.password_level(), Phase::Attributes)?)
        .map_err(|_| unsupported(Phase::Attributes, Delivery::ReplyReceived))
}
/// Missing negotiated information never becomes an implicit positive capability.
fn required<T>(value: Option<T>, phase: Phase) -> Result<T, ClientError> {
    value.ok_or_else(|| unsupported(phase, Delivery::ReplyReceived))
}
/// Preserve signed Source VRM comparison; a high-bit raw version is not a newer positive release (20261116-native-hostserver-client F11/D23).
fn factor_supported(version: Option<u32>, indicator: Option<bool>) -> bool {
    version.is_some_and(|v| (v as i32) > 0x00070500) || indicator == Some(true)
}
/// Host refusal is a complete interpreted response, distinct from a locally malformed frame.
fn success(status: ReplyStatus, phase: Phase) -> Result<(), ClientError> {
    if let ReplyStatus::HostFailure(rc) = status {
        Err(ClientError::host(phase, rc))
    } else {
        Ok(())
    }
}
/// Keep capability errors fixed and independent of raw diagnostic payloads.
fn unsupported(phase: Phase, delivery: Delivery) -> ClientError {
    ClientError::new(K::UnsupportedCapability, phase, delivery)
}
/// Check the same deadline before and after bounded synchronous metadata, RNG and KDF work.
fn checked<T>(
    deadline: Deadline,
    phase: Phase,
    delivery: Delivery,
    work: impl FnOnce() -> Result<T, ClientError>,
) -> Result<T, ClientError> {
    deadline.check(phase, delivery)?;
    let result = work()?;
    deadline.check(phase, delivery)?;
    Ok(result)
}
/// A fresh seed is requested every time; the readiness seed from prepare is never retained or reused.
fn fresh_seed(deadline: Deadline, phase: Phase) -> Result<Seed, ClientError> {
    checked(deadline, phase, Delivery::NotSent, || {
        config::entropy(phase, Delivery::NotSent)
    })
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
    /// The numeric source matrix is an independent signed-version oracle; unsupported supplied factors are rejected elsewhere, never omitted.
    #[test]
    fn general_factor_capability_matches_all_forty_eight_source_conditions() {
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/data/client_factor_capability.json"
        ))
        .unwrap();
        let rows = value["facts"].as_array().unwrap();
        assert_eq!(rows.len(), 48);
        for row in rows {
            let version = u32::try_from(row["wire_version"].as_u64().unwrap()).unwrap();
            let indicator = row["indicator"].as_bool();
            let supplied = row["factor_supplied"].as_bool().unwrap();
            assert_eq!(
                supplied && factor_supported(Some(version), indicator),
                row["factor_included"].as_bool().unwrap()
            );
        }
        assert!(!factor_supported(None, None));
        assert!(!factor_supported(None, Some(false)));
        assert!(factor_supported(None, Some(true)));
    }
}
