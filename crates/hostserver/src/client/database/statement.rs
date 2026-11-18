//! Statement capabilities deliberately expose no wire identifier or constructor.
use super::registry::Token;
use std::fmt;

/// A statement belonging to exactly one Database and one checked slot generation.
/// Dropping this capability performs no remote cleanup.
/// ```compile_fail
/// use ts5250_hostserver::client::database::StatementToken;
/// fn duplicate(token: StatementToken) { let _ = token.clone(); }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::StatementToken;
/// let token = StatementToken { inner: todo!() };
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::StatementToken;
/// fn serialize(token: &StatementToken) { let _ = serde_json::to_string(token); }
/// ```
pub struct StatementToken {
    pub(super) inner: Token,
}
impl fmt::Debug for StatementToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StatementToken { redacted }")
    }
}

use super::{
    ConversationState, Database, DatabaseFailure, DatabaseStage, Deadline,
    exchange::{self, StatementReplyPolicy},
    local_failure,
    registry::{RegistryOperation, Resources},
};
use crate::{
    client::{Delivery, Phase},
    database::{
        diagnostic::DiagnosticReply,
        error::{DatabaseErrorKind as Kind, Result},
        format::{
            DescriptorRole, MetadataContext, MetadataRecordRef, MetadataReply, TemporalPolicy,
        },
        limits::{OperationWork, RetainedLedger},
        request::{
            RpbOperation, SqlName, SqlText, StatementKind, StatementRequest, StatementTarget,
            TextMode, WireHandle,
        },
        wire::OwnedRequest,
    },
};
use zeroize::Zeroizing;

