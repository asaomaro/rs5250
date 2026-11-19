//! EOF, received bytes, and acknowledged handle release have independent outcomes (spool D3).
use super::*;
use crate::spool::{SpoolAttributes, SpoolDecodeError, SpoolId, SpoolReadOptions};
use ts5250_scs::{ScsDecodeResult, ScsDecoder, model::ScsLimits};
use zeroize::Zeroizing;

/// Confirmed EOF is independent of cleanup and of SCS interpretation.
#[derive(Debug)]
pub enum SpoolTransferEnd {
    Eof,
    Failed(PrintFailure),
}

/// Tracks file-handle close separately from the lifetime of the surrounding Print socket.
#[derive(Debug)]
pub enum SpoolCleanup {
    NotOpened,
    Acknowledged,
    Failed(PrintFailure),
    Unknown(Option<PrintFailure>),
}

pub struct SpoolReadResult {
    body: SecretBytes,
    attributes: Option<SpoolAttributes>,
    end: SpoolTransferEnd,
    cleanup: SpoolCleanup,
}
impl SpoolReadResult {
    /// Borrow only admitted body bytes. Inspect end() to distinguish a prefix from a complete file.
    pub fn body(&self) -> &[u8] {
        self.body.expose()
    }

    pub fn attributes(&self) -> Option<&SpoolAttributes> {
        self.attributes.as_ref()
    }

    pub const fn end(&self) -> &SpoolTransferEnd {
        &self.end
    }

    pub const fn cleanup(&self) -> &SpoolCleanup {
        &self.cleanup
    }

    /// Interpret the complete SCS body under the existing independent decoder's resource policy.
    pub fn decode_scs(
        &self,
        ccsid: Option<u32>,
        limits: ScsLimits,
    ) -> Result<ScsDecodeResult, SpoolDecodeError> {
        if !matches!(self.end, SpoolTransferEnd::Eof) {
            return Err(SpoolDecodeError::TransferIncomplete);
        }
        let attributes = self
            .attributes
            .as_ref()
            .ok_or(SpoolDecodeError::FormatUnavailable)?;
        match attributes.format() {
            None | Some("") => return Err(SpoolDecodeError::FormatUnavailable),
            Some("*SCS") => {}
            Some(_) => return Err(SpoolDecodeError::UnsupportedFormat),
        }
        let encoding = ccsid
            .or_else(|| attributes.job_ccsid())
            .ok_or(SpoolDecodeError::CcsidUnavailable)?;
        let mut decoder =
            ScsDecoder::with_limits(encoding, limits).map_err(SpoolDecodeError::Decoder)?;
        decoder
            .decode_with_status(self.body())
            .map_err(SpoolDecodeError::Decoder)
    }

    fn before_open(failure: PrintFailure) -> Self {
        Self {
            body: SecretBytes::new(Vec::new()),
            attributes: None,
            end: SpoolTransferEnd::Failed(failure),
            cleanup: SpoolCleanup::NotOpened,
        }
    }
}
impl fmt::Debug for SpoolReadResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpoolReadResult")
            .field("bytes", &self.body.len())
            .field("end", &self.end)
            .field("cleanup", &self.cleanup)
            .field("attributes_present", &self.attributes.is_some())
            .finish()
    }
}

impl PrintClient {
    /// Retrieve optional metadata for exactly the supplied qualified spool identity.
    pub async fn retrieve_spool_attributes(
        &mut self,
        id: &SpoolId,
    ) -> Result<SpoolAttributes, PrintFailure> {
        let stage = PrintStage::SpoolAttributes;
        let (deadline, codec, limits) = self.start(stage)?;
        let request = wire::request_spool_attributes(limits, codec, id)
            .map_err(|error| PrintFailure::input(stage, error))?;
        let mut operation = self.lease(deadline, stage)?;
        let reply = operation.exchange(request).await?;
        let result = parse_attributes(reply, codec);
        if matches!(&result, Err(failure) if !failure.is_confirmed_refusal()) {
            return result;
        }
        let finished = operation.finish(stage, Delivery::ReplyReceived);
        result.and_then(|attributes| finished.map(|()| attributes))
    }

    /// Read the exact spool file with one socket lease and independently report its close.
    pub async fn read_spooled_file(
        &mut self,
        id: &SpoolId,
        options: SpoolReadOptions,
    ) -> SpoolReadResult {
        match self.prepare_read(id) {
            Ok((operation, codec, open, attributes)) => {
                operation
                    .collect_spool(codec, open, attributes, options)
                    .await
            }
            Err(failure) => SpoolReadResult::before_open(failure),
        }
    }

    fn prepare_read(
        &mut self,
        id: &SpoolId,
    ) -> Result<(PrintOperation<'_>, StrictCodec, Request, Request), PrintFailure> {
        let stage = PrintStage::SpoolOpen;
        let (deadline, codec, limits) = self.start(stage)?;
        let open = wire::request_spool_open(limits, codec, id)
            .map_err(|error| PrintFailure::input(stage, error))?;
        let attributes = wire::request_spool_attributes(limits, codec, id)
            .map_err(|error| PrintFailure::input(PrintStage::SpoolAttributes, error))?;
        Ok((self.lease(deadline, stage)?, codec, open, attributes))
    }
}

