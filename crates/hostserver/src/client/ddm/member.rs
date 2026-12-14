//! Only a matched OPEN produces an exclusive handle; Drop retires unconfirmed handles (DDM D4).
use super::*;
use crate::{
    ddm::{
        DdmMemberMetadata, DdmMemberName, DdmOpenOptions, DdmRecordLayout,
        wire::{DdmObject, DdmObjects, member as packets},
    },
    limits::WireLimits,
};
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdmMemberOperation {
    Open,
    Close,
    Write,
}

impl DdmMemberOperation {
    fn phase(self) -> Phase {
        match self {
            Self::Open | Self::Write => Phase::Exchange,
            Self::Close => Phase::Close,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdmMemberFailureKind {
    Input(Error),
    Transport(ClientError),
    InvalidResponse(Error),
    Refused { severity: u16, file_missing: bool },
}

/// A checked classification and transport progress, with no response payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DdmMemberFailure {
    operation: DdmMemberOperation,
    kind: DdmMemberFailureKind,
    delivery: Delivery,
}

impl DdmMemberFailure {
    pub const fn operation(self) -> DdmMemberOperation {
        self.operation
    }

    pub const fn kind(self) -> DdmMemberFailureKind {
        self.kind
    }

    pub const fn delivery(self) -> Delivery {
        self.delivery
    }

    pub(super) fn input(operation: DdmMemberOperation, error: Error) -> Self {
        Self {
            operation,
            kind: DdmMemberFailureKind::Input(error),
            delivery: Delivery::NotSent,
        }
    }

    pub(super) fn transport(operation: DdmMemberOperation, error: ClientError) -> Self {
        Self {
            operation,
            kind: DdmMemberFailureKind::Transport(error),
            delivery: error.delivery(),
        }
    }

    pub(super) fn invalid(operation: DdmMemberOperation, error: Error) -> Self {
        Self {
            operation,
            kind: DdmMemberFailureKind::InvalidResponse(error),
            delivery: Delivery::PossiblySent,
        }
    }

    pub(super) fn refused(operation: DdmMemberOperation, message: packets::Message) -> Self {
        Self {
            operation,
            kind: DdmMemberFailureKind::Refused {
                severity: message.severity,
                file_missing: message.file_missing,
            },
            delivery: Delivery::ReplyReceived,
        }
    }
}

impl fmt::Display for DdmMemberFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl std::error::Error for DdmMemberFailure {}

/// A single open file member, exclusively borrowing its authenticated connection and record layout.
pub struct DdmMember<'a> {
    pub(super) client: &'a mut DdmClient,
    layout: &'a DdmRecordLayout,
    pub(super) declaration: Zeroizing<[u8; 8]>,
    metadata: DdmMemberMetadata,
    is_closed: bool,
}

impl fmt::Debug for DdmMember<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DdmMember { redacted }")
    }
}

impl DdmMember<'_> {
    pub const fn metadata(&self) -> DdmMemberMetadata {
        self.metadata
    }

    pub const fn layout(&self) -> &DdmRecordLayout {
        self.layout
    }

    pub const fn is_open(&self) -> bool {
        self.client.is_open()
    }

    /// Return the original conversation only after a checked close acknowledgment.
    pub async fn close(mut self) -> Result<(), DdmMemberFailure> {
        let operation = DdmMemberOperation::Close;
        let deadline = Deadline::after(self.client.metadata.timeout);
        let correlation = self.client.correlation(operation)?;
        let limits = self.client.limits;
        let codec = self.client.name_codec();
        let request = packets::close_request(correlation, &self.declaration, limits)
            .map_err(|error| DdmMemberFailure::input(operation, error))?;
        let mut receive_remaining = DssReplyAllowance::default();
        self.client
            .exchange(
                operation,
                deadline,
                &[request],
                &mut receive_remaining,
                |frames| close_reply(frames, codec, limits),
            )
            .await?;
        self.is_closed = true;
        Ok(())
    }
}

impl Drop for DdmMember<'_> {
    fn drop(&mut self) {
        if !self.is_closed {
            self.client.stream.take();
        }
    }
}