impl Database {
    /// Prepare the caller-declared SQL kind, preserving all returned metadata without executing it.
    pub async fn prepare(
        &mut self,
        sql: SqlText,
        kind: StatementKind,
        deadline: Deadline,
    ) -> std::result::Result<StatementToken, DatabaseFailure> {
        let Self {
            framed,
            registry,
            session,
            attributes,
            options,
            ledger,
            ..
        } = self;
        if !framed.is_open() {
            return Err(local_failure(
                Kind::Closed,
                DatabaseStage::PrepareInput,
                Delivery::NotSent,
                0,
            ));
        }
        if let Err(error) = deadline
            .absolute()
            .check(Phase::DatabaseExchange, Delivery::NotSent)
        {
            framed.abort();
            return Err(DatabaseFailure::transport(
                error,
                DatabaseStage::PrepareInput,
                0,
            ));
        }
        let final_attributes = attributes
            .record(0)
            .expect("open establishes one server attribute record");
        let server_ccsid = final_attributes.server_ccsid();
        let final_vrm = final_attributes.vrm();
        let mut lease = match registry.counters.control.lease() {
            Ok(lease) => lease,
            Err(error) => {
                framed.abort();
                return Err(local_failure(
                    error.kind(),
                    DatabaseStage::PrepareInput,
                    Delivery::NotSent,
                    0,
                ));
            }
        };
        let mut operation = match lease.operation(session) {
            Ok(operation) => operation,
            Err(error) => {
                let failure = input_failure(error.kind());
                if failure.connection_state() == ConversationState::Closed {
                    framed.abort();
                }
                return Err(failure);
            }
        };
        let resources = &mut registry.resources;
        let result = async {
            resources
                .ready(&mut operation)
                .map_err(|error| input_failure(error.kind()))?;
            // 20261117-native-hostserver-database/03-statement-client D24: Source replaces
            // its initial authentication VRM with final server attributes before commonPrepare.
            if sql.mode() == TextMode::Extended
                && (final_vrm.version, final_vrm.release, final_vrm.modification) < (5, 4, 0)
            {
                return Err(DatabaseFailure::input(Kind::UnsupportedCapability));
            }
            let sql = sql
                .into_ledger(ledger, operation.work())
                .map_err(|error| input_failure(error.kind()))?;
            let token = resources
                .reserve_statement(kind, &mut operation)
                .map_err(|error| input_failure(error.kind()))?;
            let (handle, _, _) = resources.statement(&token).map_err(|error| {
                local_failure(
                    error.kind(),
                    DatabaseStage::PrepareInput,
                    Delivery::NotSent,
                    0,
                )
            })?;
            let requests = match prepare_requests(
                handle,
                &sql,
                kind,
                server_ccsid,
                options,
                ledger,
                operation.work(),
            ) {
                Ok(requests) => requests,
                Err(error) => {
                    if abandon(resources, &token, &mut operation).is_ok() {
                        return Err(input_failure(error.kind()));
                    }
                    return Err(local_failure(
                        error.kind(),
                        DatabaseStage::PrepareInput,
                        Delivery::NotSent,
                        0,
                    ));
                }
            };
            let [create, prepare] = requests;
            resources
                .statement_create_attempted(&token, false, &mut operation)
                .map_err(|error| {
                    local_failure(error.kind(), DatabaseStage::CreateRpb, Delivery::NotSent, 0)
                })?;
            let create_exchange = match framed
                .begin_database(
                    create,
                    operation.work(),
                    deadline.absolute(),
                    Phase::DatabaseExchange,
                )
                .await
            {
                Ok(exchange) => exchange,
                Err(error) => {
                    return Err(exchange::failure(
                        error,
                        DatabaseStage::CreateRpb,
                        Delivery::NotSent,
                        0,
                    ));
                }
            };
            let policy = StatementReplyPolicy {
                deadline: deadline.absolute(),
                compression: options.compression(),
                server_ccsid,
                stage: DatabaseStage::CreateRpb,
                completed: 0,
                prepare: false,
            };
            let reply =
                exchange::statement_reply(create_exchange, policy, ledger, operation.work())
                    .await?;
            if let Err(error) = resources.statement_created(&token, false, &mut operation) {
                return Err(exchange::diagnostic_failure(
                    error.kind(),
                    DatabaseStage::CreateRpb,
                    0,
                    reply.diagnostics,
                ));
            }
            resources
                .set_creation_diagnostics(&token, reply.diagnostics, &mut operation)
                .map_err(|failure| {
                    DatabaseFailure::closed(
                        super::DatabaseFailureCause::Local(failure.kind),
                        Phase::DatabaseExchange,
                        DatabaseStage::CreateRpb,
                        Delivery::ReplyReceived,
                        super::BusinessCompletion::Unknown,
                        0,
                        failure.diagnostics,
                    )
                })?;
            finalize_reply(reply.exchange, policy, resources, &token)?;
            let prepare_exchange = framed
                .begin_database(
                    prepare,
                    operation.work(),
                    deadline.absolute(),
                    Phase::DatabaseExchange,
                )
                .await
                .map_err(|error| {
                    exchange::failure(error, DatabaseStage::Prepare, Delivery::NotSent, 1)
                })?;
            let policy = StatementReplyPolicy {
                stage: DatabaseStage::Prepare,
                completed: 1,
                prepare: true,
                ..policy
            };
            let reply =
                exchange::statement_reply(prepare_exchange, policy, ledger, operation.work())
                    .await?;
            let shared = match reply.diagnostics.envelope().try_share(operation.work()) {
                Ok(shared) => shared,
                Err(error) => {
                    return Err(exchange::diagnostic_failure(
                        error.kind(),
                        DatabaseStage::Prepare,
                        1,
                        reply.diagnostics,
                    ));
                }
            };
            let metadata = match MetadataReply::parse(
                shared,
                MetadataContext {
                    server_ccsid,
                    temporal: TemporalPolicy::Iso,
                },
                operation.work(),
            ) {
                Ok(metadata) => metadata,
                Err(error) => {
                    return Err(DatabaseFailure::closed(
                        super::DatabaseFailureCause::Local(error.kind()),
                        Phase::DatabaseExchange,
                        DatabaseStage::Prepare,
                        Delivery::ReplyReceived,
                        super::BusinessCompletion::Unknown,
                        1,
                        Some(reply.diagnostics),
                    ));
                }
            };
            let marker = match validate_metadata(&metadata, operation.work()) {
                Ok(marker) => marker,
                Err(error) => {
                    return Err(DatabaseFailure::closed(
                        super::DatabaseFailureCause::Local(error.kind()),
                        Phase::DatabaseExchange,
                        DatabaseStage::Prepare,
                        Delivery::ReplyReceived,
                        super::BusinessCompletion::Unknown,
                        1,
                        Some(reply.diagnostics),
                    ));
                }
            };
            resources
                .set_prepared(
                    &token,
                    metadata,
                    marker,
                    Some(reply.diagnostics),
                    &mut operation,
                )
                .map_err(|failure| {
                    DatabaseFailure::closed(
                        super::DatabaseFailureCause::Local(failure.kind),
                        Phase::DatabaseExchange,
                        DatabaseStage::Prepare,
                        Delivery::ReplyReceived,
                        super::BusinessCompletion::Unknown,
                        1,
                        failure.diagnostics,
                    )
                })?;
            finalize_reply(reply.exchange, policy, resources, &token)?;
            Ok(token)
        }
        .await;
        if result
            .as_ref()
            .is_err_and(|error| error.connection_state() == ConversationState::Closed)
        {
            framed.abort();
        }
        result
    }
    /// Borrow all prepared records after checking Database identity and token generation.
    pub fn statement_metadata(&self, token: &StatementToken) -> Result<Option<&MetadataReply>> {
        self.registry.resources.prepared_metadata(token)
    }
    /// Borrow the prepare reply's ordered SQL diagnostics explicitly.
    pub fn statement_diagnostics(
        &self,
        token: &StatementToken,
    ) -> Result<Option<&DiagnosticReply>> {
        self.registry.resources.prepared_diagnostics(token)
    }
    /// Borrow the preceding RPB-create acknowledgement separately from prepare completion.
    pub fn statement_creation_diagnostics(
        &self,
        token: &StatementToken,
    ) -> Result<Option<&DiagnosticReply>> {
        self.registry.resources.creation_diagnostics(token)
    }
}

