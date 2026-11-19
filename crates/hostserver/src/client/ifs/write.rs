//! The OPEN effect and the acknowledged WRITE prefix are independent (IFS D4).
use super::{
    transfer::{FileOperation, check_deadline, finish, receive, refusal},
    *,
};
use crate::{
    error::ErrorKind as E,
    ifs::{
        IfsOpenAttributes, IfsPath, IfsWriteMode, IfsWriteOptions,
        wire::{
            Request,
            transfer::{self as packets, FileHandle, WriteChunk, WriteReply},
        },
    },
};
use ts5250_ebcdic::strict::{StrictCodec, StrictError};
use zeroize::Zeroizing;

/// A confirmed OPEN may already have created or replaced an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfsWriteOpen {
    NotSent,
    Refused,
    Unknown,
    Acknowledged(IfsOpenAttributes),
}

#[derive(Debug)]
pub enum IfsWriteEnd {
    Complete,
    Partial { unwritten_in_last_request: usize },
    Failed(IfsFailure),
}

#[derive(Debug)]
pub struct IfsWriteResult {
    mode: IfsWriteMode,
    requested_bytes: Option<usize>,
    acknowledged_bytes: usize,
    open: IfsWriteOpen,
    end: IfsWriteEnd,
    cleanup: IfsFileCleanup,
}

impl IfsWriteResult {
    pub const fn mode(&self) -> IfsWriteMode {
        self.mode
    }

    pub const fn requested_bytes(&self) -> Option<usize> {
        self.requested_bytes
    }

    /// Acknowledged bytes occupy the prefix starting at the operation's fixed mode offset.
    pub const fn acknowledged_bytes(&self) -> usize {
        self.acknowledged_bytes
    }

    pub const fn open(&self) -> IfsWriteOpen {
        self.open
    }

    pub const fn end(&self) -> &IfsWriteEnd {
        &self.end
    }

    pub const fn cleanup(&self) -> &IfsFileCleanup {
        &self.cleanup
    }

    fn open_failed(
        mode: IfsWriteMode,
        requested_bytes: Option<usize>,
        failure: IfsFailure,
    ) -> Self {
        let (open, cleanup) = if failure.delivery() == Delivery::NotSent {
            (IfsWriteOpen::NotSent, IfsFileCleanup::NotOpened)
        } else if matches!(failure.kind(), IfsFailureKind::HostRefused { .. }) {
            (IfsWriteOpen::Refused, IfsFileCleanup::NotOpened)
        } else {
            (IfsWriteOpen::Unknown, IfsFileCleanup::Unknown(None))
        };
        Self {
            mode,
            requested_bytes,
            acknowledged_bytes: 0,
            open,
            end: IfsWriteEnd::Failed(failure),
            cleanup,
        }
    }
}

impl IfsClient {
    /// Create a new empty file exclusively, retaining the OPEN and CLOSE receipts.
    pub async fn create_file(&mut self, path: &IfsPath) -> IfsWriteResult {
        self.write_file(path, &[], IfsWriteOptions::new(IfsWriteMode::CreateNew))
            .await
    }

    /// Write caller-owned bytes with an explicit create, update or replace intent.
    pub async fn write_file(
        &mut self,
        path: &IfsPath,
        data: &[u8],
        options: IfsWriteOptions,
    ) -> IfsWriteResult {
        let deadline = Deadline::after(self.metadata.operation_timeout);
        self.write_transfer(path, data, options, 0, deadline).await
    }

    /// Encode the complete value before OPEN. The CCSID is requested as the tag for
    /// a new or replaced object, and identifies the bytes of an existing-file update.
    pub async fn write_text_file(
        &mut self,
        path: &IfsPath,
        text: &str,
        ccsid: u16,
        options: IfsWriteOptions,
    ) -> IfsWriteResult {
        let deadline = Deadline::after(self.metadata.operation_timeout);
        let prepared = encode_text(text, ccsid, options.body_bytes);
        let bytes = match prepared {
            Ok(bytes) => bytes,
            Err(failure) => return IfsWriteResult::open_failed(options.mode, None, failure),
        };
        let tag = if matches!(options.mode, IfsWriteMode::UpdateExisting { .. }) {
            0
        } else {
            ccsid
        };
        self.write_transfer(path, &bytes, options, tag, deadline)
            .await
    }

