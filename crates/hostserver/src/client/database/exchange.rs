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
            CommitmentControl, CompressionMode, ExtendedFormats, Vrm,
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
    let set = open_set_request(options, authenticated_version, ledger, work)?;
    let retrieve = retrieve_request(options.compression(), ledger, work)?;
    Ok([set, retrieve])
}

pub(super) fn open_set_request(
    options: &DatabaseOptions,
    authenticated_version: u32,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> Result<OwnedRequest> {
    let version = Vrm {
        version: u8::try_from(authenticated_version >> 16)
            .map_err(|_| Kind::UnsupportedCapability)?,
        release: (authenticated_version >> 8) as u8,
        modification: authenticated_version as u8,
    };
    let support = ClientSupport::for_version(version);
    let mut settings = [Attribute::ClientCcsid(options.ccsid()); 11];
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
    let mut count = 9;
    if let Some(name) = options.rdb() {
        settings[count] = Attribute::RelationalDatabaseName(name);
        count += 1;
    }
    if let Some(bytes) = options.lob_threshold() {
        settings[count] = Attribute::LobThreshold(bytes);
        count += 1;
    }
    set_request(&settings[..count], options.compression(), ledger, work)
}

/// Encode the complete set and retrieve pair under the same operation budget.
pub(super) fn attribute_requests(
    settings: &[Attribute<'_>],
    compression: CompressionMode,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> Result<[OwnedRequest; 2]> {
    let set = set_request(settings, compression, ledger, work)?;
    let retrieve = retrieve_request(compression, ledger, work)?;
    Ok([set, retrieve])
}

fn set_request(
    settings: &[Attribute<'_>],
    compression: CompressionMode,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> Result<OwnedRequest> {
    let set = AttributeRequest::set(AttributeTarget::default(), settings, work)?
        .encode_owned(ledger, work)?;
    physical_request(set, compression, work)
}

fn retrieve_request(
    compression: CompressionMode,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> Result<OwnedRequest> {
    let retrieve =
        AttributeRequest::retrieve(AttributeTarget::default(), work)?.encode_owned(ledger, work)?;
    physical_request(retrieve, compression, work)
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
    let policy = AttributeExchangePolicy {
        deadline,
        compression: options.compression(),
        formats: options.extended_formats(),
        isolation: options.isolation(),
        stage: DatabaseStage::SetAttributes,
        completed: 0,
        current_server_ccsid: None,
    };
    let (set_attributes, set_diagnostics) =
        attribute_exchange(framed, set, policy, ledger, work).await?;
    drop(set_attributes);
    let (attributes, retrieve_diagnostics) = attribute_exchange(
        framed,
        retrieve,
        AttributeExchangePolicy {
            stage: DatabaseStage::RetrieveAttributes,
            completed: 1,
            ..policy
        },
        ledger,
        work,
    )
    .await?;
    Ok((attributes, [set_diagnostics, retrieve_diagnostics]))
}

#[derive(Clone, Copy)]
pub(super) struct AttributeExchangePolicy {
    pub(super) deadline: Deadline,
    pub(super) compression: CompressionMode,
    pub(super) formats: ExtendedFormats,
    pub(super) isolation: CommitmentControl,
    pub(super) stage: DatabaseStage,
    pub(super) completed: u32,
    pub(super) current_server_ccsid: Option<u16>,
}

/// Own the socket until all CP consumers and mandatory attribute checks have succeeded.
pub(super) async fn attribute_exchange(
    framed: &mut FramedConnection,
    request: OwnedRequest,
    policy: AttributeExchangePolicy,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> std::result::Result<(AttributeReply, DiagnosticReply), DatabaseFailure> {
    let AttributeExchangePolicy {
        deadline,
        compression,
        formats,
        isolation,
        stage,
        completed,
        current_server_ccsid,
    } = policy;
    let phase = Phase::DatabaseAttributes;
    let mut exchange = framed
        .begin_database(request, work, deadline, phase)
        .await
        .map_err(|error| failure(error, stage, Delivery::NotSent, completed))?;
    let raw = exchange
        .next_database_frame(ledger, work)
        .await
        .map_err(|error| failure(error, stage, Delivery::PossiblySent, completed))?;
    let mode = if compression == CompressionMode::Rle {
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
    let server_record = (attributes.record_count() == 1).then(|| {
        attributes
            .record(0)
            .expect("one validated attribute record")
    });
    // A runtime setter can acknowledge without a record. The already negotiated
    // codec still interprets its diagnostics. Retrieve always requires a fresh record.
    let server_ccsid = server_record
        .as_ref()
        .map(|record| record.server_ccsid())
        .or_else(|| {
            if stage == DatabaseStage::SetAttributes && attributes.record_count() == 0 {
                current_server_ccsid
            } else {
                None
            }
        });
    let Some(server_ccsid) = server_ccsid else {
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
    };
    let diagnostics = DiagnosticReply::parse(envelope, server_ccsid, work)
        .map_err(|error| local_failure(error.kind(), stage, Delivery::PossiblySent, completed))?;
    let (unsupported, meaningful_negative) = match inspect_attribute_diagnostics(&diagnostics, work)
    {
        Ok(flags) => flags,
        Err(error) => {
            return Err(
                local_failure(error.kind(), stage, Delivery::ReplyReceived, completed)
                    .with_diagnostics(Some(diagnostics)),
            );
        }
    };
    let class = diagnostics.error_class();
    let code = diagnostics.return_code();
    let known_warning = class == 7 && matches!(code, 301 | 303 | 304);
    if unsupported {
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
        let rejected = class == 7 && (code == -704 || (current_server_ccsid.is_some() && code < 0));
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
        validate_attributes(&attributes, isolation, formats)
    } else if let Some(record) = server_record {
        let version = record.vrm();
        validate_version(
            (u32::from(version.version) << 16)
                | (u32::from(version.release) << 8)
                | u32::from(version.modification),
            formats,
        )
    } else {
        Ok(())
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
    let diagnostics =
        finish_attribute_exchange(exchange, deadline, (stage, completed), diagnostics)?;
    Ok((attributes, diagnostics))
}

fn inspect_attribute_diagnostics(
    diagnostics: &DiagnosticReply,
    work: &mut OperationWork<'_>,
) -> Result<(bool, bool)> {
    let mut parameters = diagnostics.envelope().parameters();
    work.charge(u64::try_from(parameters.len()).map_err(|_| Kind::Overflow)?)?;
    let unsupported_cp = parameters.any(|cp| !matches!(cp.code_point(), 0x3801..=0x3804 | 0x3807));
    let records = diagnostics.record_count();
    let scan_cost = u64::try_from(records).map_err(|_| Kind::Overflow)?;
    work.charge(scan_cost)?;
    let unsupported_sqlca = (0..records).any(|index| matches!(diagnostics.record(index), Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.shape() == SqlcaShape::UnsupportedShort));
    work.charge(scan_cost)?;
    let meaningful_negative = (0..records).any(|index| matches!(diagnostics.record(index), Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.sql_code().is_some_and(|code| code < 0)));
    Ok((unsupported_cp || unsupported_sqlca, meaningful_negative))
}

/// Keep the parsed reply through the last deadline check and the socket ownership transition.
pub(super) fn finish_attribute_exchange(
    exchange: crate::client::connection::Exchange<'_>,
    deadline: Deadline,
    (stage, completed): (DatabaseStage, u32),
    diagnostics: DiagnosticReply,
) -> std::result::Result<DiagnosticReply, DatabaseFailure> {
    match deadline
        .check(Phase::DatabaseAttributes, Delivery::ReplyReceived)
        .and_then(|()| exchange.finish())
    {
        Ok(()) => Ok(diagnostics),
        Err(error) => Err(DatabaseFailure::closed(
            DatabaseFailureCause::Transport(error.kind()),
            error.phase(),
            stage,
            Delivery::ReplyReceived,
            BusinessCompletion::Unknown,
            completed,
            Some(diagnostics),
        )),
    }
}
/// Final exposed attributes establish required parser policy without inventing absent echo fields.
fn validate_attributes(
    attributes: &AttributeReply,
    isolation: CommitmentControl,
    formats: ExtendedFormats,
) -> Result<()> {
    if attributes.record_count() != 1 {
        return Err(Kind::UnsupportedCapability.into());
    }
    let record = attributes.record(0).ok_or(Kind::UnsupportedCapability)?;
    let version = record.vrm();
    let packed = (u32::from(version.version) << 16)
        | (u32::from(version.release) << 8)
        | u32::from(version.modification);
    validate_version(packed, formats)?;
    let expected_commitment = isolation.parser_value();
    let parser = record.parser_options();
    if parser[0] != 5 || parser[2] != 2 || parser[7] != expected_commitment {
        return Err(Kind::UnsupportedCapability.into());
    }
    Ok(())
}
/// Pure admission errors retain local kind while transport errors retain their exact delivery stage.
pub(super) fn failure(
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

/// A normal statement reply has its own semantic table, independent of attribute negotiation.
#[derive(Clone, Copy)]
pub(super) struct StatementReplyPolicy {
    pub(super) deadline: Deadline,
    pub(super) compression: CompressionMode,
    pub(super) server_ccsid: u16,
    pub(super) stage: DatabaseStage,
    pub(super) completed: u32,
    pub(super) prepare: bool,
}
/// The lease stays in flight until the statement consumer validates and installs every metadata CP.
pub(super) struct StatementReply<'a> {
    pub(super) exchange: crate::client::connection::Exchange<'a>,
    pub(super) diagnostics: DiagnosticReply,
}
/// Apply the same explicit physical encoding policy to every SQL operation's preencoded owner.
pub(super) fn physical_request(
    request: OwnedRequest,
    compression: CompressionMode,
    work: &mut OperationWork<'_>,
) -> Result<OwnedRequest> {
    if compression == CompressionMode::Rle {
        request
            .encoding(
                RequestPolicy {
                    request: RequestCompression::Rle,
                    reply: ReplyCompression::Rle,
                },
                work,
            )?
            .encode_owned(work)
    } else {
        Ok(request)
    }
}
/// Complete structural and diagnostic validation never returns the socket before metadata inspection.
pub(super) async fn statement_reply<'a>(
    mut exchange: crate::client::connection::Exchange<'a>,
    policy: StatementReplyPolicy,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> std::result::Result<StatementReply<'a>, DatabaseFailure> {
    let stage = policy.stage;
    let completed = policy.completed;
    let raw = exchange
        .next_database_frame(ledger, work)
        .await
        .map_err(|error| failure(error, stage, Delivery::PossiblySent, completed))?;
    let mode = if policy.compression == CompressionMode::Rle {
        ReplyCompression::Rle
    } else {
        ReplyCompression::None
    };
    let envelope = ReplyEnvelope::parse_with_compression(&raw, mode, work)
        .map_err(|error| local_failure(error.kind(), stage, Delivery::PossiblySent, completed))?;
    let shared = match envelope.try_share(work) {
        Ok(shared) => shared,
        Err(error) => {
            return Err(
                local_failure(error.kind(), stage, Delivery::ReplyReceived, completed)
                    .with_uninterpreted(envelope),
            );
        }
    };
    let diagnostics = match DiagnosticReply::parse(shared, policy.server_ccsid, work) {
        Ok(diagnostics) => diagnostics,
        Err(error) => {
            return Err(
                local_failure(error.kind(), stage, Delivery::ReplyReceived, completed)
                    .with_uninterpreted(envelope),
            );
        }
    };
    if let Err(error) = u64::try_from(diagnostics.envelope().parameter_count())
        .map_err(|_| DatabaseError::from(Kind::Overflow))
        .and_then(|count| work.charge(count))
    {
        return Err(diagnostic_failure(
            error.kind(),
            stage,
            completed,
            diagnostics,
        ));
    }
    let unsupported = diagnostics.envelope().parameters().any(|cp| {
        !matches!(cp.code_point(), 0x3801..=0x3803 | 0x3807)
            && !(policy.prepare
                && matches!(
                    cp.code_point(),
                    0x3805 | 0x380c | 0x3812 | 0x3808 | 0x380d | 0x3813 | 0x3811
                ))
    });
    if let Err(error) = u64::try_from(diagnostics.record_count())
        .map_err(|_| DatabaseError::from(Kind::Overflow))
        .and_then(|count| work.charge(count))
    {
        return Err(diagnostic_failure(
            error.kind(),
            stage,
            completed,
            diagnostics,
        ));
    }
    let mut unsupported_sqlca = false;
    let mut negative_sqlca = false;
    let mut has_full_sqlca = false;
    for index in 0..diagnostics.record_count() {
        if let Some(DiagnosticRef::Sqlca(sqlca)) = diagnostics.record(index) {
            unsupported_sqlca |= sqlca.shape() == SqlcaShape::UnsupportedShort;
            has_full_sqlca |= sqlca.shape() == SqlcaShape::Full;
            negative_sqlca |= sqlca.sql_code().is_some_and(|code| code < 0);
        }
    }
    if unsupported || unsupported_sqlca {
        return Err(DatabaseFailure::closed(
            DatabaseFailureCause::Local(Kind::UnsupportedCapability),
            Phase::DatabaseExchange,
            stage,
            Delivery::ReplyReceived,
            BusinessCompletion::Unknown,
            completed,
            Some(diagnostics),
        ));
    }
    // 20261117-native-hostserver-database/03-statement-client D21: prepare warnings
    // follow the positive SQL branch, independently of the attribute warning-code table.
    // The lease remains in flight until its metadata consumer also validates the complete reply.
    let known_warning = policy.prepare
        && diagnostics.error_class() == 7
        && diagnostics.return_code() > 0
        && has_full_sqlca
        && !negative_sqlca;
    let normal = diagnostics.error_class() == 0 && diagnostics.return_code() == 0;
    if !(normal || known_warning) || negative_sqlca {
        let rejected = diagnostics.error_class() == 7 && diagnostics.return_code() < 0;
        return Err(DatabaseFailure::closed(
            if rejected {
                DatabaseFailureCause::SqlRejected
            } else {
                DatabaseFailureCause::UnclassifiedSql
            },
            Phase::DatabaseExchange,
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
    if let Err(error) = policy
        .deadline
        .check(Phase::DatabaseExchange, Delivery::ReplyReceived)
    {
        return Err(
            DatabaseFailure::transport(error, stage, completed).with_diagnostics(Some(diagnostics))
        );
    }
    Ok(StatementReply {
        exchange,
        diagnostics,
    })
}

/// A fully parsed diagnostic owner survives any subsequent local metadata admission failure.
pub(super) fn diagnostic_failure(
    kind: Kind,
    stage: DatabaseStage,
    completed: u32,
    diagnostics: DiagnosticReply,
) -> DatabaseFailure {
    DatabaseFailure::closed(
        DatabaseFailureCause::Local(kind),
        Phase::DatabaseExchange,
        stage,
        Delivery::ReplyReceived,
        BusinessCompletion::Unknown,
        completed,
        Some(diagnostics),
    )
}

/// Receive one SQL frame and preserve its verified evidence before operation-specific checks.
pub(super) async fn receive_diagnostic_reply<'a>(
    mut exchange: crate::client::connection::Exchange<'a>,
    policy: StatementReplyPolicy,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> std::result::Result<StatementReply<'a>, DatabaseFailure> {
    let raw = exchange
        .next_database_frame(ledger, work)
        .await
        .map_err(|error| {
            failure(
                error,
                policy.stage,
                Delivery::PossiblySent,
                policy.completed,
            )
        })?;
    let compression = if policy.compression == CompressionMode::Rle {
        ReplyCompression::Rle
    } else {
        ReplyCompression::None
    };
    let envelope =
        ReplyEnvelope::parse_with_compression(&raw, compression, work).map_err(|error| {
            local_failure(
                error.kind(),
                policy.stage,
                Delivery::PossiblySent,
                policy.completed,
            )
        })?;
    let shared = match envelope.try_share(work) {
        Ok(shared) => shared,
        Err(error) => {
            return Err(local_failure(
                error.kind(),
                policy.stage,
                Delivery::ReplyReceived,
                policy.completed,
            )
            .with_uninterpreted(envelope));
        }
    };
    let diagnostics = match DiagnosticReply::parse(shared, policy.server_ccsid, work) {
        Ok(value) => value,
        Err(error) => {
            return Err(local_failure(
                error.kind(),
                policy.stage,
                Delivery::ReplyReceived,
                policy.completed,
            )
            .with_uninterpreted(envelope));
        }
    };
    Ok(StatementReply {
        exchange,
        diagnostics,
    })
}

/// Execute consumers inspect business evidence only after all metadata and output spans validate.
/// Source facts: AS400JDBCStatement.commonExecute and DBBaseReplyDS.parse (parent research F65).
pub(super) async fn execution_reply<'a>(
    exchange: crate::client::connection::Exchange<'a>,
    policy: StatementReplyPolicy,
    diagnostics_only: bool,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> std::result::Result<StatementReply<'a>, DatabaseFailure> {
    let reply = receive_diagnostic_reply(exchange, policy, ledger, work).await?;
    let envelope = reply.diagnostics.envelope();
    let admission = (|| -> Result<()> {
        work.charge(u64::try_from(envelope.parameter_count()).map_err(|_| Kind::Overflow)?)?;
        for cp in envelope.parameters() {
            if matches!(cp.code_point(), 0x3801..=0x3803 | 0x3807) {
                continue;
            }
            if diagnostics_only
                || !matches!(
                    cp.code_point(),
                    0x3805
                        | 0x380c
                        | 0x3812
                        | 0x3808
                        | 0x380d
                        | 0x3813
                        | 0x3811
                        | 0x3806
                        | 0x380e
                        | 0x3814
                )
            {
                return Err(Kind::UnsupportedCapability.into());
            }
            if cp.code_point() == 0x3814 && !cp.expose().is_empty() && cp.expose().len() < 8 {
                return Err(Kind::InvalidLength.into());
            }
        }
        Ok(())
    })();
    if let Err(error) = admission {
        return Err(diagnostic_failure(
            error.kind(),
            policy.stage,
            policy.completed,
            reply.diagnostics,
        ));
    }
    Ok(reply)
}
