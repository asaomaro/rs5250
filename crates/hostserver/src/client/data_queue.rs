//! Native Data Queue operations start after their service exchange (DTAQ D1).
use super::{
    ClientError, Connection, Delivery, Phase,
    config::Deadline,
    connection::{DataQueueParts, FramedConnection},
};
use crate::{
    data_queue::{DataQueueRelease, wire},
    error::{Error, ErrorKind as E},
};
use std::{fmt, time::Duration};
use ts5250_ebcdic::{codec_for_ccsid, strict::StrictCodec};

const PHASE: Phase = Phase::Exchange;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_TIMEOUT: Duration = Duration::from_secs(300);

/// System CCSID and absolute operation timeout for a Data Queue connection.
#[derive(Clone, Copy, Debug)]
pub struct DataQueueOptions {
    ccsid: u32,
    timeout: Duration,
}
impl DataQueueOptions {
    /// Choose the system's supported EBCDIC CCSID explicitly.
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

/// Service exchange results and the local settings that bound its operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataQueueMetadata {
    release: DataQueueRelease,
    name_ccsid: u32,
    frame_bytes: usize,
    operation_timeout: Duration,
}
impl DataQueueMetadata {
    pub const fn release(self) -> DataQueueRelease {
        self.release
    }

    pub const fn datastream_level(self) -> u16 {
        0
    }

    pub const fn name_ccsid(self) -> u32 {
        self.name_ccsid
    }

    pub const fn frame_bytes(self) -> usize {
        self.frame_bytes
    }

    pub const fn operation_timeout(self) -> Duration {
        self.operation_timeout
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataQueueStage {
    Exchange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataQueueFailureKind {
    Input(Error),
    Transport(ClientError),
    InvalidResponse(Error),
}

/// The fixed failure classification and the independent wire delivery state.
#[derive(Debug)]
pub struct DataQueueFailure {
    stage: DataQueueStage,
    kind: DataQueueFailureKind,
    delivery: Delivery,
}
impl DataQueueFailure {
    pub const fn stage(&self) -> DataQueueStage {
        self.stage
    }

    pub const fn kind(&self) -> DataQueueFailureKind {
        self.kind
    }

    pub const fn delivery(&self) -> Delivery {
        self.delivery
    }

    fn input(stage: DataQueueStage, error: Error) -> Self {
        Self {
            stage,
            kind: DataQueueFailureKind::Input(error),
            delivery: Delivery::NotSent,
        }
    }

    fn transport(stage: DataQueueStage, error: ClientError) -> Self {
        Self {
            stage,
            kind: DataQueueFailureKind::Transport(error),
            delivery: error.delivery(),
        }
    }

    fn invalid(stage: DataQueueStage, error: Error) -> Self {
        Self {
            stage,
            kind: DataQueueFailureKind::InvalidResponse(error),
            delivery: Delivery::PossiblySent,
        }
    }
}
impl fmt::Display for DataQueueFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl std::error::Error for DataQueueFailure {}

/// One authenticated and negotiated Data Queue conversation.
pub struct DataQueueClient {
    framed: FramedConnection,
    metadata: DataQueueMetadata,
    close_timeout: Duration,
}
impl fmt::Debug for DataQueueClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DataQueueClient { redacted }")
    }
}
impl DataQueueClient {
    /// Consume an authenticated Data Queue connection and require the service capabilities.
    pub async fn open(
        connection: Connection,
        options: DataQueueOptions,
    ) -> Result<Self, DataQueueFailure> {
        let stage = DataQueueStage::Exchange;
        let deadline = Deadline::after(options.timeout);
        let DataQueueParts {
            mut framed,
            close_timeout,
            limits,
        } = connection
            .into_data_queue_parts(PHASE)
            .map_err(|e| DataQueueFailure::transport(stage, e))?;
        let request =
            wire::exchange_request(limits).map_err(|e| DataQueueFailure::input(stage, e))?;
        let codec =
            StrictCodec::new(options.ccsid).expect("an explicit validated Data Queue CCSID");
        let mut exchange = framed
            .begin_exchange(|corr| Ok(request.bind(corr)), deadline, PHASE)
            .await
            .map_err(|e| DataQueueFailure::transport(stage, e))?;
        let raw = exchange
            .next_frame()
            .await
            .map_err(|e| DataQueueFailure::transport(stage, e))?;
        let release = wire::exchange_reply(raw.expose(), exchange.correlation(), limits, codec)
            .map_err(|e| DataQueueFailure::invalid(stage, e))?;
        deadline
            .check(PHASE, Delivery::ReplyReceived)
            .map_err(|e| DataQueueFailure::transport(stage, e))?;
        exchange
            .finish()
            .map_err(|e| DataQueueFailure::transport(stage, e))?;
        Ok(Self {
            framed,
            metadata: DataQueueMetadata {
                release,
                name_ccsid: options.ccsid,
                frame_bytes: limits.max_frame_bytes(),
                operation_timeout: options.timeout,
            },
            close_timeout,
        })
    }

    pub const fn metadata(&self) -> DataQueueMetadata {
        self.metadata
    }

    pub fn is_open(&self) -> bool {
        self.framed.is_open()
    }

    /// Shut down locally without a Data Queue EndJob acknowledgement.
    pub async fn close(mut self) -> Result<(), ClientError> {
        self.framed
            .close(None, Deadline::after(self.close_timeout))
            .await
    }
}

#[cfg(test)]
mod tests;
