//! Private exchange errors retain typed local admission failures separately from transport progress.
use crate::{
    client::{ClientError, frame::FrameBuffer},
    database::{
        cell::{RawRegion, RawRegionBuilder},
        error::DatabaseError,
    },
};

pub(crate) enum ExchangeError {
    Local(DatabaseError),
    Transport(ClientError),
}
impl From<ClientError> for ExchangeError {
    fn from(error: ClientError) -> Self {
        Self::Transport(error)
    }
}
impl From<DatabaseError> for ExchangeError {
    fn from(error: DatabaseError) -> Self {
        Self::Local(error)
    }
}
impl FrameBuffer for RawRegionBuilder {
    type Output = RawRegion;
    fn bytes_mut(&mut self) -> &mut [u8] {
        self.as_mut_slice()
    }
    fn finish(self) -> RawRegion {
        RawRegionBuilder::finish(self)
    }
}

use super::{
    BusinessCompletion, DatabaseFailure, DatabaseFailureCause, DatabaseOptions, DatabaseStage,
    local_failure, validate_version,
};
use crate::{
    client::{Delivery, Phase, config::Deadline, connection::FramedConnection},
    database::{
        attributes::{
            Attribute, AttributeReply, AttributeRequest, AttributeTarget, ClientSupport,
            CommitmentControl, CompressionMode, Vrm,
        },
        diagnostic::{DiagnosticRef, DiagnosticReply, SqlcaShape},
        error::{DatabaseErrorKind as Kind, Result},
        limits::{OperationWork, RetainedLedger},
        rle::{ReplyCompression, RequestCompression, RequestPolicy},
        wire::{OwnedRequest, ReplyEnvelope},
    },
};

