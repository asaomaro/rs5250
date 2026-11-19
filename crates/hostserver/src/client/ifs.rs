//! A validated File exchange is the entry point for all authenticated IFS operations.
use super::{
    ClientError, ClientErrorKind, Connection, Delivery, Phase,
    config::Deadline,
    connection::{FileParts, FramedConnection},
};
use crate::{
    error::{Error, ErrorKind},
    ifs::{
        MAX_CHUNK_BYTES,
        wire::{self, AttributesReply},
    },
    limits::WireLimits,
    secret::SecretBytes,
};
use std::{fmt, time::Duration};
use ts5250_ebcdic::strict::StrictCodec;

const PHASE: Phase = Phase::Exchange;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// The caller can shorten the absolute deadline for File operations.
#[derive(Clone, Copy, Debug)]
pub struct IfsOptions {
    timeout: Duration,
}
impl Default for IfsOptions {
    fn default() -> Self {
        Self {
            timeout: DEFAULT_TIMEOUT,
        }
    }
}
impl IfsOptions {
    /// Bound operation duration before deriving a deadline from the current instant.
    pub fn with_timeout(mut self, timeout: Duration) -> Result<Self, Error> {
        if timeout.is_zero() || timeout > DEFAULT_TIMEOUT {
            return Err(Error::new(ErrorKind::InvalidLimit));
        }
        self.timeout = timeout;
        Ok(self)
    }
}

/// File negotiation carries the remote block ceiling separately from the local frame ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IfsMetadata {
    level: u16,
    path_ccsid: u16,
    server_block_bytes: u32,
    frame_bytes: usize,
    operation_timeout: Duration,
}
impl IfsMetadata {
    pub const fn datastream_level(self) -> u16 {
        self.level
    }

    pub const fn path_ccsid(self) -> u16 {
        self.path_ccsid
    }

    pub const fn server_block_bytes(self) -> u32 {
        self.server_block_bytes
    }

    pub const fn frame_bytes(self) -> usize {
        self.frame_bytes
    }

    /// The data ceiling is tightened further for the overhead of each admitted frame.
    pub fn chunk_bytes(self) -> usize {
        MAX_CHUNK_BYTES
            .min(self.server_block_bytes as usize)
            .min(self.frame_bytes)
    }

    pub const fn operation_timeout(self) -> Duration {
        self.operation_timeout
    }
}

/// The File operation that produced the outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfsStage {
    Attributes,
    Stat,
    List,
    Open,
    ContentAttributes,
    Read,
    Write,
    Close,
    CreateDirectory,
    DeleteFile,
    RemoveDirectory,
    Rename,
}

/// Every error class has a fixed vocabulary and an independent delivery classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfsFailureKind {
    Input(Error),
    WorkLimit,
    WriteCountUnconfirmed,
    TextEncoding(ts5250_ebcdic::strict::StrictError),
    UnexpectedReturnCode { return_code: u16 },
    Transport(ClientError),
    InvalidResponse(Error),
    HostRefused { return_code: u16 },
}

pub struct IfsFailure {
    stage: IfsStage,
    kind: IfsFailureKind,
    delivery: Delivery,
    response: Option<SecretBytes>,
}
impl IfsFailure {
    pub const fn stage(&self) -> IfsStage {
        self.stage
    }

    pub const fn kind(&self) -> IfsFailureKind {
        self.kind
    }

    pub const fn delivery(&self) -> Delivery {
        self.delivery
    }

    /// Borrow a complete correlated response for explicit diagnosis.
    pub fn expose_response(&self) -> Option<&[u8]> {
        self.response.as_ref().map(SecretBytes::expose)
    }

    fn input(stage: IfsStage, error: Error) -> Self {
        Self {
            stage,
            kind: IfsFailureKind::Input(error),
            delivery: Delivery::NotSent,
            response: None,
        }
    }

    fn invalid(stage: IfsStage, error: Error) -> Self {
        Self {
            stage,
            kind: IfsFailureKind::InvalidResponse(error),
            delivery: Delivery::PossiblySent,
            response: None,
        }
    }

    fn terminal(stage: IfsStage, kind: IfsFailureKind, reply: SecretBytes) -> Self {
        Self {
            stage,
            kind,
            delivery: Delivery::ReplyReceived,
            response: Some(reply),
        }
    }

    fn work_limit(stage: IfsStage, delivery: Delivery) -> Self {
        Self {
            stage,
            kind: IfsFailureKind::WorkLimit,
            delivery,
            response: None,
        }
    }

