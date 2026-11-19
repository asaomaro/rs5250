//! Native Data Queue operations start after their service exchange (DTAQ D1).
use super::{
    ClientError, Connection, Delivery, Phase,
    config::Deadline,
    connection::{DataQueueParts, FramedConnection},
};
use crate::{
    data_queue::{
        DataQueueAttributes, DataQueueName, DataQueueRead, DataQueueRefusal, DataQueueRelease,
        DataQueueSelector, DataQueueWait, wire,
    },
    error::{Error, ErrorKind as E},
    limits::WireLimits,
    secret::SecretBytes,
    wire::FrameView,
};
use std::{fmt, time::Duration};
use ts5250_ebcdic::{codec_for_ccsid, strict::StrictCodec};

mod mutation;
pub use mutation::DataQueueMutationOutcome;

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
    Attributes,
    Peek,
    Receive,
    Send,
    Create,
    Delete,
    ClearAll,
    ClearKey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataQueueFailureKind {
    Input(Error),
    Transport(ClientError),
    InvalidResponse(Error),
    HostRefused {
        return_code: u16,
        reason: DataQueueRefusal,
    },
    UnconfirmedStatus {
        return_code: u16,
    },
}

/// The fixed failure classification and the independent wire delivery state.
pub struct DataQueueFailure {
    stage: DataQueueStage,
    kind: DataQueueFailureKind,
    delivery: Delivery,
    response: Option<SecretBytes>,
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

    /// Explicitly borrow a complete correlated status for diagnosis.
    pub fn expose_response(&self) -> Option<&[u8]> {
        self.response.as_ref().map(SecretBytes::expose)
    }

    fn status(
        stage: DataQueueStage,
        status: wire::attributes::CommonStatus,
        response: SecretBytes,
    ) -> Self {
        let return_code = status.return_code;
        let kind = match status.refusal.filter(|reason| {
            *reason != DataQueueRefusal::AlreadyExists || stage == DataQueueStage::Create
        }) {
            Some(reason) => DataQueueFailureKind::HostRefused {
                return_code,
                reason,
            },
            None => DataQueueFailureKind::UnconfirmedStatus { return_code },
        };
        Self {
            stage,
            kind,
            delivery: Delivery::ReplyReceived,
            response: Some(response),
        }
    }

    fn input(stage: DataQueueStage, error: Error) -> Self {
        Self {
            stage,
            kind: DataQueueFailureKind::Input(error),
            delivery: Delivery::NotSent,
            response: None,
        }
    }

    fn transport(stage: DataQueueStage, error: ClientError) -> Self {
        Self {
            stage,
            kind: DataQueueFailureKind::Transport(error),
            delivery: error.delivery(),
            response: None,
        }
    }

