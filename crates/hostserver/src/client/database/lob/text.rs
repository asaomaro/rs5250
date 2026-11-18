//! Stream text through the raw locator checks and the same paid decode operation.
//! The locator's metadata supplies the codec. ACS ConvTableReader/F17/F28 carry incomplete bytes
//! between source reads, so a wire chunk can advance the position without yielding a character.
use super::{
    Chunk, Database, DatabaseFailure, DatabaseFailureCause, DatabaseStage, Deadline,
    DiagnosticReply, Kind, LobLength, LobOffset, LobRange, LobTokenRef, OperationWork, ReadRequest,
    RetainedLedger, RetentionLease, local_failure, locator_unit, size_of,
};
use crate::{
    client::{
        Delivery, Phase,
        config::Deadline as AbsoluteDeadline,
        database::{BusinessCompletion, ConversationState},
    },
    database::{
        cell::{RawBackingKind, RawRegion, RawRegionBuilder},
        format::LocatorKind,
        limits::Resource,
    },
};
use std::fmt;
use ts5250_ebcdic::{
    strict::{StrictCodec, StrictError},
    strict_stream::StrictStreamDecoder,
};

/// One validated text chunk and its corresponding host position and diagnostics.
/// A nonterminal chunk may have no text when its bytes end inside a character.
pub struct LobTextChunk {
    current: LobLength,
    received: Chunk,
    text: RawRegion,
    diagnostics: DiagnosticReply,
    _lease: RetentionLease,
}

impl LobTextChunk {
    /// Borrow complete decoded scalars as UTF-8 from the charged, zeroizing owner.
    pub fn text(&self) -> &str {
        std::str::from_utf8(self.text.expose()).expect("the strict decoder emits only UTF-8")
    }

    /// Inspect the number of source units admitted for this chunk.
    pub const fn source_length(&self) -> LobLength {
        self.received.length
    }

    /// Inspect the source offset after consuming this chunk.
    pub const fn next_position(&self) -> LobOffset {
        self.received.next
    }

    /// Inspect the host's observed current total in its locator unit.
    pub const fn current_length(&self) -> LobLength {
        self.current
    }

    /// The host position reached the current length and the decoder reached a complete state.
    pub const fn end(&self) -> bool {
        self.received.end(self.current)
    }

    /// Borrow the raw read's diagnostics explicitly.
    pub fn diagnostics(&self) -> &DiagnosticReply {
        &self.diagnostics
    }
}

impl fmt::Debug for LobTextChunk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LobTextChunk { redacted }")
    }
}

enum State {
    Active(StrictStreamDecoder),
    End,
    Failed,
}

/// Read one existing CLOB or DBCLOB in order, with no materialization of the entire value.
/// Each wire read rechecks the borrowed locator's parent and generation.
pub struct TextReader<'token> {
    token: LobTokenRef<'token>,
    next: LobOffset,
    state: State,
    _lease: RetentionLease,
}

impl fmt::Debug for TextReader<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TextReader { redacted }")
    }
}

impl Database {
    /// Admit a sequential reader at position zero using the checked locator metadata.
    pub fn text_reader<'token>(
        &mut self,
        token: LobTokenRef<'token>,
        deadline: Deadline,
    ) -> Result<TextReader<'token>, DatabaseFailure> {
        let stage = DatabaseStage::LobTextOpen;
        let phase = Phase::DatabaseExchange;
        if !self.framed.is_open() {
            return Err(local_failure(Kind::Closed, stage, Delivery::NotSent, 0));
        }
        let absolute = deadline.absolute();
        let check_deadline = || {
            absolute.check(phase, Delivery::NotSent).map_err(|error| {
                DatabaseFailure::ready_input(DatabaseFailureCause::Transport(error.kind()), stage)
            })
        };
        check_deadline()?;
        let ledger = &self.ledger;
        let admitted =
            self.registry
                .prepare_lob_operation(token, &mut self.session, |context, work| {
                    if context.kind == LocatorKind::Blob {
                        return Err(Kind::UnsupportedType.into());
                    }
                    let codec = StrictCodec::new(u32::from(context.ccsid)).map_err(text_error)?;
                    let size = size_of::<TextReader<'_>>();
                    work.charge(u64::try_from(size).map_err(|_| Kind::Overflow)?)?;
                    Ok(TextReader {
                        token,
                        next: LobOffset::new(locator_unit(context.kind), 0)?,
                        state: State::Active(StrictStreamDecoder::new(codec)),
                        _lease: ledger.lease(size, 1)?,
                    })
                });
        let reader = match admitted {
            Ok((_, reader)) => reader,
            Err(error) if matches!(error.kind(), Kind::Closed | Kind::Internal) => {
                self.framed.abort();
                return Err(local_failure(error.kind(), stage, Delivery::NotSent, 0));
            }
            Err(error) => return Err(DatabaseFailure::cursor_input(error.kind(), stage)),
        };
        check_deadline()?;
        Ok(reader)
    }
}