/// Both requests are fully encoded and charged before the first exchange takes the socket.
pub(super) fn open_requests(
    options: &DatabaseOptions,
    authenticated_version: u32,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> Result<[OwnedRequest; 2]> {
    let version = Vrm {
        version: u8::try_from(authenticated_version >> 16)
            .map_err(|_| Kind::UnsupportedCapability)?,
        release: (authenticated_version >> 8) as u8,
        modification: authenticated_version as u8,
    };
    let support = ClientSupport::for_version(version);
    let mut settings = [Attribute::ClientCcsid(options.ccsid()); 10];
    settings[..9].copy_from_slice(&[
        Attribute::ClientCcsid(options.ccsid()),
        Attribute::IsoDate,
        Attribute::IsoTime,
        Attribute::CommitmentControl(options.isolation()),
        Attribute::ExtendedFormats(options.extended_formats()),
        Attribute::Compression(options.compression()),
        Attribute::AutoCommit(options.auto_commit()),
        Attribute::ClientSupport(support),
        Attribute::DecimalLimits(options.decimal_limits()),
    ]);
    let count = if let Some(name) = options.rdb() {
        settings[9] = Attribute::RelationalDatabaseName(name);
        10
    } else {
        9
    };
    let set = AttributeRequest::set(AttributeTarget::default(), &settings[..count], work)?
        .encode_owned(ledger, work)?;
    let retrieve =
        AttributeRequest::retrieve(AttributeTarget::default(), work)?.encode_owned(ledger, work)?;
    if options.compression() == CompressionMode::Rle {
        let policy = RequestPolicy {
            request: RequestCompression::Rle,
            reply: ReplyCompression::Rle,
        };
        Ok([
            set.encoding(policy, work)?.encode_owned(work)?,
            retrieve.encoding(policy, work)?.encode_owned(work)?,
        ])
    } else {
        Ok([set, retrieve])
    }
}

/// A single open budget covers both completely interpreted replies; a refusal never returns Ready.
pub(super) async fn open_attributes(
    framed: &mut FramedConnection,
    requests: [OwnedRequest; 2],
    options: &DatabaseOptions,
    deadline: Deadline,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> std::result::Result<(AttributeReply, [DiagnosticReply; 2]), DatabaseFailure> {
    let [set, retrieve] = requests;
    let (set_attributes, set_diagnostics) = attribute_exchange(
        framed,
        set,
        options,
        deadline,
        ledger,
        work,
        (DatabaseStage::SetAttributes, 0),
    )
    .await?;
    drop(set_attributes);
    let (attributes, retrieve_diagnostics) = attribute_exchange(
        framed,
        retrieve,
        options,
        deadline,
        ledger,
        work,
        (DatabaseStage::RetrieveAttributes, 1),
    )
    .await?;
    Ok((attributes, [set_diagnostics, retrieve_diagnostics]))
}

/// Own the socket until all CP consumers and mandatory attribute checks have succeeded.
async fn attribute_exchange(
    framed: &mut FramedConnection,
    request: OwnedRequest,
    options: &DatabaseOptions,
    deadline: Deadline,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
    progress: (DatabaseStage, u32),
) -> std::result::Result<(AttributeReply, DiagnosticReply), DatabaseFailure> {
    let (stage, completed) = progress;
    let phase = Phase::DatabaseAttributes;
    let mut exchange = framed
        .begin_database(request, work, deadline, phase)
        .await
        .map_err(|error| failure(error, stage, Delivery::NotSent, completed))?;
    let raw = exchange
        .next_database_frame(ledger, work)
        .await
        .map_err(|error| failure(error, stage, Delivery::PossiblySent, completed))?;
    let mode = if options.compression() == CompressionMode::Rle {
        ReplyCompression::Rle
    } else {
        ReplyCompression::None
    };
    let envelope = ReplyEnvelope::parse_with_compression(&raw, mode, work)
        .map_err(|error| local_failure(error.kind(), stage, Delivery::PossiblySent, completed))?;
    let shared = envelope
        .try_share(work)
        .map_err(|error| local_failure(error.kind(), stage, Delivery::PossiblySent, completed))?;
    let attributes = match AttributeReply::parse(shared, work) {
        Ok(attributes) => attributes,
        Err(error) => {
            return Err(
                local_failure(error.kind(), stage, Delivery::ReplyReceived, completed)
                    .with_uninterpreted(envelope),
            );
        }
    };
    if attributes.record_count() != 1 {
        let rejected = envelope.error_class() == 7 && envelope.return_code() == -704;
        return Err(DatabaseFailure::closed(
            if rejected {
                DatabaseFailureCause::SqlRejected
            } else {
                DatabaseFailureCause::UnsupportedNegotiation
            },
            phase,
            stage,
            Delivery::ReplyReceived,
            if rejected {
                BusinessCompletion::Rejected
            } else {
                BusinessCompletion::Unknown
            },
            completed,
            None,
        )
        .with_uninterpreted(envelope));
    }
    let server_ccsid = attributes
        .record(0)
        .expect("exactly one validated attribute record")
        .server_ccsid();
    let diagnostics = DiagnosticReply::parse(envelope, server_ccsid, work)
        .map_err(|error| local_failure(error.kind(), stage, Delivery::PossiblySent, completed))?;
    work.charge(
        u64::try_from(diagnostics.envelope().parameter_count())
            .map_err(|_| local_failure(Kind::Overflow, stage, Delivery::PossiblySent, completed))?,
    )
    .map_err(|error| local_failure(error.kind(), stage, Delivery::PossiblySent, completed))?;
    let unsupported_cp = diagnostics
        .envelope()
        .parameters()
        .any(|cp| !matches!(cp.code_point(), 0x3801..=0x3804 | 0x3807));
    work.charge(
        u64::try_from(diagnostics.record_count()).map_err(|_| {
            local_failure(Kind::Overflow, stage, Delivery::ReplyReceived, completed)
        })?,
    )
    .map_err(|error| local_failure(error.kind(), stage, Delivery::ReplyReceived, completed))?;
    let unsupported_sqlca = (0..diagnostics.record_count()).any(|index| matches!(diagnostics.record(index), Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.shape() == SqlcaShape::UnsupportedShort));
    let class = diagnostics.error_class();
    let code = diagnostics.return_code();
    let known_warning = class == 7 && matches!(code, 301 | 303 | 304);
    work.charge(
        u64::try_from(diagnostics.record_count()).map_err(|_| {
            local_failure(Kind::Overflow, stage, Delivery::ReplyReceived, completed)
        })?,
    )
    .map_err(|error| local_failure(error.kind(), stage, Delivery::ReplyReceived, completed))?;
    let meaningful_negative = (0..diagnostics.record_count()).any(|index| matches!(diagnostics.record(index), Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.sql_code().is_some_and(|code| code < 0)));
    if unsupported_cp || unsupported_sqlca {
        return Err(DatabaseFailure::closed(
            DatabaseFailureCause::Local(Kind::UnsupportedCapability),
            phase,
            stage,
            Delivery::ReplyReceived,
            BusinessCompletion::Unknown,
            completed,
            Some(diagnostics),
        ));
    }
    if !(class == 0 && code == 0 || known_warning) || meaningful_negative {
        let rejected = class == 7 && code == -704;
        return Err(DatabaseFailure::closed(
            if rejected {
                DatabaseFailureCause::SqlRejected
            } else {
                DatabaseFailureCause::UnclassifiedSql
            },
            phase,
            stage,
            Delivery::ReplyReceived,
            if rejected {
                BusinessCompletion::Rejected
            } else {
                BusinessCompletion::Unknown
            },
            completed,
            Some(diagnostics),
        ));
    }
    let valid = if stage == DatabaseStage::RetrieveAttributes {
        validate_attributes(&attributes, options)
    } else {
        let version = attributes.record(0).expect("one validated record").vrm();
        validate_version(
            (u32::from(version.version) << 16)
                | (u32::from(version.release) << 8)
                | u32::from(version.modification),
            options.extended_formats(),
        )
    };
    if valid.is_err() {
        return Err(DatabaseFailure::closed(
            DatabaseFailureCause::UnsupportedNegotiation,
            phase,
            stage,
            Delivery::ReplyReceived,
            BusinessCompletion::Unknown,
            completed,
            Some(diagnostics),
        ));
    }
    deadline
        .check(phase, Delivery::ReplyReceived)
        .map_err(|error| DatabaseFailure::transport(error, stage, completed))?;
    exchange
        .finish()
        .map_err(|error| DatabaseFailure::transport(error, stage, completed))?;
    Ok((attributes, diagnostics))
}
/// Final exposed attributes establish required parser policy without inventing absent echo fields.
fn validate_attributes(attributes: &AttributeReply, options: &DatabaseOptions) -> Result<()> {
    if attributes.record_count() != 1 {
        return Err(Kind::UnsupportedCapability.into());
    }
    let record = attributes.record(0).ok_or(Kind::UnsupportedCapability)?;
    let version = record.vrm();
    let packed = (u32::from(version.version) << 16)
        | (u32::from(version.release) << 8)
        | u32::from(version.modification);
    validate_version(packed, options.extended_formats())?;
    let expected_commitment = match options.isolation() {
        CommitmentControl::None => 0,
        CommitmentControl::ReadUncommitted => 2,
        CommitmentControl::ReadCommitted => 1,
        CommitmentControl::RepeatableRead => 3,
        CommitmentControl::Serializable => 4,
    };
    let parser = record.parser_options();
    if parser[0] != 5 || parser[2] != 2 || parser[7] != expected_commitment {
        return Err(Kind::UnsupportedCapability.into());
    }
    Ok(())
}
/// Pure admission errors retain local kind while transport errors retain their exact delivery stage.
fn failure(
    error: ExchangeError,
    stage: DatabaseStage,
    local_delivery: Delivery,
    completed: u32,
) -> DatabaseFailure {
    match error {
        ExchangeError::Local(error) => {
            local_failure(error.kind(), stage, local_delivery, completed)
        }
        ExchangeError::Transport(error) => DatabaseFailure::transport(error, stage, completed),
    }
}