/// Every admission completed before finish; closed finalization returns its stored diagnostic owner.
fn finalize_reply(
    exchange: crate::client::connection::Exchange<'_>,
    policy: StatementReplyPolicy,
    resources: &mut Resources,
    token: &StatementToken,
) -> std::result::Result<(), DatabaseFailure> {
    if let Err(error) = policy
        .deadline
        .check(Phase::DatabaseExchange, Delivery::ReplyReceived)
    {
        let diagnostics = resources
            .take_reply_diagnostics(token, policy.stage)
            .expect("the same admitted statement remains exclusively borrowed");
        return Err(
            DatabaseFailure::transport(error, policy.stage, policy.completed)
                .with_diagnostics(diagnostics),
        );
    }
    exchange.finish().map_err(|error| {
        let diagnostics = resources
            .take_reply_diagnostics(token, policy.stage)
            .expect("the same admitted statement remains exclusively borrowed");
        DatabaseFailure::transport(error, policy.stage, policy.completed)
            .with_diagnostics(diagnostics)
    })
}

/// Only recoverable local validation can return Ready without leaving a reserved Registry entry.
fn input_failure(kind: Kind) -> DatabaseFailure {
    if matches!(kind, Kind::Closed | Kind::Internal | Kind::Overflow) {
        local_failure(kind, DatabaseStage::PrepareInput, Delivery::NotSent, 0)
    } else {
        DatabaseFailure::input(kind)
    }
}
/// Reserved-only rollback has to succeed before a pre-encode refusal may leave the socket Ready.
fn abandon(
    resources: &mut Resources,
    token: &StatementToken,
    operation: &mut RegistryOperation<'_, '_>,
) -> Result<()> {
    resources.invalidate_statement(token, operation)?;
    resources.reclaim_statement(token, operation)
}
/// Generated protocol names use bounded UTF8 stack spans and the actual server converter.
fn prepare_requests(
    handle: WireHandle,
    sql: &SqlText,
    kind: StatementKind,
    server_ccsid: u16,
    options: &super::DatabaseOptions,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> Result<[OwnedRequest; 2]> {
    let mut statement = Zeroizing::new(*b"STMT0000");
    let mut cursor = Zeroizing::new(*b"CRSR0000");
    let mut remaining = handle.get();
    for offset in (4..8).rev() {
        let digit = b'0' + (remaining % 10) as u8;
        statement[offset] = digit;
        cursor[offset] = digit;
        remaining /= 10;
    }
    if remaining != 0 {
        return Err(Kind::Overflow.into());
    }
    let statement = SqlName::new(
        std::str::from_utf8(&statement[..]).map_err(|_| Kind::Internal)?,
        server_ccsid,
        ledger,
        work,
    )?;
    let cursor = SqlName::new(
        std::str::from_utf8(&cursor[..]).map_err(|_| Kind::Internal)?,
        server_ccsid,
        ledger,
        work,
    )?;
    let target = StatementTarget {
        instance: 0,
        handle,
    };
    let create = StatementRequest::named_rpb(target, RpbOperation::Create, &statement, &cursor)?
        .encode_owned(ledger, work)?;
    let prepare =
        StatementRequest::prepare(target, sql, kind, true, None).encode_owned(ledger, work)?;
    Ok([
        exchange::physical_request(create, options.compression(), work)?,
        exchange::physical_request(prepare, options.compression(), work)?,
    ])
}
/// Marker absence and duplicate roles are ambiguous; the actual known CP determines each family.
fn validate_metadata(metadata: &MetadataReply, work: &mut OperationWork<'_>) -> Result<usize> {
    let mut marker = None;
    let mut columns = false;
    work.charge(u64::try_from(metadata.record_count()).map_err(|_| Kind::Overflow)?)?;
    for index in 0..metadata.record_count() {
        let role = match metadata.record(index).ok_or(Kind::Internal)? {
            MetadataRecordRef::Descriptors(set) => set.role(),
            MetadataRecordRef::NoData { role, .. } => role,
            MetadataRecordRef::Supplemental(_) => continue,
            MetadataRecordRef::UnsupportedPackage { .. } => {
                return Err(Kind::UnsupportedCapability.into());
            }
        };
        match role {
            DescriptorRole::Markers => {
                if marker.replace(index).is_some() {
                    return Err(Kind::InvalidFrame.into());
                }
            }
            DescriptorRole::Columns => {
                if columns {
                    return Err(Kind::InvalidFrame.into());
                }
                columns = true;
            }
        }
    }
    marker.ok_or_else(|| Kind::UnsupportedCapability.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{
        attributes::CommitmentControl,
        limits::{DatabaseLimits, WorkBudget},
    };
    #[test]
    fn generated_names_use_server_converter_byte_width_instead_of_ascii_span_width() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits.clone());
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let sql = SqlText::new("VALUES 1", 1208, TextMode::Short, &ledger, &mut work).unwrap();
        let options =
            super::super::DatabaseOptions::new(1208, limits, CommitmentControl::None).unwrap();
        let [create, _] = prepare_requests(
            WireHandle::new(1),
            &sql,
            StatementKind::Query,
            1200,
            &options,
            &ledger,
            &mut work,
        )
        .unwrap();
        assert_eq!(create.expose().len(), 92);
        assert_eq!(
            &create.expose()[40..50],
            &[0, 0, 0, 26, 0x38, 6, 4, 0xb0, 0, 16]
        );
        assert_eq!(
            &create.expose()[50..66],
            &[
                0, b'S', 0, b'T', 0, b'M', 0, b'T', 0, b'0', 0, b'0', 0, b'0', 0, b'1'
            ]
        );
        assert_eq!(
            &create.expose()[66..76],
            &[0, 0, 0, 26, 0x38, 0x0b, 4, 0xb0, 0, 16]
        );
    }
    #[test]
    fn generated_names_preserve_independent_literals_for_seven_and_last_normal_id() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits.clone());
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let sql = SqlText::new("VALUES 1", 1208, TextMode::Short, &ledger, &mut work).unwrap();
        let options =
            super::super::DatabaseOptions::new(1208, limits, CommitmentControl::None).unwrap();
        for (id, digits, id_bytes) in [
            (7, [0xf0, 0xf0, 0xf0, 0xf7], [0, 7]),
            (9998, [0xf9, 0xf9, 0xf9, 0xf8], [0x27, 0x0e]),
        ] {
            let [create, _] = prepare_requests(
                WireHandle::new(id),
                &sql,
                StatementKind::Query,
                37,
                &options,
                &ledger,
                &mut work,
            )
            .unwrap();
            let mut expected = vec![0, 0, 0, 18, 0x38, 6, 0, 37, 0, 8, 0xe2, 0xe3, 0xd4, 0xe3];
            expected.extend_from_slice(&digits);
            expected
                .extend_from_slice(&[0, 0, 0, 18, 0x38, 0x0b, 0, 37, 0, 8, 0xc3, 0xd9, 0xe2, 0xd9]);
            expected.extend_from_slice(&digits);
            assert_eq!(&create.expose()[40..], &expected);
            assert_eq!(&create.expose()[28..30], &id_bytes);
        }
    }
    #[tokio::test]
    async fn finalizer_expiry_returns_each_installed_reply_owner_after_database_drop() {
        use super::super::{
            open_tests::{closed, options, request},
            statement_tests::{full_sqlca, opened_database, response},
        };
        use crate::database::diagnostic::DiagnosticRef;
        use tokio::io::AsyncWriteExt;
        for stage in [DatabaseStage::CreateRpb, DatabaseStage::Prepare] {
            let (mut database, mut peer) = opened_database(options(), 0x0007_0500).await;
            let peer_task = tokio::spawn(async move {
                let sqlca = full_sqlca(12);
                request(&mut peer, 3, 0x1d00).await;
                peer.write_all(&response(3, 0, 0, &[(0x3807, &sqlca)]))
                    .await
                    .unwrap();
                if stage == DatabaseStage::Prepare {
                    request(&mut peer, 4, 0x1803).await;
                    peer.write_all(&response(4, 0, 0, &[(0x380d, &[]), (0x3807, &sqlca)]))
                        .await
                        .unwrap();
                }
                closed(&mut peer).await;
            });
            let (token, failure) = {
                let Database {
                    framed,
                    registry,
                    session,
                    ledger,
                    options,
                    attributes,
                    ..
                } = &mut database;
                let server_ccsid = attributes.record(0).unwrap().server_ccsid();
                let mut lease = registry.counters.control.lease().unwrap();
                let mut operation = lease.operation(session).unwrap();
                let resources = &mut registry.resources;
                let token = resources
                    .reserve_statement(StatementKind::Query, &mut operation)
                    .unwrap();
                let (handle, _, _) = resources.statement(&token).unwrap();
                let sql = SqlText::new("VALUES 1", 1208, TextMode::Short, ledger, operation.work())
                    .unwrap();
                let [create, prepare] = prepare_requests(
                    handle,
                    &sql,
                    StatementKind::Query,
                    server_ccsid,
                    options,
                    ledger,
                    operation.work(),
                )
                .unwrap();
                // All ordinary I/O/admission gets a full second. Expiry is forced only after installation.
                let deadline = Deadline::after(std::time::Duration::from_secs(1)).unwrap();
                let create_policy = StatementReplyPolicy {
                    deadline: deadline.absolute(),
                    compression: options.compression(),
                    server_ccsid,
                    stage: DatabaseStage::CreateRpb,
                    completed: 0,
                    prepare: false,
                };
                resources
                    .statement_create_attempted(&token, false, &mut operation)
                    .unwrap();
                let exchange = framed
                    .begin_database(
                        create,
                        operation.work(),
                        deadline.absolute(),
                        Phase::DatabaseExchange,
                    )
                    .await
                    .unwrap_or_else(|_| {
                        panic!("ordinary create must complete before forced expiry")
                    });
                let reply =
                    exchange::statement_reply(exchange, create_policy, ledger, operation.work())
                        .await
                        .unwrap();
                resources
                    .statement_created(&token, false, &mut operation)
                    .unwrap();
                resources
                    .set_creation_diagnostics(&token, reply.diagnostics, &mut operation)
                    .unwrap_or_else(|_| panic!("ordinary create admission must succeed"));
                let failure = if stage == DatabaseStage::CreateRpb {
                    drop(prepare);
                    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
                    finalize_reply(reply.exchange, create_policy, resources, &token).unwrap_err()
                } else {
                    finalize_reply(reply.exchange, create_policy, resources, &token).unwrap();
                    let prepare_policy = StatementReplyPolicy {
                        stage: DatabaseStage::Prepare,
                        completed: 1,
                        prepare: true,
                        ..create_policy
                    };
                    let exchange = framed
                        .begin_database(
                            prepare,
                            operation.work(),
                            deadline.absolute(),
                            Phase::DatabaseExchange,
                        )
                        .await
                        .unwrap_or_else(|_| {
                            panic!("ordinary prepare must complete before forced expiry")
                        });
                    let reply = exchange::statement_reply(
                        exchange,
                        prepare_policy,
                        ledger,
                        operation.work(),
                    )
                    .await
                    .unwrap();
                    let shared = reply
                        .diagnostics
                        .envelope()
                        .try_share(operation.work())
                        .unwrap();
                    let metadata = MetadataReply::parse(
                        shared,
                        MetadataContext {
                            server_ccsid,
                            temporal: TemporalPolicy::Iso,
                        },
                        operation.work(),
                    )
                    .unwrap();
                    let marker = validate_metadata(&metadata, operation.work()).unwrap();
                    resources
                        .set_prepared(
                            &token,
                            metadata,
                            marker,
                            Some(reply.diagnostics),
                            &mut operation,
                        )
                        .unwrap_or_else(|_| panic!("ordinary prepare admission must succeed"));
                    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
                    finalize_reply(reply.exchange, prepare_policy, resources, &token).unwrap_err()
                };
                (token, failure)
            };
            assert_eq!(
                failure.cause(),
                super::super::DatabaseFailureCause::Transport(
                    crate::client::ClientErrorKind::Timeout
                )
            );
            assert_eq!(failure.stage(), stage);
            assert_eq!(failure.delivery(), Delivery::ReplyReceived);
            assert_eq!(failure.connection_state(), ConversationState::Closed);
            if stage == DatabaseStage::CreateRpb {
                assert!(
                    database
                        .statement_creation_diagnostics(&token)
                        .unwrap()
                        .is_none()
                );
            } else {
                assert!(database.statement_diagnostics(&token).unwrap().is_none());
                assert!(
                    database
                        .statement_creation_diagnostics(&token)
                        .unwrap()
                        .is_some()
                );
            }
            // The expired lease closes the real peer even while the Database owner still exists.
            peer_task.await.unwrap();
            drop(database);
            let diagnostics = failure
                .diagnostics()
                .expect("failure owns the previously installed diagnostic reply");
            assert!(
                matches!(diagnostics.record(0), Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.sql_code() == Some(12))
            );
        }
    }
}