impl DdmClient {
    /// Open a write-only, sequential physical member using its explicit fixed record format.
    pub async fn open_member<'a>(
        &'a mut self,
        name: &DdmMemberName,
        layout: &'a DdmRecordLayout,
        options: DdmOpenOptions,
    ) -> Result<DdmMember<'a>, DdmMemberFailure> {
        let operation = DdmMemberOperation::Open;
        let deadline = Deadline::after(self.metadata.timeout);
        let limits = self.limits;
        let codec = self.name_codec();
        let selection = packets::Selection::new(name, layout.format(), codec)
            .map_err(|error| DdmMemberFailure::input(operation, error))?;
        let correlation = self.correlation(operation)?;
        let declaration = packets::declaration(correlation);
        let request = packets::open_request(correlation, &selection, &declaration, options, limits)
            .map_err(|error| DdmMemberFailure::input(operation, error))?;
        let mut receive_remaining = DssReplyAllowance::default();
        let metadata = self
            .exchange(
                operation,
                deadline,
                &[request],
                &mut receive_remaining,
                |frames| open_reply(frames, &selection, layout, options, codec, limits),
            )
            .await?;
        Ok(DdmMember {
            client: self,
            layout,
            declaration,
            metadata,
            is_closed: false,
        })
    }

    pub(super) fn name_codec(&self) -> StrictCodec {
        StrictCodec::new(self.metadata.ccsid).expect("explicit validated DDM CCSID")
    }

    pub(super) fn correlation(
        &mut self,
        operation: DdmMemberOperation,
    ) -> Result<u16, DdmMemberFailure> {
        let phase = operation.phase();
        let error = if self.stream.is_none() {
            K::Closed
        } else if self.next_correlation > 0x7fff {
            self.stream.take();
            K::Limit
        } else {
            return Ok(self.next_correlation);
        };
        Err(DdmMemberFailure::transport(
            operation,
            ClientError::new(error, phase, Delivery::NotSent),
        ))
    }

    pub(super) async fn exchange<T>(
        &mut self,
        operation: DdmMemberOperation,
        deadline: Deadline,
        requests: &[SecretBytes],
        receive_remaining: &mut DssReplyAllowance,
        interpret: impl FnOnce(&[io::ReplyFrame]) -> Result<T, DdmMemberFailure>,
    ) -> Result<T, DdmMemberFailure> {
        let phase = operation.phase();
        let transport = |error| DdmMemberFailure::transport(operation, error);
        receive_remaining
            .check_next_reply()
            .map_err(|error| DdmMemberFailure::input(operation, error))?;
        deadline
            .check(phase, Delivery::NotSent)
            .map_err(transport)?;
        let correlation = self.correlation(operation)?;
        self.next_correlation += 1;
        let mut stream = self.stream.take().expect("validated available DDM stream");
        for (index, request) in requests.iter().enumerate() {
            if let Err(error) = io::send(&mut stream, request, deadline, phase).await {
                if index == 0 && error.delivery() == Delivery::NotSent {
                    self.stream = Some(stream);
                    return Err(transport(error));
                }
                return Err(transport(error.at_least(Delivery::PossiblySent)));
            }
        }
        let replies = io::reply_chain(
            &mut stream,
            correlation,
            self.metadata.frame_bytes,
            receive_remaining,
            deadline,
            phase,
        )
        .await
        .map_err(transport)?;
        let result = interpret(&replies);
        deadline
            .check(phase, Delivery::ReplyReceived)
            .map_err(transport)?;
        if result.is_ok() {
            self.stream = Some(stream);
        }
        result
    }
}

pub(super) fn single_object(
    frame: &io::ReplyFrame,
    limits: WireLimits,
) -> Result<DdmObject<'_>, Error> {
    let mut objects = DdmObjects::parse(frame.body.expose(), usize::from(limits.max_parameters()))?;
    let object = objects.next().ok_or(Error::new(E::MissingParameter))?;
    if objects.next().is_some() {
        return Err(Error::new(E::UnexpectedReply));
    }
    Ok(object)
}

fn open_reply(
    frames: &[io::ReplyFrame],
    selection: &packets::Selection,
    layout: &DdmRecordLayout,
    options: DdmOpenOptions,
    codec: StrictCodec,
    limits: WireLimits,
) -> Result<DdmMemberMetadata, DdmMemberFailure> {
    let operation = DdmMemberOperation::Open;
    let invalid = |error| DdmMemberFailure::invalid(operation, error);
    let (terminal, earlier) = frames
        .split_last()
        .ok_or_else(|| invalid(Error::new(E::UnexpectedReply)))?;
    for frame in earlier {
        let status = member_message(frame, codec, limits).map_err(invalid)?;
        if status.severity >= 8 || status.file_missing {
            return Err(invalid(Error::new(E::UnexpectedReply)));
        }
    }
    let mut objects = DdmObjects::parse(
        terminal.body.expose(),
        usize::from(limits.max_parameters()),
    )
    .map_err(invalid)?;
    let object = objects
        .next()
        .ok_or_else(|| invalid(Error::new(E::MissingParameter)))?;
    // ACS OPEN selects feedback by code point across both registered DSS reply kinds (DDM F3).
    // Live IBM i QRWTSRVR appends S38IOFB (0xd402) after S38OPNFB (0xd404) in the same Object frame.
    match (terminal.kind, object.code_point()) {
        (DssKind::Reply | DssKind::Object, packets::OPEN_FEEDBACK) => {
            if let Some(trailing) = objects.next() {
                if trailing.code_point() != crate::ddm::wire::write::WRITE_FEEDBACK
                    || objects.next().is_some()
                {
                    return Err(invalid(Error::new(E::UnexpectedReply)));
                }
            }
            packets::open_feedback(object.expose_data(), selection, layout, options, limits)
                .map_err(invalid)
        }
        (DssKind::Reply, packets::MESSAGE) => {
            if objects.next().is_some() {
                return Err(invalid(Error::new(E::UnexpectedReply)));
            }
            let status = packets::message(object.expose_data(), codec, limits).map_err(invalid)?;
            if status.severity >= 8 {
                Err(DdmMemberFailure::refused(operation, status))
            } else {
                Err(invalid(Error::new(E::UnexpectedReply)))
            }
        }
        _ => Err(invalid(Error::new(E::UnexpectedReply))),
    }
}

fn close_reply(
    frames: &[io::ReplyFrame],
    codec: StrictCodec,
    limits: WireLimits,
) -> Result<(), DdmMemberFailure> {
    let operation = DdmMemberOperation::Close;
    let invalid = |error| DdmMemberFailure::invalid(operation, error);
    let [frame] = frames else {
        return Err(invalid(Error::new(E::UnexpectedReply)));
    };
    let status = member_message(frame, codec, limits).map_err(invalid)?;
    match (status.severity, status.file_missing) {
        (0, false) => Ok(()),
        (8.., _) => Err(DdmMemberFailure::refused(operation, status)),
        _ => Err(invalid(Error::new(E::UnexpectedReply))),
    }
}

fn member_message(
    frame: &io::ReplyFrame,
    codec: StrictCodec,
    limits: WireLimits,
) -> Result<packets::Message, Error> {
    let object = single_object(frame, limits)?;
    if frame.kind != DssKind::Reply || object.code_point() != packets::MESSAGE {
        return Err(Error::new(E::UnexpectedReply));
    }
    packets::message(object.expose_data(), codec, limits)
}