    fn transport(stage: IfsStage, error: ClientError) -> Self {
        Self {
            stage,
            kind: IfsFailureKind::Transport(error),
            delivery: error.delivery(),
            response: None,
        }
    }
}
impl fmt::Debug for IfsFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IfsFailure")
            .field("stage", &self.stage)
            .field("kind", &self.kind)
            .field("delivery", &self.delivery)
            .finish_non_exhaustive()
    }
}
impl fmt::Display for IfsFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl std::error::Error for IfsFailure {}

/// A single authenticated, negotiated File conversation.
pub struct IfsClient {
    framed: Option<FramedConnection>,
    limits: WireLimits,
    metadata: IfsMetadata,
    close_timeout: Duration,
}
impl fmt::Debug for IfsClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("IfsClient { redacted }")
    }
}
impl IfsClient {
    /// Consume a File connection and require the service attributes before exposing operations.
    pub async fn open(connection: Connection, options: IfsOptions) -> Result<Self, IfsFailure> {
        let stage = IfsStage::Attributes;
        let FileParts {
            mut framed,
            authenticated_version,
            close_timeout,
            limits,
        } = connection
            .into_file_parts(PHASE)
            .map_err(|error| IfsFailure::transport(stage, error))?;
        let deadline = Deadline::after(options.timeout);
        let mut exchange = framed
            .begin_exchange(
                |correlation| wire::request_attributes(authenticated_version, correlation, limits),
                deadline,
                PHASE,
            )
            .await
            .map_err(|error| IfsFailure::transport(stage, error))?;
        let reply = exchange
            .next_frame()
            .await
            .map_err(|error| IfsFailure::transport(stage, error))?;
        let attributes = wire::reply_attributes(
            reply.expose(),
            authenticated_version,
            exchange.correlation(),
            limits,
        )
        .map_err(|error| IfsFailure::invalid(stage, error))?;
        deadline
            .check(PHASE, Delivery::ReplyReceived)
            .map_err(|error| IfsFailure::transport(stage, error))?;
        let attributes = match attributes {
            AttributesReply::Selected(attributes) => attributes,
            AttributesReply::Refused(return_code) => {
                return Err(IfsFailure::terminal(
                    stage,
                    IfsFailureKind::HostRefused { return_code },
                    reply,
                ));
            }
        };
        exchange
            .finish()
            .map_err(|error| IfsFailure::transport(stage, error))?;
        Ok(Self {
            framed: Some(framed),
            limits,
            metadata: IfsMetadata {
                level: attributes.level,
                path_ccsid: attributes.path_ccsid,
                server_block_bytes: attributes.maximum_block,
                frame_bytes: limits.max_frame_bytes(),
                operation_timeout: options.timeout,
            },
            close_timeout,
        })
    }

    /// The observed capabilities describe this connection's path and frame policy.
    pub const fn metadata(&self) -> IfsMetadata {
        self.metadata
    }

    /// Check whether the local socket can admit another explicit operation.
    pub fn is_open(&self) -> bool {
        self.framed.as_ref().is_some_and(FramedConnection::is_open)
    }

    fn conversation(&mut self, stage: IfsStage) -> Result<&mut FramedConnection, IfsFailure> {
        self.framed.as_mut().ok_or_else(|| {
            IfsFailure::transport(
                stage,
                ClientError::new(ClientErrorKind::Closed, PHASE, Delivery::NotSent),
            )
        })
    }

    fn path_codec(&self) -> StrictCodec {
        StrictCodec::new(u32::from(self.metadata.path_ccsid())).expect("validated File encoding")
    }

    /// Finish the local socket after the caller's operations and handle cleanup have completed.
    pub async fn close(mut self) -> Result<(), ClientError> {
        let mut framed = self.framed.take().ok_or_else(|| {
            ClientError::new(ClientErrorKind::Closed, Phase::Close, Delivery::NotSent)
        })?;
        framed
            .close(None, Deadline::after(self.close_timeout))
            .await
    }
}

mod directory;
pub use directory::DirectoryCursor;
mod mutation;
pub use mutation::{IfsMutationOutcome, IfsRenamePolicy};
mod transfer;
mod write;
pub use transfer::{IfsContentTag, IfsFileCleanup, IfsReadEnd, IfsReadResult, IfsTextResult};
pub use write::{IfsWriteEnd, IfsWriteOpen, IfsWriteResult};

#[cfg(test)]
mod tests;
