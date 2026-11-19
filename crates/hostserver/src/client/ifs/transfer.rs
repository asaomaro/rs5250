//! A file operation owns the conversation until its remote handle is settled (IFS D3).
use super::*;
use crate::{
    client::connection::Exchange,
    error::ErrorKind as E,
    ifs::{
        IfsOpenAttributes, IfsPath, IfsReadLimit, IfsReadOptions, IfsText, IfsTextError,
        IfsTextOptions,
        wire::{
            Request,
            directory::{self, ContentReply},
            transfer::{self as packets, FileHandle, OpenFile, OpenReply, ReadReply},
        },
    },
    secret::extend_zeroizing,
};
use zeroize::Zeroizing;

const TERMINAL_BYTES: usize = 24;

#[derive(Debug)]
pub enum IfsReadEnd {
    Eof,
    RangeComplete,
    Limit(IfsReadLimit),
    Failed(IfsFailure),
}

#[derive(Debug)]
pub enum IfsFileCleanup {
    NotOpened,
    Acknowledged,
    Refused(IfsFailure),
    Unknown(Option<IfsFailure>),
}

/// The validated byte prefix and both outcomes remain available after a partial failure.
#[derive(Debug)]
pub struct IfsReadResult {
    body: SecretBytes,
    opened: Option<IfsOpenAttributes>,
    end: IfsReadEnd,
    cleanup: IfsFileCleanup,
}
impl IfsReadResult {
    pub const fn body(&self) -> &SecretBytes {
        &self.body
    }

    pub const fn open_attributes(&self) -> Option<IfsOpenAttributes> {
        self.opened
    }

    pub const fn end(&self) -> &IfsReadEnd {
        &self.end
    }

    pub const fn cleanup(&self) -> &IfsFileCleanup {
        &self.cleanup
    }

    fn open_failed(failure: IfsFailure) -> Self {
        let cleanup = if failure.delivery() == Delivery::NotSent
            || matches!(failure.kind(), IfsFailureKind::HostRefused { .. })
        {
            IfsFileCleanup::NotOpened
        } else {
            IfsFileCleanup::Unknown(None)
        };
        Self {
            body: SecretBytes::new(Vec::new()),
            opened: None,
            end: IfsReadEnd::Failed(failure),
            cleanup,
        }
    }
}

/// A received tag is independent of the caller's selected decoding CCSID.
#[derive(Debug)]
pub enum IfsContentTag {
    Present(u16),
    Missing,
    Unavailable(IfsFailure),
}

/// Text or its fixed failure class, alongside the original file outcome.
#[derive(Debug)]
pub struct IfsTextResult {
    file: IfsReadResult,
    tag: Option<IfsContentTag>,
    text: Result<IfsText, IfsTextError>,
}
impl IfsTextResult {
    pub const fn file(&self) -> &IfsReadResult {
        &self.file
    }

    pub const fn tag(&self) -> Option<&IfsContentTag> {
        self.tag.as_ref()
    }

    pub fn text(&self) -> Result<&IfsText, IfsTextError> {
        self.text.as_ref().map_err(|error| *error)
    }

    fn open_failed(failure: IfsFailure) -> Self {
        Self {
            file: IfsReadResult::open_failed(failure),
            tag: None,
            text: Err(IfsTextError::Incomplete),
        }
    }
}

impl IfsClient {
    /// Open an existing file read-only and return its admitted bytes and handle cleanup separately.
    pub async fn read_file(&mut self, path: &IfsPath, options: IfsReadOptions) -> IfsReadResult {
        self.read_transfer(path, options, None).await.file
    }

    /// Read a whole encoded stream and resolve its content tag on the same open handle.
    pub async fn read_text_file(
        &mut self,
        path: &IfsPath,
        options: IfsTextOptions,
    ) -> IfsTextResult {
        self.read_transfer(path, options.read, Some(options)).await
    }