impl TextReader<'_> {
    /// Inspect the next source offset and its wire unit.
    pub const fn next_position(&self) -> LobOffset {
        self.next
    }

    /// Read at most one positive bounded source range. Once end is validated, later calls
    /// yield None without a request. The reader stops after a failed decode.
    pub async fn read_next(
        &mut self,
        database: &mut Database,
        count: LobLength,
        deadline: Deadline,
    ) -> Result<Option<LobTextChunk>, DatabaseFailure> {
        let decoder = match &mut self.state {
            State::Active(decoder) => decoder,
            State::End => return Ok(None),
            State::Failed => {
                return Err(DatabaseFailure::cursor_input(
                    Kind::StaleResource,
                    DatabaseStage::LobTextDecode,
                ));
            }
        };
        let range = LobRange::new(self.next, count)
            .map_err(|error| DatabaseFailure::cursor_input(error.kind(), DatabaseStage::LobRead))?;
        let absolute = deadline.absolute();
        let received = database
            .lob_read(
                self.token,
                ReadRequest::Chunk(range),
                deadline,
                |body, lease, ledger, work| {
                    let chunk = body.chunk.expect("validated chunk response");
                    let text = match decode(
                        decoder,
                        chunk.bytes(&body.reply),
                        chunk.end(body.current),
                        absolute,
                        ledger,
                        work,
                    ) {
                        Ok(text) => text,
                        Err(cause) => return Err(decode_failure(cause, body.diagnostics)),
                    };
                    Ok(LobTextChunk {
                        current: body.current,
                        received: chunk,
                        text,
                        diagnostics: body.diagnostics,
                        _lease: lease,
                    })
                },
            )
            .await;
        match received {
            Ok(chunk) => {
                self.next = chunk.next_position();
                if chunk.end() {
                    self.state = State::End;
                }
                Ok(Some(chunk))
            }
            Err(error) => {
                if error.stage() == DatabaseStage::LobTextDecode
                    || error.connection_state() == ConversationState::Closed
                {
                    self.state = State::Failed;
                }
                Err(error)
            }
        }
    }
}

fn decode_failure(cause: DatabaseFailureCause, diagnostics: DiagnosticReply) -> DatabaseFailure {
    let stage = DatabaseStage::LobTextDecode;
    if matches!(
        cause,
        DatabaseFailureCause::Local(Kind::InvalidValue | Kind::MappingError)
    ) {
        DatabaseFailure::ready_reply(cause, stage, diagnostics)
    } else {
        // Raw receipt and typed conversion are separate. An overrun after receipt
        // closes the conversation even though its raw exchange was validated.
        DatabaseFailure::closed(
            cause,
            Phase::DatabaseExchange,
            stage,
            Delivery::ReplyReceived,
            BusinessCompletion::Completed,
            1,
            Some(diagnostics),
        )
    }
}

fn decode(
    decoder: &mut StrictStreamDecoder,
    bytes: &[u8],
    end: bool,
    deadline: AbsoluteDeadline,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> Result<RawRegion, DatabaseFailureCause> {
    let local = DatabaseFailureCause::Local;
    let check_deadline = || {
        deadline
            .check(Phase::DatabaseExchange, Delivery::ReplyReceived)
            .map_err(|error| DatabaseFailureCause::Transport(error.kind()))
    };
    check_deadline()?;
    // The measurement plus decoder validation and emission can each scan three carried bytes.
    let input_work = bytes
        .len()
        .checked_add(3)
        .and_then(|total| total.checked_mul(3))
        .ok_or_else(|| local(Kind::Overflow))?;
    work.charge(u64::try_from(input_work).map_err(|_| local(Kind::Overflow))?)
        .map_err(|error| local(error.kind()))?;
    let length = if end {
        decoder.decoded_len_final(bytes)
    } else {
        decoder.decoded_len(bytes)
    }
    .map_err(|error| local(text_error(error)))?;
    let output_work = u64::try_from(length).map_err(|_| local(Kind::Overflow))?;
    work.charge(output_work)
        .map_err(|error| local(error.kind()))?;
    work.limits()
        .check(Resource::ValueBytes, length)
        .map_err(|error| local(error.kind()))?;
    let mut text = RawRegionBuilder::new(RawBackingKind::Expanded, length, ledger, work)
        .map_err(|error| local(error.kind()))?;
    work.limits()
        .check(Resource::ValueBytes, text.backing_capacity())
        .map_err(|error| local(error.kind()))?;
    let written = decoder
        .decode_into(bytes, text.as_mut_slice())
        .map_err(|error| local(text_error(error)))?;
    if written != length {
        return Err(local(Kind::Internal));
    }
    check_deadline()?;
    Ok(text.finish())
}

fn text_error(error: StrictError) -> Kind {
    match error {
        StrictError::InvalidText => Kind::InvalidValue,
        StrictError::Unmappable => Kind::MappingError,
        StrictError::Unsupported => Kind::UnsupportedCcsid,
        StrictError::Overflow => Kind::Overflow,
        StrictError::OutputTooSmall => Kind::Internal,
    }
}