    async fn write_transfer(
        &mut self,
        path: &IfsPath,
        data: &[u8],
        options: IfsWriteOptions,
        tag: u16,
        deadline: Deadline,
    ) -> IfsWriteResult {
        let mode = options.mode;
        let requested = Some(data.len());
        let (request, plan) = match self.prepare_write(path, data.len(), options, tag) {
            Ok(value) => value,
            Err(failure) => return IfsWriteResult::open_failed(mode, requested, failure),
        };
        // A text conversion or request allocation can use up the deadline while the socket is idle.
        if let Err(error) = deadline.check(PHASE, Delivery::NotSent) {
            return IfsWriteResult::open_failed(
                mode,
                requested,
                IfsFailure::transport(IfsStage::Open, error),
            );
        }
        let mut operation = match FileOperation::lease(self, deadline) {
            Ok(operation) => operation,
            Err(failure) => return IfsWriteResult::open_failed(mode, requested, failure),
        };
        let mut remaining = plan.remaining;
        let file = match operation.open_file(request, &mut remaining).await {
            Ok(file) => file,
            Err(failure) => {
                operation.release();
                return IfsWriteResult::open_failed(mode, requested, failure);
            }
        };
        let (acknowledged_bytes, end) = plan
            .write_body(&mut operation, &file.handle, data, &mut remaining)
            .await;
        let cleanup = operation.close_file(&file.handle).await;
        if matches!(cleanup, IfsFileCleanup::Acknowledged) {
            operation.release();
        }
        IfsWriteResult {
            mode,
            requested_bytes: requested,
            acknowledged_bytes,
            open: IfsWriteOpen::Acknowledged(file.attributes),
            end,
            cleanup,
        }
    }

    fn prepare_write(
        &self,
        path: &IfsPath,
        len: usize,
        options: IfsWriteOptions,
        tag: u16,
    ) -> Result<(Request, WritePlan), IfsFailure> {
        let stage = IfsStage::Open;
        let level = self.metadata.level;
        let (body_limit, chunk_limit, requests, wire) = options.limits();
        let offset = options.mode.offset();
        let maximum = packets::max_offset(level);
        if path.is_root()
            || len > body_limit
            || offset > maximum
            || len as u64 > maximum - offset
            || len == 0 && matches!(options.mode, IfsWriteMode::UpdateExisting { .. })
        {
            return Err(IfsFailure::input(stage, Error::new(E::InvalidField)));
        }
        let overhead = packets::write_overhead(level);
        let chunk = chunk_limit
            .min(self.metadata.chunk_bytes())
            .min(self.limits.max_frame_bytes().saturating_sub(overhead));
        if len != 0 && chunk == 0
            || self.limits.max_frame_bytes() < packets::minimum_open_reply(level)
        {
            return Err(IfsFailure::input(stage, Error::new(E::InvalidLimit)));
        }
        // With an empty file the operation never divides by or sends a WRITE chunk.
        let chunks = len.div_ceil(chunk.max(1));
        let request = wire::directory::selection(path, self.path_codec(), false)
            .and_then(|encoded| {
                packets::open_write(
                    &encoded,
                    self.metadata.path_ccsid,
                    level,
                    self.limits,
                    options.mode,
                    tag,
                )
            })
            .map_err(|error| IfsFailure::input(stage, error))?;
        let remaining = wire.saturating_sub(packets::CLOSE_WIRE_BYTES);
        // The body and number of requests are already known. Reserve their minimum replies
        // before an OPEN with side effects, while charging actual replies when they arrive.
        let minimum = request.len()
            + packets::minimum_open_reply(level)
            + chunks * (overhead + packets::MINIMUM_WRITE_REPLY)
            + len;
        if chunks > requests || minimum > remaining {
            return Err(IfsFailure::work_limit(stage, Delivery::NotSent));
        }
        Ok((
            request,
            WritePlan {
                offset,
                chunk: chunk.max(1),
                remaining,
                force_to_storage: options.force_to_storage(),
                level,
                limits: self.limits,
            },
        ))
    }
}