    async fn read_transfer(
        &mut self,
        path: &IfsPath,
        options: IfsReadOptions,
        convert: Option<IfsTextOptions>,
    ) -> IfsTextResult {
        let deadline = Deadline::after(self.metadata.operation_timeout);
        let (request, chunk) = match self.prepare_read(path, options) {
            Ok(value) => value,
            Err(failure) => return IfsTextResult::open_failed(failure),
        };
        // Reserve the final handle cleanup before any request leaves the client.
        let mut remaining = options.wire_bytes.saturating_sub(packets::CLOSE_WIRE_BYTES);
        if remaining < request.len() + TERMINAL_BYTES {
            return IfsTextResult::open_failed(IfsFailure::work_limit(
                IfsStage::Open,
                Delivery::NotSent,
            ));
        }
        let mut operation = match FileOperation::lease(self, deadline) {
            Ok(operation) => operation,
            Err(failure) => return IfsTextResult::open_failed(failure),
        };
        let file = match operation.open_file(request, &mut remaining).await {
            Ok(file) => file,
            Err(failure) => {
                operation.release();
                return IfsTextResult::open_failed(failure);
            }
        };
        let mut body = Zeroizing::new(Vec::new());
        let (end, tag) = operation
            .read_body(
                &file.handle,
                options,
                chunk,
                convert.is_some(),
                &mut remaining,
                &mut body,
            )
            .await;
        let cleanup = operation.close_file(&file.handle).await;
        // Keep the socket leased through the final typed result. An acknowledged CLOSE
        // and the received body remain useful if the same deadline expires in conversion (IFS D1).
        let text = match (convert, &end) {
            (Some(options), IfsReadEnd::Eof) => checked_text(deadline, || {
                let ccsid = options.explicit_ccsid.map_or_else(
                    || match tag.as_ref() {
                        Some(IfsContentTag::Present(ccsid)) => Ok(*ccsid),
                        Some(IfsContentTag::Missing) => Err(IfsTextError::MissingTag),
                        _ => Err(IfsTextError::TagUnavailable),
                    },
                    Ok,
                )?;
                IfsText::decode(ccsid, &body, options)
            }),
            _ => Err(IfsTextError::Incomplete),
        };
        if matches!(cleanup, IfsFileCleanup::Acknowledged) {
            operation.release();
        }
        IfsTextResult {
            file: IfsReadResult {
                body: SecretBytes::new(std::mem::take(&mut *body)),
                opened: Some(file.attributes),
                end,
                cleanup,
            },
            tag,
            text,
        }
    }

    fn prepare_read(
        &self,
        path: &IfsPath,
        options: IfsReadOptions,
    ) -> Result<(Request, usize), IfsFailure> {
        let limit = packets::max_offset(self.metadata.level);
        let chunk = options.chunk_bytes.min(self.metadata.chunk_bytes()).min(
            self.limits
                .max_frame_bytes()
                .saturating_sub(packets::DATA_FRAME_OVERHEAD),
        );
        if path.is_root()
            || options.offset > limit
            || options
                .length
                .is_some_and(|length| length as u64 > limit - options.offset)
        {
            return Err(IfsFailure::input(
                IfsStage::Open,
                Error::new(E::InvalidField),
            ));
        }
        if chunk == 0 {
            return Err(IfsFailure::input(
                IfsStage::Open,
                Error::new(E::InvalidLimit),
            ));
        }
        let encoded = wire::directory::selection(path, self.path_codec(), false)
            .and_then(|path| {
                packets::open_read(
                    &path,
                    self.metadata.path_ccsid,
                    self.metadata.level,
                    self.limits,
                )
            })
            .map_err(|error| IfsFailure::input(IfsStage::Open, error))?;
        Ok((encoded, chunk))
    }
}