struct TransferProgress {
    remaining: usize,
    attributes: Option<SpoolAttributes>,
    body: Zeroizing<Vec<u8>>,
    options: SpoolReadOptions,
    reply_over_budget: bool,
}

fn parse_attributes(reply: Reply, codec: StrictCodec) -> Result<SpoolAttributes, PrintFailure> {
    required(PrintStage::SpoolAttributes, reply, |reply| {
        let values = reply.attributes()?;
        let unsigned = |id| {
            values
                .integer(id)?
                .map(|value| u32::try_from(value).map_err(|_| Error::new(E::InvalidField)))
                .transpose()
        };
        Ok(SpoolAttributes {
            format: values.text(90, codec)?,
            available_bytes: unsigned(125)?,
            job_ccsid: unsigned(334)?.filter(|&ccsid| ccsid != 0),
            unknown: values.other_attributes(&wire::SPOOL_DETAILS)?,
        })
    })
}

impl PrintOperation<'_> {
    async fn collect_spool(
        mut self,
        codec: StrictCodec,
        open: Request,
        attributes_request: Request,
        options: SpoolReadOptions,
    ) -> SpoolReadResult {
        let mut progress = TransferProgress {
            remaining: options.wire_bytes(),
            attributes: None,
            body: Zeroizing::new(Vec::new()),
            options,
            reply_over_budget: false,
        };
        let mut handle = None;
        let completion = match self
            .open_spool(open, &mut progress.remaining, &mut handle)
            .await
        {
            Ok(()) => {
                self.read_body(
                    attributes_request,
                    codec,
                    handle.as_ref().expect("validated spool handle"),
                    &mut progress,
                )
                .await
            }
            Err(error) => Err(error),
        };
        let end = match completion {
            Ok(()) => SpoolTransferEnd::Eof,
            Err(error) => SpoolTransferEnd::Failed(error),
        };
        let cleanup = match handle {
            Some(handle) => self.close_spool(&handle).await,
            None if matches!(&end, SpoolTransferEnd::Failed(e) if e.delivery() == Delivery::NotSent) => {
                SpoolCleanup::NotOpened
            }
            None => SpoolCleanup::Unknown(None),
        };
        let returned = match cleanup {
            SpoolCleanup::Acknowledged => Some((PrintStage::SpoolClose, Delivery::ReplyReceived)),
            SpoolCleanup::NotOpened => Some((PrintStage::SpoolOpen, Delivery::NotSent)),
            _ => None,
        };
        let invalid_response = matches!(&end, SpoolTransferEnd::Failed(failure)
            if matches!(failure.kind(), PrintFailureKind::InvalidResponse(_)));
        // A verified handle still gets one close after an invalid payload on a correlated envelope.
        if let Some((stage, delivery)) = returned
            && !invalid_response
            && !progress.reply_over_budget
        {
            // A late return to the caller can retire the socket without revoking confirmed EOF.
            let _ = self.finish(stage, delivery);
        }
        SpoolReadResult {
            body: SecretBytes::new(std::mem::take(&mut *progress.body)),
            attributes: progress.attributes,
            end,
            cleanup,
        }
    }

    async fn open_spool(
        &mut self,
        open: Request,
        remaining: &mut usize,
        handle: &mut Option<wire::SpoolHandle>,
    ) -> Result<(), PrintFailure> {
        let stage = PrintStage::SpoolOpen;
        let (reply, within_budget) = self.spool_exchange(open, remaining).await?;
        if reply.code() != 0 {
            return Err(checked_refusal(stage, reply));
        }
        *handle = match wire::SpoolHandle::from_reply(&reply) {
            Ok(handle) => Some(handle),
            Err(error) => return Err(kind_error(stage, error, reply)),
        };
        // A budget failure on a valid open still owns a handle that must be closed on this socket.
        ensure_budget(stage, reply, within_budget)?;
        self.check_deadline(stage, Delivery::ReplyReceived)
    }

    async fn read_body(
        &mut self,
        attrs: Request,
        codec: StrictCodec,
        handle: &wire::SpoolHandle,
        progress: &mut TransferProgress,
    ) -> Result<(), PrintFailure> {
        let options = progress.options;
        let (reply, within_budget) = self.spool_exchange(attrs, &mut progress.remaining).await?;
        let stage = PrintStage::SpoolAttributes;
        let reply = self.require_known_read_code(stage, reply)?;
        progress.reply_over_budget = !within_budget;
        progress.attributes = Some(parse_attributes(
            ensure_budget(stage, reply, within_budget)?,
            codec,
        )?);
        self.check_deadline(stage, Delivery::ReplyReceived)?;

        let stage = PrintStage::SpoolRead;
        let frame_data_cap = wire::max_spool_read_bytes(self.ready.limits)
            .map_err(|error| PrintFailure::input(stage, error))?;
        let chunk = options.chunk().min(frame_data_cap);
        for _ in 0..options.requests() {
            let available = options.bytes() - progress.body.len();
            let amount = chunk.min(available.max(1));
            let request = wire::request_spool_read(self.ready.limits, handle, amount)
                .map_err(|error| PrintFailure::input(stage, error))?;
            let (reply, within_budget) = self
                .spool_exchange(request, &mut progress.remaining)
                .await?;
            let reply = self.require_known_read_code(stage, reply)?;
            progress.reply_over_budget = !within_budget;
            let reply = ensure_budget(stage, reply, within_budget)?;
            if reply.code() == 19 {
                let parsed = reply.require_code_points(&[]);
                if let Err(error) = parsed {
                    return Err(kind_error(stage, error, reply));
                }
                return self.check_deadline(stage, Delivery::ReplyReceived);
            }
            if !matches!(reply.code(), 0 | 18) {
                return Err(checked_refusal(stage, reply));
            }
            let parsed = (|| {
                reply.require_code_points(&[wire::CP_DATA])?;
                let data = reply
                    .code_point(wire::CP_DATA)
                    .ok_or_else(|| Error::new(E::MissingParameter))?;
                if data.is_empty() || data.len() > amount {
                    return Err(Error::new(E::InvalidLength));
                }
                Ok(data)
            })();
            let data = match parsed {
                Ok(data) => data,
                Err(error) => return Err(kind_error(stage, error, reply)),
            };
            if data.len() > available {
                return Err(PrintFailure::terminal(
                    stage,
                    PrintFailureKind::WorkLimit,
                    reply,
                ));
            }
            self.check_deadline(stage, Delivery::ReplyReceived)?;
            if let Err(error) = append_body(&mut progress.body, data, options.bytes()) {
                return Err(kind_error(stage, error, reply));
            }
            self.check_deadline(stage, Delivery::ReplyReceived)?;
        }
        Err(PrintFailure::work(stage, Delivery::ReplyReceived))
    }

    async fn spool_exchange(
        &mut self,
        request: Request,
        remaining: &mut usize,
    ) -> Result<(Reply, bool), PrintFailure> {
        let stage = request.stage();
        self.check_deadline(stage, Delivery::NotSent)?;
        *remaining = remaining
            .checked_sub(request.frame_len())
            .ok_or_else(|| PrintFailure::work(stage, Delivery::NotSent))?;
        let reply = self.exchange(request).await?;
        let within_budget = match remaining.checked_sub(reply.frame_len()) {
            Some(available) => {
                *remaining = available;
                true
            }
            None => {
                *remaining = 0;
                false
            }
        };
        Ok((reply, within_budget))
    }

    fn require_known_read_code(
        &mut self,
        stage: PrintStage,
        reply: Reply,
    ) -> Result<Reply, PrintFailure> {
        // Codes outside the ACS terminal table cannot authorize reusing the conversation.
        if reply.code() > 33 {
            self.ready.framed.abort();
            return Err(unexpected_return_code(stage, reply));
        }
        Ok(reply)
    }

    async fn close_spool(&mut self, handle: &wire::SpoolHandle) -> SpoolCleanup {
        let stage = PrintStage::SpoolClose;
        if !self.ready.framed.is_open() {
            return SpoolCleanup::Unknown(None);
        }
        if let Err(error) = self.check_deadline(stage, Delivery::NotSent) {
            return SpoolCleanup::Unknown(Some(error));
        }
        let request = match wire::request_spool_close(self.ready.limits, handle) {
            Ok(request) => request,
            Err(error) => return SpoolCleanup::Unknown(Some(PrintFailure::input(stage, error))),
        };
        let reply = match self.exchange(request).await {
            Ok(reply) => reply,
            Err(error) => return SpoolCleanup::Unknown(Some(error)),
        };
        match reply.code() {
            0 => match reply.require_code_points(&[]) {
                Ok(()) => SpoolCleanup::Acknowledged,
                Err(error) => SpoolCleanup::Unknown(Some(kind_error(stage, error, reply))),
            },
            _ => {
                let failure = checked_refusal(stage, reply);
                if failure.is_confirmed_refusal() {
                    SpoolCleanup::Failed(failure)
                } else {
                    SpoolCleanup::Unknown(Some(failure))
                }
            }
        }
    }
}

fn ensure_budget(
    stage: PrintStage,
    reply: Reply,
    within_budget: bool,
) -> Result<Reply, PrintFailure> {
    if within_budget {
        Ok(reply)
    } else {
        Err(PrintFailure::terminal(
            stage,
            PrintFailureKind::WorkLimit,
            reply,
        ))
    }
}

/// Move the prefix to its next admitted allocation before erasing the previous allocation.
fn append_body(body: &mut Zeroizing<Vec<u8>>, data: &[u8], limit: usize) -> Result<(), Error> {
    let size = body.len() + data.len();
    if size > body.capacity() {
        let capacity = size.next_power_of_two().min(limit);
        let mut grown = Zeroizing::new(Vec::new());
        grown
            .try_reserve_exact(capacity)
            .map_err(|_| Error::new(E::AllocationFailed))?;
        grown.extend_from_slice(body);
        *body = grown;
    }
    body.extend_from_slice(data);
    Ok(())
}
