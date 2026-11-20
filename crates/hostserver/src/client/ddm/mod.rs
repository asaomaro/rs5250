//! Dedicated DDM authentication uses the sign-on peer and three DSS exchanges (DDM D1).
mod io;
mod member;
mod write;

pub use member::{DdmMember, DdmMemberFailure, DdmMemberFailureKind, DdmMemberOperation};
pub use write::DdmWriteReport;

use super::{
    Client, ClientError, ClientErrorKind as K, Delivery, Phase,
    bootstrap::{self, ServiceAttributes},
    config::{Deadline, entropy},
    error::{authentication, codec},
    transport::{self, Stream, io_error},
};
use crate::{
    auth::{AdditionalFactor, Credentials, PasswordLevel, password_substitute},
    ddm::wire::{DSS_MAX_LOGICAL_BYTES, DssKind, DssReplyAllowance, auth},
    error::{Error, ErrorKind as E},
    limits::WireLimits,
    secret::SecretBytes,
};
use std::{fmt, time::Duration};
use tokio::io::AsyncWriteExt;
use ts5250_ebcdic::codec_for_ccsid;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_TIMEOUT: Duration = Duration::from_secs(300);

/// System name CCSID and the local limit for a later file operation.
#[derive(Clone, Copy, Debug)]
pub struct DdmOptions {
    ccsid: u32,
    timeout: Duration,
}
impl DdmOptions {
    pub fn new(ccsid: u32) -> Result<Self, Error> {
        codec_for_ccsid(ccsid).map_err(|_| Error::new(E::UnsupportedLevel))?;
        Ok(Self {
            ccsid,
            timeout: DEFAULT_TIMEOUT,
        })
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Result<Self, Error> {
        if timeout.is_zero() || timeout > MAX_TIMEOUT {
            return Err(Error::new(E::InvalidLimit));
        }
        self.timeout = timeout;
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DdmMetadata {
    ccsid: u32,
    version: u32,
    password_level: PasswordLevel,
    timeout: Duration,
    frame_bytes: usize,
}

impl DdmMetadata {
    pub const fn name_ccsid(self) -> u32 {
        self.ccsid
    }

    pub const fn version(self) -> u32 {
        self.version
    }

    pub const fn password_level(self) -> PasswordLevel {
        self.password_level
    }

    pub const fn frame_bytes(self) -> usize {
        self.frame_bytes
    }

    pub const fn operation_timeout(self) -> Duration {
        self.timeout
    }
}

/// One authenticated DDM conversation; no credentials or job identity remain after open.
pub struct DdmClient {
    stream: Option<Stream>,
    next_correlation: u16,
    limits: WireLimits,
    metadata: DdmMetadata,
    close_timeout: Duration,
}
impl fmt::Debug for DdmClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DdmClient { redacted }")
    }
}
impl DdmClient {
    pub const fn metadata(&self) -> DdmMetadata {
        self.metadata
    }

    pub const fn is_open(&self) -> bool {
        self.stream.is_some()
    }

