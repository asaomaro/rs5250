//! One authenticated Print socket owns negotiation and all later NetPrint operations.
use super::{
    ClientError, Connection, Delivery, Phase, config::Deadline, connection::FramedConnection,
};
pub use crate::spool::print_wire::PrintStage;
use crate::{
    error::{Error, ErrorKind as E},
    limits::WireLimits,
    program::wire::Nlv,
    secret::SecretBytes,
    spool::print_wire::{self as wire, Reply, Request},
};
use std::{fmt, time::Duration};
use ts5250_ebcdic::strict::StrictCodec;

const PHASE: Phase = Phase::Exchange;
const CPF_DIAGNOSTIC: u16 = 9;

/// Lower-level exchange policy. One absolute duration applies to every complete Print operation.
#[derive(Clone, Copy, Debug)]
pub struct PrintOptions {
    timeout: Duration,
    nlv: Nlv,
}
impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            nlv: Nlv::default(),
        }
    }
}
impl PrintOptions {
    /// Admit the same nonzero and at-most-one-day duration domain used by Command.
    pub fn with_timeout(mut self, timeout: Duration) -> Result<Self, Error> {
        if timeout.is_zero() || timeout > Duration::from_secs(86400) {
            return Err(Error::new(E::InvalidLimit));
        }
        self.timeout = timeout;
        Ok(self)
    }

    pub fn with_nlv(mut self, nlv: Nlv) -> Self {
        self.nlv = nlv;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintLanguage {
    Selected(Nlv),
    Unavailable,
}

/// Negotiation preserves the service encoding independently of the spool's job encoding.
#[derive(Clone, Copy, Debug)]
pub struct PrintMetadata {
    ccsid: u32,
    language: PrintLanguage,
    operation_timeout: Duration,
    frame_cap: usize,
}
impl PrintMetadata {
    pub const fn ccsid(self) -> u32 {
        self.ccsid
    }

    pub const fn language(self) -> PrintLanguage {
        self.language
    }

    pub const fn operation_timeout(self) -> Duration {
        self.operation_timeout
    }

    pub const fn frame_cap(self) -> usize {
        self.frame_cap
    }
}

/// Fixed failure classification. Malformed or ambiguous envelopes cannot declare host completion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintFailureKind {
    Input(Error),
    Conversation(ClientError),
    InvalidResponse(Error),
    HostRefused { return_code: u16 },
    UnexpectedReturnCode { return_code: u16 },
    WorkLimit,
}

pub struct PrintFailure {
    stage: PrintStage,
    kind: PrintFailureKind,
    delivery: Delivery,
    response: Option<SecretBytes>,
}
impl PrintFailure {
    pub const fn stage(&self) -> PrintStage {
        self.stage
    }

    pub const fn kind(&self) -> PrintFailureKind {
        self.kind
    }

    pub const fn delivery(&self) -> Delivery {
        self.delivery
    }

    /// Borrow a terminal frame for explicit diagnostics, independently of its higher typed outcome.
    pub fn expose_response(&self) -> Option<&[u8]> {
        self.response.as_ref().map(SecretBytes::expose)
    }

    fn is_confirmed_refusal(&self) -> bool {
        matches!(self.kind, PrintFailureKind::HostRefused { .. })
    }

    fn input(stage: PrintStage, error: Error) -> Self {
        Self {
            stage,
            kind: PrintFailureKind::Input(error),
            delivery: Delivery::NotSent,
            response: None,
        }
    }

    fn conversation(stage: PrintStage, error: ClientError) -> Self {
        Self {
            stage,
            kind: PrintFailureKind::Conversation(error),
            delivery: error.delivery(),
            response: None,
        }
    }

    fn envelope(stage: PrintStage, error: Error) -> Self {
        Self {
            stage,
            kind: PrintFailureKind::InvalidResponse(error),
            delivery: Delivery::PossiblySent,
            response: None,
        }
    }

    fn work(stage: PrintStage, delivery: Delivery) -> Self {
        Self {
            stage,
            kind: PrintFailureKind::WorkLimit,
            delivery,
            response: None,
        }
    }

    fn terminal(stage: PrintStage, kind: PrintFailureKind, reply: Reply) -> Self {
        Self {
            stage,
            kind,
            delivery: Delivery::ReplyReceived,
            response: Some(reply.into_raw()),
        }
    }
}
impl fmt::Debug for PrintFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrintFailure")
            .field("stage", &self.stage)
            .field("kind", &self.kind)
            .field("delivery", &self.delivery)
            .finish_non_exhaustive()
    }
}
impl fmt::Display for PrintFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl std::error::Error for PrintFailure {}

struct ReadyPrint {
    framed: FramedConnection,
    close_timeout: Duration,
    metadata: PrintMetadata,
    limits: WireLimits,
}

