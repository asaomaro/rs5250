//! A reply owns one authenticated conversation and one opaque waiting-message token (spool D4).
use super::*;
use crate::spool::{RawSpoolAttribute, SpoolId};

const NO_MESSAGE: u16 = 14;
const CPF_DIAGNOSTIC: u16 = 9;
const KNOWN_MESSAGE_ATTRIBUTES: [u16; 5] = [
    wire::MESSAGE_ID,
    wire::MESSAGE_TEXT,
    wire::MESSAGE_TYPE,
    wire::MESSAGE_SEVERITY,
    wire::MESSAGE_REPLY,
];

/// A mutation succeeds on a matched, structurally admitted acknowledgment.
#[derive(Debug)]
pub enum SpoolMutationOutcome {
    Acknowledged,
    Refused(PrintFailure),
    NotSent(PrintFailure),
    Unknown(PrintFailure),
}
impl SpoolMutationOutcome {
    fn failed_exchange(error: PrintFailure) -> Self {
        match error.delivery() {
            Delivery::NotSent => Self::NotSent(error),
            Delivery::PossiblySent | Delivery::ReplyReceived => Self::Unknown(error),
        }
    }
}

struct MessageData {
    id: SecretBytes,
    text: SecretBytes,
    reply: Option<SecretBytes>,
    kind: u16,
    severity: u16,
    unknown: Vec<RawSpoolAttribute>,
}

/// A retrieved message borrows the socket exclusively until it is dropped or answered.
/// Each new retrieval obtains the current message and a new token from the host.
///
/// ```compile_fail
/// use ts5250_hostserver::client::WaitingMessage;
/// async fn answer_twice(message: WaitingMessage<'_>) {
///     let _ = message.answer("y").await;
///     let _ = message.answer("y").await;
/// }
/// ```
pub struct WaitingMessage<'a> {
    owner: &'a mut PrintClient,
    handle: wire::MessageHandle,
    data: MessageData,
}
impl fmt::Debug for WaitingMessage<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WaitingMessage { redacted }")
    }
}
impl WaitingMessage<'_> {
    /// Borrow the message ID received in the same terminal reply as the token.
    pub fn id(&self) -> &str {
        as_text(&self.data.id).trim_matches(' ')
    }

    pub fn text(&self) -> &str {
        as_text(&self.data.text)
    }

    pub fn default_reply(&self) -> Option<&str> {
        self.data.reply.as_ref().map(as_text)
    }

    pub const fn message_type(&self) -> u16 {
        self.data.kind
    }

    pub const fn severity(&self) -> u16 {
        self.data.severity
    }

    /// Borrow an admitted extra attribute such as help text or a host timestamp as wire bytes.
    pub fn expose_unknown_attribute(&self, id: u16) -> Option<(u16, &[u8])> {
        RawSpoolAttribute::find(&self.data.unknown, id)
    }

    /// Consume the token and send one reply. NetPrint replies are capped at 4096 encoded bytes.
    /// ACS preserves the input starting with a double quote and otherwise uppercases ASCII letters.
    pub async fn answer(self, text: &str) -> SpoolMutationOutcome {
        let stage = PrintStage::SpoolAnswer;
        let (deadline, codec, limits) = match self.owner.start(stage) {
            Ok(start) => start,
            Err(error) => return SpoolMutationOutcome::NotSent(error),
        };
        let request = match wire::request_spool_answer(limits, codec, &self.handle, text) {
            Ok(request) => request,
            Err(error) => return SpoolMutationOutcome::NotSent(PrintFailure::input(stage, error)),
        };
        self.owner.mutate_spool(deadline, request).await
    }
}

fn as_text(value: &SecretBytes) -> &str {
    std::str::from_utf8(value.expose()).expect("strict UTF-8 output")
}