    fn invalid(stage: DataQueueStage, error: Error) -> Self {
        Self {
            stage,
            kind: DataQueueFailureKind::InvalidResponse(error),
            delivery: Delivery::PossiblySent,
            response: None,
        }
    }
}
impl fmt::Debug for DataQueueFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DataQueueFailure")
            .field("stage", &self.stage)
            .field("kind", &self.kind)
            .field("delivery", &self.delivery)
            .finish_non_exhaustive()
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
    limits: WireLimits,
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
        let view = wire::frame(raw.expose(), exchange.correlation(), limits)
            .map_err(|e| DataQueueFailure::invalid(stage, e))?;
        if view.header().request_id() == wire::COMMON_REPLY {
            let status = wire::attributes::common_status(view, codec, None)
                .map_err(|e| DataQueueFailure::invalid(stage, e))?;
            check_reply_deadline(deadline, stage)?;
            return Err(DataQueueFailure::status(stage, status, raw));
        }
        let release =
            wire::exchange_reply(view, codec).map_err(|e| DataQueueFailure::invalid(stage, e))?;
        check_reply_deadline(deadline, stage)?;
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
            limits,
            close_timeout,
        })
    }

    /// Read the queue configuration on the negotiated service.
    pub async fn attributes(
        &mut self,
        name: &DataQueueName,
    ) -> Result<DataQueueAttributes, DataQueueFailure> {
        let stage = DataQueueStage::Attributes;
        let deadline = Deadline::after(self.metadata.operation_timeout);
        let request = wire::attributes::request(name, self.name_codec(), self.limits)
            .map_err(|error| DataQueueFailure::input(stage, error))?;
        self.operate(
            request,
            deadline,
            stage,
            None,
            wire::attributes::attributes_reply,
            |_| None,
        )
        .await
    }

    /// Read a matching entry while leaving it on the host queue.
    pub async fn peek(
        &mut self,
        name: &DataQueueName,
        selector: DataQueueSelector<'_>,
        wait: DataQueueWait,
    ) -> Result<DataQueueRead, DataQueueFailure> {
        self.read(name, selector, wait, DataQueueStage::Peek).await
    }

    /// Consume one matching entry. A failed confirmation gives no permission to retry.
    pub async fn receive(
        &mut self,
        name: &DataQueueName,
        selector: DataQueueSelector<'_>,
        wait: DataQueueWait,
    ) -> Result<DataQueueRead, DataQueueFailure> {
        self.read(name, selector, wait, DataQueueStage::Receive)
            .await
    }

    async fn read(
        &mut self,
        name: &DataQueueName,
        selector: DataQueueSelector<'_>,
        wait: DataQueueWait,
        stage: DataQueueStage,
    ) -> Result<DataQueueRead, DataQueueFailure> {
        let deadline = Deadline::after(self.metadata.operation_timeout);
        let keyed = selector.is_keyed();
        let request = wire::entry::request(
            name,
            selector,
            wait,
            stage == DataQueueStage::Peek,
            self.name_codec(),
            self.limits,
        )
        .map_err(|error| DataQueueFailure::input(stage, error))?;
        self.operate(
            request,
            deadline,
            stage,
            Some(keyed),
            |view| wire::entry::read_reply(view, keyed),
            |return_code| (return_code == 0xf006).then_some(DataQueueRead::Empty),
        )
        .await
    }

    fn name_codec(&self) -> StrictCodec {
        StrictCodec::new(self.metadata.name_ccsid).expect("explicit validated Data Queue CCSID")
    }

    async fn operate<T>(
        &mut self,
        request: wire::Request,
        deadline: Deadline,
        stage: DataQueueStage,
        expected_keyed: Option<bool>,
        normal: impl FnOnce(FrameView<'_>) -> Result<T, Error>,
        common_success: impl FnOnce(u16) -> Option<T>,
    ) -> Result<T, DataQueueFailure> {
        // Synchronous name conversion and request preparation precede socket leasing.
        deadline
            .check(PHASE, Delivery::NotSent)
            .map_err(|error| DataQueueFailure::transport(stage, error))?;
        let codec = self.name_codec();
        let limits = self.limits;
        let mut exchange = self
            .framed
            .begin_exchange(|corr| Ok(request.bind(corr)), deadline, PHASE)
            .await
            .map_err(|error| DataQueueFailure::transport(stage, error))?;
        let raw = exchange
            .next_frame()
            .await
            .map_err(|error| DataQueueFailure::transport(stage, error))?;
        let view = wire::frame(raw.expose(), exchange.correlation(), limits)
            .map_err(|error| DataQueueFailure::invalid(stage, error))?;
        let result = if view.header().request_id() == wire::COMMON_REPLY {
            let status = wire::attributes::common_status(view, codec, expected_keyed)
                .map_err(|error| DataQueueFailure::invalid(stage, error))?;
            match common_success(status.return_code) {
                Some(value) if !status.has_diagnostic => Ok(value),
                Some(_) => {
                    return Err(DataQueueFailure::invalid(
                        stage,
                        Error::new(E::UnexpectedReply),
                    ));
                }
                None => Err(DataQueueFailure::status(stage, status, raw)),
            }
        } else {
            let value = normal(view).map_err(|error| DataQueueFailure::invalid(stage, error))?;
            Ok(value)
        };
        check_reply_deadline(deadline, stage)?;
        if result.as_ref().err().is_none_or(|failure| {
            matches!(failure.kind(), DataQueueFailureKind::HostRefused { .. })
        }) {
            exchange
                .finish()
                .map_err(|error| DataQueueFailure::transport(stage, error))?;
        }
        result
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

fn check_reply_deadline(deadline: Deadline, stage: DataQueueStage) -> Result<(), DataQueueFailure> {
    deadline
        .check(PHASE, Delivery::ReplyReceived)
        .map_err(|error| DataQueueFailure::transport(stage, error))
}

#[cfg(test)]
mod tests;