/// Ownership is available only after the three NetPrint attribute exchanges succeed.
pub struct PrintClient {
    ready: Option<ReadyPrint>,
}
impl fmt::Debug for PrintClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PrintClient { redacted }")
    }
}
impl PrintClient {
    /// Consume the selected Print service before exchanging CCSID, language and server details.
    pub async fn open(connection: Connection, options: PrintOptions) -> Result<Self, PrintFailure> {
        let crate::client::connection::PrintParts {
            mut framed,
            limits,
            close_timeout,
        } = connection
            .into_print_parts(PHASE)
            .map_err(|error| PrintFailure::conversation(PrintStage::Ccsid, error))?;
        let deadline = Deadline::after(options.timeout);
        let prepared = wire::request_ccsid(limits)
            .map_err(|error| PrintFailure::input(PrintStage::Ccsid, error))?;
        let reply = exchange(&mut framed, prepared, limits, deadline).await?;
        let (ccsid, codec) = required(PrintStage::Ccsid, reply, |reply| {
            let number = reply
                .attributes()?
                .integer(wire::HOST_CCSID)?
                .ok_or_else(|| Error::new(E::MissingParameter))?;
            let ccsid = u32::try_from(number).map_err(|_| Error::new(E::UnsupportedLevel))?;
            Ok((ccsid, print_codec(ccsid)?))
        })?;

        let language = std::str::from_utf8(options.nlv.expose()).expect("validated locale digits");
        let prepared = wire::request_language(limits, codec, language)
            .map_err(|error| PrintFailure::input(PrintStage::Language, error))?;
        let reply = exchange(&mut framed, prepared, limits, deadline).await?;
        let language = if reply.code() == 28 {
            // The ACS server negotiation explicitly permits unavailable NLV.
            if let Err(error) = validate_diagnostic(&reply) {
                return Err(kind_error(PrintStage::Language, error, reply));
            }
            PrintLanguage::Unavailable
        } else {
            required(PrintStage::Language, reply, |reply| {
                let text = reply
                    .attributes()?
                    .text(wire::NLV, codec)?
                    .ok_or_else(|| Error::new(E::MissingParameter))?;
                let digits: [u8; 4] = trimmed_text(&text)?
                    .as_bytes()
                    .try_into()
                    .map_err(|_| Error::new(E::InvalidField))?;
                Nlv::new(digits)
                    .map(PrintLanguage::Selected)
                    .map_err(|_| Error::new(E::InvalidField))
            })?
        };

        let prepared = wire::request_details(limits)
            .map_err(|error| PrintFailure::input(PrintStage::ServerDetails, error))?;
        let reply = exchange(&mut framed, prepared, limits, deadline).await?;
        required(PrintStage::ServerDetails, reply, |reply| {
            let attrs = reply.attributes()?;
            for id in wire::SERVER_DETAILS {
                let value = attrs
                    .text(id, codec)?
                    .ok_or_else(|| Error::new(E::MissingParameter))?;
                if trimmed_text(&value)?.is_empty() {
                    return Err(Error::new(E::InvalidField));
                }
            }
            Ok(())
        })?;
        deadline
            .check(PHASE, Delivery::ReplyReceived)
            .map_err(|error| PrintFailure::conversation(PrintStage::ServerDetails, error))?;
        Ok(Self {
            ready: Some(ReadyPrint {
                framed,
                close_timeout,
                limits,
                metadata: PrintMetadata {
                    ccsid,
                    language,
                    operation_timeout: options.timeout,
                    frame_cap: limits.max_frame_bytes(),
                },
            }),
        })
    }

    /// Observe negotiated facts only while this owner can still issue requests.
    pub fn metadata(&self) -> Option<PrintMetadata> {
        self.ready
            .as_ref()
            .filter(|r| r.framed.is_open())
            .map(|r| r.metadata)
    }

    pub fn is_closed(&self) -> bool {
        self.metadata().is_none()
    }

    /// Close locally without inventing an EndJob acknowledgment for Print.
    pub async fn close(mut self) -> Result<(), ClientError> {
        let mut ready = self.ready.take().ok_or_else(|| {
            ClientError::new(
                super::ClientErrorKind::Closed,
                Phase::Close,
                Delivery::NotSent,
            )
        })?;
        ready
            .framed
            .close(None, Deadline::after(ready.close_timeout))
            .await
    }
}

struct PrintOperation<'a> {
    owner: &'a mut Option<ReadyPrint>,
    ready: ReadyPrint,
    deadline: Deadline,
}
impl PrintClient {
    fn start(
        &self,
        stage: PrintStage,
    ) -> Result<(Deadline, StrictCodec, WireLimits), PrintFailure> {
        let ready = self
            .ready
            .as_ref()
            .filter(|ready| ready.framed.is_open())
            .ok_or_else(|| PrintFailure::conversation(stage, closed_error()))?;
        let deadline = Deadline::after(ready.metadata.operation_timeout);
        let codec =
            print_codec(ready.metadata.ccsid).map_err(|error| PrintFailure::input(stage, error))?;
        Ok((deadline, codec, ready.limits))
    }