pub(super) struct FileOperation<'a> {
    owner: &'a mut Option<FramedConnection>,
    framed: FramedConnection,
    limits: WireLimits,
    level: u16,
    deadline: Deadline,
}
impl<'a> FileOperation<'a> {
    /// An incomplete future owns the socket and drops it without sending a new request.
    pub(super) fn lease(client: &'a mut IfsClient, deadline: Deadline) -> Result<Self, IfsFailure> {
        let framed = client.framed.take().ok_or_else(|| {
            IfsFailure::transport(
                IfsStage::Open,
                ClientError::new(ClientErrorKind::Closed, PHASE, Delivery::NotSent),
            )
        })?;
        Ok(Self {
            owner: &mut client.framed,
            framed,
            limits: client.limits,
            level: client.metadata.level,
            deadline,
        })
    }

    pub(super) const fn deadline(&self) -> Deadline {
        self.deadline
    }

    pub(super) fn release(self) {
        if self.framed.is_open() && self.deadline.check(PHASE, Delivery::ReplyReceived).is_ok() {
            *self.owner = Some(self.framed);
        }
    }

    pub(super) async fn start(
        &mut self,
        request: Request,
        stage: IfsStage,
        remaining: &mut usize,
    ) -> Result<Exchange<'_>, IfsFailure> {
        let size = request.len();
        if *remaining < size + TERMINAL_BYTES {
            return Err(IfsFailure::work_limit(stage, Delivery::NotSent));
        }
        let exchange = self
            .framed
            .begin_exchange(
                |correlation| Ok(request.bind(correlation)),
                self.deadline,
                PHASE,
            )
            .await
            .map_err(|error| IfsFailure::transport(stage, error))?;
        *remaining -= size;
        Ok(exchange)
    }

    pub(super) async fn open_file(
        &mut self,
        request: Request,
        remaining: &mut usize,
    ) -> Result<OpenFile, IfsFailure> {
        let stage = IfsStage::Open;
        let (limits, level, deadline) = (self.limits, self.level, self.deadline);
        let mut exchange = self.start(request, stage, remaining).await?;
        let raw = receive(&mut exchange, stage, remaining).await?;
        let reply = packets::parse_open(raw.expose(), exchange.correlation(), limits, level)
            .map_err(|error| IfsFailure::invalid(stage, error))?;
        check_deadline(deadline, stage, Delivery::ReplyReceived)?;
        match reply {
            OpenReply::Opened(file) => {
                finish(exchange, stage)?;
                Ok(file)
            }
            OpenReply::Rejected(code) => Err(refusal(exchange, stage, code, raw)?),
        }
    }

    async fn read_body(
        &mut self,
        handle: &FileHandle,
        options: IfsReadOptions,
        chunk: usize,
        want_tag: bool,
        remaining: &mut usize,
        body: &mut Zeroizing<Vec<u8>>,
    ) -> (IfsReadEnd, Option<IfsContentTag>) {
        let mut tag = None;
        if want_tag {
            match self.content_tag(handle, remaining).await {
                Ok(value) => tag = Some(value),
                Err(failure) if self.framed.is_open() => {
                    tag = Some(IfsContentTag::Unavailable(failure));
                }
                Err(failure) => return (IfsReadEnd::Failed(failure), None),
            }
        }
        let end = self
            .read_range(handle, options, chunk, remaining, body)
            .await;
        (end, tag)
    }

    async fn content_tag(
        &mut self,
        handle: &FileHandle,
        remaining: &mut usize,
    ) -> Result<IfsContentTag, IfsFailure> {
        let stage = IfsStage::ContentAttributes;
        let (limits, level, deadline) = (self.limits, self.level, self.deadline);
        let request = directory::content_request(handle, limits)
            .map_err(|error| IfsFailure::input(stage, error))?;
        let mut exchange = self.start(request, stage, remaining).await?;
        let raw = receive(&mut exchange, stage, remaining).await?;
        let reply = directory::content_reply(raw.expose(), exchange.correlation(), limits, level)
            .map_err(|error| IfsFailure::invalid(stage, error))?;
        check_deadline(deadline, stage, Delivery::ReplyReceived)?;
        let tag = match reply {
            ContentReply::Tag(Some(ccsid)) => IfsContentTag::Present(ccsid),
            ContentReply::Tag(None) | ContentReply::Status(0 | 18) => IfsContentTag::Missing,
            ContentReply::Status(code) => return Err(refusal(exchange, stage, code, raw)?),
        };
        finish(exchange, stage)?;
        Ok(tag)
    }

    async fn read_range(
        &mut self,
        handle: &FileHandle,
        options: IfsReadOptions,
        chunk: usize,
        remaining: &mut usize,
        body: &mut Zeroizing<Vec<u8>>,
    ) -> IfsReadEnd {
        let target = options.length.unwrap_or(options.body_bytes);
        for sent in 0..=options.requests {
            if body.len() == target {
                return if options.length.is_some() {
                    IfsReadEnd::RangeComplete
                } else {
                    IfsReadEnd::Limit(IfsReadLimit::BodyBytes)
                };
            }
            if sent == options.requests {
                return IfsReadEnd::Limit(IfsReadLimit::Requests);
            }
            let offset = options.offset + body.len() as u64;
            let room = packets::max_offset(self.level) - offset;
            let wanted = chunk.min(target - body.len());
            let count = wanted.min(usize::try_from(room).unwrap_or(usize::MAX));
            if count == 0 {
                return IfsReadEnd::Limit(IfsReadLimit::Offset);
            }
            let request =
                match packets::read_request(handle, offset, count, self.level, self.limits) {
                    Ok(request) => request,
                    Err(error) => {
                        return IfsReadEnd::Failed(IfsFailure::input(IfsStage::Read, error));
                    }
                };
            match self
                .read_chunk(request, count, target, remaining, body)
                .await
            {
                Ok(true) => return IfsReadEnd::Eof,
                Ok(false) => {}
                Err(failure) => return IfsReadEnd::Failed(failure),
            }
        }
        unreachable!("the last iteration reports the request ceiling")
    }

    async fn read_chunk(
        &mut self,
        request: Request,
        count: usize,
        target: usize,
        remaining: &mut usize,
        body: &mut Zeroizing<Vec<u8>>,
    ) -> Result<bool, IfsFailure> {
        let stage = IfsStage::Read;
        let (limits, deadline) = (self.limits, self.deadline);
        let mut exchange = self.start(request, stage, remaining).await?;
        let initial = body.len();
        let cap = initial + count;
        let mut eof = false;
        loop {
            let raw = receive(&mut exchange, stage, remaining).await?;
            let reply = packets::parse_read(raw.expose(), exchange.correlation(), limits)
                .map_err(|error| IfsFailure::invalid(stage, error))?;
            check_deadline(deadline, stage, Delivery::ReplyReceived)?;
            match reply {
                ReadReply::Data { bytes, more } => {
                    if eof || bytes.len() > cap - body.len() {
                        return Err(IfsFailure::invalid(stage, Error::new(E::UnexpectedReply)));
                    }
                    extend_zeroizing(body, bytes, target)
                        .map_err(|error| IfsFailure::invalid(stage, error))?;
                    eof = bytes.is_empty();
                    if !more {
                        break;
                    }
                }
                ReadReply::Status(0) if eof || body.len() != initial => break,
                ReadReply::Status(22) => {
                    eof = true;
                    break;
                }
                ReadReply::Status(0) => {
                    return Err(IfsFailure::invalid(stage, Error::new(E::UnexpectedReply)));
                }
                ReadReply::Status(code) => return Err(refusal(exchange, stage, code, raw)?),
            }
        }
        finish(exchange, stage)?;
        Ok(eof)
    }

    pub(super) async fn close_file(&mut self, handle: &FileHandle) -> IfsFileCleanup {
        if !self.framed.is_open() {
            return IfsFileCleanup::Unknown(None);
        }
        match self.close_handle(handle).await {
            Ok(()) => IfsFileCleanup::Acknowledged,
            Err(failure) if matches!(failure.kind(), IfsFailureKind::HostRefused { .. }) => {
                IfsFileCleanup::Refused(failure)
            }
            Err(failure) => IfsFileCleanup::Unknown(Some(failure)),
        }
    }

    async fn close_handle(&mut self, handle: &FileHandle) -> Result<(), IfsFailure> {
        let stage = IfsStage::Close;
        let (limits, deadline) = (self.limits, self.deadline);
        let request = packets::close_request(handle, limits)
            .map_err(|error| IfsFailure::input(stage, error))?;
        let mut remaining = packets::CLOSE_WIRE_BYTES;
        let mut exchange = self.start(request, stage, &mut remaining).await?;
        let raw = receive(&mut exchange, stage, &mut remaining).await?;
        let code = packets::parse_close(raw.expose(), exchange.correlation(), limits)
            .map_err(|error| IfsFailure::invalid(stage, error))?;
        check_deadline(deadline, stage, Delivery::ReplyReceived)?;
        if code != 0 {
            return Err(refusal(exchange, stage, code, raw)?);
        }
        finish(exchange, stage)
    }
}