    /// Close the local DDM connection without a general-service EndJob request.
    pub async fn close(mut self) -> Result<(), ClientError> {
        let phase = Phase::Close;
        let mut stream =
            self.stream
                .take()
                .ok_or(ClientError::new(K::Closed, phase, Delivery::NotSent))?;
        Deadline::after(self.close_timeout)
            .run(phase, Delivery::NotSent, async {
                stream
                    .shutdown()
                    .await
                    .map_err(|error| io_error(error, phase, Delivery::NotSent))
            })
            .await
    }
}

pub(super) async fn connect(
    client: &Client,
    options: DdmOptions,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
) -> Result<DdmClient, ClientError> {
    let config = &client.config;
    let overall = Deadline::after(config.timeouts.overall());
    let limits = config.wire_limits;
    let exchange =
        auth::exchange_request(limits).map_err(|error| authentication(error, Phase::Attributes))?;
    let ServiceAttributes {
        peer,
        level,
        version,
        mfa,
    } = bootstrap::service_attributes(client, overall).await?;
    if factor.is_some() && mfa != Some(true) {
        return Err(ClientError::new(
            K::UnsupportedCapability,
            Phase::Authenticate,
            Delivery::NotSent,
        ));
    }

    let opened = transport::open_ddm(config, peer, overall).await?;
    let mut stream = opened.stream;
    let frame_bytes = limits.max_frame_bytes().min(DSS_MAX_LOGICAL_BYTES);
    let attributes_deadline = overall.stage(config.timeouts.handshake());
    let reply = handshake_reply(
        &mut stream,
        exchange,
        DssKind::Object,
        frame_bytes,
        attributes_deadline,
        Phase::Attributes,
    )
    .await?;
    auth::exchange_reply(reply.expose(), limits)
        .map_err(|error| codec(error, Phase::Attributes, Delivery::PossiblySent))?;
    attributes_deadline.check(Phase::Attributes, Delivery::ReplyReceived)?;
    drop(reply);

    let seed_deadline = overall.stage(config.timeouts.handshake());
    seed_deadline.check(Phase::Seed, Delivery::NotSent)?;
    let client_seed = entropy(Phase::Seed, Delivery::NotSent)?;
    let seed_request = auth::seed_request(level, &client_seed, limits)
        .map_err(|error| authentication(error, Phase::Seed))?;
    let reply = handshake_reply(
        &mut stream,
        seed_request,
        DssKind::Object,
        frame_bytes,
        seed_deadline,
        Phase::Seed,
    )
    .await?;
    let seed_reply = auth::seed_reply(reply.expose(), level, limits).map_err(|error| {
        if error.kind() == E::UnsupportedLevel {
            ClientError::new(
                K::UnsupportedCapability,
                Phase::Seed,
                Delivery::ReplyReceived,
            )
        } else {
            codec(error, Phase::Seed, Delivery::PossiblySent)
        }
    })?;
    seed_deadline.check(Phase::Seed, Delivery::ReplyReceived)?;
    let server_seed = match seed_reply {
        auth::SeedReply::Accepted(seed) => seed,
        auth::SeedReply::Refused(code) => {
            return Err(ClientError::host(Phase::Seed, u32::from(code)));
        }
    };
    drop(reply);

    let phase = Phase::Authenticate;
    let deadline = overall.stage(config.timeouts.handshake());
    deadline.check(phase, Delivery::NotSent)?;
    let substitute = password_substitute(&credentials, level, &client_seed, &server_seed)
        .map_err(|error| authentication(error, phase))?;
    drop(client_seed);
    drop(server_seed);
    let request = auth::check_request(credentials.user_id(), &substitute, factor.as_ref(), limits)
        .map_err(|error| authentication(error, phase))?;
    drop(substitute);
    drop(credentials);
    drop(factor);
    let reply = handshake_reply(
        &mut stream,
        request,
        DssKind::Reply,
        frame_bytes,
        deadline,
        phase,
    )
    .await?;
    let status = auth::check_reply(reply.expose(), limits)
        .map_err(|error| codec(error, phase, Delivery::PossiblySent))?;
    deadline.check(phase, Delivery::ReplyReceived)?;
    if let Some(code) = status {
        return Err(ClientError::host(phase, u32::from(code)));
    }
    Ok(DdmClient {
        stream: Some(stream),
        next_correlation: 1,
        limits,
        metadata: DdmMetadata {
            ccsid: options.ccsid,
            version,
            password_level: level,
            timeout: options.timeout,
            frame_bytes,
        },
        close_timeout: config.timeouts.close(),
    })
}

async fn handshake_reply(
    stream: &mut Stream,
    request: SecretBytes,
    expected_kind: DssKind,
    frame_bytes: usize,
    deadline: Deadline,
    phase: Phase,
) -> Result<SecretBytes, ClientError> {
    io::send(stream, &request, deadline, phase).await?;
    drop(request);
    let mut receive_remaining = DssReplyAllowance::default();
    let mut frames = io::reply_chain(
        stream,
        0,
        frame_bytes,
        &mut receive_remaining,
        deadline,
        phase,
    )
    .await?;
    if frames.len() == 1 && frames[0].kind == expected_kind {
        Ok(frames.pop().expect("one reply frame").body)
    } else {
        Err(ClientError::new(
            K::InvalidFrame,
            phase,
            Delivery::PossiblySent,
        ))
    }
}

#[cfg(test)]
mod tests;