    fn lease(
        &mut self,
        deadline: Deadline,
        stage: PrintStage,
    ) -> Result<PrintOperation<'_>, PrintFailure> {
        if let Err(error) = deadline.check(PHASE, Delivery::NotSent) {
            self.ready.take();
            return Err(PrintFailure::conversation(stage, error));
        }
        let ready = self
            .ready
            .take()
            .ok_or_else(|| PrintFailure::conversation(stage, closed_error()))?;
        Ok(PrintOperation {
            owner: &mut self.ready,
            ready,
            deadline,
        })
    }
}
impl PrintOperation<'_> {
    async fn exchange(&mut self, request: Request) -> Result<Reply, PrintFailure> {
        exchange(
            &mut self.ready.framed,
            request,
            self.ready.limits,
            self.deadline,
        )
        .await
    }

    fn check_deadline(&self, stage: PrintStage, delivery: Delivery) -> Result<(), PrintFailure> {
        self.deadline
            .check(PHASE, delivery)
            .map_err(|error| PrintFailure::conversation(stage, error))
    }

    fn finish(self, stage: PrintStage, delivery: Delivery) -> Result<(), PrintFailure> {
        self.check_deadline(stage, delivery)?;
        if self.ready.framed.is_open() {
            *self.owner = Some(self.ready);
        }
        Ok(())
    }
}
fn closed_error() -> ClientError {
    ClientError::new(super::ClientErrorKind::Closed, PHASE, Delivery::NotSent)
}

mod message;
pub use message::{SpoolMutationOutcome, WaitingMessage};

fn kind_error(stage: PrintStage, error: Error, reply: Reply) -> PrintFailure {
    PrintFailure::terminal(stage, PrintFailureKind::InvalidResponse(error), reply)
}

fn checked_refusal(stage: PrintStage, reply: Reply) -> PrintFailure {
    if reply.code() > 33 {
        return unexpected_return_code(stage, reply);
    }
    if let Err(error) = validate_diagnostic(&reply) {
        return kind_error(stage, error, reply);
    }
    PrintFailure::terminal(
        stage,
        PrintFailureKind::HostRefused {
            return_code: reply.code(),
        },
        reply,
    )
}

/// A terminal refusal only authorizes reuse after its entire diagnostic has been admitted (spool D2).
fn validate_diagnostic(reply: &Reply) -> Result<(), Error> {
    reply.require_code_points(&[wire::CP_ATTRIBUTES])?;
    if reply.code() == CPF_DIAGNOSTIC || reply.code_point(wire::CP_ATTRIBUTES).is_some() {
        reply.attributes()?;
    }
    Ok(())
}

fn unexpected_return_code(stage: PrintStage, reply: Reply) -> PrintFailure {
    PrintFailure::terminal(
        stage,
        PrintFailureKind::UnexpectedReturnCode {
            return_code: reply.code(),
        },
        reply,
    )
}

mod transfer;
pub use transfer::{SpoolCleanup, SpoolReadResult, SpoolTransferEnd};

fn print_codec(ccsid: u32) -> Result<StrictCodec, Error> {
    let codec = StrictCodec::new(ccsid).map_err(|_| Error::new(E::UnsupportedLevel))?;
    let mut test = [0; 3];
    if codec.encode_into(" *0", &mut test).ok() != Some(test.len()) || test != [0x40, 0x5c, 0xf0] {
        return Err(Error::new(E::UnsupportedLevel));
    }
    Ok(codec)
}

fn trimmed_text(bytes: &SecretBytes) -> Result<&str, Error> {
    std::str::from_utf8(bytes.expose())
        .map(|text| text.trim_matches(' '))
        .map_err(|_| Error::new(E::InvalidField))
}

fn required<T>(
    stage: PrintStage,
    reply: Reply,
    parse: impl FnOnce(&Reply) -> Result<T, Error>,
) -> Result<T, PrintFailure> {
    if reply.code() != 0 {
        return Err(checked_refusal(stage, reply));
    }
    reply
        .require_code_points(&[wire::CP_ATTRIBUTES])
        .and_then(|()| parse(&reply))
        .map_err(|error| {
            PrintFailure::terminal(stage, PrintFailureKind::InvalidResponse(error), reply)
        })
}

async fn exchange(
    framed: &mut FramedConnection,
    prepared: Request,
    limits: WireLimits,
    deadline: Deadline,
) -> Result<Reply, PrintFailure> {
    let stage = prepared.stage();
    let mut exchange = framed
        .begin_exchange(
            |correlation| Ok(prepared.bind(correlation)),
            deadline,
            PHASE,
        )
        .await
        .map_err(|error| PrintFailure::conversation(stage, error))?;
    let raw = exchange
        .next_frame()
        .await
        .map_err(|error| PrintFailure::conversation(stage, error))?;
    let reply = Reply::parse(raw, stage, exchange.correlation(), limits)
        .map_err(|error| PrintFailure::envelope(stage, error))?;
    deadline
        .check(PHASE, Delivery::ReplyReceived)
        .map_err(|error| PrintFailure::conversation(stage, error))?;
    exchange
        .finish()
        .map_err(|error| PrintFailure::conversation(stage, error))?;
    Ok(reply)
}

#[cfg(test)]
mod tests;