/// The synchronous codec cannot yield to Tokio; both sides of the call share the file deadline.
fn checked_text(
    deadline: Deadline,
    decode: impl FnOnce() -> Result<IfsText, IfsTextError>,
) -> Result<IfsText, IfsTextError> {
    let check = || {
        deadline
            .check(PHASE, Delivery::ReplyReceived)
            .map_err(|_| IfsTextError::Timeout)
    };
    check()?;
    let text = decode();
    check()?;
    text
}

pub(super) async fn receive(
    exchange: &mut Exchange<'_>,
    stage: IfsStage,
    remaining: &mut usize,
) -> Result<SecretBytes, IfsFailure> {
    let body = exchange
        .next_bounded_frame(*remaining)
        .await
        .map_err(|error| IfsFailure::transport(stage, error))?;
    *remaining -= body.len();
    Ok(body)
}

pub(super) fn check_deadline(
    deadline: Deadline,
    stage: IfsStage,
    delivery: Delivery,
) -> Result<(), IfsFailure> {
    deadline
        .check(PHASE, delivery)
        .map_err(|error| IfsFailure::transport(stage, error))
}

pub(super) fn finish(exchange: Exchange<'_>, stage: IfsStage) -> Result<(), IfsFailure> {
    exchange
        .finish()
        .map_err(|error| IfsFailure::transport(stage, error))
}