impl PrintClient {
    /// Retrieve a waiting message for the fully qualified identity. RC14 with no payload means none.
    pub async fn retrieve_waiting_message(
        &mut self,
        id: &SpoolId,
    ) -> Result<Option<WaitingMessage<'_>>, PrintFailure> {
        let stage = PrintStage::SpoolMessage;
        let (deadline, codec, limits) = self.start(stage)?;
        let request = wire::request_spool_message(limits, codec, id)
            .map_err(|error| PrintFailure::input(stage, error))?;
        let mut operation = self.lease(deadline, stage)?;
        let reply = operation.exchange(request).await?;
        match reply.code() {
            0 => {
                let (handle, data) = match parse_message(&reply, codec) {
                    Ok(message) => message,
                    Err(error) => return Err(kind_error(stage, error, reply)),
                };
                operation.finish(stage, Delivery::ReplyReceived)?;
                Ok(Some(WaitingMessage {
                    owner: self,
                    handle,
                    data,
                }))
            }
            NO_MESSAGE => {
                if let Err(error) = reply.require_code_points(&[]) {
                    return Err(kind_error(stage, error, reply));
                }
                operation.finish(stage, Delivery::ReplyReceived)?;
                Ok(None)
            }
            code if is_spool_refusal(code) => {
                if let Err(error) = validate_diagnostic(&reply) {
                    return Err(kind_error(stage, error, reply));
                }
                operation.finish(stage, Delivery::ReplyReceived)?;
                Err(host_error(stage, reply))
            }
            _ => Err(unexpected_return_code(stage, reply)),
        }
    }

    /// Send one explicit deletion for an exact spool identity.
    pub async fn delete_spooled_file(&mut self, id: &SpoolId) -> SpoolMutationOutcome {
        let stage = PrintStage::SpoolDelete;
        let (deadline, codec, limits) = match self.start(stage) {
            Ok(start) => start,
            Err(error) => return SpoolMutationOutcome::NotSent(error),
        };
        let request = match wire::request_spool_delete(limits, codec, id) {
            Ok(request) => request,
            Err(error) => return SpoolMutationOutcome::NotSent(PrintFailure::input(stage, error)),
        };
        self.mutate_spool(deadline, request).await
    }

    async fn mutate_spool(&mut self, deadline: Deadline, request: Request) -> SpoolMutationOutcome {
        let stage = request.stage();
        let mut operation = match self.lease(deadline, stage) {
            Ok(operation) => operation,
            Err(error) => return SpoolMutationOutcome::NotSent(error),
        };
        let reply = match operation.exchange(request).await {
            Ok(reply) => reply,
            Err(error) => return SpoolMutationOutcome::failed_exchange(error),
        };
        let code = reply.code();
        if code != 0
            && !is_spool_refusal(code)
            && !(stage == PrintStage::SpoolAnswer && code == NO_MESSAGE)
        {
            return SpoolMutationOutcome::Unknown(unexpected_return_code(stage, reply));
        }
        if let Err(error) = validate_diagnostic(&reply) {
            return SpoolMutationOutcome::Unknown(kind_error(stage, error, reply));
        }
        // A terminal host disposition remains confirmed if the local socket subsequently retires.
        let _ = operation.finish(stage, Delivery::ReplyReceived);
        match code {
            0 => SpoolMutationOutcome::Acknowledged,
            _ => SpoolMutationOutcome::Refused(host_error(stage, reply)),
        }
    }
}

fn parse_message(
    reply: &Reply,
    codec: StrictCodec,
) -> Result<(wire::MessageHandle, MessageData), Error> {
    reply.require_code_points(&[wire::CP_ATTRIBUTES, wire::CP_MESSAGE_HANDLE])?;
    let handle = wire::MessageHandle::from_reply(reply)?;
    let fields = reply.attributes()?;
    let text = |id| {
        fields
            .text(id, codec)?
            .ok_or_else(|| Error::new(E::MissingParameter))
    };
    let identifier = text(wire::MESSAGE_ID)?;
    if as_text(&identifier).trim_matches(' ').is_empty() {
        return Err(Error::new(E::InvalidField));
    }
    let message_type = text(wire::MESSAGE_TYPE)?;
    let digits = as_text(&message_type).trim_matches(' ');
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Error::new(E::InvalidField));
    }
    let kind = digits.parse().map_err(|_| Error::new(E::InvalidField))?;
    let severity = fields
        .integer(wire::MESSAGE_SEVERITY)?
        .ok_or_else(|| Error::new(E::MissingParameter))?;
    let severity = u16::try_from(severity).map_err(|_| Error::new(E::InvalidField))?;
    let data = MessageData {
        id: identifier,
        text: text(wire::MESSAGE_TEXT)?,
        reply: fields.text(wire::MESSAGE_REPLY, codec)?,
        kind,
        severity,
        unknown: fields.other_attributes(&KNOWN_MESSAGE_ATTRIBUTES)?,
    };
    Ok((handle, data))
}

fn validate_diagnostic(reply: &Reply) -> Result<(), Error> {
    // ACS registers CP8 for answer and delete diagnostics, separate from the terminal code.
    reply.require_code_points(&[wire::CP_ATTRIBUTES])?;
    if reply.code() == CPF_DIAGNOSTIC || reply.code_point(wire::CP_ATTRIBUTES).is_some() {
        reply.attributes()?;
    }
    Ok(())
}

fn is_spool_refusal(code: u16) -> bool {
    // NetPrint has other nonzero states for read, list, and language. They do not resolve mutations.
    matches!(code, 1..=13 | 15..=17 | 21..=27 | 29..=33)
}