struct WritePlan {
    offset: u64,
    chunk: usize,
    remaining: usize,
    force_to_storage: bool,
    level: u16,
    limits: WireLimits,
}

impl WritePlan {
    async fn write_body(
        self,
        operation: &mut FileOperation<'_>,
        handle: &FileHandle,
        data: &[u8],
        remaining: &mut usize,
    ) -> (usize, IfsWriteEnd) {
        let mut acknowledged = 0;
        while acknowledged < data.len() {
            let request_end = data.len().min(acknowledged + self.chunk);
            let chunk = WriteChunk {
                offset: self.offset + acknowledged as u64,
                data: &data[acknowledged..request_end],
                more: request_end < data.len(),
                force_to_storage: self.force_to_storage,
            };
            let size = chunk.data.len();
            match self.write_chunk(operation, handle, chunk, remaining).await {
                Ok(count) => {
                    acknowledged += count;
                    if count != size {
                        return (
                            acknowledged,
                            IfsWriteEnd::Partial {
                                unwritten_in_last_request: size - count,
                            },
                        );
                    }
                }
                Err(failure) => return (acknowledged, IfsWriteEnd::Failed(failure)),
            }
        }
        (acknowledged, IfsWriteEnd::Complete)
    }

    async fn write_chunk(
        &self,
        operation: &mut FileOperation<'_>,
        handle: &FileHandle,
        chunk: WriteChunk<'_>,
        remaining: &mut usize,
    ) -> Result<usize, IfsFailure> {
        let stage = IfsStage::Write;
        let count = chunk.data.len();
        let request = packets::write_request(handle, chunk, self.level, self.limits)
            .map_err(|error| IfsFailure::input(stage, error))?;
        if *remaining < request.len() + packets::MINIMUM_WRITE_REPLY {
            return Err(IfsFailure::work_limit(stage, Delivery::NotSent));
        }
        let deadline = operation.deadline();
        let mut exchange = operation.start(request, stage, remaining).await?;
        let raw = receive(&mut exchange, stage, remaining).await?;
        let reply = packets::parse_write(raw.expose(), exchange.correlation(), self.limits, count)
            .map_err(|error| IfsFailure::invalid(stage, error))?;
        check_deadline(deadline, stage, Delivery::ReplyReceived)?;
        match reply {
            WriteReply::Count(confirmed) => {
                finish(exchange, stage)?;
                Ok(confirmed)
            }
            WriteReply::Status(0) => Err(IfsFailure::terminal(
                stage,
                IfsFailureKind::WriteCountUnconfirmed,
                raw,
            )),
            WriteReply::Status(code) => Err(refusal(exchange, stage, code, raw)?),
        }
    }
}

fn encode_text(text: &str, ccsid: u16, maximum: usize) -> Result<Zeroizing<Vec<u8>>, IfsFailure> {
    let stage = IfsStage::Write;
    let encoding = |error: StrictError| IfsFailure {
        stage,
        kind: IfsFailureKind::TextEncoding(error),
        delivery: Delivery::NotSent,
        response: None,
    };
    let codec = StrictCodec::for_text(u32::from(ccsid)).map_err(encoding)?;
    // Every admitted encoding maps at most one Unicode scalar per input byte,
    // and UTF-8 needs at most four bytes to describe a scalar.
    if text.len() > maximum * 4 {
        return Err(IfsFailure::input(stage, Error::new(E::InvalidLimit)));
    }
    let count = codec.encoded_len(text).map_err(encoding)?;
    if count > maximum {
        return Err(IfsFailure::input(stage, Error::new(E::InvalidLimit)));
    }
    let mut bytes = Zeroizing::new(Vec::new());
    bytes
        .try_reserve_exact(count)
        .map_err(|_| IfsFailure::input(stage, Error::new(E::AllocationFailed)))?;
    bytes.resize(count, 0);
    codec.encode_into(text, &mut bytes).map_err(encoding)?;
    Ok(bytes)
}