pub(super) fn refusal(
    exchange: Exchange<'_>,
    stage: IfsStage,
    return_code: u16,
    raw: SecretBytes,
) -> Result<IfsFailure, IfsFailure> {
    let kind = if wire::known_refusal(return_code) {
        if stage != IfsStage::Close && wire::usable_after_refusal(return_code) {
            finish(exchange, stage)?;
        }
        IfsFailureKind::HostRefused { return_code }
    } else {
        IfsFailureKind::UnexpectedReturnCode { return_code }
    };
    Ok(IfsFailure::terminal(stage, kind, raw))
}

#[cfg(test)]
mod deadline_tests {
    use super::*;

    #[tokio::test]
    async fn text_conversion_rejects_expiry_before_or_during_synchronous_work() {
        let expired = Deadline::after(Duration::ZERO);
        let unstarted = checked_text(expired, || panic!("conversion started after its deadline"));
        assert_eq!(unstarted.unwrap_err(), IfsTextError::Timeout);

        let deadline = Deadline::after(Duration::from_secs(1));
        let did_decode = std::cell::Cell::new(false);
        let result = checked_text(deadline, || {
            did_decode.set(true);
            let text = IfsText::decode(1208, b"confirmed bytes", IfsTextOptions::default());
            let time_left = deadline
                .instant()
                .saturating_duration_since(tokio::time::Instant::now());
            std::thread::sleep(time_left + Duration::from_millis(1));
            text
        });
        assert!(did_decode.get());
        assert_eq!(result.unwrap_err(), IfsTextError::Timeout);
    }
}
